//! Triggers' times, and questions from the card to the agent that asked. Agents in memory, from his card to the
//! end of a run, are tried in `engine/tests.rs`.
use super::*;
use crate::tower::edges::deliver::FakeWays;
use crate::tower::http::tests::app_on;
use airband_core::peer::local::Sender;
use airband_core::schedule::{Ask, Asked, Cron};

fn tower(name: &str) -> (Arc<App>, Arc<FakeWays>) {
    let ways = Arc::new(FakeWays::default());
    let app = app_on(name, serde_json::json!({}), Arc::new(edges::procs::SystemProcs), Some(ways.clone()));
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

/// His answer to the newest card: its line, answered as the radio does.
fn answer_card(app: &Arc<App>, words: &str, verdict: Option<bool>) {
    let entry = app.read().log.iter().rev().find(|e| e.permit.is_some()).map(|e| e.id.clone()).expect("a card");
    permit::answer(app, words, &config::random_hex(6), Some(&entry), verdict, false, &[], None).expect("taken as his answer");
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
    let s = Schedule { id: "s".into(), name: "n".into(), when: When::Every { minutes: 10 }, prompt: String::new(), prompt_file: None, gate: None, agent: None, callsign: String::new(), harness: String::new(), cwd: String::new(), fresh: false, within_minutes: 60, state: ScheduleState::On, made_by: String::new(), asker: None, made_at: 100, allowed_at: Some(200), last_run: Some(1000), last_ended: Some(1500), agent_file: None, settings: Default::default(), deny: Vec::new() };
    assert_eq!(next_time(&s, false, 2000), Some(2100));
    assert_eq!(next_time(&s, true, 2000), None);
    let cron = Schedule { when: When::Cron { cron: "* * * * *".into() }, within_minutes: 2, ..s.clone() };
    assert_eq!(next_time(&cron, true, 1200), None);
    assert_eq!(next_time(&cron, false, 1500), Some(1380));
    let ran = Schedule { last_run: Some(1500), ..cron };
    assert_eq!(next_time(&ran, false, 1500), Some(1560));
    let once = Schedule { when: When::Once { at: 5000 }, last_run: None, ..s.clone() };
    assert_eq!(next_time(&once, false, 0), Some(5000));
    assert_eq!(next_time(&Schedule { last_run: Some(5000), ..once }, false, 0), None);
}

#[test]
fn an_event_trigger_runs_only_when_its_events_have_come_and_its_last_run_has_ended() {
    let s = Schedule { id: "t".into(), name: "n".into(), when: When::On { topic: "shop.*".into() }, prompt: String::new(), prompt_file: None, gate: None, agent: None, callsign: "lead".into(), harness: String::new(), cwd: String::new(), fresh: false, within_minutes: 60, state: ScheduleState::On, made_by: String::new(), asker: None, made_at: 0, allowed_at: Some(0), last_run: None, last_ended: None, agent_file: Some("agents/lead.md".into()), settings: Default::default(), deny: Vec::new() };
    let mut k = Kept::default();
    k.schedules.insert("t".into(), s);
    assert_eq!(k.next_of("t", 50), None);
    k.next.clear();
    k.pending.insert("t".into(), (vec![Event { id: "e".into(), topic: "shop.new".into(), text: String::new(), from: "mini".into(), author: None, at: 40 }], 0));
    assert_eq!(k.next_of("t", 50), Some(50));
    k.next.clear();
    k.open.insert("r".into(), Run { id: "r".into(), schedule: "t".into(), at: 45, state: RunState::Running, ended: None, agent: None, said: None, why: None });
    assert_eq!(k.next_of("t", 50), None, "not while its last run is open");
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
    let reply = app.read().log.iter().rev().find(|e| e.his).cloned().unwrap();
    assert_eq!(reply.to_agents, ["a6"], "the answer must stay in the asking agent's chat");
    let told = until(|| ways.0.lock().unwrap().first().cloned()).await;
    assert_eq!(told.0, "a6");
    assert!(told.1.contains(&q.id) && told.1.contains("The user answered: Send"), "{}", told.1);
    let kept = asked(&app, &q.id).await.unwrap();
    assert_eq!((kept.state, kept.answer.as_deref()), (Asked::Answered, Some("Send")));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_question_it_asked_is_its_one_open_card_and_its_turn_saying_it_waits_is_not_a_second() {
    let (app, _ways) = tower("sched-ask-one-card");
    agent(&app, "a7");
    let q = ask(&app, Ask { from: Sender { agent: Some("a7".into()), ..Sender::default() }, question: "Tick the captchas, then tell me.".into(), detail: None, options: vec!["All ticked".into(), "Failed again".into()], hours: None }).await;
    assert_eq!(q.state, Asked::Waiting);
    let card = app.read().log.iter().rev().find(|e| e.permit.is_some()).cloned().unwrap();
    assert_eq!(card.agent.as_deref(), Some("a7"), "the card is the agent's own");
    // its turn ends saying it waits on him
    let turn = {
        let mut inner = app.change();
        let s = inner.find("a7").unwrap().clone();
        let e = Entry::said(config::random_hex(8), &s, Some(Kind::NeedsYou), "Waiting on you: tick the captchas.".into());
        let id = e.id.clone();
        inner.record(e);
        id
    };
    let open = app.read().open_ids();
    assert!(open.contains(&card.id) && !open.contains(&turn), "{open:?}");
    // once he has answered, what it says after needs him again as usual
    answer_card(&app, "All ticked", None);
    until(|| app.read().permits.values().all(|p| p.decided.is_some()).then_some(())).await;
    let next = {
        let mut inner = app.change();
        let s = inner.find("a7").unwrap().clone();
        let e = Entry::said(config::random_hex(8), &s, Some(Kind::NeedsYou), "Waiting on you: one form failed.".into());
        let id = e.id.clone();
        inner.record(e);
        id
    };
    assert!(app.read().open_ids().contains(&next));
}

#[cfg(unix)]
#[tokio::test]
async fn a_check_that_runs_out_of_time_is_stopped_with_what_it_started() {
    let cwd = std::env::temp_dir().join(format!("airband-gate-group-{}", config::random_hex(4)));
    std::fs::create_dir_all(&cwd).unwrap();
    // a check whose shell waits on a child of its own, as one hung on a script it called would
    let gate = airband_core::schedule::Gate { command: "sleep 60 & echo $! > child; wait".into(), within_seconds: 1 };
    let gated = fire::gate(&gate, &cwd.to_string_lossy()).await;
    assert!(matches!(gated, fire::Gated::Failed(ref why) if why.contains("had not finished")));
    let child: i32 = std::fs::read_to_string(cwd.join("child")).unwrap().trim().parse().unwrap();
    // the child it started is gone too (reaped by init once killed)
    let gone = until(|| {
        // SAFETY: signal 0 only asks whether the process is there
        (unsafe { libc::kill(child, 0) } != 0).then_some(())
    });
    tokio::time::timeout(Duration::from_secs(10), gone).await.expect("the check's child was left running");
}

#[test]
fn a_worker_is_told_its_lead_keeps_memory_and_a_lead_how_to_keep_its_own() {
    let s = Schedule { id: "t".into(), name: "inbox".into(), when: When::Every { minutes: 60 }, prompt: String::new(), prompt_file: None, gate: None, agent: None, callsign: "inbox".into(), harness: String::new(), cwd: String::new(), fresh: false, within_minutes: 60, state: ScheduleState::On, made_by: String::new(), asker: None, made_at: 0, allowed_at: Some(0), last_run: None, last_ended: None, agent_file: Some("agents/inbox.md".into()), settings: Default::default(), deny: Vec::new() };
    let worker = fire::words(&s, "r", Some("You answer the inbox."), &[], 0, None, ("/m", Some("lead")));
    assert!(worker.contains("don't write it") && worker.contains("lead decides what is kept") && !worker.contains("(inbox/)"), "{worker}");
    let lead = fire::words(&s, "r", Some("You answer the inbox."), &[], 0, None, ("/m", None));
    assert!(lead.contains("(inbox/)") && lead.contains("a short brief"), "{lead}");
}
