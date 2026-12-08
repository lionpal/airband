//! The projects folder: where the tower makes a new project's folder, or clones a repo, to start an agent in.
//! `~/airband` unless he set another (`airband projects <folder>`). It is made the first time it is used.
//!
//! No coding tool has a folder of its own to start in, and an agent that clones into a folder inside the one it
//! runs in stays rooted where it started (that folder's settings and trust, not the clone's). So the tower makes
//! or clones the folder itself and starts the agent inside it.
//!
//! Some folders the tower cannot write in even when he can: on a Mac, Documents, Desktop, Downloads, iCloud
//! Drive and other disks are kept from programs he has not allowed, and the tower, started at login with no
//! window, is never asked about: the system refuses it outright (EPERM). On Windows, Controlled Folder Access
//! can refuse writes in Documents and Desktop. So the folder is kept out of those by where it is, and is tried
//! for real (made, a file written and taken away) when it is set and each time it is used.
use crate::config::{self, Config};
use std::path::{Component, Path, PathBuf};

/// The folder's own name inside his home, when he has set none.
const DEFAULT_NAME: &str = "airband";

/// The projects folder: the one he set, else `airband` in his home.
pub(crate) fn folder(cfg: &Config) -> PathBuf {
    cfg.projects_folder.as_deref().map(PathBuf::from).unwrap_or_else(|| config::home().join(DEFAULT_NAME))
}

