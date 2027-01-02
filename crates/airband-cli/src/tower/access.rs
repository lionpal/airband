//! The two ways to hold the tower's state: to look, and to change it. Whatever a change does to a kept table
//! is written when the hold is let go, however the change was made (see [`Inner::changes`]).
use super::*;

/// The tower's state, held to change it. When it is let go, whatever changed in a kept table and every message
/// touched is handed to the saver (written off the lock), and whoever waits on the tower is told if `tell` was
/// asked. So no path through a change can leave without saving: there is nothing to remember to call.
pub(super) struct Changing<'a> {
    app: &'a App,
    inner: std::sync::MutexGuard<'a, Inner>,
    tell: bool,
    /// Taken to change only what is never written ([`Changing::unkept`]): nobody is woken for it unless asked.
    quiet: bool,
    /// Whether a kept table may have changed under this hold: it was taken to change them ([`Changing::deref_mut`]).
    kept: bool,
    #[expect(dead_code, reason = "kept for its drop, which times the hold")]
    held: Held,
}

/// How long a hold of the state may last, or be waited for, before the log names where it was taken: every
/// request and every agent's report waits on it, so one held long makes them all slow.
const HELD_LONGEST: std::time::Duration = std::time::Duration::from_millis(250);

/// When a hold of the state or of the database was taken, and where in the code.
struct Held {
    what: &'static str,
    taken: std::time::Instant,
    at: &'static std::panic::Location<'static>,
}

impl Held {
    fn now(what: &'static str, asked: std::time::Instant, at: &'static std::panic::Location<'static>) -> Held {
        let held = Held { what, taken: std::time::Instant::now(), at };
        let waited = held.taken - asked;
        if waited >= HELD_LONGEST {
            log(format!("{what} was waited for {} ms at {}:{}", waited.as_millis(), at.file(), at.line()));
        }
        held
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        let kept = self.taken.elapsed();
        if kept >= HELD_LONGEST {
            log(format!("{} was held {} ms at {}:{}", self.what, kept.as_millis(), self.at.file(), self.at.line()));
        }
    }
}

/// What the log calls each of the two.
const STATE: &str = "the tower's state";
const DATABASE: &str = "the database";

/// How long the database may be held before the log names what holds it without waiting for it to be let go: well
/// before the guard takes the tower for hung and ends it (`update::guard`), when it would never be named.
const STUCK_AFTER: std::time::Duration = std::time::Duration::from_secs(5);

/// What holds the database now.
struct Holder {
    taken: std::time::Instant,
    at: &'static std::panic::Location<'static>,
    /// Said in the log as held too long.
    said: bool,
}

/// The one connection to the database, and what holds it.
pub(super) struct Database {
    db: std::sync::Mutex<rusqlite::Connection>,
    holder: std::sync::Mutex<Option<Holder>>,
}

impl Database {
    pub(super) fn new(db: rusqlite::Connection) -> Database {
        Database { db: std::sync::Mutex::new(db), holder: std::sync::Mutex::new(None) }
    }
    /// Held, to ask it something: one held long is named in the log, as is a long wait for it.
    #[track_caller]
    pub(super) fn held(&self) -> HeldDatabase<'_> {
        let (at, asked) = (std::panic::Location::caller(), std::time::Instant::now());
        let db = crate::lock::held(&self.db);
        *crate::lock::held(&self.holder) = Some(Holder { taken: std::time::Instant::now(), at, said: false });
        HeldDatabase { of: self, db, held: Held::now(DATABASE, asked, at) }
    }
    /// What holds it now, when that has lasted past [`STUCK_AFTER`] and was not said before.
    pub(super) fn held_too_long(&self) -> Option<String> {
        self.held_past(STUCK_AFTER)
    }
    fn held_past(&self, most: std::time::Duration) -> Option<String> {
        let mut holder = crate::lock::held(&self.holder);
        let h = holder.as_mut().filter(|h| !h.said && h.taken.elapsed() >= most)?;
        h.said = true;
        Some(format!("{DATABASE} has been held for {} ms and still is, at {}:{}", h.taken.elapsed().as_millis(), h.at.file(), h.at.line()))
    }
}

/// The database, held.
pub(super) struct HeldDatabase<'a> {
    of: &'a Database,
    db: std::sync::MutexGuard<'a, rusqlite::Connection>,
    // after the connection: let go before the log is written
    #[expect(dead_code, reason = "kept for its drop, which times the hold")]
    held: Held,
}

