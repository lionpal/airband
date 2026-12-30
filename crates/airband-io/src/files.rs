//! Files written whole or not at all.
//!
//! Every file the tower, the radio and the relay write is replaced the same way: the new one is written under
//! another name beside it and takes its name once it is whole and on the disk. A write that is cut short (the
//! app is killed, the disk fills, the power goes) leaves the old file as it was, and nothing ever reads half
//! of one. This is the one place that is done.
#![expect(clippy::disallowed_methods, reason = "the one place a file is read, written, moved or removed")]
use std::io::Write;
use std::path::{Path, PathBuf};

/// Who may read the file once it is written.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Leave {
    /// Whoever could read the one it replaces. A new one is as the system makes files.
    AsItWas,
    /// Whoever could read the one it replaces. A new one only its owner.
    AsItWasOrPrivate,
    /// Only its owner, whatever it replaces: it holds a secret.
    Private,
}

/// The file a path names, through any symbolic links: a file that is a link (into a folder of his dotfiles,
/// say) is written where the link points, so the link stays a link.
fn through_links(path: &Path) -> std::io::Result<PathBuf> {
    /// As many links in a row as the system itself follows before it gives up.
    const LINKS_MOST: u32 = 40;
    let mut at = path.to_path_buf();
    for _ in 0..LINKS_MOST {
        match std::fs::symlink_metadata(&at) {
            Ok(meta) if meta.file_type().is_symlink() => {
                let to = std::fs::read_link(&at)?;
                // a link's target is read from the folder the link is in; one written whole stays as it is
                at = at.parent().map_or_else(|| to.clone(), |dir| dir.join(&to));
            }
            _ => return Ok(at),
        }
    }
    Err(std::io::Error::other(format!("{} is a link to a link, too many times over", path.display())))
}

fn write(path: &Path, bytes: &[u8], leave: Leave) -> std::io::Result<()> {
    write_as(path, bytes, leave, Taking::Replace)
}

/// How the whole new file takes its name.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Taking {
    /// Over whatever is there.
    Replace,
    /// Only while nothing is there: a file that appeared meanwhile is left as it is, and the write fails with
    /// `AlreadyExists`.
    OnlyNew,
}

