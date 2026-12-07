//! Schedules from his card to the end of a run, and questions from the card to the agent that asked.
use super::*;
use crate::tower::edges::deliver::FakeWays;
use crate::tower::http::tests::app_on;
use airband_core::peer::local::Sender;
use airband_core::schedule::{Ask, Asked, Cron, Gate, Made, MakeSchedule};

fn tower(name: &str) -> (Arc<App>, Arc<FakeWays>) {
    let ways = Arc::new(FakeWays::default());
    let app = app_on(name, serde_json::json!({ "schedules_on": true }), Arc::new(edges::procs::SystemProcs), Some(ways.clone()));
    (app, ways)
}

/// An agent here, between turns, in a folder of its own.
fn agent(app: &App, id: &str) -> String {
    let cwd = std::env::temp_dir().join(format!("airband-sched-{id}-{}", config::random_hex(4)));
    std::fs::create_dir_all(&cwd).unwrap();
    let cwd = cwd.to_string_lossy().to_string();
    let mut inner = app.change();
    inner.check_in(&airband_core::agent::Agent { cwd: Some(cwd.clone()), deliver: Some(Deliver::Command { argv: vec!["true".into()] }), ..crate::adapters::agent_with(id, "test") }).unwrap();
    inner.session(id).unwrap().waiting = true;
    cwd
}

fn asking(id: &str, gate: Option<&str>) -> MakeSchedule {
    MakeSchedule { from: Sender { agent: Some(id.into()), ..Sender::default() }, name: "Inbox check".into(), when: When::Cron { cron: "7,37 7-22 * * *".into() }, prompt: "Look at the inbox.".into(), prompt_file: None, gate: gate.map(|g| Gate { command: g.into(), within_seconds: 20 }), fresh: false, within_minutes: None }
}

/// His answer to the newest card: its line, answered as the radio does.
fn answer_card(app: &Arc<App>, words: &str, verdict: Option<bool>) {
    let entry = app.read().log.iter().rev().find(|e| e.permit.is_some()).map(|e| e.id.clone()).expect("a card");
    permit::answer(app, words, &config::random_hex(6), Some(&entry), verdict, &[], None).expect("taken as his answer");
}

