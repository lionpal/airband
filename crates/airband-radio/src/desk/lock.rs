//! The desk's one lock on its [`State`], and the rule that goes with it: nothing that can take a while or call
//! back into the desk is done while it is held. The host is told things ([`DeskHost`]) and files are written
//! ([`crate::kept::Save::write`]) once the lock is let go, so neither waits on a slow host or a slow disk while
//! every other thread of the desk waits on them.
//!
//! In a debug build the rule is checked: this thread's count of held desk locks is kept, and a host callback or
//! a kept file's write made while it is above nought stops the test that made it.
use super::*;
use std::cell::Cell;
use std::sync::{LockResult, MutexGuard, PoisonError};

thread_local! {
    /// How many desk locks this thread holds now.
    static HELD: Cell<u32> = const { Cell::new(0) };
}

/// The desk's state behind its one lock.
pub(crate) struct DeskLock(Mutex<State>);

/// The desk's state, held. Let go when dropped.
pub(crate) struct Held<'a>(Option<MutexGuard<'a, State>>);

impl DeskLock {
    pub(crate) fn new(state: State) -> DeskLock {
        DeskLock(Mutex::new(state))
    }
    /// Hold the state, waiting for any other thread holding it.
    pub(crate) fn lock(&self) -> LockResult<Held<'_>> {
        match self.0.lock() {
            Ok(guard) => Ok(Held::of(guard)),
            Err(poisoned) => Err(PoisonError::new(Held::of(poisoned.into_inner()))),
        }
    }
    /// Wait for a state change, returning the latest state even if the time runs out.
    pub(crate) fn wait_for(&self, moved: &Condvar, most: std::time::Duration, waiting: impl FnMut(&mut State) -> bool) -> Held<'_> {
        let (guard, _) = moved.wait_timeout_while(self.0.lock().unwrap(), most, waiting).unwrap_or_else(PoisonError::into_inner);
        Held::of(guard)
    }
    /// Let the state go and wait on `moved` until `waiting` is false, holding it again to look each time.
    pub(crate) fn wait_while<'a>(&self, moved: &Condvar, mut held: Held<'a>, waiting: impl FnMut(&mut State) -> bool) -> Held<'a> {
        let guard = held.0.take().expect("a held desk lock holds its guard until it is dropped");
        HELD.with(|h| h.set(h.get() - 1));
        let guard = moved.wait_while(guard, waiting).unwrap_or_else(PoisonError::into_inner);
        Held::of(guard)
    }
}

impl<'a> Held<'a> {
    fn of(guard: MutexGuard<'a, State>) -> Held<'a> {
        HELD.with(|h| h.set(h.get() + 1));
        Held(Some(guard))
    }
}

impl Drop for Held<'_> {
    fn drop(&mut self) {
        if self.0.take().is_some() {
            HELD.with(|h| h.set(h.get() - 1));
        }
    }
}

impl std::ops::Deref for Held<'_> {
    type Target = State;
    fn deref(&self) -> &State {
        self.0.as_ref().expect("a held desk lock holds its guard until it is dropped")
    }
}

impl std::ops::DerefMut for Held<'_> {
    fn deref_mut(&mut self) -> &mut State {
        self.0.as_mut().expect("a held desk lock holds its guard until it is dropped")
    }
}

/// In a debug build: this thread holds no desk lock. Called before each host callback and each kept file's
/// write; `what` says which, for the test that broke the rule.
pub(crate) fn not_held(what: &str) {
    debug_assert_eq!(HELD.with(Cell::get), 0, "{what} while the desk's lock is held");
}

/// The host as the desk calls it: each callback checks the lock is not held first ([`not_held`]).
pub(crate) struct Unlocked(pub(crate) Arc<dyn DeskHost>);

impl DeskHost for Unlocked {
    fn play(&self, rate: u32, pcm: Vec<u8>, last: bool) -> Option<String> {
        not_held("the host's play");
        self.0.play(rate, pcm, last)
    }
    fn record_start(&self, rate: u32) -> bool {
        not_held("the host's record_start");
        self.0.record_start(rate)
    }
    fn record_read(&self) -> Vec<u8> {
        not_held("the host's record_read");
        self.0.record_read()
    }
    fn record_stop(&self) {
        not_held("the host's record_stop");
        self.0.record_stop()
    }
    fn changed(&self) {
        not_held("the host's changed");
        self.0.changed()
    }
    fn status(&self, status: RadioStatus) {
        not_held("the host's status");
        self.0.status(status)
    }
    fn note(&self, text: String, level: NoteLevel) {
        not_held("the host's note");
        self.0.note(text, level)
    }
    fn hearing(&self, text: String) {
        not_held("the host's hearing");
        self.0.hearing(text)
    }
    fn words(&self, text: String, starts: Vec<u32>, at_ms: Vec<u32>) {
        not_held("the host's words");
        self.0.words(text, starts, at_ms)
    }
    fn watching(&self) -> bool {
        not_held("the host's watching");
        self.0.watching()
    }
    fn device(&self) -> HostDevice {
        not_held("the host's device");
        self.0.device()
    }
    fn run_model(&self, engine: String, folder: String, job: ChoiceJob, input: Vec<u8>) -> Option<Vec<u8>> {
        not_held("the host's run_model");
        self.0.run_model(engine, folder, job, input)
    }
    fn vault(&self) -> Arc<dyn crate::Vault> {
        not_held("the host's vault");
        Arc::new(UnlockedVault(self.0.vault()))
    }
}

/// The host's vault as the desk calls it: each call checks the lock is not held first, as the host's own do.
struct UnlockedVault(Arc<dyn crate::Vault>);

impl crate::Vault for UnlockedVault {
    fn read(&self, place: crate::SecretPlace, name: String) -> crate::SecretRead {
        not_held("the host's vault read");
        self.0.read(place, name)
    }
    fn write(&self, place: crate::SecretPlace, name: String, bytes: Vec<u8>) -> bool {
        not_held("the host's vault write");
        self.0.write(place, name, bytes)
    }
    fn delete(&self, place: crate::SecretPlace, name: String) -> bool {
        not_held("the host's vault delete");
        self.0.delete(place, name)
    }
}
