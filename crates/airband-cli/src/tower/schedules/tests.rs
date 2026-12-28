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

pub(in crate::tower) fn scheduled_turn(app: &App, trigger: &str, owner: &str, previous: &str) {
    let schedule = Schedule {
        id: trigger.into(), name: "inbox".into(), when: When::Cron { cron: "*/30 * * * *".into() },
        prompt: String::new(), prompt_file: None, gate: None, agent: Some(owner.into()),
        callsign: "inbox".into(), harness: "test".into(), cwd: String::new(), fresh: false,
        within_minutes: 60, state: ScheduleState::On, made_by: String::new(), asker: None,
        made_at: 0, allowed_at: Some(0), last_run: Some(now_secs()), last_ended: None,
        agent_file: Some("agents/inbox.md".into()), settings: Default::default(), deny: Vec::new(),
    };
    app.schedules.with(|k| {
        k.schedules.insert(trigger.into(), schedule);
        k.next.insert(trigger.into(), None);
        k.open.insert(trigger.into(), Run { id: trigger.into(), schedule: trigger.into(), at: now_secs(),
            state: RunState::Running, ended: None, agent: Some(previous.into()), said: None, why: None });
    });
}

#[tokio::test]
async fn a_late_running_write_cannot_reopen_a_stopped_turn() {
    let (app, _) = tower("stopped-before-written");
    scheduled_turn(&app, "cron", "agent", "agent");
    let running = app.schedules.with(|k| k.open["cron"].clone());
    let stopped = Run { state: RunState::Skipped, ended: Some(now_secs()), why: Some("interrupted".into()), ..running.clone() };
    kept::put_run(&app.store, &stopped);
    kept::put_run(&app.store, &running);
    let saved = kept::runs(&app.store, "cron", 2);
    assert_eq!(saved.len(), 1);
    assert_eq!(saved[0].state, RunState::Skipped);
    assert_eq!(saved[0].why.as_deref(), Some("interrupted"));
}

#[tokio::test]
async fn only_a_waiting_trigger_for_this_same_chat_gets_a_chance_before_peer_mail() {
    let (app, _) = tower("schedule-peer-order");
    scheduled_turn(&app, "cron", "agent", "agent");
    assert_eq!(peer_grace(&app, "agent"), None);
    app.schedules.with(|k| {
        let run = k.open.get_mut("cron").unwrap();
        run.state = RunState::Waiting;
        run.at = now_secs() - 60;
    });
    assert_eq!(peer_grace(&app, "agent"), Some(fire::BUSY_LOOK * 2));
    assert_eq!(peer_grace(&app, "other"), None);
    app.schedules.with(|k| k.schedules.get_mut("cron").unwrap().agent = Some("new".into()));
    assert_eq!(peer_grace(&app, "agent"), None);
    assert_eq!(peer_grace(&app, "new"), None);
}

#[tokio::test]
async fn a_confirmed_handoff_releases_the_old_cron_without_moving_or_replaying_its_prompt() {
    let (app, ways) = tower("schedule-after-handoff");
    let old = config::random_hex(16);
    scheduled_turn(&app, "cron", "next", &old);
    reconcile_runs(&app).await;
    assert!(app.schedules.with(|k| k.open.contains_key("cron")));
    agent(&app, "next");
    scheduled_turn(&app, "live", "next", "next");
    scheduled_turn(&app, "queued", "next", &old);
    app.schedules.with(|k| k.open.get_mut("queued").unwrap().state = RunState::Waiting);
    reconcile_runs(&app).await;
    reconcile_runs(&app).await;
    app.schedules.with(|k| {
        assert!(!k.open.contains_key("cron") && !k.next.contains_key("cron"));
        assert_eq!(k.schedules["cron"].agent.as_deref(), Some("next"));
        assert!(k.open.contains_key("live") && k.open.contains_key("queued"));
    });
    assert!(crate::lock::held(&ways.0).is_empty());
}