impl std::ops::Deref for HeldDatabase<'_> {
    type Target = rusqlite::Connection;
    fn deref(&self) -> &rusqlite::Connection {
        &self.db
    }
}

impl std::ops::DerefMut for HeldDatabase<'_> {
    fn deref_mut(&mut self) -> &mut rusqlite::Connection {
        &mut self.db
    }
}

impl Drop for HeldDatabase<'_> {
    fn drop(&mut self) {
        // while it is still held, so the next holder's name is never taken away
        *crate::lock::held(&self.of.holder) = None;
    }
}

impl Changing<'_> {
    /// Those waiting on the tower (a phone holding a request open, the pump) are woken once this is let go.
    pub(super) fn tell(&mut self) {
        self.tell = true;
    }
    /// The state, to change what is never written: where a radio stands, what a call holds. Taken this way, the
    /// kept tables are not looked through when the hold is let go, which costs more the more agents there are
    /// and is done for every request a radio makes. A message touched this way is still written at once, and a
    /// kept table changed this way by mistake is written with the next change.
    pub(super) fn unkept(&mut self) -> &mut Inner {
        self.quiet = true;
        &mut self.inner
    }
}

impl std::ops::Deref for Changing<'_> {
    type Target = Inner;
    fn deref(&self) -> &Inner {
        &self.inner
    }
}

impl std::ops::DerefMut for Changing<'_> {
    fn deref_mut(&mut self) -> &mut Inner {
        self.kept = true;
        &mut self.inner
    }
}

impl Drop for Changing<'_> {
    fn drop(&mut self) {
        // handed over while still held, so the saver writes changes in the order they were made; a hold that
        // changed nothing kept, touched no message and answered nothing has nothing to hand over
        let hands_over = self.kept || !self.inner.unsaved.borrow().is_empty() || !self.inner.answered.is_empty();
        if hands_over {
            self.app.saver.send(self.inner.changes());
        }
        if self.tell {
            self.app.kick.notify_one();
        }
        // everyone waiting on the tower looks at the state when woken, so nobody is woken for nothing
        if hands_over || self.tell || !self.quiet {
            self.app.changed.send_modify(|n| *n = n.wrapping_add(1));
        }
    }
}

/// The tower's state, held to look at.
pub(super) struct Reading<'a>(std::sync::MutexGuard<'a, Inner>, #[expect(dead_code, reason = "kept for its drop, which times the hold")] Held);

impl std::ops::Deref for Reading<'_> {
    type Target = Inner;
    fn deref(&self) -> &Inner {
        &self.0
    }
}

