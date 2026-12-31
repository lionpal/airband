//! Agents in memory, from the file to his card to the end of a run; events; and memory, allows and leases passed
//! between two of his computers.
use super::*;
use crate::tower::edges::deliver::FakeWays;
use crate::tower::http::tests::app_on;
use airband_core::engine::{AgentState, NeverListed, Published};
use airband_core::schedule::RunState;

const SECRET: &str = "5ec0000000000000000000000000000000000000000000000000000000000007";

/// A tower with the engine on, its memory in a folder of its own.
fn tower(name: &str, settings: serde_json::Value) -> (Arc<App>, Arc<FakeWays>) {
    let ways = Arc::new(FakeWays::default());
    let app = app_on(name, settings, Arc::new(edges::procs::SystemProcs), Some(ways.clone()));
    let dir = std::env::temp_dir().join(format!("airband-memory-{name}-{}", config::random_hex(4)));
    std::fs::create_dir_all(&dir).unwrap();
    app.engine.set_dir(dir);
    (app, ways)
}

/// An agent on the radio here, between turns, and its name.
fn agent(app: &App, id: &str) -> String {
    let cwd = std::env::temp_dir().join(format!("airband-engine-{id}-{}", config::random_hex(4)));
    std::fs::create_dir_all(&cwd).unwrap();
    let mut inner = app.change();
    inner.check_in(&airband_core::agent::Agent { cwd: Some(cwd.to_string_lossy().into_owned()), deliver: Some(Deliver::Command { argv: vec!["true".into()] }), ..crate::adapters::agent_with(id, "test") }).unwrap();
    let s = inner.session(id).unwrap();
    s.waiting = true;
    s.callsign.text()
}

/// Write a file into memory, as an agent or he would, and let the tower look.
async fn write(app: &Arc<App>, path: &str, body: &str) {
    let file = app.engine.dir().join(path);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(file, body).unwrap();
    tick(app).await;
}

