//! A new client added from one he already has, end to end in the core: two desks, a meeting standing in for the
//! relay's, and stand-in towers that make pairings as the real one does (`clients/add`: a new secret, its link
//! sealed to the joiner's key under the computer's name). Both flows, the check code, the owner check, a second
//! hello, a pasted code of a device to add, and the list of clients with Disconnect.
use super::fake::FakeTower;
use super::*;
use airband_core::join::{ClientAdded, Clients, Client, ClientKind, Role};
use airband_core::radio::Feed;
use airband_core::radio::wire::{Done, Refusal, at};
use std::sync::Condvar;

/// A meeting place in memory, as the relay keeps one.
#[derive(Default)]
struct Rooms {
    rooms: Mutex<HashMap<String, Vec<String>>>,
    said: Condvar,
}

impl crate::desk::joining::Meet for Rooms {
    fn open(&self, _: &str, meeting: &str, _: u64) -> Result<(), String> {
        let mut rooms = self.rooms.lock().unwrap();
        if rooms.contains_key(meeting) {
            return Err("open already".into());
        }
        rooms.insert(meeting.into(), Vec::new());
        Ok(())
    }
    fn speak(&self, _: &str, meeting: &str, said: &str) -> Result<(), String> {
        let mut rooms = self.rooms.lock().unwrap();
        rooms.get_mut(meeting).ok_or("The code ran out. Show a new one.")?.push(said.into());
        self.said.notify_all();
        Ok(())
    }
    fn listen(&self, _: &str, meeting: &str, after: u32) -> Result<Vec<String>, String> {
        let rooms = self.rooms.lock().unwrap();
        let (rooms, _) = self.said.wait_timeout_while(rooms, Duration::from_millis(200), |r| r.get(meeting).is_some_and(|m| m.len() <= after as usize)).unwrap();
        let room = rooms.get(meeting).ok_or("The code ran out. Show a new one.")?;
        Ok(room.iter().skip(after as usize).cloned().collect())
    }
}

fn link_to(name: &str, secret: &str) -> String {
    airband_core::pairing::Pairing::Relay { relay: "https://relay.example".into(), secret: secret.into() }.link(name, "").unwrap()
}

/// A computer called `name` that makes a pairing for each new client, as the real tower does.
fn tower(name: &'static str) -> Arc<FakeTower> {
    let t = Arc::new(FakeTower::default());
    t.answers::<at::Feed>(&Feed { station: name.into(), ..Feed::default() });
    t.makes::<at::AddClient>(move |ask| {
        let key: [u8; 32] = airband_core::encode::unbase64_url(&ask.key).and_then(|k| k.try_into().ok()).ok_or(Refusal::BadAsk { reason: "key".into() })?;
        let link = link_to(name, &airband_core::relay::new_secret());
        let sealed = airband_core::join::seal_to(&key, name, link.as_bytes()).unwrap();
        Ok(ClientAdded { name: ask.name.clone(), computer: name.into(), sealed: airband_core::encode::base64_url(&sealed) })
    });
    t
}

fn temp(what: &str) -> String {
    let dir = std::env::temp_dir().join(format!("airband-joining-{what}-{}", random_hex(4)));
    std::fs::create_dir_all(&dir).unwrap();
    dir.to_string_lossy().into_owned()
}

/// A desk paired with these computers (by link), meeting at `rooms`; every computer it pairs with later is a
/// stand-in that says its name.
fn desk(what: &str, rooms: &Arc<Rooms>, towers: Vec<(String, Arc<FakeTower>)>) -> Desk {
    desk_meeting(what, rooms.clone(), towers)
}

