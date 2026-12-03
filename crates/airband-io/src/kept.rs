//! A file of ours, kept as JSON: read once when it is opened, saved again whole after each change. What happens
//! when it is damaged is decided here, once, for the tower, the phone and the relay:
//!
//! | what is found                         | what happens                                                        |
//! |---------------------------------------|---------------------------------------------------------------------|
//! | no file                               | [`Loaded::Fresh`]: the default, saved as usual                      |
//! | a file that is not the value          | moved aside beside it ([`Loaded::SetAside`]), the default in its place |
//! | one that cannot be moved aside        | left as it is ([`Loaded::LeftInPlace`]): every save is refused      |
//! | one a newer build kept (its `schema` is newer than this build reads) | left exactly as it is ([`Loaded::Newer`]): every save is refused; the caller says what it does instead |
//! | one that says it is another file (its `schema` names another) | not the value: moved aside, as above            |
//! | a read that fails (out of files, an error of the disk) | tried again twice; then left as it is, saves refused until it is read again and reads |
//!
//! [`Kept::change`] reads such a file again before each change. A [`Keeper`] holds no value to put what it reads
//! into, so its owner calls [`Keeper::read_again`] before a change and takes what comes back. So nothing kept is
//! ever lost by being taken for empty and written over. A file that is a link is written
//! where it points ([`crate::files`]).
//!
//! Every file is kept in one envelope: a JSON object whose `schema` is `airband.kept.<file>/<n>`
//! ([`Keepable`], on [`airband_core::schema::Speaks`]), beside the value's own fields. A file with no `schema` is
//! the shape from before versions, read as version 0, which is the shape version 1 has; a version older than the
//! one this build writes is read by [`Keepable::older`], next to the type. So an update never takes a file of
//! the build before it for damage, and an older build never writes over a newer one's file.
//!
//! [`Kept`] holds the value itself. [`Keeper`] is the same without it, for a value that lives inside something
//! else (the tower's state, a struct with more in it).
use crate::files::write_atomic;
use airband_core::schema::{Said, Versioned};
use serde::{Serialize, de::DeserializeOwned};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard};

/// What opening a kept file found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Loaded {
    /// Nothing was kept there yet.
    Fresh,
    /// What was kept, read whole.
    Read,
    /// What was there could not be read as what is kept there. It was moved aside, under
    /// `<name>.unreadable-<random>`, and saves go to the path as usual. `why` says where it went, for a log.
    SetAside { why: String },
    /// What was there could not be read, and is left as it is: every save is refused, so it can still be had back.
    LeftInPlace { why: String },
    /// What was there was kept by a newer build, as `version` of the file, which this build does not read. It is
    /// left exactly as it is and every save is refused: the value this opens with is not what is kept, and the
    /// caller says what it does instead.
    Newer { version: u32, why: String },
}

impl Loaded {
    /// What is worth a line in a log, when something was wrong.
    pub fn trouble(&self) -> Option<&str> {
        match self {
            Loaded::Fresh | Loaded::Read => None,
            Loaded::SetAside { why } | Loaded::LeftInPlace { why } | Loaded::Newer { why, .. } => Some(why),
        }
    }
}

/// A file of ours, kept in the envelope: its name and versions ([`Versioned`]: `airband.kept.<file>`, `oldest`
/// 0 for a file that was kept before versions), and how an older version is read. The value is kept as a JSON
/// object, with `schema` beside its fields.
pub trait Keepable: Versioned + Serialize + DeserializeOwned {
    /// The value, from what version `version` of the file held (`schema` taken out; 0 is a file from before
    /// versions), for a version older than [`airband_core::schema::Speaks::newest`]. Read as today's shape unless
    /// the type says otherwise, as it does once that version's shape differs.
    fn older(version: u32, kept: Value) -> serde_json::Result<Self> {
        let _ = version;
        serde_json::from_value(kept)
    }
}

