//! The files the phone keeps, through `airband_io::kept`: what happens to one that is damaged is decided there,
//! once (set aside, or left as it is with every save refused). This says so in the device's log, and puts a save
//! that failed in words for him. Each file is kept in the one envelope (`airband_io::kept::Keepable`), under
//! `airband.kept.<file>`; one a newer build of the app kept (the notification extension mid-update) is left as it
//! is, and he is told so.
use airband_io::kept::{Keepable, Keeper, Loaded, NotWritten, Saved};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use crate::engines::DeviceKind;

/// The file `name` in the host's folder `dir`: none when the host keeps nothing (a test).
pub(crate) fn file(dir: &str, name: &str) -> Option<PathBuf> {
    (!dir.is_empty()).then(|| Path::new(dir).join(name))
}

/// What `path` holds, or the default, and where to keep it. One that could not be read is told in the log, and
/// in words for him naming `what` it held: the caller tells him once.
pub(crate) fn open<T: Keepable + Default>(path: Option<PathBuf>, what: &str) -> (T, Keeper, Option<Damaged>) {
    let (value, keeper, _, told) = opened(path, what);
    (value, keeper, told)
}

/// The same, with what was found: for a file whose value starts otherwise when nothing was kept yet
/// ([`Loaded::Fresh`]) than when what was kept is not known.
pub(crate) fn opened<T: Keepable + Default>(path: Option<PathBuf>, what: &str) -> (T, Keeper, Loaded, Option<Damaged>) {
    let (value, keeper, loaded) = Keeper::open(path);
    if let Some(trouble) = loaded.trouble() {
        crate::log::line(trouble);
    }
    let told = damaged(&loaded, what);
    (value, keeper, loaded, told)
}

/// A file that could not be read, and what came of it: told to him once, in words for the device it is on
/// ([`Damaged::told`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Damaged {
    came: Came,
    /// What it held, as he knows it.
    what: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Came {
    SetAside,
    LeftInPlace,
    Newer,
}

impl Damaged {
    /// In words for him, on this kind of device.
    pub(crate) fn told(&self, on: DeviceKind) -> String {
        let (what, this) = (&self.what, on.this());
        match self.came {
            Came::SetAside => format!("{what} could not be read on {this}, so it starts fresh. The old copy is kept."),
            Came::LeftInPlace => format!("{what} could not be read on {this}. Nothing new is kept until it can be."),
            Came::Newer => format!("{what} was kept by a newer airband. Update this app to keep anything new."),
        }
    }
}

/// What came of a file that could not be read, for him. Nothing when it read, or was not there yet.
pub(crate) fn damaged(loaded: &Loaded, what: &str) -> Option<Damaged> {
    let came = match loaded {
        Loaded::Fresh | Loaded::Read => return None,
        Loaded::SetAside { .. } => Came::SetAside,
        Loaded::LeftInPlace { .. } => Came::LeftInPlace,
        Loaded::Newer { .. } => Came::Newer,
    };
    Some(Damaged { came, what: what.into() })
}

/// How a kept value takes back what its file held once the file can be read again: `self` is what the file
/// holds, `since` what was changed in memory while it could not be read. The one policy for every file the
/// phone keeps: what the file held is taken, and nothing changed meanwhile is lost; each kind says how the
/// two are put together.
pub(crate) trait Rejoin: Default {
    fn rejoin(&mut self, since: Self);
}

/// A file that could not be read when it was opened, read again now that it may be: what it holds is taken,
/// with what changed meanwhile joined to it ([`Rejoin`]), so the change about to be made is made to both and
/// nothing is written over. Called before each change of a bare [`Keeper`]'s value.
pub(crate) fn again<T: Keepable + Rejoin>(keeper: &Keeper, value: &mut T) {
    again_as::<T, T>(keeper, value, Option::unwrap_or_default);
}

/// The same, for a file kept as `F` and held as `T`: `read` makes what the file holds (nothing when it has
/// gone) into the value it is held as.
pub(crate) fn again_as<F: Keepable, T: Rejoin>(keeper: &Keeper, value: &mut T, read: impl FnOnce(Option<F>) -> T) {
    if let Some(found) = keeper.read_again::<F>() {
        let since = std::mem::take(value);
        *value = read(found);
        value.rejoin(since);
    }
}

/// A file the phone keeps one value in, kept again and again as the value changes (the chat, the team
/// colours, what he has read). The value is held under a lock of its owner's; a save is taken as a copy under
/// that lock ([`File::save`]) and written once the lock is let go ([`Save::write`]), so nothing waits on the
/// disk while it holds the lock. Saves are written in the order they were taken: one older than the copy last
/// written is not written over it.
pub(crate) struct File<T> {
    keeper: Arc<Keeper>,
    /// What a save that failed costs him, in words for him.
    lost: &'static str,
    /// How many saves have been taken: each is numbered under the value's lock.
    taken: std::sync::atomic::AtomicU64,
    /// The number of the newest save written, held while one is written.
    written: Arc<Mutex<u64>>,
    /// What he is to be told about the file when it is first opened: it could not be read.
    pub(crate) opened: Option<Damaged>,
    of: std::marker::PhantomData<fn() -> T>,
}