async fn until<T>(mut look: impl FnMut() -> Option<T>) -> T {
    for _ in 0..300 {
        if let Some(t) = look() {
            return t;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("it did not happen in time");
}

/// Made, allowed on his card, and on: before then nothing runs.
async fn allowed(app: &Arc<App>, id: &str, gate: Option<&str>) -> Schedule {
    let Made::Asking { schedule } = make(app, asking(id, gate)).await else { panic!("refused") };
    assert_eq!(schedule.state, ScheduleState::Asking);
    let card = app.read().log.iter().rev().find(|e| e.permit.is_some()).cloned().unwrap();
    assert_eq!(card.kind, Some(Kind::NeedsYou));
    assert!(card.full.contains("7,37 7-22 * * *") && card.full.contains("Look at the inbox.") && gate.is_none_or(|g| card.full.contains(g)), "the card shows all of it: {}", card.full);
    answer_card(app, permit::ALLOW, Some(true));
    let sid = schedule.id.clone();
    until(|| app.schedules.with(|k| k.schedules.get(&sid).filter(|s| s.state == ScheduleState::On).cloned())).await
}

#[test]
fn a_cron_runs_next_at_its_next_matching_minute_in_local_time() {
    let utc = jiff::tz::TimeZone::UTC;
    // 2026-12-07 06:59:30 UTC, a Monday
    let at = 1_796_626_770;
    let cron = Cron::parse("7,37 7-22 * * *").unwrap();
    assert_eq!(next_minute(&cron, at, &utc), Some(1_796_626_770 - 1_796_626_770 % 3600 + 3600 + 7 * 60));
    // weekdays at 9, from a Saturday morning: the Monday
    let sat = 1_796_461_200; // 2026-12-05 09:00 UTC
    let weekdays = Cron::parse("0 9 * * 1-5").unwrap();
    assert_eq!(next_minute(&weekdays, sat, &utc), Some(sat + 2 * 86_400));
    let never = Cron::parse("0 0 31 2 *").unwrap();
    assert_eq!(next_minute(&never, sat, &utc), None);
}

#[test]
fn every_counts_from_the_end_of_the_last_run_and_waits_while_one_is_open() {
    let s = Schedule { id: "s".into(), name: "n".into(), when: When::Every { minutes: 10 }, prompt: String::new(), prompt_file: None, gate: None, agent: None, callsign: String::new(), harness: String::new(), cwd: String::new(), fresh: false, within_minutes: 60, state: ScheduleState::On, made_by: String::new(), asker: None, made_at: 100, allowed_at: Some(200), last_run: Some(1000), last_ended: Some(1500) };
    assert_eq!(next_time(&s, false, 2000), Some(2100));
    assert_eq!(next_time(&s, true, 2000), None);
    let once = Schedule { when: When::Once { at: 5000 }, last_run: None, ..s.clone() };
    assert_eq!(next_time(&once, false, 0), Some(5000));
    assert_eq!(next_time(&Schedule { last_run: Some(5000), ..once }, false, 0), None);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_schedule_he_allowed_runs_in_its_agent_and_its_run_ends_with_the_turn() {
    let (app, ways) = tower("sched-run");
    agent(&app, "a1");
    let s = allowed(&app, "a1", None).await;
    assert!(ways.0.lock().unwrap().is_empty(), "nothing runs when he allows it");
    act(&app, &s.id, Act::Run, None).await.unwrap();
    let words = until(|| ways.0.lock().unwrap().first().cloned()).await;
    assert_eq!(words.0, "a1");
    assert!(words.1.starts_with("[airband: scheduled run of \"Inbox check\"") && words.1.contains("Look at the inbox."), "{}", words.1);
    until(|| app.schedules.with(|k| k.open.values().find(|r| r.state == RunState::Running).cloned())).await;
    turn_ended(&app, "a1", Some("Two new replies; drafts are ready."), None);
    let listed = until(|| {
        let l = futures_now(list(&app));
        l.schedules.first().filter(|l| l.runs.first().is_some_and(|r| r.state == RunState::Done)).cloned()
    })
    .await;
    assert_eq!(listed.runs[0].said.as_deref(), Some("Two new replies; drafts are ready."));
    assert!(listed.next.is_some(), "it runs again at its next time");
}

/// What a list says now, from a test's own thread.
fn futures_now<T>(f: impl std::future::Future<Output = T>) -> T {
    tokio::task::block_in_place(|| tokio::runtime::Handle::current().block_on(f))
}

#[tokio::test(flavor = "multi_thread")]
async fn a_gate_that_finds_nothing_wakes_nobody_and_one_that_fails_tells_him() {
    let (app, ways) = tower("sched-gate");
    agent(&app, "a2");
    let quiet = allowed(&app, "a2", Some("exit 1")).await;
    act(&app, &quiet.id, Act::Run, None).await.unwrap();
    let run = until(|| futures_now(list(&app)).schedules.into_iter().find(|l| l.schedule.id == quiet.id).and_then(|l| l.runs.first().cloned()).filter(|r| r.state.ended())).await;
    assert_eq!(run.state, RunState::Quiet);
    assert!(ways.0.lock().unwrap().is_empty());

    // the gate runs in the system's shell: cmd on Windows, where `;` does not end a command and `&` does
    let mut wake = asking("a2", Some(if cfg!(windows) { "echo three new& exit 0" } else { "echo three new; exit 0" }));
    wake.name = "Wakes".into();
    let Made::Asking { schedule } = make(&app, wake).await else { panic!() };
    answer_card(&app, permit::ALLOW, Some(true));
    until(|| app.schedules.with(|k| k.schedules.get(&schedule.id).filter(|s| s.state == ScheduleState::On).cloned())).await;
    act(&app, &schedule.id, Act::Run, None).await.unwrap();
    let words = until(|| ways.0.lock().unwrap().first().cloned()).await;
    assert!(words.1.contains("What its check printed:\nthree new"), "{}", words.1);

    let mut broken = asking("a2", Some(if cfg!(windows) { "echo nope>&2& exit 3" } else { "echo nope >&2; exit 3" }));
    broken.name = "Broken".into();
    let Made::Asking { schedule } = make(&app, broken).await else { panic!() };
    answer_card(&app, permit::ALLOW, Some(true));
    until(|| app.schedules.with(|k| k.schedules.get(&schedule.id).filter(|s| s.state == ScheduleState::On).cloned())).await;
    act(&app, &schedule.id, Act::Run, None).await.unwrap();
    let said = until(|| app.read().log.iter().rev().find(|e| e.kind == Some(Kind::Report) && e.full.contains("\"Broken\" failed")).map(|e| e.full.clone())).await;
    assert!(said.contains("exited with 3: nope"), "{said}");
}

#[tokio::test(flavor = "multi_thread")]
async fn one_he_refused_never_runs_and_another_agent_cannot_change_it() {
    let (app, _) = tower("sched-refused");
    agent(&app, "a3");
    agent(&app, "a4");
    let Made::Asking { schedule } = make(&app, asking("a3", None)).await else { panic!() };
    answer_card(&app, permit::DENY, Some(false));
    until(|| app.schedules.with(|k| k.schedules.get(&schedule.id).filter(|s| s.state == ScheduleState::Refused).cloned())).await;
    assert!(act(&app, &schedule.id, Act::Run, None).await.is_err());
    let other = Sender { agent: Some("a4".into()), ..Sender::default() };
    assert!(act(&app, &schedule.id, Act::Remove, Some(&other)).await.unwrap_err().contains("only the schedules it made"));
    let own = Sender { agent: Some("a3".into()), ..Sender::default() };
    act(&app, &schedule.id, Act::Remove, Some(&own)).await.unwrap();
    assert!(futures_now(list(&app)).schedules.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn off_here_nothing_is_made() {
    let ways = Arc::new(FakeWays::default());
    let app = app_on("sched-off", serde_json::json!({}), Arc::new(edges::procs::SystemProcs), Some(ways));
    agent(&app, "a5");
    assert!(matches!(make(&app, asking("a5", None)).await, Made::Refused { .. }));
}

#[tokio::test(flavor = "multi_thread")]
async fn his_answer_to_a_question_goes_back_to_the_agent_that_asked_and_is_kept() {
    let (app, ways) = tower("sched-ask");
    agent(&app, "a6");
    let q = ask(&app, Ask { from: Sender { agent: Some("a6".into()), ..Sender::default() }, question: "Send this reply to the merchant?".into(), detail: Some("Hi, the copy of your store is down.".into()), options: vec!["Send".into(), "Hold".into()], hours: None }).await;
    assert_eq!(q.state, Asked::Waiting);
    let card = app.read().log.iter().rev().find(|e| e.permit.is_some()).cloned().unwrap();
    assert_eq!(card.options, ["Send", "Hold"]);
    assert!(card.full.contains("Hi, the copy of your store is down."));
    answer_card(&app, "Send", None);
    let told = until(|| ways.0.lock().unwrap().first().cloned()).await;
    assert_eq!(told.0, "a6");
    assert!(told.1.contains(&q.id) && told.1.contains("The user answered: Send"), "{}", told.1);
    let kept = asked(&app, &q.id).await.unwrap();
    assert_eq!((kept.state, kept.answer.as_deref()), (Asked::Answered, Some("Send")));
}