/// `value` as its file holds it: its fields, with `schema` first.
pub fn encode<T: Keepable>(value: &T) -> Result<Vec<u8>, String> {
    let fields = match serde_json::to_value(value).map_err(|e| e.to_string())? {
        Value::Object(fields) => fields,
        _ => return Err(format!("{} is not kept as an object", T::SPEAKS.name)),
    };
    if fields.contains_key("schema") {
        return Err(format!("{} has a field of its own named schema", T::SPEAKS.name));
    }
    let mut kept = serde_json::Map::with_capacity(fields.len() + 1);
    kept.insert("schema".into(), Value::String(T::SPEAKS.schema()));
    kept.extend(fields);
    serde_json::to_vec(&Value::Object(kept)).map_err(|e| e.to_string())
}

/// What a file's bytes come to, for this build.
#[derive(Debug)]
pub enum Decoded<T> {
    /// The value, from a version this build reads.
    Value(T),
    /// A version newer than this build reads.
    Newer(u32),
    /// Not the value: why.
    Not(String),
}

/// Read a file's bytes as `T`.
pub fn decode<T: Keepable>(bytes: &[u8]) -> Decoded<T> {
    let kept: Value = match serde_json::from_slice(bytes) {
        Ok(kept) => kept,
        Err(e) => return Decoded::Not(e.to_string()),
    };
    let (version, body) = match kept {
        Value::Object(mut fields) => match fields.remove("schema") {
            None if !T::SPEAKS.reads(0) => return Decoded::Not(format!("it says no version, and {} began with versions", T::SPEAKS.name)),
            None => (0, Value::Object(fields)),
            Some(Value::String(said)) => match T::SPEAKS.read(&said) {
                Said::Speaks(version) => (version, Value::Object(fields)),
                Said::Newer(version) => return Decoded::Newer(version),
                Said::Older(_) => return Decoded::Not(format!("{said} is older than this build reads ({})", T::SPEAKS)),
                Said::Other => return Decoded::Not(format!("it says it is \"{said}\", not {}", T::SPEAKS)),
            },
            Some(_) => return Decoded::Not("its schema is not a name".into()),
        },
        // a file from before versions that was not an object (a list): the type's version 0 reads it
        _ if !T::SPEAKS.reads(0) => return Decoded::Not(format!("it says no version, and {} began with versions", T::SPEAKS.name)),
        bare => (0, bare),
    };
    let read = if version == T::SPEAKS.newest { serde_json::from_value(body) } else { T::older(version, body) };
    match read {
        Ok(value) => Decoded::Value(value),
        Err(e) => Decoded::Not(e.to_string()),
    }
}

/// What came of a save.
#[must_use = "a save that failed must be told"]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Saved {
    /// Written whole.
    Kept,
    /// This keeps nothing (a test, a host with no folder).
    Nowhere,
    /// Not written. `first` is true for the first failure since the last save that worked: the one to tell him.
    Failed { why: NotWritten, first: bool },
}

/// Why a save was not written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotWritten {
    /// The file there could not be read when it was opened (or was kept by a newer build), and nothing is written
    /// over it: `why` says what was wrong with it, for a log.
    InTheWay { why: String },
    /// The system would not write it: what kind of failure, and the system's own words with the file's path, for
    /// a log.
    Refused { kind: std::io::ErrorKind, detail: String },
}

impl std::fmt::Display for NotWritten {
    /// For a log: the file and the system's own words. Never for him.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            NotWritten::InTheWay { why } => write!(f, "{why}; nothing is written over it"),
            NotWritten::Refused { detail, .. } => f.write_str(detail),
        }
    }
}

impl Saved {
    /// Why, when this is the first failure in a row: what to tell, once.
    pub fn news(&self) -> Option<&NotWritten> {
        match self {
            Saved::Failed { why, first: true } => Some(why),
            _ => None,
        }
    }
    /// As a result, for a caller that tells every failure.
    pub fn into_result(self) -> Result<(), NotWritten> {
        match self {
            Saved::Kept | Saved::Nowhere => Ok(()),
            Saved::Failed { why, .. } => Err(why),
        }
    }
}