impl<T> Default for File<T> {
    /// One that keeps nothing (a test, a host with no folder).
    fn default() -> Self {
        File::of(Keeper::nowhere(), "", None)
    }
}

impl<T> File<T> {
    fn of(keeper: Keeper, lost: &'static str, opened: Option<Damaged>) -> Self {
        File { keeper: Arc::new(keeper), lost, taken: Default::default(), written: Arc::default(), opened, of: std::marker::PhantomData }
    }
    /// Where it is kept.
    pub(crate) fn path(&self) -> Option<&Path> {
        self.keeper.path()
    }
}

impl<T: Keepable + Default> File<T> {
    /// The file `name` in `dir`, with the value it holds, or the default. `what` names what it holds for him
    /// when it could not be read; `lost` says what a save that failed costs him.
    pub(crate) fn open(dir: &str, name: &str, what: &str, lost: &'static str) -> (T, File<T>) {
        let (value, file, _) = File::opened(dir, name, what, lost);
        (value, file)
    }
    /// The file at `path` (none: one that keeps nothing), with the value it holds, or the default.
    pub(crate) fn at(path: Option<PathBuf>, what: &str, lost: &'static str) -> (T, File<T>) {
        let (value, keeper, _, opened) = opened(path, what);
        (value, File::of(keeper, lost, opened))
    }
    /// The same, with what was found: for a value that starts otherwise when nothing was kept yet.
    pub(crate) fn opened(dir: &str, name: &str, what: &str, lost: &'static str) -> (T, File<T>, Loaded) {
        let (value, keeper, loaded, opened) = opened(file(dir, name), what);
        (value, File::of(keeper, lost, opened), loaded)
    }
}

impl<T: Keepable + Send + 'static> File<T> {
    /// A save of `value` as it is now, to write once its lock is let go. Taken after every change.
    pub(crate) fn save(&self, value: &T) -> Save
    where
        T: Clone,
    {
        self.save_as(value.clone())
    }
    /// A save of `value`, made under the lock of what it was made from.
    pub(crate) fn save_as(&self, value: T) -> Save {
        let number = self.taken.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
        let (keeper, written) = (self.keeper.clone(), self.written.clone());
        let write = move || {
            let mut written = written.lock().unwrap_or_else(|e| e.into_inner());
            // a newer save of the same file has been written already, and holds this change too
            if *written > number {
                return Saved::Kept;
            }
            *written = number;
            keeper.save(&value)
        };
        Save { write: Box::new(write), lost: self.lost }
    }
}

impl<T: Keepable + Rejoin> File<T> {
    /// Before a change: a file that could not be read when it was opened is read again, and what it holds is
    /// taken with what changed meanwhile ([`again`]).
    pub(crate) fn again(&self, value: &mut T) {
        again(&self.keeper, value);
    }
}

impl<T: Keepable> File<T> {
    /// The same, for a value that is held otherwise than the file holds it ([`again_as`]).
    pub(crate) fn again_as<H: Rejoin>(&self, value: &mut H, read: impl FnOnce(Option<T>) -> H) {
        again_as(&self.keeper, value, read);
    }
}

/// A copy of a kept value, taken under its lock, to write after ([`File::save`]).
#[must_use = "a save is written once the lock is let go"]
pub(crate) struct Save {
    write: Box<dyn FnOnce() -> Saved + Send>,
    lost: &'static str,
}

impl Save {
    /// Write it, unless a newer save of the same file has been written already. What came of it.
    pub(crate) fn saved(self) -> Saved {
        (self.write)()
    }
    /// Write it: the words to tell him when this is the first save in a row that could not be kept, on this
    /// kind of device.
    pub(crate) fn write(self, on: DeviceKind) -> Option<String> {
        crate::desk::not_held("a kept file's write");
        let lost = self.lost;
        told(self.saved(), lost, on)
    }
}

/// Why something could not be kept, as he is told it. What the system said, with the file's path, goes to the
/// log only.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Unkept {
    /// The phone is out of room.
    NoRoom,
    /// The system would not let the app write there.
    NotAllowed,
    /// The copy already there could not be read, or a newer build kept it, so nothing is written over it.
    InTheWay,
    /// Anything else the system said.
    Other,
}

impl Unkept {
    /// By the kind of failure the system gave.
    pub(crate) fn of_kind(kind: std::io::ErrorKind) -> Unkept {
        use std::io::ErrorKind::*;
        match kind {
            StorageFull | QuotaExceeded => Unkept::NoRoom,
            PermissionDenied | ReadOnlyFilesystem => Unkept::NotAllowed,
            _ => Unkept::Other,
        }
    }
    /// Why a save was not written.
    pub(crate) fn of(why: &NotWritten) -> Unkept {
        match why {
            NotWritten::InTheWay { .. } => Unkept::InTheWay,
            NotWritten::Refused { kind, .. } => Unkept::of_kind(*kind),
        }
    }
    /// In words for him, on this kind of device.
    pub(crate) fn said(self, on: DeviceKind) -> String {
        let this = on.this_capital();
        match self {
            Unkept::NoRoom => format!("{this} could not keep it: it is out of room."),
            Unkept::NotAllowed => format!("{this} could not keep it: the app may not write to its folder."),
            Unkept::InTheWay => format!("{this} could not keep it: the copy already there could not be read."),
            Unkept::Other => format!("{this} could not keep it."),
        }
    }
}