/// As [`desk`], meeting through `meet`.
fn desk_meeting(what: &str, meet: Arc<dyn crate::desk::joining::Meet>, towers: Vec<(String, Arc<FakeTower>)>) -> Desk {
    let links: Vec<String> = towers.iter().map(|(l, _)| l.clone()).collect();
    let host = Arc::new(Watching(std::sync::atomic::AtomicBool::new(true)));
    let desk = Desk::through(&temp(what), host, move |l| {
        towers.iter().find(|(k, _)| k == l).map(|(_, t)| t.clone()).unwrap_or_else(|| {
            let t = Arc::new(FakeTower::default());
            t.answers::<at::Feed>(&Feed { station: airband_core::pairing::Pairing::computer(l).unwrap_or_default(), ..Feed::default() });
            t
        })
    });
    assert!(desk.shared.meet.set(meet).is_ok());
    desk.links_read(KeptLinks::Found { links });
    desk
}

/// Wait until the adding on `desk` is as `ready` wants it: as long as a machine busy with other work takes.
fn until(desk: &Desk, ready: impl Fn(&JoinView) -> bool) -> JoinView {
    let end = std::time::Instant::now() + Duration::from_secs(30);
    while std::time::Instant::now() < end {
        if let Some(v) = desk.join_view()
            && ready(&v)
        {
            return v;
        }
        thread::sleep(Duration::from_millis(10));
    }
    panic!("never came: {:?}", desk.join_view());
}

fn names(links: &[String]) -> Vec<String> {
    let mut n: Vec<String> = links.iter().map(|l| airband_core::pairing::Pairing::computer(l).unwrap()).collect();
    n.sort();
    n
}

#[test]
fn a_new_phone_is_invited_from_a_pc_and_paired_with_every_computer_after_he_checks_the_code_there() {
    let rooms = Arc::new(Rooms::default());
    let (studio, linux) = (tower("studio"), tower("linux"));
    let pc = desk("invite-pc", &rooms, vec![(link_to("studio", &"a".repeat(64)), studio.clone()), (link_to("linux", &"b".repeat(64)), linux.clone())]);
    let phone = desk("invite-phone", &rooms, Vec::new());
    let shown = pc.join_show(Role::Inviter);
    assert_eq!(shown.stage, JoinStage::Showing);
    let link = shown.link.clone().expect("an invitation can be copied");
    assert!(shown.qr.is_some() && shown.copy.is_some());
    // the new phone has no camera here: it pastes the invitation
    assert_eq!(phone.pair(link).told, None);
    let asked = until(&pc, |v| v.stage == JoinStage::Asking);
    let checking = until(&phone, |v| v.stage == JoinStage::Checking);
    // the same code on both, and his yes on the inviter needs its owner's unlock
    assert!(asked.code.is_some());
    assert_eq!(asked.code, checking.code);
    assert!(asked.owner && asked.yes.is_some() && asked.title.contains("Add"));
    assert!(asked.body.contains("studio") && asked.body.contains("linux"), "{}", asked.body);
    // nothing is asked of any computer before he says yes there
    thread::sleep(Duration::from_millis(100));
    assert_eq!(studio.asked_on::<at::AddClient>() + linux.asked_on::<at::AddClient>(), 0);
    pc.join_yes();
    let keep = until(&phone, |v| v.keep);
    assert_eq!(keep.stage, JoinStage::Working);
    let kept = phone.join_keep();
    assert_eq!(names(&kept.keep.unwrap()), ["linux", "studio"]);
    // asked once is kept once
    assert_eq!(phone.join_keep().keep, None);
    let done = until(&pc, |v| v.stage == JoinStage::Done);
    assert!(done.computers.iter().all(|c| c.added), "{:?}", done.computers);
    let phone_done = until(&phone, |v| v.stage == JoinStage::Done);
    assert!(phone_done.title.contains("studio") && phone_done.title.contains("linux"));
    // the inviter carried the pairings and holds none of them
    assert!(pc.shared.joining.lock().unwrap().as_ref().unwrap().links_held().is_empty());
    // each computer was asked once, for the phone's one-time key, by its kind
    for t in [&studio, &linux] {
        let bodies = t.bodies.lock().unwrap();
        let add: Vec<_> = bodies.iter().filter(|(p, _)| p.ends_with("/clients/add")).collect();
        assert_eq!(add.len(), 1);
        assert_eq!(add[0].1["kind"], "phone");
    }
    pc.stop();
    phone.stop();
}

