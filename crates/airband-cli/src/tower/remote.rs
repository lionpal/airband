//! User deliveries to an Antigravity Remote Control conversation, using the same per-conversation ACP
//! bridge (`adapters::tools::antigravity_cli::remote`) that peer messages use.
use super::*;
use crate::adapters::tools::antigravity_cli::remote as agy;

/// A hooked, non-terminal Antigravity conversation that can take one turn at a time over ACP by id.
pub(in crate::tower) fn candidate(inner: &Inner, s: &Session) -> bool {
    s.hooked
        && !s.listed
        && inner.follows_tool(&s.agent.harness)
        && agy::candidate(&s.agent)
        && !held::holds(inner, &s.agent.id)
}

pub(in crate::tower) fn is_candidate(app: &App, id: &str) -> bool {
    let inner = app.read();
    inner.find(id).is_some_and(|s| candidate(&inner, s))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::tower) enum Sent {
    Now,
    Queued,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Flush {
    Started,
    Retry,
    Skip,
    Failed,
}

enum OpenResult<C> {
    Loaded(C),
    Busy,
    Failed(&'static str),
}

trait SessionRunner: Send + 'static {
    fn prompt(self, text: String) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<String, &'static str>> + Send>>;
}

impl SessionRunner for agy::Loaded {
    fn prompt(self, text: String) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<String, &'static str>> + Send>> {
        Box::pin(async move { agy::Loaded::prompt(self, &text).await })
    }
}

trait Transport: Send + Sync {
    type Runner: SessionRunner;
    fn open(&self, agent: Agent) -> std::pin::Pin<Box<dyn std::future::Future<Output = OpenResult<Self::Runner>> + Send + '_>>;
}

struct LiveTransport;

impl Transport for LiveTransport {
    type Runner = agy::Loaded;
    fn open(&self, agent: Agent) -> std::pin::Pin<Box<dyn std::future::Future<Output = OpenResult<Self::Runner>> + Send + '_>> {
        Box::pin(async move {
            match agy::status(&agent).await {
                agy::Status::Busy => return OpenResult::Busy,
                agy::Status::Unavailable => return OpenResult::Failed(agy::UNAVAILABLE),
                agy::Status::Ready => {}
            }
            match agy::load(agent).await {
                Ok(client) => OpenResult::Loaded(client),
                Err(agy::BUSY) => OpenResult::Busy,
                Err(why) => OpenResult::Failed(why),
            }
        })
    }
}

/// Hand his words to an Antigravity Remote Control conversation. If it is already in a turn or locked by
/// Remote Control, queue them in order and drain once the conversation is free.
pub(in crate::tower) async fn send(
    app: &Arc<App>,
    id: &str,
    message_id: &str,
    words: &str,
    content: &str,
) -> Result<Sent, (airband_core::radio::NotReachable, String)> {
    send_with(app, &LiveTransport, id, message_id, words, content).await
}

async fn send_with<T: Transport>(
    app: &Arc<App>,
    transport: &T,
    id: &str,
    message_id: &str,
    words: &str,
    content: &str,
) -> Result<Sent, (airband_core::radio::NotReachable, String)> {
    use airband_core::radio::NotReachable;
    let peer_busy = peers::owns_turn(app, id);
    let target = {
        let mut inner = app.change();
        let Some(existing) = inner.find(id) else {
            return Err((NotReachable::Gone, "the agent is no longer on this computer".into()));
        };
        if !candidate(&inner, existing) {
            return Err((NotReachable::NoWayIn, "it was started in a way that gives airband nowhere to send it messages".into()));
        }
        if !peer_busy && inner.claim_turn(id) {
            inner.find(id).map(|s| s.agent.clone())
        } else if let Some(s) = inner.session(id) {
            s.queue.push(Queued { line: message_id.to_string(), words: words.to_string() });
            return Ok(Sent::Queued);
        } else {
            None
        }
    };
    let Some(target) = target else {
        return Err((NotReachable::Gone, "the agent is no longer on this computer".into()));
    };
    match transport.open(target.clone()).await {
        OpenResult::Loaded(client) => {
            clear_open_failures(id);
            if intake::record_and_take(app, AgentEvent::new(target.clone(), Event::Working)).is_err() {
                release_waiting(app, id);
                peers::wake(app, id);
                return Err((NotReachable::Failed, "could not record the turn".into()));
            }
            let app2 = app.clone();
            let prompt = content.to_string();
            app.tasks.now("an antigravity remote turn", async move {
                run_prompt(app2, target, client, prompt).await;
            });
            Ok(Sent::Now)
        }
        OpenResult::Busy => {
            {
                let mut inner = app.change();
                if let Some(s) = inner.session(id) {
                    s.waiting = true;
                    s.queue.push(Queued { line: message_id.to_string(), words: words.to_string() });
                    inner.tell();
                }
            }
            schedule_drain(app, id);
            Ok(Sent::Queued)
        }
        OpenResult::Failed(why) => {
            release_waiting(app, id);
            peers::wake(app, id);
            Err((NotReachable::Failed, why.to_string()))
        }
    }
}

