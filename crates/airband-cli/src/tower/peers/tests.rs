//! The rules for what another computer may do here, each through the one door its requests come in by
//! (`inbound::answer`, which the relay link hands everything the pair's key opened).
use super::*;
use crate::tower::edges::deliver::FakeWays;
use crate::tower::http::tests::app_on;
use airband_core::radio::wire::{Method, Refusal, at as radio_at};
use airband_core::relay::Call;

const SECRET: &str = "5ec0000000000000000000000000000000000000000000000000000000000005";
const WORDS: &str = "secret-plan-k7 for the release";

fn tower(name: &str) -> (Arc<App>, Arc<FakeWays>) {
    let ways = Arc::new(FakeWays::default());
    let settings = serde_json::json!({ "station": "mac", "peers": [{ "name": "windows", "side": "a", "secret": SECRET }] });
    let app = app_on(name, settings, Arc::new(edges::procs::SystemProcs), Some(ways.clone()));
    (app, ways)
}

fn pair() -> String {
    peer::pair_of(SECRET).unwrap()
}

/// An agent here, checked in with a way to reach it that the stand-in takes.
fn agent(app: &App, id: &str, cwd: &str) {
    let mut inner = app.change();
    inner.check_in(&airband_core::agent::Agent { cwd: Some(cwd.into()), deliver: Some(Deliver::Command { argv: vec!["true".into()] }), ..crate::adapters::agent_with(id, "test") }).unwrap();
}

fn call(method: Method, path: &str, body: Value) -> Call {
    Call { t: now_ms(), id: config::random_hex(6), method, path: path.into(), body, schema: peer::SCHEMA.into(), presence: Default::default() }
}

fn send(to: &str, hop: u8, words: &str, thread: &str) -> Call {
    let from = Teammate { computer: "windows".into(), agent: "w1".into(), callsign: "airband one".into(), hop, to: Some(to.into()) };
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
        assert_eq!(serde_json::from_value::<Refusal>(body).ok(), Some(Refusal::NotAllowed), "{name}");
        assert_eq!(status, Refusal::NotAllowed.status(), "{name}");
    }
    for (method, path) in [(Method::Get, "/v1/peer/a2a"), (Method::Post, "/v1/peer/cards"), (Method::Post, "/v1/agent/send"), (Method::Post, "/v1/agent/report"), (Method::Get, "/v1/status")] {
        let (_, body) = inbound::answer(&app, &pair(), &call(method, path, Value::Null)).await;
        assert_eq!(serde_json::from_value::<Refusal>(body).ok(), Some(Refusal::NotAllowed), "{path}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_peer_never_settles_a_card_even_naming_it() {
    let (app, _) = tower("peer-card");
    agent(&app, "a1", "/w/shop");
    // a card open on his phone, as a tool's request puts it there
    let permit = "p1".to_string();
    app.change().permits.insert(permit.clone(), Permit { agent_id: "a1".into(), entry: "c1".into(), decided: None, asked: Instant::now(), polled: Instant::now(), question: false, until: None, asker: None });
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
async fn with_the_switch_off_nothing_comes_in_and_nothing_goes_out() {
    let (app, ways) = tower("peer-off");
    agent(&app, "a1", "/w/shop");
    app.settings.change(|cfg| cfg.peers_off = true).unwrap();
    let t = sent_task(&app, send("shop", 1, WORDS, "th")).await;
    assert_eq!(refused_of(&t), Some(Refused::Off));
    let (_, body) = inbound::answer(&app, &pair(), &call(Method::Get, "/v1/peer/cards", Value::Null)).await;
    assert_eq!(serde_json::from_value::<Refusal>(body).ok(), Some(Refusal::NotAllowed));
    let out = send_local(&app, "a1").await;
    assert_eq!(out.note.refused, Some(Refused::Off));
    assert!(crate::lock::held(&ways.0).is_empty());
}

async fn send_local(app: &Arc<App>, from: &str) -> peer::local::TaskView {
    let ask = peer::local::Send { from: peer::local::Sender { held: None, agent: Some(from.into()), ancestors: Vec::new() }, to: peer::Address::parse("windows/airband").unwrap(), text: WORDS.into(), thread: None };
    outbound::send(app, ask).await
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agent_the_tower_does_not_know_cannot_send_and_one_past_the_hops_is_stopped_here() {
    let (app, _) = tower("peer-out");
    agent(&app, "a1", "/w/shop");
    assert_eq!(send_local(&app, "nobody").await.note.refused, Some(Refused::UnknownSender));
    // a turn a third-hop message started: what it sends would be the fourth
    app.peers.with(|st| st.turns.insert("a1".into(), peer::HOP_MOST));
    assert_eq!(send_local(&app, "a1").await.note.refused, Some(Refused::HopLimit { hop: peer::HOP_MOST + 1 }));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_message_for_a_team_with_no_agent_puts_a_card_to_him_that_names_who_asked() {
    let (app, ways) = tower("peer-start");
    agent(&app, "a1", "/w/shop");
    // the agent goes: its team stays, with its folder
    app.change().remove("a1");
    let t = sent_task(&app, send("shop", 1, WORDS, "th")).await;
    assert_eq!(t.said_by::<Note>(peer::TEAMMATE).and_then(|n| n.waiting), Some(Waiting::StartCard));
    let card = app.read().log.iter().rev().find(|e| e.permit.is_some()).cloned().expect("a card");
    assert_eq!(card.from, "windows · airband one");
    assert_eq!(card.leave.as_ref().unwrap().line().as_deref(), Some("Wants to start an agent in shop for airband one on windows. Allow?"));
    // a peer can only ask about the task; the card is his
    let permit = card.permit.clone().unwrap();
    assert_eq!(app.read().permits.get(&permit).and_then(|p| p.asker.clone()).as_deref(), Some("windows · airband one"));
    // he says no: the task ends rejected, and nothing was delivered or started
    app.change().close_permit(&permit, permit::Ended::Answered { allow: false, reason: String::new(), radio: "phone".into() });
    let rejected = || app.peers.look(|st| st.inbound.get(&t.id).map(|t| (t.state, t.note.refused.clone())));
    until(|| rejected() == Some((TaskState::Rejected, Some(Refused::NotStarted)))).await;
    assert!(crate::lock::held(&ways.0).is_empty());
}

async fn until(what: impl Fn() -> bool) {
    for _ in 0..250 {
        if what() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("it never came");
}