#[test]
fn a_new_device_takes_the_main_computer_of_the_one_that_added_it() {
    let rooms = Arc::new(Rooms::default());
    let (studio, linux) = (tower("studio"), tower("linux"));
    let pc = desk("main-pc", &rooms, vec![(link_to("studio", &"f".repeat(64)), studio), (link_to("linux", &"9".repeat(64)), linux)]);
    let phone = desk("main-phone", &rooms, Vec::new());
    let main_name = |d: &Desk| {
        let state = d.shared.state.lock().unwrap();
        state.main().map(|c| state.computer_name(&c.id()))
    };
    let linux_id = {
        let state = pc.shared.state.lock().unwrap();
        state.computers.iter().find(|c| state.computer_name(&c.id()) == "linux").map(|c| c.id().to_string()).expect("paired with linux")
    };
    pc.set_main_computer(linux_id);
    assert_eq!(main_name(&pc).as_deref(), Some("linux"));
    let link = pc.join_show(Role::Inviter).link.unwrap();
    phone.pair(link);
    until(&pc, |v| v.stage == JoinStage::Asking);
    pc.join_yes();
    until(&phone, |v| v.keep);
    phone.join_keep();
    // two computers, and none chosen on the phone: the PC's main is its main
    assert_eq!(main_name(&phone).as_deref(), Some("linux"));
    pc.stop();
    phone.stop();
}

#[test]
fn a_new_device_takes_what_he_chose_on_the_one_that_added_it_where_it_has_chosen_nothing() {
    let rooms = Arc::new(Rooms::default());
    let pc = desk("carry-pc", &rooms, vec![(link_to("studio", &"e".repeat(64)), tower("studio"))]);
    let phone = desk("carry-phone", &rooms, Vec::new());
    // two coding tools whose sign-in can write summaries, the second chosen to write them
    let logins: Vec<String> = crate::services::services(airband_core::providers::Job::Summary).into_iter().filter(|s| !s.login.is_empty() && !s.more).map(|s| s.login).collect::<std::collections::BTreeSet<_>>().into_iter().collect();
    assert!(logins.len() >= 2, "the catalogue has two coding tools that write summaries");
    let tools = vec![logins[0].clone(), logins[1].clone()];
    pc.set_tools(tools.clone());
    pc.set_summary_tool(logins[1].clone());
    pc.set_summary_brief("Short, and say which files.".into()).unwrap();
    pc.set_peers(true);
    let chosen = |d: &Desk| {
        let (tools, summary_tool, reads) = d.choices_to_carry();
        let state = d.shared.state.lock().unwrap();
        let i = &state.intents.now;
        (tools, summary_tool, reads.map(|r| r.id), i.brief.as_ref().and_then(|b| b.wanted.0.clone()), i.peers.as_ref().map(|p| p.wanted))
    };
    let had = chosen(&pc);
    assert_eq!((had.0.clone(), had.1.clone()), (tools.clone(), Some(logins[1].clone())));
    assert_eq!(chosen(&phone), (Vec::new(), None, None, None, None));
    let link = pc.join_show(Role::Inviter).link.unwrap();
    phone.pair(link);
    until(&pc, |v| v.stage == JoinStage::Asking);
    pc.join_yes();
    until(&phone, |v| v.keep);
    phone.join_keep();
    // his coding tools, which of them writes his summaries and with what, how they are written, and his agents
    // talking to each other: as on the PC
    assert_eq!(chosen(&phone), had);
    pc.stop();
    phone.stop();
}

