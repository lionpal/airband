//! Opening the app again: what was said while it was away is on screen as soon as anything on the phone has it,
//! and the computer is asked for the rest at once, by the quickest way, with nothing else ahead of it.
//! Against a stand-in tower ([`super::fake::FakeTower`]).
use super::fake::FakeTower;
use super::*;
use airband_core::radio::{Feed, Message, wire::{Done, at}};

const LINK: &str = "airband://pair?url=http%3A%2F%2F127.0.0.1%3A9&token=t1&name=studio";

/// A line of the tower's chat, as it sends it: `rev` is its change count.
fn line(id: &str, seq: u64, rev: u64, text: &str) -> Message {
    serde_json::from_value(serde_json::json!({ "seq": seq, "id": id, "at": 1_000 + seq, "from": "shop 1", "group": "shop", "agent": "a1", "kind": "report", "text": text, "rev": rev })).unwrap()
}

/// Until the view says so, for as long as a machine busy with other work takes.
fn until(desk: &Desk, fact: impl Fn(&DeskView) -> bool) -> DeskView {
    let end = std::time::Instant::now() + Duration::from_secs(30);
    while std::time::Instant::now() < end {
        let view = desk.view();
        if fact(&view) {
            return view;
        }
        thread::sleep(Duration::from_millis(10));
    }
    desk.view()
}

/// A folder of the app's own, for one test.
fn folder(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("airband-reopen-{name}-{}", airband_core::encode::random_hex(4)));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn what_the_notifications_brought_is_in_the_chat_at_once_in_their_words_until_the_chat_has_it() {
    let tower = Arc::new(FakeTower::default());
    tower.first::<at::Feed>(&Feed { station: "studio".into(), rev: 3, seq: 1, messages: vec![line("m1", 1, 3, "Started.")], ..Feed::default() });
    let host = Arc::new(Watching(std::sync::atomic::AtomicBool::new(true)));
    let t = tower.clone();
    let desk = Desk::through("", host, move |_| t.clone());
    desk.set_links(vec![LINK.into()]);
    let station = desk.shared.state.lock().unwrap().computers[0].id().to_string();
    until(&desk, |v| v.online);
    // the app was away; two notifications came and were opened on the phone, and the computer is not answering
    tower.away.store(true, std::sync::atomic::Ordering::SeqCst);
    let brought = |message: &str, rev: u64, words: &str, at: u64| crate::Arrived { station: station.clone(), message: message.into(), rev, from: "shop 1".into(), words: words.into(), room: String::new(), agent: "a1".into(), at };
    // one the chat has been followed past already is no longer news there: it is left out
    desk.arrived(vec![brought("m0", 2, "Old news.", 5_000), brought("m2", 5, "The checker passes.", 6_000), brought("m3", 6, "Ship it now?", 7_000)]);
    let view = desk.view();
    let shown: Vec<(&str, &str)> = view.feed.iter().map(|m| (m.id.as_str(), m.text.as_str())).collect();
    assert_eq!(shown, [("m1", "Started."), ("m2", "The checker passes."), ("m3", "Ship it now?")], "at once, newest last, before the computer answers");
    // looking at another agent's chat, they are not there
    desk.look(None, Some("a2".into()));
    assert!(!desk.view().feed.iter().any(|m| m.id == "m2"));
    desk.look(None, None);
    // the chat reaches the first: the chat's own line takes its place; the other still stands in
    tower.away.store(false, std::sync::atomic::Ordering::SeqCst);
    tower.first::<at::Feed>(&Feed { station: "studio".into(), rev: 5, seq: 2, messages: vec![line("m2", 2, 5, "The checker passes on all twelve units.")], ..Feed::default() });
    tower.answers::<at::Feed>(&Feed { station: "studio".into(), rev: 6, seq: 3, messages: vec![line("m3", 3, 6, "Ship the fix now, or wait for review?")], ..Feed::default() });
    let caught = until(&desk, |v| v.feed.iter().any(|m| m.text == "Ship the fix now, or wait for review?"));
    desk.stop();
    let shown: Vec<(&str, &str)> = caught.feed.iter().map(|m| (m.id.as_str(), m.text.as_str())).collect();
    assert_eq!(shown, [("m1", "Started."), ("m2", "The checker passes on all twelve units."), ("m3", "Ship the fix now, or wait for review?")], "each once, as the chat has it");
}

#[test]
fn the_chat_is_asked_for_before_the_computer_is_told_anything_it_is_owed() {
    let tower = Arc::new(FakeTower::default());
    tower.answers::<at::Feed>(&Feed { station: "studio".into(), rev: 1, ..Feed::default() });
    tower.answers::<at::Push>(&Done {});
    let host = Arc::new(Watching(std::sync::atomic::AtomicBool::new(true)));
    let t = tower.clone();
    let dir = folder("owed");
    let desk = Desk::through(dir.to_str().unwrap(), host, move |_| t.clone());
    // where the phone can be woken is owed to every computer: the first one paired is told it once reached
    desk.set_push(PushService::Apns, "where-to-wake-it".into());
    desk.set_links(vec![LINK.into()]);
    // told once the computer is reached: on a machine busy with other work that can take a while
    let end = std::time::Instant::now() + Duration::from_secs(30);
    while tower.asked_on::<at::Push>() == 0 && std::time::Instant::now() < end {
        thread::sleep(Duration::from_millis(10));
    }
    desk.stop();
    let _ = std::fs::remove_dir_all(&dir);
    let asked: Vec<String> = tower.asked.lock().unwrap().iter().map(|(_, path)| path.split('?').next().unwrap_or_default().to_string()).filter(|p| p == <at::Feed as airband_core::radio::wire::Endpoint>::PATH || p == <at::Push as airband_core::radio::wire::Endpoint>::PATH).collect();
    assert_eq!(asked.first().map(String::as_str), Some(<at::Feed as airband_core::radio::wire::Endpoint>::PATH), "{asked:?}");
    assert!(asked.iter().any(|p| p == <at::Push as airband_core::radio::wire::Endpoint>::PATH), "and then told: {asked:?}");
}

