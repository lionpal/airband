//! The one writer of the tower's state to its database. A change to the state is put in writing while the
//! state is held (cheap: a copy of what changed) and handed over here in that same order; the database is
//! written on this thread, never while the state is held, so a slow disk never holds up a phone or an agent.
use super::*;
use std::sync::mpsc;

/// How long what could not be written waits before it is tried again when nothing else comes.
const RETRY: std::time::Duration = std::time::Duration::from_secs(5);

enum Job {
    Write(Batch),
    /// Everything handed over before this is written, as far as it can be; then the sender is told whether it all was.
    Flush(mpsc::SyncSender<bool>),
}

pub(crate) struct Saver {
    jobs: mpsc::Sender<Job>,
    /// The ids of what he said whose answers are now written, for the state to let go of as being answered (see
    /// [`Saver::written`]). Held only to add to it or empty it.
    written: Arc<Mutex<Vec<String>>>,
}

/// A way to hand the writer a value kept apart from the state's tables (where phones are woken, which
/// notifications are on a phone, which radios have reached it): written on the writer's thread, never under a
/// lock or on a thread that answers phones and agents, in the order it was handed over.
#[derive(Clone)]
pub(crate) struct Keeper {
    jobs: mpsc::Sender<Job>,
}
impl Keeper {
    /// Keep `value` under `key`, in place of what was there.
    pub(super) fn keep<T: Serialize>(&self, key: &'static str, value: &T) {
        match serde_json::to_string(value) {
            Ok(text) => {
                if self.jobs.send(Job::Write(Batch { tables: vec![(key, text)], ..Batch::default() })).is_err() {
                    log(format!("database: the writer has stopped; '{key}' was not written"));
                }
            }
            Err(e) => log(format!("database: '{key}' could not be put in writing ({e}); what was kept before stays")),
        }
    }
}

/// Asks the writer to finish, and waits at most so long: the writer may be what failed.
pub(crate) struct Flusher {
    jobs: Mutex<mpsc::Sender<Job>>,
}
impl Flusher {
    pub(super) fn flush_within(&self, most: std::time::Duration) {
        let (done, wait) = mpsc::sync_channel(1);
        let Ok(jobs) = self.jobs.try_lock() else { return };
        if jobs.send(Job::Flush(done)).is_ok() {
            wait.recv_timeout(most).ok();
        }
    }
}

impl Saver {
    /// Start writing to `store`, on a thread of its own.
    pub(super) fn start(store: Arc<Store>) -> Saver {
        let (jobs, taken) = mpsc::channel::<Job>();
        let written: Arc<Mutex<Vec<String>>> = Default::default();
        let answered = written.clone();
        std::thread::Builder::new()
            .name("airband-saver".into())
            .spawn(move || {
                // what could not be written yet: kept, with anything handed over since on top, and tried again
                // with the next change, on a flush, and every few seconds while it waits
                let mut unwritten: Option<Batch> = store.pending();
                let mut told = unwritten.is_some();
                let mut attempt = |batch: Batch, unwritten: &mut Option<Batch>| match store.write(&batch) {
                    Ok(()) => {
                        if told {
                            store.written_all();
                        }
                        if !batch.receipts.is_empty() {
                            crate::lock::held(&answered).extend(batch.receipts.iter().map(|a| a.id.clone()));
                        }
                        if told {
                            log("database: what could not be written before is written now");
                        }
                        told = false;
                    }
                    Err(e) => {
                        if !told {
                            log(format!("database: a change to the state could not be written ({e}); it is kept and tried again"));
                        }
                        told = true;
                        // kept beside the database too: a restart before it can be written loses nothing
                        store.unwritten(&batch);
                        *unwritten = Some(batch);
                    }
                };
                loop {
                    let job = if unwritten.is_some() {
                        match taken.recv_timeout(RETRY) {
                            Ok(job) => Some(job),
                            Err(mpsc::RecvTimeoutError::Timeout) => None,
                            Err(mpsc::RecvTimeoutError::Disconnected) => return,
                        }
                    } else {
                        match taken.recv() {
                            Ok(job) => Some(job),
                            Err(_) => return,
                        }
                    };
                    match job {
                        Some(Job::Write(mut batch)) => {
                            // Coalesce any additional writes already waiting in the channel into one
                            // transaction so rapid state updates never build a backlog of redundant writes.
                            let mut flushes = Vec::new();
                            while let Ok(next) = taken.try_recv() {
                                match next {
                                    Job::Write(more) => batch = batch.then(more),
                                    Job::Flush(done) => flushes.push(done),
                                }
                            }
                            let batch = match unwritten.take() {
                                Some(before) => before.then(batch),
                                None => batch,
                            };
                            attempt(batch, &mut unwritten);
                            for done in flushes {
                                if let Some(pending) = unwritten.take() {
                                    attempt(pending, &mut unwritten);
                                }
                                done.send(unwritten.is_none()).ok();
                            }
                        }
                        Some(Job::Flush(done)) => {
                            if let Some(batch) = unwritten.take() {
                                attempt(batch, &mut unwritten);
                            }
                            done.send(unwritten.is_none()).ok();
                        }
                        None => {
                            if let Some(batch) = unwritten.take() {
                                attempt(batch, &mut unwritten);
                            }
                        }
                    }
                }
            })
            .expect("a thread to write the tower's state");
        Saver { jobs, written }
    }