#[tokio::test]
async fn scheduled_silence_requires_two_observations_of_the_same_unprotected_turn() {
    let (app, _) = tower("scheduled-quiet");
    let cwd = agent(&app, "owned");
    let mut inner = app.change();
    inner.held.push(held::Kept { id: "owned".into(), cwd, ..Default::default() });
    let s = inner.session("owned").unwrap();
    s.agent.deliver = Some(Deliver::Held);
    s.holder_pid = Some(42);
    s.waiting = false;
    s.scheduled = Some(Watch::new("cron", "run", 100));
    let check = |i: &mut Inner, at| watch::observe(i, "owned", "run", at);
    assert_eq!(check(&mut inner, 3_600_099), None);
    assert_eq!(check(&mut inner, 3_600_100), None);
    inner.session("owned").unwrap().calling = true;
    assert_eq!(check(&mut inner, 3_660_100), None);
    inner.session("owned").unwrap().calling = false;
    assert_eq!(check(&mut inner, 3_660_101), None);
    assert_eq!(check(&mut inner, 3_720_101), Some((42, 100)));
    inner.session("owned").unwrap().holder_pid = Some(43);
    assert_eq!(check(&mut inner, 3_720_102), None);
    inner.session("owned").unwrap().helpers = 1;
    assert_eq!(check(&mut inner, 3_780_102), None);
    inner.session("owned").unwrap().helpers = 0;
    inner.session("owned").unwrap().active_at = 3_780_103;
    assert_eq!(check(&mut inner, 3_780_103), None);
    assert_eq!(check(&mut inner, 7_380_103), None);
    inner.session("owned").unwrap().interrupting = true;
    assert_eq!(check(&mut inner, 7_440_103), None);
    inner.session("owned").unwrap().interrupting = false;
    assert_eq!(check(&mut inner, 7_440_104), None);
    assert_eq!(check(&mut inner, 7_500_104), Some((43, 3_780_103)));
    inner.session("owned").unwrap().scheduled.as_mut().unwrap().run = "another".into();
    assert_eq!(check(&mut inner, 7_560_104), None);
}

#[tokio::test]
#[cfg(windows)]
async fn a_stalled_scheduled_turn_ends_only_its_own_holder_and_waits_for_exit() {
    use std::io::{BufRead, Write};
    let (app, ways) = tower("schedule-confirm-end");
    let id = config::random_hex(16);
    let cwd = agent(&app, &id);
    scheduled_turn(&app, "cron", &id, &id);
    {
        let mut inner = app.change();
        inner.held.push(held::Kept { id: id.clone(), cwd, ..Default::default() });
        let s = inner.session(&id).unwrap();
        s.agent.deliver = Some(Deliver::Held);
        s.holder_pid = Some(std::process::id());
        s.waiting = false;
        s.scheduled = Some(Watch::new("cron", "cron", now_ms() - 4_000_000));
        assert!(watch::observe(&mut inner, &id, "cron", now_ms() - 70_000).is_none());
    }
    let socket = edges::holder::socket(&id);
    let mut listener = crate::win::PipeListener::open(socket.to_str().unwrap()).unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut pipe = listener.accept().unwrap();
        let mut line = String::new();
        std::io::BufReader::new(&mut pipe).read_line(&mut line).unwrap();
        writeln!(pipe, r#"{{"answer":"taken"}}"#).unwrap();
        tx.send(line).unwrap();
    });
    watch::supervise(&app).await;
    assert_eq!(rx.recv_timeout(Duration::from_secs(5)).unwrap().trim(), crate::hold::Tell::End.line());
    watch::supervise(&app).await;
    assert!(app.schedules.with(|k| k.open.contains_key("cron")));
    assert!(!app.read().free_for_turn(&id));
    assert!(crate::lock::held(&ways.0).is_empty());
}

#[tokio::test]
async fn a_crash_before_the_first_hook_after_timeout_only_prompts_on_the_next_round() {
    let (app, ways) = tower("scheduled-holder-without-hook");
    let id = config::random_hex(16);
    let cwd = agent(&app, &id);
    scheduled_turn(&app, "cron", &id, &id);
    let (schedule, mut run) = app.schedules.with(|k| (k.schedules["cron"].clone(), k.open.remove("cron").unwrap()));
    {
        let mut inner = app.change();
        inner.held.push(held::Kept { id: id.clone(), cwd, ..Default::default() });
        let s = inner.session(&id).unwrap();
        s.agent.deliver = Some(Deliver::Held);
        s.holder_pid = Some(4_000_001);
        s.scheduled = Some(Watch::new("cron", "cron", 1));
        s.waiting = false;
        assert!(s.agent.pid.is_none());
    }
    held::check_holders(&app).await;
    assert!(app.read().find(&id).unwrap().holder_missing);
    watch::supervise(&app).await;
    assert!(app.read().free_for_turn(&id));
    assert!(app.read().find(&id).unwrap().scheduled_recovery);
    assert!(crate::lock::held(&ways.0).is_empty());
    run.id = "new-round".into();
    fire::to_its_agent(&app, &schedule, &mut run, "new task").await.unwrap();
    assert!(!app.read().find(&id).unwrap().scheduled_recovery);
    let sent = crate::lock::held(&ways.0);
    assert_eq!(sent.len(), 1);
    assert!(sent[0].1.contains("Check local chat history"));
    assert!(sent[0].1.ends_with("new task"));
}