#[test]
fn a_pc_scanned_by_his_phone_is_paired_only_once_he_says_both_the_code_matches_and_add_it() {
    let rooms = Arc::new(Rooms::default());
    let studio = tower("studio");
    let phone = desk("join-phone", &rooms, vec![(link_to("studio", &"c".repeat(64)), studio.clone())]);
    let pc = desk("join-pc", &rooms, Vec::new());
    let shown = pc.join_show(Role::Joiner);
    // a code shown by a device to add is scanned, never copied
    assert!(shown.link.is_none() && shown.copy.is_none() && shown.qr.is_some());
    let code = pc.shared.joining.lock().unwrap().as_ref().unwrap().code_link();
    // pasted, it is refused: a link sent from far away would have him check a stranger's code
    assert_eq!(phone.pair(code.clone()).told.as_deref(), Some(crate::desk::joining::SCAN_IT));
    assert!(phone.join_view().is_none());
    let asked = phone.join_scan(code);
    assert_eq!(asked.stage, JoinStage::Asking, "{asked:?}");
    assert!(asked.owner && asked.body.contains("Only add a device in front of you"));
    let matches = until(&pc, |v| v.stage == JoinStage::Asking);
    assert_eq!(matches.yes.as_deref(), Some("It matches"));
    assert!(!matches.owner);
    assert_eq!(matches.code, asked.code);
    // his yes on the phone alone asks nothing: the code is compared on the PC
    phone.join_yes();
    thread::sleep(Duration::from_millis(100));
    assert_eq!(studio.asked_on::<at::AddClient>(), 0);
    pc.join_yes();
    until(&pc, |v| v.keep);
    assert_eq!(names(&pc.join_keep().keep.unwrap()), ["studio"]);
    until(&phone, |v| v.stage == JoinStage::Done);
    assert_eq!(studio.asked_on::<at::AddClient>(), 1);
    pc.stop();
    phone.stop();
}

#[test]
fn a_second_hello_ends_the_meeting_and_nothing_is_paired() {
    let rooms = Arc::new(Rooms::default());
    let studio = tower("studio");
    let pc = desk("second-pc", &rooms, Vec::new());
    let phone = desk("second-phone", &rooms, vec![(link_to("studio", &"d".repeat(64)), studio.clone())]);
    let stranger = desk("second-stranger", &rooms, vec![(link_to("studio", &"e".repeat(64)), tower("studio"))]);
    pc.join_show(Role::Joiner);
    let code = pc.shared.joining.lock().unwrap().as_ref().unwrap().code_link();
    stranger.join_scan(code.clone());
    until(&pc, |v| v.stage == JoinStage::Asking);
    phone.join_scan(code);
    let failed = until(&pc, |v| v.stage == JoinStage::Failed);
    assert!(failed.body.contains("Someone else used this code"), "{}", failed.body);
    phone.join_yes();
    stranger.join_yes();
    until(&phone, |v| v.stage == JoinStage::Failed);
    assert_eq!(studio.asked_on::<at::AddClient>(), 0);
    for d in [pc, phone, stranger] {
        d.stop();
    }
}

#[test]
fn a_code_that_ran_out_or_is_not_whole_opens_nothing() {
    let rooms = Arc::new(Rooms::default());
    let phone = desk("old-phone", &rooms, vec![(link_to("studio", &"f".repeat(64)), tower("studio"))]);
    let old = airband_core::join::Code { role: Role::Inviter, key: airband_core::join::OneTime::new().public(), relay: "https://relay.example".into(), name: "PC".into(), kind: ClientKind::Pc, until: 1 }.link();
    assert!(phone.pair(old).told.unwrap().contains("ran out"));
    assert!(phone.pair("airband://join?schema=airband.join%2F1&as=inviter".into()).told.is_some());
    // an inviter with no computer of his has nothing to add a device to
    let alone = desk("old-alone", &rooms, Vec::new());
    assert_eq!(alone.join_show(Role::Inviter).stage, JoinStage::Failed);
    phone.stop();
    alone.stop();
}