fn release_waiting(app: &Arc<App>, id: &str) {
    let mut inner = app.change();
    if let Some(s) = inner.session(id) {
        s.waiting = true;
        inner.tell();
    }
}

async fn run_prompt<R: SessionRunner>(app: Arc<App>, target: Agent, client: R, prompt: String) {
    let id = target.id.clone();
    let result = client.prompt(prompt).await;
    let event = match result {
        Ok(text) if !text.is_empty() => Event::Said { text, kind: None, turn: None },
        Ok(_) => Event::Stopped { why: None, ended: None, failure: None, resets: None },
        Err(why) => Event::Stopped { why: Some(why.to_string()), ended: Some(airband_core::agent::TurnEnded::Failed), failure: None, resets: None },
    };
    if intake::record_and_take(&app, AgentEvent::new(target, event)).is_err() {
        log(format!("{}: could not record the end of a remote turn", short_id(&id)));
        release_waiting(&app, &id);
    }
    if app.read().find(&id).is_some_and(|s| !s.queue.is_empty()) {
        wake(&app, &id);
    } else {
        peers::wake(&app, &id);
    }
}

/// Try to deliver the next queued phone message to a Remote Control conversation.
pub(in crate::tower) fn wake(app: &Arc<App>, id: &str) {
    let queued = {
        let inner = app.read();
        inner.find(id).is_some_and(|s| !s.queue.is_empty() && candidate(&inner, s))
    };
    if !queued {
        return;
    }
    let (app2, id) = (app.clone(), id.to_string());
    app.tasks.now("words queued for a remote conversation", async move {
        if flush_once(&app2, &LiveTransport, &id).await == Flush::Retry {
            schedule_drain(&app2, &id);
        }
    });
}

/// Periodic safety net for messages queued while Remote Control held a conversation lock.
pub(in crate::tower) fn wake_queued(app: &Arc<App>) {
    let ids: Vec<String> = {
        let inner = app.read();
        inner.sessions.iter()
            .filter(|s| s.waiting && !s.queue.is_empty() && candidate(&inner, s))
            .map(|s| s.agent.id.clone())
            .collect()
    };
    for id in ids {
        wake(app, &id);
    }
}

const MAX_OPEN_FAILURES: u32 = 3;

static OPEN_FAILURES: std::sync::Mutex<Vec<(String, u32)>> = std::sync::Mutex::new(Vec::new());

fn record_open_failure(id: &str) -> u32 {
    let mut failures = crate::lock::held(&OPEN_FAILURES);
    if let Some((_, count)) = failures.iter_mut().find(|(entry, _)| entry == id) {
        *count = count.saturating_add(1);
        *count
    } else {
        failures.push((id.to_string(), 1));
        1
    }
}

fn clear_open_failures(id: &str) {
    crate::lock::held(&OPEN_FAILURES).retain(|(entry, _)| entry != id);
}

static DRAINING: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

struct DrainGuard(String);
impl Drop for DrainGuard {
    fn drop(&mut self) {
        crate::lock::held(&DRAINING).retain(|entry| entry != &self.0);
    }
}