/// A folder as he wrote it, made whole: `~` is his home, and on Windows either slash parts it, so a path typed
/// with `/` is written with the system's own `\`. Err when it is not a whole path, or goes up with `..`.
pub(crate) fn expanded(written: &str) -> Result<PathBuf, String> {
    let written = written.trim();
    let slashes: &[char] = if cfg!(windows) { &['/', '\\'] } else { &['/'] };
    let (mut path, rest): (PathBuf, Vec<String>) = match written.strip_prefix('~') {
        Some(rest) if rest.is_empty() || rest.starts_with(slashes) => (config::home(), rest.split(slashes).map(String::from).collect()),
        _ => {
            // its start as the system reads it (`/`, `C:\`), then the rest part by part
            let start: PathBuf = Path::new(written).components().take_while(|c| matches!(c, Component::Prefix(_) | Component::RootDir)).collect();
            if !start.is_absolute() {
                return Err(format!("\"{written}\" is not a whole path. Start it with ~ or {}.", if cfg!(windows) { r"a drive, like C:\" } else { "/" }));
            }
            let after: Vec<String> = Path::new(written).components().skip(start.components().count()).map(|c| c.as_os_str().to_string_lossy().into_owned()).collect();
            (start, after.iter().flat_map(|a| a.split(slashes)).map(String::from).collect())
        }
    };
    for part in rest.iter().filter(|p| !p.is_empty() && *p != ".") {
        if part == ".." {
            return Err("Write the folder without \"..\" in it.".into());
        }
        path.push(part);
    }
    Ok(path)
}

/// Where a folder is that the tower may be kept out of, by where it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kept {
    /// Documents, Desktop, Downloads, or a folder synced to iCloud or OneDrive.
    Protected,
}

/// Whether this folder is in one the system keeps programs out of: inside Documents, Desktop or Downloads in
/// his home, or in iCloud Drive (a Mac) or OneDrive (Windows). Read by its parts, and also as it really is on
/// disk when it is there, so a link into Documents is found too.
pub(crate) fn kept_from(path: &Path) -> Option<Kept> {
    let home = config::home();
    let homes: Vec<PathBuf> = [Some(home.clone()), airband_io::files::real_path(&home).ok()].into_iter().flatten().collect();
    // the folder as written, and as it really is: the deepest part of it that is there, followed through links
    let mut seen = vec![path.to_path_buf()];
    if let Some((there, rest)) = deepest_there(path)
        && let Ok(real) = airband_io::files::real_path(&there)
    {
        seen.push(real.join(rest));
    }
    let protected: &[&[&str]] = &[
        &["Documents"],
        &["Desktop"],
        &["Downloads"],
        #[cfg(target_os = "macos")]
        &["Library", "Mobile Documents"],
        #[cfg(target_os = "macos")]
        &["Library", "CloudStorage"],
    ];
    for at in &seen {
        for home in &homes {
            let Ok(inside) = at.strip_prefix(home) else { continue };
            let parts: Vec<String> = inside.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect();
            if protected.iter().any(|p| parts.len() >= p.len() && parts.iter().zip(p.iter()).all(|(a, b)| a.eq_ignore_ascii_case(b))) {
                return Some(Kept::Protected);
            }
            // OneDrive keeps its own folder in his home, "OneDrive" or "OneDrive - <organisation>"
            if cfg!(windows) && parts.first().is_some_and(|f| f.to_ascii_lowercase().starts_with("onedrive")) {
                return Some(Kept::Protected);
            }
        }
    }
    None
}

/// The deepest folder of this path that is there, and the rest of the path below it.
fn deepest_there(path: &Path) -> Option<(PathBuf, PathBuf)> {
    let mut at = path.to_path_buf();
    let mut rest = Vec::new();
    loop {
        if airband_io::files::metadata(&at).is_ok() {
            return Some((at, rest.iter().rev().collect()));
        }
        rest.push(at.file_name()?.to_os_string());
        if !at.pop() {
            return None;
        }
    }
}

/// Why the tower cannot use a folder for projects. Read from what the system said, by its kind and number,
/// never by its words.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Unusable {
    /// It is where the system keeps programs out ([`kept_from`]), or the system refused it outright (EPERM on a
    /// Mac: a protected folder the tower was never allowed into).
    Protected,
    /// He has no right to write there.
    NoAccess,
    /// The disk it is on cannot be written to.
    ReadOnly,
    /// The disk it is on is full.
    Full,
    /// It is on a disk that is not there now (unplugged, or a network disk not connected).
    Gone,
    /// Something is there that is not a folder.
    NotAFolder,
    /// Anything else the system said.
    Other,
}

impl Unusable {
    /// What the system said, as one of these.
    pub(crate) fn of(e: &std::io::Error) -> Unusable {
        // the number first: Rust reads EPERM and EACCES both as "permission denied", and only EPERM is the Mac
        // keeping a protected folder from the tower
        #[cfg(target_os = "macos")]
        if e.raw_os_error() == Some(libc::EPERM) {
            return Unusable::Protected;
        }
        #[cfg(unix)]
        match e.raw_os_error() {
            Some(libc::EROFS) => return Unusable::ReadOnly,
            Some(libc::ENOSPC) | Some(libc::EDQUOT) => return Unusable::Full,
            Some(libc::ENOTDIR) => return Unusable::NotAFolder,
            Some(libc::ENXIO) | Some(libc::ENODEV) => return Unusable::Gone,
            _ => {}
        }
        use std::io::ErrorKind as K;
        match e.kind() {
            K::PermissionDenied => Unusable::NoAccess,
            K::ReadOnlyFilesystem => Unusable::ReadOnly,
            K::StorageFull | K::QuotaExceeded => Unusable::Full,
            K::NotADirectory | K::AlreadyExists => Unusable::NotAFolder,
            K::NotFound => Unusable::Gone,
            _ => Unusable::Other,
        }
    }

    /// What he is told, in one sentence: what is wrong with `shown` and what to do.
    pub(crate) fn words(self, shown: &str) -> String {
        match self {
            Unusable::Protected => format!("{shown} is in a folder the system keeps airband out of. Pick one outside Documents, Desktop and iCloud, such as ~/airband."),
            Unusable::NoAccess => format!("airband can't write in {shown}. Pick a folder you own, such as ~/airband."),
            Unusable::ReadOnly => format!("{shown} is on a disk that can't be written to. Pick a folder on another disk, such as ~/airband."),
            Unusable::Full => format!("The disk with {shown} is full. Free some space, then try again."),
            Unusable::Gone => format!("{shown} isn't there now. Plug its disk back in, or pick another folder, such as ~/airband."),
            Unusable::NotAFolder => format!("{shown} is a file. Pick a folder, such as ~/airband."),
            Unusable::Other => format!("airband couldn't write in {shown}. Pick another folder, such as ~/airband."),
        }
    }
}

/// The disk a folder is on, when it is one that comes and goes: `/Volumes/<disk>` on a Mac, `/media/...`,
/// `/run/media/...` or `/mnt/<disk>` elsewhere on unix, its drive on Windows. Nothing for a folder on the disk
/// the system runs from.
fn disk_of(path: &Path) -> Option<PathBuf> {
    let parts: Vec<Component> = path.components().collect();
    #[cfg(windows)]
    return match parts.as_slice() {
        [Component::Prefix(p), Component::RootDir, ..] => Some(PathBuf::from(format!("{}\\", p.as_os_str().to_string_lossy()))),
        _ => None,
    };
    #[cfg(not(windows))]
    {
        let names: Vec<String> = parts.iter().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect();
        let depth = match names.iter().skip(1).map(String::as_str).collect::<Vec<_>>().as_slice() {
            ["Volumes", _, ..] if cfg!(target_os = "macos") => 3,
            ["media", _, _, ..] => 4,
            ["run", "media", _, _, ..] => 5,
            ["mnt", _, ..] => 3,
            _ => return None,
        };
        Some(parts.iter().take(depth).collect())
    }
}

/// Try the folder for real: make it (and the folders it is in), write a file in it and take it away. Ok once
/// it is there and the tower can write in it.
pub(crate) fn usable(path: &Path) -> Result<(), Unusable> {
    if kept_from(path).is_some() {
        return Err(Unusable::Protected);
    }
    // a disk that is not there: making the folder would try to make the disk's own folder, and the system
    // says so as a refusal, not as the disk being gone
    if let Some(disk) = disk_of(path)
        && airband_io::files::metadata(&disk).is_err()
    {
        return Err(Unusable::Gone);
    }
    match airband_io::files::metadata(path) {
        Ok(m) if !m.is_dir() => return Err(Unusable::NotAFolder),
        _ => {}
    }
    airband_io::files::make_folder(path).map_err(|e| Unusable::of(&e))?;
    let probe = path.join(format!(".airband-probe-{}", config::random_hex(4)));
    airband_io::files::write_atomic(&probe, b"").map_err(|e| Unusable::of(&e))?;
    airband_io::files::remove(&probe).map_err(|e| Unusable::of(&e))?;
    Ok(())
}

/// A path under his home as he reads it: `~`, then the rest parted the way the rest itself is.
pub(crate) fn under_home(rest: &Path) -> String {
    let rest = rest.display().to_string();
    if rest.is_empty() {
        return "~".into();
    }
    let sep = if rest.contains('/') { '/' } else if rest.contains('\\') { '\\' } else { std::path::MAIN_SEPARATOR };
    format!("~{sep}{rest}")
}

/// How a folder reads to him: under his home it starts with `~`, parted from the rest by the system's own
/// separator (`~\code\new` on Windows, never `~/code\new`).
pub(crate) fn shown(path: &Path) -> String {
    let home = config::home();
    for h in [Some(home.clone()), airband_io::files::real_path(&home).ok()].into_iter().flatten() {
        if let Ok(rest) = path.strip_prefix(&h) {
            return under_home(rest);
        }
    }
    path.display().to_string()
}

/// `airband projects [<folder>]`: where the tower makes and clones new projects. With a folder, that is set,
/// once it is made and the tower can write in it.
pub(crate) fn command(cfg: Config, args: &[String]) -> Result<(), String> {
    let read = crate::words("projects", args, &[], &[])?;
    let written = match read.rest.as_slice() {
        [] => {
            let at = folder(&cfg);
            println!("New projects go in {}.", shown(&at));
            println!("Change it:  airband projects <folder>");
            return Ok(());
        }
        [one] => one.clone(),
        _ => return Err("airband projects takes one folder. Put a folder with spaces in quotes.".into()),
    };
    let at = set(&written)?;
    println!("New projects go in {} from now on.", shown(&at));
    Ok(())
}

/// Set the projects folder to this one, as he wrote it: refused when it is not a whole path, is where the
/// system keeps programs out, or cannot be made and written in. The folder as set.
pub(crate) fn set(written: &str) -> Result<PathBuf, String> {
    let at = expanded(written)?;
    let said = shown(&at);
    usable(&at).map_err(|why| why.words(&said))?;
    config::change(|now| {
        now.projects_folder = Some(at.display().to_string());
        Ok(())
    })?;
    Ok(at)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn home(name: &str) -> PathBuf {
        let home = std::env::temp_dir().join(format!("airband-projects-{name}-{}", config::random_hex(4)));
        airband_io::files::make_folder(&home).unwrap();
        let home = airband_io::files::real_path(&home).unwrap();
        config::tests_home::set(home.clone());
        crate::vault::tests_folder::set(home.join(".vault"));
        home
    }

    #[test]
    fn the_folder_is_airband_in_his_home_until_he_sets_another_and_setting_it_makes_it() {
        let home = home("set");
        let cfg = config::load().unwrap();
        assert_eq!(folder(&cfg), home.join("airband"));
        assert!(!home.join("airband").exists(), "made only when first used");
        let at = set("~/code/new").unwrap();
        assert_eq!(at, home.join("code").join("new"));
        assert!(at.is_dir(), "made when set");
        assert_eq!(folder(&config::load().unwrap()), at);
        assert_eq!(shown(&at), if cfg!(windows) { r"~\code\new" } else { "~/code/new" });
        // nothing was left in it
        assert!(airband_io::files::entries(&at).unwrap().is_empty());
    }

    #[test]
    fn a_folder_that_is_not_a_whole_path_or_is_kept_from_programs_is_refused_and_nothing_is_set() {
        let home = home("refused");
        assert!(set("code/new").unwrap_err().contains("not a whole path"));
        assert!(set("~/a/../b").is_err());
        for kept in ["~/Documents/projects", "~/Desktop", "~/downloads/x"] {
            let said = set(kept).unwrap_err();
            assert!(said.contains("outside Documents, Desktop and iCloud"), "{kept}: {said}");
        }
        assert!(!home.join("Documents").exists(), "nothing made in one");
        assert_eq!(config::load().unwrap().projects_folder, None);
    }

    #[cfg(unix)]
    #[test]
    fn a_link_into_documents_is_found_by_where_it_really_is() {
        let home = home("linked");
        airband_io::files::make_folder(&home.join("Documents").join("work")).unwrap();
        std::os::unix::fs::symlink(home.join("Documents").join("work"), home.join("work")).unwrap();
        assert_eq!(kept_from(&home.join("work").join("projects")), Some(Kept::Protected));
        assert_eq!(kept_from(&home.join("elsewhere")), None);
    }

    #[test]
    fn either_slash_parts_a_path_he_wrote() {
        let home = home("slashes");
        assert_eq!(expanded("~").unwrap(), home);
        assert_eq!(expanded("~/a//b/").unwrap(), home.join("a").join("b"));
        #[cfg(windows)]
        assert_eq!(expanded("~\\a/b").unwrap(), home.join("a").join("b"));
        #[cfg(not(windows))]
        assert_eq!(expanded("/srv//work/").unwrap(), PathBuf::from("/srv/work"));
        #[cfg(windows)]
        assert_eq!(expanded("D:/work\\new").unwrap(), PathBuf::from(r"D:\work\new"));
    }

    #[cfg(unix)]
    #[test]
    fn a_folder_the_tower_cannot_write_in_is_refused_and_says_why() {
        use std::os::unix::fs::PermissionsExt;
        let home = home("unwritable");
        let shut = home.join("shut");
        airband_io::files::make_folder(&shut).unwrap();
        std::fs::set_permissions(&shut, std::fs::Permissions::from_mode(0o555)).unwrap();
        // run as root, nothing is refused: there is nothing to see then
        let root = unsafe { libc::geteuid() } == 0;
        let inside = usable(&shut.join("projects"));
        let itself = usable(&shut);
        std::fs::set_permissions(&shut, std::fs::Permissions::from_mode(0o755)).unwrap();
        if !root {
            assert_eq!(inside, Err(Unusable::NoAccess));
            assert_eq!(itself, Err(Unusable::NoAccess));
            let said = set(&shut.join("projects").display().to_string());
            assert!(said.is_ok(), "allowed again: {said:?}");
        }
        // a file where the folder would be
        airband_io::files::write_atomic(&home.join("file"), b"x").unwrap();
        assert_eq!(usable(&home.join("file")), Err(Unusable::NotAFolder));
        assert_eq!(usable(&home.join("file").join("below")), Err(Unusable::NotAFolder));
    }

    #[cfg(unix)]
    #[test]
    fn a_folder_on_a_disk_that_is_not_there_is_told_as_gone() {
        let _home = home("gone");
        let disk = if cfg!(target_os = "macos") { "/Volumes/airband-no-such-disk-7f3a/projects" } else { "/mnt/airband-no-such-disk-7f3a/projects" };
        assert_eq!(usable(Path::new(disk)), Err(Unusable::Gone));
        assert!(Unusable::Gone.words("/Volumes/x").contains("Plug its disk back in"));
    }

    #[test]
    fn what_the_system_said_is_read_by_its_kind_and_number() {
        use std::io::{Error, ErrorKind as K};
        #[cfg(target_os = "macos")]
        assert_eq!(Unusable::of(&Error::from_raw_os_error(libc::EPERM)), Unusable::Protected);
        #[cfg(unix)]
        {
            assert_eq!(Unusable::of(&Error::from_raw_os_error(libc::EACCES)), Unusable::NoAccess);
            assert_eq!(Unusable::of(&Error::from_raw_os_error(libc::EROFS)), Unusable::ReadOnly);
            assert_eq!(Unusable::of(&Error::from_raw_os_error(libc::ENOSPC)), Unusable::Full);
        }
        assert_eq!(Unusable::of(&Error::from(K::NotFound)), Unusable::Gone);
        assert_eq!(Unusable::of(&Error::from(K::StorageFull)), Unusable::Full);
        assert_eq!(Unusable::of(&Error::from(K::Interrupted)), Unusable::Other);
    }
}
