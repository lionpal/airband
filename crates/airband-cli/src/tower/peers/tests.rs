//! The rules for what another computer may do here, each through the one door its requests come in by
//! (`inbound::answer`, which the relay link hands everything the pair's key opened).
use super::*;
use crate::tower::edges::deliver::FakeWays;
use crate::tower::http::tests::app_on;
use airband_core::radio::wire::{Method, Refusal, at as radio_at};
use airband_core::relay::Call;

pub(super) const SECRET: &str = "5ec0000000000000000000000000000000000000000000000000000000000005";
const WORDS: &str = "secret-plan-k7 for the release";

fn tower(name: &str) -> (Arc<App>, Arc<FakeWays>) {
    let ways = Arc::new(FakeWays::default());
    let settings = serde_json::json!({ "station": "mac", "peers_on": true, "peers": [{ "name": "windows", "side": "a", "secret": SECRET }] });
    let app = app_on(name, settings, Arc::new(edges::procs::SystemProcs), Some(ways.clone()));
    (app, ways)
}

pub(super) fn pair() -> String {
    peer::pair_of(SECRET).unwrap()
}

/// An agent here, checked in with a way to reach it that the stand-in takes.
pub(super) fn agent(app: &App, id: &str, cwd: &str) {
    let mut inner = app.change();
    inner.check_in(&airband_core::agent::Agent { cwd: Some(cwd.into()), deliver: Some(Deliver::Command { argv: vec!["true".into()] }), ..crate::adapters::agent_with(id, "test") }).unwrap();
}

pub(super) fn call(method: Method, path: &str, body: Value) -> Call {
    Call { t: now_ms(), id: config::random_hex(6), method, path: path.into(), body, schema: peer::SCHEMA.into(), presence: Default::default() }
}

fn send(to: &str, hop: u8, words: &str, thread: &str) -> Call {
    send_as(to, hop, words, thread, false)
}

/// The same, or a request to start a new agent there (`start_agent`).
fn send_as(to: &str, hop: u8, words: &str, thread: &str, start: bool) -> Call {
    let from = Teammate { family: None, to_id: None, computer: "windows".into(), agent: "w1".into(), callsign: "airband one".into(), hop, to: Some(to.into()), start, send_now: false, start_as: None };
    let message = a2a::Message { message_id: config::random_hex(8), context_id: Some(thread.into()), task_id: None, role: a2a::Role::User, parts: vec![a2a::Part::text(words)], metadata: None, extensions: Vec::new(), reference_task_ids: Vec::new() }.with(peer::TEAMMATE, &from);
    let request = a2a::Request::new("r1", a2a::Call::SendMessage(Box::new(a2a::SendMessageRequest { message, metadata: None })));
    call(Method::Post, "/v1/peer/a2a", serde_json::to_value(request).unwrap())
}

async fn sent_task(app: &Arc<App>, c: Call) -> a2a::Task {
    let (status, body) = inbound::answer(app, &pair(), &c).await;
    assert_eq!(status, 200);
    match serde_json::from_value::<a2a::Response>(body).unwrap().read::<a2a::SendMessageResponse>().unwrap() {
        a2a::SendMessageResponse::Task(t) => t,
        a2a::SendMessageResponse::Message(_) => panic!("answered with a message"),
    }
}