#[test]
fn a_computer_just_paired_is_told_nothing_it_is_owed_before_its_chat_has_come() {
    use std::sync::atomic::{AtomicBool, Ordering};
    let tower = Arc::new(FakeTower::default());
    // its first answer is slow: the chat is still on its way when where to wake the phone changes
    let came = Arc::new(AtomicBool::new(false));
    let (c, early) = (came.clone(), Arc::new(AtomicBool::new(false)));
    tower.makes_by_query::<at::Feed>(move |_| {
        thread::sleep(Duration::from_millis(300));
        c.store(true, Ordering::SeqCst);
        Ok(Feed { station: "studio".into(), rev: 1, ..Feed::default() })
    });
    let (c, e) = (came.clone(), early.clone());
    tower.makes::<at::Push>(move |_| {
        e.fetch_or(!c.load(Ordering::SeqCst), Ordering::SeqCst);
        Ok(Done {})
    });
    let host = Arc::new(Watching(std::sync::atomic::AtomicBool::new(true)));
    let t = tower.clone();
    let dir = folder("unreached");
    let desk = Desk::through(dir.to_str().unwrap(), host, move |_| t.clone());
    desk.set_links(vec![LINK.into()]);
    desk.set_push(PushService::Apns, "where-to-wake-it".into());
    let end = std::time::Instant::now() + Duration::from_secs(30);
    while tower.asked_on::<at::Push>() == 0 && std::time::Instant::now() < end {
        thread::sleep(Duration::from_millis(10));
    }
    desk.stop();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(tower.asked_on::<at::Push>() > 0, "it is told once reached");
    assert!(!early.load(Ordering::SeqCst), "it was told before its chat came");
}

#[test]
fn brought_forward_just_after_launch_the_connection_being_made_is_not_made_again() {
    let tower = Arc::new(FakeTower::default());
    tower.answers::<at::Feed>(&Feed { station: "studio".into(), rev: 1, ..Feed::default() });
    let host = Arc::new(Watching(std::sync::atomic::AtomicBool::new(true)));
    let t = tower.clone();
    let desk = Desk::through("", host, move |_| t.clone());
    // the computer is slow to answer: the first request is still on its way when the app comes forward
    tower.away.store(true, std::sync::atomic::Ordering::SeqCst);
    desk.set_links(vec![LINK.into()]);
    let epoch = || desk.shared.state.lock().unwrap().computers[0].epoch;
    let first = epoch();
    desk.wake();
    assert_eq!(epoch(), first, "the launch's own connection keeps asking");
    // he asks for it himself: asked afresh
    desk.reconnect();
    let asked = epoch();
    desk.stop();
    assert_ne!(asked, first);
}

#[test]
fn where_the_computer_can_be_reached_straight_is_known_from_launch() {
    let tower = Arc::new(FakeTower::default());
    let home = vec!["http://192.168.1.20:7777".to_string()];
    tower.answers::<at::Feed>(&Feed { station: "studio".into(), rev: 1, direct: home.clone(), ..Feed::default() });
    let dir = folder("direct");
    let open = || {
        let t = tower.clone();
        Desk::through(dir.to_str().unwrap(), Arc::new(Watching(std::sync::atomic::AtomicBool::new(true))), move |_| t.clone())
    };
    let desk = open();
    desk.set_links(vec![LINK.into()]);
    until(&desk, |v| v.online);
    desk.stop();
    // launched again, with the computer not answering: its address is there before it is asked anything
    tower.away.store(true, std::sync::atomic::Ordering::SeqCst);
    let again = open();
    again.set_links(vec![LINK.into()]);
    let known = again.shared.state.lock().unwrap().computers[0].radio.link.direct_addrs();
    again.stop();
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(known, home);
}

#[test]
fn opening_asks_for_the_chat_alone_and_says_where_the_phone_stands_in_that_request() {
    let tower = Arc::new(FakeTower::default());
    tower.answers::<at::Feed>(&Feed { station: "studio".into(), rev: 1, ..Feed::default() });
    let host = Arc::new(Watching(std::sync::atomic::AtomicBool::new(true)));
    let t = tower.clone();
    let desk = Desk::through("", host, move |_| t.clone());
    desk.set_links(vec![LINK.into()]);
    until(&desk, |v| v.online);
    // a few rounds of following, with the chat in front of him the whole time
    thread::sleep(Duration::from_millis(100));
    let showing = desk.shared.state.lock().unwrap().computers[0].radio.link.presence().showing_chat;
    desk.stop();
    // A request of its own to say so, beside the first request for the chat, would be the one to try the
    // computer's own addresses on opening, and the chat would come the long way round.
    assert_eq!(tower.asked_on::<at::Presence>(), 0, "{:?}", tower.asked.lock().unwrap());
    assert!(showing, "every request says the chat is in front of him");
}