/// The words for him when a save failed. What the system said goes to the log.
pub(crate) fn not_kept(why: &NotWritten, on: DeviceKind) -> String {
    crate::log::line(why);
    Unkept::of(why).said(on)
}

/// The same, for a file the phone could not open or write to as it went.
pub(crate) fn not_kept_io(e: &std::io::Error, on: DeviceKind) -> String {
    crate::log::line(format_args!("a file could not be written ({e})"));
    Unkept::of_kind(e.kind()).said(on)
}

/// For a file kept again and again (the saved chat, the team colours, what he has read): the words to tell him
/// when this save is the first in a row to fail, with `lost`, what that costs him.
pub(crate) fn told(saved: Saved, lost: &str, on: DeviceKind) -> Option<String> {
    saved.news().map(|why| format!("{} {lost}", not_kept(why, on)))
}

/// For a save he asked for: Err in words for him whenever it failed.
pub(crate) fn said(saved: Saved, on: DeviceKind) -> Result<(), String> {
    saved.into_result().map_err(|why| not_kept(&why, on))
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn on_a_mac_what_could_not_be_read_or_kept_is_said_as_this_mac() {
        let set_aside = damaged(&Loaded::SetAside { why: String::new() }, "This computer\u{2019}s chat").unwrap();
        assert_eq!(set_aside.told(DeviceKind::Phone), "This computer\u{2019}s chat could not be read on this phone, so it starts fresh. The old copy is kept.");
        assert_eq!(set_aside.told(DeviceKind::Mac), "This computer\u{2019}s chat could not be read on this Mac, so it starts fresh. The old copy is kept.");
        assert_eq!(Unkept::NoRoom.said(DeviceKind::Phone), "This phone could not keep it: it is out of room.");
        assert_eq!(Unkept::NoRoom.said(DeviceKind::Mac), "This Mac could not keep it: it is out of room.");
    }

    #[test]
    fn an_unreadable_file_that_cannot_be_moved_aside_is_never_saved_over() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("airband-kept-{}", airband_core::encode::random_hex(4)));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("radio.json");
        std::fs::write(&file, b"{ half written").unwrap();
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o555)).unwrap();
        let (got, keeper, told): (crate::AnswerSets, _, _) = open(Some(file.clone()), "Test");
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).unwrap();
        let saved = said(keeper.save(&crate::AnswerSets { rev: 1, sets: vec![vec!["new".to_string()]] }), DeviceKind::Phone);
        let left = std::fs::read(&file).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(got, crate::AnswerSets::default());
        assert!(told.is_some_and(|t| t.told(DeviceKind::Phone).contains("Nothing new is kept")), "he is not told");
        assert!(saved.is_err(), "it was saved over");
        assert_eq!(left, b"{ half written");
    }

    #[test]
    fn the_phone_stores_take_a_file_that_could_not_be_read_once_it_can_be() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("airband-kept-{}", airband_core::encode::random_hex(4)));
        std::fs::create_dir_all(&dir).unwrap();
        let chat = dir.join("radio.json");
        let colours = dir.join("colours.json");
        std::fs::write(&chat, br#"{"outbox":[],"history":[],"after":7,"radio":"kept"}"#).unwrap();
        std::fs::write(&colours, br#"{"shop":3}"#).unwrap();
        // unreadable as the app opens: nothing is taken for empty
        for f in [&chat, &colours] {
            std::fs::set_permissions(f, std::fs::Permissions::from_mode(0o000)).unwrap();
        }
        let store = crate::store::Store::open(dir.to_str().unwrap(), None);
        let mut paint = crate::desk::colours::Colours::open(dir.to_str().unwrap(), 6);
        assert_eq!(store.saved.lock().unwrap().radio, "");
        for f in [&chat, &colours] {
            std::fs::set_permissions(f, std::fs::Permissions::from_mode(0o600)).unwrap();
        }
        // readable again: the next change is made to what it holds, and it is saved
        store.change(|s| s.rev = 9);
        // (the chat is written by its own thread, a moment later: wait for it)
        store.settle();
        let _ = paint.see(["garden".to_string()]).map(|s| s.write(crate::engines::DeviceKind::Phone));
        let saved: serde_json::Value = serde_json::from_slice(&std::fs::read(&chat).unwrap()).unwrap();
        let painted = (paint.of("shop"), paint.of("garden").is_some());
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!((saved["radio"].as_str(), saved["after"].as_u64(), saved["rev"].as_u64()), (Some("kept"), Some(7), Some(9)));
        assert_eq!(painted, (Some(3), true));
    }
}