fn refused_of(t: &a2a::Task) -> Option<Refused> {
    t.said_by::<Note>(peer::TEAMMATE).and_then(|n| n.refused)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_peer_reaches_no_radio_route_and_no_route_but_its_own() {
    let (app, _) = tower("peer-routes");
    // every route a radio has: utterances, cards' answers, settings, starting agents, taking over, accounts
    for (name, method, path) in radio_at::ALL {
        let (status, body) = inbound::answer(&app, &pair(), &call(*method, path, Value::Null)).await;
        assert_eq!(serde_json::from_value::<Refusal>(body).ok(), Some(crate::tower::Shut::NotForPeers.refusal()), "{name}");
        assert_eq!(status, 403, "{name}");
    }
    for (method, path) in [(Method::Get, "/v1/peer/a2a"), (Method::Post, "/v1/peer/cards"), (Method::Post, "/v1/agent/send"), (Method::Post, "/v1/agent/report"), (Method::Get, "/v1/status")] {
        let (_, body) = inbound::answer(&app, &pair(), &call(method, path, Value::Null)).await;
        assert_eq!(serde_json::from_value::<Refusal>(body).ok(), Some(crate::tower::Shut::NotForPeers.refusal()), "{path}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_peer_never_settles_a_card_even_naming_it() {
    let (app, _) = tower("peer-card");
    agent(&app, "a1", "/w/shop");
    // a card open on his phone, as a tool's request puts it there
    let permit = "p1".to_string();
    app.change().permits.insert(permit.clone(), Permit { always: None, agent_id: "a1".into(), entry: "c1".into(), decided: None, asked: Instant::now(), polled: Instant::now(), question: None, multiple: false, until: None, asker: None });
    // what a radio would send to answer it, sent by a peer
    let body = serde_json::json!({ "text": "allow", "re": permit });
    for (_, method, path) in radio_at::ALL {
        inbound::answer(&app, &pair(), &call(*method, path, body.clone())).await;
    }
    assert_eq!(permit::state(&app, &permit, 0).await.state, airband_core::agent::Leave::Pending);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_message_is_delivered_framed_as_another_agents_and_its_answer_ends_the_task() {
    let (app, ways) = tower("peer-deliver");
    agent(&app, "a1", "/w/shop");
    logged::take();
    let t = sent_task(&app, send("shop", 1, WORDS, "th1")).await;
    assert_eq!(t.status.state, TaskState::Submitted);
    until(|| !crate::lock::held(&ways.0).is_empty()).await;
    turn_begun(&app, "a1").await;
    let (to, words) = crate::lock::held(&ways.0)[0].clone();
    assert_eq!(to, "a1");
    assert!(words.starts_with("From airband one on windows, another agent.") && words.ends_with(WORDS), "{words}");
    // its turn is the peer's: what it sends now is one hop further
    assert_eq!(app.peers.look(|st| st.hop_for("a1")), 2);
    turn_ended(&app, "a1", TurnEnd::Said("Shipped 0.9.19".into()));
    let (_, body) = inbound::answer(&app, &pair(), &call(Method::Post, "/v1/peer/a2a", serde_json::to_value(a2a::Request::new("r2", a2a::Call::GetTask(a2a::GetTaskRequest { id: t.id.clone(), history_length: None }))).unwrap())).await;
    let done: a2a::Task = serde_json::from_value::<a2a::Response>(body).unwrap().read().unwrap();
    assert_eq!(done.status.state, TaskState::Completed);
    assert_eq!(done.status.message.unwrap().words(), "Shipped 0.9.19");
    assert_eq!(app.peers.look(|st| st.hop_for("a1")), 1, "the turn after is its own");
    // the log has ids, sizes and hops: never the words, and never the pair's secret
    let log = logged::take();
    assert!(!log.is_empty());
    assert!(!log.iter().any(|l| l.contains("secret-plan") || l.contains("Shipped") || l.contains(SECRET)), "{log:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_fourth_hop_is_refused_and_nothing_is_delivered() {
    let (app, ways) = tower("peer-hop");
    agent(&app, "a1", "/w/shop");
    let t = sent_task(&app, send("shop", peer::HOP_MOST + 1, WORDS, "th")).await;
    assert_eq!((t.status.state, refused_of(&t)), (TaskState::Rejected, Some(Refused::HopLimit { hop: peer::HOP_MOST + 1 })));
    let t = sent_task(&app, send("shop", peer::HOP_MOST, WORDS, "th")).await;
    assert_eq!(t.status.state, TaskState::Submitted);
    until(|| crate::lock::held(&ways.0).len() == 1).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_thread_past_its_limit_is_paused() {
    let (app, _) = tower("peer-limit");
    agent(&app, "a1", "/w/shop");
    for _ in 0..peer::THREAD_MOST {
        assert_eq!(sent_task(&app, send("shop", 1, "go", "busy")).await.status.state, TaskState::Submitted);
    }
    let t = sent_task(&app, send("shop", 1, "go", "busy")).await;
    assert_eq!(refused_of(&t), Some(Refused::Paused { why: peer::Paused::Thread }));
    // another thread is not held up by it
    assert_eq!(sent_task(&app, send("shop", 1, "go", "quiet")).await.status.state, TaskState::Submitted);
}

#[tokio::test(flavor = "multi_thread")]
async fn on_by_default_and_turning_off_refuses_and_blocks_introductions() {
    let ways = Arc::new(FakeWays::default());
    // settings as a new install has them: cross-agent orchestration is on by default
    let app = app_on("peer-default", serde_json::json!({ "station": "mac", "peers": [{ "name": "windows", "side": "a", "secret": SECRET }] }), Arc::new(edges::procs::SystemProcs), Some(ways.clone()));
    agent(&app, "a1", "/w/shop");
    assert!(app.cfg().peers_on, "on by default on new installs");
    let router = crate::tower::http::router(app.clone());
    let intro = serde_json::json!({ "change": "introduce", "secret": "ab".repeat(32), "side": "b", "name": "linux" });
    let introduce = |body: serde_json::Value| radio_post(router.clone(), body);
    // can introduce right away without toggling an experimental flag
    assert_eq!(introduce(intro.clone()).await, 200);
    assert_eq!(app.cfg().peers.len(), 2);
    // turning it off explicitly still stops introductions and peer calls
    assert_eq!(introduce(serde_json::json!({ "change": "switch", "on": false })).await, 200);
    assert!(!app.cfg().peers_on);
    for c in [send("shop", 1, WORDS, "th"), call(Method::Get, "/v1/peer/cards", Value::Null)] {
        let (_, body) = inbound::answer(&app, &pair(), &c).await;
        assert_eq!(serde_json::from_value::<Refusal>(body).ok(), Some(crate::tower::Shut::PeersOff.refusal()));
    }
    assert_eq!(send_local(&app, "a1").await.note.refused, Some(Refused::Off));
    assert!(crate::lock::held(&ways.0).is_empty());
    assert_eq!(introduce(intro.clone()).await, 403);
    // turning it back on works again
    assert_eq!(introduce(serde_json::json!({ "change": "switch", "on": true })).await, 200);
    assert!(app.cfg().peers_on);
    assert_eq!(introduce(intro).await, 200);
    // the old switch for agents starting agents is taken from a radio that still sends it, and changes nothing
    assert_eq!(introduce(serde_json::json!({ "change": "starts", "on": false })).await, 200);
    // an older phone's switch for agent teams, which are always on now: taken, and off changes nothing
    assert_eq!(introduce(serde_json::json!({ "change": "engine", "on": false })).await, 200);
    assert!(app.cfg().peers_on);
    assert_eq!(introduce(serde_json::json!({ "change": "engine", "on": true })).await, 200);
    assert!(app.cfg().peers_on);
}

#[tokio::test(flavor = "multi_thread")]
async fn turned_off_what_waits_is_let_go_and_the_agent_that_asked_is_told() {
    let (app, ways) = tower("peer-off");
    agent(&app, "a1", "/w/shop");
    // a message from the other computer at work here, and one an agent here waits on an answer to
    let t = sent_task(&app, send("shop", 1, WORDS, "th")).await;
    until(|| !crate::lock::held(&ways.0).is_empty()).await;
    app.peers.with(|st| st.outbound.insert("out1".into(), Outbound { send_now: false, pair: pair(), to: peer::Address::parse("windows/airband").unwrap(), to_id: None, thread: "th2".into(), asker: "a1".into(), line: None, state: TaskState::Working, note: Note { hop: 1, ..Note::default() }, reply: None, reply_line: None, reply_from: None, told: false, waiters: 0, back: false, answer_files: Vec::new(), files_failed: false, rev: 0 }));
    app.settings.change(|cfg| cfg.peers_on = false).unwrap();
    turned_off(&app);
    assert_eq!(app.peers.look(|st| st.inbound[&t.id].state), TaskState::Canceled);
    assert_eq!(app.peers.look(|st| (st.outbound["out1"].state, st.outbound["out1"].note.refused.clone())), (TaskState::Rejected, Some(Refused::Off)));
    until(|| crate::lock::held(&ways.0).len() == 2).await;
    let (to, told) = crate::lock::held(&ways.0)[1].clone();
    assert_eq!(to, "a1");
    assert!(told.ends_with(crate::teammates::OFF), "{told}");
    // and nothing more comes in or goes out
    let (_, body) = inbound::answer(&app, &pair(), &send("shop", 1, WORDS, "th3")).await;
    assert_eq!(serde_json::from_value::<Refusal>(body).ok(), Some(crate::tower::Shut::PeersOff.refusal()));
    assert_eq!(send_local(&app, "a1").await.note.refused, Some(Refused::Off));
}

async fn send_local(app: &Arc<App>, from: &str) -> peer::local::TaskView {
    let ask = peer::local::Send { from: peer::local::Sender { held: None, agent: Some(from.into()), ancestors: Vec::new() }, to: peer::Address::parse("windows/airband").unwrap(), text: WORDS.into(), thread: None, start: false, send_now: false, start_as: None, files: Vec::new(), reason: None, secret: false };
    outbound::send(app, ask).await
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agent_the_tower_does_not_know_cannot_send_and_one_past_the_hops_is_stopped_here() {
    let (app, _) = tower("peer-out");
    agent(&app, "a1", "/w/shop");
    assert_eq!(send_local(&app, "nobody").await.note.refused, Some(Refused::UnknownSender));
    // a turn a third-hop message started: what it sends would be the fourth
    app.peers.with(|st| st.turns.insert("a1".into(), Turn { hop: peer::HOP_MOST, thread: "t".into(), task: None }));
    assert_eq!(send_local(&app, "a1").await.note.refused, Some(Refused::HopLimit { hop: peer::HOP_MOST + 1 }));
}

/// A program that does nothing and ends at once, on this kind of computer.
const DOES_NOTHING: &[&str] = if cfg!(windows) { &["cmd", "/c", "exit"] } else { &["true"] };

/// A tower that lets agents start agents, with a usual launcher that hands an agent off, and a team whose agent
/// has gone, in a folder that is there.
fn tower_that_starts(name: &str) -> (Arc<App>, Arc<FakeWays>, std::path::PathBuf) {
    let ways = Arc::new(FakeWays::default());
    let folder = std::env::temp_dir().join(format!("airband-peer-start-{}", config::random_hex(4))).join("shop");
    std::fs::create_dir_all(&folder).unwrap();
    let settings = serde_json::json!({ "station": "mac", "peers_on": true, "peers": [{ "name": "windows", "side": "a", "secret": SECRET }], "launcher": "mine", "launchers": { "mine": { "harness": "tool-one", "argv": DOES_NOTHING } } });
    let app = app_on(name, settings, Arc::new(edges::procs::SystemProcs), Some(ways.clone()));
    (app, ways, folder)
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agent_asked_for_by_another_computer_is_started_at_once_with_a_line_that_says_so_and_no_card() {
    let (app, _ways, folder) = tower_that_starts("peer-starts");
    agent(&app, "a1", &folder.display().to_string());
    app.change().remove("a1");
    let t = sent_task(&app, send("shop", 2, WORDS, "th")).await;
    assert_eq!(t.said_by::<Note>(peer::TEAMMATE).and_then(|n| n.waiting), None, "nothing waits on him");
    // started by his usual launcher, which hands it off with the message as its task
    let state = || app.peers.look(|st| st.inbound.get(&t.id).map(|t| t.state));
    until(|| state() == Some(TaskState::Completed)).await;
    let inner = app.read();
    assert!(inner.log.iter().all(|e| e.permit.is_none()) && inner.permits.is_empty(), "no card");
    let said = inner.log.iter().find(|e| e.full == cards::started_line("shop", "airband one", "windows")).expect("a line in his chat");
    assert_eq!((said.from.as_str(), said.kind), ("windows · airband one", Some(Kind::Fyi)));
    drop(inner);
    // the hop limit still holds before anything starts
    let past = sent_task(&app, send("shop", peer::HOP_MOST + 1, WORDS, "th2")).await;
    assert_eq!(refused_of(&past), Some(Refused::HopLimit { hop: peer::HOP_MOST + 1 }));
    // a team that is not here is refused with the teams there are
    let none = sent_task(&app, send_as("nowhere", 1, WORDS, "th3", true)).await;
    assert!(matches!(refused_of(&none), Some(Refused::NoSuchAgent { names }) if names == ["shop"]));
    let _ = std::fs::remove_dir_all(folder.parent().unwrap());
}

/// An agent answering another agent ends by asking him, the user, to decide something. Read as that, its own
/// line is a card in its chat with the answers as buttons, which wakes nobody and is not read out; the copy the
/// other agent was sent stays a note.
#[tokio::test(flavor = "multi_thread")]
async fn a_decision_asked_of_him_in_an_answer_to_another_agent_is_a_quiet_card_in_its_own_chat() {
    use airband_core::agent::{AgentEvent, Event};
    let (app, ways) = tower("peer-answer-asks");
    agent(&app, "a2", "/w/airband");
    let _t = sent_task(&app, send("airband", 1, "Which rides are ready?", "th1")).await;
    until(|| !crate::lock::held(&ways.0).is_empty() && answering(&app, "a2") == Some(PeerTurn::Between)).await;
    let a2 = app.read().find("a2").unwrap().agent.clone();
    const WORDS: &str = "Ten are written up. Which should I build?";
    crate::tower::intake::take(&app, AgentEvent { id: "e1".into(), ..AgentEvent::new(a2, Event::Said { text: WORDS.into(), kind: None, turn: None }) }).unwrap();
    let own = app.read().log.iter().find(|e| e.full == WORDS && e.peer.is_none()).map(|e| e.id.clone()).unwrap();
    let asks = judge::Judged { kind: Kind::NeedsYou, say: "Which should I build?".into(), cut: true, options: vec!["The first".into(), "All".into()], recommended: Some(0), read: None, background: false, own_session: false, whole: false };
    app.change().fill(&own, &asks);
    let inner = app.read();
    let e = inner.entry(&own).unwrap();
    assert_eq!((e.kind, e.options.len(), e.recommended), (Some(Kind::NeedsYou), 2, Some(0)));
    assert!(!e.aloud.unheard(), "it is not read out");
    for copy in inner.log.iter().filter(|e| e.full == WORDS && e.peer.is_some()) {
        assert_eq!((copy.kind, copy.options.len()), (Some(Kind::Fyi), 0), "the other agent's copy stays a note");
    }
}

/// pc bb airband 2 answering airband 1, the Mac's agent: the words that end its turn go back to airband 1 as its
/// answer. Its own line in his chat is a note between agents from the start, whatever its tool called it, and
/// stays one once read as anything but a decision asked of him: what one agent asks the other is never a
/// question of his, so never something his words are taken to answer. What it says in the turn after, its own,
/// is an ordinary line to him.
#[tokio::test(flavor = "multi_thread")]
async fn an_agents_answer_to_another_computers_agent_is_a_note_never_a_question_to_him() {
    use airband_core::agent::{AgentEvent, Attention, Event};
    let (app, ways) = tower("peer-answer-note");
    agent(&app, "a2", "/w/airband");
    let t = sent_task(&app, send("airband", 1, "Can you run the Windows build?", "th1")).await;
    until(|| !crate::lock::held(&ways.0).is_empty() && answering(&app, "a2") == Some(PeerTurn::Between)).await;
    let a2 = app.read().find("a2").unwrap().agent.clone();
    let said = |id: &str, text: &str| AgentEvent { id: id.into(), ..AgentEvent::new(a2.clone(), Event::Said { text: text.into(), kind: Some(Attention::NeedsYou), turn: None }) };
    crate::tower::intake::take(&app, said("e1", "Build passed. Want me to publish it?")).unwrap();
    let line = |words: &str| app.read().log.iter().find(|e| e.full == words).map(|e| (e.kind, e.peer_turn.is_some(), e.id.clone())).unwrap();
    let (kind, between, id) = line("Build passed. Want me to publish it?");
    assert_eq!((kind, between), (Some(Kind::Fyi), true));
    assert!(!app.read().open_ids().contains(&id), "not a question of his");
    // what is made of it is a note, as a message between agents is
    let read = judge::Judged { kind: Kind::Report, say: "The build passed.".into(), cut: false, options: Vec::new(), recommended: None, read: None, background: false, own_session: false, whole: false };
    app.change().fill(&id, &read);
    assert_eq!(line("Build passed. Want me to publish it?").0, Some(Kind::Fyi));
    {
        let inner = app.read();
        assert_eq!(inner.item(inner.entry(&id).unwrap()).peer, Some(PeerTurn::Between));
    }
    // the task is answered with them
    let (_, body) = inbound::answer(&app, &pair(), &call(Method::Post, "/v1/peer/a2a", serde_json::to_value(a2a::Request::new("r2", a2a::Call::GetTask(a2a::GetTaskRequest { id: t.id.clone(), history_length: None }))).unwrap())).await;
    let done: a2a::Task = serde_json::from_value::<a2a::Response>(body).unwrap().read().unwrap();
    assert_eq!(done.status.message.unwrap().words(), "Build passed. Want me to publish it?");
    // its next turn is its own: a line to him
    crate::tower::intake::take(&app, said("e2", "Should I tag 0.9.31?")).unwrap();
    let (kind, between, _) = line("Should I tag 0.9.31?");
    assert_eq!((kind, between), (Some(Kind::NeedsYou), false));
}

/// airband one asked airband workflow, on the same computer, and its answer came back: airband one's tool let it
/// in a moment later (a receipt), not at once. The words that end the turn the answer started are for that agent,
/// so a note between agents, never a question of his; the turn after is its own again.
#[tokio::test(flavor = "multi_thread")]
async fn words_after_an_answer_let_in_later_are_a_note_between_agents() {
    use airband_core::agent::{AgentEvent, Attention, Came, Event};
    let (app, _ways) = tower("peer-reply-note");
    agent(&app, "a1", "/w/airband");
    // the answer to its own message went to its tool, which will say later whether it lets it in
    app.change().hand("r1", "a1", "airband workflow".into(), &[]);
    app.peers.with(|st| st.replies.insert("r1".into(), ("a1".into(), Turn::back(1, "th1"))));
    assert!(answering(&app, "a1").is_none(), "not the peer's while its tool has not let it in");
    app.change().came("r1", Came::Delivered);
    assert_eq!(answering(&app, "a1"), Some(PeerTurn::AfterReply));
    let a1 = app.read().find("a1").unwrap().agent.clone();
    let said = |id: &str, text: &str| AgentEvent { id: id.into(), ..AgentEvent::new(a1.clone(), Event::Said { text: text.into(), kind: Some(Attention::NeedsYou), turn: None }) };
    crate::tower::intake::take(&app, said("e1", "When 0.9.38 is on main, tell me the field's name.")).unwrap();
    let line = |words: &str| app.read().log.iter().find(|e| e.full == words).map(|e| (e.kind, e.peer_turn.is_some())).unwrap();
    assert_eq!(line("When 0.9.38 is on main, tell me the field's name."), (Some(Kind::Fyi), true));
    // its next turn is its own: a line to him
    crate::tower::intake::take(&app, said("e2", "Should I tag 0.9.38?")).unwrap();
    assert_eq!(line("Should I tag 0.9.38?"), (Some(Kind::NeedsYou), false));
}

/// What the original agent did with the answer can be a result for the user. An answer it
/// passes on, a question to its teammate and a turn spent waiting all stay quiet.
#[tokio::test]
async fn after_a_reply_only_a_result_for_his_task_reaches_the_chat() {
    use airband_core::agent::{AgentEvent, Event};
    use crate::tower::edges::models::FakeModel;
    let (app, _ways) = tower("peer-result");
    agent(&app, "lead", "/w/shop");
    let s = app.read().find("lead").unwrap().clone();
    let ask = |id: &str, text: &str| app.change().record(Entry::his(id.into(), std::slice::from_ref(&s), text.into()));
    let say = |hop: u8, text: &str| {
        app.peers.with(|st| st.turns.insert("lead".into(), Turn::back(hop, "thread")));
        crate::tower::intake::take(&app, AgentEvent::new(s.agent.clone(), Event::Said { text: text.into(), kind: None, turn: None })).unwrap();
        app.read().log.last().unwrap().id.clone()
    };
    let item = |id: &str| {
        let inner = app.read();
        inner.item(inner.entry(id).unwrap())
    };
    let report = r#"{"kind":"report","say":"The backup was verified and the first shop is live."}"#;
    let result = "I took over the shops, verified the backup and published the first one.";
    let unasked = say(1, result);
    ask("h1", "Take over the shops and publish the first one.");
    assert!(item(&unasked).asked.is_none(), "a later request cannot make old news a result");
    for (id, verdict) in [
        (unasked, Ok(report)),
        (say(2, result), Ok(report)),
        (say(1, "Thanks, got it."), Ok(r#"{"kind":"fyi","say":"Got it."}"#)),
        (say(1, "Tell me when the build lands."), Ok(r#"{"kind":"needs-you","say":"Ready?","options":["Yes","No"]}"#)),
        (say(1, "Waiting for the upload."), Ok(r#"{"kind":"report","say":"Uploading.","background":true}"#)),
        (say(1, "Still here."), Err("no model")),
    ] {
        let line = item(&id);
        let j = judge::summarize_by(&FakeModel::answers(verdict), &app.cfg(), &line).await.unwrap_or_else(|| judge::Judged::unread(&line));
        app.change().fill(&id, &j);
        let inner = app.read();
        let m = inner.message(inner.entry(&id).unwrap());
        assert_eq!(m.kind, Some(Kind::Fyi), "{}", line.full);
        assert!(!m.news && m.options.is_empty() && !inner.open_ids().contains(&id));
    }
    let id = say(1, result);
    ask("h2", "What about the next shop?");
    let line = item(&id);
    assert_eq!(line.peer, Some(PeerTurn::AfterReply));
    assert_eq!(line.asked.as_deref(), Some("Take over the shops and publish the first one."));
    let model = FakeModel::answers(Ok(report));
    let j = judge::summarize_by(&model, &app.cfg(), &line).await.unwrap();
    assert!(crate::lock::held(&model.heard)[0].contains("Another agent replied to this agent."));
    app.change().fill(&id, &j);
    let inner = app.read();
    let e = inner.entry(&id).unwrap();
    assert_eq!(inner.message(e).kind, Some(Kind::Report));
    assert!(e.exchange().is_none() && !inner.open_ids().contains(&id));
}

/// Waits up to 60 s: a test that starts a real process can take tens of seconds when every test runs at once.
pub(super) async fn until(what: impl Fn() -> bool) {
    for _ in 0..3000 {
        if what() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("it never came");
}

/// The stand-in has the words a moment before the tower notes that the turn is the peer's: waited for before a test
/// looks at that turn or ends it.
async fn turn_begun(app: &App, agent: &str) {
    until(|| app.peers.look(|st| st.turns.contains_key(agent))).await;
}

#[test]
fn an_answer_puts_the_agent_that_asked_back_in_the_turn_it_asked_from() {
    let mut st = State::default();
    // it asked on its own (hop 1): the answer is a turn of its own again, and it asks again at hop 1
    st.turns.insert("a".into(), Turn::back(1, "th"));
    assert_eq!((st.hop_for("a"), st.thread_for("a").as_deref()), (1, Some("th")));
    // it asked while passing on a message of hop 2 (at hop 3): what it sends on the answer is hop 3 again
    st.turns.insert("a".into(), Turn::back(3, "th"));
    assert_eq!(st.hop_for("a"), 3);
}

/// A radio's `POST /v1/radio/peer` through the tower's own routes: its status.
async fn radio_post(router: axum::Router, body: serde_json::Value) -> u16 {
    use ::tower::ServiceExt;
    use airband_core::radio::wire::Endpoint;
    let ask = axum::http::Request::builder()
        .method("POST")
        .uri(<radio_at::Peer as Endpoint>::PATH)
        .header("authorization", "Bearer radio")
        .header(airband_core::radio::SCHEMA_HEADER, airband_core::radio::SCHEMA)
        .header("content-type", "application/json")
        .extension(crate::tower::http::RadioId("phone".into()))
        .body(axum::body::Body::from(serde_json::to_vec(&body).unwrap()))
        .unwrap();
    router.oneshot(ask).await.unwrap().status().as_u16()
}

#[test]
fn his_coding_tools_are_given_airbands_server_and_keep_it_while_messages_between_computers_are_off() {
    let home = std::env::temp_dir().join(format!("airband-peer-tools-{}", config::random_hex(4)));
    std::fs::create_dir_all(home.join(".claude")).unwrap();
    std::fs::write(home.join(".claude.json"), "{\"numStartups\":1}").unwrap();
    config::tests_home::set(home.clone());
    let (app, _) = tower("peer-tools");
    let server = || serde_json::from_str::<Value>(&std::fs::read_to_string(home.join(".claude.json")).unwrap()).unwrap()["mcpServers"]["airband"].clone();
    // a copy that is not the installed one (a build, a scratch copy) leaves his settings as they are
    let mut not = ToolsTold::default();
    tell_tools_as(&mut not, None);
    assert_eq!(std::fs::read_to_string(home.join(".claude.json")).unwrap(), "{\"numStartups\":1}");
    let me = std::env::current_exe().ok();
    let mut was = ToolsTold::default();
    tell_tools_as(&mut was, me.clone());
    assert_eq!(server()["args"], serde_json::json!(["mcp", crate::adapters::hooks::OURS]));
    assert_eq!(server()["command"].as_str().map(std::path::PathBuf::from), std::env::current_exe().ok());
    // his switch for other computers changes what the server lists, not whether it is there: sending him files stays
    app.settings.change(|cfg| cfg.peers_on = false).unwrap();
    tell_tools_as(&mut was, me.clone());
    assert_eq!(server()["args"], serde_json::json!(["mcp", crate::adapters::hooks::OURS]));
    // nothing more is done once it is there
    std::fs::write(home.join(".claude.json"), "{}").unwrap();
    tell_tools(&app, &mut was);
    tell_tools_as(&mut was, me);
    assert_eq!(std::fs::read_to_string(home.join(".claude.json")).unwrap(), "{}");
    let _ = std::fs::remove_dir_all(home);
}

/// A radio's `GET` of one of the tower's routes: its status and body.
async fn radio_get(router: axum::Router, path: &str) -> (u16, Value) {
    use ::tower::ServiceExt;
    let ask = axum::http::Request::builder()
        .method("GET")
        .uri(path)
        .header("authorization", "Bearer radio")
        .header(airband_core::radio::SCHEMA_HEADER, airband_core::radio::SCHEMA)
        .extension(crate::tower::http::RadioId("phone".into()))
        .body(axum::body::Body::empty())
        .unwrap();
    let answer = router.oneshot(ask).await.unwrap();
    let status = answer.status().as_u16();
    let bytes = axum::body::to_bytes(answer.into_body(), 1 << 20).await.unwrap();
    (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
}

#[tokio::test(flavor = "multi_thread")]
async fn his_phone_reads_a_conversation_whole_who_asked_whom_in_order_with_each_tasks_state() {
    use airband_core::radio::{PeerParty, PeerState, PeerThread};
    let (app, ways) = tower("peer-thread");
    agent(&app, "a1", "/w/shop");
    logged::take();
    // the other computer asks the agent here, and it answers
    let t = sent_task(&app, send("shop", 1, WORDS, "th1")).await;
    until(|| !crate::lock::held(&ways.0).is_empty()).await;
    turn_begun(&app, "a1").await;
    tokio::time::sleep(Duration::from_millis(3)).await;
    turn_ended(&app, "a1", TurnEnd::Said("Shipped 0.9.19".into()));
    tokio::time::sleep(Duration::from_millis(3)).await;
    // then it asks back in the same conversation, and is still waiting on the answer
    {
        let mut inner = app.change();
        line_with(&mut inner, "m-out", None, "Did the build pass?", peer_line("th1", Some("a1"), false, here_end("mac", "shop", Some("a1")), there_end("windows", "airband", None)), None, Vec::new());
    }
    app.peers.with(|st| st.outbound.insert("out1".into(), Outbound { send_now: false, pair: pair(), to: peer::Address::parse("windows/airband").unwrap(), to_id: None, thread: "th1".into(), asker: "a1".into(), line: Some("m-out".into()), state: TaskState::Working, note: Note { hop: 1, ..Note::default() }, reply: None, reply_line: None, reply_from: None, told: false, waiters: 0, back: false, answer_files: Vec::new(), files_failed: false, rev: 0 }));
    // and a conversation of its own, which is not in it
    sent_task(&app, send("shop", 1, "elsewhere", "th2")).await;

    let router = crate::tower::http::router(app.clone());
    let (status, body) = radio_get(router.clone(), "/v1/radio/thread/th1").await;
    assert_eq!(status, 200, "{body}");
    let thread: PeerThread = serde_json::from_value(body).unwrap();
    let here = PeerParty { computer: "mac".into(), agent: here_name(&app.read(), "a1").unwrap() };
    let there = PeerParty { computer: "windows".into(), agent: "airband one".into() };
    let windows = PeerParty { computer: "windows".into(), agent: "airband".into() };
    let said: Vec<(&str, &PeerParty, &PeerParty, bool, PeerState)> = thread.turns.iter().map(|t| (t.text.as_str(), &t.from, &t.to, t.answer, t.state)).collect();
    assert_eq!(said, vec![(WORDS, &there, &here, false, PeerState::Done), ("Shipped 0.9.19", &here, &there, true, PeerState::Done), ("Did the build pass?", &here, &windows, false, PeerState::Working)]);
    assert_eq!(thread.turns[0].task, t.id);
    // each of its lines in the chat says which conversation it is, and which agent here; the answer is that
    // agent's own, which its chat already has
    let peer_of = |id: &str| {
        let inner = app.read();
        inner.entry(id).and_then(|e| inner.message(e).peer)
    };
    let asked = peer_of(thread.turns[0].id.as_str()).unwrap();
    assert_eq!((asked.thread.as_str(), asked.agent.as_ref().map(|a| a.as_str()), asked.own_answer), ("th1", Some("a1"), false));
    assert!(peer_of(thread.turns[1].id.as_str()).unwrap().own_answer);
    // and who wrote it to whom, as typed ends: the agent there by the id it sent, the agent here by its own, in
    // the badge it is drawn in
    let (a1, badge) = {
        let inner = app.read();
        (here_name(&inner, "a1").unwrap(), inner.find("a1").map(|s| inner.called(s).badge))
    };
    let (there, here) = (there_end("windows", "airband one", Some("w1")), PeerEnd { badge, ..here_end("mac", &a1, Some("a1")) });
    assert_eq!((asked.writer.as_ref(), asked.reader.as_ref()), (Some(&there), Some(&here)), "asked from there");
    let answered = peer_of(thread.turns[1].id.as_str()).unwrap();
    assert_eq!((answered.writer.as_ref(), answered.reader.as_ref()), (Some(&here), Some(&there)), "answered from here");
    // the words that stand for them, for what is said rather than drawn, are made from those ends
    let from_of = |id: &str| {
        let inner = app.read();
        inner.entry(id).map(|e| inner.message(e).from)
    };
    assert_eq!(from_of(thread.turns[0].id.as_str()), Some(PeerLine::said(&there, &here)));
    // one this computer has none of is gone
    let (status, _) = radio_get(router, "/v1/radio/thread/nothing").await;
    assert_eq!(status, Refusal::Gone.status());
    // and the log never has the words
    let log = logged::take();
    assert!(!log.iter().any(|l| l.contains("secret-plan") || l.contains("Shipped") || l.contains("build pass")), "{log:?}");
}

/// A tower called `station` linked to one other computer called `other`, with deliveries kept.
pub(super) fn tower_linked(name: &str, station: &str, other: &str, side: &str) -> (Arc<App>, Arc<FakeWays>) {
    let ways = Arc::new(FakeWays::default());
    let settings = serde_json::json!({ "station": station, "peers_on": true, "peers": [{ "name": other, "side": side, "secret": SECRET }] });
    (app_on(name, settings, Arc::new(edges::procs::SystemProcs), Some(ways.clone())), ways)
}

pub(super) fn as_agent(id: &str) -> peer::local::Sender {
    peer::local::Sender { held: None, agent: Some(id.into()), ancestors: Vec::new() }
}

async fn send_to(app: &Arc<App>, from: &str, to: peer::Address, words: &str) -> peer::local::TaskView {
    outbound::send(app, peer::local::Send { from: as_agent(from), to, text: words.into(), thread: None, start: false, send_now: false, start_as: None, files: Vec::new(), reason: None, secret: false }).await
}

/// The agents on this computer are listed first, marked as here, without the agent that asks; his other
/// computers after, as before.
#[tokio::test(flavor = "multi_thread")]
async fn the_list_has_this_computers_agents_marked_here_but_not_the_one_asking() {
    let (app, _) = tower_linked("own-list", "mac", "pc-aa", "a");
    agent(&app, "a1", "/w/airband");
    agent(&app, "a2", "/w/airband");
    let two = here_name(&app.read(), "a2").unwrap();
    let listed = outbound::list(&app, Some(&as_agent("a1"))).await;
    assert!(!listed.off);
    let here = &listed.computers[0];
    assert_eq!((here.name.as_str(), here.here), ("mac", true));
    let agents: Vec<(&str, &str)> = here.agents.as_ref().unwrap().iter().map(|c| (c.agent.as_str(), c.callsign.as_str())).collect();
    assert_eq!(agents, vec![("a2", two.as_str())]);
    assert_eq!((listed.computers[1].name.as_str(), listed.computers[1].here), ("pc-aa", false));
    assert_eq!(serde_json::to_value(&listed).unwrap()["computers"][0]["here"], true, "marked as data");
    assert!(serde_json::to_value(&listed).unwrap()["computers"][1].get("here").is_none(), "another computer reads as before");
    // asked by nobody it knows (his own terminal), every agent here
    assert_eq!(outbound::list(&app, None).await.computers[0].agents.as_ref().unwrap().len(), 2);
    // off, nothing here is listed: the rule for agents here is the switch's, as between computers
    app.settings.change(|c| c.peers_on = false).unwrap();
    let off = outbound::list(&app, Some(&as_agent("a1"))).await;
    assert!(off.off && off.computers.iter().all(|c| !c.here && c.agents.is_none()), "{off:?}");
}

/// A message to an agent on this computer is delivered here, by the tower's own delivery, as one from another
/// agent; its answer comes back to the agent that asked; the hop and the line in his chat are as between computers.
#[tokio::test(flavor = "multi_thread")]
async fn a_message_to_an_agent_here_is_delivered_here_and_its_answer_comes_back() {
    let (app, ways) = tower_linked("own-send", "mac", "pc-ab", "a");
    agent(&app, "a1", "/w/airband");
    agent(&app, "a2", "/w/airband");
    let (one, two) = {
        let inner = app.read();
        (here_name(&inner, "a1").unwrap(), here_name(&inner, "a2").unwrap())
    };
    let t = send_to(&app, "a1", peer::Address::parse(&format!("mac/{two}")).unwrap(), WORDS).await;
    assert_eq!((t.note.refused.as_ref(), t.to.computer.as_str(), t.to.agent.as_str()), (None, "mac", two.as_str()), "{t:?}");
    until(|| !crate::lock::held(&ways.0).is_empty()).await;
    let (to, words) = crate::lock::held(&ways.0)[0].clone();
    assert_eq!(to, "a2");
    assert!(words.starts_with(&format!("From {one} on mac, another agent.")) && words.ends_with(WORDS), "{words}");
    // Seeing the write in the fake transport precedes its receipt. Once
    // accepted, what it sends now is one hop further.
    until(|| app.peers.look(|st| st.turns.contains_key("a2"))).await;
    assert_eq!(app.peers.look(|st| st.hop_for("a2")), 2);
    // one line in his chat, the asking agent's
    let line_id = app.peers.look(|st| st.outbound.get(&t.id).and_then(|o| o.line.clone())).unwrap();
    let said = {
        let inner = app.read();
        inner.entry(&line_id).and_then(|e| inner.message(e).peer)
    }
    .unwrap();
    assert_eq!((said.agent.as_ref().map(|a| a.as_str()), said.wrote), (Some("a1"), true));
    // its answer ends the task, and goes to the agent that asked
    turn_ended(&app, "a2", TurnEnd::Said("Tests pass".into()));
    until(|| crate::lock::held(&ways.0).iter().any(|(to, w)| to == "a1" && w.ends_with("Tests pass"))).await;
    let done = outbound::view(&app, &t.id, 0).await.unwrap();
    assert_eq!((done.state, done.reply.as_deref()), (TaskState::Completed, Some("Tests pass")));
    // his phone reads it once, each line once
    let thread = thread(&app, &t.thread).unwrap();
    assert_eq!(thread.turns.iter().map(|t| (t.text.as_str(), t.answer)).collect::<Vec<_>>(), vec![(WORDS, false), ("Tests pass", true)]);
    // an agent's name alone finds it here too; its own name refuses with SelfAddress
    let t = send_to(&app, "a1", peer::Address::anywhere(&two), "again").await;
    assert_eq!((t.note.refused, t.to.computer.as_str()), (None, "mac"));
    let t = send_to(&app, "a1", peer::Address::parse(&format!("mac/{one}")).unwrap(), "me").await;
    assert_eq!(t.note.refused, Some(Refused::SelfAddress));
}

/// An agent held waiting on a task reads its answer there, and is not also given it as a message, however close
/// together the answer's coming and the wait's end are. Its answer is delivered when it has neither read it nor is
/// waiting on it, so the tasks are looked at all the while: none is ever ended with its wait over and not read.
#[tokio::test(flavor = "multi_thread")]
async fn an_answer_read_by_the_agent_waiting_on_it_is_never_also_delivered() {
    let (app, ways) = tower_linked("own-waited", "mac", "pc-aw", "a");
    agent(&app, "a1", "/w/airband");
    agent(&app, "a2", "/w/airband");
    let two = here_name(&app.read(), "a2").unwrap();
    let (over, watched) = (Arc::new(std::sync::atomic::AtomicBool::new(false)), Arc::new(std::sync::Mutex::new(std::collections::HashSet::new())));
    let looking = std::thread::spawn({
        let (app, over, watched) = (app.clone(), over.clone(), watched.clone());
        move || {
            let mut unread = std::collections::HashSet::new();
            while !over.load(std::sync::atomic::Ordering::SeqCst) {
                let waited = crate::lock::held(&watched).clone();
                app.peers.look(|st| unread.extend(st.outbound.iter().filter(|(id, t)| waited.contains(*id) && t.state.ended() && t.waiters == 0 && !t.told).map(|(id, _)| id.clone())));
            }
            unread.len()
        }
    });
    for round in 0..60 {
        let words = format!("question {round}");
        let t = send_to(&app, "a1", peer::Address::parse(&format!("mac/{two}")).unwrap(), &words).await;
        until(|| app.peers.look(|st| st.turns.contains_key("a2"))).await;
        let (waiting, id) = (app.clone(), t.id.clone());
        let read = tokio::spawn(async move {
            loop {
                let v = outbound::view(&waiting, &id, 20).await.unwrap();
                if v.state.ended() { return v }
            }
        });
        until(|| app.peers.look(|st| st.outbound[&t.id].waiters == 1)).await;
        crate::lock::held(&watched).insert(t.id.clone());
        turn_ended(&app, "a2", TurnEnd::Said(format!("answer {round}")));
        assert_eq!(read.await.unwrap().reply, Some(format!("answer {round}")));
    }
    tokio::time::sleep(Duration::from_millis(300)).await;
    over.store(true, std::sync::atomic::Ordering::SeqCst);
    assert_eq!(looking.join().unwrap(), 0, "answers whose wait was over before they counted as read, of 60");
    let twice: Vec<_> = crate::lock::held(&ways.0).iter().filter(|(to, _)| to == "a1").map(|(_, w)| w.lines().last().unwrap_or_default().to_string()).collect();
    assert!(twice.is_empty(), "read by the agent that waited, and delivered to it as well: {twice:?}");
}

/// A message between two agents on this computer names both ends by id, the one written to as well as the
/// one that wrote, on the asking line and on its answer: a radio draws each end's badge from its id.
#[tokio::test(flavor = "multi_thread")]
async fn a_line_between_agents_here_names_both_ends_by_id() {
    let (app, ways) = tower_linked("own-ends", "mac", "pc-ad", "a");
    agent(&app, "a1", "/w/airband");
    agent(&app, "a2", "/w/airband");
    let two = here_name(&app.read(), "a2").unwrap();
    let t = send_to(&app, "a1", peer::Address::parse(&format!("mac/{two}")).unwrap(), WORDS).await;
    let ends = |id: &str| {
        let inner = app.read();
        let p = inner.entry(id).and_then(|e| inner.message(e).peer).unwrap();
        (p.writer.and_then(|w| w.id).map(|a| a.into_string()), p.reader.and_then(|r| r.id).map(|a| a.into_string()))
    };
    let asked = app.peers.look(|st| st.outbound.get(&t.id).and_then(|o| o.line.clone())).unwrap();
    assert_eq!(ends(&asked), (Some("a1".into()), Some("a2".into())), "the asking line names the agent it went to by id");
    until(|| !crate::lock::held(&ways.0).is_empty()).await;
    // seeing the write precedes its receipt, and a turn that ends before the receipt answers nothing
    until(|| app.peers.look(|st| st.turns.contains_key("a2"))).await;
    turn_ended(&app, "a2", TurnEnd::Said("Tests pass".into()));
    until(|| thread(&app, &t.thread).is_some_and(|th| th.turns.len() == 2)).await;
    let answer = thread(&app, &t.thread).unwrap().turns[1].id.as_str().to_string();
    assert_eq!(ends(&answer), (Some("a2".into()), Some("a1".into())), "its answer names the agent that wrote it by id");
    // and each end here carries the badge it is drawn in now, for once it has ended
    let badges = {
        let inner = app.read();
        let p = inner.entry(&asked).and_then(|e| inner.message(e).peer).unwrap();
        let badge = |id: &str| inner.find(id).map(|s| inner.called(s).badge);
        ((p.writer.unwrap().badge, p.reader.unwrap().badge), (badge("a1"), badge("a2")))
    };
    assert!(badges.0.0.as_deref().is_some_and(|b| !b.is_empty()), "{badges:?}");
    assert_eq!(badges.0, badges.1);
}

/// A name more than one agent answers to, here and on another computer, sends nothing: the agent is told who it
/// could be, as `<computer>/<agent>`, to ask him which.
#[tokio::test(flavor = "multi_thread")]
async fn a_name_more_than_one_agent_answers_to_sends_nothing_and_names_them() {
    let (mac, mac_ways) = tower_linked("own-several-mac", "mac", "pc-ac", "a");
    let (pc, pc_ways) = tower_linked("own-several-pc", "pc-ac", "mac", "b");
    outbound::in_process::link("pc-ac", &pc);
    agent(&mac, "a1", "/w/shop");
    agent(&mac, "a2", "/w/airband");
    agent(&pc, "p1", "/w/airband");
    agent(&pc, "p2", "/w/site");
    let two = here_name(&mac.read(), "a2").unwrap();
    let (there, only_there) = {
        let inner = pc.read();
        (here_name(&inner, "p1").unwrap(), here_name(&inner, "p2").unwrap())
    };
    let t = send_to(&mac, "a1", peer::Address::anywhere("airband"), WORDS).await;
    assert_eq!(t.state, TaskState::Rejected);
    let Some(Refused::Several { mut names }) = t.note.refused else { panic!("{t:?}") };
    names.sort();
    assert_eq!(names, vec![format!("mac/{two}"), format!("pc-ac/{there}")]);
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert!(crate::lock::held(&mac_ways.0).is_empty() && crate::lock::held(&pc_ways.0).is_empty(), "nothing was delivered");
    // the same callsign on both (each team counts its own) is as ambiguous as a team's name
    let t = send_to(&mac, "a1", peer::Address::anywhere(&there), WORDS).await;
    assert!(matches!(t.note.refused, Some(Refused::Several { .. })), "{t:?}");
    // a name only the other computer's agent has finds it there
    let t = send_to(&mac, "a1", peer::Address::anywhere(&only_there), WORDS).await;
    assert_eq!((t.note.refused.as_ref(), t.to.computer.as_str()), (None, "pc-ac"), "{t:?}");
    until(|| crate::lock::held(&pc_ways.0).iter().any(|(to, _)| to == "p2")).await;
    // and one nobody has finds nobody, and says who there is
    let t = send_to(&mac, "a1", peer::Address::anywhere("nobody"), WORDS).await;
    let Some(Refused::NoSuchAgent { names }) = t.note.refused else { panic!("{t:?}") };
    assert!(names.contains(&format!("mac/{two}")) && names.contains(&format!("pc-ac/{there}")), "{names:?}");
}

/// A message between agents is recorded as a quiet note that is still to be summed up like an agent's report:
/// its line is the opening, folded, until the model has read it, and the judge is told it is between agents.
#[tokio::test(flavor = "multi_thread")]
async fn a_message_between_agents_is_a_quiet_note_still_to_be_summed_up() {
    let (app, _) = tower("peer-summed");
    let long = format!("{WORDS}. Merged the importer. The tests pass. {}", "Then the notes for the release, and the site. ".repeat(12));
    {
        let mut inner = app.change();
        line_with(&mut inner, "m-out", None, &long, peer_line("th1", Some("a1"), false, here_end("mac", "shop", Some("a1")), there_end("windows", "airband", None)), None, Vec::new());
    }
    let inner = app.read();
    let e = inner.entry("m-out").unwrap();
    assert_eq!((e.kind, e.short.as_deref(), e.aloud.clone(), e.agent.as_deref()), (Some(Kind::Fyi), None, Aloud::No, None), "a note, not read out and waking nobody");
    assert_eq!(inner.item(e).peer, Some(PeerTurn::Between));
    let m = inner.message(e);
    assert!(m.long && m.text.chars().count() < long.chars().count() && !m.news, "folded until summed up");
}

#[tokio::test(start_paused = true)]
async fn pending_deliveries_do_not_wake_their_own_subscriptions() {
    let (app, _) = tower("peer-pending-quiet");
    let from = Teammate { family: None, to_id: None, computer: "windows".into(), agent: "w1".into(), callsign: "shop".into(), hop: 1, to: None, start: false, send_now: false, start_as: None };
    app.change().hand("r1", "a1", "socket".into(), &[]);
    app.change().hand("r2", "a2", "socket".into(), &[]);
    app.peers.with(|st| {
        st.inbound.insert("t1".into(), Inbound { pair: pair(), thread: "th".into(), from, message: "m1".into(), agent: Some("a1".into()), state: TaskState::Submitted, note: Note::default(), reply: None, receipt: Some("r1".into()), permit: None, answer_files: Vec::new(), rev: 0 });
        st.replies.insert("r2".into(), ("a2".into(), Turn::back(1, "th2")));
    });
    let mut changes = app.peers.watch();
    let before = app.peers.look(|st| st.rev);
    for _ in 0..32 {
        settle_receipts(&app);
        assert!(!changes.has_changed().unwrap());
    }
    assert_eq!(app.peers.look(|st| st.rev), before);
    let follow = call(Method::Post, "/v1/peer/a2a", serde_json::to_value(a2a::Request::new("r3", a2a::Call::SubscribeToTask(a2a::TaskIdRequest { id: "t1".into() }))).unwrap());
    let start = tokio::time::Instant::now();
    let (_, body) = inbound::answer(&app, &pair(), &follow).await;
    let a2a::StreamResponse::Task(task) = serde_json::from_value::<a2a::Response>(body).unwrap().read().unwrap();
    assert_eq!(task.status.state, TaskState::Submitted);
    assert!(start.elapsed() >= airband_core::HOLD);
    assert!(!changes.has_changed().unwrap());
    app.change().came("r1", airband_core::agent::Came::Delivered);
    settle_receipts(&app);
    assert!(changes.has_changed().unwrap());
    changes.borrow_and_update();
    assert_eq!(inbound::task_for_test(&app, &pair(), "t1").status.state, TaskState::Working);
    assert!(!changes.has_changed().unwrap());
    app.change().came("r2", airband_core::agent::Came::Delivered);
    settle_receipts(&app);
    assert!(changes.has_changed().unwrap());
    assert!(app.peers.look(|st| st.turns.contains_key("a2")));
}

#[tokio::test]
async fn a_queued_phone_message_goes_before_peer_replies_when_a_turn_is_stopped() {
    let (app, ways) = tower("peer-after-phone");
    agent(&app, "a1", "/w/shop");
    {
        let mut inner = app.change();
        let s = inner.session("a1").unwrap();
        s.agent.deliver = Some(Deliver::Held);
        s.waiting = true;
        s.queue.push(crate::tower::Queued { line: "phone".into(), words: "please check".into() });
    }
    let reply = Pending { sent_at: None,
        agent: "a1".into(), words: Framed::new(String::new(), "reply".into(), String::new()), line: "peer".into(),
        turn: Turn::back(1, "thread"), task: None, reply_to_interrupt: false, reply_from: None,
    };
    assert!(hand(&app, reply));
    turn_ended(&app, "a1", TurnEnd::Stopped { failed: false });
    assert_eq!(app.peers.look(|st| st.waiting.len()), 1);
    assert!(crate::lock::held(&ways.0).is_empty());
    crate::tower::held::flush(&app, "a1").await;
    assert_eq!(*crate::lock::held(&ways.0), [("a1".to_string(), "please check".to_string())]);
    app.change().session("a1").unwrap().waiting = true;
    turn_ended(&app, "a1", TurnEnd::Said("checked".into()));
    until(|| crate::lock::held(&ways.0).len() == 2).await;
    assert_eq!(crate::lock::held(&ways.0)[1].1, "reply");
    assert!(app.peers.look(|st| st.waiting.is_empty()));
}

/// A task that ended between two of the asking computer's follows is answered at once when it follows again,
/// not after a whole hold: else the answer reaches the agent that asked only a hold later.
#[tokio::test(flavor = "multi_thread")]
async fn following_a_task_that_has_ended_is_answered_at_once() {
    let (app, ways) = tower("peer-ended-follow");
    agent(&app, "a1", "/w/shop");
    let t = sent_task(&app, send("shop", 1, WORDS, "th-end")).await;
    until(|| !crate::lock::held(&ways.0).is_empty()).await;
    until(|| app.peers.look(|st| st.turns.get("a1").is_some_and(|turn| turn.task.as_ref() == Some(&t.id)))).await;
    turn_ended(&app, "a1", TurnEnd::Said("Shipped".into()));
    let follow = call(Method::Post, "/v1/peer/a2a", serde_json::to_value(a2a::Request::new("r3", a2a::Call::SubscribeToTask(a2a::TaskIdRequest { id: t.id.clone() }))).unwrap());
    let (_, body) = tokio::time::timeout(Duration::from_secs(2), inbound::answer(&app, &pair(), &follow)).await.expect("answered at once, not after a hold");
    let a2a::StreamResponse::Task(done) = serde_json::from_value::<a2a::Response>(body).unwrap().read().unwrap();
    assert_eq!(done.status.state, TaskState::Completed);
}

/// An agent airband started here (from his phone's New agent, held by the tower, with nothing to do yet) is on
/// the list another computer sees, in its team, as one he started in a terminal is.
#[tokio::test(flavor = "multi_thread")]
async fn an_agent_airband_launched_is_on_the_list_another_computer_sees() {
    let (mbp, _) = tower_linked("launched-list-mbp", "mbp-ll", "pc-ll", "a");
    let (pc, _) = tower_linked("launched-list-pc", "pc-ll", "mbp-ll", "b");
    outbound::in_process::link("mbp-ll", &mbp);
    let folder = std::env::temp_dir().join(format!("airband-launched-list-{}", config::random_hex(4))).join("airband");
    std::fs::create_dir_all(&folder).unwrap();
    let folder = folder.display().to_string();
    // as `held::start` takes in one started with no task: its team made for its folder, and it checked in held
    {
        let mut inner = mbp.change();
        let team = inner.folder_team(&folder).expect("a team for its folder");
        inner.held.push(held::Kept { id: "launched-1".into(), cwd: folder.clone(), launcher: "l".into(), ..held::Kept::default() });
        inner.check_in(&airband_core::agent::Agent { id: "launched-1".into(), harness: "claude-code".into(), cwd: Some(folder.clone()), name: None, title: None, pid: None, deliver: Some(Deliver::Held), meta: Default::default() }).expect("taken in");
        if let Some(s) = inner.session("launched-1") {
            s.waiting = true;
        }
        assert_eq!(inner.find("launched-1").map(|s| s.team.clone()), Some(team));
    }
    let list = list(&pc, None).await;
    let there = list.computers.iter().find(|c| c.name == "mbp-ll").and_then(|c| c.agents.clone()).expect("the other computer answered");
    let card = there.iter().find(|c| c.agent == "launched-1").expect("the launched agent is listed");
    assert_eq!(card.team, "airband");
}

/// A message that could not be given to the agent it was for ends failed with why as its answer, so the computer
/// that sent it says why, whatever version it is: nothing but this computer's log had it.
#[tokio::test]
async fn a_task_that_could_not_be_delivered_answers_why() {
    let (app, _) = tower("failed-why");
    let from = airband_core::peer::Teammate { family: None, to_id: None, computer: "mac".into(), agent: "a1".into(), callsign: "shop one".into(), hop: 1, to: None, start: false, send_now: false, start_as: None };
    app.peers.with(|st| {
        st.inbound.insert("t1".into(), Inbound { pair: pair(), thread: "th".into(), from, message: "m1".into(), agent: None, state: TaskState::Submitted, note: Note::default(), reply: None, receipt: None, permit: None, answer_files: Vec::new(), rev: 0 });
    });
    handed(&app, "t1", Handed::Failed("the files it carried did not come (it answered 413)".into()));
    let t = super::inbound::task_for_test(&app, &pair(), "t1");
    assert_eq!(t.status.state, TaskState::Failed);
    let words = t.status.message.expect("an answer that says why").words();
    assert_eq!(words, "Not delivered: the files it carried did not come (it answered 413).");
}


#[tokio::test]
async fn a_late_legacy_callback_cannot_reach_a_requester_that_became_a_worker() {
    let (app, _) = tower("peer-late-answer");
    agent(&app, "asker", "/w/shop");
    let reply = a2a::Message { message_id: "answer".into(), context_id: None, task_id: Some("task".into()), role: a2a::Role::Agent, parts: vec![a2a::Part::text("finished")], metadata: None, extensions: Vec::new(), reference_task_ids: Vec::new() };
    assert!(outbound::may_receive_reply(&app, &pair(), "asker", None, false, &reply).await);
    app.change().reporting.insert("asker".into(), crate::tower::state::Reporting { worker: "child".into(), lead: "lead".into() });
    assert!(!outbound::may_receive_reply(&app, &pair(), "asker", None, false, &reply).await);
}

fn with_builtin_launchers(app: &Arc<App>) {
    app.settings.change(|cfg| {
        for l in airband_core::catalog::built().tools.iter().flat_map(|t| t.launchers.iter()).filter(|l| l.runs_here()) {
            cfg.launchers.insert(l.name.clone(), l.clone());
        }
    }).unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agent_can_start_another_agent_on_the_same_computer_with_blank_computer_and_team() {
    let (app, _ways, folder) = tower_that_starts("peer-start-local");
    agent(&app, "a1", &folder.display().to_string());
    // computer and team left blank: targets this computer and the asking agent's own team ("shop")
    let ask = peer::local::Send {
        from: as_agent("a1"),
        to: peer::Address::anywhere(""),
        text: "Audit the auth code and report back".into(),
        thread: None,
        start: true,
        send_now: false, start_as: Some(peer::StartOptions { name: Some("reviewer".into()), ..Default::default() }),
        files: Vec::new(),
        reason: None,
        secret: false,
    };
    let t = outbound::send(&app, ask).await;
    assert_eq!((t.note.refused.as_ref(), t.to.computer.as_str(), t.to.agent.as_str()), (None, "mac", "shop"), "{t:?}");
    let state = || app.peers.look(|st| st.inbound.get(&t.id).map(|t| t.state));
    until(|| state() == Some(TaskState::Completed)).await;
    assert!(app.read().log.iter().any(|e| e.full.contains("Started reviewer in shop for")));
    // opening prompt for a newly spawned agent tells it to report findings back via airband
    let framed = crate::tower::deliver::from_teammate_start("shop one", "mac", "Audit the auth code");
    assert!(framed.contains("report your full findings or results in your final response"));
    assert!(crate::tower::deliver::framed_delivery(&framed));
    let _ = std::fs::remove_dir_all(folder.parent().unwrap());
}

#[test]
fn cross_harness_start_resolves_tool_model_and_commensurate_bypass_permissions() {
    let app = app_on("peer-start-opts", serde_json::json!({ "station": "mac" }), Arc::new(edges::procs::SystemProcs), None);
    with_builtin_launchers(&app);
    let place = Place { name: "shop".into(), folder: "/w/shop".into() };
    let cfg = app.cfg();

    // 1. Explicit tool + aliases + model inference
    assert_eq!(cards::resolve_tool(Some("codex"), None, &cfg, &app.read()).as_deref(), Some("codex"));
    assert_eq!(cards::resolve_tool(Some("claude"), None, &cfg, &app.read()).as_deref(), Some("claude-code"));
    assert_eq!(cards::resolve_tool(Some("gemini"), None, &cfg, &app.read()).as_deref(), Some("antigravity-cli"));
    assert_eq!(cards::resolve_tool(None, Some("gpt-5.4"), &cfg, &app.read()).as_deref(), Some("codex"));
    assert_eq!(cards::resolve_tool(None, Some("claude-opus-4-7"), &cfg, &app.read()).as_deref(), Some("claude-code"));

    // 2. Commensurate bypass permissions across every built-in harness
    for (tool, expected_mode, model, expected_model) in [
        ("claude-code", "bypassPermissions", Some("claude-opus-4-7"), Some("opus")),
        ("codex", "agent-full-access", Some("gpt-5.4"), Some("gpt-5.4")),
        ("opencode", "allow-all", None, None),
        ("antigravity-cli", "skip-permissions", Some("gemini-2.5-pro"), Some("gemini-2.5-pro")),
    ] {
        let opts = peer::StartOptions { tool: Some(tool.into()), model: model.map(String::from), effort: Some("high".into()), name: Some("worker".into()), bypass: true };
        let (named, launcher) = cards::pick_launcher(&app, &place, &opts, Some("claude-code")).unwrap_or_else(|e| panic!("{tool}: {e}"));
        assert_eq!(launcher.harness, tool);
        assert!(launcher.held.is_some(), "{tool} prefers a held launcher");
        let new = cards::build_new(&app, &named, &launcher, &opts).unwrap_or_else(|e| panic!("{tool}: {e}"));
        assert_eq!(new.mode.as_deref(), Some(expected_mode), "{tool} inherits commensurate bypass mode");
        assert_eq!(new.model.as_deref(), expected_model, "{tool} resolves requested or default model");
    }

    // 3. Non-bypass parent never escalates child to bypass
    let plain = peer::StartOptions { tool: Some("codex".into()), model: Some("gpt-5.4".into()), bypass: false, ..Default::default() };
    let (named, launcher) = cards::pick_launcher(&app, &place, &plain, Some("claude-code")).unwrap();
    let new = cards::build_new(&app, &named, &launcher, &plain).unwrap();
    assert_ne!(new.mode.as_deref(), Some("agent-full-access"), "non-bypass parent must not grant bypass");
}

#[tokio::test(flavor = "multi_thread")]
async fn list_agents_reports_harness_model_tools_and_teams() {
    let (app, _) = tower_linked("peer-list-meta", "mac", "pc-zz", "a");
    with_builtin_launchers(&app);
    agent(&app, "a1", "/w/airband");
    agent(&app, "a2", "/w/airband");
    {
        let mut inner = app.change();
        if let Some(s) = inner.session("a2") {
            s.agent.harness = "codex".into();
            s.model = Some("gpt-5.4".into());
        }
    }
    let listed = outbound::list(&app, Some(&as_agent("a1"))).await;
    let here = &listed.computers[0];
    assert!(here.tools.iter().any(|t| t == "claude-code") && here.tools.iter().any(|t| t == "codex"), "tools: {:?}", here.tools);
    assert!(here.teams.iter().any(|t| t == "airband"), "teams: {:?}", here.teams);
    let card = here.agents.as_ref().unwrap().iter().find(|c| c.agent == "a2").unwrap();
    assert_eq!((card.harness.as_deref(), card.model.as_deref()), (Some("codex"), Some("gpt-5.4")));
    let compact = outbound::list_on(&app, Some(&as_agent("a1")), Some("MAC"), false).await;
    assert_eq!(compact.computers.len(), 1);
    let local = &compact.computers[0];
    assert!(local.here && local.tools.is_empty() && local.teams.is_empty());
    let visible = local.agents.as_ref().unwrap();
    assert_eq!(visible.len(), 1);
    assert_eq!(visible[0].agent, "a2");
    assert!(visible[0].family.is_none() && visible[0].model.is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn bypass_inheritance_comes_only_from_the_parents_recorded_mode() {
    let (app, _ways, folder) = tower_that_starts("peer-bypass-inherit");
    let cwd = folder.display().to_string();
    agent(&app, "a1", &cwd);
    {
        let mut inner = app.change();
        if let Some(s) = inner.session("a1") {
            s.agent.harness = "claude-code".into();
            s.agent.deliver = Some(airband_core::agent::Deliver::Held);
        }
        inner.held.push(crate::tower::held::Kept { id: "a1".into(), cwd: cwd.clone(), launcher: "claude-held".into(), mode: Some("default".into()), ..Default::default() });
    }
    // Even if raw Send sets bypass: true, a non-bypass parent never grants bypass
    let ask_plain = peer::local::Send {
        from: as_agent("a1"),
        to: peer::Address::anywhere("shop"),
        text: "Check logs".into(),
        thread: None,
        start: true,
        send_now: false, start_as: Some(peer::StartOptions { bypass: true, ..Default::default() }),
        files: Vec::new(),
        reason: None,
        secret: false,
    };
    let t_plain = outbound::send(&app, ask_plain).await;
    assert_eq!(t_plain.note.refused, None, "{t_plain:?}");
    let recorded_plain = app.peers.look(|st| st.inbound.get(&t_plain.id).and_then(|i| i.from.start_as.clone()));
    assert!(!recorded_plain.is_some_and(|o| o.bypass), "non-bypass parent cannot spoof bypass");

    // Once the parent actually runs in bypassPermissions, the tower sets bypass: true on start_as
    {
        let mut inner = app.change();
        if let Some(k) = inner.held.iter_mut().find(|k| k.id == "a1") {
            k.mode = Some("bypassPermissions".into());
        }
    }
    let ask_bypass = peer::local::Send {
        from: as_agent("a1"),
        to: peer::Address::anywhere("shop"),
        text: "Check logs again".into(),
        thread: None,
        start: true,
        send_now: false, start_as: None,
        files: Vec::new(),
        reason: None,
        secret: false,
    };
    let t_bypass = outbound::send(&app, ask_bypass).await;
    assert_eq!(t_bypass.note.refused, None, "{t_bypass:?}");
    let recorded_bypass = app.peers.look(|st| st.inbound.get(&t_bypass.id).and_then(|i| i.from.start_as.clone()));
    assert!(recorded_bypass.is_some_and(|o| o.bypass), "bypass parent grants commensurate bypass");
    let _ = std::fs::remove_dir_all(folder.parent().unwrap());
}

#[tokio::test(flavor = "multi_thread")]
async fn orchestrator_fans_out_parallel_named_workers_past_relay_cap_and_collects_all_answers() {
    // Fill both sides of the local route past the old shared limit before starting more workers.
    let mut swarm_limits = peer::Limits::default();
    for i in 0..60 {
        for _ in 0..6 {
            assert_eq!(swarm_limits.admit(&format!("worker-{i:02}")), Ok(()));
        }
    }

    // Local fan-out skips the relay FOLLOWING_MOST semaphore (even if every permit on HERE is held)
    // and starts parallel named workers with inherited bypass.
    const WORKERS: usize = 3;
    let (app, _ways, folder) = tower_that_starts("peer-swarm-local");
    app.peers.with(|st| {
        st.limits_in.insert(outbound::HERE.into(), swarm_limits.clone());
        st.limits_out.insert(outbound::HERE.into(), swarm_limits);
    });
    let _exhausted = app.peers.with(|st| st.following(outbound::HERE)).acquire_many_owned(peer::FOLLOWING_MOST as u32).await.unwrap();
    let cwd = folder.display().to_string();
    agent(&app, "lead", &cwd);
    {
        let mut inner = app.change();
        if let Some(s) = inner.session("lead") {
            s.agent.harness = "claude-code".into();
            s.agent.deliver = Some(airband_core::agent::Deliver::Held);
        }
        inner.held.push(crate::tower::held::Kept { id: "lead".into(), cwd, launcher: "claude-held".into(), mode: Some("bypassPermissions".into()), ..Default::default() });
    }
    let mut ids = Vec::with_capacity(WORKERS);
    for i in 0..WORKERS {
        let ask = peer::local::Send {
            from: as_agent("lead"),
            to: peer::Address::anywhere(""),
            text: format!("Run shard {i:02} and report back"),
            thread: None,
            start: true,
            send_now: false, start_as: Some(peer::StartOptions { name: Some(format!("worker-{i:02}")), ..Default::default() }),
            files: Vec::new(),
            reason: None,
            secret: false,
        };
        let t = outbound::send(&app, ask).await;
        assert_eq!(t.note.refused, None, "worker-{i:02} refused: {t:?}");
        let recorded = app.peers.look(|st| st.inbound.get(&t.id).and_then(|inb| inb.from.start_as.clone()));
        assert!(recorded.is_some_and(|o| o.bypass), "worker-{i:02} should inherit bypass");
        ids.push(t.id);
    }
    until(|| ids.iter().all(|id| app.peers.look(|st| st.outbound.get(id).map(|t| t.state)) == Some(TaskState::Completed))).await;
    for i in 0..WORKERS {
        let expect = format!("Started worker-{i:02} in shop for");
        assert!(app.read().log.iter().any(|e| e.full.contains(&expect)), "missing log line: {expect}");
    }
    let _ = std::fs::remove_dir_all(folder.parent().unwrap());
}

#[tokio::test(flavor = "multi_thread")]
async fn start_agent_finds_a_keyed_team_whose_folder_lives_on_its_local_session() {
    let (app, _) = tower("keyed-team-start");
    let folder = std::env::temp_dir().join(format!("airband-keyed-team-{}", std::process::id())).join("arcady");
    std::fs::create_dir_all(&folder).unwrap();
    let cwd = folder.to_string_lossy().to_string();
    let key = app.read().disk.project_key(&cwd).expect("project key for local folder");
    let team_id = airband_core::ids::TeamId::new("team-remote-arcady");
    {
        let mut inner = app.change();
        inner.teams.insert(team_id.clone(), crate::tower::Team {
            name: crate::tower::TeamName::new("arcady").unwrap(),
            folder: None,
            named: false,
            key: Some(key),
            colour: None,
        });
        let a = airband_core::agent::Agent { cwd: Some(cwd.clone()), ..crate::adapters::agent_with("a1", "test") };
        inner.check_in(&a).unwrap();
        if let Some(s) = inner.session("a1") {
            s.team = team_id.clone();
        }
    }
    let inner = app.read();
    match inbound::find_start(&inner, "arcady") {
        inbound::Found::Start(place, team) => {
            assert_eq!(team, team_id);
            assert_eq!(place.name, "arcady");
            assert_eq!(place.folder, inner.disk.real(&cwd));
        }
        inbound::Found::Refused(why) => panic!("expected keyed team arcady to be launchable, got refused: {why:?}"),
        inbound::Found::Agent(id) => panic!("expected Start, got Agent({id})"),
    }
    drop(inner);
    let _ = std::fs::remove_dir_all(folder.parent().unwrap());
}

#[tokio::test(flavor = "multi_thread")]
async fn manage_agent_ends_archives_renames_and_guards_self_and_peers() {
    use airband_core::peer::{ManageAction, Managed};
    let (local, _) = tower("manage-local");
    let (remote, _) = tower("manage-remote");
    let secret = airband_core::relay::new_secret();
    local.settings.change(|c| {
        c.station = Some("pc".into());
        c.peers_on = true;
        c.peers.push(config::Peer { name: "mac".into(), side: peer::Side::A, secret: secret.clone().into(), relay: None });
    }).unwrap();
    remote.settings.change(|c| {
        c.station = Some("mac".into());
        c.peers_on = true;
        c.peers.push(config::Peer { name: "pc".into(), side: peer::Side::B, secret: secret.into(), relay: None });
    }).unwrap();
    outbound::in_process::link("mac", &remote);
    outbound::in_process::link("pc", &local);

    let add_held = |app: &Arc<App>, id: &str, name: &str| {
        let mut inner = app.change();
        let a = airband_core::agent::Agent {
            id: id.into(),
            harness: "test".into(),
            cwd: Some("/tmp/shop".into()),
            name: Some("shop".into()),
            title: Some(name.into()),
            pid: None,
            deliver: Some(Deliver::Held),
            meta: Default::default(),
        };
        inner.check_in(&a).unwrap();
    };
    add_held(&local, "lead", "lead");
    add_held(&local, "w1", "worker one");
    add_held(&local, "w2", "worker two");
    add_held(&remote, "r1", "remote worker");

    let caller = peer::local::Sender { held: Some("lead".into()), agent: None, ancestors: Vec::new() };
    let ask = |to: peer::Address, action: ManageAction, name: Option<&str>| peer::local::Manage {
        from: caller.clone(),
        to,
        action,
        name: name.map(String::from),
    };

    // Self-guard: an agent cannot end itself
    let self_end = outbound::manage(&local, ask(peer::Address::parse("pc/lead").unwrap(), ManageAction::End, None)).await;
    assert!(matches!(self_end, Managed::Refused { .. }), "{self_end:?}");

    // Rename, hide, unhide, archive, unarchive, then remove local worker w1
    let renamed = outbound::manage(&local, ask(peer::Address::anywhere("w1"), ManageAction::Rename, Some("alpha"))).await;
    assert!(matches!(&renamed, Managed::Done { agent, callsign, action: ManageAction::Rename } if agent == "w1" && callsign.contains("alpha")), "{renamed:?}");
    assert!(matches!(outbound::manage(&local, ask(peer::Address::anywhere("w1"), ManageAction::Hide, None)).await, Managed::Done { action: ManageAction::Hide, .. }));
    assert!(local.read().is_hidden(Some("w1")));
    assert!(matches!(outbound::manage(&local, ask(peer::Address::anywhere("w1"), ManageAction::Unhide, None)).await, Managed::Done { action: ManageAction::Unhide, .. }));
    assert!(!local.read().is_hidden(Some("w1")));
    assert!(matches!(outbound::manage(&local, ask(peer::Address::anywhere("w1"), ManageAction::Archive, None)).await, Managed::Done { action: ManageAction::Archive, .. }));
    assert!(local.read().is_archived(Some("w1")));
    assert!(matches!(outbound::manage(&local, ask(peer::Address::anywhere("w1"), ManageAction::Unarchive, None)).await, Managed::Done { action: ManageAction::Unarchive, .. }));
    assert!(!local.read().is_archived(Some("w1")));
    // Removing an active idle held agent ends it cleanly and takes it off the roster
    assert!(matches!(outbound::manage(&local, ask(peer::Address::anywhere("w1"), ManageAction::Remove, None)).await, Managed::Done { action: ManageAction::Remove, .. }));
    assert!(local.read().find("w1").is_none());

    // Ending local worker w2 by callsign removes it from active sessions
    assert!(matches!(outbound::manage(&local, ask(peer::Address::anywhere("shop worker two"), ManageAction::End, None)).await, Managed::Done { agent, action: ManageAction::End, .. } if agent == "w2"));
    assert!(local.read().find("w2").is_none());

    // Cross-computer manage: end remote worker r1 on mac
    let remote_end = outbound::manage(&local, ask(peer::Address::parse("mac/r1").unwrap(), ManageAction::End, None)).await;
    assert!(matches!(&remote_end, Managed::Done { agent, action: ManageAction::End, .. } if agent == "r1"), "{remote_end:?}");
    assert!(remote.read().find("r1").is_none());

    // Cross-team manage: an unrestricted agent in another team can manage a restricted worker in another team.
    add_held(&local, "other-worker", "restricted worker");
    local.change().reporting.insert("other-worker".into(), crate::tower::state::Reporting { worker: "restricted worker".into(), lead: "other lead".into() });
    let cross_team = outbound::manage(&local, ask(peer::Address::anywhere("other-worker"), ManageAction::Archive, None)).await;
    assert!(matches!(&cross_team, Managed::Done { agent, action: ManageAction::Archive, .. } if agent == "other-worker"), "{cross_team:?}");
}

fn urgent(target: &str) -> peer::local::Send {
    peer::local::Send {
        from: as_agent("sender"), to: peer::Address::parse(target).unwrap(), text: "change direction".into(),
        send_now: true, thread: None, start: false, start_as: None, files: vec![], reason: None, secret: false,
    }
}

async fn allow_interrupt(app: &Arc<App>, value: &str) {
    let ask = airband_core::settings::SetSetting {
        agent: "sender".into(), setting: "airband.send_now".into(), value: value.into(), confirmed: true,
    };
    let now = crate::tower::agent_settings::set(app, ask).await.unwrap();
    assert!(now.settings.iter().any(|s| s.id == "airband.send_now" && s.now.as_deref() == Some(value)));
}

#[tokio::test]
async fn send_now_guidance_follows_the_sender_switch_even_with_cached_tools() {
    let (app, _) = tower("peer-guidance");
    held_agent(&app);
    agent(&app, "sender", "/w/edit");
    let sender = as_agent("sender");
    let send = || send_to(&app, "sender", peer::Address::parse("mac/shop").unwrap(), "ordinary");
    let before = send().await;
    assert!(before.note.refused.is_none());
    assert!(serde_json::to_value(before).unwrap().get("send_now_hint").is_none());
    allow_interrupt(&app, "on").await;
    let list = outbound::list(&app, Some(&sender)).await;
    let hint = list.send_now_hint.unwrap();
    assert!(hint.contains("send_now=true") && hint.contains("overdue") && hint.contains("--send-now"));
    assert!(outbound::list(&app, Some(&as_agent("a1"))).await.send_now_hint.is_none());
    assert!(outbound::list(&app, None).await.send_now_hint.is_none());
    let receipt = send().await;
    assert_eq!(receipt.send_now_hint.as_deref(), Some(hint.as_str()));
    assert!(app.peers.look(|st| st.waiting.iter().all(|p| !p.words.body.contains("send_now"))));
    allow_interrupt(&app, "off").await;
    assert!(outbound::list(&app, Some(&sender)).await.send_now_hint.is_none());
    assert!(send().await.send_now_hint.is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn only_the_sender_needs_permission_even_across_computers_and_reporting_lines() {
    let (home, back) = tower_linked("urgent-home", "urgent-home", "urgent-away", "a");
    let (away, ways) = tower_linked("urgent-away", "urgent-away", "urgent-home", "b");
    outbound::in_process::link("urgent-home", &home);
    outbound::in_process::link("urgent-away", &away);
    agent(&home, "sender", "/w/edit");
    agent(&away, "target", "/w/shop");
    home.change().reporting.insert("sender".into(), crate::tower::state::Reporting { worker: "edit".into(), lead: "editor".into() });
    away.change().reporting.insert("target".into(), crate::tower::state::Reporting { worker: "shop".into(), lead: "someone else".into() });
    let name = format!("urgent-away/{}", here_name(&away.read(), "target").unwrap());
    assert_eq!(outbound::send(&home, urgent(&name)).await.note.refused, Some(Refused::CannotInterrupt));
    allow_interrupt(&home, "on").await;
    let mut ordinary = urgent(&name);
    ordinary.send_now = false;
    assert_eq!(outbound::send(&home, ordinary).await.state, TaskState::Rejected);
    let task = outbound::send(&home, urgent(&name)).await;
    assert!(task.send_now_hint.is_none());
    assert_eq!(task.note.refused, None);
    until(|| !crate::lock::held(&ways.0).is_empty()).await;
    turn_begun(&away, "target").await;
    let from = away.peers.look(|st| st.inbound[&task.id].from.clone());
    assert!(from.send_now);
    assert!(!away.read().find("target").unwrap().can_interrupt);
    turn_ended(&away, "target", TurnEnd::Said("changed".into()));
    until(|| crate::lock::held(&back.0).iter().any(|(id, text)| id == "sender" && text.ends_with("changed"))).await;
    allow_interrupt(&home, "off").await;
    assert!(!inbound::allowed(&away, &pair(), &from, Some("target")).await);
    assert_eq!(outbound::send(&home, urgent(&name)).await.note.refused, Some(Refused::CannotInterrupt));
}

#[tokio::test]
async fn urgent_peer_sends_one_real_stop_and_runs_before_ordinary_mail() {
    check_stop(false, false).await;
}

#[tokio::test]
async fn claude_writing_the_interrupt_does_not_yet_release_the_phone_or_the_next_peer() {
    check_stop(true, false).await;
}

#[tokio::test]
async fn send_now_gives_his_words_to_his_own_turn_and_stops_nothing() {
    check_stop(true, true).await;
}

async fn check_stop(claude: bool, within: bool) {
    use airband_core::agent::{AgentEvent, Event, TurnEnded};
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
    let ways = Arc::new(FakeWays::default());
    let cfg = serde_json::json!({
        "station":"mac", "peers_on":true,
        "peers":[{"name":"windows","side":"a","secret":SECRET}],
        "launchers":{"test":{"harness":"test","argv":["true"],"held":{"by":"lines","fresh":[],"resume":[],"line":"{text}","stop":"{id}"}}}
    });
    let app = app_on(if claude { "phone-stop" } else { "peer-stop" }, cfg, Arc::new(edges::procs::SystemProcs), Some(ways.clone()));
    let id = held::new_id();
    agent(&app, &id, "/w/shop");
    agent(&app, "sender", "/w/send");
    {
        let mut inner = app.change();
        let s = inner.session(&id).unwrap();
        s.agent.deliver = Some(Deliver::Held);
        if claude {
            s.agent.harness = crate::adapters::tools::claude_code::HARNESS.into();
            s.queue.push(Queued { line: "phone".into(), words: "private question".into() });
        }
        inner.held.push(held::Kept { id: id.clone(), cwd: "/w/shop".into(), launcher: "test".into(), ..Default::default() });
    }
    allow_interrupt(&app, "on").await;
    let path = edges::holder::socket(&id);
    #[cfg(windows)]
    let pipe = tokio::net::windows::named_pipe::ServerOptions::new().first_pipe_instance(true).create(&path).unwrap();
    #[cfg(unix)]
    let socket = {
        airband_io::files::private_folder(path.parent().unwrap()).unwrap();
        tokio::net::UnixListener::bind(&path).unwrap()
    };
    let holder = async {
        #[cfg(windows)]
        let mut conn = { pipe.connect().await.unwrap(); BufReader::new(pipe) };
        #[cfg(unix)]
        let mut conn = BufReader::new(socket.accept().await.unwrap().0);
        let mut line = String::new();
        conn.read_line(&mut line).await.unwrap();
        assert_eq!(line.trim(), crate::hold::Tell::SendNow.line());
        conn.get_mut().write_all(b"{\"answer\":\"taken\"}\n").await.unwrap();
        if !claude { until(|| !crate::lock::held(&ways.0).is_empty()).await; }
    };
    let second = sent_task(&app, send("shop", 1, "ordinary", "th")).await;
    if claude && within {
        // the turn it is in is his own: his words are given to it within the turn, and nothing is stopped
        held::stop(&app, &id, Some("phone")).await.unwrap();
        drop(holder);
        #[cfg(unix)]
        std::fs::remove_file(path).unwrap();
        assert!(!app.read().find(&id).unwrap().interrupting);
        assert_eq!(crate::lock::held(&ways.0)[0].1, "private question");
        assert!(app.read().find(&id).unwrap().queue.is_empty());
        assert_eq!(inbound::task_for_test(&app, &pair(), &second.id).status.state, TaskState::Submitted);
        return;
    }
    if claude {
        // the turn it is in is another agent's: that turn is stopped, and his words start the next
        app.peers.with(|st| { st.direct_turns.insert(id.clone()); });
        let ((), result) = tokio::join!(holder, held::stop(&app, &id, Some("phone")));
        result.unwrap();
        app.peers.with(|st| { st.direct_turns.remove(&id); });
        #[cfg(unix)]
        std::fs::remove_file(path).unwrap();
        assert!(app.read().find(&id).unwrap().interrupting);
        assert!(crate::lock::held(&ways.0).is_empty());
        let agent = app.read().find(&id).unwrap().agent.clone();
        let report = |event| crate::tower::intake::take(&app, AgentEvent::new(agent.clone(), event)).unwrap();
        report(Event::Stopped { why: None, ended: Some(TurnEnded::Interrupted), failure: None, resets: None });
        until(|| !crate::lock::held(&ways.0).is_empty()).await;
        assert_eq!(crate::lock::held(&ways.0)[0].1, "private question");
        assert_eq!(inbound::task_for_test(&app, &pair(), &second.id).status.state, TaskState::Submitted);
        report(Event::Said { text: "private answer".into(), kind: None, turn: Some("user".into()) });
        until(|| crate::lock::held(&ways.0).len() == 2).await;
        assert!(app.read().log.iter().any(|e| e.full == "private answer" && e.peer_turn.is_none()));
        assert!(inbound::task_for_test(&app, &pair(), &second.id).status.message.is_none());
        report(Event::Said { text: "peer answer".into(), kind: None, turn: Some("peer".into()) });
        assert_eq!(inbound::task_for_test(&app, &pair(), &second.id).status.message.unwrap().words(), "peer answer");
        return;
    }
    let now = outbound::send(&app, urgent("mac/shop")).await;
    assert_eq!(now.note.refused, None);
    tokio::time::timeout(std::time::Duration::from_secs(5), holder).await.unwrap();
    #[cfg(unix)]
    std::fs::remove_file(path).unwrap();
    assert!(crate::lock::held(&ways.0)[0].1.ends_with("change direction"));
    assert_eq!(inbound::task_for_test(&app, &pair(), &second.id).status.state, TaskState::Submitted);
}

#[tokio::test]
async fn a_task_that_lost_its_turn_cannot_receive_the_users_answer() {
    use airband_core::peer::files::{AnswerFiles, AnswerTaken};
    let (app, ways) = tower("peer-lost-turn");
    agent(&app, "a1", "/w/shop");
    let task = sent_task(&app, send("shop", 1, "peer question", "th")).await;
    until(|| !crate::lock::held(&ways.0).is_empty()).await;
    assert_eq!(answering(&app, "a1"), Some(PeerTurn::Between));
    app.peers.with(|st| st.turns.remove("a1"));
    assert!(answering(&app, "a1").is_none());
    let offer = AnswerFiles { from: as_agent("a1"), files: vec!["private.txt".into()] };
    assert!(matches!(files::answer_files(&app, offer).await, AnswerTaken::NoTask));
    turn_ended(&app, "a1", TurnEnd::Said("private answer".into()));
    assert!(inbound::task_for_test(&app, &pair(), &task.id).status.message.is_none());
    his_turn(&app, "a1");
    assert_eq!(inbound::task_for_test(&app, &pair(), &task.id).status.state, TaskState::Failed);
}

#[tokio::test]
async fn a_late_or_withdrawn_interrupt_leaves_the_next_turn_alone() {
    let (app, _) = tower("peer-late-stop");
    held_agent(&app);
    let mut inner = app.change();
    let s = inner.session("a1").unwrap();
    s.waiting = false;
    s.turn_ends = 1;
    drop(inner);
    // No holder is attached. Trying to contact one would fail the test.
    held::stop_for_peer(&app, "a1", 0, || true).await.unwrap();
    held::stop_for_peer(&app, "a1", 1, || false).await.unwrap();
    app.change().session("a1").unwrap().queue.push(Queued { line: "phone".into(), words: "finish first".into() });
    held::stop_for_peer(&app, "a1", 1, || true).await.unwrap();
    assert!(!app.read().find("a1").unwrap().interrupting);
}

/// Stop between socket handoff and acknowledgement, without a real process.
async fn unacknowledged(app: &Arc<App>) -> String {
    held_agent(app);
    app.change().session("a1").unwrap().waiting = false;
    let task = sent_task(app, send("shop", 1, WORDS, "ours")).await;
    app.peers.with(|st| {
        let p = st.waiting.pop().unwrap();
        assert_eq!(p.task.as_ref(), Some(&task.id));
        st.awaiting.insert("receipt".into(), p);
    });
    task.id
}

#[tokio::test]
async fn a_script_can_forward_and_attach_before_its_delivery_command_exits() {
    let (app, _) = tower("nested-command");
    let id = unacknowledged(&app).await;
    let line = app.peers.look(|st| st.awaiting["receipt"].line.clone());
    command_written(&app, "a1", &["phone".into()]);
    command_written(&app, "another", std::slice::from_ref(&line));
    assert!(awaiting(&app, "a1", "receipt"));
    command_written(&app, "a1", &[line]);
    assert_eq!(app.peers.look(|st| st.hop_for("a1")), 2);
    assert_eq!(app.peers.look(|st| st.answering("a1").unwrap().0.clone()), id);
    turn_ended(&app, "a1", TurnEnd::Said("complete".into()));
    accepted(&app, "a1", "receipt");
    assert_eq!(app.peers.look(|st| st.inbound[&id].state), TaskState::Completed);
    assert_eq!(app.peers.look(|st| st.hop_for("a1")), 1);
}

#[tokio::test]
async fn saved_queue_pending_reply_is_not_delivered_back_until_receipted() {
    let (app, _) = tower("receipt-reply");
    let id = unacknowledged(&app).await;
    app.peers.with(|st| {
        let mut p = st.awaiting.remove("receipt").unwrap();
        p.task = None;
        p.turn = Turn::back(1, "our-thread");
        p.line = "peer-out".into();
        st.outbound.insert("out".into(), Outbound {
            send_now: false, pair: pair(), to: peer::Address::parse("windows/airband").unwrap(), to_id: None,
            thread: "our-thread".into(), asker: "a1".into(), line: None, state: TaskState::Completed,
            note: Note::default(), reply: None, reply_line: None, reply_from: None, told: false, waiters: 0,
            back: false, answer_files: Vec::new(), files_failed: false, rev: 0,
        });
        st.inbound.remove(&id);
        st.awaiting.insert("reply".into(), p);
    });
    accepted(&app, "a2", "reply");
    assert!(!app.peers.look(|st| st.outbound["out"].back));
    accepted(&app, "a1", "reply");
    assert!(app.peers.look(|st| st.outbound["out"].back));
    assert_eq!(answering(&app, "a1"), Some(PeerTurn::AfterReply));
}

#[tokio::test]
async fn saved_queue_protects_waiting_chat_rows_until_consumed() {
    let (app, got) = tower("receipt-prune");
    held_agent(&app);
    app.change().session("a1").unwrap().waiting = false;
    let task = sent_task(&app, send("shop", 1, WORDS, "th")).await;
    let line = app.peers.look(|st| st.inbound[&task.id].message.clone());
    assert!(kept::save(&app));
    app.store.put_messages(&[Entry { id: "much-later".into(), seq: 10000, full: "another".into(), ..Entry::default() }]);
    app.store.prune();
    assert_eq!(app.store.peer_body(&line).as_deref(), Some(WORDS));
    app.change().session("a1").unwrap().waiting = true;
    queue::drain(&app, "a1").await;
    queue::drain(&app, "a1").await;
    assert_eq!(crate::lock::held(&got.0).len(), 1);
    assert!(kept::save(&app));
    app.store.prune();
    assert!(app.store.peer_body(&line).is_none());
}

#[tokio::test]
async fn saved_queue_awaits_the_exact_recipient_across_restart_without_a_second_send() {
    let (old, _) = tower("receipt-old");
    let id = unacknowledged(&old).await;
    let (app, got) = tower("receipt-new");
    let agent = held_agent(&app);
    let text = kept::carried_for_test(&old, &app);
    assert!(!text.contains(WORDS));
    kept::restore(&app);
    queue::drain(&app, "a1").await;
    assert!(crate::lock::held(&got.0).is_empty());
    accepted(&app, "other", "receipt");
    accepted(&app, "a1", "late");
    assert!(answering(&app, "a1").is_none());
    assert_eq!(inbound::task_for_test(&app, &pair(), &id).status.state, TaskState::Submitted);
    crate::tower::intake::take(&app, airband_core::agent::AgentEvent::new(agent,
        airband_core::agent::Event::Took { receipt: "receipt".into() })).unwrap();
    assert_eq!(inbound::task_for_test(&app, &pair(), &id).status.state, TaskState::Working);
    turn_ended(&app, "a1", TurnEnd::Said("verified result".into()));
    accepted(&app, "a1", "receipt");
    assert!(answering(&app, "a1").is_none());
    turn_ended(&app, "a1", TurnEnd::Said("private".into()));
    assert_eq!(inbound::task_for_test(&app, &pair(), &id).status.message.unwrap().words(), "verified result");
}

#[tokio::test]
async fn saved_queue_a_missing_peer_receipt_warns_once_and_keeps_the_request() {
    let (app, _) = tower("peer-receipt-warning");
    let id = unacknowledged(&app).await;
    let sent = now_ms();
    app.peers.with(|st| st.awaiting.get_mut("receipt").unwrap().sent_at = Some(sent));
    let (next, _) = tower("peer-receipt-warning-restored");
    kept::carried_for_test(&app, &next);
    kept::restore(&next);
    held_agent(&next);
    let count = || next.read().log.iter().filter(|e| e.notice && e.full.contains("has not confirmed a message")).count();
    loops::warn_quiet(&next, sent + 299_999);
    assert_eq!(count(), 0);
    loops::warn_quiet(&next, sent + 300_000);
    loops::warn_quiet(&next, sent + 301_000);
    assert_eq!(count(), 1);
    assert!(awaiting(&next, "a1", "receipt"));
    accepted(&next, "a1", "receipt");
    assert_eq!(inbound::task_for_test(&next, &pair(), &id).status.state, TaskState::Working);
}

#[tokio::test]
async fn saved_queue_unconfirmed_stop_cannot_claim_a_later_answer() {
    let (app, _) = tower("receipt-stop");
    let id = unacknowledged(&app).await;
    turn_ended(&app, "a1", TurnEnd::Stopped { failed: false });
    accepted(&app, "a1", "receipt");
    turn_ended(&app, "a1", TurnEnd::Said("unrelated".into()));
    let (next, _) = tower("receipt-stopped");
    kept::carried_for_test(&app, &next);
    kept::restore(&next);
    let task = inbound::task_for_test(&next, &pair(), &id);
    assert_eq!(task.status.state, TaskState::Failed);
    assert!(task.status.message.is_none());
}

#[tokio::test]
async fn saved_queue_cancel_is_scoped_to_one_peer_task_and_rejects_late_receipts() {
    let (app, _) = tower("receipt-cancel");
    let id = unacknowledged(&app).await;
    app.peers.with(|st| {
        let mut other = st.awaiting["receipt"].clone();
        other.task = Some("another".into());
        st.waiting.push(other);
    });
    let cancel = a2a::Request::new("cancel", a2a::Call::CancelTask(a2a::TaskIdRequest { id: id.clone() }));
    inbound::answer(&app, &pair(), &call(Method::Post, "/v1/peer/a2a", serde_json::to_value(cancel).unwrap())).await;
    accepted(&app, "a1", "receipt");
    assert!(answering(&app, "a1").is_none());
    assert!(app.peers.look(|st| st.awaiting.is_empty() && st.waiting.len() == 1));
    assert_eq!(inbound::task_for_test(&app, &pair(), &id).status.state, TaskState::Canceled);
}

#[tokio::test]
async fn saved_queue_missing_socket_receipt_is_not_an_acknowledgement() {
    let (app, _) = tower("receipt-vanished");
    let id = unacknowledged(&app).await;
    app.peers.with(|st| {
        st.awaiting.clear();
        st.inbound.get_mut(&id).unwrap().receipt = Some("missing".into());
        st.replies.insert("missing-back".into(), ("a2".into(), Turn::back(1, "back")));
    });
    settle_receipts(&app);
    assert_eq!(inbound::task_for_test(&app, &pair(), &id).status.state, TaskState::Failed);
    assert!(app.peers.look(|st| st.turns.is_empty()));
}

fn held_agent(app: &App) -> Agent {
    agent(app, "a1", "/w/shop");
    let mut inner = app.change();
    let s = inner.session("a1").unwrap();
    s.agent.deliver = Some(Deliver::Held);
    s.waiting = true;
    s.agent.clone()
}

#[tokio::test]
async fn a_waiting_schedule_can_claim_a_gap_without_losing_the_peer_reply() {
    let (app, got) = tower("schedule-with-mail");
    held_agent(&app);
    schedules::scheduled_turn(&app, "cron", "a1", "a1");
    app.schedules.with(|k| {
        let run = k.open.get_mut("cron").unwrap();
        run.state = airband_core::schedule::RunState::Waiting;
        run.at = now_secs() - 60;
    });
    app.peers.with(|st| st.waiting.push(Pending {
        sent_at: None, agent: "a1".into(), words: Framed::new(String::new(), "reply".into(), String::new()),
        line: "peer".into(), turn: Turn::back(1, "thread"), task: None, reply_to_interrupt: false, reply_from: None,
    }));
    let drain = queue::drain(&app, "a1");
    tokio::pin!(drain);
    tokio::select! {
        biased;
        () = &mut drain => panic!("mail took the next turn"),
        () = std::future::ready(()) => {}
    }
    assert!(app.change().claim_turn("a1"));
    drain.await;
    assert_eq!(app.peers.look(|st| st.waiting.len()), 1);
    assert!(crate::lock::held(&got.0).is_empty());
    app.schedules.with(|k| k.open.clear());
    app.change().session("a1").unwrap().waiting = true;
    queue::drain(&app, "a1").await;
    assert_eq!(crate::lock::held(&got.0).len(), 1);
    assert_eq!(crate::lock::held(&got.0)[0].1, "reply");
}

#[tokio::test]
async fn restored_failure_status_never_starts_a_turn_or_hides_a_real_reply() {
    let (old, _) = tower("peer-old-failure");
    held_agent(&old);
    old.change().session("a1").unwrap().waiting = false;
    let tail = "It did not get to it (TASK_STATE_FAILED).";
    for (line, body) in [("peer-failure", ""), ("peer-reply", "actual reply")] {
        old.change().record(Entry { id: line.into(), full: body.into(), ..Entry::default() });
        hand(&old, Pending { sent_at: None, agent: "a1".into(), line: line.into(), task: None,
            words: Framed::new(String::new(), body.into(), tail.into()),
            turn: Turn::back(1, "thread"), reply_to_interrupt: false, reply_from: None });
    }
    let (app, _) = tower("peer-restored-failure");
    held_agent(&app);
    app.change().session("a1").unwrap().waiting = false;
    kept::carried_for_test(&old, &app);
    kept::restore(&app);
    assert_eq!(app.peers.look(|st| st.waiting.iter().map(|p| p.line.clone()).collect::<Vec<_>>()), ["peer-reply"]);
    assert!(app.read().log.iter().any(|e| e.full.contains("without confirmed results: 1")));
}

#[tokio::test]
async fn a_retired_holder_stopped_mid_turn_settles_its_work_and_backlog_without_replay() {
    let ways = Arc::new(FakeWays::default());
    let procs = Arc::new(edges::procs::FakeProcs::ending_after(Some(0)));
    let settings = serde_json::json!({ "station": "mac", "peers_on": true, "peers": [{ "name": "windows", "side": "a", "secret": SECRET }] });
    let app = app_on("retired-holder", settings, procs.clone(), Some(ways.clone()));
    let first = unacknowledged(&app).await;
    accepted(&app, "a1", "receipt");
    let second = sent_task(&app, send("shop", 1, "another request", "second")).await.id;
    until(|| app.peers.look(|st| st.waiting.len() == 1)).await;
    {
        let mut inner = app.change();
        let s = inner.session("a1").unwrap();
        s.agent.pid = Some(42);
        s.holder_missing = true;
        s.interrupting = true;
        s.native_seen = None;
    }
    let mut seen = HashSet::new();
    let state = |id: &str| inbound::task_for_test(&app, &pair(), id).status.state;
    // A live PID, an outstanding stop on a saved holder, and a restart all protect it.
    settle_missing(&app, &mut seen);
    assert!(seen.is_empty());
    procs.asked_to_end.store(true, std::sync::atomic::Ordering::SeqCst);
    app.change().held.push(held::Kept { id: "a1".into(), cwd: "/w/shop".into(), launcher: "test".into(), ..Default::default() });
    settle_missing(&app, &mut seen);
    assert!(seen.is_empty());
    app.change().held.clear();
    app.change().permits.insert("p".into(), Permit { always: None, agent_id: "a1".into(), entry: "q".into(), decided: None, asked: Instant::now(), polled: Instant::now(), question: None, multiple: false, until: None, asker: None });
    settle_missing(&app, &mut seen);
    assert!(seen.is_empty());
    app.change().permits.remove("p");
    settle_missing(&app, &mut seen);
    assert_eq!(seen.len(), 2);
    app.change().restarting.insert("a1".into());
    settle_missing(&app, &mut seen);
    assert!(seen.is_empty());
    app.change().restarting.remove("a1");
    settle_missing(&app, &mut seen);
    assert_eq!(state(&first), TaskState::Working);
    assert_eq!(state(&second), TaskState::Submitted);
    settle_missing(&app, &mut seen);
    accepted(&app, "a1", "receipt");
    assert_eq!(state(&first), TaskState::Failed);
    assert_eq!(state(&second), TaskState::Failed);
    assert!(app.peers.look(|st| st.turns.is_empty() && st.waiting.is_empty() && st.awaiting.is_empty()));
    assert!(app.read().find("a1").unwrap().interrupting);
    assert!(crate::lock::held(&ways.0).is_empty());
    assert!(crate::lock::held(&procs.started).is_empty());
}

#[tokio::test]
async fn a_missing_receiver_fails_only_its_queued_request_after_two_checks() {
    let (app, ways) = tower("recipient-went-away");
    held_agent(&app);
    app.change().session("a1").unwrap().waiting = false;
    let task = sent_task(&app, send("shop", 1, WORDS, "one")).await;
    until(|| app.peers.look(|st| st.waiting.len() == 1)).await;
    let mut seen = HashSet::new();
    settle_missing(&app, &mut seen);
    assert!(seen.is_empty());
    app.change().remove("a1");
    settle_missing(&app, &mut seen);
    assert_eq!(inbound::task_for_test(&app, &pair(), &task.id).status.state, TaskState::Submitted);
    settle_missing(&app, &mut seen);
    assert_eq!(inbound::task_for_test(&app, &pair(), &task.id).status.state, TaskState::Failed);
    assert!(app.peers.look(|st| st.waiting.is_empty()));
    assert!(crate::lock::held(&ways.0).is_empty());
}

#[tokio::test]
async fn a_delivery_failure_is_a_notice_once_and_never_a_turn_for_the_sender() {
    let (app, ways) = tower("peer-no-bounce");
    held_agent(&app);
    app.peers.with(|st| st.outbound.insert("dropped".into(), Outbound {
        send_now: false, pair: pair(), to: peer::Address::parse("windows/shop").unwrap(),
        to_id: None, thread: "thread".into(), asker: "a1".into(), line: None,
        state: TaskState::Failed, note: Note::default(), reply: None, reply_line: None,
        reply_from: None, told: false, waiters: 0, back: false, answer_files: Vec::new(),
        files_failed: false, rev: 0,
    }));
    outbound::finish(&app, "dropped").await;
    outbound::finish(&app, "dropped").await;
    assert!(app.peers.look(|st| st.outbound["dropped"].told && st.waiting.is_empty() && st.turns.is_empty()));
    assert!(app.read().free_for_turn("a1"));
    assert_eq!(app.read().log.iter().filter(|e| e.full.contains("did not confirm completion")).count(), 1);
    assert!(crate::lock::held(&ways.0).is_empty());
}

#[tokio::test]
async fn send_now_ends_the_interrupted_task_before_the_phone_turn_and_the_next_peer() {
    use airband_core::agent::{AgentEvent, Event};
    let (app, ways) = tower("peer-interrupted");
    let agent = held_agent(&app);
    let say = |text: &str, turn: &str| {
        let event = Event::Said { text: text.into(), kind: None, turn: Some(turn.into()) };
        crate::tower::intake::take(&app, AgentEvent::new(agent.clone(), event)).unwrap();
    };
    let first = sent_task(&app, send("shop", 1, "first", "th1")).await;
    until(|| crate::lock::held(&ways.0).len() == 1).await;
    let second = sent_task(&app, send("shop", 1, "second", "th2")).await;
    until(|| app.peers.look(|st| st.waiting.len() == 1)).await;
    {
        let mut inner = app.change();
        let s = inner.session("a1").unwrap();
        assert!(!s.waiting);
        s.queue.push(Queued { line: "phone".into(), words: "my message".into() });
        s.interrupting = true;
    }
    say("unfinished work", "one");
    until(|| crate::lock::held(&ways.0).len() == 2).await;
    assert_eq!(crate::lock::held(&ways.0)[1].1, "my message");
    assert_eq!(inbound::task_for_test(&app, &pair(), &first.id).status.state, TaskState::Failed);
    say("duplicate end", "one");
    assert!(!app.read().find("a1").unwrap().waiting);
    assert_eq!(inbound::task_for_test(&app, &pair(), &second.id).status.state, TaskState::Submitted);
    say("my answer", "two");
    until(|| crate::lock::held(&ways.0).len() == 3).await;
    assert!(crate::lock::held(&ways.0)[2].1.ends_with("second"));
    assert!(app.read().log.iter().any(|e| e.full == "my answer" && e.peer_turn.is_none()));
    say("peer answer", "three");
    assert_eq!(inbound::task_for_test(&app, &pair(), &second.id).status.message.unwrap().words(), "peer answer");
}

#[tokio::test]
async fn restart_keeps_waiting_tasks_in_order_and_does_not_repeat_the_active_one() {
    let (old, ways) = tower("peer-queue-old");
    held_agent(&old);
    let first = sent_task(&old, send("shop", 1, "already given", "one")).await;
    until(|| crate::lock::held(&ways.0).len() == 1).await;
    let second = sent_task(&old, send("shop", 1, WORDS, "two")).await;
    until(|| old.peers.look(|st| st.waiting.len() == 1)).await;
    let third = sent_task(&old, send("shop", 1, "last in queue", "three")).await;
    until(|| old.peers.look(|st| st.waiting.len() == 2)).await;
    let (app, got) = tower("peer-queue-new");
    held_agent(&app);
    let saved = kept::carried_for_test(&old, &app);
    assert!(!saved.contains(WORDS) && !saved.contains("last in queue"));
    kept::restore(&app);
    queue::drain(&app, "a1").await;
    assert!(crate::lock::held(&got.0).is_empty());
    turn_ended(&app, "a1", TurnEnd::Said("done".into()));
    queue::drain(&app, "a1").await;
    assert_eq!(inbound::task_for_test(&app, &pair(), &first.id).status.state, TaskState::Completed);
    assert_eq!(inbound::task_for_test(&app, &pair(), &second.id).status.state, TaskState::Working);
    assert_eq!(inbound::task_for_test(&app, &pair(), &third.id).status.state, TaskState::Submitted);
    turn_ended(&app, "a1", TurnEnd::Said("two done".into()));
    queue::drain(&app, "a1").await;
    let got = crate::lock::held(&got.0);
    assert_eq!(got.len(), 2);
    assert!(got[0].1.ends_with(WORDS) && got[1].1.ends_with("last in queue"));
}

#[tokio::test]
async fn a_missing_line_fails_closed_and_does_not_strand_a_waiting_reply() {
    let (old, _) = tower("peer-queue-missing");
    held_agent(&old);
    old.change().session("a1").unwrap().waiting = false;
    let task = sent_task(&old, send("shop", 1, WORDS, "one")).await;
    until(|| old.peers.look(|st| st.waiting.len() == 1)).await;
    old.change().record(Entry { id: "back".into(), full: "the answer".into(), ..Entry::default() });
    let words = Framed::new("Reply from shop: ".into(), "the answer".into(), " (files)".into());
    hand(&old, Pending { sent_at: None, agent: "a1".into(), words, line: "back".into(), turn: Turn::back(1, "other"), task: None, reply_to_interrupt: false, reply_from: None });
    let (app, got) = tower("peer-queue-skip");
    held_agent(&app);
    let saved = kept::carried_for_test(&old, &app);
    assert!(!saved.contains("the answer"));
    app.store.hold().execute("update messages set full = 'unrelated' where id != 'back'", []).unwrap();
    kept::restore(&app);
    queue::drain(&app, "a1").await;
    assert_eq!(inbound::task_for_test(&app, &pair(), &task.id).status.state, TaskState::Failed);
    assert_eq!(*crate::lock::held(&got.0), [("a1".into(), "Reply from shop: the answer (files)".into())]);
}

#[tokio::test]
async fn a_result_survives_an_update_between_completion_and_the_next_poll() {
    let (old, ways) = tower("peer-before-poll");
    held_agent(&old);
    let request = send("shop", 1, WORDS, "th");
    let task = sent_task(&old, call(Method::Post, "/v1/peer/a2a", request.body.clone())).await;
    until(|| !crate::lock::held(&ways.0).is_empty()).await;
    turn_ended(&old, "a1", TurnEnd::Said("unique result text".into()));
    let (new, got) = tower("peer-after-poll");
    held_agent(&new);
    let kept = kept::carried_for_test(&old, &new);
    assert!(!kept.contains("unique result text") && !kept.contains(WORDS));
    kept::restore(&new);
    let retry = sent_task(&new, request).await;
    assert_eq!(retry.id, task.id);
    assert_eq!(retry.status.message.unwrap().words(), "unique result text");
    assert!(crate::lock::held(&got.0).is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_listed_agent_without_a_route_refuses_before_submission() {
    let (app, ways) = tower("peer-no-connection");
    agent(&app, "a1", "/w/shop");
    app.change().session("a1").unwrap().agent.deliver = None;
    let request = send("shop", 1, WORDS, "no-connection");
    let t = sent_task(&app, call(Method::Post, "/v1/peer/a2a", request.body.clone())).await;
    assert_eq!(t.status.state, TaskState::Rejected);
    assert_eq!(refused_of(&t), Some(Refused::TurnedAway));
    assert_eq!(sent_task(&app, request).await.id, t.id);
    assert!(app.peers.look(|s| s.waiting.is_empty() && s.turns.is_empty()));
    assert!(crate::lock::held(&ways.0).is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn an_unrelated_hook_cannot_answer_a_direct_prompt() {
    let (app, ways) = tower("peer-direct-hook");
    agent(&app, "a1", "/w/shop");
    let t = sent_task(&app, send("shop", 1, WORDS, "direct")).await;
    until(|| !crate::lock::held(&ways.0).is_empty()).await;
    turn_begun(&app, "a1").await;
    app.peers.with(|st| st.direct_turns.insert("a1".into()));
    turn_ended(&app, "a1", TurnEnd::Said("unrelated".into()));
    assert_eq!(inbound::task_for_test(&app, &pair(), &t.id).status.state, TaskState::Working);
    complete_turn(&app, "a1", TurnEnd::Said("the answer".into()));
    let done = inbound::task_for_test(&app, &pair(), &t.id);
    assert_eq!(done.status.message.unwrap().words(), "the answer");
}

#[tokio::test]
async fn terminal_record_queue_writes_do_not_make_a_failed_turn_working() {
    use airband_core::agent::{Agent, AgentEvent, Event, TurnEnded};
    use crate::tower::{intake, loops};

    let (app, _) = tower("peer-queued-after-limit");
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/adapters/tools/claude_code/fixtures/turns/queued-after-limit.jsonl");
    let meta = serde_json::Map::from_iter([("transcript".to_string(), Value::String(path.display().to_string()))]);
    let target = Agent { cwd: Some("/w/airband".into()), meta, ..crate::adapters::agent_with("a2", "claude-code") };
    let take = |event| intake::take(&app, AgentEvent::new(target.clone(), event)).unwrap();
    take(Event::Checkin);
    take(Event::Working);
    app.change().session("a2").unwrap().active_at = 1;
    loops::hear_records(&app).await;
    let working = async || {
        let listed = outbound::list_on(&app, None, Some("mac"), false).await;
        listed.computers[0].agents.as_ref().unwrap().iter().find(|c| c.agent == "a2").unwrap().working
    };
    assert!(!working().await, "an enqueue is not a turn");
    assert!(!app.read().free_for_turn("a2"), "listing idle does not release a reservation");
    let mut seen = std::collections::HashMap::new();
    loops::settle(&app, &mut seen).await;
    loops::settle(&app, &mut seen).await;
    assert!(app.read().free_for_turn("a2"));
    assert!(app.read().log.iter().any(|e| e.account == Some(airband_core::failure::AccountProblem::UsageLimit)));
    assert!(!working().await);
    take(Event::Working);
    assert!(working().await, "a real new turn counts immediately");
    take(Event::Stopped { why: None, ended: Some(TurnEnded::Interrupted), failure: None, resets: None });
    assert!(!working().await, "an intentional stop stays stopped");
    {
        let mut inner = app.change();
        let s = inner.session("a2").unwrap();
        s.helpers = 1;
        s.helper_at = now_ms();
    }
    assert!(working().await, "a live background helper is still work");
}

#[tokio::test]
async fn sending_to_self_by_callsign_or_defined_name_refuses_with_self_address() {
    use airband_core::peer::{Address, local::{Send as PeerSend, Sender}};
    let (app, _) = tower("self-address");
    agent(&app, "a1", "/w/world-one");
    {
        let mut inner = app.change();
        inner.defined_as.insert("a1".into(), "world quality".into());
        inner.engine_names.insert("world quality".into(), "a1".into());
    }
    let callsign = here_name(&app.read(), "a1").unwrap();
    let ask = |to: Address| PeerSend {
        from: Sender { held: None, agent: Some("a1".into()), ancestors: Vec::new() },
        to,
        text: "handoff".into(),
        thread: None,
        start: false,
        send_now: false,
        start_as: None,
        files: Vec::new(),
        reason: None,
        secret: false,
    };
    assert_eq!(outbound::send(&app, ask(Address { computer: "mac".into(), agent: "world quality".into() })).await.note.refused, Some(Refused::SelfAddress));
    assert_eq!(outbound::send(&app, ask(Address::anywhere("world quality"))).await.note.refused, Some(Refused::SelfAddress));
    assert_eq!(outbound::send(&app, ask(Address { computer: "mac".into(), agent: callsign.clone() })).await.note.refused, Some(Refused::SelfAddress));
    assert_eq!(outbound::send(&app, ask(Address::anywhere(&callsign))).await.note.refused, Some(Refused::SelfAddress));
}

#[tokio::test]
async fn dead_held_session_is_rejected_up_front_rather_than_failing_unconfirmed() {
    let app = crate::tower::http::tests::app("dead-held-peer");
    let dead = airband_core::agent::Agent { cwd: Some("/w/shop".into()), deliver: Some(Deliver::Held), ..crate::adapters::agent_with("dead-h1", "codex") };
    app.change().check_in(&dead).unwrap();
    assert!(!queue::reachable(&app, "dead-h1").await, "a held session without a live holder must be refused up front");

    app.change().held.push(crate::tower::held::Kept { id: "dead-h1".into(), cwd: "/w/shop".into(), launcher: "codex".into(), ..Default::default() });
    assert!(queue::reachable(&app, "dead-h1").await, "a held session with a kept holder stays reachable");
}