fn write_as(path: &Path, bytes: &[u8], leave: Leave, taking: Taking) -> std::io::Result<()> {
    let path = &through_links(path)?;
    let name = path.file_name().map(|n| n.to_string_lossy().to_string()).ok_or_else(|| std::io::Error::other("not a file's name"))?;
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir)?;
    }
    // beside it, so taking its name is one step on the same disk; hidden, and never the same name twice
    let part = path.with_file_name(format!(".{name}.part-{}", airband_core::encode::random_hex(4)));
    // who could read the one it replaces; one whose record cannot be read is not written over, as it may be
    // private and the new one would not be
    let was = match std::fs::metadata(path) {
        Ok(m) => Some(m.permissions()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(e),
    };
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    // Only its owner can read it while it is being written, whenever it may hold what must stay private: it
    // replaces a file (which may be private), or it is to be private itself.
    #[cfg(unix)]
    if was.is_some() || leave != Leave::AsItWas {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let written = options.open(&part).and_then(|mut f| {
        // the same on Windows, where who may read a file is its access list, which a new one takes from its folder
        #[cfg(windows)]
        if was.is_some() || leave != Leave::AsItWas {
            access::only_me(&part)?;
        }
        f.write_all(bytes)?;
        #[cfg(windows)]
        if was.is_some() && leave != Leave::Private {
            access::copy(path, &part)?;
        }
        if let (Some(was), true) = (was, leave != Leave::Private) {
            f.set_permissions(was)?;
        }
        f.sync_all()
    });
    let written = written.and_then(|_| match taking {
        Taking::Replace => std::fs::rename(&part, path),
        // a second name for the whole file, which the system refuses when the name is taken; then the first goes
        Taking::OnlyNew => std::fs::hard_link(&part, path).map(|_| {
            std::fs::remove_file(&part).ok();
        }),
    });
    if written.is_err() {
        std::fs::remove_file(&part).ok();
    }
    // the new name itself is on the disk only once the folder holding it is
    written.and_then(|_| sync_folder(path))
}

/// Who may read a file on Windows: its access list. A new file takes its list from the folder it is made in, so
/// one written beside the file it replaces would leave behind the list that file had (one he made his alone,
/// say), and a private one would be as open as its folder. The new file is given the list of the one it
/// replaces, or one that lets only this account and the system in, before anything is written to it: what a
/// file's mode does on unix.
#[cfg(windows)]
mod access {
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;
    use windows_sys::Win32::Foundation::{CloseHandle, ERROR_INVALID_FUNCTION, ERROR_NOT_SUPPORTED, HANDLE, LocalFree};
    use windows_sys::Win32::Security::Authorization::{ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, GetNamedSecurityInfoW, SDDL_REVISION_1, SE_FILE_OBJECT, SetNamedSecurityInfoW};
    use windows_sys::Win32::Security::{ACL, DACL_SECURITY_INFORMATION, GetSecurityDescriptorControl, GetSecurityDescriptorDacl, GetTokenInformation, PROTECTED_DACL_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, SE_DACL_PROTECTED, TOKEN_QUERY, TOKEN_USER, TokenUser, UNPROTECTED_DACL_SECURITY_INFORMATION};
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    fn wide(path: &Path) -> Vec<u16> {
        path.as_os_str().encode_wide().chain([0]).collect()
    }

    /// A security descriptor Windows made, given back to it when done with.
    struct Descriptor(PSECURITY_DESCRIPTOR);
    impl Drop for Descriptor {
        fn drop(&mut self) {
            // SAFETY: made by Windows, and given back once
            unsafe { LocalFree(self.0) };
        }
    }

    /// Give `to` the access list `from` has, kept from its folder's or not as `from`'s is.
    pub(super) fn copy(from: &Path, to: &Path) -> std::io::Result<()> {
        let mut dacl: *mut ACL = std::ptr::null_mut();
        let mut sd: PSECURITY_DESCRIPTOR = std::ptr::null_mut();
        // SAFETY: the path ends in a nul; what Windows hands back is freed by `Descriptor`
        let err = unsafe { GetNamedSecurityInfoW(wide(from).as_ptr(), SE_FILE_OBJECT, DACL_SECURITY_INFORMATION, std::ptr::null_mut(), std::ptr::null_mut(), &mut dacl, std::ptr::null_mut(), &mut sd) };
        if err != 0 {
            return kept_none(err);
        }
        let sd = Descriptor(sd);
        let (mut control, mut revision) = (0u16, 0u32);
        // SAFETY: the descriptor is the one just read
        if unsafe { GetSecurityDescriptorControl(sd.0, &mut control, &mut revision) } == 0 {
            return Err(std::io::Error::last_os_error());
        }
        let kept = if control & SE_DACL_PROTECTED != 0 { PROTECTED_DACL_SECURITY_INFORMATION } else { UNPROTECTED_DACL_SECURITY_INFORMATION };
        set(to, dacl, kept)
    }

    /// Let only this account and the system open `path`, whatever its folder lets.
    pub(super) fn only_me(path: &Path) -> std::io::Result<()> {
        let sid = user_sid()?;
        let sddl: Vec<u16> = format!("D:P(A;;FA;;;{sid})(A;;FA;;;SY)").encode_utf16().chain([0]).collect();
        let mut sd: PSECURITY_DESCRIPTOR = std::ptr::null_mut();
        // SAFETY: the text ends in a nul; the descriptor Windows makes is freed by `Descriptor`
        if unsafe { ConvertStringSecurityDescriptorToSecurityDescriptorW(sddl.as_ptr(), SDDL_REVISION_1, &mut sd, std::ptr::null_mut()) } == 0 {
            return Err(std::io::Error::last_os_error());
        }
        let sd = Descriptor(sd);
        let (mut present, mut dacl, mut defaulted) = (0, std::ptr::null_mut(), 0);
        // SAFETY: the descriptor was just made, with a list
        if unsafe { GetSecurityDescriptorDacl(sd.0, &mut present, &mut dacl, &mut defaulted) } == 0 {
            return Err(std::io::Error::last_os_error());
        }
        set(path, dacl, PROTECTED_DACL_SECURITY_INFORMATION)
    }

    fn set(path: &Path, dacl: *const ACL, kept: u32) -> std::io::Result<()> {
        // SAFETY: the path ends in a nul, and the list is alive while this runs
        let err = unsafe { SetNamedSecurityInfoW(wide(path).as_ptr(), SE_FILE_OBJECT, DACL_SECURITY_INFORMATION | kept, std::ptr::null_mut(), std::ptr::null_mut(), dacl, std::ptr::null()) };
        if err != 0 {
            return kept_none(err);
        }
        Ok(())
    }

    /// A disk that keeps no access lists (FAT, some shares) lets anyone read what is on it, as a unix disk mounted
    /// without modes does: there is nothing to keep or give there. Anything else that went wrong is an error.
    fn kept_none(err: u32) -> std::io::Result<()> {
        match err {
            ERROR_NOT_SUPPORTED | ERROR_INVALID_FUNCTION => Ok(()),
            err => Err(std::io::Error::from_raw_os_error(err as i32)),
        }
    }

    /// This account's security id, as text: read once.
    fn user_sid() -> std::io::Result<String> {
        static SID: std::sync::OnceLock<String> = std::sync::OnceLock::new();
        if let Some(sid) = SID.get() {
            return Ok(sid.clone());
        }
        let sid = read_user_sid()?;
        Ok(SID.get_or_init(|| sid).clone())
    }
    fn read_user_sid() -> std::io::Result<String> {
        // SAFETY: this process's token is opened, read into a buffer large enough for it, and closed
        unsafe {
            let mut token: HANDLE = std::ptr::null_mut();
            if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
                return Err(std::io::Error::last_os_error());
            }
            let mut size = 0u32;
            GetTokenInformation(token, TokenUser, std::ptr::null_mut(), 0, &mut size);
            // as many u64s as it takes, so the record read into it is aligned
            let mut buf = vec![0u64; (size as usize).div_ceil(8)];
            let read = GetTokenInformation(token, TokenUser, buf.as_mut_ptr().cast(), size, &mut size);
            let why = std::io::Error::last_os_error();
            CloseHandle(token);
            if read == 0 {
                return Err(why);
            }
            let user = &*(buf.as_ptr() as *const TOKEN_USER);
            let mut text: *mut u16 = std::ptr::null_mut();
            if ConvertSidToStringSidW(user.User.Sid, &mut text) == 0 {
                return Err(std::io::Error::last_os_error());
            }
            let mut len = 0;
            while *text.add(len) != 0 {
                len += 1;
            }
            let said = String::from_utf16_lossy(std::slice::from_raw_parts(text, len));
            LocalFree(text.cast());
            Ok(said)
        }
    }

    /// A file's access list as SDDL text, for the tests to read.
    #[cfg(test)]
    pub(super) fn sddl(path: &Path) -> String {
        use windows_sys::Win32::Security::Authorization::ConvertSecurityDescriptorToStringSecurityDescriptorW;
        let mut dacl: *mut ACL = std::ptr::null_mut();
        let mut sd: PSECURITY_DESCRIPTOR = std::ptr::null_mut();
        // SAFETY: as in `copy`; the text Windows makes is read up to its nul and given back
        unsafe {
            assert_eq!(GetNamedSecurityInfoW(wide(path).as_ptr(), SE_FILE_OBJECT, DACL_SECURITY_INFORMATION, std::ptr::null_mut(), std::ptr::null_mut(), &mut dacl, std::ptr::null_mut(), &mut sd), 0);
            let sd = Descriptor(sd);
            let mut text: *mut u16 = std::ptr::null_mut();
            assert_ne!(ConvertSecurityDescriptorToStringSecurityDescriptorW(sd.0, SDDL_REVISION_1, DACL_SECURITY_INFORMATION, &mut text, std::ptr::null_mut()), 0);
            let mut len = 0;
            while *text.add(len) != 0 {
                len += 1;
            }
            let said = String::from_utf16_lossy(std::slice::from_raw_parts(text, len));
            LocalFree(text.cast());
            said
        }
    }
    /// Give a folder an access list from SDDL text, for the tests (`{me}` is this account).
    #[cfg(test)]
    pub(super) fn set_sddl(path: &Path, sddl: &str) {
        let sddl: Vec<u16> = sddl.replace("{me}", &user_sid().unwrap()).encode_utf16().chain([0]).collect();
        let mut sd: PSECURITY_DESCRIPTOR = std::ptr::null_mut();
        // SAFETY: as in `only_me`
        unsafe {
            assert_ne!(ConvertStringSecurityDescriptorToSecurityDescriptorW(sddl.as_ptr(), SDDL_REVISION_1, &mut sd, std::ptr::null_mut()), 0);
            let sd = Descriptor(sd);
            let (mut present, mut dacl, mut defaulted) = (0, std::ptr::null_mut(), 0);
            assert_ne!(GetSecurityDescriptorDacl(sd.0, &mut present, &mut dacl, &mut defaulted), 0);
            set(path, dacl, UNPROTECTED_DACL_SECURITY_INFORMATION).unwrap();
        }
    }
}

