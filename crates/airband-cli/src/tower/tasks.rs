//! The tower's background work, in one home: every job it runs while it is up, each by its name and how often it
//! runs ([`every`]), started here and stopped here when the tower stops. A job that fails is said by its name:
//! the failure hook names the job it happened in (`serve::stop_whole_on_failure`), and a job that ends or fails
//! where no hook stops the tower (a test) is said in the log by its name too.
use super::log;
use std::collections::HashMap;
use std::future::Future;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// How often each job runs: the one table of them.
pub(super) mod every {
    use std::time::Duration;
    /// The settings file is looked at for a change (`airband pair` and the rest write it from other processes).
    pub(in crate::tower) const SETTINGS: Duration = super::super::settings::LOOK_EVERY;
    /// What holds the database is looked at, to name one that holds it far too long.
    pub(in crate::tower) const DATABASE_HELD: Duration = Duration::from_secs(1);
    /// What was written to the database's log is copied into the database.
    pub(in crate::tower) const DATABASE_LOG: Duration = Duration::from_secs(2);
    /// Agents that have gone are let go.
    pub(in crate::tower) const TIDY: Duration = Duration::from_secs(30);
    /// Old copies of pictures and old records go: the tower runs for weeks.
    pub(in crate::tower) const PRUNE: Duration = Duration::from_secs(3600);
    /// What each working agent is doing, while a radio has read the feed lately.
    pub(in crate::tower) const ACTIVITY: Duration = Duration::from_secs(2);
    /// Agents at work without a word for some minutes are looked at for a note on the way.
    pub(in crate::tower) const PROGRESS: Duration = Duration::from_secs(60);
    /// The record of each agent at work is read for a turn that ended with no word from its tool: one that reads
    /// ended twice running, this far apart, is taken as ended.
    pub(in crate::tower) const SETTLE: Duration = Duration::from_secs(60);
    /// Agents his words were handed to are looked at for whether they took them in.
    pub(in crate::tower) const TAKEN_IN: Duration = Duration::from_secs(15);
    /// The agents he put away or hid are looked at for whether they are gone for good.
    pub(in crate::tower) const GONE: Duration = Duration::from_secs(60);
    /// Idle held agents are checked for whether their holder can be put to sleep.
    pub(in crate::tower) const IDLE_HOLDERS: Duration = Duration::from_secs(5 * 60);
    /// The folders his coding tools have had sessions in are read again.
    pub(in crate::tower) const WORKED: Duration = Duration::from_secs(60);
    /// What an agent's tool could not hand over while the tower was away is looked for.
    pub(in crate::tower) const SPOOL: Duration = Duration::from_secs(5);
    /// The settings are looked at for pairings to start or stop serving through the relay.
    pub(in crate::tower) const RELAY_LINKS: Duration = Duration::from_secs(10);
    /// A newer catalogue is fetched.
    pub(in crate::tower) const CATALOGUE: Duration = Duration::from_secs(12 * 3600);
    /// New addresses of this computer's are looked for to listen on.
    pub(in crate::tower) const ADDRESSES: Duration = Duration::from_secs(60);
    /// A tool's record of a call is looked at while its request for leave is open.
    /// A request for leave nobody waits on any more is closed then too ([`super::super::permit::close_unwaited`]).
    pub(in crate::tower) const PERMISSION_RECORDS: Duration = Duration::from_secs(1);
}

tokio::task_local! {
    /// The job a task of the tower's is doing.
    static JOB: &'static str;
}

thread_local! {
    /// The job a thread of the tower's is doing.
    static THREAD_JOB: std::cell::Cell<Option<&'static str>> = const { std::cell::Cell::new(None) };
}

/// The name of the job this thread or task is doing, when it is one of the tower's: for the failure hook.
pub(super) fn current() -> Option<&'static str> {
    JOB.try_with(|name| *name).ok().or_else(|| THREAD_JOB.with(|name| name.get()))
}