    /// The ids of what he said whose answers have been written since this was last asked: one whose answer the
    /// writer could not write at first, and wrote later, is let go then, so the same words sent again are given
    /// that answer, never told for good that they are still being answered.
    pub(super) fn written(&self) -> Vec<String> {
        std::mem::take(&mut *crate::lock::held(&self.written))
    }

    /// Hand over what is to be written. Called while the state is held, so batches are written in the order
    /// the changes were made.
    pub(super) fn send(&self, batch: Batch) {
        if batch.is_empty() {
            return;
        }
        if self.jobs.send(Job::Write(batch)).is_err() {
            log("database: the writer has stopped; a change to the state was not written");
        }
    }

    /// A way to hand over values kept apart from the state's tables.
    pub(super) fn keeper(&self) -> Keeper {
        Keeper { jobs: self.jobs.clone() }
    }

    /// A way to ask for what is handed over to be written, for the tower's failure hook.
    pub(super) fn flusher(&self) -> Flusher {
        Flusher { jobs: Mutex::new(self.jobs.clone()) }
    }

    /// Wait until everything handed over so far is written, or tried once more: before the tower stops, before
    /// an answer is given, and in tests. Whether it is all written; what is not is kept and tried again.
    pub(super) fn flush(&self) -> bool {
        let (done, wait) = mpsc::sync_channel(1);
        self.jobs.send(Job::Flush(done)).is_ok() && wait.recv().unwrap_or(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn agent(id: &str) -> Agent {
        airband_core::agent::Agent { cwd: Some("/x/shop".into()), ..crate::adapters::agent_with(id, "test") }
    }

    #[test]
    fn a_table_is_handed_over_only_when_what_it_holds_changed() {
        let mut inner = Inner::default();
        let first = inner.changes();
        assert_eq!(first.tables.iter().map(|(k, _)| *k).collect::<Vec<_>>(), KEPT, "everything, the first time");
        assert!(inner.changes().is_empty(), "nothing changed since");
        inner.check_in(&agent("a")).unwrap();
        let after = inner.changes();
        assert!(after.tables.iter().any(|(k, _)| *k == "sessions"), "an agent taken in is written");
        assert!(!after.tables.iter().any(|(k, _)| *k == "held" || *k == "menus"), "tables that did not change are not");
        // what an agent is doing this minute is not kept, so it writes nothing
        inner.session("a").unwrap().doing = Some("reading".into());
        assert!(inner.changes().tables.is_empty());
    }

    #[tokio::test]
    async fn the_failure_hook_writes_what_was_handed_over_and_never_waits_long_on_a_writer_that_is_stuck() {
        let app = crate::tower::http::tests::app("saver-hook");
        app.change().check_in(&agent("a")).unwrap();
        app.saver.flusher().flush_within(Duration::from_secs(3));
        assert_eq!(app.store.load(10).unwrap().0.sessions.len(), 1);
        // the writer held up: the hook gives up in its time
        let busy = app.store.hold();
        app.change().check_in(&agent("b")).unwrap();
        let began = std::time::Instant::now();
        app.saver.flusher().flush_within(Duration::from_millis(200));
        assert!(began.elapsed() < Duration::from_secs(2));
        drop(busy);
    }

    #[tokio::test]
    async fn a_change_the_database_refused_is_kept_and_written_once_it_can_be() {
        let app = crate::tower::http::tests::app("saver-refused");
        drop(app.change());
        app.flush();
        app.store.hold().execute_batch("PRAGMA query_only = ON").unwrap();
        app.change().check_in(&agent("a")).unwrap();
        assert!(!app.saver.flush(), "a flush says what it was handed is not written yet");
        assert!(app.store.spooled(), "kept beside the database, for a restart");
        app.store.hold().execute_batch("PRAGMA query_only = OFF").unwrap();
        assert_eq!(app.store.load(10).unwrap().0.sessions.len(), 0, "nothing could be written while it refused");
        // nothing else changes: the one change that failed is still written
        assert!(app.saver.flush());
        assert_eq!(app.store.load(10).unwrap().0.sessions.len(), 1, "the change it refused is written once it can be");
        assert!(!app.store.spooled(), "and the file beside the database goes");
    }

    #[tokio::test]
    async fn an_answer_written_only_after_a_failed_flush_is_let_go_as_being_answered_once_written() {
        let app = crate::tower::http::tests::app("saver-answering");
        drop(app.change());
        app.flush();
        app.store.hold().execute_batch("PRAGMA query_only = ON").unwrap();
        {
            let mut inner = app.change();
            inner.answering.take("u1");
            inner.answered.push(crate::tower::state::Answered { id: "u1".into(), reply: Reply::default() });
        }
        assert!(!app.saver.flush(), "not written yet");
        assert!(app.read().answering.has("u1"), "kept as being answered while it is not written");
        app.store.hold().execute_batch("PRAGMA query_only = OFF").unwrap();
        // written by the saver's own retry, with nobody in the utterance's task waiting on it
        assert!(app.saver.flush());
        assert!(!app.change().answering.has("u1"), "written: no longer being answered, so a resend is given the answer");
    }

    #[tokio::test]
    async fn a_change_is_let_go_at_once_while_the_database_is_busy_and_written_after() {
        let app = crate::tower::http::tests::app("saver-busy");
        drop(app.change());
        app.flush();
        // the database is held by someone else: a change to the state must not wait for it
        let busy = app.store.hold();
        let (done, waited) = std::sync::mpsc::channel();
        let changer = app.clone();
        std::thread::spawn(move || {
            changer.change().check_in(&agent("a")).unwrap();
            done.send(()).unwrap();
        });
        waited.recv_timeout(Duration::from_secs(5)).expect("the state was let go without waiting for the database");
        drop(busy);
        assert!(app.saver.flush());
        assert_eq!(app.store.load(10).unwrap().0.sessions.len(), 1, "and written once the database was free");
    }

    #[tokio::test]
    async fn every_kept_table_comes_back_after_a_restart() {
        let app = crate::tower::http::tests::app("saver-restart");
        {
            let mut inner = app.change();
            inner.check_in(&agent("a")).unwrap();
            inner.rename_agent("a", "invoices").unwrap();
            inner.tools = vec!["other-tool".into()];
        }
        app.flush();
        let (saved, _) = app.store.load(10).unwrap();
        assert_eq!(saved.sessions.len(), 1);
        assert_eq!(saved.tools, ["other-tool"]);
        assert_eq!(saved.teams.len(), 1, "the agent's folder's team");
        // the name he gave it from a radio, on the session and kept apart for when it comes back
        assert_eq!(saved.sessions[0].callsign.number, "invoices");
        assert_eq!(saved.given.get(&AgentId::new("a")).map(|g| g.name.as_str()), Some("invoices"));
    }

    #[test]
    fn tool_commands_stay_out_of_sessions_and_write_only_when_changed() {
        let mut inner = Inner::default();
        inner.check_in(&agent("a")).unwrap();
        let list = vec![airband_core::commands::Listed { name: "deploy".into(), about: "ship it".into(), hint: None }];
        inner.session("a").unwrap().tool_commands = Some(list.clone());
        inner.tool_commands_dirty = true;
        let wrote = inner.changes();
        let sessions_json = wrote.tables.iter().find(|(k, _)| *k == "sessions").map(|(_, v)| v.as_str()).unwrap();
        let cmds_json = wrote.tables.iter().find(|(k, _)| *k == "session_commands").map(|(_, v)| v.as_str()).unwrap();
        assert!(!sessions_json.contains("deploy"), "tool commands must not bloat the sessions table");
        assert!(cmds_json.contains("deploy"), "tool commands are written under session_commands");
        // a routine session change writes sessions without touching session_commands again
        inner.session("a").unwrap().active_at = 42;
        let next = inner.changes();
        assert!(next.tables.iter().any(|(k, _)| *k == "sessions"));
        assert!(!next.tables.iter().any(|(k, _)| *k == "session_commands"), "unchanged tool commands are not rewritten");
    }

    #[tokio::test]
    async fn queued_writes_coalesce_while_the_database_is_busy() {
        let app = crate::tower::http::tests::app("saver-coalesce");
        drop(app.change());
        app.flush();
        let busy = app.store.hold();
        for i in 0..5 {
            app.change().check_in(&agent(&format!("a{i}"))).unwrap();
        }
        drop(busy);
        assert!(app.saver.flush());
        assert_eq!(app.store.load(10).unwrap().0.sessions.len(), 5, "all coalesced session updates persisted");
    }
}