impl App {
    /// Look at the tower's state.
    #[track_caller]
    pub(super) fn read(&self) -> Reading<'_> {
        let (at, asked) = (std::panic::Location::caller(), std::time::Instant::now());
        let inner = self.hold();
        Reading(inner, Held::now(STATE, asked, at))
    }
    /// Change the tower's state: what changed in it is written once the hold is let go.
    #[track_caller]
    pub(super) fn change(&self) -> Changing<'_> {
        let (at, asked) = (std::panic::Location::caller(), std::time::Instant::now());
        let inner = self.hold();
        Changing { app: self, inner, tell: false, quiet: false, kept: false, held: Held::now(STATE, asked, at) }
    }
    /// The state, held. A holder that panicked part way through a change stops the whole tower (the failure
    /// hook, `serve::stop_whole_on_failure`), which is started again whole; in a test, or while that hook is
    /// finishing, the state is taken as it was left, never made to panic every holder after it. What he said
    /// whose answer the writer has written since is let go as being answered.
    fn hold(&self) -> std::sync::MutexGuard<'_, Inner> {
        let mut inner = crate::lock::held(&self.inner);
        for id in self.saver.written() {
            inner.answering.done(&id);
        }
        inner
    }
    /// Let go of the agents that have gone and the requests for leave nobody waits on: written down, and the
    /// radios told, when there were any.
    /// What is asked of the computer for that (whether an agent's process is still running, whether a team's
    /// folder is still there) is asked with the state let go; it is changed only when something is let go.
    pub(super) fn reap(&self) {
        let (pids, folders, disk) = {
            let inner = self.read();
            let (pids, folders) = inner.to_look_at();
            (pids, folders, inner.disk.clone())
        };
        let looked = Looked::at(pids, folders, &*self.procs, &*disk);
        if !self.read().anything_to_reap(&looked) {
            return;
        }
        let mut inner = self.change();
        if inner.reap(&looked) {
            inner.tell();
        }
    }
    /// What a request held open waits on: woken by any change to the state made after this is called, so
    /// nothing changed between a look and the wait is missed.
    pub(super) fn watch_changes(&self) -> tokio::sync::watch::Receiver<u64> {
        self.changed.subscribe()
    }
    /// Wait until every change made so far is written to the database.
    pub(super) fn flush(&self) {
        self.saver.flush();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_holds_the_database_is_named_once_while_it_is_held() {
        let db = Database::new(rusqlite::Connection::open_in_memory().unwrap());
        let none = std::time::Duration::ZERO;
        assert_eq!(db.held_past(none), None, "nothing holds it");
        let held = db.held();
        assert_eq!(db.held_too_long(), None, "a hold just taken is not long");
        let line = line!() - 2;
        let said = db.held_past(none).expect("named while it is still held");
        assert!(said.contains("the database has been held") && said.ends_with(&format!("access.rs:{line}")), "{said}");
        assert_eq!(db.held_past(none), None, "once for each hold");
        drop(held);
        assert_eq!(db.held_past(none), None, "and not once it is let go");
        let _again = db.held();
        assert!(db.held_past(none).is_some(), "the next hold is its own");
    }

    use std::sync::atomic::{AtomicBool, Ordering};

    /// Processes that have all ended, asked about while it is noted whether the tower's state was held then.
    #[derive(Default)]
    struct Asked {
        app: std::sync::OnceLock<std::sync::Weak<App>>,
        under_the_lock: AtomicBool,
        asked: AtomicBool,
    }
    impl edges::procs::Procs for Asked {
        fn alive(&self, _pid: u32) -> bool {
            self.asked.store(true, Ordering::SeqCst);
            if let Some(app) = self.app.get().and_then(std::sync::Weak::upgrade)
                && app.inner.try_lock().is_err()
            {
                self.under_the_lock.store(true, Ordering::SeqCst);
            }
            false
        }
        fn terminate(&self, _pid: u32) {}
        fn start_apart(&self, _run: edges::procs::Run) -> Result<(), String> {
            Ok(())
        }
        fn run(&self, _run: edges::procs::Run) -> edges::Boxed<'static, std::io::Result<std::process::Output>> {
            Box::pin(async { Err(std::io::Error::other("nothing is run here")) })
        }
        fn run_here(&self, _run: edges::procs::Run) -> bool {
            false
        }
    }

    #[tokio::test]
    async fn whether_an_agent_is_still_running_is_asked_with_the_state_let_go() {
        let procs = Arc::new(Asked::default());
        let app = super::super::http::tests::app_on("reap-looks", serde_json::json!({}), procs.clone(), None);
        procs.app.set(Arc::downgrade(&app)).ok();
        let agent = airband_core::agent::Agent { cwd: Some("/x/shop".into()), pid: Some(4242), ..crate::adapters::agent_with("a", "test") };
        app.change().check_in(&agent).unwrap();
        app.reap();
        assert!(procs.asked.load(Ordering::SeqCst), "its process was asked after");
        assert!(!procs.under_the_lock.load(Ordering::SeqCst), "never while the state was held");
        assert!(app.read().find("a").is_none(), "and it was let go, its process having ended");
    }

    #[tokio::test]
    async fn only_a_hold_taken_to_change_what_is_kept_looks_through_the_kept_tables() {
        let app = super::super::http::tests::app("unkept-hold");
        let agent = airband_core::agent::Agent { cwd: Some("/x/shop".into()), ..crate::adapters::agent_with("a", "test") };
        app.change().check_in(&agent).unwrap();
        let before = app.read().written.clone();
        // where a radio stands is never written: the tables are not looked through for it
        let mut changes = app.watch_changes();
        changes.borrow_and_update();
        app.change().unkept().call("r1");
        assert_eq!(app.read().written, before);
        assert!(!changes.has_changed().unwrap(), "and nobody waiting on the tower is woken for it");
        // a kept table changed that way is not lost: the next change writes it
        app.change().unkept().sessions.clear();
        assert_eq!(app.read().written, before, "not looked through yet");
        std::ops::DerefMut::deref_mut(&mut app.change());
        assert_ne!(app.read().written.get("sessions"), before.get("sessions"), "written with the next change");
    }

    #[tokio::test]
    async fn a_look_that_finds_nothing_gone_changes_nothing() {
        let app = super::super::http::tests::app("reap-nothing");
        let mut changes = app.watch_changes();
        changes.borrow_and_update();
        app.reap();
        assert!(!changes.has_changed().unwrap(), "nobody waiting on the tower is woken for nothing");
    }
}