/// Run `work` on one of the runtime's threads for work that blocks, and give back what it made. Nothing, said in
/// the log as `what`, when it did not finish: a failure in it stops the whole tower first
/// (`serve::stop_whole_on_failure`), so that is the tower stopping, or a failure in a test.
pub(super) async fn blocking<T: Send + 'static>(what: &'static str, work: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    match tokio::task::spawn_blocking(work).await {
        Ok(made) => Some(made),
        Err(e) => {
            log(format!("{what} did not finish ({})", if e.is_panic() { "it failed" } else { "the tower is stopping" }));
            None
        }
    }
}

/// The tower's background jobs: each that is running, by name, with the way to stop it.
#[derive(Default)]
pub(crate) struct Tasks {
    running: Mutex<Vec<(&'static str, Stop)>>,
}

/// How a running job is stopped.
enum Stop {
    /// A task on the runtime: ended where it waits next.
    Task(tokio::task::AbortHandle),
    /// A thread of its own: it stops before its next round.
    Thread(Arc<AtomicBool>),
}

impl Tasks {
    /// Run `job` on the runtime for the tower's life, as `name`.
    pub(super) fn run(&self, name: &'static str, job: impl Future<Output = ()> + Send + 'static) {
        let task = tokio::spawn(JOB.scope(name, job));
        crate::lock::held(&self.running).push((name, Stop::Task(task.abort_handle())));
        tokio::spawn(async move {
            match task.await {
                Ok(()) => log(format!("background work '{name}' ended")),
                Err(e) if e.is_panic() => log(format!("background work '{name}' failed")),
                // stopped, as the tower stops
                Err(_) => {}
            }
        });
    }

    /// Run `job` on the runtime once, now, as `name`: a short piece of work begun by something that happened (an
    /// event, a word of his), not stopped with the tower, and said by its name if it fails.
    pub(super) fn now(&self, name: &'static str, job: impl Future<Output = ()> + Send + 'static) {
        let task = tokio::spawn(JOB.scope(name, job));
        tokio::spawn(async move {
            if let Err(e) = task.await
                && e.is_panic()
            {
                log(format!("background work '{name}' failed"));
            }
        });
    }

    /// Run `job` on the runtime every `every` for the tower's life, as `name`: the first time after one wait.
    pub(super) fn every<F, Fut>(&self, name: &'static str, every: Duration, mut job: F)
    where
        F: FnMut() -> Fut + Send + 'static,
        Fut: Future<Output = ()> + Send,
    {
        self.run(name, async move {
            loop {
                tokio::time::sleep(every).await;
                job().await;
            }
        });
    }

    /// Run `job` on a thread of its own every `every` for the tower's life, as `name`: the first time at once.
    /// For work that waits on the disk, the network or another program the whole time.
    pub(super) fn thread(&self, name: &'static str, every: Duration, mut job: impl FnMut() + Send + 'static) {
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = stop.clone();
        let started = std::thread::Builder::new().name(format!("airband-{name}")).spawn(move || {
            THREAD_JOB.with(|n| n.set(Some(name)));
            while !stopped.load(Ordering::SeqCst) {
                job();
                std::thread::sleep(every);
            }
        });
        match started {
            Ok(_) => crate::lock::held(&self.running).push((name, Stop::Thread(stop))),
            Err(e) => log(format!("background work '{name}' could not be started ({e})")),
        }
    }

    /// Run `job` once on a thread of its own, as `name`: for one piece of work that waits the whole time it runs.
    pub(super) fn once(&self, name: &'static str, job: impl FnOnce() + Send + 'static) {
        apart(name, job);
    }

    /// The names of the jobs running, in the order they were started.
    pub(super) fn names(&self) -> Vec<&'static str> {
        crate::lock::held(&self.running).iter().map(|(name, _)| *name).collect()
    }

