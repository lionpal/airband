//! Opened from a notification: the message is shown at once in the notification's words while the chat is
//! followed up to it, he is told when its computer is not answering, and a message that is not there says why.
//! Against a stand-in tower ([`super::fake::FakeTower`]).
use super::fake::FakeTower;
use super::*;
use airband_core::radio::{Feed, Message, wire::at};

const LINK: &str = "airband://pair?url=http%3A%2F%2F127.0.0.1%3A9&token=t1&name=studio";

/// A line of the tower's chat, as it sends it: `rev` is its change count.
fn line(id: &str, seq: u64, rev: u64, text: &str) -> Message {
    serde_json::from_value(serde_json::json!({ "seq": seq, "id": id, "at": 1_000 + seq, "from": "shop 1", "group": "shop", "agent": "a1", "kind": "report", "text": text, "rev": rev })).unwrap()
}

/// Until the view says so, for up to a few seconds.
fn until(desk: &Desk, fact: impl Fn(&DeskView) -> bool) -> DeskView {
    for _ in 0..300 {
        let view = desk.view();
        if fact(&view) {
            return view;
        }
        thread::sleep(Duration::from_millis(10));
    }
    desk.view()
}

#[test]
fn a_message_opened_from_its_notification_is_shown_at_once_in_its_words_until_the_chat_has_it() {
    let tower = Arc::new(FakeTower::default());
    // the phone's copy of the chat is behind: what it was last given is older than the notification
    tower.first::<at::Feed>(&Feed { station: "studio".into(), rev: 3, ..Feed::default() });
    let host = Arc::new(Watching(std::sync::atomic::AtomicBool::new(true)));
    let t = tower.clone();
    let desk = Desk::through("", host, move |_| t.clone());
    // the computer does not answer until he has opened the notification
    tower.away.store(true, std::sync::atomic::Ordering::SeqCst);
    desk.set_links(vec![LINK.into()]);
    let station = desk.shared.state.lock().unwrap().computers[0].id().to_string();
    desk.open_message(station.clone(), "m1".into(), 9, String::new(), "a1".into(), "shop 1".into(), "The checker passes.".into());
    // at once, with its computer not answering: there, in the words the notification had, and marked
    let view = desk.view();
    assert_eq!(view.opening, Some(DeskOpening { message: "m1".into(), state: OpeningState::Here }), "shown before the chat has it");
    assert_eq!(view.focus.agent.as_deref(), Some("a1"), "on the agent that said it");
    let stand_in = view.feed.iter().find(|m| m.id == "m1").expect("in the feed");
    assert_eq!((stand_in.from.as_str(), stand_in.text.as_str()), ("shop 1", "The checker passes."));
    assert!(stand_in.options.is_empty() && !stand_in.needs_you && !stand_in.permission, "a plain line: its answers come with the chat's own");
    // reached, and still behind it: still the notification's words
    tower.away.store(false, std::sync::atomic::Ordering::SeqCst);
    let behind = until(&desk, |v| v.online);
    assert_eq!(behind.feed.iter().find(|m| m.id == "m1").map(|m| m.text.as_str()), Some("The checker passes."));
    // the tower's next answer reaches the notification's change count: the chat's own line takes its place
    tower.answers::<at::Feed>(&Feed { station: "studio".into(), rev: 9, seq: 2, messages: vec![line("m0", 1, 2, "Started."), line("m1", 2, 9, "The checker passes on all twelve units.")], ..Feed::default() });
    let here = until(&desk, |v| v.feed.iter().any(|m| m.id == "m1" && m.text == "The checker passes on all twelve units."));
    assert_eq!(here.opening.map(|o| o.state), Some(OpeningState::Here));
    assert_eq!(here.feed.iter().filter(|m| m.id == "m1").count(), 1, "once, as the chat has it");
    // he looks somewhere else: it is let go
    desk.look(None, None);
    assert_eq!(desk.view().opening, None);
    // caught up past one the computer no longer has: it says so, and why, and nothing stands in for it
    desk.open_message(station, "gone".into(), 5, String::new(), String::new(), "shop 1".into(), "Old words.".into());
    let view = desk.view();
    let gone = view.opening.unwrap();
    assert!(matches!(gone.state, OpeningState::Gone { why: OpeningGone::NotKept, .. }), "{gone:?}");
    assert!(!view.feed.iter().any(|m| m.id == "gone"));
    desk.close_opening();
    assert_eq!(desk.view().opening, None);
    // from a computer no longer paired here
    desk.open_message("another".into(), "m1".into(), 1, String::new(), String::new(), String::new(), String::new());
    let unpaired = desk.view().opening.unwrap();
    desk.stop();
    assert!(matches!(unpaired.state, OpeningState::Gone { why: OpeningGone::NotPaired, .. }), "{unpaired:?}");
}

