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
    inner.permits.insert("p".into(), permit::Permit { agent_id: s.agent.id.clone(), entry: "c".into(), decided: None, asked: Instant::now(), polled: Instant::now(), question: false, until: None });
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
    inner.permits.get_mut("p").unwrap().decided = Some(permit::Decided { allow: true, reason: String::new() });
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
    let [down] = requests(&keys, Pushed::Withdraw { id: "line1".into(), why }, std::slice::from_ref(&target)).unwrap().try_into().unwrap();
    let tag = keys.notice_tag("line1");
    assert_eq!((show.replaces.as_deref(), down.replaces.as_deref()), (Some(tag.as_str()), Some(tag.as_str())));
    assert!(show.well_formed() && down.well_formed());
    assert!((show.question, show.quiet) == (true, false) && (down.question, down.quiet) == (false, true));
    let open = |r: &PushRequest| serde_json::from_slice::<Pushed>(&keys.open(Direction::Push, &airband_core::encode::unbase64(&r.sealed).unwrap()).unwrap()).unwrap();
    assert_eq!(open(&show), shown);
    assert_eq!(open(&down), Pushed::Withdraw { id: "line1".into(), why });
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
    inner.permits.insert("p".into(), permit::Permit { agent_id: s.agent.id.clone(), entry: "c".into(), decided: None, asked: Instant::now(), polled: Instant::now(), question: false, until: None });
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
    assert_eq!(notice(&inner, &r, "mini").state, Some(airband_core::radio::AgentState::Working));
    inner.session("a").unwrap().waiting = true;
    let q = line(&mut inner, "q", Some(Kind::NeedsYou), Some("Ship it?"));
    assert_eq!(notice(&inner, &q, "mini").state, Some(airband_core::radio::AgentState::Asking));
    let stray = Entry { id: "x".into(), agent: Some("gone".into()), ..Entry::default() };
    assert_eq!(notice(&inner, &stray, "mini").state, None);
}