    /// Stop every job: a task where it waits next, a thread before its next round.
    pub(super) fn stop(&self) {
        for (_, stop) in crate::lock::held(&self.running).drain(..) {
            match stop {
                Stop::Task(task) => task.abort(),
                Stop::Thread(stop) => stop.store(true, Ordering::SeqCst),
            }
        }
    }
}

/// Run `job` once on a thread of its own, as `name`: a piece of work begun by something that happened (a video
/// he attached) that waits on another program the whole time it runs.
pub(super) fn apart(name: &'static str, job: impl FnOnce() + Send + 'static) {
    let started = std::thread::Builder::new().name(format!("airband-{name}")).spawn(move || {
        THREAD_JOB.with(|n| n.set(Some(name)));
        job();
    });
    if let Err(e) = started {
        log(format!("background work '{name}' could not be started ({e})"));
    }
}

/// One async lock for each agent, by its id: what is done for one agent never waits on what is done for another,
/// and two things done for one agent at once are done one at a time. What each lock holds is kept for as long as
/// the tower runs.
pub(super) struct PerAgent<T>(Mutex<HashMap<String, Arc<tokio::sync::Mutex<T>>>>);

impl<T> Default for PerAgent<T> {
    fn default() -> Self {
        PerAgent(Mutex::new(HashMap::new()))
    }
}

impl<T: Default> PerAgent<T> {
    /// The lock of the agent with this id.
    pub(super) fn of(&self, id: &str) -> Arc<tokio::sync::Mutex<T>> {
        crate::lock::held(&self.0).entry(id.to_string()).or_default().clone()
    }
}

impl PerAgent<()> {
    /// The lock of the agent with this id, for a lock that holds nothing: one nobody holds is let go as another is
    /// taken, so these never pile up.
    pub(super) fn one_at_a_time(&self, id: &str) -> Arc<tokio::sync::Mutex<()>> {
        let mut all = crate::lock::held(&self.0);
        all.retain(|held_for, lock| held_for == id || Arc::strong_count(lock) > 1);
        all.entry(id.to_string()).or_default().clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_job_is_known_by_its_name_while_it_runs_and_stops_when_the_tower_does() {
        let tasks = Tasks::default();
        let (said, heard) = tokio::sync::oneshot::channel();
        let said = Mutex::new(Some(said));
        tasks.every("a test job", Duration::from_millis(10), move || {
            if let Some(said) = crate::lock::held(&said).take() {
                said.send(current()).ok();
            }
            async {}
        });
        assert_eq!(heard.await.unwrap(), Some("a test job"), "the job knows its own name, for the failure hook");
        assert_eq!(tasks.names(), ["a test job"]);
        tasks.stop();
        assert!(tasks.names().is_empty());
    }

    #[tokio::test]
    async fn a_job_that_fails_is_said_by_its_name() {
        super::super::logged::take();
        let tasks = Tasks::default();
        tasks.run("a job that fails", async { panic!("on purpose") });
        let said = "background work 'a job that fails' failed";
        for _ in 0..200 {
            if super::super::logged::take().iter().any(|l| l == said) {
                return;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("the failure was not said by the job's name");
    }

    #[test]
    fn a_thread_job_knows_its_name_and_stops_before_its_next_round() {
        let tasks = Tasks::default();
        let (said, heard) = std::sync::mpsc::channel();
        tasks.thread("a thread job", Duration::from_millis(10), move || {
            said.send(current()).ok();
        });
        assert_eq!(heard.recv_timeout(Duration::from_secs(5)).unwrap(), Some("a thread job"));
        tasks.stop();
        // it may be in its round as it is stopped; after that, nothing more comes
        std::thread::sleep(Duration::from_millis(50));
        while heard.try_recv().is_ok() {}
        std::thread::sleep(Duration::from_millis(50));
        assert!(heard.try_recv().is_err(), "it stopped");
    }

    #[tokio::test]
    async fn what_is_done_for_one_agent_never_waits_on_another() {
        let locks: PerAgent<()> = PerAgent::default();
        let one = locks.one_at_a_time("a");
        let _held = one.lock().await;
        let other = locks.one_at_a_time("b");
        assert!(other.try_lock().is_ok(), "another agent's lock is free");
        assert!(locks.one_at_a_time("a").try_lock().is_err(), "the same agent's is held");
    }
}
