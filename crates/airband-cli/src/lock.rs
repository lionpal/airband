//! One thing at a time: across every airband process on this computer, by a lock file (`take`), and across the
//! threads of one process, by a mutex (`held`). A lock file that cannot be taken is an error: the work is never
//! done without it.

use std::path::Path;
use std::sync::{Mutex, MutexGuard, PoisonError, RwLock, RwLockReadGuard, RwLockWriteGuard};

/// What a mutex holds, held. The one policy for every mutex of this program's: a thread that panicked while it
/// held one has left what it holds as it was at that moment, every change to it made whole or not begun (each
/// is one assignment, or a change to one collection), so the next holder takes it as it is and goes on. A
/// panic is never passed on to every thread that comes after it.
pub(crate) fn held<T: ?Sized>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What a read-write lock holds, held to look at, by the same policy as [`held`].
pub(crate) fn read<T: ?Sized>(m: &RwLock<T>) -> RwLockReadGuard<'_, T> {
    m.read().unwrap_or_else(PoisonError::into_inner)
}

/// What a read-write lock holds, held to change, by the same policy as [`held`].
pub(crate) fn write<T: ?Sized>(m: &RwLock<T>) -> RwLockWriteGuard<'_, T> {
    m.write().unwrap_or_else(PoisonError::into_inner)
}

/// Held while the work runs; let go when dropped.
pub(crate) type Held = airband_io::files::Lock;

/// Wait for the lock at `path` and hold it.
pub(crate) fn take(path: &Path) -> Result<Held, String> {
    airband_io::files::lock(path).map_err(|e| format!("cannot take the lock {}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mutex_a_panicking_thread_held_is_held_again_as_it_was_left() {
        let m = std::sync::Arc::new(Mutex::new(vec![1]));
        let m2 = m.clone();
        std::thread::spawn(move || {
            let mut v = m2.lock().unwrap();
            v.push(2);
            panic!("while holding it");
        })
        .join()
        .unwrap_err();
        assert!(m.is_poisoned());
        assert_eq!(*held(&m), [1, 2]);
    }

    #[test]
    fn a_lock_is_held_until_it_is_let_go_and_one_that_cannot_be_opened_is_an_error() {
        let dir = std::env::temp_dir().join(format!("airband-lock-{}", std::process::id()));
        let path = dir.join("one.lock");
        let held = take(&path).unwrap();
        // while it is held, the system says another may not have it: asked, never waited for
        let other = std::fs::File::options().write(true).open(&path).unwrap();
        assert!(matches!(other.try_lock(), Err(std::fs::TryLockError::WouldBlock)), "a second waits while the first holds it");
        drop(held);
        other.try_lock().expect("and has it once it is let go");
        drop(other);
        take(&path).expect("and it can be taken again once that one is let go too");
        // a lock whose folder is a file cannot be made: an error, not work done without it
        std::fs::write(dir.join("file"), "").unwrap();
        assert!(take(&dir.join("file").join("x.lock")).is_err());
        std::fs::remove_dir_all(&dir).ok();
    }
}