/// Make the cron due without sleeping to a minute boundary, then keep it
/// waiting behind a turn while the approval changes.
async fn waiting_cron(app: &Arc<App>) -> (String, String) {
    let session = agent(app, "busy");
    let trigger = "[[when]]\ncron = \"* * * * *\"\nprompt = \"Old prompt\"\n";
    write(app, "agents/watch.md", &file("watch", &session, trigger, "Old charter")).await;
    answer_card(app, permit::ALLOW, Some(true));
    until_state(app, "watch", AgentState::Here).await;
    app.db(|store| store.conn().execute("update allowed set at=at-120 where path='agents/watch.md'", []).unwrap()).await;
    agents::settle(app).await;
    app.change().session("busy").unwrap().waiting = false;
    schedules::tick(app).await;
    let run = app.schedules.with(|k| k.open.values().find(|r| r.state == RunState::Waiting).cloned().expect("waiting cron"));
    (session, run.id)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_waiting_cron_uses_the_newly_approved_charter_and_prompt_once() {
    let (app, ways) = tower("edit-cron", serde_json::json!({}));
    let (session, run) = waiting_cron(&app).await;
    let trigger = "[[when]]\ncron = \"* * * * *\"\nprompt = \"New prompt\"\n";
    write(&app, "agents/watch.md", &file("watch", &session, trigger, "New charter")).await;
    answer_card(&app, permit::ALLOW, Some(true));
    until(|| app.schedules.with(|k| k.schedules.values().any(|s| s.prompt == "New prompt").then_some(()))).await;
    app.change().session("busy").unwrap().waiting = true;
    let (id, text) = until(|| ways.0.lock().unwrap().first().cloned()).await;
    assert_eq!(id, "busy");
    assert!(text.contains(&run) && text.contains("New charter") && text.contains("New prompt") && !text.contains("Old"), "{text}");
    schedules::tick(&app).await;
    assert_eq!(ways.0.lock().unwrap().len(), 1);
    assert!(app.schedules.with(|k| k.open.len() == 1 && k.open[&run].state == RunState::Running));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_waiting_cron_never_runs_a_proposal_or_follows_a_changed_recipient() {
    for action in ["pending", "refused", "paused", "moved"] {
        let (app, ways) = tower(&format!("cron-{action}"), serde_json::json!({}));
        let other = agent(&app, "other");
        let (session, _) = waiting_cron(&app).await;
        let target = if action == "moved" { &other } else { &session };
        let trigger = format!("paused = {}\n[[when]]\ncron = \"* * * * *\"\nprompt = \"Proposal\"\n", action == "paused");
        write(&app, "agents/watch.md", &file("watch", target, &trigger, "Proposed charter")).await;
        match action {
            "pending" => (),
            "refused" => {
                answer_card(&app, permit::DENY, Some(false));
                until(|| futures_now(state_of(&app, "watch")).why.filter(|w| w.contains("refused"))).await;
            }
            _ => {
                answer_card(&app, permit::ALLOW, Some(true));
                until(|| app.schedules.with(|k| k.schedules.values().all(|s| s.agent.as_deref() != Some("busy")).then_some(()))).await;
            }
        }
        app.change().session("busy").unwrap().waiting = true;
        if matches!(action, "pending" | "refused") {
            let (id, text) = until(|| ways.0.lock().unwrap().first().cloned()).await;
            assert_eq!(id, "busy");
            assert!(text.contains("Old charter") && text.contains("Old prompt") && !text.contains("Propos"));
        } else {
            until(|| app.schedules.with(|k| k.open.is_empty().then_some(()))).await;
            assert!(ways.0.lock().unwrap().is_empty());
            assert!(!app.read().log.iter().any(|e| e.full.contains("failed")));
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn upgrading_keeps_a_crons_last_tick_and_run_history() {
    let (app, _) = tower("cron-upgrade", serde_json::json!({}));
    let path = "agents/watch.md";
    let body = file("watch", "keep", "[[when]]\ncron = \"* * * * *\"\nprompt = \"Look\"\n", "Watch.");
    let (head, _) = agents::read(&body).unwrap();
    let old = agents::original_id(path, 0, &head.when[0]);
    let new = agents::trigger_id(path, 0, &head.when[0]);
    assert_ne!(old, new);
    app.db(move |store| {
        use rusqlite::params;
        {
            let db = store.conn();
            db.execute("delete from engine_done where step='cron prompt ids'", []).unwrap();
            db.execute("insert into allowed_body(path,digest,body) values (?1,?2,?3)", params![path,memory::digest(&body),body]).unwrap();
            db.execute("insert into schedules values (?1,json_object('id',?1,'last_run',42))", [&old]).unwrap();
            db.execute("insert into runs values ('r',?1,42000,json_object('schedule',?1))", [&old]).unwrap();
        }
        for _ in 0..2 {
            ownership::restore(store, &mut Inner::default()).unwrap();
            let found: i64 = store.conn().query_row(
                "select json_extract(s.doc,'$.last_run') from schedules s join runs r on s.id=r.schedule
                 where s.id=?1 and json_extract(s.doc,'$.id')=?1 and json_extract(r.doc,'$.schedule')=?1", [&new], |r| r.get(0)).unwrap();
            assert_eq!(found, 42);
        }
    }).await;
}

fn assert_card_in_chat(app: &App, agent: &str) {
    let inner = app.read();
    let open = inner.open_ids();
    let cards: Vec<_> = inner.log.iter().filter(|e| e.permit.is_some() && open.contains(&e.id)).collect();
    assert_eq!(cards.len(), 1);
    let card = cards[0];
    assert!(inner.in_view(card, None, None));
    assert!(inner.in_view(card, Some(&inner.find(agent).unwrap().team), Some(agent)));
    assert_eq!(card.agent.as_deref(), Some(agent));
    assert!(inner.permits[card.permit.as_ref().unwrap()].agent_id.is_empty(), "the engine still owns the decision");
}

#[tokio::test(flavor = "multi_thread")]
async fn editing_an_agent_asks_in_its_approved_chat_even_if_the_edit_names_another() {
    let (app, _) = tower("approval-chat", serde_json::json!({}));
    let current = agent(&app, "current");
    let other = agent(&app, "other");
    write(&app, "agents/inbox.md", &file("inbox", &current, "", "Read the inbox.")).await;
    answer_card(&app, permit::ALLOW, Some(true));
    until_state(&app, "inbox", AgentState::Here).await;
    write(&app, "agents/inbox.md", &file("renamed", &other, "", "Read and file.")).await;
    assert_card_in_chat(&app, "current");
    assert_eq!(state_of(&app, "inbox").await.agent.as_deref(), Some("current"));
    answer_card(&app, permit::DENY, Some(false));
    let inner = app.read();
    assert!(inner.open_ids().is_empty());
    assert!(inner.log.iter().any(|e| e.his && e.full == permit::DENY && inner.in_view(e, None, Some("current"))));
}

fn answer_card(app: &Arc<App>, words: &str, verdict: Option<bool>) {
    let entry = app.read().log.iter().rev().find(|e| e.permit.is_some()).map(|e| e.id.clone()).expect("a card");
    permit::answer(app, words, &config::random_hex(6), Some(&entry), verdict, false, &[], None).expect("taken as his answer");
}

/// Up to 20 seconds: a busy CI runner can take several to run a turn that takes milliseconds here.
async fn until<T>(mut look: impl FnMut() -> Option<T>) -> T {
    for _ in 0..1000 {
        if let Some(t) = look() {
            return t;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("it did not happen in time");
}

async fn state_of(app: &Arc<App>, name: &str) -> AgentListed {
    list(app).await.agents.into_iter().find(|a| a.name == name).expect("listed")
}

async fn until_state(app: &Arc<App>, name: &str, state: AgentState) -> AgentListed {
    for _ in 0..300 {
        // a file just written or renamed may not be listed under its name yet
        let a = list(app).await.agents.into_iter().find(|a| a.name == name);
        if let Some(a) = a.filter(|a| a.state == state) {
            return a;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("{name} did not come to {state:?}: {:?}", state_of(app, name).await);
}

fn file(name: &str, session: &str, triggers: &str, charter: &str) -> String {
    format!("+++\nname = \"{name}\"\nsession = \"{session}\"\n{triggers}+++\n{charter}\n")
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agent_in_memory_runs_only_once_he_allows_it_and_its_run_ends_with_the_turn() {
    let (app, ways) = tower("engine-run", serde_json::json!({}));
    let callsign = agent(&app, "a1");
    write(&app, "agents/inbox.md", &file("inbox", &callsign, "", "You answer the inbox. Drafts go to the user.")).await;
    let asking = state_of(&app, "inbox").await;
    assert_eq!(asking.state, AgentState::Asking);
    let card = app.read().log.iter().rev().find(|e| e.permit.is_some()).cloned().unwrap();
    assert_eq!(card.kind, Some(Kind::NeedsYou));
    assert!(card.full.contains("You answer the inbox.") && card.full.contains("agents/inbox.md"), "the card shows the file whole: {}", card.full);
    assert!(matches!(run_now(&app, RunNow { id: None, name: "inbox".into(), prompt: None, from: None }).await, Ran::Refused { .. }), "nothing runs before he allows it");
    assert!(ways.0.lock().unwrap().is_empty());

    answer_card(&app, permit::ALLOW, Some(true));
    until_state(&app, "inbox", AgentState::Here).await;
    let Ran::Started { run } = run_now(&app, RunNow { id: None, name: "inbox".into(), prompt: Some("Two replies came in.".into()), from: None }).await else { panic!("not run") };
    let words = until(|| ways.0.lock().unwrap().first().cloned()).await;
    assert_eq!(words.0, "a1");
    assert!(!words.1.contains("read-only check"), "a run is not told to look over its tools each time");
    assert!(words.1.starts_with("[airband: a run of inbox, when asked;"), "{}", words.1);
    assert!(words.1.contains("Your charter, from your file in airband's memory (agents/inbox.md):\nYou answer the inbox.") && words.1.contains("Two replies came in."), "{}", words.1);
    assert!(words.1.contains("Your memory is airband's memory") && words.1.contains("(inbox/)") && words.1.contains("never keep anything only there"), "it is told where it keeps what it needs: {}", words.1);
    until(|| app.schedules.with(|k| k.open.get(&run.id).filter(|r| r.state == RunState::Running).cloned())).await;
    // its turn ends, as the tool reports it: between turns again
    app.change().session("a1").unwrap().waiting = true;
    schedules::turn_ended(&app, "a1", Some("Both drafted."), None, false);
    let done = until(|| futures_now(app.db(|s| bus::newest(s, 5))).into_iter().find(|e| e.topic == "run.done")).await;
    assert!(done.text.contains("Both drafted.") && done.from.ends_with("/inbox"), "{done:?}");

    // the charter is told once to a session that keeps it, and again when it changes
    let other = agent(&app, "requester");
    let sender = airband_core::peer::local::Sender { agent: Some("requester".into()), ..Default::default() };
    let Ran::Started { .. } = run_now(&app, RunNow { id: None, name: "inbox".into(), prompt: Some("Again.".into()), from: Some(sender) }).await else { panic!("not run") };
    let second = until(|| ways.0.lock().unwrap().get(1).cloned()).await;
    assert!(!second.1.contains("Your charter"), "{}", second.1);
    assert!(second.1.contains(&format!("/{other} asks you:\nAgain.")), "{}", second.1);
}

/// What a future says now, from a test's own thread.
fn futures_now<T>(f: impl std::future::Future<Output = T>) -> T {
    tokio::task::block_in_place(|| tokio::runtime::Handle::current().block_on(f))
}

#[tokio::test(flavor = "multi_thread")]
async fn a_changed_file_runs_as_it_was_until_he_allows_it_and_one_that_does_not_read_says_why() {
    let (app, _) = tower("engine-change", serde_json::json!({}));
    write(&app, "agents/lead.md", &file("lead", "keep", "[[when]]\nevery = 120\n", "You watch research.")).await;
    answer_card(&app, permit::ALLOW, Some(true));
    until_state(&app, "lead", AgentState::Here).await;
    let every = |app: &Arc<App>| app.schedules.with(|k| k.schedules.values().map(|s| format!("{:?}", s.when)).collect::<Vec<_>>().join(","));
    write(&app, "agents/lead.md", &file("lead", "keep", "[[when]]\nevery = 30\n", "You watch research closely.")).await;
    let changed = state_of(&app, "lead").await;
    assert_eq!(changed.state, AgentState::Here, "a change waiting on his Allow stops nothing");
    assert!(changed.card.is_some() && changed.why.as_deref().unwrap_or("").contains("waits on the user's Allow"), "{changed:?}");
    assert!(every(&app).contains("120") && !every(&app).contains("30"), "the version he allowed runs meanwhile: {}", every(&app));
    answer_card(&app, permit::DENY, Some(false));
    until(|| futures_now(state_of(&app, "lead")).why.filter(|w| w.contains("refused")).map(|_| ())).await;
    assert_eq!(state_of(&app, "lead").await.state, AgentState::Here, "one he refuses leaves it as it was");
    assert!(every(&app).contains("120"), "{}", every(&app));
    write(&app, "agents/lead.md", &file("lead", "keep", "[[when]]\nevery = 45\n", "You watch research.")).await;
    answer_card(&app, permit::ALLOW, Some(true));
    until(|| every(&app).contains("45").then_some(())).await;

    write(&app, "agents/broken.md", "+++\nname = \"broken\"\n[[when]]\nevery = 5\ncron = \"0 9 * * *\"\n+++\nx").await;
    let broken = state_of(&app, "broken").await;
    assert_eq!(broken.state, AgentState::Broken);
    assert!(broken.why.unwrap().contains("one of cron, every, at or on"));
    write(&app, "agents/typo.md", "+++\nname = \"typo\"\nwhen_ = 1\n+++\n").await;
    assert!(state_of(&app, "typo").await.why.unwrap().contains("do not read"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_gate_that_finds_nothing_wakes_nobody_and_one_that_fails_tells_him() {
    let (app, ways) = tower("engine-gate", serde_json::json!({}));
    // each on an agent of its own: one woken is busy, and a run of a busy agent is skipped before its gate looks,
    // so on one agent which of them ran would hang on the order their gates ended in
    let (quiet, wakes, broken) = (agent(&app, "a2"), agent(&app, "a3"), agent(&app, "a4"));
    let soon = jiff::Timestamp::now().checked_sub(jiff::SignedDuration::from_secs(5)).unwrap().to_string();
    let at = |gate: &str| format!("[[when]]\nat = \"{soon}\"\ngate = \"{gate}\"\n");
    write(&app, "agents/quiet.md", &file("quiet", &quiet, &at("exit 1"), "Q")).await;
    answer_card(&app, permit::ALLOW, Some(true));
    // the gate runs in the system's shell: cmd on Windows, where `;` does not end a command and `&` does
    write(&app, "agents/wakes.md", &file("wakes", &wakes, &at(if cfg!(windows) { "echo three new& exit 0" } else { "echo three new; exit 0" }), "W")).await;
    answer_card(&app, permit::ALLOW, Some(true));
    write(&app, "agents/broken.md", &file("broken", &broken, &at(if cfg!(windows) { "echo nope>&2& exit 3" } else { "echo nope >&2; exit 3" }), "B")).await;
    answer_card(&app, permit::ALLOW, Some(true));
    for name in ["quiet", "wakes", "broken"] {
        until_state(&app, name, AgentState::Here).await;
    }
    schedules::tick(&app).await;
    let words = until(|| ways.0.lock().unwrap().first().cloned()).await;
    assert!(words.1.contains("What its check printed:\nthree new"), "{}", words.1);
    let said = until(|| app.read().log.iter().rev().find(|e| e.kind == Some(Kind::Report) && e.full.contains("failed")).map(|e| e.full.clone())).await;
    assert!(said.contains("exited with 3: nope"), "{said}");
    let quiet = until(|| {
        let l = futures_now(list(&app));
        // its run, once its gate has ended (slower on some systems than the others' runs)
        l.agents.into_iter().find(|a| a.name == "quiet").and_then(|a| a.triggers.into_iter().find_map(|t| t.runs.first().cloned())).filter(|r| !matches!(r.state, RunState::Waiting | RunState::Running))
    })
    .await;
    assert_eq!(quiet.state, RunState::Quiet);
    assert_eq!(ways.0.lock().unwrap().len(), 1, "only the one with work was woken");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_run_whose_agent_stays_busy_is_skipped_before_its_gate_looks_and_fails_nothing() {
    let (app, ways) = tower("engine-busy", serde_json::json!({}));
    let callsign = agent(&app, "a9");
    let looked = std::env::temp_dir().join(format!("airband-gate-looked-{}", config::random_hex(4)));
    let soon = jiff::Timestamp::now().checked_sub(jiff::SignedDuration::from_secs(5)).unwrap().to_string();
    let gate = if cfg!(windows) { format!("echo x> {}& exit 0", looked.display()) } else { format!("touch {}; exit 0", looked.display()) };
    write(&app, "agents/due.md", &file("due", &callsign, &format!("[[when]]\nat = \"{soon}\"\ngate = '{gate}'\n"), "D")).await;
    answer_card(&app, permit::ALLOW, Some(true));
    until_state(&app, "due", AgentState::Here).await;
    app.change().session("a9").unwrap().waiting = false;
    schedules::tick(&app).await;
    let run = until(|| {
        let l = futures_now(list(&app));
        l.agents.into_iter().find(|a| a.name == "due").and_then(|a| a.triggers.into_iter().find_map(|t| t.runs.first().cloned())).filter(|r| !matches!(r.state, RunState::Waiting | RunState::Running))
    })
    .await;
    assert_eq!(run.state, RunState::Skipped, "{run:?}");
    assert!(run.why.as_deref().unwrap_or_default().contains("busy"), "{run:?}");
    assert!(!looked.exists(), "its gate did not look while its agent was busy");
    assert!(ways.0.lock().unwrap().is_empty());
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(!futures_now(app.db(|s| bus::newest(s, 20))).iter().any(|e| e.topic == airband_core::engine::RUN_FAILED), "a busy agent is not a failure");
    assert!(!app.read().log.iter().any(|e| e.full.contains("failed")), "nor a line telling him one");
}

#[tokio::test(flavor = "multi_thread")]
async fn stopping_a_run_skips_it_without_a_failure_or_a_result() {
    use airband_core::agent::{AgentEvent, Event, TurnEnded};
    let (app, _) = tower("engine-stopped", serde_json::json!({}));
    let callsign = agent(&app, "a1");
    write(&app, "agents/inbox.md", &file("inbox", &callsign, "", "Draft replies.")).await;
    answer_card(&app, permit::ALLOW, Some(true));
    until_state(&app, "inbox", AgentState::Here).await;
    let Ran::Started { run } = run_now(&app, RunNow { id: None, name: "inbox".into(), prompt: None, from: None }).await else { panic!("not run") };
    until(|| app.schedules.with(|k| k.open.get(&run.id).filter(|r| r.state == RunState::Running).cloned())).await;
    let target = app.read().find("a1").unwrap().agent.clone();
    let event = Event::Stopped { why: None, ended: Some(TurnEnded::Interrupted), failure: None, resets: None };
    crate::tower::intake::take(&app, AgentEvent::new(target, event)).unwrap();
    let skipped = until(|| futures_now(list(&app)).agents.into_iter().flat_map(|a| a.triggers).flat_map(|t| t.runs)
        .find(|r| r.id == run.id && r.state == RunState::Skipped)).await;
    assert!(skipped.why.unwrap().contains("interrupted"));
    assert!(!app.db(|s| bus::newest(s, 20)).await.iter().any(|e| e.topic.starts_with("run.")));
}

#[tokio::test(flavor = "multi_thread")]
async fn an_unrelated_subscription_never_gets_a_runs_failure() {
    let (app, _) = tower("engine-private-failure", serde_json::json!({}));
    let station = config::station(&app.cfg());
    let listener = airband_core::peer::Family { name: Some("listener".into()), ..Default::default() };
    let failure = Event { id: "failure".into(), topic: airband_core::engine::RUN_FAILED.into(), text: "a failed check".into(),
        from: format!("{station}/inbox"), author: Some(airband_core::peer::Family { name: Some("inbox".into()), ..Default::default() }), at: now_secs() };
    assert!(!bus::may_deliver(&app, &failure, Some(&listener)));
    let remote = Event { from: "away/inbox".into(), ..failure.clone() };
    assert!(!bus::may_deliver(&app, &remote, Some(&listener)));
    let ordinary = Event { id: "event".into(), topic: "shops.new-list".into(), ..failure.clone() };
    assert!(bus::may_deliver(&app, &ordinary, Some(&listener)));
    app.db(move |s| {
        assert!(bus::insert(s, &failure));
        assert!(bus::insert(s, &ordinary));
        let (first, cursor, more) = bus::since(s, 0, "away", 1);
        assert!(first.is_empty() && cursor > 0 && more);
        let (next, _, _) = bus::since(s, cursor, "away", 1);
        assert_eq!(next[0].item.id, "event");
    }).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_workers_failed_run_reaches_its_lead_once_as_what_it_needs() {
    let (app, _) = tower("engine-failed-once", serde_json::json!({}));
    let station = config::station(&app.cfg());
    let worker = airband_core::peer::Family { name: Some("removals".into()), parent: Some("watchdog".into()), worker: true };
    let failed = |topic: &str| Event { id: "e".into(), topic: topic.into(), text: "removals failed".into(), from: format!("{station}/removals"), author: Some(worker.clone()), at: 0 };
    let lead = airband_core::peer::Family { name: Some("watchdog".into()), ..Default::default() };
    assert!(bus::may_deliver(&app, &failed(&airband_core::engine::needs_topic("watchdog")), Some(&lead)), "as what it needs");
    assert!(!bus::may_deliver(&app, &failed(airband_core::engine::RUN_FAILED), Some(&lead)), "not again as run.failed");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_run_whose_held_agent_lost_its_holder_carries_it_on_rather_than_failing_to_reach_it() {
    let (app, _ways) = tower("engine-orphan", serde_json::json!({}));
    let callsign = agent(&app, "o1");
    write(&app, "agents/watch.md", &file("watch", &callsign, "", "You watch.")).await;
    answer_card(&app, permit::ALLOW, Some(true));
    until_state(&app, "watch", AgentState::Here).await;
    // the tower ran it, and its process went (its tool stopped at a usage limit): still listed, held no more
    app.change().session("o1").unwrap().agent.deliver = Some(Deliver::Held);
    let Ran::Started { run } = run_now(&app, RunNow { id: None, name: "watch".into(), prompt: Some("Look.".into()), from: None }).await else { panic!("not run") };
    let ended = until(|| app.schedules.with(|k| (!k.open.contains_key(&run.id)).then_some(())).and_then(|_| {
        let l = futures_now(list(&app));
        l.agents.into_iter().find(|a| a.name == "watch").and_then(|a| a.triggers.into_iter().find_map(|t| t.runs.into_iter().find(|r| r.id == run.id)))
    })).await;
    let why = ended.why.unwrap_or_default();
    assert!(why.contains("has ended") && !why.contains("no longer running"), "it is carried on, not sent words nobody holds: {why}");
}

#[tokio::test(flavor = "multi_thread")]
async fn an_event_wakes_the_agents_waiting_on_its_topic_but_never_the_one_that_published_it() {
    let (app, ways) = tower("engine-events", serde_json::json!({}));
    let callsign = agent(&app, "a3");
    write(&app, "agents/outreach.md", &file("outreach", &callsign, "[[when]]\non = \"shop.*\"\n", "You email new stores.")).await;
    answer_card(&app, permit::ALLOW, Some(true));
    until_state(&app, "outreach", AgentState::Here).await;
    let station = config::station(&app.cfg());
    bus::publish(&app, "shop.mine", "from itself", format!("{station}/outreach"), Some(airband_core::peer::Family { name: Some("outreach".into()), ..Default::default() })).await.unwrap();
    bus::publish(&app, "other.thing", "not its topic", station.clone(), None).await.unwrap();
    schedules::tick(&app).await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(ways.0.lock().unwrap().is_empty(), "neither its own event nor another topic wakes it");
    bus::publish(&app, "shop.new-list", "120 new stores in lists/today.csv", format!("{station}/research"), Some(Default::default())).await.unwrap();
    schedules::tick(&app).await;
    let words = until(|| ways.0.lock().unwrap().first().cloned()).await;
    assert!(words.1.contains("Events since your last run:\n- shop.new-list from") && words.1.contains("120 new stores"), "{}", words.1);
    assert!(!words.1.contains("from itself"));
    let bad = http_publish(&app, "not a topic").await;
    assert!(matches!(bad, Published::Refused { .. }));
}

#[tokio::test(flavor = "multi_thread")]
async fn wildcard_subscriptions_respect_worker_relationships_across_computers() {
    use airband_core::peer::local::Sender;
    let (home, ways) = linked("event-family-home", "event-home", "event-away", "a");
    let (away, away_ways) = linked("event-family-away", "event-away", "event-home", "b");
    peers::outbound::in_process::link("event-home", &home);
    peers::outbound::in_process::link("event-away", &away);
    for (tower, name, id, parent) in [
        (&home, "lead", "lead-id", None), (&home, "outsider", "outsider-id", None),
        (&home, "sibling", "sibling-id", Some("lead")), (&away, "worker", "worker-id", Some("lead"))
    ] {
        agent(tower, id);
        let mut settings = parent.map(|p| format!("reports_to = \"{p}\"\n")).unwrap_or_default();
        settings.push_str("[[when]]\non = \"*\"\n");
        write(tower, &format!("agents/{name}.md"), &file(name, id, &settings, name)).await;
        answer_card(tower, permit::ALLOW, Some(true));
        until_state(tower, name, AgentState::Here).await;
    }
    // An unrelated session using the lead's callsign still has no named relationship.
    agent(&home, "display-only");
    home.change().rename_agent("display-only", "lead").unwrap();
    for (tower, from, topic, text) in [
        (&home, Some("display-only"), "sample.new", "display-only event"), (&home, Some("lead-id"), "sample.new", "lead event"),
        (&away, Some("worker-id"), "sample.new", "worker event"), (&away, Some("worker-id"), "reports.lead", "worker report"),
        (&away, None, "sample.user", "script event"),
    ] {
        let sender = from.map(|id| Sender { agent: Some(id.into()), ..Default::default() });
        let (display, family) = bus::publisher(tower, sender.as_ref()).unwrap();
        bus::publish(tower, topic, text, display, family).await.unwrap();
    }
    // A legacy tower's bare display string cannot establish parentage.
    bus::publish(&away, "sample.new", "legacy event", "event-away/lead".into(), None).await.unwrap();
    sync::share(&away).await;
    schedules::tick(&home).await;
    schedules::tick(&away).await;
    for (calls, id, yes, no) in [
        (&ways, "lead-id", vec!["worker event", "worker report", "display-only event", "script event"], vec!["lead event", "legacy event"]),
        (&ways, "outsider-id", vec!["lead event", "display-only event", "script event"], vec!["worker event", "worker report", "legacy event"]),
        (&ways, "sibling-id", vec!["lead event", "script event"], vec!["worker event", "worker report", "display-only event", "legacy event"]),
        (&away_ways, "worker-id", vec!["lead event", "script event"], vec!["worker event", "worker report", "display-only event", "legacy event"]),
    ] {
        let words = until(|| calls.0.lock().unwrap().iter().find(|(agent, _)| agent == id).map(|(_, text)| text.clone())).await;
        for phrase in yes { assert!(words.contains(phrase), "{id} missed {phrase}: {words}"); }
        for phrase in no { assert!(!words.contains(phrase), "{id} received {phrase}: {words}"); }
    }
}

async fn http_publish(app: &Arc<App>, topic: &str) -> Published {
    match bus::publish(app, topic, "", "x".into(), None).await {
        Ok(event) => Published::Done { event },
        Err(why) => Published::Refused { why },
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn memory_is_searched_and_a_removed_file_is_removed() {
    let (app, _) = tower("engine-recall", serde_json::json!({}));
    write(&app, "shops/brief.md", "Research found 41,212 fake stores. Removals: three suspended today.").await;
    write(&app, "notes/other.md", "Nothing about that here.").await;
    let found = recall(&app, "suspended stores", None).await;
    assert_eq!(found.found.first().map(|f| f.path.as_str()), Some("shops/brief.md"), "{found:?}");
    std::fs::remove_file(app.engine.dir().join("shops/brief.md")).unwrap();
    tick(&app).await;
    let doc = app.db(|s| memory::get(s, "shops/brief.md")).await.unwrap();
    assert!(doc.gone);
    assert!(recall(&app, "suspended", None).await.found.iter().all(|f| f.path != "shops/brief.md"));
}

fn linked(name: &str, station: &str, other: &str, side: &str) -> (Arc<App>, Arc<FakeWays>) {
    tower(name, serde_json::json!({ "station": station, "peers_on": true, "peers": [{ "name": other, "side": side, "secret": SECRET }] }))
}

#[tokio::test(flavor = "multi_thread")]
async fn memory_events_and_his_allow_reach_his_other_computer_and_the_agent_runs_only_on_its_home() {
    let (mac, _) = linked("engine-sync-mac", "mac-en", "mini-en", "a");
    let (mini, _) = linked("engine-sync-mini", "mini-en", "mac-en", "b");
    peers::outbound::in_process::link("mini-en", &mini);
    peers::outbound::in_process::link("mac-en", &mac);
    write(&mac, "notes/brief.md", "Written on the mac.").await;
    write(&mac, "agents/lead.md", "+++\nname = \"lead\"\nhome = \"mini-en\"\nalso = [\"mac-en\"]\n[[when]]\nevery = 120\n+++\nYou lead.\n").await;
    assert!(mac.read().log.iter().all(|e| e.permit.is_none()), "its home asks him, not the computer it was written on");
    sync::share(&mac).await;
    assert_eq!(std::fs::read_to_string(mini.engine.dir().join("notes/brief.md")).unwrap(), "Written on the mac.");
    tick(&mini).await;
    assert_eq!(state_of(&mini, "lead").await.state, AgentState::Asking);
    answer_card(&mini, permit::ALLOW, Some(true));
    until_state(&mini, "lead", AgentState::Here).await;
    bus::publish(&mini, "shop.new-list", "on the mini", "mini-en".into(), None).await.unwrap();
    sync::share(&mini).await;
    tick(&mac).await;
    let mac_sees = state_of(&mac, "lead").await;
    assert_eq!((mac_sees.state, mac_sees.holder.as_deref()), (AgentState::Elsewhere, Some("mini-en")), "the mac knows the mini holds it");
    assert!(mac.db(|s| bus::newest(s, 10)).await.iter().any(|e| e.text == "on the mini"));

    // an edit on the mini comes back to the mac, and the newest version wins on both
    std::fs::write(mini.engine.dir().join("notes/brief.md"), "Changed on the mini.").unwrap();
    tick(&mini).await;
    sync::share(&mini).await;
    assert_eq!(std::fs::read_to_string(mac.engine.dir().join("notes/brief.md")).unwrap(), "Changed on the mini.");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_computer_takes_an_agent_over_only_when_those_before_it_are_away_and_gives_it_back() {
    let (pc, _) = linked("engine-lease", "pc-le", "mini-le", "a");
    let list = ["mini-le".to_string(), "pc-le".to_string()];
    let now = now_secs();
    // just started, and nothing heard yet: it waits before taking over
    assert!(!agents_holds(&pc, &list, now));
    pc.engine.with(|k| k.started = Some(now - 1000));
    // the mini was heard a moment ago and holds it
    pc.engine.with(|k| {
        k.heard.insert("mini-le".into(), now - 10);
        k.leases.insert("lead".into(), Lease { agent: "lead".into(), station: "mini-le".into(), until: now + 100, released: false });
    });
    assert!(!agents_holds(&pc, &list, now));
    // the mini away: its lease runs out, and it is not heard from
    assert!(agents_holds(&pc, &list, now + 400), "taken over");
    // the mini back: the pc gives it back once it is between runs
    pc.engine.with(|k| k.heard.insert("mini-le".into(), now + 450));
    assert!(!agents_holds(&pc, &list, now + 460));
    assert!(pc.engine.with(|k| k.mine["lead"].released));
}

fn agents_holds(app: &Arc<App>, list: &[String], now: u64) -> bool {
    agents::holds_for_test(app, "lead", list, now)
}

#[tokio::test(flavor = "multi_thread")]
async fn what_an_agent_that_reports_to_another_would_tell_him_goes_to_that_one_and_wakes_nobody() {
    let (app, ways) = tower("engine-reports", serde_json::json!({}));
    let (worker, lead) = (agent(&app, "w1"), agent(&app, "l1"));
    write(&app, "agents/lead.md", &file("lead", &lead, "", "You lead the shop's agents.")).await;
    answer_card(&app, permit::ALLOW, Some(true));
    until_state(&app, "lead", AgentState::Here).await;
    write(&app, "agents/worker.md", &file("worker", &worker, "reports_to = \"lead\"\n", "You check the inbox.")).await;
    answer_card(&app, permit::ALLOW, Some(true));
    until_state(&app, "worker", AgentState::Here).await;
    assert_eq!(state_of(&app, "worker").await.reports_to.as_deref(), Some("lead"));
    until(|| app.read().reporting.get("w1").map(|r| r.lead.clone())).await;
    assert!(app.read().roster_entries(&Default::default()).iter().any(|r| r.id.as_str() == "w1" && r.reports_to.as_deref() == Some("lead")), "his radio is told who it reports to");

    let outsider = agent(&app, "unrelated");
    let ask_from = |id: &str, name: &str| RunNow {
        id: None,
        name: name.into(), prompt: Some("test request".into()),
        from: Some(airband_core::peer::local::Sender { agent: Some(id.into()), ..Default::default() }),
    };
    assert!(matches!(run_now(&app, ask_from("unrelated", "worker")).await, Ran::Refused { .. }));
    assert!(matches!(run_now(&app, ask_from("missing", "worker")).await, Ran::Refused { .. }));
    {
        let inner = app.read();
        assert!(inner.may_message("l1", "w1") && inner.may_message("w1", "l1"));
        assert!(!inner.may_message("w1", "unrelated") && !inner.may_message("unrelated", "w1"));
        assert!(!inner.may_message_definition("w1", Some(&outsider), None));
        assert!(!inner.may_message_definition("unrelated", Some("fresh worker"), Some("lead")));
        assert!(inner.may_message_definition("l1", Some("fresh worker"), Some("lead")));
    }

    let said = |id: &str, kind: Kind, words: &str| {
        let mut inner = app.change();
        inner.record(Entry { id: id.into(), from: worker.clone(), agent: Some("w1".into()), kind: Some(kind), short: Some(words.into()), full: words.into(), aloud: Aloud::Waiting, ..Entry::default() });
        push::consider(&app, &mut inner, id);
    };
    let events = |topic: &str| futures_now(app.db(|s| bus::newest(s, 20))).into_iter().filter(|e| e.topic == topic).collect::<Vec<_>>();

    // a report: not for his ears, and it waits for the lead's next run
    said("r1", Kind::Report, "Three new stores on the list.");
    assert!(!app.read().log.iter().find(|e| e.id == "r1").unwrap().aloud.unheard(), "not read out on a call");
    until(|| events("reports.lead").first().cloned()).await;
    schedules::tick(&app).await;
    assert!(ways.0.lock().unwrap().is_empty(), "a report runs nothing by itself");
    // chatter goes nowhere
    said("f1", Kind::Fyi, "Looking at the inbox now.");

    // something only he could act on runs the lead at once, with the report that waited
    said("n1", Kind::NeedsYou, "A merchant asks for a call tomorrow. May I offer 10am?");
    until(|| events("needs.lead").first().cloned()).await;
    // the event is handed to the lead's trigger apart from its publishing, so the trigger is looked at until it runs
    let words = until(|| {
        futures_now(schedules::tick(&app));
        ways.0.lock().unwrap().iter().find(|(to, _)| to == "l1").cloned()
    })
    .await
    .1;
    assert!(words.contains("worker: A merchant asks for a call tomorrow") && words.contains("worker: Three new stores on the list."), "{words}");
    assert!(!words.contains("Looking at the inbox"), "{words}");

    // his own words to it are answered to him, as with any agent
    app.change().record(Entry { id: "h1".into(), from: HIM.into(), his: true, to_agents: vec!["w1".into()], full: "Anything new?".into(), ..Entry::default() });
    said("r2", Kind::Report, "Nothing new since this morning.");
    assert!(app.read().log.iter().find(|e| e.id == "r2").unwrap().aloud.unheard(), "his answer is read out to him");
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(!events("reports.lead").iter().any(|e| e.text.contains("Nothing new since")), "and does not go to the lead");
}

#[tokio::test(flavor = "multi_thread")]
async fn what_an_agent_ends_a_run_with_is_its_record_and_reaches_him_only_when_it_needs_him_or_is_sent() {
    let (app, _ways) = tower("engine-record", serde_json::json!({}));
    let callsign = agent(&app, "a1");
    write(&app, "agents/inbox.md", &file("inbox", &callsign, "", "You answer the inbox.")).await;
    answer_card(&app, permit::ALLOW, Some(true));
    until_state(&app, "inbox", AgentState::Here).await;
    let Ran::Started { .. } = run_now(&app, RunNow { id: None, name: "inbox".into(), prompt: Some("Look.".into()), from: None }).await else { panic!("not run") };
    until(|| app.read().run_lines.iter().next().cloned()).await;

    let said = |id: &str, kind: Kind, words: &str| {
        let mut inner = app.change();
        inner.record(Entry { id: id.into(), from: callsign.clone(), agent: Some("a1".into()), kind: Some(kind), short: Some(words.into()), full: words.into(), aloud: Aloud::Waiting, ..Entry::default() });
        push::consider(&app, &mut inner, id);
    };
    let unheard = |id: &str| app.read().log.iter().find(|e| e.id == id).unwrap().aloud.unheard();
    // the end of a run it did on its own: kept, quietly
    said("r1", Kind::Report, "Nothing needed from you.");
    assert!(!unheard("r1") && app.read().log.iter().any(|e| e.id == "r1"), "kept in his chat, not read out");
    // something it needs him for still reaches him
    said("n1", Kind::NeedsYou, "The merchant wants a call; which day?");
    assert!(unheard("n1"));
    // and words it sends him on purpose
    app.change().meant.insert("m1".into());
    said("m1", Kind::Report, "Today: three removals filed, one call booked.");
    assert!(unheard("m1"));
    // his own words to it are answered to him
    app.change().record(Entry { id: "h1".into(), from: HIM.into(), his: true, to_agents: vec!["a1".into()], full: "Anything new?".into(), ..Entry::default() });
    said("r2", Kind::Report, "Nothing new since this morning.");
    assert!(unheard("r2"));
}

/// A lead whose file was renamed after its session was bound to it (the Mac mini's watchdog, once "storewatchdog
/// lead") is known by its new name: its workers report to that name, and set_worker from its session is taken as
/// that lead's, not refused as from an agent no longer defined.
#[tokio::test(flavor = "multi_thread")]
async fn a_lead_whose_file_was_renamed_still_manages_its_workers_under_its_new_name() {
    use airband_core::engine::{SetWorker, WorkerSet};
    let (app, _ways) = tower("engine-renamed", serde_json::json!({}));
    let lead = agent(&app, "l9");
    let from = || Some(airband_core::peer::local::Sender { agent: Some("l9".into()), ..Default::default() });
    write(&app, "agents/lead.md", &file("storewatchdog lead", &lead, "manages = true\n", "You run the shop's team.")).await;
    answer_card(&app, permit::ALLOW, Some(true));
    until_state(&app, "storewatchdog lead", AgentState::Here).await;
    // renamed in its file, the same session: allowed again, and bound under the new name too
    write(&app, "agents/lead.md", &file("watchdog", &lead, "manages = true\n", "You run the shop's team.")).await;
    answer_card(&app, permit::ALLOW, Some(true));
    until_state(&app, "watchdog", AgentState::Here).await;
    let worker = Some("+++\nname = \"research\"\nsession = \"fresh\"\nreports_to = \"watchdog\"\n[[when]]\nevery = 60\n+++\nYou research.\n".to_string());
    let set = workers::set(&app, SetWorker { name: "research".into(), file: worker, from: from() }).await;
    assert_eq!(set, WorkerSet::Done { path: "agents/research.md".into() }, "taken as the lead's under its new name");
    assert!(app.read().log.iter().any(|e| e.full.contains("watchdog made research")), "his chat names it as it is now");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_lead_that_manages_others_makes_and_retires_its_own_workers_and_nothing_else_without_his_card() {
    use airband_core::engine::{SetWorker, WorkerSet};
    let (app, _ways) = tower("engine-manages", serde_json::json!({}));
    let lead = agent(&app, "l1");
    let from = || Some(airband_core::peer::local::Sender { agent: Some("l1".into()), ..Default::default() });
    write(&app, "agents/lead.md", &file("lead", &lead, "manages = true\n", "You run the shop's team.")).await;
    answer_card(&app, permit::ALLOW, Some(true));
    until_state(&app, "lead", AgentState::Here).await;
    let worker = |body: &str| Some(format!("+++\nname = \"inbox\"\nsession = \"fresh\"\n{body}[[when]]\nevery = 60\n+++\nYou answer the inbox.\n"));

    // its own worker: written and running, no card
    let cards = || app.read().log.iter().filter(|e| e.permit.is_some()).count();
    let before = cards();
    let set = workers::set(&app, SetWorker { name: "inbox".into(), file: worker("reports_to = \"lead\"\n"), from: from() }).await;
    assert_eq!(set, WorkerSet::Done { path: "agents/inbox.md".into() });
    let made = until_state(&app, "inbox", AgentState::Here).await;
    assert_eq!(made.reports_to.as_deref(), Some("lead"));
    assert_eq!(cards(), before, "no card for him");
    assert!(app.read().log.iter().any(|e| e.full.contains("lead made inbox")), "his chat says so");

    // changed: his chat line says by how much, and opened, which lines
    let changed = Some(worker("reports_to = \"lead\"\n").unwrap().replace("You answer the inbox.", "You answer the inbox by noon."));
    assert!(!matches!(workers::set(&app, SetWorker { name: "inbox".into(), file: changed, from: from() }).await, WorkerSet::Refused { .. }));
    let line = app.read().log.iter().rev().find(|e| e.full.contains("lead changed inbox")).cloned().expect("said");
    assert!(line.short.as_deref().unwrap().contains("(1 line added, 1 removed)"), "{:?}", line.short);
    assert!(line.full.contains("+ You answer the inbox by noon.") && line.full.contains("- You answer the inbox."), "{}", line.full);
    assert_eq!(cards(), before, "still no card");

    // not a worker of its own, not from anyone else
    let refused = |s: WorkerSet| matches!(s, WorkerSet::Refused { .. });
    assert!(refused(workers::set(&app, SetWorker { name: "inbox".into(), file: worker(""), from: from() }).await), "a worker says whom it reports to");
    let adopted = worker("reports_to = \"lead\"\n").map(|file| file.replace("\"fresh\"", &format!("\"{lead}\"")));
    assert!(refused(workers::set(&app, SetWorker { name: "inbox".into(), file: adopted, from: from() }).await), "a lead cannot assign another existing session to its worker");
    assert!(refused(workers::set(&app, SetWorker { name: "lead".into(), file: worker("reports_to = \"lead\"\n"), from: from() }).await));
    assert!(refused(workers::set(&app, SetWorker { name: "inbox".into(), file: worker("reports_to = \"lead\"\n"), from: None }).await), "his command line is not the lead");

    // retired: its file goes
    assert!(!refused(workers::set(&app, SetWorker { name: "inbox".into(), file: None, from: from() }).await));
    tick(&app).await;
    assert!(list(&app).await.agents.iter().all(|a| a.name != "inbox"));
}

/// Any agent he allowed makes and changes its own workers with no card, without saying it manages others, and its
/// worker can make workers of its own: only a root agent waits for him.
#[tokio::test(flavor = "multi_thread")]
async fn any_agent_makes_and_changes_its_own_workers_without_his_card_and_only_a_root_agent_waits_for_him() {
    use airband_core::engine::{SetWorker, WorkerSet};
    let (app, _ways) = tower("engine-parent", serde_json::json!({}));
    let lead = agent(&app, "p1");
    let from = |id: &str| Some(airband_core::peer::local::Sender { agent: Some(id.into()), ..Default::default() });
    let worker = |name: &str, body: &str| Some(format!("+++\nname = \"{name}\"\nsession = \"fresh\"\n{body}[[when]]\nevery = 60\n+++\nYou answer the inbox.\n"));
    let refused = |s: WorkerSet| matches!(s, WorkerSet::Refused { .. });
    write(&app, "agents/lead.md", &file("lead", &lead, "", "You run the shop's team.")).await;
    answer_card(&app, permit::ALLOW, Some(true));
    until_state(&app, "lead", AgentState::Here).await;

    let cards = || app.read().log.iter().filter(|e| e.permit.is_some()).count();
    let before = cards();
    // its first worker, then a change to it
    assert_eq!(workers::set(&app, SetWorker { name: "inbox".into(), file: worker("inbox", "reports_to = \"lead\"\n"), from: from("p1") }).await, WorkerSet::Done { path: "agents/inbox.md".into() });
    until_state(&app, "inbox", AgentState::Here).await;
    assert!(!refused(workers::set(&app, SetWorker { name: "inbox".into(), file: worker("inbox", "reports_to = \"lead\"\n").map(|f| f.replace("You answer the inbox.", "You answer the inbox, and file it.")), from: from("p1") }).await));
    assert_eq!(cards(), before, "no card for him");

    // a root agent is never made this way: a worker names its lead
    assert!(refused(workers::set(&app, SetWorker { name: "boss".into(), file: worker("boss", ""), from: from("p1") }).await), "a root agent waits for him");
    assert!(refused(workers::set(&app, SetWorker { name: "lead".into(), file: worker("lead", "reports_to = \"lead\"\n"), from: from("p1") }).await), "nor its own file");
}

#[tokio::test(flavor = "multi_thread")]
async fn his_phone_lists_an_agent_with_its_purpose_and_card_shows_its_file_and_notes_and_pauses_it_without_a_second_card() {
    let (app, _) = tower("engine-phone", serde_json::json!({}));
    write(&app, "watchdog/ledger.md", "- promised the shop a reply by Friday\n").await;
    write(&app, "agents/watchdog.md", &file("watchdog", "keep", "[[when]]\nevery = 120\n", "# Watchdog\n\nYou run the storefront watch for the user.\nYou keep its promises.\n\nMore below.")).await;
    let asking = state_of(&app, "watchdog").await;
    assert_eq!(asking.purpose.as_deref(), Some("Run the storefront watch for the user."));
    let card = app.read().log.iter().rev().find(|e| e.permit.is_some()).map(|e| e.id.clone()).unwrap();
    assert_eq!(asking.card.as_deref(), Some(card.as_str()), "the card's line, which his Allow on the page answers");
    assert!(phone::pause(&app, airband_core::engine::PauseAgent { id: None, name: "watchdog".into(), paused: true }).await.is_err(), "a version he has not allowed is not paused for him");

    answer_card(&app, permit::ALLOW, Some(true));
    let here = until_state(&app, "watchdog", AgentState::Here).await;
    assert_eq!(here.card, None);
    let shown = phone::file(&app, None, "watchdog").await.unwrap();
    assert!(shown.file.starts_with("+++\nname = \"watchdog\"") && shown.file.contains("More below."), "{}", shown.file);
    assert_eq!(shown.notes.iter().map(|n| n.path.as_str()).collect::<Vec<_>>(), ["watchdog/ledger.md"]);

    let cards = app.read().log.iter().filter(|e| e.permit.is_some()).count();
    phone::pause(&app, airband_core::engine::PauseAgent { id: None, name: "watchdog".into(), paused: true }).await.unwrap();
    until_state(&app, "watchdog", AgentState::Paused).await;
    assert!(app.schedules.with(|k| k.schedules.is_empty()), "nothing of it runs");
    let written = std::fs::read_to_string(app.engine.dir().join("agents/watchdog.md")).unwrap();
    assert!(written.contains("paused = true\n") && written.find("paused").unwrap() < written.find("[[when]]").unwrap(), "{written}");
    phone::pause(&app, airband_core::engine::PauseAgent { id: None, name: "watchdog".into(), paused: false }).await.unwrap();
    until_state(&app, "watchdog", AgentState::Here).await;
    assert_eq!(app.read().log.iter().filter(|e| e.permit.is_some()).count(), cards, "no card was put to him for his own change");
    assert!(!std::fs::read_to_string(app.engine.dir().join("agents/watchdog.md")).unwrap().contains("paused"));
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agent_defined_in_memory_is_reached_by_its_name_there_whatever_its_session_is_called() {
    let (app, ways) = tower("engine-named", serde_json::json!({ "peers_on": true }));
    let lead = agent(&app, "a1");
    agent(&app, "a2");
    write(&app, "agents/watchdog.md", &file("watchdog", &lead, "", "You lead.")).await;
    answer_card(&app, permit::ALLOW, Some(true));
    until_state(&app, "watchdog", AgentState::Here).await;
    assert_ne!(lead, "watchdog", "its session is called something else");
    let roster = app.read().roster_entries(&Default::default());
    assert_eq!(roster.iter().find(|r| r.id.as_str() == "a1").and_then(|r| r.defined_as.clone()).as_deref(), Some("watchdog"), "the roster says which session runs it");
    assert_eq!(roster.iter().find(|r| r.id.as_str() == "a2").and_then(|r| r.defined_as.clone()), None);
    let ask = |to: &str| airband_core::peer::local::Send { from: airband_core::peer::local::Sender { held: None, agent: Some("a2".into()), ancestors: Vec::new() }, to: airband_core::peer::Address::anywhere(to), text: "Which list goes out tonight?".into(), thread: None, start: false, send_now: false, start_as: None, files: Vec::new(), reason: None, secret: false };
    let sent = crate::tower::peers::outbound::send(&app, ask("watchdog")).await;
    assert_eq!(sent.note.refused, None, "{sent:?}");
    let given = until(|| ways.0.lock().unwrap().iter().find(|(id, words)| id == "a1" && words.contains("Which list goes out tonight?")).cloned()).await;
    assert_eq!(given.0, "a1");
}

#[test]
fn a_file_that_names_another_session_never_reaches_one_its_agent_ran_in_before() {
    assert_eq!(agents::bound_key("watchdog", None), "watchdog");
    assert_eq!(agents::bound_key("watchdog", Some("keep")), "watchdog");
    assert_eq!(agents::bound_key("watchdog", Some("storewatchdog watchdog")), "watchdog @ storewatchdog watchdog");
    assert_ne!(agents::bound_key("watchdog", Some("shop two")), agents::bound_key("watchdog", Some("keep")));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_file_memory_does_not_copy_is_listed_with_why_and_never_taken_as_removed() {
    let (app, _) = tower("engine-skipped", serde_json::json!({}));
    let dir = app.engine.dir();
    std::fs::create_dir_all(dir.join("lead")).unwrap();
    std::fs::write(dir.join("lead/due-gate.sh"), "#!/bin/sh\nexit 1\n").unwrap();
    std::fs::write(dir.join("lead/shot.png"), [0x89u8, 0x50, 0x4e, 0x47, 0xff, 0xfe, 0x00, 0x01]).unwrap();
    std::fs::write(dir.join("lead/video.mov"), vec![0xffu8; airband_core::engine::DOC_LARGEST + 1]).unwrap();
    std::fs::write(dir.join("lead/server.pem"), "-----BEGIN-----").unwrap();
    tick(&app).await;
    let listed = list(&app).await;
    let kept: Vec<String> = futures_now(app.db(|s| memory::get(s, "lead/due-gate.sh"))).into_iter().map(|d| d.body).collect();
    assert_eq!(kept, ["#!/bin/sh\nexit 1\n"], "a script its work needs is copied");
    // a small picture goes as its bytes; one past what a file may be is not copied, and says why
    assert_eq!(futures_now(app.db(|s| memory::get(s, "lead/shot.png"))).and_then(|d| d.bytes).and_then(|b| airband_core::encode::unbase64(&b)), Some(vec![0x89u8, 0x50, 0x4e, 0x47, 0xff, 0xfe, 0x00, 0x01]));
    assert_eq!(listed.skipped.iter().map(|s| s.path.as_str()).collect::<Vec<_>>(), ["lead/video.mov"], "{:?}", listed.skipped);
    assert!(listed.skipped[0].why.contains("more than one file may be"));
    assert!(futures_now(app.db(|s| memory::get(s, "lead/server.pem"))).is_none(), "a secret by its name is never in memory");
}

/// What its card says it never does is kept where it names tools and its coding tool can be kept from them: each
/// session started for it is, by its tool's own deny, whatever its permission mode. Words alone are its word.
#[tokio::test(flavor = "multi_thread")]
async fn what_an_agent_never_does_is_kept_by_its_tool_where_its_file_names_the_tools() {
    let launchers: serde_json::Map<String, serde_json::Value> = airband_core::catalog::built().tools.iter().flat_map(|t| t.launchers.iter()).filter(|l| l.harness == "claude-code").map(|l| (l.name.clone(), serde_json::to_value(l).unwrap())).collect();
    let (app, _) = tower("engine-never", serde_json::json!({ "launchers": launchers }));
    let head = "may = [\"approve drafts\"]\nasks = [\"spending\"]\nnever = [\"promises dates\", { says = \"sends email\", deny = [\"mcp__gmail\"] }]\n[[when]]\nevery = 120\n";
    write(&app, "agents/lead.md", &file("lead", "keep", head, "You watch research.")).await;
    answer_card(&app, permit::ALLOW, Some(true));
    let lead = until_state(&app, "lead", AgentState::Here).await;
    assert_eq!((lead.may, lead.asks), (vec!["approve drafts".to_string()], vec!["spending".to_string()]));
    assert_eq!(lead.never, [NeverListed { says: "promises dates".into(), kept: false }, NeverListed { says: "sends email".into(), kept: true }]);
    assert_eq!(lead.computers.len(), 1);
    assert!(app.schedules.with(|k| k.schedules.values().all(|s| s.deny == ["mcp__gmail"])));

    // a tower whose coding tool cannot be kept from tools says so: only the agent's word
    let (other, _) = tower("engine-never-none", serde_json::json!({}));
    write(&other, "agents/lead.md", &file("lead", "keep", head, "You watch research.")).await;
    assert!(state_of(&other, "lead").await.never.iter().all(|n| !n.kept));
}

/// A job that is done ends: the agent itself (its session) or its lead says so, and nobody else can. Its file is
/// set aside in memory, its triggers stop, and his chat says why.
#[tokio::test(flavor = "multi_thread")]
async fn an_agent_whose_job_is_done_ends_itself_and_its_file_is_set_aside() {
    use airband_core::engine::{Finish, WorkerSet};
    let (app, _ways) = tower("engine-finish", serde_json::json!({}));
    let me = agent(&app, "f1");
    agent(&app, "f2");
    write(&app, "agents/checkout.md", &file("checkout", &me, "[[when]]\nevery = 1440\n", "Check the checkout issue each morning until it is fixed.")).await;
    answer_card(&app, permit::ALLOW, Some(true));
    until_state(&app, "checkout", AgentState::Here).await;
    let from = |id: &str| Some(airband_core::peer::local::Sender { agent: Some(id.into()), ..Default::default() });
    let ask = |id: &str, why: &str| Finish { name: "checkout".into(), why: why.into(), from: from(id) };

    assert!(matches!(workers::finish(&app, ask("f2", "fixed")).await, WorkerSet::Refused { .. }), "another session cannot end it");
    assert!(matches!(workers::finish(&app, ask("f1", " ")).await, WorkerSet::Refused { .. }), "it says why");
    assert_eq!(workers::finish(&app, ask("f1", "the fix shipped and checkout works")).await, WorkerSet::Done { path: "finished/checkout.md".into() });
    assert!(!app.engine.dir().join("agents/checkout.md").exists() && app.engine.dir().join("finished/checkout.md").exists());
    assert!(list(&app).await.agents.iter().all(|a| a.name != "checkout"), "it is gone from the agents");
    assert!(app.schedules.with(|k| k.schedules.is_empty()), "and its triggers with it");
    assert!(app.read().log.iter().any(|e| e.short.as_deref() == Some("checkout is done: the fix shipped and checkout works")));
}

/// New agent on his phone starts a chat that helps him hand off work, on his defaults: a computer that starts no
/// agent says so, in words.
#[tokio::test(flavor = "multi_thread")]
async fn new_agent_starts_a_chat_that_helps_him_hand_off_work_or_says_why_not() {
    let (app, _) = tower("engine-new", serde_json::json!({}));
    let reply = phone::new_agent(&app, airband_core::engine::NewAgent { said: Some("watch my PRs".into()), change: None, ..Default::default() }).await;
    assert!(reply.say.contains("not set up to start"), "{}", reply.say);
    // Change on a card that names an agent no longer there says so
    let reply = phone::new_agent(&app, airband_core::engine::NewAgent { said: None, change: Some("gone".into()), ..Default::default() }).await;
    assert!(reply.say.contains("no agent called gone"), "{}", reply.say);
    // A chosen folder that does not exist on this computer is refused before launching
    let missing = app.engine.dir().join("missing-builder-folder").to_string_lossy().into_owned();
    let reply = phone::new_agent(&app, airband_core::engine::NewAgent { folder: Some(missing), ..Default::default() }).await;
    assert!(reply.say.contains("not on this computer"), "{}", reply.say);
}

/// New agent with a folder picked runs Agent Builder in that folder and tells it where to put the agent's file.
#[cfg(unix)]
#[tokio::test]
async fn new_agent_with_chosen_folder_runs_there_and_names_it() {
    let (app, _) = tower("builder-folder", serde_json::json!({
        "launcher": "helper",
        "launchers": { "helper": { "harness": "test", "argv": ["sh", "-c", "case \"$1\" in *'chose the folder'*'picked-project'*'chose this folder for the new agent'*) exit 0;; *) exit 1;; esac", "sh", "{task}"] } }
    }));
    let project = std::env::temp_dir().join(format!("airband-picked-project-{}", config::random_hex(4)));
    airband_io::files::make_folder(&project).unwrap();
    let reply = phone::new_agent(&app, airband_core::engine::NewAgent { folder: Some(project.to_string_lossy().into_owned()), ..Default::default() }).await;
    assert!(matches!(reply.effect.as_deref(), Some(airband_core::radio::Effect::Launching(_))), "{}", reply.say);
}

/// The launcher gets the creation instructions. The user's feed keeps only their brief.
#[cfg(unix)]
#[tokio::test]
async fn new_agent_starts_a_chat_with_the_brief_and_keeps_the_instructions_out_of_the_feed() {
    let (app, _) = tower("creation-brief", serde_json::json!({
        "launcher": "helper",
        "launchers": { "helper": { "harness": "test", "argv": ["sh", "-c", "case \"$1\" in *'Propose'*'Watch checkout') exit 0;; *) exit 1;; esac", "sh", "{task}"] } }
    }));
    let reply = phone::new_agent(&app, airband_core::engine::NewAgent { said: Some("Watch checkout".into()), change: None, ..Default::default() }).await;
    assert!(matches!(reply.effect.as_deref(), Some(airband_core::radio::Effect::Launching(_))), "{}", reply.say);
    let inner = app.read();
    assert!(inner.log.iter().any(|line| line.his && line.full == "Watch checkout"));
    assert!(inner.log.iter().all(|line| !line.full.contains("Propose")));
}

/// New agent on the tool he changed it to, not his usual one: a new session of that tool, which opens by looking
/// and proposing.
#[cfg(unix)]
#[tokio::test]
async fn new_agent_on_the_tool_he_picked_starts_that_tool_and_opens_by_proposing() {
    let (app, _) = tower("start-helper", serde_json::json!({
        "launcher": "usual",
        "launchers": {
            "usual": { "harness": "usual-tool", "argv": ["false"] },
            "chosen": { "harness": "chosen-tool", "argv": ["sh", "-c", "case \"$1\" in *'Not every agent is for a project'*) exit 0;; *) exit 1;; esac", "sh", "{task}"] }
        }
    }));
    let reply = phone::new_agent(&app, airband_core::engine::NewAgent { tool: Some("chosen-tool".into()), ..Default::default() }).await;
    assert!(matches!(reply.effect.as_deref(), Some(airband_core::radio::Effect::Launching(_))), "{}", reply.say);
}

/// An Agent Builder chat becomes the agent it made once he allows it: the chat is called by the agent's name, and
/// the agent runs in it still, though its file names the chat by the name it had.
#[tokio::test(flavor = "multi_thread")]
async fn an_agent_builder_chat_becomes_the_agent_it_made() {
    let (app, _) = tower("builder-becomes", serde_json::json!({}));
    let callsign = agent(&app, "b1");
    let cwd = app.read().find("b1").and_then(|s| s.agent.cwd.clone()).unwrap();
    app.db(|store| drop(store.conn().execute("insert into builders (agent) values ('b1')", []))).await;
    write(&app, "agents/inbox.md", &file("inbox", &callsign, &format!("folder = {cwd:?}\n"), "You answer the inbox.")).await;
    assert_card_in_chat(&app, "b1");
    {
        let mut inner = app.change();
        inner.no_longer_waiting("b1");
        inner.supersede("b1", false);
        assert!(inner.unheard().any(|e| e.permit.is_some()), "a new turn cannot silence the approval");
    }
    answer_card(&app, permit::ALLOW, Some(true));
    until_state(&app, "inbox", AgentState::Here).await;
    until(|| app.read().find("b1").map(|s| s.callsign.text()).filter(|c| c.ends_with("inbox"))).await;
    let left = app.db(|store| store.conn().query_row("select count(*) from builders", [], |r| r.get::<_, i64>(0)).unwrap()).await;
    assert_eq!(left, 0, "it becomes an agent once");
    // looked at again after the rename: it still runs in that chat
    tick(&app).await;
    assert_eq!(state_of(&app, "inbox").await.agent.as_deref(), Some("b1"));
}

/// New agent: Agent Builder is told the agents he already has, and that the folder it runs in is no project, so
/// it asks what the agent is for first, a project or not, rather than guessing from the memory folder.
#[cfg(unix)]
#[tokio::test]
async fn new_agent_tells_agent_builder_his_agents_and_to_ask_what_it_is_for() {
    let (app, _) = tower("builder-knows", serde_json::json!({
        "launcher": "helper",
        "launchers": { "helper": { "harness": "test", "argv": ["sh", "-c", "case \"$1\" in *'not a project of theirs'*'Their projects'*'- lead'*'Not every agent is for a project'*) exit 0;; *) exit 1;; esac", "sh", "{task}"] } }
    }));
    write(&app, "agents/lead.md", &file("lead", "keep", "", "You watch research.")).await;
    let reply = phone::new_agent(&app, airband_core::engine::NewAgent::default()).await;
    assert!(matches!(reply.effect.as_deref(), Some(airband_core::radio::Effect::Launching(_))), "{}", reply.say);
}

/// Create agent from a chat's menu: Agent Builder is given that conversation, his words and the agent's, and told to
/// suggest only what it shows; the feed keeps a short line, not the conversation.
#[cfg(unix)]
#[tokio::test]
async fn create_agent_from_a_chat_gives_agent_builder_that_conversation() {
    let (app, _) = tower("create-from-chat", serde_json::json!({
        "launcher": "helper",
        "launchers": { "helper": { "harness": "test", "argv": ["sh", "-c", "case \"$1\" in *'tapped Create agent'*'User: Check the release notes again'*': Done: two typos fixed'*) exit 0;; *) exit 1;; esac", "sh", "{task}"] } }
    }));
    {
        let mut inner = app.change();
        inner.record(Entry { id: "h1".into(), from: HIM.into(), his: true, to_agents: vec!["a1".into()], full: "Check the release notes again".into(), ..Entry::default() });
        inner.record(Entry { id: "a1-1".into(), from: "writer".into(), agent: Some("a1".into()), full: "Done: two typos fixed".into(), ..Entry::default() });
        inner.record(Entry { id: "o1".into(), from: "other".into(), agent: Some("a2".into()), full: "Not this chat".into(), ..Entry::default() });
    }
    let reply = phone::new_agent(&app, airband_core::engine::NewAgent { from: Some("a1".into()), ..Default::default() }).await;
    assert!(matches!(reply.effect.as_deref(), Some(airband_core::radio::Effect::Launching(_))), "{}", reply.say);
    assert!(app.read().log.iter().all(|line| !line.full.contains("tapped Create agent")));
}

/// Create agent from an open agent matches that agent's coding tool, launcher, folder, model, effort and
/// permissions — even when multiple tools are configured with no default launcher and the chat has no messages yet.
#[tokio::test(flavor = "multi_thread")]
async fn create_agent_from_matches_open_agents_tool_folder_and_settings() {
    let (app, _) = tower("create-from-match", serde_json::json!({
        "launchers": {
            "claude-held": {
                "harness": "claude-code",
                "models": { "opus": "opus", "sonnet": "sonnet" },
                "efforts": ["low", "medium", "high"],
                "with_mode": { "bypassPermissions": ["--permission-mode", "bypassPermissions"] },
                "held": { "by": "lines", "fresh": ["claude"], "resume": ["claude"], "line": "{text}" }
            },
            "codex-held": {
                "harness": "codex",
                "held": { "by": "acp", "program": ["codex"] }
            }
        }
    }));
    let project = std::env::temp_dir().join(format!("airband-from-open-{}", config::random_hex(4)));
    airband_io::files::make_folder(&project).unwrap();
    let cwd = project.to_string_lossy().into_owned();
    {
        let mut inner = app.change();
        inner.check_in(&airband_core::agent::Agent {
            cwd: Some(cwd.clone()),
            deliver: Some(Deliver::Held),
            ..crate::adapters::agent_with("open-1", "claude-code")
        }).unwrap();
        let s = inner.session("open-1").unwrap();
        s.model = Some("claude-opus-4-6".into());
        s.effort = Some("high".into());
        inner.held.push(crate::tower::held::Kept {
            id: "open-1".into(),
            cwd: cwd.clone(),
            launcher: "claude-held".into(),
            model: None,
            effort: Some("high".into()),
            mode: Some("bypassPermissions".into()),
            session: None,
            back: None,
            deny: Vec::new(),
            sleeping: false,
            extra: std::collections::BTreeMap::new(),
        });
    }
    let ask = airband_core::engine::NewAgent { from: Some("open-1".into()), ..Default::default() };
    let matched = phone::from_agent(&app, "open-1", &app.engine.dir(), &ask).await;
    assert_eq!(matched.tool.as_deref(), Some("claude-code"));
    assert_eq!(matched.launcher.as_ref().map(|l| l.as_str()), Some("claude-held"));
    assert_eq!(matched.folder.as_deref(), Some(cwd.as_str()));
    assert_eq!(matched.settings.get("model").and_then(|v| v.as_deref()), Some("opus"));
    assert_eq!(matched.settings.get("effort").and_then(|v| v.as_deref()), Some("high"));
    assert_eq!(matched.settings.get("mode").and_then(|v| v.as_deref()), Some("bypassPermissions"));
}

#[tokio::test]
async fn builder_failure_waits_for_registration_and_frees_only_the_failed_launch() {
    let (app, _) = tower("late-builder", serde_json::json!({}));
    let guard = app.engine.builder_starts.lock().await;
    let failed = phone::builder_failed(&app, "late".into());
    tokio::pin!(failed);
    // Failure raced the reply. It cannot remove the claim before it is written.
    assert!(tokio::time::timeout(std::time::Duration::from_millis(10), &mut failed).await.is_err());
    {
        let mut inner = app.change();
        inner.pre_name_builder("late", "shop");
        inner.builder_for.insert("late".into(), "src".into());
    }
    app.db(|store| {
        store.conn().execute("insert into builders (agent, source) values ('late', 'src'), ('other', null)", []).unwrap();
    }).await;
    drop(guard);
    failed.await;
    assert!(!app.read().builder_for.contains_key("late"));
    assert!(!app.read().given.contains_key(&AgentId::new("late")));
    let left: String = app.db(|store| store.conn().query_row("select group_concat(agent) from builders", [], |r| r.get(0)).unwrap()).await;
    assert_eq!(left, "other");
}

/// Starting Agent Builder from a chat pre-names it "Agent Builder" before check-in (so a slow tool's auto-title
/// never overwrites it), links it via `RosterEntry.builder_for`, and makes repeated Create agent calls idempotent.
#[tokio::test(flavor = "multi_thread")]
async fn create_agent_from_is_idempotent_pre_names_builder_and_exposes_builder_for() {
    let (app, _) = tower("builder-idempotent", serde_json::json!({}));
    let project = std::env::temp_dir().join(format!("airband-builder-idem-{}", config::random_hex(4)));
    airband_io::files::make_folder(&project).unwrap();
    let cwd = project.to_string_lossy().into_owned();
    let team_name = {
        let mut inner = app.change();
        inner.check_in(&airband_core::agent::Agent {
            cwd: Some(cwd.clone()),
            ..crate::adapters::agent_with("src-1", "test")
        }).unwrap();
        let team = inner.find("src-1").unwrap().team.clone();
        inner.team_name(&team).unwrap().to_string()
    };
    // Simulate a slow-starting builder recorded before check-in
    {
        let mut inner = app.change();
        inner.pre_name_builder("b-1", &team_name);
        inner.builder_for.insert("b-1".into(), "src-1".into());
    }
    app.db(|store| drop(store.conn().execute("insert into builders (agent, source) values ('b-1', 'src-1')", []))).await;

    // A second Create agent call while b-1 is still booting reuses b-1 instead of launching another
    let again = phone::new_agent(&app, airband_core::engine::NewAgent { from: Some("src-1".into()), ..Default::default() }).await;
    match again.effect.as_deref() {
        Some(airband_core::radio::Effect::Launching(l)) => assert_eq!(l.agent.as_deref(), Some("b-1")),
        other => panic!("expected idempotent Launching(b-1), got {other:?} ({})", again.say),
    }

    // When b-1 checks in later with a tool-generated MADE_TITLE, it still takes "Agent Builder"
    {
        let mut inner = app.change();
        let mut agent = crate::adapters::agent_with("b-1", "test");
        agent.cwd = Some(cwd.clone());
        agent.meta.insert(airband_core::agent::MADE_TITLE.into(), serde_json::json!("checkout helper"));
        let cs = inner.check_in(&agent).unwrap();
        assert!(cs.text().to_ascii_lowercase().contains("agent builder"), "got {}", cs.text());
        let roster = inner.roster_entries(&crate::tower::held::Holding::default());
        let entry = roster.iter().find(|r| r.id.as_str() == "b-1").expect("b-1 on roster");
        assert_eq!(entry.builder_for.as_deref(), Some("src-1"));
    }

    // Once archived, Create agent no longer reuses the closed builder
    app.change().archive("b-1", true);
    let after = phone::new_agent(&app, airband_core::engine::NewAgent { from: Some("src-1".into()), ..Default::default() }).await;
    assert!(after.say.contains("not set up to start"), "archived builder should allow a fresh launch: {}", after.say);
}

/// Even if an Agent Builder writes `session = "keep"` instead of its own session id, allowing the new agent file
/// still adopts the open Agent Builder chat in that folder so the user can chat with the new agent right away.
#[tokio::test(flavor = "multi_thread")]
async fn allowing_a_keep_agent_adopts_the_open_builder_chat() {
    let (app, _) = tower("builder-keep-adopts", serde_json::json!({}));
    let callsign = agent(&app, "b-keep");
    let cwd = app.read().find("b-keep").and_then(|s| s.agent.cwd.clone()).unwrap();
    app.db(|store| drop(store.conn().execute("insert into builders (agent) values ('b-keep')", []))).await;
    write(&app, "agents/reels.md", &file("reels", "keep", &format!("folder = {cwd:?}\n"), "You make highlight reels.")).await;
    assert_card_in_chat(&app, "b-keep");
    answer_card(&app, permit::ALLOW, Some(true));
    until_state(&app, "reels", AgentState::Here).await;
    until(|| app.read().find("b-keep").map(|s| s.callsign.text()).filter(|c| c.ends_with("reels"))).await;
    assert_eq!(state_of(&app, "reels").await.agent.as_deref(), Some("b-keep"), "builder {callsign} became reels");
}

/// An older unbound `session = "keep"` charter approved before an Agent Builder starts must never hijack that
/// new Agent Builder chat, and a newly approved charter naming that builder's session id cleanly takes it over.
#[tokio::test(flavor = "multi_thread")]
async fn older_unbound_keep_charter_cannot_hijack_a_new_agent_builder() {
    let (app, _) = tower("builder-no-hijack", serde_json::json!({}));
    let _seed = agent(&app, "seed");
    let cwd = app.read().find("seed").and_then(|s| s.agent.cwd.clone()).unwrap();

    // Two earlier unbound `session = "keep"` charters approved before the builder existed.
    write(&app, "agents/dawn-harbor-art.md", &file("dawn harbor art", "keep", &format!("folder = {cwd:?}\n"), "Art work.")).await;
    answer_card(&app, permit::ALLOW, Some(true));
    until_state(&app, "dawn harbor art", AgentState::Here).await;

    write(&app, "agents/tamer-character.md", &file("tamer character", "keep", &format!("folder = {cwd:?}\n"), "Character work.")).await;
    answer_card(&app, permit::ALLOW, Some(true));
    until_state(&app, "tamer character", AgentState::Here).await;

    // A new Agent Builder opens later in the same folder.
    let _builder = agent(&app, "b-new");
    let later = (now_secs() + 60) as i64;
    app.db(move |store| drop(store.conn().execute("insert into builders (agent, created_at) values ('b-new', ?1)", [later]))).await;
    tick(&app).await;

    assert_eq!(state_of(&app, "dawn harbor art").await.agent, None, "older charter must not hijack new builder");
    assert_eq!(state_of(&app, "tamer character").await.agent, None, "second older charter must not hijack new builder");
    assert_eq!(app.read().defined_as.get("b-new"), None, "builder stays unattached");

    // When the builder writes the coordinator charter with its own session id and the user approves it,
    // the builder cleanly becomes the coordinator.
    write(&app, "agents/tamer-coordinator.md", &file("tamer coordinator", "b-new", &format!("folder = {cwd:?}\n"), "Coordinate work.")).await;
    answer_card(&app, permit::ALLOW, Some(true));
    until_state(&app, "tamer coordinator", AgentState::Here).await;
    until(|| app.read().find("b-new").map(|s| s.callsign.text()).filter(|c| c.ends_with("tamer coordinator"))).await;
    assert_eq!(state_of(&app, "tamer coordinator").await.agent.as_deref(), Some("b-new"));
    assert_eq!(app.read().defined_as.get("b-new").map(String::as_str), Some("tamer coordinator"));
}

/// Two newly approved `session = "keep"` charters in the same pass cannot both claim the same Agent Builder.
#[tokio::test(flavor = "multi_thread")]
async fn two_keep_charters_cannot_both_claim_the_same_agent_builder() {
    let (app, _) = tower("builder-single-claim", serde_json::json!({}));
    let _b = agent(&app, "b-one");
    let cwd = app.read().find("b-one").and_then(|s| s.agent.cwd.clone()).unwrap();
    app.db(|store| drop(store.conn().execute("insert into builders (agent, created_at) values ('b-one', 1)", []))).await;

    write(&app, "agents/alpha.md", &file("alpha", "keep", &format!("folder = {cwd:?}\n"), "Alpha work.")).await;
    write(&app, "agents/beta.md", &file("beta", "keep", &format!("folder = {cwd:?}\n"), "Beta work.")).await;
    // Approve both before the next settle runs.
    let now = now_secs() as i64;
    app.db(move |store| {
        let db = store.conn();
        let rows: Vec<(String, String)> = db.prepare("select path, body from memory where path like 'agents/%'").unwrap()
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))).unwrap().flatten().collect();
        for (path, body) in rows {
            let digest = memory::digest(&body);
            db.execute("insert or replace into allowed (path, digest, at, by, refused) values (?1, ?2, ?3, 'test', 0)", rusqlite::params![path, digest, now]).unwrap();
        }
    }).await;
    tick(&app).await;
    let alpha = state_of(&app, "alpha").await.agent;
    let beta = state_of(&app, "beta").await.agent;
    assert_eq!(alpha.as_deref(), Some("b-one"));
    assert_eq!(beta, None, "second charter must not also bind to the already-claimed builder");
}

/// His picture for an agent: a JPEG, kept in its folder in memory, listed by version, given back whole, and passed
/// to another computer byte for byte with the rest of memory. Anything else is refused, and none takes it away.
#[tokio::test(flavor = "multi_thread")]
async fn an_agents_picture_is_kept_in_memory_and_reaches_another_computer_byte_for_byte() {
    use airband_core::engine::SetAvatar;
    let (app, _) = tower("engine-avatar", serde_json::json!({}));
    write(&app, "agents/lead.md", &file("lead", "keep", "", "You watch research.")).await;
    answer_card(&app, permit::ALLOW, Some(true));
    until_state(&app, "lead", AgentState::Here).await;
    assert_eq!(state_of(&app, "lead").await.avatar, None, "no picture: its initials");

    let jpeg: Vec<u8> = [0xFF, 0xD8, 0xFF, 0xE0].into_iter().chain((0..2000u32).map(|i| (i * 7 % 251) as u8)).chain([0x00, 0xFF, 0xD9]).collect();
    let set = |jpeg: Option<Vec<u8>>| SetAvatar { id: None, name: "lead".into(), jpeg: jpeg.map(|j| airband_core::encode::base64(&j)) };
    assert!(phone::set_avatar(&app, set(Some(b"GIF89a not a jpeg".to_vec()))).await.is_err());
    assert!(phone::set_avatar(&app, set(Some(vec![0xFF; 300 * 1024]))).await.is_err(), "too big");
    phone::set_avatar(&app, set(Some(jpeg.clone()))).await.unwrap();
    let version = state_of(&app, "lead").await.avatar.expect("listed by version");
    let got = phone::avatar(&app, None, "lead").await.unwrap();
    assert_eq!((got.version.as_str(), airband_core::encode::unbase64(&got.jpeg).unwrap()), (version.as_str(), jpeg.clone()));

    // to another computer, as memory goes: the same bytes on its disk
    let docs = app.db(|store| memory::since(store, 0, "nobody", 100).0).await;
    let pic = docs.into_iter().map(|d| d.item).find(|d| d.path == "lead/avatar.jpg").expect("in the log");
    assert!(pic.body.is_empty() && pic.bytes.is_some());
    let (other, _) = tower("engine-avatar-b", serde_json::json!({}));
    let dir = other.engine.dir();
    assert!(other.db(move |store| memory::take(store, &dir, pic)).await);
    assert_eq!(std::fs::read(other.engine.dir().join("lead/avatar.jpg")).unwrap(), jpeg);

    // A transparent PNG replaces the JPEG in the same synced slot and has its own version.
    let png = airband_core::encode::unbase64("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNgYAAAAAMAASsJTYQAAAAASUVORK5CYII=").unwrap();
    phone::set_avatar(&app, set(Some(png.clone()))).await.unwrap();
    let got = phone::avatar(&app, None, "lead").await.unwrap();
    assert_ne!(got.version, version);
    assert_eq!(state_of(&app, "lead").await.avatar.as_deref(), Some(got.version.as_str()));
    assert_eq!(airband_core::encode::unbase64(&got.jpeg).unwrap(), png);
    let updated = app.db(|store| memory::since(store, 0, "nobody", 100).0).await;
    let pic = updated.into_iter().map(|d| d.item).find(|d| d.path == "lead/avatar.jpg").unwrap();
    let dir = other.engine.dir();
    assert!(other.db(move |store| memory::take(store, &dir, pic)).await);
    assert_eq!(std::fs::read(other.engine.dir().join("lead/avatar.jpg")).unwrap(), png);

    // and taken away
    phone::set_avatar(&app, set(None)).await.unwrap();
    assert_eq!(state_of(&app, "lead").await.avatar, None);
}

#[tokio::test(flavor = "multi_thread")]
async fn renaming_a_defined_agent_updates_its_file_avatar_workers_and_stays_allowed() {
    use airband_core::engine::SetAvatar;
    let (app, _) = tower("engine-rename", serde_json::json!({}));
    write(&app, "agents/lead.md", &file("lead", "keep", "", "You coordinate builds.")).await;
    answer_card(&app, permit::ALLOW, Some(true));
    until_state(&app, "lead", AgentState::Here).await;
    write(&app, "agents/worker.md", &file("worker", "keep", "reports_to = \"lead\"\n", "You build things.")).await;
    answer_card(&app, permit::ALLOW, Some(true));
    until_state(&app, "worker", AgentState::Here).await;

    let png = airband_core::encode::unbase64("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNgYAAAAAMAASsJTYQAAAAASUVORK5CYII=").unwrap();
    phone::set_avatar(&app, SetAvatar { id: None, name: "lead".into(), jpeg: Some(airband_core::encode::base64(&png)) }).await.unwrap();
    let before_state = state_of(&app, "lead").await;
    let lead_id = before_state.id.clone().expect("charter id before rename");
    let avatar_ver = before_state.avatar.expect("avatar before rename");

    // Duplicate name is refused.
    assert!(phone::rename(&app, "lead", "worker", "s1").await.is_err());

    // A retired name can still have notes, including a different copy of the same file.
    let dir = app.engine.dir();
    let lead_file = std::fs::read(dir.join("agents/lead.md")).unwrap();
    let worker_file = std::fs::read(dir.join("agents/worker.md")).unwrap();
    std::fs::create_dir_all(dir.join("previous")).unwrap();
    std::fs::write(dir.join("previous/note.md"), "previous").unwrap();
    std::fs::write(dir.join("lead/note.md"), "current").unwrap();
    assert!(phone::rename(&app, "lead", "previous", "s1").await.is_err());
    assert_eq!(std::fs::read_to_string(dir.join("lead/note.md")).unwrap(), "current");
    assert_eq!(std::fs::read_to_string(dir.join("previous/note.md")).unwrap(), "previous");
    assert_eq!(std::fs::read(dir.join("agents/lead.md")).unwrap(), lead_file);
    assert_eq!(std::fs::read(dir.join("agents/worker.md")).unwrap(), worker_file);

    // Valid rename updates name, keeps immutable id + avatar + allowance, and rewrites worker's reports_to.
    let renamed = phone::rename_by_id(&app, Some(&lead_id), "wrong-stale-name", "build captain", "s1").await.unwrap();
    assert_eq!(renamed, "build captain");
    assert_eq!(std::fs::read_to_string(dir.join("build captain/note.md")).unwrap(), "current");
    let now = state_of(&app, "build captain").await;
    assert_eq!(now.id.as_deref(), Some(lead_id.as_str()), "charter id is immutable across renames");
    assert_eq!(now.state, AgentState::Here, "renamed by user: no second approval card");
    assert_eq!(now.avatar.as_deref(), Some(avatar_ver.as_str()), "avatar moved with renamed agent");
    // Immutable id still resolves file, avatar, and pause even if caller passes the stale pre-rename name.
    let got_avatar = phone::avatar(&app, Some(&lead_id), "lead").await.unwrap();
    assert_eq!(airband_core::encode::unbase64(&got_avatar.jpeg).unwrap(), png);
    let got_file = phone::file(&app, Some(&lead_id), "lead").await.unwrap();
    assert_eq!(got_file.name, "build captain");
    assert!(got_file.file.contains(&format!("# airband-id: {lead_id}")));
    let worker_now = state_of(&app, "worker").await;
    assert_eq!(worker_now.state, AgentState::Here, "worker stayed allowed after lead rename");
    assert_eq!(worker_now.reports_to.as_deref(), Some("build captain"));
}

/// A file that holds what looks like a secret is never in memory: not copied, listed with why, and its agent told.
/// Memory backed up to git is memory as it is, as one repo, pushed on top of what the remote has: a commit only
/// when something changed, and never a secret, nor a file memory does not carry.
#[tokio::test(flavor = "multi_thread")]
async fn memory_is_backed_up_to_git_as_one_repo_and_never_with_a_secret() {
    let (app, _) = tower("engine-backup", serde_json::json!({}));
    let dir = app.engine.dir();
    std::fs::create_dir_all(dir.join("lead")).unwrap();
    std::fs::write(dir.join("lead/brief.md"), "Merchants answer within a week.\n").unwrap();
    // a key's shape, made here so no key-shaped text sits in the source
    std::fs::write(dir.join("lead/env-notes.md"), format!("STRIPE_KEY=sk_{}_51Habcdefghijklmnop0123456789\n", "live")).unwrap();
    std::fs::write(dir.join("lead/server.pem"), "-----BEGIN-----").unwrap();
    std::fs::write(dir.join("lead/avatar.jpg"), [0xFFu8, 0xD8, 0xFF, 0x00, 0x01]).unwrap();
    tick(&app).await;
    let listed = list(&app).await;
    let skipped: Vec<&str> = listed.skipped.iter().map(|s| s.path.as_str()).collect();
    assert_eq!(skipped, ["lead/env-notes.md"], "{:?}", listed.skipped);
    assert!(listed.skipped[0].why.contains("secret"));
    assert!(futures_now(app.db(|s| memory::get(s, "lead/env-notes.md"))).is_none());

    // a bare repo for a remote
    let remote = std::env::temp_dir().join(format!("airband-backup-remote-{}", config::random_hex(4)));
    let git = |args: &[&str], at: &std::path::Path| {
        #[expect(clippy::disallowed_methods, reason = "a test's own git")]
        let out = std::process::Command::new("git").args(args).current_dir(at).output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        String::from_utf8_lossy(&out.stdout).to_string()
    };
    std::fs::create_dir_all(&remote).unwrap();
    git(&["init", "-q", "--bare", "-b", "main"], &remote);
    let at = std::env::temp_dir().join(format!("airband-backup-{}", config::random_hex(4)));
    let url = remote.to_string_lossy().into_owned();
    let pushed = backup::push(&app, &at, &url).await.unwrap();
    assert_eq!(pushed, backup::Pushed { files: 2, new: true });
    let tree = git(&["ls-tree", "-r", "--name-only", "main"], &remote);
    assert_eq!(tree.lines().collect::<Vec<_>>(), ["lead/avatar.jpg", "lead/brief.md"]);
    // nothing new: no commit
    assert_eq!(backup::push(&app, &at, &url).await.unwrap(), backup::Pushed { files: 2, new: false });
    assert_eq!(git(&["rev-list", "--count", "main"], &remote).trim(), "1");
    // a change goes as the next commit, from a fresh folder too (another of his computers)
    std::fs::write(dir.join("lead/brief.md"), "Merchants answer within two weeks.\n").unwrap();
    tick(&app).await;
    let elsewhere = std::env::temp_dir().join(format!("airband-backup-{}", config::random_hex(4)));
    assert!(backup::push(&app, &elsewhere, &url).await.unwrap().new);
    assert_eq!(git(&["rev-list", "--count", "main"], &remote).trim(), "2");
    assert_eq!(git(&["show", "main:lead/brief.md"], &remote), "Merchants answer within two weeks.\n");
}

#[tokio::test(flavor = "multi_thread")]
async fn named_parent_and_worker_exchange_peer_messages_only_with_each_other() {
    use airband_core::peer::{Address, a2a::TaskState, local::{Send, Sender}};
    use crate::tower::state::Reporting;

    let (home, home_ways) = linked("family-home", "family-home", "family-away", "a");
    let (away, away_ways) = linked("family-away", "family-away", "family-home", "b");
    peers::outbound::in_process::link("family-home", &home);
    peers::outbound::in_process::link("family-away", &away);
    agent(&home, "boss-id");
    let outsider = agent(&home, "other");
    agent(&away, "worker-id");
    let local_outsider = agent(&away, "unrelated");
    for (tower, id, name) in [(&home, "boss-id", "manager"), (&away, "worker-id", "assistant")] {
        let mut inner = tower.change();
        inner.engine_names.insert(name.into(), id.into());
        inner.defined_as.insert(id.into(), name.into());
    }
    away.change().reporting.insert("worker-id".into(), Reporting { worker: "assistant".into(), lead: "manager".into() });
    for (tower, name, station, parent) in [(&home, "assistant", "family-away", Some("manager")), (&away, "manager", "family-home", None)] {
        let entry = serde_json::from_value(serde_json::json!({
            "name": name, "path": format!("agents/{name}.md"), "holder": station,
            "reports_to": parent, "computers": [station], "state": "elsewhere"
        })).unwrap();
        tower.engine.with(|k| k.listed.push(entry));
    }
    let ask = |from: &str, computer: &str, to: &str, text: &str| Send {
        from: Sender { agent: Some(from.into()), ..Default::default() }, to: Address { computer: computer.into(), agent: to.into() }, text: text.into(),
        start: false, send_now: false, start_as: None, thread: None, files: vec![], secret: false, reason: None,
    };
    let rejected = peers::send(&home, ask("other", "family-away", "assistant", "outside")).await;
    assert_eq!(rejected.state, TaskState::Rejected);
    let rejected = peers::send(&away, ask("worker-id", "family-home", &outsider, "outside")).await;
    assert_eq!(rejected.state, TaskState::Rejected);
    for (from, to) in [("unrelated", "assistant"), ("worker-id", local_outsider.as_str())] {
        let rejected = peers::send(&away, ask(from, "family-away", to, "outside")).await;
        assert_eq!(rejected.state, TaskState::Rejected);
    }
    let file = Send { files: vec!["secret.txt".into()], secret: true, reason: Some("look at this".into()), ..ask("other", "family-away", "assistant", "outside") };
    let rejected = peers::send(&home, file).await;
    assert!(matches!(rejected.note.refused, Some(airband_core::peer::Refused::NoSuchAgent { .. })));
    assert!(home.read().log.iter().all(|e| e.secret_send.is_none()));
    // A caller's label and a claimed parent name do not bind it to the parent's session.
    let claimed = airband_core::peer::Teammate {
        family: Some(airband_core::peer::Family { name: Some("manager".into()), ..Default::default() }),
        to_id: Some("worker-id".into()), computer: "family-home".into(), agent: "other".into(),
        callsign: "manager".into(), hop: 1, to: Some("assistant".into()), start: false, send_now: false, start_as: None,
    };
    use airband_core::peer::{self, a2a};
    use airband_core::radio::wire::Method;
    let message = a2a::Message { message_id: config::random_hex(12), context_id: None, task_id: None, role: a2a::Role::User, parts: vec![a2a::Part::text("outside")], metadata: None, extensions: Vec::new(), reference_task_ids: Vec::new() }.with(peer::TEAMMATE, &claimed);
    let request = a2a::Request::new("check", a2a::Call::SendMessage(Box::new(a2a::SendMessageRequest { message, metadata: None })));
    let (_, body) = peers::outbound::call(&home, &home.cfg().peers[0], Method::Post, "/v1/peer/a2a", serde_json::to_value(request).unwrap()).await.unwrap();
    let a2a::SendMessageResponse::Task(task) = serde_json::from_value::<a2a::Response>(body).unwrap().read().unwrap() else { panic!("expected a task") };
    assert_eq!(task.status.state, TaskState::Rejected);
    assert!(home.read().log.iter().chain(away.read().log.iter()).all(|e| e.full != "outside"));
    assert!(home_ways.0.lock().unwrap().is_empty() && away_ways.0.lock().unwrap().is_empty());

    let sent = peers::send(&home, ask("boss-id", "family-away", "assistant", "work")).await;
    assert_ne!(sent.state, TaskState::Rejected, "{sent:?}");
    until(|| away_ways.0.lock().unwrap().iter().find(|(id, _)| id == "worker-id").cloned()).await;
    let sent = peers::send(&away, ask("worker-id", "family-home", "manager", "update")).await;
    assert_ne!(sent.state, TaskState::Rejected, "{sent:?}");
    until(|| home_ways.0.lock().unwrap().iter().find(|(id, _)| id == "boss-id").cloned()).await;
    // The request was accepted while this agent reported to manager. Changing its
    // lead during the turn does not grant the old parent the reply or another delivery.
    away.change().reporting.get_mut("worker-id").unwrap().lead = "different".into();
    peers::turn_ended(&away, "worker-id", peers::TurnEnd::Said("private answer".into()));
    assert!(home.read().log.iter().chain(away.read().log.iter()).all(|e| e.full != "private answer"));
    // Conversely, an answer sent by a still-authorized responder can arrive after
    // the requester here has become someone else's worker.
    peers::turn_ended(&home, "boss-id", peers::TurnEnd::Said("late answer".into()));
    let view = peers::view(&away, &sent.id, 10).await.unwrap();
    assert_eq!(view.state, TaskState::Rejected);
    assert!(view.reply.is_none());
    assert!(away.read().log.iter().all(|e| e.full != "late answer"));
    assert!(away_ways.0.lock().unwrap().iter().all(|(_, text)| !text.contains("late answer")));
}

#[tokio::test(flavor = "multi_thread")]
async fn fresh_and_kept_sessions_keep_their_approved_role_without_a_live_lead() {
    for mode in ["fresh", "keep"] {
        let (app, _ways) = tower(&format!("owned-{mode}"), serde_json::json!({}));
        let path = "agents/worker.md";
        let charter = "You check the inbox.";
        let body = file("worker", mode, "reports_to = \"lead\"\n", charter);
        write(&app, path, &body).await;
        answer_card(&app, permit::ALLOW, Some(true));
        let listed = until_state(&app, "worker", AgentState::Here).await;
        let s = &listed.triggers[0].schedule;
        // Both a fresh launch and the first kept launch receive an id before their first words.
        let id = held::new_id();
        let (first, _) = ownership::prepare(&app, s, &id).await.unwrap().unwrap();
        assert_eq!(first.trim(), charter);
        assert_eq!(app.read().defined_as.get(&id).map(String::as_str), Some("worker"));
        assert_eq!(app.read().reporting[&id].lead, "lead");
        // An edit on the card cannot grant this session its proposed owner's role or its new prompt.
        write(&app, path, &file("pretender", mode, "", "Pending prompt")).await;
        let pending = state_of(&app, "worker").await;
        assert_eq!(pending.reports_to.as_deref(), Some("lead"));
        assert_eq!(ownership::prepare(&app, s, &id).await.unwrap().unwrap().0.trim(), charter);
        write(&app, path, &file("worker", mode, "reports_to = \"lead\"\npaused = true\n", charter)).await;
        answer_card(&app, permit::ALLOW, Some(true));
        until_state(&app, "worker", AgentState::Paused).await;
        assert_eq!(app.read().reporting[&id].lead, "lead");
        assert!(ownership::prepare(&app, s, &id).await.is_err(), "an old trigger cannot dispatch to a paused worker");
        let restored = app.db(|store| {
            let mut inner = Inner::default();
            ownership::restore(store, &mut inner).unwrap();
            (inner.reporting, inner.defined_as)
        }).await;
        assert_eq!(restored.0[&id].lead, "lead");
        assert_eq!(restored.1[&id], "worker");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn older_bound_sessions_and_runs_of_approved_triggers_recover_the_worker_role() {
    let (app, _ways) = tower("owned-before", serde_json::json!({}));
    write(&app, "agents/worker.md", &file("worker", "keep", "reports_to = \"lead\"\n", "Check the inbox.")).await;
    answer_card(&app, permit::ALLOW, Some(true));
    let approved = until_state(&app, "worker", AgentState::Here).await;
    let schedule = approved.triggers[0].schedule.clone();
    agents::bind(&app, "worker", "old-kept").await;
    let recovered = app.db(move |store| {
        let first = schedule.allowed_at.unwrap() - 10;
        store.conn().execute("insert into allowed(path,digest,at,by,refused) values ('agents/worker.md','older',?1,'here',0)", [first]).unwrap();
        for (id, trigger, at, doc) in [
            ("r0", schedule.id.as_str(), first, r#"{"agent":"before-charter-edit"}"#),
            ("r1", schedule.id.as_str(), schedule.allowed_at.unwrap(), r#"{"agent":"old-fresh"}"#),
            ("r2", "another-trigger", schedule.allowed_at.unwrap(), r#"{"agent":"unrelated"}"#),
            ("r3", schedule.id.as_str(), 0, r#"{"agent":"before-approval"}"#),
            ("r4", schedule.id.as_str(), schedule.allowed_at.unwrap(), "unreadable"),
        ] {
            store.conn().execute("insert into runs(id,schedule,at,doc) values(?1,?2,?3,?4)", rusqlite::params![id,trigger,at,doc]).unwrap();
        }
        let mut inner = Inner::default();
        ownership::restore(store, &mut inner).unwrap();
        inner.reporting
    }).await;
    assert_eq!(recovered.len(), 3);
    assert_eq!(recovered["before-charter-edit"].lead, "lead");
    assert_eq!(recovered["old-fresh"].lead, "lead");
    assert_eq!(recovered["old-kept"].lead, "lead");
}

#[tokio::test(flavor = "multi_thread")]
async fn another_definition_does_not_take_a_workers_live_session() {
    let (app, _ways) = tower("owned-conflict", serde_json::json!({}));
    let existing = agent(&app, "w1");
    write(&app, "agents/worker.md", &file("worker", &existing, "reports_to = \"lead\"\n", "You research.")).await;
    answer_card(&app, permit::ALLOW, Some(true));
    until_state(&app, "worker", AgentState::Here).await;
    write(&app, "agents/other.md", &file("other", &existing, "", "Another definition.")).await;
    answer_card(&app, permit::ALLOW, Some(true));
    let other = until_state(&app, "other", AgentState::Broken).await;
    assert!(other.why.unwrap().contains("belongs to another"));
    assert_eq!(app.read().defined_as["w1"], "worker");
    assert_eq!(app.read().reporting["w1"].lead, "lead");
}

/// An agent's folder that is no team and no folder here (a name only another computer knows, or a path of
/// another system) is looked up without the state being held twice, which stopped the whole tower.
#[test]
fn an_agents_folder_unknown_here_never_stops_the_tower() {
    let (app, _) = tower("unknown-folder", serde_json::json!({}));
    let elsewhere = if cfg!(windows) { "/Users/someone/work/shop" } else { r"C:\Users\someone\work\shop" };
    let (done, answered) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let named = ["shop", elsewhere].map(|folder| agents::team_for_folder(&app, Some(folder)));
        let _ = done.send(named);
    });
    let named = answered.recv_timeout(std::time::Duration::from_secs(20)).expect("the state was held twice");
    assert_eq!(named, [Some("shop".to_string()), Some("shop".to_string())]);
}