/// Why a kept file may not be written, and whether reading it again can change that.
#[derive(Debug, Clone)]
struct ReadOnly {
    why: String,
    /// The read itself failed (not what it held): it is read again before each save, and once it reads, saves go on.
    read_failed: bool,
}

/// Where a kept value is saved, and whether it may be.
#[derive(Debug, Default)]
pub struct Keeper {
    path: Option<PathBuf>,
    /// Why nothing may be written there: what is there could not be read, and is still there.
    read_only: Mutex<Option<ReadOnly>>,
    failing: AtomicBool,
}

impl Keeper {
    /// Open the file at `path` (none: keep nothing), with the value it holds: the default when there is none or
    /// it cannot be read.
    /// One a newer build kept ([`Loaded::Newer`]) opens with the default too: it is not what is kept, and the
    /// caller says what it does instead.
    pub fn open<T: Keepable + Default>(path: Option<PathBuf>) -> (T, Keeper, Loaded) {
        let Some(at) = path.clone() else { return (T::default(), Keeper::default(), Loaded::Fresh) };
        let (value, loaded, read_only) = load(&at);
        (value.unwrap_or_default(), Keeper { path, read_only: Mutex::new(read_only), failing: AtomicBool::new(false) }, loaded)
    }
    /// One that keeps nothing.
    pub fn nowhere() -> Keeper {
        Keeper::default()
    }
    /// Save `value`, whole or not at all.
    pub fn save<T: Keepable>(&self, value: &T) -> Saved {
        let Some(path) = &self.path else { return Saved::Nowhere };
        // a file that could not be read and has since gone holds nothing to lose
        let mut read_only = self.read_only.lock().unwrap_or_else(|e| e.into_inner());
        if read_only.as_ref().is_some_and(|r| r.read_failed) && matches!(crate::files::link_metadata(path), Err(e) if e.kind() == std::io::ErrorKind::NotFound) {
            *read_only = None;
        }
        let done = match read_only.as_ref() {
            Some(r) => Err(NotWritten::InTheWay { why: r.why.clone() }),
            None => encode(value)
                .map_err(std::io::Error::other)
                .and_then(|bytes| write_atomic(path, bytes))
                .map_err(|e| NotWritten::Refused { kind: e.kind(), detail: format!("{} could not be written ({e})", path.display()) }),
        };
        match done {
            Ok(()) => {
                self.failing.store(false, Ordering::SeqCst);
                Saved::Kept
            }
            Err(why) => Saved::Failed { why, first: !self.failing.swap(true, Ordering::SeqCst) },
        }
    }
    /// Where it is kept.
    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }
    /// When the file could not be read, read it again: what it holds now, once it can be read (`Some(None)` when
    /// it is gone or was set aside), and saves may go on. `None` while it still cannot be, or when it was read
    /// at the start. A holder of a bare `Keeper` calls this before each change and makes the change to what it
    /// gives, as [`Kept::change`] does.
    pub fn read_again<T: Keepable>(&self) -> Option<Option<T>> {
        let path = self.path.as_deref()?;
        let mut read_only = self.read_only.lock().unwrap_or_else(|e| e.into_inner());
        if !read_only.as_ref().is_some_and(|r| r.read_failed) {
            return None;
        }
        let (value, _, now) = load(path);
        *read_only = now;
        read_only.is_none().then_some(value)
    }
}


/// A kept value and its file.
#[derive(Debug, Default)]
pub struct Kept<T> {
    keeper: Keeper,
    value: Mutex<T>,
}