fn schedule_drain(app: &Arc<App>, id: &str) {
    {
        let mut draining = crate::lock::held(&DRAINING);
        if draining.iter().any(|entry| entry == id) {
            return;
        }
        draining.push(id.to_string());
    }
    let (app2, id) = (app.clone(), id.to_string());
    app.tasks.now("retry queued remote conversation message", async move {
        let _guard = DrainGuard(id.clone());
        for wait in [3, 5, 10, 15, 15, 15, 15, 15, 15, 15] {
            tokio::time::sleep(Duration::from_secs(wait)).await;
            let queued = {
                let inner = app2.read();
                inner.find(&id).is_some_and(|s| !s.queue.is_empty() && candidate(&inner, s))
            };
            if !queued {
                break;
            }
            if flush_once(&app2, &LiveTransport, &id).await != Flush::Retry {
                break;
            }
        }
    });
}

async fn flush_once<T: Transport>(app: &Arc<App>, transport: &T, id: &str) -> Flush {
    let lock = app.reviving.one_at_a_time(id);
    let _one = lock.lock().await;
    if peers::owns_turn(app, id) {
        return Flush::Skip;
    }
    let receipt = deliver::receipt();
    let Some((target, words, _lines)) = app.change().reserve_remote(id, &receipt) else {
        return Flush::Skip;
    };
    let tower = app.clone();
    let saved = tokio::task::spawn_blocking(move || tower.saver.flush()).await.unwrap_or(false);
    if !saved {
        let mut inner = app.change();
        inner.return_mail(id, &receipt);
        inner.tell();
        return Flush::Retry;
    }
    match transport.open(target.clone()).await {
        OpenResult::Loaded(client) => {
            clear_open_failures(id);
            {
                let mut inner = app.change();
                inner.accept_mail(id, &receipt, now_ms());
                inner.tell();
            }
            if intake::record_and_take(app, AgentEvent::new(target.clone(), Event::Working)).is_err() {
                release_waiting(app, id);
                peers::wake(app, id);
                return Flush::Failed;
            }
            let app2 = app.clone();
            let content = format!("{}\n\n{words}", deliver::FROM_PHONE);
            app.tasks.now("a queued antigravity remote turn", async move {
                run_prompt(app2, target, client, content).await;
            });
            Flush::Started
        }
        OpenResult::Busy => {
            clear_open_failures(id);
            let mut inner = app.change();
            inner.return_mail(id, &receipt);
            inner.tell();
            Flush::Retry
        }
        OpenResult::Failed(why) => {
            let attempts = record_open_failure(id);
            if attempts >= MAX_OPEN_FAILURES {
                clear_open_failures(id);
                log(format!("{}: giving up on queued remote message after {attempts} failed attempts: {why}", short_id(id)));
                let mut inner = app.change();
                inner.fail_remote_mail(id, &receipt);
                intake::enqueue(
                    &mut inner,
                    id,
                    true,
                    format!("Could not deliver your queued message: {why}. You can send it again once the conversation is available."),
                    Some(Kind::Fyi),
                    Vec::new(),
                    None,
                );
                inner.tell();
            } else {
                log(format!("{}: could not deliver queued message to remote conversation (attempt {attempts}/{MAX_OPEN_FAILURES}): {why}", short_id(id)));
                let mut inner = app.change();
                inner.return_mail(id, &receipt);
                inner.tell();
            }
            Flush::Failed
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adapters::tools::antigravity_cli::NAME as AGY;
    use airband_core::radio::{NotReachable, Reach};

    struct FakeRunner {
        sent: Arc<std::sync::Mutex<Vec<String>>>,
        reply: Result<String, &'static str>,
    }

    impl SessionRunner for FakeRunner {
        fn prompt(self, text: String) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<String, &'static str>> + Send>> {
            Box::pin(async move {
                crate::lock::held(&self.sent).push(text);
                self.reply
            })
        }
    }

    struct FakeTransport {
        mode: std::sync::Mutex<FakeMode>,
        sent: Arc<std::sync::Mutex<Vec<String>>>,
    }

    #[derive(Clone)]
    enum FakeMode {
        Ready(Result<String, &'static str>),
        Busy,
        Failed(&'static str),
    }

    impl FakeTransport {
        fn new(mode: FakeMode) -> Self {
            Self { mode: std::sync::Mutex::new(mode), sent: Default::default() }
        }
        fn set(&self, mode: FakeMode) {
            *crate::lock::held(&self.mode) = mode;
        }
    }

    impl Transport for FakeTransport {
        type Runner = FakeRunner;
        fn open(&self, _agent: Agent) -> std::pin::Pin<Box<dyn std::future::Future<Output = OpenResult<Self::Runner>> + Send + '_>> {
            let mode = crate::lock::held(&self.mode).clone();
            let sent = self.sent.clone();
            Box::pin(async move {
                match mode {
                    FakeMode::Ready(reply) => OpenResult::Loaded(FakeRunner { sent, reply }),
                    FakeMode::Busy => OpenResult::Busy,
                    FakeMode::Failed(why) => OpenResult::Failed(why),
                }
            })
        }
    }

    fn remote_session(app: &Arc<App>) -> String {
        let id = airband_core::encode::uuid_v4();
        let cwd = crate::config::home().to_string_lossy().into_owned();
        let agent = Agent { cwd: Some(cwd), ..crate::adapters::agent_with(id.clone(), AGY) };
        intake::take(app, AgentEvent::new(agent, Event::Checkin)).unwrap();
        let mut inner = app.change();
        let s = inner.session(&id).unwrap();
        s.hooked = true;
        s.listed = false;
        s.waiting = true;
        id
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn roster_marks_hooked_unlisted_remote_control_sessions_as_reachable() {
        let app = crate::tower::http::tests::app(&format!("remote-reach-{}", config::random_hex(4)));
        let id = remote_session(&app);
        assert_eq!(app.read().roster_entries(&Default::default())[0].reach, Reach::Reaches);
        app.change().session(&id).unwrap().listed = true;
        assert_eq!(app.read().roster_entries(&Default::default())[0].reach, Reach::NoWayIn { take_over: false });
        app.change().session(&id).unwrap().listed = false;
        app.change().session(&id).unwrap().hooked = false;
        assert_eq!(app.read().roster_entries(&Default::default())[0].reach, Reach::NoWayIn { take_over: false });
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn idle_remote_session_takes_user_message_and_records_its_answer() {
        let app = crate::tower::http::tests::app(&format!("remote-send-{}", config::random_hex(4)));
        let id = remote_session(&app);
        let transport = FakeTransport::new(FakeMode::Ready(Ok("done from remote".into())));
        let out = send_with(&app, &transport, &id, "m1", "check the map", "From the phone.\n\ncheck the map").await.unwrap();
        assert_eq!(out, Sent::Now);
        for _ in 0..100 {
            if app.read().log.iter().any(|e| e.full == "done from remote") { break; }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert_eq!(crate::lock::held(&transport.sent).as_slice(), ["From the phone.\n\ncheck the map"]);
        assert!(app.read().log.iter().any(|e| e.full == "done from remote"));
        assert!(app.read().find(&id).unwrap().waiting);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn busy_remote_session_queues_user_message_and_drains_when_free() {
        let app = crate::tower::http::tests::app(&format!("remote-busy-{}", config::random_hex(4)));
        let id = remote_session(&app);
        let transport = FakeTransport::new(FakeMode::Busy);
        let out = send_with(&app, &transport, &id, "m1", "first note", "From the phone.\n\nfirst note").await.unwrap();
        assert_eq!(out, Sent::Queued);
        {
            let mut inner = app.change();
            let s = inner.find(&id).unwrap().clone();
            let mut entry = Entry::his("m1".into(), &[s], "first note".into());
            entry.held = Some(Held::Queued);
            inner.record(entry);
        }
        assert_eq!(app.read().find(&id).unwrap().queue.len(), 1);
        assert_eq!(flush_once(&app, &transport, &id).await, Flush::Retry);
        assert_eq!(app.read().find(&id).unwrap().queue.len(), 1);
        assert!(app.read().find(&id).unwrap().waiting);

        transport.set(FakeMode::Ready(Ok("got your queued note".into())));
        assert_eq!(flush_once(&app, &transport, &id).await, Flush::Started);
        for _ in 0..100 {
            if app.read().log.iter().any(|e| e.full == "got your queued note") { break; }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert_eq!(crate::lock::held(&transport.sent).as_slice(), ["From the phone.\n\nfirst note"]);
        assert!(app.read().find(&id).unwrap().queue.is_empty());
        assert_eq!(app.read().log.iter().find(|e| e.id == "m1").unwrap().held, None);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn unavailable_remote_session_releases_turn_and_reports_failed() {
        let app = crate::tower::http::tests::app(&format!("remote-unavail-{}", config::random_hex(4)));
        let id = remote_session(&app);
        let transport = FakeTransport::new(FakeMode::Failed(agy::UNAVAILABLE));
        let err = send_with(&app, &transport, &id, "m1", "hello", "From the phone.\n\nhello").await.unwrap_err();
        assert_eq!(err.0, NotReachable::Failed);
        assert_eq!(err.1, agy::UNAVAILABLE);
        assert!(app.read().find(&id).unwrap().waiting);
        assert!(app.read().find(&id).unwrap().queue.is_empty());
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn user_message_queues_behind_an_active_peer_turn_and_drains_after() {
        let app = crate::tower::http::tests::app(&format!("remote-peer-{}", config::random_hex(4)));
        let id = remote_session(&app);
        let transport = FakeTransport::new(FakeMode::Ready(Ok("user reply".into())));
        app.peers.set_direct_turn_for_test(&id, true);
        let out = send_with(&app, &transport, &id, "m1", "after peer", "From the phone.\n\nafter peer").await.unwrap();
        assert_eq!(out, Sent::Queued);
        assert_eq!(flush_once(&app, &transport, &id).await, Flush::Skip);
        assert!(crate::lock::held(&transport.sent).is_empty());

        app.peers.set_direct_turn_for_test(&id, false);
        assert_eq!(flush_once(&app, &transport, &id).await, Flush::Started);
        for _ in 0..100 {
            if app.read().log.iter().any(|e| e.full == "user reply") { break; }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert_eq!(crate::lock::held(&transport.sent).as_slice(), ["From the phone.\n\nafter peer"]);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn failed_remote_open_gives_up_after_three_tries_keeps_message_marked_undelivered_and_notifies_chat() {
        let app = crate::tower::http::tests::app(&format!("remote-cap-{}", config::random_hex(4)));
        let id = remote_session(&app);
        let transport = FakeTransport::new(FakeMode::Busy);
        assert_eq!(send_with(&app, &transport, &id, "m1", "please check", "From the phone.\n\nplease check").await.unwrap(), Sent::Queued);
        {
            let mut inner = app.change();
            let s = inner.find(&id).unwrap().clone();
            let mut entry = Entry::his("m1".into(), &[s], "please check".into());
            entry.held = Some(Held::Queued);
            inner.record(entry);
        }

        transport.set(FakeMode::Failed(agy::UNAVAILABLE));
        for attempt in 1..MAX_OPEN_FAILURES {
            assert_eq!(flush_once(&app, &transport, &id).await, Flush::Failed, "attempt {attempt}");
            assert_eq!(app.read().find(&id).unwrap().queue.len(), 1);
            assert_eq!(app.read().log.iter().find(|e| e.id == "m1").unwrap().held, Some(Held::Queued));
        }

        // Final failed attempt gives up, keeps the user's message visible as TurnedAway (not delivered), and posts a notice.
        assert_eq!(flush_once(&app, &transport, &id).await, Flush::Failed);
        assert!(app.read().find(&id).unwrap().queue.is_empty());
        assert!(app.read().find(&id).unwrap().waiting);
        let msg = app.read().log.iter().find(|e| e.id == "m1").cloned().expect("user message stays visible");
        assert_eq!(msg.full, "please check");
        assert_eq!(msg.held, Some(Held::TurnedAway));
        assert_eq!(msg.seen, None);
        assert_eq!(app.read().message(&msg).delivery, airband_core::radio::Delivery::Cancelled);
        assert!(app.read().log.iter().any(|e| e.agent.as_deref() == Some(id.as_str()) && e.full.contains(agy::UNAVAILABLE)));

        // Further drains do nothing.
        assert_eq!(flush_once(&app, &transport, &id).await, Flush::Skip);
    }
}