#[tokio::test]
async fn a_dead_scheduled_holder_frees_one_new_turn_only_after_the_stop_and_call_are_clear() {
    let (app, ways) = tower("schedule-after-crash");
    let id = config::random_hex(16);
    let cwd = agent(&app, &id);
    scheduled_turn(&app, "first", &id, &id);
    scheduled_turn(&app, "second", &id, &id);
    {
        let mut inner = app.change();
        inner.held.push(held::Kept { id: id.clone(), cwd, ..Default::default() });
        let s = inner.session(&id).unwrap();
        s.agent.deliver = Some(Deliver::Held);
        s.agent.pid = Some(std::process::id());
        s.waiting = false;
        s.holder_missing = true;
    }
    reconcile_runs(&app).await;
    assert_eq!(app.schedules.with(|k| k.open.len()), 2);
    {
        let mut inner = app.change();
        let s = inner.session(&id).unwrap();
        s.agent.pid = Some(4_000_001);
        s.interrupting = true;
    }
    reconcile_runs(&app).await;
    assert_eq!(app.schedules.with(|k| k.open.len()), 2);
    {
        let mut inner = app.change();
        let s = inner.session(&id).unwrap();
        s.interrupting = false;
        s.calling = true;
    }
    reconcile_runs(&app).await;
    assert_eq!(app.schedules.with(|k| k.open.len()), 2);
    app.change().session(&id).unwrap().calling = false;
    reconcile_runs(&app).await;
    assert!(app.schedules.with(|k| k.open.is_empty()));
    assert!(app.change().claim_turn(&id));
    assert!(!app.change().claim_turn(&id));
    assert!(crate::lock::held(&ways.0).is_empty());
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

#[tokio::test]
async fn identical_consecutive_failures_notify_once_and_back_off_until_recovered() {
    let (app, _ways) = tower("sched-backoff");
    let now = 1_700_000_000u64;
    let s = Schedule {
        id: "dead-1".into(),
        name: "dead agent · every 15 minutes".into(),
        when: When::Every { minutes: 15 },
        prompt: "check".into(),
        prompt_file: None,
        gate: None,
        agent: Some("missing-session".into()),
        callsign: "dead agent".into(),
        harness: String::new(),
        cwd: String::new(),
        fresh: false,
        within_minutes: 60,
        state: ScheduleState::On,
        made_by: String::new(),
        asker: None,
        made_at: now - 3600,
        allowed_at: Some(now - 3600),
        last_run: Some(now),
        last_ended: Some(now),
        agent_file: Some("agents/dead.md".into()),
        settings: Default::default(),
        deny: Vec::new(),
    };
    app.schedules.with(|k| {
        k.loaded = true;
        k.schedules.insert(s.id.clone(), s.clone());
    });
    let mk_run = |id: &str, why: &str| Run {
        id: id.into(),
        schedule: s.id.clone(),
        at: now,
        state: RunState::Failed,
        ended: Some(now),
        agent: s.agent.clone(),
        said: None,
        why: Some(why.into()),
    };

    // Failure #1 posts once and schedules on normal 15-minute cadence.
    failed_with(&app, &mk_run("r1", "its agent has ended"), None).await;
    assert_eq!(app.read().log.len(), 1);
    assert_eq!(app.schedules.with(|k| k.next_of(&s.id, now)), Some(now + 15 * 60));

    // Failure #2 with the exact same error suppresses repeat chat spam and backs off to 1 hour.
    failed_with(&app, &mk_run("r2", "its agent has ended"), None).await;
    assert_eq!(app.read().log.len(), 1);
    assert_eq!(app.schedules.with(|k| k.next_of(&s.id, now)), Some(now + 3600));

    // Failure #3 backs off to 6 hours, still suppressing duplicate chat entries.
    failed_with(&app, &mk_run("r3", "its agent has ended"), None).await;
    assert_eq!(app.read().log.len(), 1);
    assert_eq!(app.schedules.with(|k| k.next_of(&s.id, now)), Some(now + 6 * 3600));

    // A different error notifies again and resets backoff.
    failed_with(&app, &mk_run("r4", "a different problem"), None).await;
    assert_eq!(app.read().log.len(), 2);
    assert_eq!(app.schedules.with(|k| k.next_of(&s.id, now)), Some(now + 15 * 60));

    // A successful run clears failure memory so a later failure notifies again.
    let ok_run = Run { id: "r5".into(), schedule: s.id.clone(), at: now + 100, state: RunState::Done, ended: Some(now + 120), agent: s.agent.clone(), said: Some("ok".into()), why: None };
    save_run(&app, ok_run).await;
    failed_with(&app, &mk_run("r6", "a different problem"), None).await;
    assert_eq!(app.read().log.len(), 3);
}