#[test]
fn his_clients_are_one_row_each_across_his_computers_and_disconnect_removes_exactly_its_pairings() {
    let rooms = Arc::new(Rooms::default());
    let (studio, linux) = (tower("studio"), tower("linux"));
    let client = |id: &str, name: &str, kind, device: Option<&str>, you| Client { id: id.into(), name: name.into(), kind: Some(kind), device: device.map(String::from), seen: Some(1), you, ..Client::default() };
    studio.answers::<at::Clients>(&Clients { clients: vec![client("s1", "PC", ClientKind::Pc, Some("dev-pc"), true), client("s2", "phone", ClientKind::Phone, Some("dev-phone"), false)] });
    linux.answers::<at::Clients>(&Clients { clients: vec![client("l1", "PC", ClientKind::Pc, Some("dev-pc"), true), client("l2", "iPhone", ClientKind::Phone, Some("dev-phone"), false), client("l3", "pad", ClientKind::Other, None, false)] });
    studio.answers::<at::RemoveClient>(&Done {});
    linux.answers::<at::RemoveClient>(&Done {});
    let pc = desk("clients-pc", &rooms, vec![(link_to("studio", &"1".repeat(64)), studio.clone()), (link_to("linux", &"2".repeat(64)), linux.clone())]);
    let view = pc.clients();
    let rows: Vec<(&str, &str, bool)> = view.rows.iter().map(|r| (r.name.as_str(), r.computers.as_str(), r.you)).collect();
    assert_eq!(rows.len(), 3, "{rows:?}");
    assert!(rows[0].2 && rows[0].0.starts_with("PC"), "this device first: {rows:?}");
    let phone = view.rows.iter().find(|r| r.icon == "phone").unwrap();
    assert!(phone.computers.contains("studio") && phone.computers.contains("linux"));
    let ask = phone.disconnect.clone().unwrap();
    assert!(ask.owner);
    assert!(ask.message.contains("notifications"), "the only phone: {}", ask.message);
    assert!(view.rows[0].disconnect.is_none(), "this device forgets its computers instead");
    let said = pc.disconnect_client(phone.id.clone());
    assert!(said.contains("disconnected"), "{said}");
    // each computer was asked to remove its own pairing of that row, and nothing else
    let removed = |t: &FakeTower| t.bodies.lock().unwrap().iter().filter(|(p, _)| p.ends_with("/clients/remove")).map(|(_, b)| b["id"].as_str().unwrap().to_string()).collect::<Vec<_>>();
    assert_eq!(removed(&studio), ["s2"]);
    assert_eq!(removed(&linux), ["l2"]);
    assert!(pc.disconnect_client(phone.id.clone()).contains("out of date"));
    pc.stop();
}

/// The relay out of reach for a while: the first `drops` listens fail.
struct Dropping {
    rooms: Arc<Rooms>,
    drops: std::sync::atomic::AtomicU32,
}

impl crate::desk::joining::Meet for Dropping {
    fn open(&self, relay: &str, meeting: &str, until: u64) -> Result<(), String> {
        self.rooms.open(relay, meeting, until)
    }
    fn speak(&self, relay: &str, meeting: &str, said: &str) -> Result<(), String> {
        self.rooms.speak(relay, meeting, said)
    }
    fn listen(&self, relay: &str, meeting: &str, after: u32) -> Result<Vec<String>, String> {
        let left = self.drops.load(std::sync::atomic::Ordering::SeqCst);
        if left > 0 {
            self.drops.store(left - 1, std::sync::atomic::Ordering::SeqCst);
            return Err("Couldn\u{2019}t reach airband\u{2019}s relay.".into());
        }
        self.rooms.listen(relay, meeting, after)
    }
}