/// Put what the folder holding `path` says (which file has which name) on the disk. Unix only: Windows puts a
/// file's new name on the disk with the rename itself, and a folder cannot be opened to ask it.
fn sync_folder(path: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        match std::fs::File::open(dir).and_then(|d| d.sync_all()) {
            // a file system that keeps no such record (some network and FUSE ones) has nothing to put there
            Err(e) if matches!(e.kind(), std::io::ErrorKind::InvalidInput | std::io::ErrorKind::Unsupported) => {}
            other => other?,
        }
    }
    #[cfg(not(unix))]
    let _ = path;
    Ok(())
}

/// The path of a file beside `path`, named as it is with `tail` after its name: `model.bin` and `.part` make
/// `model.bin.part`.
pub fn beside(path: &Path, tail: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(tail);
    PathBuf::from(name)
}

/// Replace a file with these bytes, whole or not at all. It can be read by whoever could read the one it
/// replaces; a new one is as the system makes files.
pub fn write_atomic(path: &Path, bytes: impl AsRef<[u8]>) -> std::io::Result<()> {
    write(path, bytes.as_ref(), Leave::AsItWas)
}

/// The same, for a file of someone else's that may hold a secret (a tool's own login): it keeps the
/// permissions it had, and a new one can be read only by its owner.
pub fn write_keeping(path: &Path, bytes: impl AsRef<[u8]>) -> std::io::Result<()> {
    write(path, bytes.as_ref(), Leave::AsItWasOrPrivate)
}