impl<T: Keepable + Default> Kept<T> {
    /// Open the file at `path` (none: keep nothing).
    pub fn open(path: Option<PathBuf>) -> (Kept<T>, Loaded) {
        let (value, keeper, loaded) = Keeper::open(path);
        (Kept { keeper, value: Mutex::new(value) }, loaded)
    }
    /// One that keeps nothing, holding `value`.
    pub fn nowhere(value: T) -> Kept<T> {
        Kept { keeper: Keeper::nowhere(), value: Mutex::new(value) }
    }
    /// The value, to read.
    pub fn get(&self) -> MutexGuard<'_, T> {
        self.value.lock().unwrap_or_else(|e| e.into_inner())
    }
    /// Change the value and save it, under one lock so two changes are never saved out of order.
    pub fn change<R>(&self, f: impl FnOnce(&mut T) -> R) -> (R, Saved) {
        let mut value = self.get();
        // a file that could not be read is read again first; what it holds is what the change is made to
        if let Some(found) = self.keeper.read_again::<T>() {
            *value = found.unwrap_or_default();
        }
        let out = f(&mut value);
        let saved = self.keeper.save(&*value);
        (out, saved)
    }
    /// Where it is kept.
    pub fn path(&self) -> Option<&Path> {
        self.keeper.path()
    }
}

/// What a file holds, for a reader that reads it again each time under a lock of its own (the relay's
/// folder store): a file that is not there is `Ok(None)`; one that cannot be read or is not the value is an
/// error saying why, so nothing writes over it as if it had been empty. One a newer build kept is an error too, so
/// its writer writes nothing over it. Nothing is moved.
pub fn read<T: Keepable>(path: &Path) -> Result<Option<T>, String> {
    parsed(path, read_trying(path))
}

/// Keep a value as JSON at `path`, whole or not at all, for a writer that read it with [`read`].
pub fn save<T: Keepable>(path: &Path, value: &T) -> std::io::Result<()> {
    write_atomic(path, encode(value).map_err(std::io::Error::other)?)
}

/// The value at `path` and what was found. Only a file that was read and is not the value is moved aside; a
/// read that failed leaves the file where it is.
fn load<T: Keepable>(path: &Path) -> (Option<T>, Loaded, Option<ReadOnly>) {
    let bytes = match read_trying(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return (None, Loaded::Fresh, None),
        Err(e) => {
            let why = format!("{} cannot be read ({e}) and is left as it is", path.display());
            return (None, Loaded::LeftInPlace { why: why.clone() }, Some(ReadOnly { why, read_failed: true }));
        }
        Ok(bytes) => bytes,
    };
    let why = match decode(&bytes) {
        Decoded::Value(value) => return (Some(value), Loaded::Read, None),
        Decoded::Newer(version) => {
            let why = format!("{} was kept by a newer build ({}) and is left as it is", path.display(), T::SPEAKS.at(version));
            return (None, Loaded::Newer { version, why: why.clone() }, Some(ReadOnly { why, read_failed: false }));
        }
        Decoded::Not(e) => format!("{} is not what was kept there ({e})", path.display()),
    };
    // a link stays where it is: the file it points at is what is set aside, so saves go on through the link
    let file = match crate::files::link_metadata(path) {
        Ok(m) if m.file_type().is_symlink() => crate::files::real_path(path).unwrap_or_else(|_| path.to_path_buf()),
        _ => path.to_path_buf(),
    };
    let name = file.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let aside = file.with_file_name(format!("{name}.unreadable-{}", airband_core::encode::random_hex(4)));
    match crate::files::move_to(&file, &aside) {
        Ok(()) => (None, Loaded::SetAside { why: format!("{why}; it was kept as {}", aside.display()) }, None),
        Err(e) => {
            let why = format!("{why}; it could not be moved aside ({e}) and is left as it is");
            (None, Loaded::LeftInPlace { why: why.clone() }, Some(ReadOnly { why, read_failed: false }))
        }
    }
}

/// Is this a failure that passes: the read was interrupted, or the system had no file to give for a moment?
fn brief(e: &std::io::Error) -> bool {
    use std::io::ErrorKind::{Interrupted, TimedOut, WouldBlock};
    #[cfg(unix)]
    if matches!(e.raw_os_error(), Some(libc::EMFILE | libc::ENFILE | libc::EAGAIN)) {
        return true;
    }
    matches!(e.kind(), Interrupted | WouldBlock | TimedOut)
}