/// A relay slow to open a meeting: what a busy network, or a busy computer, makes of it.
struct SlowToOpen {
    rooms: Arc<Rooms>,
}

impl crate::desk::joining::Meet for SlowToOpen {
    fn open(&self, relay: &str, meeting: &str, until: u64) -> Result<(), String> {
        thread::sleep(Duration::from_millis(300));
        self.rooms.open(relay, meeting, until)
    }
    fn speak(&self, relay: &str, meeting: &str, said: &str) -> Result<(), String> {
        self.rooms.speak(relay, meeting, said)
    }
    fn listen(&self, relay: &str, meeting: &str, after: u32) -> Result<Vec<String>, String> {
        self.rooms.listen(relay, meeting, after)
    }
}

#[test]
fn a_code_used_before_its_meeting_is_open_still_meets() {
    let rooms = Arc::new(Rooms::default());
    let studio = tower("studio");
    let meet = Arc::new(SlowToOpen { rooms: rooms.clone() });
    let pc = desk_meeting("slow-pc", meet, vec![(link_to("studio", &"8".repeat(64)), studio.clone())]);
    let phone = desk("slow-phone", &rooms, Vec::new());
    // the code is up at once, and the new device uses it at once, before the relay has opened its meeting
    let shown = pc.join_show(Role::Inviter);
    assert_eq!(phone.pair(shown.link.unwrap()).told, None);
    // its hello waits for the meeting to open: it is not told the code ran out
    let asked = until(&pc, |v| v.stage == JoinStage::Asking);
    assert_eq!(asked.code, until(&phone, |v| v.stage == JoinStage::Checking).code);
    pc.stop();
    phone.stop();
}

#[test]
fn an_invitation_waits_for_the_new_device_through_a_dropped_connection_and_stops_waiting_once_it_comes() {
    let rooms = Arc::new(Rooms::default());
    let studio = tower("studio");
    let meet = Arc::new(Dropping { rooms: rooms.clone(), drops: std::sync::atomic::AtomicU32::new(5) });
    let phone = desk_meeting("waits-phone", meet.clone(), vec![(link_to("studio", &"9".repeat(64)), studio.clone())]);
    let pc = desk("waits-pc", &rooms, Vec::new());
    let shown = phone.join_show(Role::Inviter);
    // he may leave its screen to send the link: it waits
    assert!(shown.waits && shown.stage == JoinStage::Showing);
    // the relay out of reach while he is away does not end it
    for _ in 0..500 {
        if meet.drops.load(std::sync::atomic::Ordering::SeqCst) == 0 {
            break;
        }
        thread::sleep(Duration::from_millis(10));
    }
    let still = phone.join_view().unwrap();
    assert!(still.waits && still.stage == JoinStage::Showing, "{still:?}");
    // the new device comes: it asks, with the check code and his yes behind the owner's unlock, wherever he is
    assert_eq!(pc.pair(shown.link.unwrap()).told, None);
    let asked = until(&phone, |v| v.stage == JoinStage::Asking);
    assert!(!asked.waits && asked.code.is_some() && asked.yes.is_some() && asked.owner);
    // nothing was asked of his computers before his yes
    assert_eq!(studio.asked_on::<at::AddClient>(), 0);
    // a code shown by the new device itself never waits: it is scanned in front of the screen
    assert!(!pc.join_show(Role::Joiner).waits);
    phone.stop();
    pc.stop();
}

#[test]
fn the_demo_invitation_asks_once_its_pretend_device_comes() {
    let rooms = Arc::new(Rooms::default());
    let phone = desk("demo-arrives", &rooms, Vec::new());
    phone.demo_join("inviter-showing".into());
    assert!(phone.join_view().unwrap().waits);
    phone.demo_join_arrives();
    let asked = phone.join_view().unwrap();
    assert!(asked.stage == JoinStage::Asking && !asked.waits && asked.code.is_some() && asked.owner, "{asked:?}");
    phone.stop();
}
