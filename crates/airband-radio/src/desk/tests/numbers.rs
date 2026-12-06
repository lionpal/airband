//! The numbers his computers give their agents: every computer is told the names the others use, and when each
//! numbered agent there was given its number, so a new agent on any of them keeps off a number in use, and of two
//! given one number before either knew, the one that had it first keeps it. Against stand-in towers
//! ([`super::fake::FakeTower`]).
use super::fake::FakeTower;
use super::*;
use airband_core::radio::wire::{Done, at};
use airband_core::radio::{Feed, RosterEntry, Taken};

fn link(n: u8) -> String {
    format!("airband://pair?url=http%3A%2F%2F127.0.0.1%3A9&token=t{n}&name=computer%20{n}")
}
/// A numbered agent in team "shop", given its number at `at`; or one he put away.
fn numbered(id: &str, number: &str, at: u64, archived: bool) -> RosterEntry {
    let mut e: RosterEntry = serde_json::from_value(serde_json::json!({ "id": id, "callsign": { "project": "shop", "number": number, "named": false }, "team": "/x/shop", "harness": "h", "waiting": false, "state": "idle", "subagents": 0, "held": false, "reach": { "kind": "reaches" } })).unwrap();
    (e.numbered_at, e.archived) = (Some(at), archived);
    e
}
fn tower(name: &str, roster: Vec<RosterEntry>) -> Arc<FakeTower> {
    let t = Arc::new(FakeTower::default());
    t.answers::<at::Feed>(&Feed { station: name.into(), roster, seq: 9, ..Feed::default() });
    t.answers::<at::Taken>(&Done {});
    t
}
/// The last names this computer was told the others use.
fn told(t: &FakeTower) -> Option<Taken> {
    t.bodies.lock().unwrap().iter().rev().find(|(p, _)| p.ends_with("/taken")).map(|(_, b)| serde_json::from_value(b.clone()).unwrap())
}
fn until(mut done: impl FnMut() -> bool) -> bool {
    (0..500).any(|_| {
        let now = done();
        if !now {
            thread::sleep(Duration::from_millis(10));
        }
        now
    })
}

/// He had "airband one" on one computer; a new agent on the other, the first in his list, took "airband one" too,
/// and his became three. The first computer was never told the names the later one used, so nothing kept its new
/// agent off them, and the later one always gave way. Now each is told the other's, with when each was numbered.
#[test]
fn every_computer_is_told_the_others_names_and_when_each_was_numbered_but_not_those_put_away() {
    let dir = std::env::temp_dir().join(format!("airband-numbers-{}", random_hex(4)));
    std::fs::create_dir_all(&dir).unwrap();
    let first = tower("mini", vec![numbered("m1", "two", 20, false)]);
    let later = tower("pc", vec![numbered("p1", "one", 10, false), numbered("p2", "three", 30, true)]);
    let host = Arc::new(Watching(std::sync::atomic::AtomicBool::new(true)));
    let towers = [(link(1), first.clone()), (link(2), later.clone())];
    let desk = Desk::through(dir.to_str().unwrap(), host, move |l| towers.iter().find(|(k, _)| k == l).map(|(_, t)| t.clone()).unwrap_or_default());
    desk.set_links(vec![link(1), link(2)]);
    assert!(until(|| told(&first).is_some_and(|t| !t.later.is_empty()) && told(&later).is_some_and(|t| !t.callsigns.is_empty())));
    let (to_first, to_later) = (told(&first).unwrap(), told(&later).unwrap());
    desk.stop();
    let _ = std::fs::remove_dir_all(&dir);
    let texts = |c: &[airband_core::routing::Callsign]| c.iter().map(|c| c.text()).collect::<Vec<_>>();
    // the first in his list hears of the later one's agents, but the one he put away, whose number is free
    assert_eq!((texts(&to_first.callsigns), texts(&to_first.later)), (Vec::<String>::new(), vec!["shop one".to_string()]));
    assert_eq!(to_first.since.iter().map(|n| (n.callsign.text(), n.agent.as_str().to_string(), n.at)).collect::<Vec<_>>(), [("shop one".to_string(), "p1".to_string(), 10)]);
    // the later one hears of the first one's, as before, and now when each was numbered
    assert_eq!((texts(&to_later.callsigns), texts(&to_later.later)), (vec!["shop two".to_string()], Vec::<String>::new()));
    assert_eq!(to_later.since.iter().map(|n| (n.agent.as_str().to_string(), n.at)).collect::<Vec<_>>(), [("m1".to_string(), 20)]);
}