/// The same as [`write_keeping`], only when nothing is at `path`: a file there already, or one that appears while
/// this is written, is left as it is and the write fails with `AlreadyExists`. A new one only its owner can read.
pub fn write_new_keeping(path: &Path, bytes: impl AsRef<[u8]>) -> std::io::Result<()> {
    write_as(path, bytes.as_ref(), Leave::AsItWasOrPrivate, Taking::OnlyNew)
}

/// The same, for a file only its owner may read (it holds a token or a key). It is made that way from the
/// start: nobody else can read it at any moment.
pub fn write_private(path: &Path, bytes: impl AsRef<[u8]>) -> std::io::Result<()> {
    write(path, bytes.as_ref(), Leave::Private)
}

/// Remove what in `dir` was last changed longer than `age` ago: files, and folders with all they hold. A folder
/// that is not there has nothing to remove. What cannot be removed now is tried again the next time.
pub fn prune_older(dir: &Path, age: std::time::Duration) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let Ok(meta) = entry.metadata() else { continue };
        if meta.modified().ok().and_then(|t| t.elapsed().ok()).is_some_and(|a| a > age) {
            if meta.is_dir() { std::fs::remove_dir_all(entry.path()) } else { std::fs::remove_file(entry.path()) }.ok();
        }
    }
}

/// Remove the files in `dir` that were last changed longest ago, until those left come to `most` bytes or
/// fewer. `keep` is never removed, however large: the file just put there. What cannot be removed now is tried
/// again the next time.
pub fn prune_beyond(dir: &Path, most: u64, keep: Option<&Path>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    let mut files: Vec<(std::time::SystemTime, u64, PathBuf)> = entries.flatten().filter_map(|e| e.metadata().ok().filter(|m| m.is_file()).map(|m| (m.modified().unwrap_or(std::time::UNIX_EPOCH), m.len(), e.path()))).collect();
    // newest first: what is kept is the newest that fit
    files.sort_by_key(|f| std::cmp::Reverse(f.0));
    let mut total = files.iter().filter(|(_, _, p)| Some(p.as_path()) == keep).map(|(_, len, _)| *len).sum::<u64>();
    for (_, len, path) in files.into_iter().filter(|(_, _, p)| Some(p.as_path()) != keep) {
        if total + len <= most {
            total += len;
        } else {
            std::fs::remove_file(&path).ok();
        }
    }
}

/// How long ago a file was last written; nothing when that cannot be read.
pub fn age(path: &Path) -> Option<std::time::Duration> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok())
}

/// The first `most` lines of a text file, read no further than they go: for a long record whose opening says
/// what it is. A line that is not text ends the reading.
pub fn first_lines(path: &Path, most: usize) -> std::io::Result<Vec<String>> {
    use std::io::BufRead;
    Ok(std::io::BufReader::new(std::fs::File::open(path)?).lines().take(most).map_while(Result::ok).collect())
}

/// What is in a folder, each by its path. A folder that is not there holds nothing; any other failure to read
/// it is an error, never "nothing there".
pub fn entries(dir: &Path) -> std::io::Result<Vec<PathBuf>> {
    match std::fs::read_dir(dir) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(e),
        Ok(all) => all.map(|e| e.map(|e| e.path())).collect(),
    }
}

/// Up to `most` bytes of a file, from byte `from` on: a part of one too large to read whole.
pub fn read_part(path: &Path, from: u64, most: u64) -> std::io::Result<Vec<u8>> {
    use std::io::{Read, Seek, SeekFrom};
    let mut file = std::fs::File::open(path)?;
    file.seek(SeekFrom::Start(from))?;
    /// The most room made ahead, in bytes: a part larger than this grows its room as it is read.
    const ROOM_AHEAD: usize = 1 << 20;
    let mut buf = Vec::with_capacity(usize::try_from(most).unwrap_or(0).min(ROOM_AHEAD));
    file.take(most).read_to_end(&mut buf)?;
    Ok(buf)
}