fn read_trying(path: &Path) -> std::io::Result<Vec<u8>> {
    trying(|| crate::files::read_bytes(path)?.ok_or_else(|| std::io::ErrorKind::NotFound.into()))
}

/// `bytes`, with a brief failure tried twice more, a moment apart.
fn trying(mut bytes: impl FnMut() -> std::io::Result<Vec<u8>>) -> std::io::Result<Vec<u8>> {
    /// How many more times a brief failure is tried, and the moment between: longer each time.
    const AGAIN: u64 = 2;
    const APART_MS: u64 = 20;
    let mut tries = 0;
    loop {
        match bytes() {
            Err(e) if brief(&e) && tries < AGAIN => {
                tries += 1;
                std::thread::sleep(std::time::Duration::from_millis(APART_MS * tries));
            }
            got => return got,
        }
    }
}

fn parsed<T: Keepable>(path: &Path, got: std::io::Result<Vec<u8>>) -> Result<Option<T>, String> {
    match got {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("{} cannot be read: {e}", path.display())),
        Ok(bytes) => match decode(&bytes) {
            Decoded::Value(value) => Ok(Some(value)),
            Decoded::Newer(version) => Err(format!("{} was kept by a newer build ({}); nothing is written over it", path.display(), T::SPEAKS.at(version))),
            Decoded::Not(e) => Err(format!("{} is not what was kept there: {e}", path.display())),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::folder;
    use airband_core::schema::Speaks;

    /// A file kept before versions as a bare list, and since as `{"schema": …, "marks": […]}`.
    #[derive(Debug, Default, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
    struct Marks {
        marks: Vec<u32>,
    }
    impl Versioned for Marks {
        const SPEAKS: Speaks = Speaks { name: "airband.kept.marks", oldest: 0, newest: 1 };
    }
    impl Keepable for Marks {
        fn older(_: u32, kept: Value) -> serde_json::Result<Self> {
            Ok(Marks { marks: serde_json::from_value(kept)? })
        }
    }
    fn marks(m: &[u32]) -> String {
        format!("{{\"schema\":\"airband.kept.marks/1\",\"marks\":{}}}", serde_json::to_string(m).unwrap())
    }

    #[cfg(unix)]
    #[test]
    fn a_file_that_could_not_be_read_is_written_again_once_it_reads() {
        use std::os::unix::fs::PermissionsExt;
        let dir = folder();
        let file = dir.join("marks.json");
        std::fs::write(&file, "[7]").unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o000)).unwrap();
        let (kept, loaded) = Kept::<Marks>::open(Some(file.clone()));
        if !matches!(loaded, Loaded::LeftInPlace { .. }) {
            return; // run as a user who reads anything: nothing to show
        }
        assert!(matches!(kept.change(|v| v.marks.push(1)).1, Saved::Failed { .. }));
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600)).unwrap();
        assert_eq!(kept.change(|v| v.marks.push(1)).1, Saved::Kept);
        assert_eq!(std::fs::read_to_string(&file).unwrap(), marks(&[7, 1]));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn a_keepers_owner_reads_again_what_could_not_be_read_and_only_then_may_save() {
        // K-B1: a Keeper stayed read-only for good after one failed read
        use std::os::unix::fs::PermissionsExt;
        let dir = folder();
        let file = dir.join("marks.json");
        std::fs::write(&file, "[7]").unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o000)).unwrap();
        let (value, keeper, loaded) = Keeper::open::<Marks>(Some(file.clone()));
        if !matches!(loaded, Loaded::LeftInPlace { .. }) {
            return; // run as a user who reads anything: nothing to show
        }
        assert!(value.marks.is_empty());
        assert_eq!(keeper.read_again::<Marks>(), None, "still cannot be read");
        assert!(matches!(keeper.save(&Marks { marks: vec![1] }), Saved::Failed { .. }));
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600)).unwrap();
        let mut value = keeper.read_again::<Marks>().unwrap().unwrap_or_default();
        assert_eq!(value.marks, [7]);
        value.marks.push(1);
        assert_eq!(keeper.save(&value), Saved::Kept);
        assert_eq!(std::fs::read_to_string(&file).unwrap(), marks(&[7, 1]));
        // once it has read, there is nothing to read again
        assert_eq!(keeper.read_again::<Marks>(), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn a_damaged_file_behind_a_link_is_set_aside_and_the_link_stays() {
        let dir = folder();
        let real = dir.join("real.json");
        std::fs::write(&real, "{ half").unwrap();
        let link = dir.join("marks.json");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        let (kept, loaded) = Kept::<Marks>::open(Some(link.clone()));
        assert!(matches!(loaded, Loaded::SetAside { .. }), "{loaded:?}");
        assert!(std::fs::symlink_metadata(&link).unwrap().file_type().is_symlink());
        assert_eq!(kept.change(|v| v.marks.push(2)).1, Saved::Kept);
        assert_eq!(std::fs::read_to_string(&real).unwrap(), marks(&[2]));
        assert!(std::fs::read_dir(&dir).unwrap().flatten().any(|e| e.file_name().to_string_lossy().starts_with("real.json.unreadable-")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_value_comes_back_as_it_went_in_and_no_file_is_fresh() {
        let dir = folder();
        let file = dir.join("deep").join("marks.json");
        let (kept, loaded) = Kept::<Marks>::open(Some(file.clone()));
        assert_eq!(loaded, Loaded::Fresh);
        assert_eq!(kept.change(|v| v.marks.push(1)).1, Saved::Kept);
        let (again, loaded) = Kept::<Marks>::open(Some(file));
        assert_eq!((loaded, again.get().marks.clone()), (Loaded::Read, vec![1]));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_file_that_is_not_the_value_is_moved_aside_and_the_next_save_leaves_it_alone() {
        let dir = folder();
        let half = dir.join("half.json");
        std::fs::write(&half, "[1, 2").unwrap();
        let (kept, loaded) = Kept::<Marks>::open(Some(half.clone()));
        assert!(matches!(loaded, Loaded::SetAside { .. }), "{loaded:?}");
        assert!(!half.exists());
        assert_eq!(kept.change(|v| v.marks.push(9)).1, Saved::Kept);
        let aside: Vec<_> = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.path()).filter(|p| p != &half).collect();
        assert_eq!(aside.len(), 1);
        assert_eq!(std::fs::read_to_string(&aside[0]).unwrap(), "[1, 2");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn one_that_cannot_be_moved_aside_is_left_and_every_save_is_refused_and_told_once() {
        use std::os::unix::fs::PermissionsExt;
        let dir = folder();
        let file = dir.join("half.json");
        std::fs::write(&file, "[1,").unwrap();
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o500)).unwrap();
        let (kept, loaded) = Kept::<Marks>::open(Some(file.clone()));
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).unwrap();
        assert!(matches!(loaded, Loaded::LeftInPlace { .. }), "{loaded:?}");
        let first = kept.change(|v| v.marks.push(1)).1;
        let second = kept.change(|v| v.marks.push(2)).1;
        let left = std::fs::read_to_string(&file).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(first.news().is_some() && second.news().is_none(), "{first:?} {second:?}");
        assert_eq!(left, "[1,");
    }

    #[cfg(unix)]
    #[test]
    fn a_read_that_fails_for_a_moment_is_tried_again_and_one_that_goes_on_failing_sets_nothing_aside() {
        let mut first = true;
        let got = trying(|| if std::mem::take(&mut first) { Err(std::io::Error::from_raw_os_error(libc::EMFILE)) } else { Ok(b"[7]".to_vec()) });
        assert_eq!(got.unwrap(), b"[7]");
        // a file that cannot be read at all (here, a folder by that name) is left where it is, never set aside
        let dir = folder();
        let file = dir.join("marks.json");
        std::fs::create_dir_all(&file).unwrap();
        let (kept, loaded) = Kept::<Marks>::open(Some(file.clone()));
        assert!(matches!(loaded, Loaded::LeftInPlace { .. }), "{loaded:?}");
        assert!(matches!(kept.change(|_| ()).1, Saved::Failed { .. }));
        assert!(file.is_dir());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_save_that_works_again_is_told_again_when_it_next_fails() {
        let dir = folder();
        let file = dir.join("in").join("marks.json");
        let (kept, _) = Kept::<Marks>::open(Some(file.clone()));
        // a file where its folder should be: saves fail
        std::fs::write(dir.join("in"), b"").unwrap();
        assert!(kept.change(|_| ()).1.news().is_some());
        assert!(kept.change(|_| ()).1.news().is_none());
        std::fs::remove_file(dir.join("in")).unwrap();
        assert_eq!(kept.change(|_| ()).1, Saved::Kept);
        std::fs::write(dir.join("in.tmp"), b"").unwrap();
        std::fs::remove_dir_all(dir.join("in")).unwrap();
        std::fs::write(dir.join("in"), b"").unwrap();
        assert!(kept.change(|_| ()).1.news().is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn one_that_keeps_nothing_saves_nowhere_and_read_takes_nothing_for_empty() {
        assert_eq!(Kept::nowhere(Marks { marks: vec![1] }).change(|v| v.marks.push(2)).1, Saved::Nowhere);
        let dir = folder();
        assert_eq!(read::<Marks>(&dir.join("none.json")), Ok(None));
        std::fs::write(dir.join("half.json"), "[1").unwrap();
        assert!(read::<Marks>(&dir.join("half.json")).is_err());
        assert!(dir.join("half.json").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_file_from_before_versions_is_read_as_version_0_and_saved_in_the_envelope() {
        let dir = folder();
        let file = dir.join("marks.json");
        std::fs::write(&file, "[7]").unwrap();
        let (kept, loaded) = Kept::<Marks>::open(Some(file.clone()));
        assert_eq!((loaded, kept.get().marks.clone()), (Loaded::Read, vec![7]));
        assert_eq!(kept.change(|v| v.marks.push(1)).1, Saved::Kept);
        assert_eq!(std::fs::read_to_string(&file).unwrap(), marks(&[7, 1]));
        // and the envelope reads back as written
        assert_eq!(read::<Marks>(&file), Ok(Some(Marks { marks: vec![7, 1] })));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_file_a_newer_build_kept_is_left_exactly_as_it_is_and_every_save_is_refused() {
        let dir = folder();
        let file = dir.join("marks.json");
        let newer = r#"{"schema":"airband.kept.marks/2","marks":{"shape":"new"}}"#;
        std::fs::write(&file, newer).unwrap();
        let (kept, loaded) = Kept::<Marks>::open(Some(file.clone()));
        assert!(matches!(loaded, Loaded::Newer { version: 2, .. }), "{loaded:?}");
        assert!(matches!(kept.change(|v| v.marks.push(1)).1, Saved::Failed { .. }));
        let (_, keeper, _) = Keeper::open::<Marks>(Some(file.clone()));
        assert_eq!(keeper.read_again::<Marks>(), None);
        assert!(matches!(keeper.save(&Marks::default()), Saved::Failed { .. }));
        // read alone says so, and nothing is moved
        assert!(read::<Marks>(&file).is_err());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), newer);
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_file_that_says_it_is_another_is_not_the_value() {
        let dir = folder();
        let file = dir.join("marks.json");
        std::fs::write(&file, r#"{"schema":"airband.kept.colours/1","marks":[1]}"#).unwrap();
        let (kept, loaded) = Kept::<Marks>::open(Some(file.clone()));
        assert!(matches!(loaded, Loaded::SetAside { .. }), "{loaded:?}");
        assert!(kept.get().marks.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