#[test]
fn opened_with_no_words_to_show_he_is_told_when_its_computer_is_not_answering_and_never_left_waiting() {
    let tower = Arc::new(FakeTower::default());
    tower.first::<at::Feed>(&Feed { station: "studio".into(), rev: 3, ..Feed::default() });
    let host = Arc::new(Watching(std::sync::atomic::AtomicBool::new(true)));
    let t = tower.clone();
    let desk = Desk::through("", host, move |_| t.clone());
    tower.away.store(true, std::sync::atomic::Ordering::SeqCst);
    desk.set_links(vec![LINK.into()]);
    let station = desk.shared.state.lock().unwrap().computers[0].id().to_string();
    desk.open_message(station.clone(), "m1".into(), 9, String::new(), "a1".into(), String::new(), String::new());
    // its computer does not answer: said so, in place of a wait with no end
    let out = until(&desk, |v| matches!(v.opening.as_ref().map(|o| &o.state), Some(OpeningState::Gone { why: OpeningGone::OutOfReach, .. })));
    let Some(OpeningState::Gone { why: OpeningGone::OutOfReach, said }) = out.opening.map(|o| o.state) else { panic!("not told it is out of reach") };
    assert_eq!(said, OpeningGone::OutOfReach.said(&desk.shared.state.lock().unwrap().computer_name(&StationId::new(station.clone()))));
    // it is back, and still behind the notification: being caught up to
    tower.away.store(false, std::sync::atomic::Ordering::SeqCst);
    // (the computer shows as there a moment before the opened message is looked at again)
    let behind = until(&desk, |v| v.online && v.opening.as_ref().is_some_and(|o| o.state == OpeningState::CatchingUp));
    assert_eq!(behind.opening.map(|o| o.state), Some(OpeningState::CatchingUp));
    // and there once the chat reaches it
    tower.answers::<at::Feed>(&Feed { station: "studio".into(), rev: 9, seq: 1, messages: vec![line("m1", 1, 9, "The checker passes on all twelve units.")], ..Feed::default() });
    let here = until(&desk, |v| v.opening.as_ref().is_some_and(|o| o.state == OpeningState::Here));
    desk.stop();
    assert_eq!(here.feed.iter().find(|m| m.id == "m1").map(|m| m.text.as_str()), Some("The checker passes on all twelve units."));
}

#[test]
fn woken_behind_the_lock_screen_every_computer_is_asked_afresh_and_waited_for_only_so_long() {
    let tower = Arc::new(FakeTower::default());
    tower.answers::<at::Feed>(&Feed { station: "studio".into(), rev: 4, seq: 1, messages: vec![line("m1", 1, 4, "Done.")], ..Feed::default() });
    // the chat is not in front of him
    let host = Arc::new(Watching(std::sync::atomic::AtomicBool::new(false)));
    let t = tower.clone();
    let desk = Desk::through("", host, move |_| t.clone());
    desk.set_links(vec![LINK.into()]);
    assert!(desk.catch_up(5), "it answered");
    assert!(desk.view().feed.iter().any(|m| m.id == "m1"), "the chat has what was said");
    // a computer that does not answer is not waited for past the time given
    tower.away.store(true, std::sync::atomic::Ordering::SeqCst);
    let began = std::time::Instant::now();
    let caught = desk.catch_up(1);
    desk.stop();
    assert!(!caught && began.elapsed() < Duration::from_secs(4), "{caught} {:?}", began.elapsed());
}