/// Remove a folder and all it holds. One that is already gone is removed.
pub fn remove_folder(dir: &Path) -> std::io::Result<()> {
    match std::fs::remove_dir_all(dir) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// A file's text, or None when it is not there. Any other failure to read it is an error, never "not there".
pub fn read_text(path: &Path) -> std::io::Result<Option<String>> {
    not_there_is_none(std::fs::read_to_string(path))
}

/// A file's bytes, or None when it is not there. Any other failure to read it is an error.
pub fn read_bytes(path: &Path) -> std::io::Result<Option<Vec<u8>>> {
    not_there_is_none(std::fs::read(path))
}

fn not_there_is_none<T>(read: std::io::Result<T>) -> std::io::Result<Option<T>> {
    match read {
        Ok(v) => Ok(Some(v)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

/// Remove a file. One that is already gone is removed.
pub fn remove(path: &Path) -> std::io::Result<()> {
    match std::fs::remove_file(path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// Move a file to another name, replacing what is there.
pub fn move_to(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::rename(from, to)
}

/// Make a folder and the folders it is in, as the system makes them. One that is there is made.
pub fn make_folder(dir: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)
}

/// Open an existing file for reading.
pub fn for_reading(path: &Path) -> std::io::Result<std::fs::File> {
    std::fs::File::open(path)
}

/// A file for another program to write to as it goes (a server's log), made empty.
pub fn for_writing(path: &Path) -> std::io::Result<std::fs::File> {
    std::fs::File::create(path)
}

/// Open or create a file for random-access reads and writes (for example, a video streaming in parts).
pub fn for_random_access(path: &Path) -> std::io::Result<std::fs::File> {
    std::fs::OpenOptions::new().read(true).write(true).create(true).truncate(false).open(path)
}

/// A log to add to, made when it is not there yet: what a program run with no window of its own writes (the
/// tower on Windows, `airbandw`).
pub fn log_to(path: &Path) -> std::io::Result<std::fs::File> {
    std::fs::OpenOptions::new().append(true).create(true).open(path)
}

/// A new file to add to as it is made (a recording, as it is captured): only its owner may read it, from the
/// moment it is made. One that is there already is an error: nothing is ever written over.
pub fn appending(path: &Path) -> std::io::Result<std::fs::File> {
    let mut options = std::fs::OpenOptions::new();
    options.append(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(path)
}

/// Make a folder only its owner can open (it holds sockets, tokens or keys), and the folders it is in. One that
/// is there is made private too.
pub fn private_folder(dir: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

/// Copy a file's bytes to another name, as [`std::fs::copy`]: how many were copied. For a program's own file
/// put in place to be moved over the old one; anything of ours is written with [`write_atomic`].
pub fn copy(from: &Path, to: &Path) -> std::io::Result<u64> {
    std::fs::copy(from, to)
}

/// The path with every symbolic link and `..` in it followed: where the file or folder really is. An error
/// when it is not there.
pub fn real_path(path: &Path) -> std::io::Result<PathBuf> {
    let real = std::fs::canonicalize(path)?;
    #[cfg(windows)]
    let real = plain_windows_path(real);
    Ok(real)
}

/// A path as he writes it on Windows: the system answers `\\?\C:\…` (and `\\?\UNC\server\…` for a share), a
/// form no tool he uses writes, so a folder would never be known as the same one his tools name.
#[cfg_attr(not(windows), allow(dead_code, reason = "Windows' own form"))]
fn plain_windows_path(path: PathBuf) -> PathBuf {
    let Some(text) = path.to_str() else { return path };
    if let Some(share) = text.strip_prefix(r"\\?\UNC\") {
        return PathBuf::from(format!(r"\\{share}"));
    }
    match text.strip_prefix(r"\\?\") {
        Some(rest) if rest.as_bytes().get(1) == Some(&b':') && rest.as_bytes().first().is_some_and(u8::is_ascii_alphabetic) => PathBuf::from(rest),
        _ => path,
    }
}

/// What the system records of a file (its kind, size and times), through any symbolic link.
pub fn metadata(path: &Path) -> std::io::Result<std::fs::Metadata> {
    std::fs::metadata(path)
}

/// What the system records of the path itself: a symbolic link is described as a link, not followed.
pub fn link_metadata(path: &Path) -> std::io::Result<std::fs::Metadata> {
    std::fs::symlink_metadata(path)
}

/// Make a file or folder readable and writable only by its owner (`0o600` for a file, `0o700` for a folder,
/// as `mode` says). Nothing to do where the system has no such modes.
pub fn set_mode(path: &Path, mode: u32) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode))
    }
    #[cfg(not(unix))]
    {
        let _ = (path, mode);
        Ok(())
    }
}

/// A lock on a file, held across every process on this computer until it is dropped.
pub struct Lock {
    file: std::fs::File,
}

impl Drop for Lock {
    /// Let go of it at once: Windows lets go of a lock on a handle closed with it still taken only when it gets
    /// round to it, so it is never left to the closing.
    fn drop(&mut self) {
        // one that cannot be let go is let go with the handle, as the system closes it
        self.file.unlock().ok();
    }
}

/// Wait for the lock at `path` and hold it, making the file and its folder when they are not there. A lock that
/// cannot be taken is an error.
pub fn lock(path: &Path) -> std::io::Result<Lock> {
    if let Some(dir) = path.parent() {
        make_folder(dir)?;
    }
    let file = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(path)?;
    // the system's own lock on the open file (flock on Unix, LockFileEx on Windows): every process asks the same one
    file.lock()?;
    Ok(Lock { file })
}

/// The lock at `path`, as [`lock`] takes it, if nothing holds it now: never waited for.
pub fn lock_now(path: &Path) -> std::io::Result<Option<Lock>> {
    if let Some(dir) = path.parent() {
        make_folder(dir)?;
    }
    let file = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(path)?;
    match file.try_lock() {
        Ok(()) => Ok(Some(Lock { file })),
        Err(std::fs::TryLockError::WouldBlock) => Ok(None),
        Err(std::fs::TryLockError::Error(e)) => Err(e),
    }
}

/// Wait for the system's lock on the file at `path` itself and hold it, without making it: for a file another
/// program keeps, which is never written through this handle. Nothing when it is not there.
///
/// On Windows the lock is on a file of its own in the temporary folder, named for this one: a lock there
/// (LockFileEx) is mandatory, and one on the file itself kept every other handle from reading it or putting
/// its new version in its place, this process's own included. That one keeps any two of airband's processes
/// from changing it at once; nothing is left beside the other program's file.
pub fn hold(path: &Path) -> std::io::Result<Option<Lock>> {
    let file = match std::fs::File::open(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        other => other?,
    };
    #[cfg(windows)]
    {
        drop(file);
        let whole = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        // Named by a hash of its whole path, as Windows compares paths (without regard to case). The hash is
        // FNV-1a, written out here, so every airband process names it the same, whichever Rust built it: the
        // standard library's own hasher may change from one release to the next, and a tower still running
        // while a newer airband is installed would then hold another file.
        let hash = whole.to_string_lossy().to_lowercase().bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3));
        lock(&std::env::temp_dir().join(format!("airband-hold-{hash:016x}.lock"))).map(Some)
    }
    #[cfg(not(windows))]
    {
        file.lock()?;
        Ok(Some(Lock { file }))
    }
}

/// Whether another process holds a lock on the file at `path` right now (the system's own lock, as [`lock`]
/// takes one: flock on Unix, LockFileEx on Windows), asked without waiting and without taking one that stays.
/// Nothing when the file is not there.
pub fn locked(path: &Path) -> std::io::Result<Option<bool>> {
    let file = match std::fs::File::open(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        other => other?,
    };
    // a shared lock taken is let go when the file drops; one held by another process keeps it out
    match file.try_lock_shared() {
        Ok(()) => Ok(Some(false)),
        Err(std::fs::TryLockError::WouldBlock) => Ok(Some(true)),
        Err(std::fs::TryLockError::Error(e)) => Err(e),
    }
}

/// A folder of its own in the system's temporary folder, for a test.
#[cfg(test)]
pub(crate) fn folder() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("airband-io-{}", airband_core::encode::random_hex(6)));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_windows_path_is_written_as_he_writes_it() {
        use std::path::PathBuf;
        assert_eq!(super::plain_windows_path(PathBuf::from(r"\\?\D:\a\shop")), PathBuf::from(r"D:\a\shop"));
        assert_eq!(super::plain_windows_path(PathBuf::from(r"\\?\UNC\nas\work\shop")), PathBuf::from(r"\\nas\work\shop"));
        assert_eq!(super::plain_windows_path(PathBuf::from(r"\\?\Volume{1}\shop")), PathBuf::from(r"\\?\Volume{1}\shop"));
        assert_eq!(super::plain_windows_path(PathBuf::from("/home/c/shop")), PathBuf::from("/home/c/shop"));
    }

    #[test]
    fn a_file_not_there_reads_as_none_and_is_removed_and_a_private_folder_is_its_owners() {
        let dir = folder();
        let f = dir.join("a.txt");
        assert_eq!(read_text(&f).unwrap(), None);
        assert_eq!(read_bytes(&f).unwrap(), None);
        remove(&f).unwrap();
        write_atomic(&f, "hi").unwrap();
        assert_eq!(read_text(&f).unwrap().as_deref(), Some("hi"));
        move_to(&f, &dir.join("b.txt")).unwrap();
        assert_eq!(read_bytes(&dir.join("b.txt")).unwrap().as_deref(), Some(&b"hi"[..]));
        // a folder read as a file is an error, never "not there"
        assert!(read_text(&dir).is_err());
        let private = dir.join("x/y");
        private_folder(&private).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(&private).unwrap().permissions().mode() & 0o777, 0o700);
        }
        make_folder(&dir.join("z")).unwrap();
        assert!(dir.join("z").is_dir());
    }

    // Windows' own: who may read a file is its access list, which a file made beside another takes from its folder
    #[cfg(windows)]
    #[test]
    fn on_windows_a_private_file_is_its_owners_and_a_replaced_one_keeps_the_list_it_had_in_a_folder_everyone_reads() {
        use super::access::{only_me, sddl, set_sddl};
        let dir = folder();
        // a folder every user of the computer can read, and whatever is made in it
        set_sddl(&dir, "D:(A;OICI;FA;;;{me})(A;OICI;FA;;;SY)(A;OICI;FR;;;BU)");
        let open_to_users = |f: &std::path::Path| sddl(f).contains(";BU)");
        let only_owner = |f: &std::path::Path| sddl(f).starts_with("D:P") && !open_to_users(f);
        // a file of its own: as open as its folder
        write_atomic(&dir.join("notes"), "x").unwrap();
        assert!(open_to_users(&dir.join("notes")), "{}", sddl(&dir.join("notes")));
        // a secret, new or written over an open one: its owner's alone
        write_private(&dir.join("key"), "x").unwrap();
        assert!(only_owner(&dir.join("key")), "{}", sddl(&dir.join("key")));
        write_private(&dir.join("notes"), "y").unwrap();
        assert!(only_owner(&dir.join("notes")), "{}", sddl(&dir.join("notes")));
        // a tool's own login, new: its owner's alone; and one he made his alone stays so, written either way
        write_keeping(&dir.join("login"), "x").unwrap();
        assert!(only_owner(&dir.join("login")), "{}", sddl(&dir.join("login")));
        std::fs::write(dir.join("his"), "x").unwrap();
        only_me(&dir.join("his")).unwrap();
        write_keeping(&dir.join("his"), "y").unwrap();
        assert!(only_owner(&dir.join("his")), "{}", sddl(&dir.join("his")));
        write_atomic(&dir.join("his"), "z").unwrap();
        assert!(only_owner(&dir.join("his")), "{}", sddl(&dir.join("his")));
        assert_eq!(read_text(&dir.join("his")).unwrap().as_deref(), Some("z"));
        // one as open as its folder stays as it was, and is not made private
        write_keeping(&dir.join("shared"), "x").unwrap();
        set_sddl(&dir.join("shared"), "D:(A;;FA;;;{me})(A;;FR;;;BU)");
        write_keeping(&dir.join("shared"), "y").unwrap();
        assert!(open_to_users(&dir.join("shared")), "{}", sddl(&dir.join("shared")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    // on every system the tower runs on: Windows locks by the handle (LockFileEx) as Unix does by the open file
    // (flock), so two handles in one process stand for two processes
    #[test]
    fn a_lock_held_through_one_handle_keeps_another_out_until_it_is_let_go() {
        let dir = folder();
        let f = dir.join("held.lock");
        let first = lock(&f).unwrap();
        // a second handle on the same file: told it is held, and cannot take it while it is
        let second = std::fs::OpenOptions::new().write(true).open(&f).unwrap();
        assert_eq!(locked(&f).unwrap(), Some(true));
        assert!(matches!(second.try_lock(), Err(std::fs::TryLockError::WouldBlock)));
        drop(first);
        // let go: the second takes it, and is then the one that holds it
        assert_eq!(locked(&f).unwrap(), Some(false));
        second.try_lock().unwrap();
        assert_eq!(locked(&f).unwrap(), Some(true));
        second.unlock().unwrap();
        assert_eq!(locked(&f).unwrap(), Some(false));
        drop(second);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_lock_held_elsewhere_is_seen_and_asking_takes_none_that_stays() {
        let dir = folder();
        let f = dir.join("presence.lock");
        assert_eq!(locked(&f).unwrap(), None);
        let held = lock(&f).unwrap();
        assert_eq!(locked(&f).unwrap(), Some(true));
        drop(held);
        assert_eq!(locked(&f).unwrap(), Some(false));
        // asking took nothing that stays: it can be taken again at once
        let again = lock(&f).unwrap();
        assert_eq!(locked(&f).unwrap(), Some(true));
        drop(again);
    }

    #[test]
    fn a_file_is_copied_described_followed_and_made_private_here() {
        // each of these was reached past this module
        let dir = folder();
        let (a, b) = (dir.join("a"), dir.join("b"));
        write_atomic(&a, "hello").unwrap();
        assert_eq!(copy(&a, &b).unwrap(), 5);
        assert_eq!((metadata(&b).unwrap().len(), read_text(&b).unwrap().as_deref()), (5, Some("hello")));
        assert!(metadata(&dir.join("none")).is_err() && real_path(&dir.join("none")).is_err());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let link = dir.join("link");
            std::os::unix::fs::symlink(&a, &link).unwrap();
            assert!(link_metadata(&link).unwrap().file_type().is_symlink() && metadata(&link).unwrap().is_file());
            assert_eq!(real_path(&link).unwrap(), real_path(&a).unwrap());
            set_mode(&b, 0o600).unwrap();
            assert_eq!(metadata(&b).unwrap().permissions().mode() & 0o777, 0o600);
        }
    }

    use super::*;

    #[test]
    fn a_file_is_replaced_whole_and_a_write_that_cannot_finish_leaves_nothing_beside_it() {
        let dir = folder();
        let file = dir.join("deep").join("marks.json");
        write_atomic(&file, b"1").unwrap();
        write_atomic(&file, b"2").unwrap();
        assert_eq!(std::fs::read(&file).unwrap(), b"2");
        assert_eq!(std::fs::read_dir(file.parent().unwrap()).unwrap().count(), 1);
        let taken = dir.join("taken");
        std::fs::create_dir_all(taken.join("in-the-way")).unwrap();
        assert!(write_atomic(&taken.join("in-the-way"), b"x").is_err());
        assert_eq!(std::fs::read_dir(&taken).unwrap().count(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn a_file_that_is_a_link_is_written_where_it_points_and_stays_a_link() {
        let dir = folder();
        let real = dir.join("dotfiles").join("settings.json");
        write_atomic(&real, b"[1]").unwrap();
        let link = dir.join("settings.json");
        std::os::unix::fs::symlink("dotfiles/settings.json", &link).unwrap();
        write_keeping(&link, b"[2]").unwrap();
        assert!(std::fs::symlink_metadata(&link).unwrap().file_type().is_symlink());
        assert_eq!(std::fs::read(&real).unwrap(), b"[2]");
        // a link to a file not made yet makes it there
        let ahead = dir.join("ahead.json");
        std::os::unix::fs::symlink(dir.join("dotfiles").join("new.json"), &ahead).unwrap();
        write_atomic(&ahead, b"[3]").unwrap();
        assert!(std::fs::symlink_metadata(&ahead).unwrap().file_type().is_symlink());
        assert_eq!(std::fs::read(dir.join("dotfiles").join("new.json")).unwrap(), b"[3]");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn who_can_read_it_is_kept_and_a_secret_is_private_from_the_start() {
        use std::os::unix::fs::PermissionsExt;
        let dir = folder();
        let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        let secret = dir.join("token");
        write_private(&secret, b"s").unwrap();
        assert_eq!(mode(&secret), 0o600);
        std::fs::set_permissions(&secret, std::fs::Permissions::from_mode(0o644)).unwrap();
        write_private(&secret, b"t").unwrap();
        assert_eq!(mode(&secret), 0o600);
        let theirs = dir.join("settings.json");
        std::fs::write(&theirs, "{}").unwrap();
        std::fs::set_permissions(&theirs, std::fs::Permissions::from_mode(0o640)).unwrap();
        write_keeping(&theirs, b"{\"a\":1}").unwrap();
        assert_eq!((mode(&theirs), std::fs::read(&theirs).unwrap()), (0o640, b"{\"a\":1}".to_vec()));
        write_keeping(&dir.join("login.json"), b"{}").unwrap();
        assert_eq!(mode(&dir.join("login.json")), 0o600);
        write_atomic(&theirs, b"{}").unwrap();
        assert_eq!(mode(&theirs), 0o640);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_folder_past_its_size_lets_go_of_its_oldest_files_and_never_the_one_just_put_there() {
        let dir = std::env::temp_dir().join(format!("airband-beyond-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let at = |name: &str, len: usize, ago: u64| {
            let path = dir.join(name);
            std::fs::write(&path, vec![0u8; len]).unwrap();
            std::fs::File::options().write(true).open(&path).unwrap().set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(ago)).unwrap();
            path
        };
        at("old", 40, 300);
        at("middle", 40, 200);
        at("new", 40, 100);
        let big = at("big", 200, 0);
        // beside the one just put there, the newest that fit in what is left of 250 bytes stay
        prune_beyond(&dir, 250, Some(&big));
        let mut left: Vec<String> = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        left.sort();
        assert_eq!(left, ["big", "new"]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
