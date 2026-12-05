//! The tests of waking his phone and taking its notifications down.
use super::*;

fn line(inner: &mut Inner, id: &str, kind: Option<Kind>, short: Option<&str>) -> Entry {
    let s = inner.sessions[0].clone();
    inner.record(Entry { short: short.map(String::from), aloud: Aloud::Waiting, ..Entry::said(id.into(), &s, kind, "the whole message".into()) });
    inner.log.iter().find(|e| e.id == id).unwrap().clone()
}
fn tower() -> Inner {
    let mut inner = Inner::default();
    let _ = inner.check_in(&airband_core::agent::Agent { cwd: Some("/x/shop".into()), ..crate::adapters::agent_with("a", "test") });
    inner
}

#[test]
fn the_addresses_kept_are_read_back_under_each_radios_channel() {
    let path = std::env::temp_dir().join(format!("airband-push-channel-{}.db", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let store = Store::open(&path).unwrap();
    let phone = config::PairedRadio { name: "phone".into(), secret: airband_core::relay::new_secret().into() };
    let channel = channel_of(&phone).unwrap();
    let target = PushTarget { provider: airband_core::relay::PushService::Apns, token: "ab".repeat(32) };
    let store = Arc::new(store);
    let saver = super::super::saver::Saver::start(store.clone());
    saver.keeper().keep("push", &BTreeMap::from([(channel.clone(), vec![target.clone()])]));
    assert!(saver.flush());
    let wake = Wake::load(&store, saver.keeper()).unwrap();
    assert_eq!(crate::lock::held(&wake.targets).get(&channel), Some(&vec![target]));
    let _ = std::fs::remove_file(&path);
}

#[test]
fn a_question_or_a_report_deserves_one_and_nothing_else_does() {
    let mut inner = tower();
    let t = now_ms();
    assert!(deserves(&line(&mut inner, "q", Some(Kind::NeedsYou), Some("Ship it?")), t));
    assert!(deserves(&line(&mut inner, "r", Some(Kind::Report), Some("Shipped.")), t));
    assert!(!deserves(&line(&mut inner, "f", Some(Kind::Fyi), Some("Starting.")), t));
    assert!(!deserves(&line(&mut inner, "s", Some(Kind::Stalled), Some("Next I will ship.")), t));
    // not before it has been read and cut down, and not long after it was said
    assert!(!deserves(&line(&mut inner, "u", None, None), t));
    // measured from when the line was said, not from when this test read the clock
    let old = line(&mut inner, "o", Some(Kind::NeedsYou), Some("Ship it?"));
    assert!(deserves(&old, old.at + STALE_MS - 1) && !deserves(&old, old.at + STALE_MS));
    // and never his own words
    let to = vec![inner.sessions[0].clone()];
    inner.record(Entry { kind: Some(Kind::NeedsYou), ..Entry::his("h".into(), &to, "ship it".into()) });
    assert!(!deserves(inner.log.last().unwrap(), t));
}

#[test]
fn a_radio_that_has_it_is_left_alone_and_a_call_only_stands_in_for_a_report() {
    let mut inner = tower();
    let rev = line(&mut inner, "q", Some(Kind::NeedsYou), Some("Ship it?")).rev;
    // never heard from, or heard from before the line existed: wake it
    assert_eq!(wake(None, rev, true), Ok(()));
    inner.call("phone").has = rev - 1;
    assert_eq!(wake(inner.calls.get("phone"), rev, true), Ok(()));
    // it has asked for what follows the line: it is on his screen
    inner.call("phone").has = rev;
    assert_eq!(wake(inner.calls.get("phone"), rev, true), Err(NotWoken::HasIt));
    assert_eq!(wake(inner.calls.get("phone"), rev, false), Err(NotWoken::HasIt));
    // on a call a report is read out; a question or a request for leave still wakes it
    inner.call("car").presence.says(airband_core::radio::Presence { on_call: true, showing_chat: false });
    assert_eq!(wake(inner.calls.get("car"), rev, false), Err(NotWoken::OnCall));
    assert_eq!(wake(inner.calls.get("car"), rev, true), Ok(()));
}

#[test]
fn only_a_radio_saying_it_shows_the_chat_and_not_yet_past_the_line_is_waited_for() {
    let mut inner = tower();
    let rev = line(&mut inner, "q", Some(Kind::NeedsYou), Some("Ship it?")).rev;
    assert!(!may_ask(None, rev));
    inner.call("pocket").presence.says(airband_core::radio::Presence { on_call: false, showing_chat: false });
    assert!(!may_ask(inner.calls.get("pocket"), rev), "one that says the chat is not in front of him is woken at once");
    inner.call("phone").presence.says(airband_core::radio::Presence { on_call: false, showing_chat: true });
    assert!(may_ask(inner.calls.get("phone"), rev));
    inner.call("phone").has = rev;
    assert!(!may_ask(inner.calls.get("phone"), rev), "it asked: nothing more to wait for");
}

#[test]
fn a_long_request_for_leave_is_still_one_with_no_allow_from_the_lock_screen() {
    let mut inner = tower();
    let s = inner.sessions[0].clone();
    let what = format!("cd /x && {}", "echo step; ".repeat(40));
    let request = permit::Request::waiting(&what);
    inner.permits.insert("p".into(), permit::Permit { agent_id: s.agent.id.clone(), entry: "c".into(), decided: None, asked: Instant::now(), polled: Instant::now(), question: false, multiple: false, until: None, asker: None });
    inner.record(Entry { short: request.line(), options: vec![permit::ALLOW.into(), permit::DENY.into()], permit: Some("p".into()), leave: Some(request), ..Entry::said("c".into(), &s, Some(Kind::NeedsYou), what) });
    let n = notice(&inner, inner.log.last().unwrap(), "mini");
    assert!(n.permission && n.cut, "{n:?}");
    assert!(n.options.is_empty());
    // one that fits is whole
    inner.log.last_mut().unwrap().short = Some("Wants to run `ls`. Allow?".into());
    let n = notice(&inner, inner.log.last().unwrap(), "mini");
    assert!(n.permission && !n.cut);
    // it holds an agent while it waits, until the time its tool gives it, and not once he answered
    assert!(n.holding && n.until.is_none(), "{n:?}");
    inner.permits.get_mut("p").unwrap().until = Some(4_000_000_000);
    assert_eq!(notice(&inner, inner.log.last().unwrap(), "mini").until, Some(4_000_000_000));
    inner.permits.get_mut("p").unwrap().decided = Some(permit::Decided { allow: true, reason: String::new(), picked: Vec::new() });
    let n = notice(&inner, inner.log.last().unwrap(), "mini");
    assert!(!n.holding && n.until.is_none(), "{n:?}");
}

#[test]
fn a_report_or_a_plain_question_holds_nobody_up() {
    let mut inner = tower();
    let report = line(&mut inner, "r", Some(Kind::Report), Some("Done."));
    let question = line(&mut inner, "q", Some(Kind::NeedsYou), Some("Which one?"));
    assert!(!notice(&inner, &report, "mini").holding);
    assert!(!notice(&inner, &question, "mini").holding);
}

#[test]
fn the_notification_carries_what_the_phone_needs_to_show_and_answer_it() {
    let mut inner = tower();
    let s = inner.sessions[0].clone();
    inner.record(Entry { short: Some("Rewrite or leave?".into()), options: vec!["Rewrite".into(), "Leave".into()], ..Entry::said("q".into(), &s, Some(Kind::NeedsYou), "long".into()) });
    let n = notice(&inner, &inner.log[0], "mini");
    assert_eq!((n.id.as_str(), n.from.as_str(), n.group.as_str(), n.station.as_str(), n.text.as_str()), ("q", "shop 1", "shop", "mini", "Rewrite or leave?"));
    assert_eq!(n.badge, "S1");
    assert_eq!((n.options, n.permission, n.kind), (vec!["Rewrite".to_string(), "Leave".to_string()], false, Some(Kind::NeedsYou)));
    // sealed, it fits in one push even when the line is as long as a line gets
    let keys = Keys::derive(&airband_core::relay::new_secret()).unwrap();
    inner.log[0].short = Some("é".repeat(2000));
    let long = notice(&inner, &inner.log[0], "mini");
    assert!(keys.seal(Direction::Push, &serde_json::to_vec(&long).unwrap()).len() <= PUSH_MOST);
}

/// A line with its place in the reading queue, as an agent's line is recorded.
fn news(inner: &mut Inner, id: &str, kind: Kind, short: &str) {
    let s = inner.sessions[0].clone();
    inner.record(Entry { short: Some(short.into()), aloud: Aloud::Waiting, ..Entry::said(id.into(), &s, Some(kind), "the whole message".into()) });
}
fn endings(inner: &mut Inner) -> Vec<(String, Withdrawn)> {
    std::mem::take(&mut inner.ended).into_iter().map(|e| (e.id, e.why)).collect()
}

/// Every way a line stops being news ends it once, typed with why, whatever kind of line it is: what a
/// notification it woke a phone with is taken down by. Nothing else ends one.
#[test]
fn every_way_a_line_stops_being_news_ends_its_notification_once() {
    use airband_core::radio::NotRead;
    let mut inner = tower();
    let agent = inner.sessions[0].agent.id.clone();
    // a newer line from its agent: the older one is superseded
    news(&mut inner, "r1", Kind::Report, "Shipped.");
    inner.supersede(&agent, false);
    assert_eq!(endings(&mut inner), [("r1".to_string(), Withdrawn::NotRead { reason: NotRead::Superseded })]);
    // he answered its agent
    news(&mut inner, "q1", Kind::NeedsYou, "Ship it?");
    inner.no_longer_waiting(&agent);
    assert_eq!(endings(&mut inner), [("q1".to_string(), Withdrawn::NotRead { reason: NotRead::Answered })]);
    // heard aloud
    news(&mut inner, "r2", Kind::Report, "Merged.");
    inner.set_aloud("r2", Aloud::Handed { radio: "car".into(), at: 1 });
    assert!(endings(&mut inner).is_empty(), "handed to a radio is still on its way to him");
    inner.set_aloud("r2", Aloud::Heard { radio: "car".into(), at: 2 });
    assert_eq!(endings(&mut inner), [("r2".to_string(), Withdrawn::Heard)]);
    // a request for leave that is over, the same way as any other line
    news(&mut inner, "c1", Kind::NeedsYou, "Wants to run `ls`. Allow?");
    inner.close_line("c1", permit::RequestEnded::RanOut);
    assert_eq!(endings(&mut inner), [("c1".to_string(), Withdrawn::NotRead { reason: NotRead::PermissionEnded })]);
    // once over, it is over: nothing ends it a second time
    inner.set_aloud("r1", Aloud::dropped(NotRead::Stale));
    inner.set_aloud("r2", Aloud::dropped(NotRead::Superseded));
    assert!(endings(&mut inner).is_empty());
    // and a line that is no longer news is never notified: one superseded before its short version was
    // made is not sent at all
    news(&mut inner, "r3", Kind::Report, "Deployed.");
    let r3 = inner.log.iter().find(|e| e.id == "r3").unwrap().clone();
    assert!(deserves(&r3, now_ms()));
    inner.supersede(&agent, false);
    assert!(!deserves(inner.log.iter().find(|e| e.id == "r3").unwrap(), now_ms()));
}

/// The chat says whether a line is news, and sends it again the moment that changes, so a phone's tile
/// follows the line as its notification does.
#[test]
fn the_chat_says_a_line_is_news_until_its_notification_is_taken_down() {
    let mut inner = tower();
    news(&mut inner, "r1", Kind::Report, "Shipped.");
    let line = |inner: &Inner| inner.message(inner.log.iter().find(|e| e.id == "r1").unwrap());
    let before = line(&inner);
    assert!(before.news);
    inner.set_aloud("r1", Aloud::Handed { radio: "car".into(), at: 1 });
    assert!(line(&inner).news, "on its way to him is still news");
    inner.set_aloud("r1", Aloud::Heard { radio: "car".into(), at: 2 });
    let after = line(&inner);
    assert!(!after.news && after.rev > before.rev, "heard: not news, and sent again");
    // his own words and a passing note are never news
    news(&mut inner, "f1", Kind::Fyi, "Reading files.");
    assert!(!inner.message(inner.log.iter().find(|e| e.id == "f1").unwrap()).news);
}

/// What the relay is handed: sealed with the pairing's key, under the line's tag and never its id, for what
/// shows a line and for what takes it down alike; the second quiet, and opening to nothing but the line's id
/// and why.
#[test]
fn a_notification_and_what_takes_it_down_go_under_one_tag_that_says_nothing_of_the_line() {
    let mut inner = tower();
    news(&mut inner, "line1", Kind::NeedsYou, "Rewrite or leave?");
    let keys = Keys::derive(&airband_core::relay::new_secret()).unwrap();
    let target = PushTarget { provider: airband_core::relay::PushService::Apns, token: "ab".repeat(32) };
    let shown = Pushed::Show { notice: notice(&inner, &inner.log[0], "mini") };
    let why = Withdrawn::NotRead { reason: airband_core::radio::NotRead::Superseded };
    let [show] = requests(&keys, shown.clone(), std::slice::from_ref(&target)).unwrap().try_into().unwrap();
    let [down] = requests(&keys, Pushed::Withdraw { id: "line1".into(), why, asking: Some(1) }, std::slice::from_ref(&target)).unwrap().try_into().unwrap();
    let tag = keys.notice_tag("line1");
    assert_eq!((show.replaces.as_deref(), down.replaces.as_deref()), (Some(tag.as_str()), Some(tag.as_str())));
    assert!(show.well_formed() && down.well_formed());
    assert!((show.question, show.quiet) == (true, false) && (down.question, down.quiet) == (false, true));
    let open = |r: &PushRequest| serde_json::from_slice::<Pushed>(&keys.open(Direction::Push, &airband_core::encode::unbase64(&r.sealed).unwrap()).unwrap()).unwrap();
    assert_eq!(open(&show), shown);
    assert_eq!(open(&down), Pushed::Withdraw { id: "line1".into(), why, asking: Some(1) });
    // nothing in the clear names the line or says its words
    let plain = serde_json::to_string(&PushRequest { sealed: String::new(), ..down }).unwrap() + &serde_json::to_string(&PushRequest { sealed: String::new(), ..show }).unwrap();
    assert!(!plain.contains("line1") && !plain.contains("Rewrite"), "{plain}");
}

/// The text a phone is woken with is the line as the chat shows it, and what is read out is that line with
/// only who said it in front.
#[test]
fn the_notification_the_chat_and_the_reading_say_the_same_words() {
    let mut inner = tower();
    news(&mut inner, "r1", Kind::Report, "The checker passes on all twelve units.");
    let e = inner.log[0].clone();
    let note = notice(&inner, &e, "mini");
    assert_eq!(note.text, inner.message(&e).text, "the chat's line");
    assert_eq!(note.rev, e.rev, "with the change count the chat has it at");
    assert_eq!(super::super::pump::aloud_line(&inner, &e), format!("{}. {}", airband_core::prose::capital(&inner.sender_name(&e)), note.text));
}

/// A question and its answers, a request for leave, and a question read again as a reminder: the
/// notification, the chat and the reading say the same words, the reading with only who said it in front,
/// and the answers the notification offers are the chat's.
#[test]
fn a_question_its_answers_and_its_reminder_say_the_chats_words() {
    use super::super::pump::{aloud_line, reminder, transmission};
    let mut inner = tower();
    let s = inner.sessions[0].clone();
    let callsign = |inner: &Inner, e: &Entry| format!("{}. ", airband_core::prose::capital(&inner.sender_name(e)));
    inner.record(Entry { short: Some("Rewrite the two easy questions, or leave them?".into()), options: vec!["Rewrite".into(), "Leave them".into()], aloud: Aloud::Waiting, ..Entry::said("q".into(), &s, Some(Kind::NeedsYou), "long".into()) });
    let q = inner.log.last().unwrap().clone();
    let (note, chat) = (notice(&inner, &q, "mini"), inner.message(&q));
    assert_eq!((&note.text, &note.options), (&chat.text, &chat.options), "the chat's words and answers");
    let read = transmission(&inner, &q, Kind::NeedsYou, 0);
    assert_eq!(read.say, callsign(&inner, &q) + &note.text, "read with who said it in front and nothing after");
    assert_eq!(read.say, aloud_line(&inner, &q));
    assert_eq!((read.callsign.as_str(), read.words.as_str()), (inner.sender_name(&q).as_str(), note.text.as_str()), "who said it and the words, each in a field of its own");
    // heard on a call, and not answered: the reminder is the same transmission, word for word
    crate::adapters::test_env::set("AIRBAND_REMIND_SECONDS", "0");
    inner.call("car");
    inner.offered.insert(q.id.clone(), crate::tower::state::Offering { times: 1, last: Instant::now() });
    let again = reminder(&mut inner, "car").expect("a reminder is owed");
    assert_eq!(again.id, q.id);
    assert_eq!(transmission(&inner, &again, Kind::NeedsYou, 0).say, read.say);
    // a request for leave: the notification, the chat and the reading say the same, and its answers are
    // the notification's own buttons, never words read out
    let request = permit::Request::waiting("run `ls`");
    inner.permits.insert("p".into(), permit::Permit { agent_id: s.agent.id.clone(), entry: "c".into(), decided: None, asked: Instant::now(), polled: Instant::now(), question: false, multiple: false, until: None, asker: None });
    inner.record(Entry { short: request.line(), options: vec![permit::ALLOW.into(), permit::DENY.into()], permit: Some("p".into()), leave: Some(request), aloud: Aloud::Waiting, ..Entry::said("c".into(), &s, Some(Kind::NeedsYou), "run `ls`".into()) });
    let c = inner.log.last().unwrap().clone();
    let (note, chat) = (notice(&inner, &c, "mini"), inner.message(&c));
    assert!(note.permission && note.options.is_empty());
    assert_eq!(note.text, chat.text);
    assert_eq!(transmission(&inner, &c, Kind::NeedsYou, 0).say, callsign(&inner, &c) + &note.text);
    crate::adapters::test_env::clear();
}

/// Watching for lines that stop being news, with none stopping, leaves the tower still: it never wakes
/// itself, or those holding a request open, again and again.
#[tokio::test(flavor = "multi_thread")]
async fn watching_for_ended_lines_does_not_wake_the_tower_itself() {
    let app = super::super::http::tests::app_with("push-still", serde_json::json!({}));
    let watcher = tokio::spawn(withdraw_ended(app.clone()));
    tokio::time::sleep(Duration::from_millis(200)).await;
    let was = *app.changed.borrow();
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(*app.changed.borrow(), was, "the tower changed with nothing to change");
    // one that does stop is still taken, and the watch goes still again after
    app.change().ended.push(Ending { id: "a".into(), why: Withdrawn::Heard, by: None });
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(app.read().ended.is_empty(), "taken once there was one");
    let was = *app.changed.borrow();
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(*app.changed.borrow(), was);
    watcher.abort();
}

/// A line that stops being news has its notification taken down on each phone woken for it, but the one
/// that has it done with; one that stops while its notification is still on the way is taken down once that
/// is sent; and a line on screen on one device is taken down on the others.
#[tokio::test(flavor = "multi_thread")]
async fn a_notification_is_taken_down_on_every_phone_but_the_one_done_with_it() {
    let (phone, pad) = (config::PairedRadio { name: "phone".into(), secret: airband_core::relay::new_secret().into() }, config::PairedRadio { name: "pad".into(), secret: airband_core::relay::new_secret().into() });
    let (p, d) = (channel_of(&phone).unwrap(), channel_of(&pad).unwrap());
    let app = super::super::http::tests::app_with("push-down", serde_json::json!({ "relay": "http://127.0.0.1:9", "pairings": [phone.in_the_clear(), pad.in_the_clear()] }));
    for radio in [&p, &d] {
        register(&app, radio, PushTarget { provider: airband_core::relay::PushService::Apns, token: "ab".repeat(32) });
    }
    // which of the two each line's notification was taken down on, as the log says it
    let (pt, dt) = (radio_tag(&p), radio_tag(&d));
    let taken_down = |id: &str| {
        let lines: Vec<String> = super::super::logged::take().into_iter().filter(|l| l.contains(&format!("for line {id} (no longer news)"))).collect();
        [&pt, &dt].into_iter().filter(|t| lines.iter().any(|l| l.contains(&format!("wake {t} ")))).cloned().collect::<Vec<_>>()
    };
    // the relay named answers nothing; how long that takes to be known differs by system (on Windows a
    // refused connection is tried again for seconds), so each pass is awaited to its end, never timed
    super::super::logged::take();
    // shown on both, then superseded: taken down on both
    shown(&app, "a", vec![p.clone(), d.clone()], 1, 1);
    assert!(matches!(sent(&app, "a"), Sent::Kept));
    app.change().ended.push(Ending { id: "a".into(), why: Withdrawn::NotRead { reason: airband_core::radio::NotRead::Superseded }, by: None });
    withdraw_now(&app).await;
    assert_eq!(taken_down("a"), [pt.clone(), dt.clone()], "taken down on each phone woken for it");
    // answered from the phone: taken down on the pad alone
    shown(&app, "b", vec![p.clone(), d.clone()], 2, 2);
    sent(&app, "b");
    app.change().ended.push(Ending { id: "b".into(), why: Withdrawn::NotRead { reason: airband_core::radio::NotRead::Answered }, by: Some(p.clone()) });
    withdraw_now(&app).await;
    assert_eq!(taken_down("b"), std::slice::from_ref(&dt));
    // it stops being news while its notification is on its way: taken down once that is sent, not before
    shown(&app, "c", vec![p.clone()], 3, 3);
    app.change().ended.push(Ending { id: "c".into(), why: Withdrawn::Heard, by: None });
    withdraw_now(&app).await;
    assert!(taken_down("c").is_empty(), "nothing to take down before it is there");
    let Sent::Ended(w, ending) = sent(&app, "c") else { panic!("handed back to be taken down once sent") };
    assert_eq!((w.radios, ending.why), (vec![p.clone()], Withdrawn::Heard));
    // on screen on the phone: the pad's is taken down, and the phone's own app has its own
    let mut inner = tower();
    news(&mut inner, "d", Kind::Report, "Done.");
    let rev = inner.log[0].rev;
    shown(&app, "d", vec![p.clone(), d.clone()], 4, 4);
    sent(&app, "d");
    inner.call(&p).has = rev;
    read_on(&app, &mut inner, &p);
    assert_eq!(inner.ended, [Ending { id: "d".into(), why: Withdrawn::Read, by: Some(p.clone()) }]);
    assert_eq!(crate::lock::held(&app.push.shown).get("d").map(|w| w.radios.clone()), Some(vec![d.clone()]));
    // and on the one phone woken, on screen there: nothing to send anyone
    news(&mut inner, "e", Kind::Report, "Done again.");
    inner.ended.clear();
    shown(&app, "e", vec![p.clone()], 5, 5);
    sent(&app, "e");
    inner.call(&p).has = inner.rev();
    read_on(&app, &mut inner, &p);
    assert!(inner.ended.iter().all(|e| e.id != "e") && !crate::lock::held(&app.push.shown).contains_key("e"));
    // what is shown is kept across a restart
    app.flush();
    assert!(app.store.notified().unwrap().contains_key("d"));
}

/// A notification says what its agent is doing as it is sent, as the roster says it, so the phone's tile goes by
/// that and not by having been woken; a line no agent on the roster said says nothing of it.
#[test]
fn a_notice_says_what_its_agent_is_doing_as_the_roster_does() {
    let mut inner = tower();
    let r = line(&mut inner, "r", Some(Kind::Report), Some("Shipped."));
    inner.session("a").unwrap().active_at = now_ms();
    assert_eq!(notice(&inner, &r, "mini").state, Some(airband_core::radio::AgentState::Working));
    inner.session("a").unwrap().waiting = true;
    let q = line(&mut inner, "q", Some(Kind::NeedsYou), Some("Ship it?"));
    assert_eq!(notice(&inner, &q, "mini").state, Some(airband_core::radio::AgentState::Asking));
    let stray = Entry { id: "x".into(), agent: Some("gone".into()), ..Entry::default() };
    assert_eq!(notice(&inner, &stray, "mini").state, None);
}

/// A tower with two agents his words could be for, each reachable, and one phone paired through a relay that has
/// said where it can be woken: the tower, the phone's channel (the radio's id), the pairing's keys, and every
/// delivery made.
fn asking_tower(name: &str) -> (Arc<App>, String, Keys, Arc<crate::tower::edges::deliver::FakeWays>) {
    let phone = config::PairedRadio { name: "phone".into(), secret: airband_core::relay::new_secret().into() };
    let (radio, keys) = (channel_of(&phone).unwrap(), Keys::derive(&phone.secret).unwrap());
    let ways = Arc::new(crate::tower::edges::deliver::FakeWays::default());
    let settings = serde_json::json!({ "relay": "http://127.0.0.1:9", "pairings": [phone.in_the_clear()] });
    let app = super::super::http::tests::app_on(name, settings, Arc::new(crate::tower::edges::procs::FakeProcs::ending_after(Some(0))), Some(ways.clone()));
    {
        let mut inner = app.change();
        for id in ["agent-alpha", "agent-bravo"] {
            let a = airband_core::agent::Agent { cwd: Some("/x/warehouse".into()), deliver: Some(airband_core::agent::Deliver::Command { argv: vec!["never-run".into()] }), ..crate::adapters::agent_with(id, "test") };
            inner.check_in(&a).unwrap();
        }
    }
    register(&app, &radio, PushTarget { provider: airband_core::relay::PushService::Apns, token: "ab".repeat(32) });
    (app, radio, keys, ways)
}

/// What he says from `radio`, answered as the receipt answers it: put in that radio's feed.
async fn said(app: &Arc<App>, radio: &str, said: airband_core::radio::Utterance) -> airband_core::radio::Reply {
    let reply = crate::tower::route::on_utterance(app, radio, said.text.trim(), &said).await;
    app.change().settle(radio, said.id.as_str(), airband_core::radio::Outcome::Answered { reply: reply.clone() });
    reply
}

/// What came of considering a phone for this question, once that is decided.
async fn considered(app: &App, question: &airband_core::ids::QuestionId) -> who_for::Considered {
    for _ in 0..800 {
        if let Some((_, came)) = crate::lock::held(&app.push.who_for).iter().find(|(q, _)| q == question) {
            return came.clone();
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    panic!("never decided");
}

const HIS_WORDS: &str = "move the umbrella order to friday";

/// The tower could not tell who his words were for while he was away from the app: his phone is woken once,
/// with the question, its candidates in the tower's order and his words, all sealed; nothing in what the relay
/// and Apple are handed names an agent or says a word of his. His answer from the notification sends the
/// words held to the agent he picked, once; a second answer sends nothing and says why; and the notification is
/// taken down once the question is settled.
#[tokio::test(flavor = "multi_thread")]
async fn words_he_has_to_say_who_they_are_for_reach_him_as_one_sealed_notification_and_go_once() {
    let (app, radio, keys, ways) = asking_tower("who-for-away");
    let asked = said(&app, &radio, airband_core::radio::Utterance { text: HIS_WORDS.into(), id: "u1".into(), ..Default::default() }).await;
    let question = asked.question.clone().expect("he is asked who it is for");
    assert_eq!(considered(&app, &question).await, who_for::Considered::Woken);
    let pushes = crate::lock::held(&app.push.asked).clone();
    assert_eq!(pushes.len(), 1, "exactly one notification");
    let (to, push) = &pushes[0];
    assert_eq!(to, &radio);
    // what the phone opens
    let opened: Pushed = serde_json::from_slice(&keys.open(Direction::Push, &airband_core::encode::unbase64(&push.sealed).unwrap()).unwrap()).unwrap();
    let Pushed::Show { notice } = opened else { panic!("a notification to show") };
    let who_for = notice.who_for.expect("it asks who for, as data");
    assert_eq!((notice.id.as_str(), &who_for.held, who_for.words.as_str(), who_for.cut), (question.as_str(), &question, HIS_WORDS, false));
    let candidates: Vec<&airband_core::ids::AgentId> = who_for.candidates.iter().map(|c| &c.agent).collect();
    assert_eq!(candidates, asked.ask.iter().collect::<Vec<_>>(), "in the order the tower ranks them");
    {
        let inner = app.read();
        let shown: Vec<(String, String, String)> = inner.sessions.iter().map(|s| (inner.called(s).shown, s.callsign.badge(), config::station(&app.cfg()))).collect();
        let mut theirs: Vec<(String, String, String)> = who_for.candidates.iter().map(|c| (c.name.clone(), c.badge.clone(), c.computer.clone())).collect();
        theirs.sort();
        let mut ours = shown;
        ours.sort();
        assert_eq!(theirs, ours, "each by its name as shown, its badge and its computer");
    }
    // nothing in the clear: not in the sealed bytes, not in what goes beside them, and the tag is not the id
    let sealed = airband_core::encode::unbase64(&push.sealed).unwrap();
    let clear = |bytes: &[u8], what: &str| bytes.windows(what.len()).any(|w| w == what.as_bytes());
    for what in [HIS_WORDS, "umbrella", "warehouse", "agent-alpha", "agent-bravo", question.as_str()] {
        assert!(!clear(&sealed, what), "the sealed bytes carry {what} in the clear");
    }
    let beside = serde_json::to_string(&PushRequest { sealed: String::new(), ..push.clone() }).unwrap();
    for what in ["umbrella", "warehouse", "agent-alpha", "agent-bravo", question.as_str()] {
        assert!(!beside.contains(what), "{beside}");
    }
    assert_eq!(push.replaces.as_deref(), Some(keys.notice_tag(question.as_str()).as_str()));
    // he picks the second from the notification: the words held go to it, once
    let pick = |id: &str, agent: &airband_core::ids::AgentId| airband_core::radio::Utterance { id: id.into(), answers: Some(question.clone()), to: vec![agent.clone()], ..Default::default() };
    let answered = said(&app, &radio, pick("u2", &asked.ask[1])).await;
    assert_eq!(answered.effect.as_deref(), Some(&airband_core::radio::Effect::Sent { to: vec![asked.ask[1].to_string()] }));
    assert_eq!((answered.settles.as_ref(), answered.stale_answer.as_ref()), (Some(&question), None));
    let delivered = crate::lock::held(&ways.0).clone();
    assert!(matches!(delivered.as_slice(), [(agent, words)] if *agent == asked.ask[1].as_str() && words.ends_with(HIS_WORDS)), "the words held, to the agent picked");
    // and the notification is taken down: there is nothing left to answer
    assert!(app.read().ended.iter().any(|e| e.id == question.as_str() && e.why == Withdrawn::NotRead { reason: airband_core::radio::NotRead::Answered }));
    // a second answer, for the other: nothing goes, and he is told why by kind
    let again = said(&app, &radio, pick("u3", &asked.ask[0])).await;
    assert_eq!(again.stale_answer, Some(airband_core::radio::StaleAnswer { question: question.clone(), why: airband_core::radio::Stale::Sent }));
    assert_eq!((again.effect.as_deref(), again.settles.as_ref()), (None, None));
    assert_eq!(crate::lock::held(&ways.0).len(), 1, "sent once");
    assert_eq!(crate::lock::held(&app.push.asked).len(), 1, "and woken once");
}

/// With the answer in front of him (the app shows the chat and has asked past it), or on a call that reads it
/// out, the phone is not woken.
#[tokio::test(flavor = "multi_thread")]
async fn he_is_not_woken_to_say_who_his_words_are_for_while_he_has_the_answer_in_front_of_him() {
    for (presence, why) in [(airband_core::radio::Presence { on_call: false, showing_chat: true }, NotWoken::HasIt), (airband_core::radio::Presence { on_call: true, showing_chat: false }, NotWoken::OnCall)] {
        let (app, radio, _, _) = asking_tower("who-for-watching");
        app.change().radio_says(&radio, presence);
        let words = airband_core::radio::Utterance { text: HIS_WORDS.into(), id: "u1".into(), ..Default::default() };
        let reply = crate::tower::route::on_utterance(&app, &radio, HIS_WORDS, &words).await;
        let question = reply.question.clone().expect("he is asked who it is for");
        {
            // the answer goes in his feed, and the app showing it asks for what follows it
            let mut inner = app.change();
            inner.settle(&radio, "u1", airband_core::radio::Outcome::Answered { reply });
            let rev = inner.rev();
            if presence.showing_chat {
                inner.call(&radio).has = rev;
            }
        }
        assert_eq!(considered(&app, &question).await, who_for::Considered::NotWoken(why));
        assert!(crate::lock::held(&app.push.asked).is_empty(), "{why:?}: nothing sent");
    }
}

/// He answered in the app: an answer from the notification after it sends nothing, and says why by kind:
/// the words went, or new words of his took their place, or the tower holds nothing under that id.
#[tokio::test(flavor = "multi_thread")]
async fn an_answer_from_the_notification_after_one_in_the_app_is_refused_by_kind() {
    use airband_core::radio::{Stale, StaleAnswer, Utterance};
    let (app, radio, _, ways) = asking_tower("who-for-in-app");
    let ask = |id: &str| Utterance { text: HIS_WORDS.into(), id: id.into(), ..Default::default() };
    let pick = |id: &str, question: &airband_core::ids::QuestionId, agent: &airband_core::ids::AgentId, text: &str| Utterance { id: id.into(), text: text.into(), answers: Some(question.clone()), to: vec![agent.clone()], ..Default::default() };
    // he picks in the app; the notification's answer comes after
    let asked = said(&app, &radio, ask("u1")).await;
    let q1 = asked.question.clone().unwrap();
    assert!(said(&app, &radio, pick("u2", &q1, &asked.ask[0], "")).await.settles.is_some());
    let late = said(&app, &radio, pick("u3", &q1, &asked.ask[1], "")).await;
    assert_eq!(late.stale_answer, Some(StaleAnswer { question: q1.clone(), why: Stale::Sent }));
    assert_eq!(crate::lock::held(&ways.0).len(), 1);
    // in the app he gave new words to an agent in their place
    let asked = said(&app, &radio, ask("u4")).await;
    let q2 = asked.question.clone().unwrap();
    let other = said(&app, &radio, pick("u5", &q2, &asked.ask[0], "never mind, check the tests")).await;
    assert_eq!(other.settles, None);
    let late = said(&app, &radio, pick("u6", &q2, &asked.ask[1], "")).await;
    assert_eq!(late.stale_answer, Some(StaleAnswer { question: q2, why: Stale::LetGo }));
    // a question the tower never held, or no longer does
    let unknown = airband_core::ids::QuestionId::new("q-unknown");
    let late = said(&app, &radio, pick("u7", &unknown, &asked.ask[1], "")).await;
    assert_eq!(late.stale_answer, Some(StaleAnswer { question: unknown, why: Stale::NotHeld }));
    assert_eq!(crate::lock::held(&ways.0).len(), 2, "only the first answer and his new words went");
}

/// His words in a "Who is that for?" are cut to fit one push, before the question is, and it is still sent.
#[test]
fn long_words_he_is_asked_who_for_are_cut_to_fit_and_still_sent() {
    let mut inner = tower();
    let _ = inner.check_in(&airband_core::agent::Agent { cwd: Some("/x/shop".into()), ..crate::adapters::agent_with("b", "test") });
    let options = inner.sessions.clone();
    let words = "move the order along and tell me when it lands. ".repeat(60);
    let mut note = who_for::who_for_notice(&inner, "mini", &airband_core::ids::QuestionId::new("q1"), &words, &options);
    assert!(note.who_for.as_ref().is_some_and(|w| w.cut && w.words.chars().count() < words.chars().count()), "the opening is what a notification carries");
    // however much of them came in it, what is sent fits
    if let Some(w) = note.who_for.as_mut() {
        (w.words, w.cut) = (words.clone(), false);
    }
    let keys = Keys::derive(&airband_core::relay::new_secret()).unwrap();
    let target = PushTarget { provider: airband_core::relay::PushService::Apns, token: "ab".repeat(32) };
    let [push] = requests(&keys, Pushed::Show { notice: note.clone() }, std::slice::from_ref(&target)).expect("it fits once cut").try_into().unwrap();
    let Pushed::Show { notice } = serde_json::from_slice(&keys.open(Direction::Push, &airband_core::encode::unbase64(&push.sealed).unwrap()).unwrap()).unwrap() else { panic!() };
    let who_for = notice.who_for.unwrap();
    assert!(who_for.cut && words.starts_with(who_for.words.trim_end_matches('…')), "the opening of his words, marked cut");
    assert_eq!((notice.text, who_for.candidates.len()), (note.text, 2), "the question and every candidate whole");
}

#[test]
fn a_full_set_of_decided_lines_lets_go_of_the_oldest_alone() {
    let mut decided = Decided::default();
    for n in 0..=DECIDED_KEPT {
        assert!(decided.insert(&format!("l{n}")));
    }
    // the oldest is let go; every recent one is still decided, and is not decided again
    assert!(!decided.contains("l0"));
    assert!(decided.contains("l1") && decided.contains(&format!("l{DECIDED_KEPT}")));
    assert!(!decided.insert(&format!("l{DECIDED_KEPT}")));
    decided.remove("l1");
    assert!(decided.insert("l1"));
}

/// The icon badge counts the agents waiting on him as the roster says it: one asking counts, a report does not,
/// one he answered does not, and one he put away does not. Each notification carries the count.
#[test]
fn each_notification_carries_how_many_agents_wait_on_him_here() {
    let mut inner = tower();
    let r = line(&mut inner, "r", Some(Kind::Report), Some("Shipped."));
    assert_eq!(notice(&inner, &r, "mini").asking, Some(0));
    inner.session("a").unwrap().waiting = true;
    let q = line(&mut inner, "q", Some(Kind::NeedsYou), Some("Ship it?"));
    assert_eq!(inner.asking(), BTreeMap::from([("a".to_string(), "q".to_string())]));
    assert_eq!(notice(&inner, &q, "mini").asking, Some(1));
    inner.session("a").unwrap().archived = true;
    assert_eq!(asking_now(&inner), 0, "one he put away is not counted");
    inner.session("a").unwrap().archived = false;
    // he answers it: it no longer waits on him
    let to = vec![inner.sessions[0].clone()];
    inner.record(Entry::his("h".into(), &to, "ship it".into()));
    assert_eq!(asking_now(&inner), 0);
}

/// A radio whose badge may show more agents waiting than wait now is behind, until it is sent the count; one
/// told of fewer than wait now is raised to now, as is one showing the chat (its app sets its own badge).
#[test]
fn a_radio_is_behind_while_its_badge_may_show_more_than_wait_now() {
    let (phone, pad) = (config::PairedRadio { name: "phone".into(), secret: airband_core::relay::new_secret().into() }, config::PairedRadio { name: "pad".into(), secret: airband_core::relay::new_secret().into() });
    let (p, d) = (channel_of(&phone).unwrap(), channel_of(&pad).unwrap());
    let app = super::super::http::tests::app_with("push-badge-behind", serde_json::json!({ "relay": "http://127.0.0.1:9", "pairings": [phone.in_the_clear(), pad.in_the_clear()] }));
    for radio in [&p, &d] {
        register(&app, radio, PushTarget { provider: airband_core::relay::PushService::Apns, token: "ab".repeat(32) });
    }
    let mut inner = tower();
    let names = |to: Vec<(String, Vec<PushTarget>)>| to.into_iter().map(|(r, _)| r).collect::<Vec<_>>();
    // first seen: each is taken to show what waits now
    assert!(badge::behind(&app, &inner, 2).is_empty());
    assert_eq!(badge::behind(&app, &inner, 1).len(), 2, "both may show two");
    badge::told(&app, &p, 1);
    assert_eq!(names(badge::behind(&app, &inner, 1)), std::slice::from_ref(&d));
    // the pad has the chat on screen: it sets its own badge
    inner.call(&d).presence.says(airband_core::radio::Presence { on_call: false, showing_chat: true });
    assert!(badge::behind(&app, &inner, 1).is_empty());
    assert_eq!(names(badge::behind(&app, &inner, 0)), std::slice::from_ref(&p));
    assert_eq!(crate::lock::held(&app.push.badges).get(&d), Some(&0));
}

/// Fewer agents wait on him and no notification was taken down for it: each phone that may show more is sent a
/// withdrawal of the line that stopped asking, quiet, carrying the new count.
#[tokio::test(flavor = "multi_thread")]
async fn fewer_waiting_on_him_brings_the_badge_down_with_a_quiet_withdrawal() {
    let phone = config::PairedRadio { name: "phone".into(), secret: airband_core::relay::new_secret().into() };
    let (radio, keys) = (channel_of(&phone).unwrap(), Keys::derive(&phone.secret).unwrap());
    let app = super::super::http::tests::app_with("push-badge-down", serde_json::json!({ "relay": "http://127.0.0.1:9", "pairings": [phone.in_the_clear()] }));
    register(&app, &radio, PushTarget { provider: airband_core::relay::PushService::Apns, token: "ab".repeat(32) });
    {
        let mut inner = app.change();
        let _ = inner.check_in(&airband_core::agent::Agent { cwd: Some("/x/shop".into()), ..crate::adapters::agent_with("a", "test") });
        inner.session("a").unwrap().waiting = true;
        let s = inner.sessions[0].clone();
        inner.record(Entry { short: Some("Ship it?".into()), ..Entry::said("q".into(), &s, Some(Kind::NeedsYou), "the whole message".into()) });
        assert_eq!(asking_now(&inner), 1);
    }
    // its notification told the phone one waits
    badge::told(&app, &radio, 1);
    let watcher = tokio::spawn(badge_drops(app.clone()));
    tokio::time::sleep(Duration::from_millis(100)).await;
    {
        let mut inner = app.change();
        let to = vec![inner.sessions[0].clone()];
        inner.record(Entry::his("h".into(), &to, "ship it".into()));
    }
    let mut asked = Vec::new();
    for _ in 0..1200 {
        asked = crate::lock::held(&app.push.asked).clone();
        if !asked.is_empty() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    watcher.abort();
    let [(to, ask)] = asked.try_into().expect("one push");
    assert_eq!(to, radio);
    // quiet, under the tag of the line that stopped asking, and sealed: neither the relay nor Apple learns a count
    assert!(ask.quiet && !ask.question);
    assert_eq!(ask.replaces, Some(keys.notice_tag("q")));
    let opened: Pushed = serde_json::from_slice(&keys.open(Direction::Push, &airband_core::encode::unbase64(&ask.sealed).unwrap()).unwrap()).unwrap();
    assert_eq!(opened, Pushed::Withdraw { id: "q".into(), why: Withdrawn::NotRead { reason: airband_core::radio::NotRead::Answered }, asking: Some(0) });
}
