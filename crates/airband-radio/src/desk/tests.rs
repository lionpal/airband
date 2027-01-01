use super::*;
use airband_core::radio::SetReads;
use airband_core::ids::TeamId;

struct Quiet;
impl Microphone for Quiet {}
impl Speaker for Quiet {}
impl Screen for Quiet {
    fn told(&self, _: String) {}
    fn unplaced(&self, _: Outgoing, _: Option<String>, _: Vec<String>) {}
    fn status(&self, _: RadioStatus) {}
    fn outbox(&self, _: Vec<Outgoing>, _: Option<crate::Note>) {}
    fn hearing(&self, _: String) {}
}
impl Engine for Quiet {}
impl Typed for Quiet {}

/// What the desk shows once he looks at a team, an agent, or everyone.
pub(super) fn looked(desk: &Desk, room: Option<String>, agent: Option<String>) -> DeskView {
    desk.look(room, agent);
    // as the app draws a screen: what it shows is marked read, then it is shown
    desk.shown();
    desk.view()
}
pub(super) fn msg(id: &str, seq: u64, from: &str, group: &str, needs: bool) -> ChatMessage {
    ChatMessage { seq, id: id.into(), at: seq, his: from == "you", from: from.into(), group: group.into(), team: group.into(), room: String::new(), to: Vec::new(), to_agents: Vec::new(), needs_you: needs, fyi: false, marks: Vec::new(), stalled: false, text: id.into(), long: false, queued: false, held_there: false, seen: None, options: Vec::new(), recommended: None, multiple: false, permission: false, always: None, pictures: Vec::new(), files: Vec::new(), links: Vec::new(), agent: Some(from.into()), station: None, computer_name: None, open: needs, badge: String::new(), colour: None, read: None, own_session: false, answer_apart: false, news: false, sending: false, peer: None, writer: ChatWho::default(), reader: None, starts: if needs { Fold::Open } else { Fold::Folded }, call: None, account: None }
}
pub(super) fn station(name: &str, port: u16, agents: &[(&str, &str)], messages: Vec<ChatMessage>) -> Computer {
    let link = format!("airband://pair?url=http%3A%2F%2F127.0.0.1%3A{port}&token=t&name=Mac");
    let radio = Radio::start(link.clone(), String::new(), Arc::new(Quiet)).unwrap();
    radio.stop();
    let mut station = Computer {
        account_usage: None,
        refused: None,
        origin: Origin::Paired(link),
        radio,
        name: name.into(),
        model: String::new(),
        online: true,
        tried: true,
        answered_at: None,
        answered_wall: None,
        connected: std::time::SystemTime::now(),
        fails: 0,
        failing_since: None,
        reading: None,
        reads_failed: None,
        peer_links: Vec::new(),
        agents: agents.iter().map(|(c, g)| (c, g, c.strip_prefix(g).unwrap_or(c).trim().to_string())).map(|(c, g, number)| ChatAgent { renames: true, taking_over: None, settings: 0, archived: false, hidden: false, reports_to: None, defined_as: None, defined_id: None, builder_for: None, unstarted: false, was_working: false, gives_back: false, id: c.to_string(), callsign: c.to_string(), badge: airband_core::routing::Callsign { project: g.to_string(), number: number.clone(), named: false, with_team: false }.badge(), group: g.to_string(), team: g.to_string(), room: String::new(), number: number.clone(), number_kept: number, named: false, with_team: false, harness: "h".into(), waiting: false, state: AgentState::Working, subagents: 0, doing: None, held: false, terminal: false, ends: false, stops: None, model: None, effort: None, reaches: true, take_over: false, commands: 0, tasks: Vec::new(), team_key: None, folder_key: None, team_colour: None, active_at: None, numbered_at: None }).collect(),
        open: messages.iter().filter(|m| m.needs_you).map(|m| m.id.clone()).collect(),
        epoch: 0,
        landing: Vec::new(),
        quick: Vec::new(),
        messages,
        team_keys: HashMap::new(),
    };
    station.settle_rooms();
    station
}
#[test]
fn the_same_thing_is_never_sent_to_one_computer_twice_at_once() {
    let desk = Desk::through("", Arc::new(Watching(std::sync::atomic::AtomicBool::new(true))), |_| Arc::default());
    let computer = station("studio", 1, &[], Vec::new());
    let (id, epoch) = (computer.id(), computer.epoch);
    {
        let mut state = desk.shared.state.lock().unwrap();
        state.computers.push(computer);
        let _ = state.intents.change(|i| i.want_tools(vec!["some-tool".into()]));
    }
    use super::tell::{owed, settle};
    let first = owed(&desk.shared, IntentKind::Tools, &id, epoch, |i| &i.tools);
    let meanwhile = owed(&desk.shared, IntentKind::Tools, &id, epoch, |i| &i.tools);
    let push = owed(&desk.shared, IntentKind::Push, &id, epoch, |i| &i.push);
    settle::<Vec<String>, ()>(&desk.shared, IntentKind::Tools, &id, first.as_ref().map_or(0, |f| f.0), |i| &mut i.tools, &super::fanout::Reach::Unreachable);
    let after = owed(&desk.shared, IntentKind::Tools, &id, epoch, |i| &i.tools);
    assert!(first.is_some() && meanwhile.is_none(), "it was sent twice at once");
    assert!(push.is_none(), "nothing was wanted for push");
    assert!(after.is_some(), "one not reached is sent it again");
}

/// The room on his screen of a team (by its id) on whichever computer has it.
fn room(state: &State, team: &str) -> String {
    state.computers.iter().flat_map(|s| s.agents.iter()).find(|a| a.team == team).map(|a| a.room.clone()).unwrap()
}
fn two() -> State {
    State {
        computers: vec![
            station("mini", 1, &[("shop two", "shop"), ("backoffice login fix", "backoffice")], vec![msg("q1", 1, "shop two", "shop", true), msg("d1", 2, "backoffice login fix", "backoffice", false)]),
            station("macbook", 2, &[("ff one", "ff")], vec![msg("q2", 3, "ff one", "ff", true)]),
        ],
        ..State::default()
    }
}

pub(super) struct Watching(pub(super) std::sync::atomic::AtomicBool);
impl DeskHost for Watching {
    fn vault(&self) -> Arc<dyn crate::Vault> {
        Arc::new(crate::vault::Memory::default())
    }
    fn play(&self, _: u32, _: Vec<u8>, _: bool) -> Option<String> { None }
    fn record_start(&self, _: u32) -> bool {
        false
    }
    fn record_read(&self) -> Vec<u8> {
        Vec::new()
    }
    fn record_stop(&self) {}
    fn changed(&self) {}
    fn status(&self, _: RadioStatus) {}
    fn note(&self, _: String, _: NoteLevel) {}
    fn hearing(&self, _: String) {}
    fn words(&self, _: String, _: Vec<u32>, _: Vec<u32>) {}
    fn watching(&self) -> bool {
        self.0.load(std::sync::atomic::Ordering::SeqCst)
    }
    fn device(&self) -> HostDevice {
        HostDevice::default()
    }
    fn run_model(&self, _: String, _: String, _: ChoiceJob, _: Vec<u8>) -> Option<Vec<u8>> {
        None
    }
}

#[test]
fn a_computer_is_never_picked_for_him() {
    struct Noted(Mutex<Vec<String>>);
    impl DeskHost for Noted {
        fn vault(&self) -> Arc<dyn crate::Vault> {
            Arc::new(crate::vault::Memory::default())
        }
        fn play(&self, _: u32, _: Vec<u8>, _: bool) -> Option<String> { None }
        fn record_start(&self, _: u32) -> bool {
            false
        }
        fn record_read(&self) -> Vec<u8> {
            Vec::new()
        }
        fn record_stop(&self) {}
        fn changed(&self) {}
        fn status(&self, _: RadioStatus) {}
        fn note(&self, text: String, _: NoteLevel) {
            self.0.lock().unwrap().push(text);
        }
        fn hearing(&self, _: String) {}
        fn words(&self, _: String, _: Vec<u32>, _: Vec<u32>) {}
        fn watching(&self) -> bool {
            true
        }
        fn device(&self) -> HostDevice {
            HostDevice::default()
        }
        fn run_model(&self, _: String, _: String, _: ChoiceJob, _: Vec<u8>) -> Option<Vec<u8>> {
            None
        }
    }
    let host = Arc::new(Noted(Mutex::new(Vec::new())));
    // two computers that each have a team called shop
    let state = State { computers: vec![station("mini", 1, &[("shop two", "shop")], Vec::new()), station("macbook", 2, &[("shop one", "shop")], Vec::new())], ..State::default() };
    let desk = Desk { shared: Arc::new(Shared::new(state, host.clone(), crate::choices::Chooser::open("", HostDevice::default()), Arc::default(), crate::keys::pretend, None)), data_dir: String::new() };
    // a team of the same name on each is two rooms: a new agent goes to the computer of the room it was asked in
    let (on_mini, on_macbook) = { let s = desk.shared.state.lock().unwrap(); (s.computers[0].agents[0].room.clone(), s.computers[1].agents[0].room.clone()) };
    assert_ne!(on_mini, on_macbook);
    desk.new_agent(on_macbook, None).unwrap();
    // a room no computer has, or a bare team name: nothing happens, and what he did is answered with why
    assert_eq!(desk.new_agent("garden".into(), None), Err(RadioError::gone("team")));
    assert_eq!(desk.new_agent("shop".into(), None), Err(RadioError::gone("team")));
    let unsent = |i: usize| desk.shared.state.lock().unwrap().computers[i].radio.unsent().len();
    assert_eq!((unsent(0), unsent(1)), (0, 1));
    // a message no computer has now is told one way, whatever he does to it, and nothing goes anywhere
    let gone = || RadioError::gone("message");
    assert_eq!(desk.tap("gone".into(), Tapped::Allow), Err(gone()));
    assert_eq!(desk.answer("gone".into(), "yes".into()), Err(gone()));
    assert_eq!(desk.read_question("gone".into()), Err(gone()));
    assert_eq!(desk.full("gone".into()), Err(gone()));
    assert_eq!(desk.picture("gone".into(), "p".into()), Err(gone()));
    assert_eq!((unsent(0), unsent(1)), (0, 1));
    assert!(host.0.lock().unwrap().is_empty());
    // the same for anything else asked of a computer he did not name
    assert!(matches!(desk.station_radio(None), Err(RadioError::Told { .. })));
    // a computer this phone does not have is gone, never out of reach; one it has that is not answering is
    assert!(matches!(desk.station_radio(Some(&StationId::new("laptop"))), Err(RadioError::Told { reason }) if reason == UNPAIRED), "unknown");
    let macbook = desk.shared.state.lock().unwrap().computers[1].id();
    desk.shared.state.lock().unwrap().computers[1].online = false;
    assert!(matches!(desk.station_radio(Some(&macbook)), Err(RadioError::Offline)));
}

#[test]
fn a_button_is_sent_as_what_it_stands_for_and_never_as_words_to_be_read() {
    let host = Arc::new(Watching(std::sync::atomic::AtomicBool::new(true)));
    let mut state = two();
    state.computers[0].messages[0].options = vec!["Rewrite".into(), "Leave".into()];
    let mut opt_q = state.computers[0].messages[0].clone();
    opt_q.id = "q1b".into();
    let mut call_q = state.computers[0].messages[0].clone();
    call_q.id = "q1c".into();
    state.computers[0].messages.extend([opt_q, call_q]);
    state.computers[0].open.extend(["q1b".into(), "q1c".into()]);
    state.computers[0].agents[0].state = AgentState::Stalled;
    let desk = Desk { shared: Arc::new(Shared::new(state, host, crate::choices::Chooser::open("", HostDevice::default()), Arc::default(), crate::keys::pretend, None)), data_dir: String::new() };
    let sent = |desk: &Desk| desk.shared.state.lock().unwrap().computers[0].radio.unsent().into_iter().map(|o| (o.text, o.re, o.act, o.to)).collect::<Vec<_>>();
    let act = Some;
    // a yes to a request, a duplicate tap on the same question (ignored), an invalid option (nothing goes),
    // a valid option, and handing a question back to the agent
    desk.tap("q1".into(), Tapped::Allow).unwrap();
    desk.tap("q1".into(), Tapped::Allow).unwrap();
    desk.tap("q1b".into(), Tapped::Option { index: 7 }).unwrap();
    desk.tap("q1b".into(), Tapped::Option { index: 1 }).unwrap();
    desk.tap("q1b".into(), Tapped::Option { index: 0 }).unwrap();
    // the question handed back to the agent: it decides
    desk.tap("q1c".into(), Tapped::YourCall).unwrap();
    // a poke, and a new agent
    desk.poke(None);
    let shop = room(&desk.shared.state.lock().unwrap(), "shop");
    desk.new_agent(shop.clone(), None).unwrap();
    // words to the agent he is looking at go to it by its id, with no tag written into them
    desk.send("ship it".into(), None, Some(shop), Some("shop two".into()));
    assert_eq!(
        sent(&desk),
        vec![
            ("Allow".to_string(), Some("q1".to_string()), act(Act::Verdict { allow: true, always: false }), vec![]),
            ("Leave".to_string(), Some("q1b".to_string()), act(Act::Option { index: 1 }), vec![]),
            ("Do whatever you think is best.".to_string(), Some("q1c".to_string()), act(Act::YourCall), vec![]),
            ("Keep going.".to_string(), None, act(Act::Control { control: airband_core::routing::Control::Poke }), vec![]),
            ("New chat in shop".to_string(), None, act(Act::Launch(airband_core::radio::Launch { team: TeamId::new("shop"), tool: None, model: None, effort: None, task: String::new(), settings: Default::default(), account: None })), vec![]),
            ("ship it".to_string(), None, None, vec!["shop two".to_string()]),
        ]
    );
}

#[test]
fn words_that_only_start_with_an_at_sign_address_nobody() {
    let host = Arc::new(Watching(std::sync::atomic::AtomicBool::new(true)));
    let desk = Desk { shared: Arc::new(Shared::new(two(), host, crate::choices::Chooser::open("", HostDevice::default()), Arc::default(), crate::keys::pretend, None)), data_dir: String::new() };
    // no agent is called home: the message he picked still says who it is for
    desk.send("@home is broken".into(), Some("q2".into()), None, None);
    let sent: Vec<(String, Option<String>)> = desk.shared.state.lock().unwrap().computers[1].radio.unsent().into_iter().map(|o| (o.text, o.re)).collect();
    assert_eq!(sent, [("@home is broken".to_string(), Some("q2".to_string()))]);
}

#[test]
fn a_message_sent_again_goes_to_the_agent_picked_by_its_id() {
    let host = Arc::new(Watching(std::sync::atomic::AtomicBool::new(true)));
    let mut state = two();
    // an agent's id is not its callsign
    for a in &mut state.computers[0].agents {
        a.id = format!("id-{}", a.id);
    }
    let picked = state.computers[0].agents[1].id.clone();
    let desk = Desk { shared: Arc::new(Shared::new(state, host, crate::choices::Chooser::open("", HostDevice::default()), Arc::default(), crate::keys::pretend, None)), data_dir: String::new() };
    desk.resend("q1".into(), picked.clone()).unwrap();
    let sent: Vec<Vec<String>> = desk.shared.state.lock().unwrap().computers[0].radio.unsent().into_iter().map(|o| o.to).collect();
    assert_eq!(sent, vec![vec![picked]]);
}

#[test]
fn the_connection_record_he_can_copy_holds_nothing_said_and_nothing_secret() {
    let host = Arc::new(Watching(std::sync::atomic::AtomicBool::new(true)));
    let dir = std::env::temp_dir().join(format!("airband-record-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    // paired through a relay nobody is at, so what he says fails and is written down
    let secret = "ef".repeat(32);
    let link = format!("airband://pair?relay=http%3A%2F%2F127.0.0.1%3A9&secret={secret}&name=Mac");
    let utterance = crate::link::what_of::<airband_core::radio::wire::at::Utterance>();
    let radio = Radio::start(link.clone(), dir.display().to_string(), Arc::new(Quiet)).unwrap();
    radio.queue("the door code is 4471".into(), None, None, None);
    for _ in 0..200 {
        if radio.link.lines().iter().any(|l| matches!(l, crate::link::Line::Step(s) if s.what == utterance)) {
            break;
        }
        thread::sleep(Duration::from_millis(50));
    }
    radio.seen(&[msg("m-private-id", 1, "shop two", "shop", false)]);
    let mut state = State { computers: vec![station("mini", 1, &[], vec![msg("an agent's own words", 1, "shop two", "shop", false)])], ..State::default() };
    state.computers[0].radio = radio.clone();
    state.computers[0].origin = Origin::Paired(link);
    let desk = Desk { shared: Arc::new(Shared::new(state, host, crate::choices::Chooser::open("", HostDevice::default()), Arc::default(), crate::keys::pretend, None)), data_dir: dir.display().to_string() };
    let record = desk.diagnostics(None);
    // what is in it: which computer, each try, the way it went and how it ended, and what was told in passing and lost
    assert!(record.starts_with("airband ") && record.contains("\nmini\n"), "{record}");
    let by_relay = radio.link.lines().into_iter().find_map(|l| match l {
        crate::link::Line::Step(s) if s.what == utterance && s.way == crate::link::Way::Relay => Some(s),
        _ => None,
    });
    let by_relay = by_relay.expect("what he said was tried by the relay");
    assert_eq!(by_relay.outcome, Err(crate::link::LinkError::Unreachable(crate::link::Way::Relay)));
    assert!(record.lines().any(|l| l == by_relay.line()), "{record}");
    assert!(record.contains(&format!("told in passing and not delivered, since the app was opened: {} 1", <airband_core::radio::wire::at::Seen as airband_core::radio::wire::Endpoint>::PATH)), "{record}");
    // what is not: anything he or an agent said, an id of a message, the pairing's secret or anything made
    // from it, or an address
    let keys = Keys::derive(&secret).unwrap();
    for private in ["door code", "4471", "an agent's own words", "m-private-id", secret.as_str(), keys.channel.as_str(), keys.radio_token.as_str(), keys.pull_token.as_str(), "127.0.0.1", "http"] {
        assert!(!record.contains(private), "the record holds {private:?}: {record}");
    }
    radio.stop();
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn what_he_is_not_looking_at_stays_unread_and_is_counted() {
    let host = Arc::new(Watching(std::sync::atomic::AtomicBool::new(true)));
    let dir = std::env::temp_dir().join(format!("airband-read-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut read = ReadMarks::load(&dir.display().to_string());
    read.marks.since = 0;
    let desk = Desk { shared: Arc::new(Shared::new(State { read, ..two() }, host.clone(), crate::choices::Chooser::open("", HostDevice::default()), Arc::default(), crate::keys::pretend, None)), data_dir: dir.display().to_string() };
    let counts = |v: &DeskView| (v.unread, v.rooms.iter().map(|r| (r.name.clone(), r.unread)).collect::<Vec<_>>());
    // looking at one team: what it said is read, and the other two teams' one thing each is not
    let (shop, ff) = { let s = desk.shared.state.lock().unwrap(); (room(&s, "shop"), room(&s, "ff")) };
    let v = looked(&desk, Some(shop.clone()), None);
    assert_eq!(counts(&v), (2, vec![("backoffice".into(), 1), ("ff".into(), 1), ("shop".into(), 0)]));
    assert_eq!(v.rooms[0].members[0].unread, 1);
    // something new from the team in front of him is read as it comes; from another, it is one more
    {
        let mut state = desk.shared.state.lock().unwrap();
        state.changed();
        state.computers[0].messages.push(msg("r2", 5, "shop two", "shop", false));
        state.computers[1].messages.push(msg("r3", 6, "ff one", "ff", false));
        state.computers.iter_mut().for_each(Computer::settle_rooms);
    }
    assert_eq!(counts(&looked(&desk, Some(shop), None)).0, 3);
    // with the chat not on screen nothing is read: one agent of a team opened behind a sheet clears nothing
    host.0.store(false, std::sync::atomic::Ordering::SeqCst);
    assert_eq!(looked(&desk, Some(ff.clone()), Some("ff one".into())).unread, 3);
    host.0.store(true, std::sync::atomic::Ordering::SeqCst);
    assert_eq!(counts(&looked(&desk, Some(ff.clone()), Some("ff one".into()))), (1, vec![("backoffice".into(), 1), ("ff".into(), 0), ("shop".into(), 0)]));
    // what was read is kept on the device: a desk opened again on the same folder starts from there
    assert_eq!(ReadMarks::load(&dir.display().to_string()).marks.upto.get("ff one"), Some(&6));
    // everything at once
    assert_eq!(looked(&desk, None, None).unread, 0);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_notification_is_opened_by_the_pairing_that_sealed_it_and_no_other() {
    use airband_core::radio::{Notice, NotRead, Pushed, Withdrawn};
    let link = |secret: &str| Pairing::Relay { relay: "https://relay.example".into(), secret: secret.into() }.link("laptop", "").unwrap();
    let (mini, laptop, stranger) = (airband_core::relay::new_secret(), airband_core::relay::new_secret(), airband_core::relay::new_secret());
    let keys = Keys::derive(&laptop).unwrap();
    let seal_as = |p: &Pushed| airband_core::encode::base64(&keys.seal(Direction::Push, &serde_json::to_vec(p).unwrap()));
    let seal = |n: &Notice| seal_as(&Pushed::Show { notice: n.clone() });
    let question = Notice { id: "m1".into(), from: "shop 3".into(), agent: Some("a3".into()), badge: "S3".into(), group: "shop".into(), team: Some(TeamId::new("/work/shop")), station: "laptop".into(), text: "Rewrite or leave?".into(), kind: Some(Kind::NeedsYou), options: vec!["Rewrite".into(), "Leave".into()], permission: false, cut: false, holding: false, rev: 7, until: None, replacing: false, state: Some(airband_core::radio::AgentState::Asking), who_for: None, asking: Some(2) };
    let open = |links: Vec<String>, sealed: String, colours: HashMap<String, u8>| match open_notice(links, Some(sealed), colours) {
        NoticeOpening::Opened { notice } => Ok(notice),
        NoticeOpening::Plain { why } => Err(why),
        NoticeOpening::Withdrawn { .. } | NoticeOpening::Counted { .. } => panic!("a notification to show was taken as one that shows nothing"),
    };
    let got = open(vec![link(&mini), link(&laptop)], seal(&question), [(format!("{}//work/shop", keys.channel), 2)].into()).unwrap();
    assert_eq!(got.buttons, NoticeButtonSet::Answers);
    assert_eq!((got.title.as_str(), got.subtitle.as_str(), got.body.as_str(), got.badge.as_str(), got.colour), ("shop 3", "laptop", "Rewrite or leave?", "S3", Some(2)));
    assert_eq!((got.station.as_str(), got.message.as_str(), got.room.as_str(), got.agent.as_str(), got.question), (keys.channel.as_str(), "m1", format!("{}//work/shop", keys.channel).as_str(), "a3", true));
    // a team the phone has given no colour yet is drawn with none, not the first colour
    assert_eq!(open(vec![link(&laptop)], seal(&question), Default::default()).unwrap().colour, None);
    assert_eq!(got.options, ["Rewrite", "Leave"]);
    // what its agent is doing, as its computer says; from one that does not say, not known
    assert_eq!(got.state, Some(AgentState::Asking));
    assert_eq!(open(vec![link(&laptop)], seal(&Notice { state: None, ..question.clone() }), Default::default()).unwrap().state, None);
    // how many of its computer's agents wait on him, for the icon badge; from one that does not say, not known
    assert_eq!(got.asking, Some(2));
    assert_eq!(open(vec![link(&laptop)], seal(&Notice { asking: None, ..question.clone() }), Default::default()).unwrap().asking, None);
    // one computer: its name says nothing he does not know
    assert_eq!(open(vec![link(&laptop)], seal(&question), Default::default()).unwrap().subtitle, "");
    // a permission card offers its own two answers, not the tower's list
    let card = open(vec![link(&laptop)], seal(&Notice { permission: true, options: vec!["Allow".into(), "Deny".into()], ..question.clone() }), Default::default()).unwrap();
    assert!(card.permission && card.options.is_empty());
    assert_eq!(card.buttons, NoticeButtonSet::Permit);
    // one shown by its opening is still a request for leave, with no Allow under part of it
    let long = open(vec![link(&laptop)], seal(&Notice { permission: true, cut: true, ..question.clone() }), Default::default()).unwrap();
    assert!(long.permission);
    assert_eq!(long.buttons, NoticeButtonSet::PermitAfterReading);
    assert_eq!(open(vec![link(&laptop)], seal(&Notice { options: Vec::new(), ..question.clone() }), Default::default()).unwrap().buttons, NoticeButtonSet::Reply);
    // a request that holds an agent comes through a focus he has on; a report or a question that holds
    // nothing up does not, and one saying a request is over is quiet and offers nothing
    assert_eq!(card.level, NoticeLevel::Active, "a card the tower does not say holds an agent");
    let held = open(vec![link(&laptop)], seal(&Notice { permission: true, holding: true, ..question.clone() }), Default::default()).unwrap();
    assert_eq!((held.level, held.buttons), (NoticeLevel::TimeSensitive, NoticeButtonSet::Permit));
    let asked = open(vec![link(&laptop)], seal(&Notice { holding: true, ..question.clone() }), Default::default()).unwrap();
    assert_eq!((asked.level, asked.buttons), (NoticeLevel::TimeSensitive, NoticeButtonSet::Answers));
    assert_eq!(got.level, NoticeLevel::Active);
    let report = open(vec![link(&laptop)], seal(&Notice { kind: Some(Kind::Report), options: Vec::new(), ..question.clone() }), Default::default()).unwrap();
    assert_eq!(report.level, NoticeLevel::Active);
    // newer words for one already shown take its place quietly, even for a request that holds an agent: he
    // was woken for it once
    assert!(!got.replacing);
    for quiet in [Notice { replacing: true, ..question.clone() }, Notice { replacing: true, holding: true, permission: true, ..question.clone() }] {
        let again = open(vec![link(&laptop)], seal(&quiet), Default::default()).unwrap();
        assert_eq!((again.level, again.replacing, again.tag.clone()), (NoticeLevel::Passive, true, got.tag.clone()));
    }
    // kept under the line's tag, which the tower gave the push service too; with the line's change count, for
    // the app to follow the chat to before it shows it
    assert_eq!((got.tag.clone(), got.rev), (keys.notice_tag("m1"), 7));
    // what an older computer sends when the line is no longer news names the same tag; nothing is shown for it,
    // and the host leaves the notification it names where it is
    let why = Withdrawn::NotRead { reason: NotRead::Superseded };
    assert_eq!(open_notice(vec![link(&mini), link(&laptop)], Some(seal_as(&Pushed::Withdraw { id: "m1".into(), why, asking: None })), Default::default()), NoticeOpening::Withdrawn { message: "m1".into(), tag: got.tag.clone(), why, asking: None });
    // and says how many wait on him there now, by that computer, when it says
    let fewer = open_notice(vec![link(&mini), link(&laptop)], Some(seal_as(&Pushed::Withdraw { id: "m1".into(), why, asking: Some(1) })), Default::default());
    assert_eq!(fewer, NoticeOpening::Withdrawn { message: "m1".into(), tag: got.tag.clone(), why, asking: Some(NoticeAsking { computer: keys.channel.clone(), asking: 1 }) });
    // a count alone, by that computer: about no line
    assert_eq!(open_notice(vec![link(&mini), link(&laptop)], Some(seal_as(&Pushed::Count { asking: 2 })), Default::default()), NoticeOpening::Counted { asking: NoticeAsking { computer: keys.channel.clone(), asking: 2 } });
    // not by another pairing, not as an ordinary answer from the tower, not when it is not base64 at all: each
    // with its own reason
    assert_eq!(open(vec![link(&mini), link(&stranger)], seal(&question), Default::default()), Err(NoticeTrouble::NoPairingOpensIt));
    let answer = airband_core::encode::base64(&keys.seal(Direction::ToRadio, &serde_json::to_vec(&question).unwrap()));
    assert_eq!(open(vec![link(&laptop)], answer, Default::default()), Err(NoticeTrouble::NoPairingOpensIt));
    assert_eq!(open(vec![link(&laptop)], "not sealed".into(), Default::default()), Err(NoticeTrouble::NotSealed));
    assert_eq!(open_notice(vec![link(&laptop)], None, Default::default()), NoticeOpening::Plain { why: NoticeTrouble::NotSealed });
    assert_eq!(open(Vec::new(), seal(&question), Default::default()), Err(NoticeTrouble::NoPairings));
    // a pairing that cannot be read may have been the one: said, unless another opens it
    assert_eq!(open(vec!["not a pairing".into(), link(&stranger)], seal(&question), Default::default()), Err(NoticeTrouble::PairingUnreadable));
    assert!(open(vec!["not a pairing".into(), link(&laptop)], seal(&question), Default::default()).is_ok());
    let wrong = airband_core::encode::base64(&keys.seal(Direction::Push, b"{\"not\": 1}"));
    assert_eq!(open(vec![link(&laptop)], wrong, Default::default()), Err(NoticeTrouble::NotANotice));
    assert_eq!(station_id(&link(&laptop)).as_str(), keys.channel);
    // asked who his words are for: the agents they could be for are its buttons, likeliest first, with their
    // computers when there are two; a tap on one is his pick of that agent, sent as one
    let who = |agent: &str, name: &str, computer: &str| airband_core::radio::Candidate { agent: agent.into(), name: name.into(), badge: "S".into(), computer: computer.into() };
    let asking = Notice { id: "q-9".into(), text: "Who is that for? shop 2 or site 1.".into(), options: Vec::new(), who_for: Some(airband_core::radio::WhoFor { held: "q-9".into(), words: "move the order".into(), cut: false, candidates: vec![who("a2", "shop 2", "studio"), who("b1", "site 1", "mini")] }), ..question.clone() };
    let got = open(vec![link(&laptop)], seal(&asking), Default::default()).unwrap();
    assert_eq!(got.options, ["shop 2 on studio", "site 1 on mini"]);
    assert_eq!(got.buttons, NoticeButtonSet::Answers);
    assert_eq!(got.who_for.as_ref().map(|w| w.held.as_str()), Some("q-9"));
    let carry = Some(notice_carry(notice_carry_of(got)));
    assert_eq!(notice_response(carry.clone(), Some(notice_option_id(1)), None), NoticeResponse::WhoFor { station: keys.channel.clone(), held: "q-9".into(), agent: "b1".into(), notice: "answer-q-9".into() });
    // no button but those: a reply typed under it, or a button it did not make, does nothing here
    assert_eq!(notice_response(carry.clone(), Some(notice_option_id(2)), None), NoticeResponse::Nothing);
    assert_eq!(notice_response(carry, Some("reply".into()), Some("shop 2".into())), NoticeResponse::Nothing);
}

#[test]
fn a_message_goes_to_the_computer_that_has_who_it_is_for() {
    let mut state = two();
    // the message he is answering
    assert_eq!(pick_station(&state, "yes", Some("q2"), None, None), Some(state.computers[1].id()));
    // a tag, in every form the tower accepts
    assert_eq!(pick_station(&state, "@ff1 stop", None, None, None), Some(state.computers[1].id()));
    assert_eq!(pick_station(&state, "@ffone stop", None, None, None), Some(state.computers[1].id()));
    assert_eq!(pick_station(&state, "@shop2 go", None, None, None), Some(state.computers[0].id()));
    assert_eq!(pick_station(&state, "@backoffice ship it", None, None, None), Some(state.computers[0].id()));
    // the room or the agent he is looking at
    assert_eq!(pick_station(&state, "go", None, Some(&room(&state, "ff")), None), Some(state.computers[1].id()));
    assert_eq!(pick_station(&state, "go", None, None, Some("backoffice login fix")), Some(state.computers[0].id()));
    // nothing says, and he has not chosen a main computer: there is no answer, and he is asked
    assert_eq!(pick_station(&state, "go", None, None, None), None);
    state.read.marks.main = Some(state.computers[1].id());
    assert_eq!(pick_station(&state, "go", None, None, None), Some(state.computers[1].id()));
}

#[test]
fn a_tag_that_names_agents_on_two_computers_goes_to_both() {
    // `@all` is for every agent, whichever computer has it; not only the first in his list
    let desk = desk_of(two());
    assert_eq!(pick_station(&desk.shared.state.lock().unwrap(), "@all stop", None, None, None), None, "none of them is picked for him");
    desk.send("@all stop".into(), None, None, None);
    let sent = |i: usize| desk.shared.state.lock().unwrap().computers[i].radio.unsent().into_iter().map(|o| o.text).collect::<Vec<_>>();
    assert_eq!((sent(0), sent(1)), (vec!["@all stop".to_string()], vec!["@all stop".to_string()]));
    // one computer tagged is still that one alone
    desk.send("@ff1 go".into(), None, None, None);
    assert_eq!((sent(0).len(), sent(1).len()), (1, 2));
}

#[test]
fn his_words_sent_to_two_computers_are_one_line_in_his_chat() {
    // `@all` goes to each computer, and he said it once: one line, on its way and once it is in the chat
    let desk = desk_of(two());
    desk.send("@all stop".into(), None, None, None);
    let ids = |i: usize| desk.shared.state.lock().unwrap().computers[i].radio.unsent().into_iter().map(|o| o.id).collect::<Vec<_>>();
    let (mini, macbook) = (ids(0), ids(1));
    assert_eq!(mini, macbook, "the copies are not one line");
    let id = mini[0].clone();
    let on_way = desk.view();
    assert_eq!(on_way.feed.iter().filter(|m| m.his && m.text == "@all stop").count(), 1, "on its way twice");
    assert!(on_way.feed.iter().any(|m| m.id == id && m.sending) && on_way.sending.is_empty());
    // each computer's chat now has it, under the one id: one line in the feed, and nothing still on its way
    {
        let mut state = desk.shared.state.lock().unwrap();
        state.changed();
        for (i, c) in state.computers.iter_mut().enumerate() {
            c.messages.push(ChatMessage { text: "@all stop".into(), ..msg(&id, 10 + i as u64, "you", "", false) });
        }
    }
    let view = looked(&desk, None, None);
    assert_eq!(view.feed.iter().filter(|m| m.his && m.text == "@all stop").count(), 1, "his line is in the chat twice");
    assert!(view.sending.is_empty() && view.feed.iter().all(|m| !m.sending), "a line in the chat is still shown on its way");
    // in the chat from one computer and still on its way to the other: still the one line
    desk.shared.state.lock().unwrap().changing().computers[1].messages.retain(|m| m.id != id);
    let view = desk.view();
    assert_eq!(view.feed.iter().filter(|m| m.his && m.text == "@all stop").count() + view.sending.len(), 1);
}

#[test]
fn an_answer_on_its_way_and_the_question_it_answers_change_together() {
    let desk = desk_of(two());
    let radio = desk.shared.state.lock().unwrap().computers[0].radio.clone();
    assert!(desk.view().feed.iter().any(|m| m.id == "q1" && m.open));
    // his answer is on its way and nothing else has been marked yet: the question is answered all the same,
    // in the same view that first has his answer
    radio.queue_as(Outgoing { re: Some("q1".into()), ..Outgoing::of("Allow".into()) }, Carry::Nothing);
    let view = desk.view();
    assert!(view.feed.iter().any(|m| m.id == "q1" && !m.open));
    assert!(view.feed.last().is_some_and(|m| m.sending && m.text == "Allow"));
}

#[test]
fn what_he_sends_is_one_line_with_one_id_from_on_its_way_to_read() {
    let desk = desk_of(two());
    desk.look(None, Some("shop two".into()));
    desk.send("ship it".into(), None, None, Some("shop two".into()));
    let id = desk.shared.state.lock().unwrap().computers[0].radio.unsent()[0].id.clone();
    // on its way: his line, at the end of the chat, to the agent it is for, as the chat will have it
    let view = desk.view();
    let line = view.feed.last().unwrap().clone();
    assert_eq!((line.id.as_str(), line.his, line.sending, line.text.as_str()), (id.as_str(), true, true, "ship it"));
    assert_eq!(line.to_agents, ["shop two"]);
    assert_eq!(view.latest, Some(DeskLatest { message: id.clone(), read_at: None, sending: true }));
    assert!(view.sending.is_empty(), "shown twice: in the chat and on its way");
    // it is handed over, and his computer's chat has it: the same line, by the same id, and only once
    {
        let mut state = desk.shared.state.lock().unwrap();
        state.changed();
        let o = state.computers[0].radio.unsent()[0].clone();
        state.computers[0].radio.store.change(|s| s.outbox.retain(|x| x.id != o.id));
        state.computers[0].landing.push((o, std::time::Instant::now()));
        state.computers[0].messages.push(ChatMessage { text: "ship it".into(), to: vec!["shop two".into()], to_agents: vec!["shop two".into()], ..msg(&id, 50, "you", "", false) });
    }
    let view = desk.view();
    assert_eq!(view.feed.iter().filter(|m| m.id == id).count(), 1, "the chat's own line came as a second one");
    assert_eq!(view.feed.last().map(|m| (m.id.as_str(), m.sending)), Some((id.as_str(), false)));
    assert_eq!(view.latest, Some(DeskLatest { message: id.clone(), read_at: None, sending: false }));
    // read: still the one line, and only what is under it says so
    desk.shared.state.lock().unwrap().changing().computers[0].messages.iter_mut().filter(|m| m.id == id).for_each(|m| m.seen = Some(77));
    assert_eq!(desk.view().latest, Some(DeskLatest { message: id, read_at: Some(77), sending: false }));
}

#[test]
fn waiting_is_what_is_open_and_not_just_answered() {
    let mut state = two();
    assert!(state.is_open("q1") && state.is_open("q2") && !state.is_open("d1"));
    state.answered.insert("q1".into());
    assert!(!state.is_open("q1"));
    // labelled with its computer, by its id, because there are two
    let (mini, macbook) = (state.computers[0].id().to_string(), state.computers[1].id().to_string());
    assert_eq!(state.merged().iter().map(|m| (m.id.clone(), m.station.clone())).collect::<Vec<_>>(), [("q1".into(), Some(mini.clone())), ("d1".into(), Some(mini)), ("q2".into(), Some(macbook))]);
}

#[test]
fn teams_on_two_computers_get_different_colours_that_last() {
    let dir = std::env::temp_dir().join(format!("airband-colours-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut colours = super::colours::Colours::open(dir.to_str().unwrap(), 6);
    // a team called shop on each of two computers: two rooms, by computer and team id, each its own colour
    let _ = colours.see(["mini//w/shop".to_string(), "mini//w/shop".to_string()]).map(|s| s.write(crate::engines::DeviceKind::Phone));
    let _ = colours.see(["laptop//w/shop".to_string()]).map(|s| s.write(crate::engines::DeviceKind::Phone));
    assert_ne!(colours.of("mini//w/shop"), colours.of("laptop//w/shop"));
    // a room not seen yet has none
    assert_eq!(colours.of("laptop//w/garden"), None);
    // renaming a team changes neither its room nor its colour, which last
    assert_eq!(super::colours::Colours::open(dir.to_str().unwrap(), 6).of("laptop//w/shop"), colours.of("laptop//w/shop"));
    assert_eq!(super::colours::Colours::open(dir.to_str().unwrap(), 6).of("mini//w/shop"), colours.of("mini//w/shop"));
    let _ = std::fs::remove_dir_all(&dir);
}

fn desk_of(state: State) -> Desk {
    let host = Arc::new(Watching(std::sync::atomic::AtomicBool::new(true)));
    Desk { shared: Arc::new(Shared::new(state, host, crate::choices::Chooser::open("", HostDevice::default()), Arc::default(), crate::keys::pretend, None)), data_dir: String::new() }
}

#[test]
fn an_old_line_he_found_is_shown_with_what_was_said_around_it_before_the_newest() {
    let lines = (1..=120).map(|n| msg(&format!("m{n}"), n, "shop one", "shop", false)).collect();
    let computer = station("mini", 1, &[("shop one", "shop")], lines);
    let at = computer.id();
    let desk = desk_of(State { computers: vec![computer], ..State::default() });
    let newest = looked(&desk, None, Some("shop one".into()));
    assert_eq!((newest.feed.first().map(|m| m.id.as_str()), newest.feed.len()), (Some("m41"), 80));
    {
        let mut state = desk.shared.state.lock().unwrap();
        state.opening = Some(super::opening::Opening::found(at.clone(), "m20".into(), "shop one".into(), 20));
        state.changed();
    }
    let ids: Vec<String> = desk.view().feed.into_iter().map(|m| m.id).collect();
    // the 15 before it, it, and the 15 after it, then the newest: nothing of what was said between
    let want: Vec<String> = (5..=35).chain(41..=120).map(|n| format!("m{n}")).collect();
    assert_eq!(ids, want);
    assert_eq!(desk.view().opening.map(|o| o.state), Some(crate::desk::OpeningState::Here));
    // one near the newest runs into them, and no line is there twice
    {
        let mut state = desk.shared.state.lock().unwrap();
        state.opening = Some(super::opening::Opening::found(at, "m38".into(), "shop one".into(), 38));
        state.changed();
    }
    let ids: Vec<String> = desk.view().feed.into_iter().map(|m| m.id).collect();
    assert_eq!(ids, (23..=120).map(|n| format!("m{n}")).collect::<Vec<_>>());
}

#[test]
fn while_he_reads_back_no_line_leaves_the_top_of_the_chat() {
    let lines = (1..=120).map(|n| msg(&format!("m{n}"), n, "shop one", "shop", false)).collect();
    let desk = desk_of(State { computers: vec![station("mini", 1, &[("shop one", "shop")], lines)], ..State::default() });
    let ends = |desk: &Desk| {
        let feed = desk.view().feed;
        (feed[0].id.to_string(), feed[feed.len() - 1].id.to_string(), feed.len())
    };
    assert_eq!(ends(&desk), ("m41".into(), "m120".into(), 80));
    // he scrolls back, and ten more lines come: they are after the ones he had, which all stay
    desk.reading_back(Some("m120".into()));
    {
        let mut state = desk.shared.state.lock().unwrap();
        state.computers[0].messages.extend((121..=130).map(|n| msg(&format!("m{n}"), n, "shop one", "shop", false)));
        state.changed();
    }
    assert_eq!(ends(&desk), ("m41".into(), "m130".into(), 90));
    // back at the end, the chat is its newest lines again
    desk.reading_back(None);
    assert_eq!(ends(&desk), ("m51".into(), "m130".into(), 80));
}

#[test]
fn what_still_waits_on_him_stays_in_the_chat_however_much_was_said_since() {
    // an agent asked, and a hundred lines of another's followed: its question is no longer among the newest
    let mut lines = vec![msg("q1", 1, "shop two", "shop", true)];
    lines.extend((2..=120).map(|n| msg(&format!("m{n}"), n, "shop one", "shop", false)));
    let computer = station("mini", 1, &[("shop one", "shop"), ("shop two", "shop")], lines);
    let desk = desk_of(State { computers: vec![computer], ..State::default() });
    let view = desk.view();
    assert!(view.feed[0].id == "q1" && view.feed[0].open && view.feed[1].id == "m41" && view.feed.len() == 81, "the question is first, then the newest");
    // answered or put away, it is a line like any other, and too old to be among those shown
    {
        let mut state = desk.shared.state.lock().unwrap();
        state.computers[0].open.clear();
        state.changed();
    }
    assert_eq!(desk.view().feed.first().map(|m| m.id.clone()).as_deref(), Some("m41"));
}

#[test]
fn a_long_message_whose_whole_cannot_be_fetched_is_not_sent_again_as_its_opening() {
    let mut state = two();
    state.computers[0].messages[0].long = true;
    let picked = state.computers[0].agents[1].id.clone();
    let desk = desk_of(state);
    // the test computers answer nothing: the whole cannot be fetched, so nothing goes and he is told why
    assert!(desk.resend("q1".into(), picked.clone()).is_err());
    assert!(desk.shared.state.lock().unwrap().computers[0].radio.unsent().is_empty());
    // a message or an agent no computer has is said as gone
    assert_eq!(desk.resend("nope".into(), picked).err(), Some(RadioError::gone("message")));
    assert_eq!(desk.resend("q1".into(), "nobody".into()).err(), Some(RadioError::gone("agent")));
}

#[test]
fn words_sent_again_go_to_the_agent_he_picked_whatever_tag_they_start_with() {
    let mut state = two();
    // what he first said tagged the agent on the other computer
    state.computers[0].messages[0].text = "@ff1 stop that".into();
    let picked = state.computers[0].agents[1].id.clone();
    let desk = desk_of(state);
    desk.resend("q1".into(), picked.clone()).unwrap();
    let state = desk.shared.state.lock().unwrap();
    let here: Vec<Vec<String>> = state.computers[0].radio.unsent().into_iter().map(|o| o.to).collect();
    assert_eq!(here, vec![vec![picked]]);
    assert!(state.computers[1].radio.unsent().is_empty());
}

#[test]
fn unplaced_words_he_places_keep_the_files_they_took() {
    let mut state = two();
    let mut message = Outgoing::new("u1".into(), "look at this".into(), None, None, None, vec!["f1".into()], Vec::new());
    message.label = None;
    state.asking = Some(Asking { message, guesses: Vec::new(), all: false, at: state.computers[0].id() });
    let agent = state.computers[0].agents[0].id.clone();
    let desk = desk_of(state);
    desk.choose(agent);
    let sent: Vec<Vec<String>> = desk.shared.state.lock().unwrap().computers[0].radio.unsent().into_iter().map(|o| o.attachments).collect();
    assert_eq!(sent, vec![vec!["f1".to_string()]]);
}

#[test]
fn a_tapped_answer_kept_for_later_is_still_what_the_button_stood_for() {
    // nobody is at this address: the answer cannot go now and is kept
    let radio = Radio::start("airband://pair?url=http%3A%2F%2F127.0.0.1%3A9&token=t&name=Mac".into(), String::new(), Arc::new(Quiet)).unwrap();
    radio.stop();
    let act = Act::Option { index: 1 };
    assert!(matches!(radio.answer_now("Leave".into(), "q1".into(), Some(act.clone())), AnswerOutcome::KeptForLater { .. }));
    let kept: Vec<(Option<String>, Option<Act>)> = radio.unsent().into_iter().map(|o| (o.re, o.act)).collect();
    assert_eq!(kept, [(Some("q1".to_string()), Some(act))]);
}

/// A computer on this machine that answers every request with 200 and `body`. Its port.
fn tower_answering(body: &'static str) -> u16 {
    tower_saying(200, body)
}
fn temp_dir(what: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("airband-{what}-{}", random_hex(4)));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}
fn kept_reads(dir: &std::path::Path) -> serde_json::Value {
    serde_json::from_slice::<serde_json::Value>(&std::fs::read(dir.join("choices.json")).unwrap()).unwrap()["reads"].clone()
}

#[test]
fn a_summary_choice_made_offline_waits_for_every_computer() {
    let dir = temp_dir("reads");
    std::fs::write(dir.join("choices.json"), r#"{"reads":{"rev":1,"wanted":{"id":"fixture-reader","offer":"fixture-offer","his":true}}}"#).unwrap();
    let state = State { computers: vec![station("mini", tower_answering(r#"{"reads":"Fixture reader","offers":[{"provider":"fixture-reader","offer":"fixture-offer","label":"Fixture reader","key":true,"has_key":true}]}"#), &[], vec![]), station("laptop", 9, &[], vec![])], ..State::default() };
    let (mini, epoch) = (state.computers[0].id(), state.computers[0].epoch);
    let host = Arc::new(Watching(std::sync::atomic::AtomicBool::new(true)));
    let shared = Shared::new(state, host, crate::choices::Chooser::open(dir.to_str().unwrap(), HostDevice::default()), Arc::default(), crate::keys::pretend, None);
    crate::choices::tell_reads(&shared, &mini, epoch, true);
    // the first computer has it, and it still waits for the other
    let ids: Vec<String> = shared.state.lock().unwrap().computers.iter().map(|s| s.id().to_string()).collect();
    let per = kept_reads(&dir)["per"].clone();
    assert_eq!((per[ids[0].as_str()]["state"].clone(), per.get(&ids[1]).cloned()), (serde_json::json!("done"), None), "{per}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn when_one_computer_refuses_the_others_are_still_asked() {
    let laptop = station("laptop", tower_saying(409, r#"{"refusal":"told","reason":"That service is not offered here."}"#), &[], vec![]);
    let mini = station("mini", tower_answering(r#"{"reads":"Fixture reader"}"#), &[], vec![]);
    let wanted = SetReads { kind: "fixture-reader".into(), offer: "fixture-offer".into(), key: String::new(), set: Default::default() };
    let targets = vec![(laptop.id(), laptop.radio.clone()), (mini.id(), mini.radio.clone())];
    let per = super::fan_out(targets, |radio| super::Reach::of(radio.set_reads(&wanted)));
    assert_eq!(per[&mini.id()], super::Reach::Done(()));
    assert_eq!(per[&laptop.id()], super::Reach::Refused("That service is not offered here.".into()));
}

/// A desk with these computers, keeping its choices in `dir`, where his summary service is offered with its
/// key kept on the main computer.
fn desk_choosing(dir: &std::path::Path, computers: Vec<Computer>, reads: serde_json::Value) -> Desk {
    let offered = serde_json::json!({ "reads": reads, "offered": { "offers": [{ "provider": "fixture-reader", "offer": "fixture-offer", "label": "Fixture reader", "key": true, "has_key": true, "key_name": "API key", "preferred": true }] } });
    std::fs::write(dir.join("choices.json"), offered.to_string()).unwrap();
    let host = Arc::new(Watching(std::sync::atomic::AtomicBool::new(true)));
    Desk { shared: Arc::new(Shared::new(State { computers, ..State::default() }, host, crate::choices::Chooser::open(dir.to_str().unwrap(), HostDevice::default()), Arc::default(), crate::keys::pretend, None)), data_dir: String::new() }
}

#[test]
fn a_summary_choice_some_computers_took_is_remembered_as_taken_there() {
    let dir = temp_dir("partly");
    let mini = station("mini", tower_answering(r#"{"reads":"Fixture reader","offers":[{"provider":"fixture-reader","offer":"fixture-offer","label":"Fixture reader","key":true,"has_key":true}]}"#), &[], vec![]);
    let laptop = station("laptop", tower_saying(409, r#"{"refusal":"told","reason":"Enter your API key."}"#), &[], vec![]);
    let away = station("away", 9, &[], vec![]);
    let ids = [mini.id(), laptop.id()];
    let desk = desk_choosing(&dir, vec![mini, laptop, away], serde_json::Value::Null);
    desk.shared.state.lock().unwrap().computers[2].online = false;
    desk.shared.state.lock().unwrap().read.marks.main = Some(ids[0].clone());
    let id = desk.choices(ChoiceJob::Reads).into_iter().find(|c| c.provider == "fixture-reader").map(|c| c.id).unwrap();
    let chose = desk.choose_for(ChoiceJob::Reads, id, None, HashMap::new(), false);
    assert!(chose.is_ok(), "{chose:?}");
    // mini has it, laptop said no and is not asked again, and it still waits for the one away
    let per = kept_reads(&dir)["per"].clone();
    assert_eq!(per[ids[0].as_str()], serde_json::json!({ "state": "done" }), "{per}");
    // laptop's own no, in its words
    assert_eq!(per[ids[1].as_str()], serde_json::json!({ "state": "refused", "reason": "Enter your API key." }), "{per}");
    // and he sees laptop's no, by its name, with why
    let view = looked(&desk, None, None);
    let lines: Vec<(String, DeskDelivery)> = view.intents.iter().filter(|i| i.kind == IntentKind::Reads).flat_map(|i| i.computers.iter().map(|c| (c.name.clone(), c.state.clone()))).collect();
    assert_eq!(lines, [("laptop".to_string(), DeskDelivery::Refused { reason: "Enter your API key.".into() }), ("away".to_string(), DeskDelivery::Waiting)]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_computer_that_refuses_a_waiting_summary_choice_does_not_cancel_it_for_the_others() {
    let dir = temp_dir("refused-one");
    let laptop = station("laptop", tower_saying(409, r#"{"refusal":"told","reason":"Enter your API key."}"#), &[], vec![]);
    let mini = station("mini", 9, &[], vec![]);
    let (laptop_id, laptop_epoch, mini_id) = (laptop.id(), laptop.epoch, mini.id());
    let desk = desk_choosing(&dir, vec![laptop, mini], serde_json::json!({ "rev": 1, "wanted": { "id": "fixture-reader", "offer": "fixture-offer", "his": true } }));
    crate::choices::tell_reads(&desk.shared, &laptop_id, laptop_epoch, true);
    // still waiting for mini
    let reads = kept_reads(&dir);
    assert_eq!(reads["wanted"]["id"], "fixture-reader", "{reads}");
    assert!(reads["per"].get(mini_id.as_str()).is_none(), "{reads}");
    let _ = std::fs::remove_dir_all(&dir);
}
#[test]
fn a_summary_service_whose_key_his_computer_keeps_is_chosen_with_no_key_on_the_phone() {
    let dir = temp_dir("kept-there");
    let offered = serde_json::json!({ "offered": { "offers": [{ "provider": "fixture-reader", "offer": "fixture-offer", "label": "Fixture reader", "key": true, "has_key": true, "key_name": "API key", "preferred": true }] } });
    std::fs::write(dir.join("choices.json"), offered.to_string()).unwrap();
    let state = State { computers: vec![station("mini", tower_answering(r#"{"reads":"Fixture reader","offers":[{"provider":"fixture-reader","offer":"fixture-offer","label":"Fixture reader","key":true,"has_key":true}]}"#), &[], vec![])], ..State::default() };
    let host = Arc::new(Watching(std::sync::atomic::AtomicBool::new(true)));
    let desk = Desk { shared: Arc::new(Shared::new(state, host, crate::choices::Chooser::open(dir.to_str().unwrap(), HostDevice::default()), Arc::default(), crate::keys::pretend, None)), data_dir: String::new() };
    let id = desk.choices(ChoiceJob::Reads).into_iter().find(|c| c.provider == "fixture-reader").map(|c| c.id).unwrap();
    let chose = desk.choose_for(ChoiceJob::Reads, id, None, HashMap::new(), false);
    assert!(chose.is_ok(), "{chose:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A computer on this machine that answers every request with 200 and `body` after `after`, keeping the first
/// line of each request it was asked.
fn tower_answering_after(body: &'static str, after: Duration) -> (u16, Arc<Mutex<Vec<String>>>) {
    use std::io::Write;
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let asked = Arc::new(Mutex::new(Vec::new()));
    let kept = asked.clone();
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let kept = kept.clone();
            thread::spawn(move || {
                let Some(line) = whole_request(&mut stream) else { return };
                kept.lock().unwrap().push(line);
                thread::sleep(after);
                let _ = stream.write_all(format!("HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}", body.len()).as_bytes());
            });
        }
    });
    (port, asked)
}

#[test]
fn a_summary_choice_he_makes_as_his_computer_is_reached_is_sent_to_it_once() {
    let dir = temp_dir("reads-once");
    // a computer that takes a moment over each request, as one trying a choice with a real call does
    let (port, asked) = tower_answering_after(r#"{"reads":"Fixture reader","offers":[{"provider":"fixture-reader","offer":"fixture-offer","label":"Fixture reader","key":true,"has_key":true}]}"#, Duration::from_millis(300));
    let mini = station("mini", port, &[], vec![]);
    let (mini_id, epoch) = (mini.id(), mini.epoch);
    // the same choice was made before, while it was away: it is still owed it
    let desk = Arc::new(desk_choosing(&dir, vec![mini], serde_json::json!({ "rev": 1, "wanted": { "id": "fixture-reader", "offer": "fixture-offer", "his": true } })));
    let id = desk.choices(ChoiceJob::Reads).into_iter().find(|c| c.provider == "fixture-reader").map(|c| c.id).unwrap();
    let choosing = desk.clone();
    let chose = thread::spawn(move || choosing.choose_for(ChoiceJob::Reads, id, None, HashMap::new(), false));
    thread::sleep(Duration::from_millis(100));
    // the computer is reached meanwhile, as following it finds it there again
    crate::choices::tell_reads(&desk.shared, &mini_id, epoch, true);
    assert!(chose.join().unwrap().is_ok());
    let reads = crate::link::what_of::<airband_core::radio::wire::at::Reads>();
    let sets = asked.lock().unwrap().iter().filter(|l| l.starts_with(&reads)).count();
    assert_eq!(sets, 1, "{:?}", asked.lock().unwrap());
    // and it is kept as taken there: not sent again on the next round
    assert_eq!(kept_reads(&dir)["per"][mini_id.as_str()], serde_json::json!({ "state": "done" }));
    crate::choices::tell_reads(&desk.shared, &mini_id, epoch, false);
    assert_eq!(asked.lock().unwrap().iter().filter(|l| l.starts_with(&reads)).count(), 1);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_new_team_colour_counts_only_teams_on_his_screen() {
    let dir = temp_dir("colours");
    // six rooms kept from before, gone now, each with its own colour but the last
    let gone: std::collections::BTreeMap<String, u8> = (0..5u8).map(|c| (format!("old//w/{c}"), c)).collect();
    std::fs::write(dir.join("colours.json"), serde_json::to_string(&gone).unwrap()).unwrap();
    let mut colours = super::colours::Colours::open(dir.to_str().unwrap(), 6);
    let _ = colours.see(["mini//w/shop".to_string()]).map(|s| s.write(crate::engines::DeviceKind::Phone));
    let _ = colours.see(["mini//w/garden".to_string()]).map(|s| s.write(crate::engines::DeviceKind::Phone));
    // nothing on his screen has a colour yet: the first two are the first two colours
    assert_eq!((colours.of("mini//w/shop"), colours.of("mini//w/garden")), (Some(0), Some(1)));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn lines_kept_on_the_phone_are_in_their_room_before_any_computer_answers() {
    let dir = temp_dir("kept-lines");
    // nobody is at this address
    let link = "airband://pair?url=http%3A%2F%2F127.0.0.1%3A9&token=t&name=Mac".to_string();
    let saved = serde_json::json!({ "history": [{ "seq": 1, "id": "m1", "at": 1, "from": "shop two", "group": "shop", "team": "shop", "text": "done" }], "outbox": [], "after": 1 });
    let folder = dir.join(super::folder(&link));
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("radio.json"), saved.to_string()).unwrap();
    let desk = Desk::alone(dir.to_str().unwrap(), Arc::new(Watching(std::sync::atomic::AtomicBool::new(true))));
    desk.set_links(vec![link]);
    let state = desk.shared.state.lock().unwrap();
    let rooms: Vec<String> = state.computers[0].messages.iter().map(|m| m.room.clone()).collect();
    assert_eq!(rooms, [room_id(&state.computers[0].id(), "shop")]);
    drop(state);
    desk.shared.state.lock().unwrap().computers.iter().for_each(|s| s.radio.stop());
    let _ = std::fs::remove_dir_all(&dir);
}

/// A radio host that keeps what it was told.
struct Telling(Mutex<Vec<String>>);
impl Microphone for Telling {}
impl Speaker for Telling {}
impl Screen for Telling {
    fn told(&self, text: String) {
        self.0.lock().unwrap().push(text);
    }
    fn unplaced(&self, _: Outgoing, _: Option<String>, _: Vec<String>) {}
    fn status(&self, _: RadioStatus) {}
    fn outbox(&self, _: Vec<Outgoing>, _: Option<crate::Note>) {}
    fn hearing(&self, _: String) {}
}
impl Engine for Telling {}
impl Typed for Telling {}

/// A service of the catalogue's that speaks, by its provider's id and its offer's.
fn voice_row() -> (String, String) {
    airband_core::providers::in_order(airband_core::providers::Job::Voice).into_iter().next().map(|(p, o)| (p.id.clone(), o.id.clone())).expect("a row that speaks")
}

#[test]
fn a_message_that_cannot_be_fetched_to_read_aloud_says_why() {
    let host = Arc::new(Telling(Mutex::new(Vec::new())));
    let radio = Radio::start("airband://pair?url=http%3A%2F%2F127.0.0.1%3A9&token=t&name=Mac".into(), String::new(), host.clone()).unwrap();
    radio.stop();
    // a voice is chosen, so it is the fetching that fails
    radio.senses.mouth.set(Some(crate::mouth::Own::Service(crate::services::service_of(&voice_row().0, &voice_row().1, "k", HashMap::new()))));
    assert!(!radio.read_question("m1"));
    assert_eq!(host.0.lock().unwrap().as_slice(), ["That could not be read aloud. Can\u{2019}t reach your computer."]);
}

// Unix only: it makes the folder unwritable by its permission bits
#[cfg(unix)]
#[test]
fn what_he_said_that_the_phone_could_not_keep_is_told_once() {
    let dir = temp_dir("unkept");
    let host = Arc::new(Telling(Mutex::new(Vec::new())));
    let radio = Radio::start("airband://pair?url=http%3A%2F%2F127.0.0.1%3A9&token=t&name=Mac".into(), dir.display().to_string(), host.clone()).unwrap();
    radio.stop();
    // the folder the chat is kept in can no longer be written
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o555)).unwrap();
    radio.queue("one".into(), None, None, None);
    radio.queue("two".into(), None, None, None);
    let unkept = format!("{} {}", crate::kept::Unkept::NotAllowed.said(crate::engines::DeviceKind::Phone), crate::store::lost(true, false));
    let told: Vec<String> = host.0.lock().unwrap().iter().filter(|t| **t == unkept).cloned().collect();
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(told.len(), 1, "{told:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_computer_is_chosen_as_main_by_its_id() {
    let desk = desk_of(two());
    let shown = looked(&desk, None, None).stations;
    desk.set_main_computer(shown[1].id.clone());
    let main = desk.shared.state.lock().unwrap().main().map(Computer::id);
    assert_eq!(main, Some(StationId::new(shown[1].id.as_str())));
    assert_eq!(looked(&desk, None, None).main_computer, Some(shown[1].id.clone()));
}

#[test]
fn what_he_attached_and_the_question_he_was_asked_outlive_a_reconnect() {
    let desk = desk_of(State::default());
    desk.set_links(vec!["airband://pair?url=http%3A%2F%2F127.0.0.1%3A9&token=t&name=Mac".into()]);
    let radio = desk.shared.state.lock().unwrap().computers[0].radio.clone();
    radio.arm("f1".into());
    radio.session.asked(&Reply { question: Some(airband_core::ids::QuestionId::new("q1")), ..Reply::default() });
    desk.reconnect();
    let radio = desk.shared.state.lock().unwrap().computers[0].radio.clone();
    assert_eq!(radio.armed(), ["f1"]);
    assert_eq!(radio.session.take_question().as_deref(), Some("q1"));
    desk.stop();
}

#[test]
fn each_computer_is_called_what_its_link_says_from_the_moment_it_is_paired_and_then_what_it_last_said() {
    let dir = temp_dir("names");
    let link = |n: &str, name: &str| format!("airband://pair?url=http%3A%2F%2F127.0.0.1%3A9&token=t{n}&name={name}");
    let (studio, laptop) = (link("1", "Studio%20Mac"), link("2", "Laptop"));
    let host = Arc::new(Watching(std::sync::atomic::AtomicBool::new(true)));
    let first = Desk::open(dir.display().to_string(), host.clone());
    // neither has answered yet: each is called what its link says, never a made-up label
    assert_eq!(first.set_links(vec![studio.clone(), laptop.clone()]).links.len(), 2);
    let names = |desk: &Desk| looked(desk, None, None).stations.into_iter().map(|c| c.name).collect::<Vec<_>>();
    assert_eq!(names(&first), ["Studio Mac", "Laptop"]);
    // the name it last said is kept on the phone, and outlives the app
    first.shared.state.lock().unwrap().computers[0].radio.store.change(|s| s.computer = "Studio".into());
    first.stop();
    let again = Desk::open(dir.display().to_string(), host);
    again.set_links(vec![studio, laptop]);
    assert_eq!(names(&again), ["Studio", "Laptop"]);
    // links that do not say what their computer is called are not taken, and he is told how many, to pair again
    let nameless = |n: &str| format!("airband://pair?url=http%3A%2F%2F127.0.0.1%3A9&token=t{n}");
    let paired = again.set_links(vec![nameless("3")]);
    assert!(paired.links.is_empty());
    assert_eq!(paired.unread, unread_links(1, DeviceKind::Phone));
    assert_eq!(again.set_links(vec![nameless("4"), nameless("5")]).unread, unread_links(2, DeviceKind::Phone));
    assert!(unread_links(2, DeviceKind::Phone).is_some_and(|n| n.starts_with('2')) && unread_links(0, DeviceKind::Phone).is_none());
    again.stop();
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn what_he_sent_that_has_not_gone_is_still_shown_after_the_app_opens_again() {
    let dir = temp_dir("unsent");
    let link = "airband://pair?url=http%3A%2F%2F127.0.0.1%3A9&token=t&name=Mac".to_string();
    let host = Arc::new(Watching(std::sync::atomic::AtomicBool::new(true)));
    let first = Desk::open(dir.display().to_string(), host.clone());
    first.set_links(vec![link.clone()]);
    first.send("hello".into(), None, None, None);
    first.stop();
    let again = Desk::open(dir.display().to_string(), host);
    again.set_links(vec![link]);
    let shown: Vec<String> = looked(&again, None, None).feed.into_iter().filter(|m| m.sending).map(|m| m.text).collect();
    again.stop();
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(shown, ["hello"]);
}

#[test]
fn files_on_a_computer_he_unpaired_are_not_sent_with_words_to_the_one_now_in_its_place() {
    let state = two();
    let mini = state.computers[0].id();
    let macbook_link = state.computers[1].origin.link().unwrap().to_string();
    let desk = desk_of(state);
    desk.shared.state.lock().unwrap().uploads.push(Upload { shown: DeskUpload { id: "f1".into(), name: "a.png".into(), sent: 1, total: 1, state: UploadState::Ready, why: None, part: None, look: None }, station: mini, message: None, dropped: Arc::default(), file_path: String::new(), name: "a.png".into(), look: None });
    // he unpairs the first computer: the second is now the only one
    desk.set_links(vec![macbook_link]);
    desk.send("hi".into(), None, None, None);
    let state = desk.shared.state.lock().unwrap();
    let sent: Vec<(String, Vec<String>)> = state.computers[0].radio.unsent().into_iter().map(|o| (o.text, o.attachments)).collect();
    assert_eq!(sent, [("hi".to_string(), Vec::<String>::new())]);
    assert!(state.uploads.is_empty());
}

#[test]
fn a_button_a_poke_or_words_sent_on_leave_his_files_and_his_question_for_his_own_next_words() {
    let state = two();
    let agent = state.computers[0].agents[0].id.clone();
    let radio = state.computers[0].radio.clone();
    let desk = desk_of(state);
    radio.arm("f1".into());
    radio.session.asked(&Reply { question: Some(airband_core::ids::QuestionId::new("q9")), ..Reply::default() });
    desk.tap("q1".into(), Tapped::Allow).unwrap();
    desk.resend("d1".into(), agent.clone()).unwrap();
    desk.shared.state.lock().unwrap().computers[0].agents[0].state = AgentState::Stalled;
    desk.poke(None);
    assert!(radio.unsent().iter().all(|o| o.attachments.is_empty() && o.answers.is_none()), "{:?}", radio.unsent().iter().map(|o| (&o.text, &o.attachments, &o.answers)).collect::<Vec<_>>());
    // his own next words take them
    desk.send("here it is".into(), None, None, Some(agent));
    let last = radio.unsent().pop().unwrap();
    assert_eq!((last.attachments, last.answers), (vec!["f1".to_string()], Some("q9".to_string())));
}

#[test]
fn unplaced_words_he_places_still_answer_what_they_answered() {
    let mut state = two();
    let message = Outgoing { answers: Some("q7".into()), ..Outgoing::new("u1".into(), "yes do it".into(), None, None, None, Vec::new(), Vec::new()) };
    state.asking = Some(Asking { message, guesses: Vec::new(), all: false, at: state.computers[0].id() });
    let agent = state.computers[0].agents[0].id.clone();
    let radio = state.computers[0].radio.clone();
    let desk = desk_of(state);
    radio.session.asked(&Reply { question: Some(airband_core::ids::QuestionId::new("q8")), ..Reply::default() });
    desk.choose(agent);
    assert_eq!(radio.unsent().pop().unwrap().answers.as_deref(), Some("q7"));
    // the newer question is still his to answer
    assert_eq!(radio.session.take_question().as_deref(), Some("q8"));
}

#[test]
fn choosing_an_agent_for_who_for_clears_that_question_so_the_next_message_does_not_carry_it() {
    let mut state = two();
    let message = Outgoing {
        undelivered: Some(crate::NotDelivered::WhoFor { guesses: Vec::new(), all: false, question: Some("q-who".into()) }),
        ..Outgoing::new("u1".into(), "To Airband.".into(), None, None, None, Vec::new(), Vec::new())
    };
    state.asking = Some(Asking { message, guesses: Vec::new(), all: false, at: state.computers[0].id() });
    let agent = state.computers[0].agents[0].id.clone();
    let radio = state.computers[0].radio.clone();
    let desk = desk_of(state);
    radio.session.asked(&Reply { question: Some(airband_core::ids::QuestionId::new("q-who")), ..Reply::default() });
    desk.choose(agent);
    assert_eq!(radio.session.take_question(), None, "answering q-who via choose must clear q-who");
}

#[test]
fn a_question_he_opens_the_microphone_for_still_waits_until_his_words_go() {
    let desk = desk_of(two());
    desk.talk(Some("q1".into()), None, None);
    desk.cancel_talk();
    assert!(!desk.shared.state.lock().unwrap().answered.contains("q1"));
}

#[test]
fn a_question_whose_answer_waits_behind_earlier_words_still_waits_on_him() {
    let mut state = two();
    // a file still on its way, and words already waiting for it: what he answers now waits behind them
    let station = state.computers[0].id();
    state.uploads.push(Upload { shown: DeskUpload { id: "f1".into(), name: "a.jpg".into(), sent: 0, total: 1, state: UploadState::Sending, why: None, part: None, look: None }, station: station.clone(), message: Some("w1".into()), dropped: Arc::default(), file_path: String::new(), name: "a.jpg".into(), look: None });
    state.after_files = vec![AfterFiles { id: "w1".into(), station: station.clone(), out: Outgoing { id: "w1".into(), ..Outgoing::of("look".into()) }, said: None }];
    let desk = desk_of(state);
    assert_eq!(desk.send("yes".into(), Some("q1".into()), None, None), None);
    let state = desk.shared.state.lock().unwrap();
    assert_eq!(state.after_files.len(), 2, "the answer went ahead of the words before it");
    assert!(state.is_open("q1"), "an answer that has not gone yet hid the question");
}

#[test]
fn a_question_his_computer_did_not_let_go_still_waits_on_him() {
    let desk = desk_of(two());
    // the test computers answer nothing: the question is not let go there
    assert!(desk.dismiss("q1".into()).is_err());
    assert!(desk.shared.state.lock().unwrap().is_open("q1"), "a question still open on his computer was hidden");
}

/// A computer on this machine that answers every request with `status` and `body`. Its port.
fn tower_saying(status: u16, body: &'static str) -> u16 {
    use std::io::Write;
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            whole_request(&mut stream);
            let _ = stream.write_all(format!("HTTP/1.1 {status} X\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}", body.len()).as_bytes());
        }
    });
    port
}
/// The request on this connection read to its end: its head, then as many bytes of body as its
/// `content-length` says. A connection closed with some of a request still unread is reset, and on Windows the
/// reset throws away the answer written before it, so the answer is only written once all of it is read.
/// Its first line ("POST /v1/radio/reads HTTP/1.1"), or nothing when it was not read whole.
fn whole_request(stream: &mut std::net::TcpStream) -> Option<String> {
    use std::io::Read;
    let mut got = Vec::new();
    let mut buf = [0u8; 65536];
    let head_end = loop {
        if let Some(at) = got.windows(4).position(|w| w == b"\r\n\r\n") {
            break at + 4;
        }
        match stream.read(&mut buf) {
            Ok(n @ 1..) => got.extend_from_slice(&buf[..n]),
            _ => return None,
        }
    };
    let head = String::from_utf8_lossy(&got[..head_end]).into_owned();
    let length = head.lines().filter_map(|l| l.split_once(':')).find(|(name, _)| name.trim().eq_ignore_ascii_case("content-length")).and_then(|(_, v)| v.trim().parse::<usize>().ok()).unwrap_or(0);
    while got.len() < head_end + length {
        match stream.read(&mut buf) {
            Ok(n @ 1..) => got.extend_from_slice(&buf[..n]),
            _ => return None,
        }
    }
    head.lines().next().map(String::from)
}
fn radio_at(port: u16) -> Arc<Radio> {
    let radio = Radio::start(format!("airband://pair?url=http%3A%2F%2F127.0.0.1%3A{port}&token=t&name=Mac"), String::new(), Arc::new(Quiet)).unwrap();
    radio.stop();
    radio
}

#[test]
fn a_refusal_without_words_and_one_for_another_version_are_each_told_as_what_they_are() {
    // a no with no reason is a no, said by its kind, never something that goes when it can
    let gone = radio_at(tower_saying(404, r#"{"refusal":"gone"}"#));
    assert_eq!(gone.recent().err(), Some(RadioError::from(crate::link::LinkError::Refused(airband_core::radio::wire::Refusal::Gone))));
    // a computer older than any version this phone reads: he is asked to update airband on it
    let other = radio_at(tower_saying(426, r#"{"refusal":"other_version","speaks":"airband.radio/7"}"#));
    assert_eq!(other.recent().err(), Some(RadioError::from(crate::link::LinkError::NoCommonVersion(Some(airband_core::schema::Older::Answerer)))));
    // a 4xx that carries no refusal is a no, not an answer and not trouble that passes
    let bare = radio_at(tower_saying(400, "{}"));
    assert_eq!(bare.recent().err(), Some(RadioError::from(crate::link::LinkError::Trouble(400))));
    assert!(matches!(bare.recent(), Err(RadioError::Told { .. })));
}

#[test]
fn trouble_that_may_pass_is_never_a_no() {
    // his computer's own trouble, and its "not now", are trouble with words: asked again, never kept as refused
    let trouble = radio_at(tower_saying(503, "{}")).recent();
    assert_eq!(trouble.as_ref().err(), Some(&RadioError::from(crate::link::LinkError::Trouble(503))));
    assert!(matches!(&trouble, Err(RadioError::Trouble { .. })), "{trouble:?}");
    let not_now = radio_at(tower_saying(503, r#"{"refusal":"not_now","reason":"Busy starting up."}"#)).recent();
    assert_eq!(not_now.as_ref().err(), Some(&RadioError::from(crate::link::LinkError::Refused(airband_core::radio::wire::Refusal::NotNow { reason: "Busy starting up.".into() }))));
    assert!(matches!(&not_now, Err(RadioError::Trouble { .. })), "{not_now:?}");
    assert_eq!(super::Reach::of(not_now.map(|_| ())), super::Reach::Unreachable);
    assert_eq!(super::Reach::<()>::of(Err(RadioError::Offline)), super::Reach::Unreachable);
}

#[test]
fn trouble_of_his_computers_own_is_not_told_as_a_refusal() {
    let radio = radio_at(tower_saying(500, "{}"));
    let e = radio.recent().unwrap_err();
    assert_eq!(e, RadioError::from(crate::link::LinkError::Trouble(500)));
    assert!(matches!(&e, RadioError::Trouble { .. }), "{e:?}");
    // a refusal is read by its tag, never by its status: "not now" is told with its reason, as trouble
    let busy = radio_at(tower_saying(503, r#"{"refusal":"not_now","reason":"It is still starting."}"#));
    assert_eq!(busy.recent().err(), Some(RadioError::Trouble { reason: "It is still starting.".into() }));
}

#[test]
fn a_notification_answer_his_computer_cannot_take_just_now_is_kept_not_refused() {
    let radio = radio_at(tower_saying(503, r#"{"refusal":"not_now","reason":"It is still starting."}"#));
    let e = radio.answer_now("yes".into(), "q1".into(), None);
    assert!(matches!(&e, AnswerOutcome::KeptForLater { .. }), "{e:?}");
    assert_eq!(radio.unsent().len(), 1);
}

#[test]
fn every_request_straight_to_the_tower_says_the_protocol_it_speaks_and_nothing_waiting_is_null() {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let seen = Arc::new(Mutex::new(String::new()));
    let kept = seen.clone();
    thread::spawn(move || {
        let Ok((mut stream, _)) = listener.accept() else { return };
        let mut buf = [0u8; 8192];
        let n = stream.read(&mut buf).unwrap_or(0);
        *kept.lock().unwrap() = String::from_utf8_lossy(&buf[..n]).to_lowercase();
        let _ = stream.write_all(b"HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: 4\r\nconnection: close\r\n\r\nnull");
    });
    let radio = radio_at(port);
    assert!(matches!(radio.link.next(false, ""), Ok(None)));
    let request = seen.lock().unwrap().clone();
    assert!(request.contains(&format!("{}: {}", airband_core::radio::SCHEMA_HEADER, airband_core::radio::SCHEMA)), "{request}");
}

#[test]
fn a_no_with_a_reason_is_told_with_its_reason_whatever_its_status() {
    let radio = radio_at(tower_saying(409, r#"{"refusal":"told","reason":"That folder is gone."}"#));
    assert_eq!(radio.recent().err(), Some(RadioError::Told { reason: "That folder is gone.".into() }));
}

#[test]
fn an_answer_kept_after_his_computer_had_trouble_is_told_as_kept() {
    let radio = radio_at(tower_saying(503, "{}"));
    let e = radio.answer_now("yes".into(), "q1".into(), None);
    assert!(matches!(&e, AnswerOutcome::KeptForLater { why } if why.ends_with(&crate::radio::kept_for_later(crate::engines::DeviceKind::Phone))), "{e:?}");
    assert_eq!(radio.unsent().len(), 1);
}

#[test]
fn a_file_the_phone_cannot_read_is_not_told_as_his_computer_refusing() {
    let radio = radio_at(9);
    let e = radio.upload("f1", "/nonexistent/airband-test.mov", "a.mov", |_, _| true).unwrap_err();
    assert_eq!(e, RadioError::here("read that file", crate::engines::DeviceKind::Phone));
}

#[cfg(unix)]
#[test]
fn a_main_computer_the_phone_could_not_keep_is_told_once() {
    struct Noting(Mutex<Vec<String>>);
    impl DeskHost for Noting {
        fn vault(&self) -> Arc<dyn crate::Vault> {
            Arc::new(crate::vault::Memory::default())
        }
        fn play(&self, _: u32, _: Vec<u8>, _: bool) -> Option<String> { None }
        fn record_start(&self, _: u32) -> bool {
            false
        }
        fn record_read(&self) -> Vec<u8> {
            Vec::new()
        }
        fn record_stop(&self) {}
        fn changed(&self) {}
        fn status(&self, _: RadioStatus) {}
        fn note(&self, text: String, _: NoteLevel) {
            self.0.lock().unwrap().push(text);
        }
        fn hearing(&self, _: String) {}
        fn words(&self, _: String, _: Vec<u32>, _: Vec<u32>) {}
        fn watching(&self) -> bool {
            false
        }
        fn device(&self) -> HostDevice {
            HostDevice::default()
        }
        fn run_model(&self, _: String, _: String, _: ChoiceJob, _: Vec<u8>) -> Option<Vec<u8>> {
            None
        }
    }
    let dir = temp_dir("main-unkept");
    let host = Arc::new(Noting(Mutex::new(Vec::new())));
    let desk = Desk::open(dir.display().to_string(), host.clone());
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o555)).unwrap();
    desk.set_main_computer("c1".into());
    desk.set_main_computer("c2".into());
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    let unkept = format!("{} {}", crate::kept::Unkept::NotAllowed.said(crate::engines::DeviceKind::Phone), super::view::READ_LOST);
    let told: Vec<String> = host.0.lock().unwrap().iter().filter(|t| **t == unkept).cloned().collect();
    assert_eq!(told.len(), 1, "{told:?}");
}

#[test]
fn a_message_names_its_computer_by_the_id_every_other_place_uses() {
    let mut state = two();
    // neither computer has said its name, and two computers could say the same one
    state.computers.iter_mut().for_each(|s| s.name.clear());
    let ids: Vec<String> = state.computers.iter().map(|s| s.id().to_string()).collect();
    let desk = desk_of(state);
    let view = looked(&desk, None, None);
    let q2 = view.feed.iter().find(|m| m.id == "q2").unwrap();
    assert_eq!(q2.station.as_ref(), Some(&ids[1]));
    assert!(view.stations.iter().any(|c| Some(&c.id) == q2.station.as_ref()));
}

#[test]
fn two_computers_with_one_name_are_two_lines_on_the_connection_page() {
    let mut state = two();
    state.computers.iter_mut().for_each(|s| s.name = "Mac".into());
    let desk = desk_of(state);
    let reach = desk.reach();
    assert_ne!(reach[0].id, reach[1].id);
}

#[test]
fn opening_accounts_asks_only_the_selected_computer_for_names_before_usage() {
    let body = r#"{"schema":"airband.radio/9","accounts":[{"id":"1","harness":"h","label":"saved"}]}"#;
    let (port, asked) = tower_answering_after(body, Duration::ZERO);
    let (other_port, other_asked) = tower_answering_after(body, Duration::ZERO);
    let computer = station("selected", port, &[], vec![]);
    let id = computer.id().to_string();
    let desk = desk_of(State { computers: vec![computer, station("other", other_port, &[], vec![])], ..State::default() });
    let names = desk.computer_accounts(id.clone(), true, false).unwrap();
    assert_eq!(names.accounts[0].label, "saved");
    assert_eq!(names.checked_at, 0);
    desk.computer_accounts(id, false, false).unwrap();
    let asked = asked.lock().unwrap();
    let requests: Vec<_> = asked.iter().filter(|r| r.contains("/v1/radio/accounts")).collect();
    assert_eq!(requests.len(), 2);
    assert!(requests[0].contains("names_only=true"));
    assert!(!requests[1].contains("names_only"));
    assert!(!other_asked.lock().unwrap().iter().any(|r| r.contains("/v1/radio/accounts")));
}

#[test]
fn an_account_on_two_computers_is_never_taken_for_one_by_what_it_is_called() {
    let read = station("mini", tower_answering(r#"{"schema":"airband.radio/9","accounts":[{"id":"1","harness":"h","label":"me@example.com","limits":[{"name":"week","used":0.5}]}]}"#), &[], vec![]);
    let unread = station("laptop", tower_answering(r#"{"schema":"airband.radio/9","accounts":[{"id":"7","harness":"h","label":"me@example.com","problem":"Could not read it."}]}"#), &[], vec![]);
    let desk = desk_of(State { computers: vec![read, unread], ..State::default() });
    let all = desk.accounts(false);
    let laptop = &all[1].accounts[0];
    assert!(laptop.limits.is_empty());
    assert_eq!(laptop.problem.as_deref(), Some("Could not read it."));
}

mod account_fix;
mod agent_words;
mod attach_words;
mod alerts;
mod began;
mod bound;
mod call_card;
mod client_release;
mod command_pile;
mod composer_words;
mod computer_move;
mod demo;
mod desktop;
mod desktop_sound;
mod device_words;
mod fake;
mod heads;
mod ink;
mod feed;
mod host_decides;
mod intents;
mod joining;
mod joining_live;
mod kept_files;
mod live;
mod lifetimes;
mod mic;
mod new_agents;
mod numbers;
mod speaking;
mod spoken;
mod opening;
mod opened;
mod paste;
mod pins;
mod reading_back;
mod recent;
mod reopen;
mod scenarios;
mod scope;
mod sending;
mod settings_words;
mod teams;
mod unstarted;
mod team_menus;
mod host_words;
mod unreachable;
mod voice_host;

fn upload_on(computer: &StationId, id: &str, state: UploadState) -> Upload {
    Upload { shown: DeskUpload { id: id.into(), name: "a.png".into(), sent: 1, total: 1, state, why: None, part: None, look: None }, station: computer.clone(), message: None, dropped: Arc::default(), file_path: String::new(), name: "a.png".into(), look: None }
}

#[test]
fn an_answer_takes_the_files_that_arrived_and_they_leave_the_tray() {
    let state = two();
    let mini = state.computers[0].id();
    let desk = desk_of(state);
    desk.shared.state.lock().unwrap().uploads.extend([upload_on(&mini, "f1", UploadState::Ready), upload_on(&mini, "f2", UploadState::Sending)]);
    desk.answer("q1".into(), "yes".into()).unwrap();
    // the one that arrived went with the answer; the one on its way stays
    let left: Vec<String> = desk.shared.state.lock().unwrap().uploads.iter().map(|u| u.shown.id.clone()).collect();
    assert_eq!(left, ["f2"]);
}

#[test]
fn an_attachment_alone_appears_in_chat_before_upload_and_follows_up_in_order() {
    let state = two();
    let mini = state.computers[0].id();
    let radio = state.computers[0].radio.clone();
    let desk = desk_of(state);
    let agent = Some("shop two".to_string());
    desk.look(None, agent.clone());
    let mut photo = upload_on(&mini, "f1", UploadState::Sending);
    photo.look = Some(DeskLook { still: "/photo.jpg".into(), width: 80, height: 60, video: false, seconds: None });
    desk.shared.state.lock().unwrap().uploads.push(photo);
    desk.send(String::new(), None, None, agent.clone());
    let view = desk.view();
    assert!(view.uploads.is_empty());
    let first = view.feed.last().unwrap();
    assert!(first.sending && first.his);
    assert_eq!(first.to_agents, ["shop two"]);
    assert_eq!(first.pictures[0].on_phone.as_deref(), Some("/photo.jpg"));
    desk.send("and this".into(), None, None, agent);
    assert!(radio.unsent().is_empty(), "nothing should go ahead of the upload");
    let view = desk.view();
    let pending: Vec<_> = view.feed.iter().filter(|m| m.sending).collect();
    assert_eq!(pending.len(), 2);
    assert_eq!(pending[0].id, first.id);
    assert_eq!(pending[1].text, "and this");
    assert!(pending[1].pictures.is_empty());
    let mut state = desk.shared.state.lock().unwrap();
    state.uploads_mut()[0].shown.state = UploadState::Ready;
    let leaving = uploads::settled(&mut state);
    drop(state);
    uploads::go(&desk.shared, leaving);
    let out = radio.unsent();
    assert_eq!(out.len(), 2);
    assert_eq!(out[0].id, first.id);
    assert_eq!(out[0].attachments, ["f1"]);
    assert!(out[1].attachments.is_empty());
}

#[test]
fn what_the_phone_cannot_find_is_said_as_gone_and_never_as_his_computer_refusing() {
    let desk = desk_of(two());
    let asked = desk.full("not-a-message".into());
    assert_eq!(asked.err(), Some(RadioError::gone("message")));
}

#[test]
fn the_view_marks_nothing_read_and_shown_marks_what_it_shows() {
    let desk = desk_of(two());
    let before = desk.view().unread;
    let again = desk.view().unread;
    desk.shown();
    let after = desk.view().unread;
    assert!(before > 0 && again == before, "looking at the view changed what is read: {before} then {again}");
    assert_eq!(after, 0);
}

#[test]
fn an_agent_moves_only_to_a_team_on_its_own_computer() {
    let state = two();
    let (agent, elsewhere) = (state.computers[0].agents[0].id.clone(), state.computers[1].agents[0].room.clone());
    let desk = desk_of(state);
    // the two computers are told apart by id
    let callsign = desk.view().rooms.iter().flat_map(|r| r.members.iter()).find(|m| m.id == agent).unwrap().callsign.clone();
    let moved = desk.move_agent(agent, DeskTeamPick::Room { room: elsewhere });
    // he is told why, naming the agent and the computer it is on
    let why = format!("{callsign} can only join a team on mini.");
    assert!(matches!(&moved, Err(RadioError::Told { reason }) if *reason == why), "{moved:?}");
}

#[test]
fn what_he_and_his_agents_said_is_never_in_a_printed_record() {
    let words = "my secret plan for the shop";
    let out = Outgoing::of(words.into());
    let shown = format!("{out:?} {:?}", msg("m1", 1, "shop two", "shop", false));
    assert!(!shown.contains("secret"), "{shown}");
    assert!(shown.contains(&out.id) && shown.contains("characters"), "{shown}");
}

#[test]
fn the_core_says_whom_he_can_stop_where_an_agent_can_move_and_which_answers_would_not_count() {
    let mut state = two();
    // all are at work, and whom he can stop is what each computer says: of the two the mini runs, "shop two" can
    // be and the other cannot be (its launcher has no way to); one whose computer says nothing (an older
    // airband) is not known to be
    state.computers[0].agents.iter_mut().for_each(|a| a.held = true);
    state.computers[0].agents[0].stops = Some(true);
    state.computers[0].agents[1].stops = Some(false);
    // q1 asks to be answered in its own session (its agent is held); q2 the same (its agent is not)
    state.computers[0].messages[0].own_session = true;
    state.computers[1].messages[0].own_session = true;
    let (shop, backoffice, ff) = (room(&state, "shop"), room(&state, "backoffice"), room(&state, "ff"));
    let desk = desk_of(state);
    let view = desk.view();
    let member = |id: &str| view.rooms.iter().flat_map(|r| r.members.iter()).find(|m| m.id == id).unwrap().clone();
    // on the view of every agent, nobody is stopped from the top: it would not be clear whom
    assert_eq!(view.stoppable, None);
    // each moves only to the other teams on its own computer
    assert_eq!(member("shop two").move_to, [backoffice]);
    assert_eq!(member("backoffice login fix").move_to, std::slice::from_ref(&shop));
    assert!(member("ff one").move_to.is_empty());
    // one alone on its computer goes to none of the teams shown, and the menu says why in place of nothing
    assert_eq!(member("ff one").cannot_move, format!("{} can only join a team on macbook.", member("ff one").callsign));
    assert!(member("shop two").cannot_move.is_empty() && member("backoffice login fix").cannot_move.is_empty());
    // an answer from here would not count only for an agent the tower does not run
    let apart = |id: &str| view.feed.iter().find(|m| m.id == id).unwrap().answer_apart;
    assert!(!apart("q1") && apart("q2"));
    // nor on a team's
    desk.look(Some(shop.clone()), None);
    assert_eq!(desk.view().stoppable, None);
    // looking at that one agent alone: it, the one its computer says can be stopped; and not the other
    desk.look(Some(shop), Some("shop two".into()));
    assert_eq!(desk.view().stoppable.map(|m| m.id), Some("shop two".into()));
    desk.look(None, Some("shop one".into()));
    assert_eq!(desk.view().stoppable, None);
    desk.look(Some(ff), None);
    assert_eq!(desk.view().stoppable, None);
    // asking to stop names it and its computer, and nothing stops until he says yes
    desk.ask_stop("shop two".into());
    let asked = desk.view().stopping.unwrap();
    assert_eq!((asked.agent.as_str(), asked.title.as_str()), ("shop two", "Stop shop two on mini?"));
    desk.cancel_stop();
    assert_eq!(desk.view().stopping, None);
    // it stopped working before he said yes: his yes stops nothing, and asks nothing of its computer
    desk.ask_stop("shop two".into());
    desk.shared.state.lock().unwrap().computers[0].agents.iter_mut().filter(|a| a.id == "shop two").for_each(|a| a.stops = Some(false));
    assert_eq!(desk.confirm_stop(), Ok(()));
    assert_eq!(desk.view().stopping, None);
    // looking at one agent, the end of everyone's chat is behind it, the way back; on everyone's, nothing
    assert!(!desk.view().behind.is_empty());
    desk.look(None, None);
    assert!(desk.view().behind.is_empty());
    // the list of his agents, however it was opened, closes once he picks from it
    desk.show_agents(true);
    assert!(desk.view().agents_open);
    desk.look(None, Some("shop two".into()));
    assert!(!desk.view().agents_open);
}

#[test]
fn words_said_aloud_go_once_under_their_recordings_id_and_trying_again_never_sends_them_twice() {
    use crate::takes::{Aim, Stage, Takes};
    use crate::ears::Got;
    let dir = crate::takes::tests::Folder::new();
    let (takes, _) = Takes::open(&dir.path(), crate::engines::DeviceKind::Phone);
    let state = State { computers: vec![station("mini", 1, &[("shop two", "shop")], Vec::new())], ..State::default() };
    let radio = state.computers[0].radio.clone();
    let host = Arc::new(Watching(std::sync::atomic::AtomicBool::new(true)));
    let desk = Desk { shared: Arc::new(Shared::new(state, host, crate::choices::Chooser::open("", HostDevice::default()), Arc::new(Senses { takes, ..Senses::default() }), crate::keys::pretend, None)), data_dir: String::new() };
    let takes = &desk.shared.senses.takes;
    let stage = |id: &str| takes.all().into_iter().find(|t| t.id == id).map(|t| t.stage);
    // heard, and sent like anything he types: under the recording's id
    let rec = takes.begin(Aim::default());
    let id = rec.id.clone();
    let Listened::Said { text, take } = takes.ended(rec, Got::Words(Some("ship it".into()))) else { panic!() };
    assert_eq!(deliver(&desk.shared, text, None, None, None, None, take, None, None), None);
    assert_eq!(radio.unsent().iter().map(|o| (o.id.clone(), o.text.clone())).collect::<Vec<_>>(), [(id.clone(), "ship it".to_string())]);
    assert_eq!(stage(&id), Some(Stage::Sent { text: "ship it".into() }));
    // on its way, it shows as his message; there is nothing else to show for it
    let view = desk.view();
    assert!(view.feed.iter().any(|m| m.id == id && m.sending) && view.sending.is_empty() && view.takes.is_empty());
    // trying it again does nothing: the outbox has it
    desk.take_again(id.clone());
    assert_eq!(radio.unsent().len(), 1);
    // given up on and sent again by the outbox: the same words, the same id, and no listening
    radio.store.change(|s| s.outbox[0].undelivered = Some(crate::NotDelivered::Refused { why: "no".into() }));
    desk.send_again(id.clone());
    assert_eq!(radio.unsent().iter().filter(|o| o.id == id).count(), 1);
    assert_eq!(stage(&id), Some(Stage::Sent { text: "ship it".into() }));
    // let go: the recording goes with it
    radio.store.change(|s| s.outbox[0].undelivered = Some(crate::NotDelivered::Refused { why: "no".into() }));
    desk.discard_unsent(id.clone());
    assert_eq!(stage(&id), None);
}

#[test]
fn his_summary_brief_starts_as_the_usual_text_is_kept_and_reset() {
    use airband_core::summary::{MOST, USUAL};
    let dir = std::env::temp_dir().join(format!("airband-brief-{}", random_hex(4)));
    std::fs::create_dir_all(&dir).unwrap();
    let at = dir.display().to_string();
    let desk = Desk::alone(&at, Arc::new(Watching(false.into())));
    desk.shared.state.lock().unwrap().intents = crate::desk::intents::KeptIntents::open(&at);
    // the whole of the usual text, to edit
    assert_eq!(desk.summary_brief(), USUAL);
    desk.set_summary_brief("  Call me sir.\n".into()).unwrap();
    assert_eq!(desk.summary_brief(), "Call me sir.");
    assert_eq!(crate::desk::intents::KeptIntents::open(&at).now.brief.unwrap().wanted.0.as_deref(), Some("Call me sir."));
    // nothing, or too much: refused, and his stands
    assert!(desk.set_summary_brief(" ".into()).is_err());
    assert!(desk.set_summary_brief("a".repeat(MOST + 1)).is_err());
    assert_eq!(desk.summary_brief(), "Call me sir.");
    // his words are never in what is logged of it
    assert!(!format!("{:?}", desk.shared.state.lock().unwrap().intents.now).contains("sir"));
    desk.reset_summary_brief();
    assert_eq!(desk.summary_brief(), USUAL);
    assert_eq!(crate::desk::intents::KeptIntents::open(&at).now.brief.unwrap().wanted.0, None);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn agents_messaging_each_other_is_on_by_default_and_turned_off_his_computers_let_go() {
    let dir = std::env::temp_dir().join(format!("airband-peers-{}", random_hex(4)));
    std::fs::create_dir_all(&dir).unwrap();
    let at = dir.display().to_string();
    let desk = Desk::alone(&at, Arc::new(Watching(false.into())));
    desk.shared.state.lock().unwrap().intents = crate::desk::intents::KeptIntents::open(&at);
    desk.settings_open(true);
    assert!(desk.peers_on() && desk.view().settings.is_some_and(|s| s.peers), "on by default");
    assert!(desk.shared.state.lock().unwrap().intents.now.peers.is_none(), "no switch written until changed");
    // two computers it introduced, kept by name only
    let save = desk.shared.state.lock().unwrap().intents.change(|i| i.introduced.insert((StationId::new("mini"), StationId::new("tower")))).1;
    save.write(crate::engines::DeviceKind::Phone);
    desk.set_peers(false);
    let kept = crate::desk::intents::KeptIntents::open(&at).now;
    assert!(!desk.peers_on() && !kept.peers.as_ref().unwrap().wanted && kept.introduced.is_empty(), "off: introduced afresh when turned on again");
    desk.set_peers(true);
    let kept = crate::desk::intents::KeptIntents::open(&at).now;
    assert!(desk.peers_on() && kept.peers.as_ref().unwrap().wanted && kept.peers.unwrap().owed(&StationId::new("mini")));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn agents_starting_agents_is_off_until_he_turns_it_on_and_every_computer_is_owed_it() {
    let dir = std::env::temp_dir().join(format!("airband-peers-start-{}", random_hex(4)));
    std::fs::create_dir_all(&dir).unwrap();
    let at = dir.display().to_string();
    let desk = Desk::alone(&at, Arc::new(Watching(false.into())));
    desk.shared.state.lock().unwrap().intents = crate::desk::intents::KeptIntents::open(&at);
    assert!(!desk.peers_start_on() && !desk.view().settings.is_some_and(|s| s.peers_start), "off until he turns it on");
    assert!(desk.shared.state.lock().unwrap().intents.now.peers_start.is_none(), "no computer is told anything until then");
    desk.set_peers_start(true);
    let kept = crate::desk::intents::KeptIntents::open(&at).now;
    assert!(kept.peers_start.as_ref().unwrap().wanted && kept.peers_start.unwrap().owed(&StationId::new("mini")));
    assert!(kept.peers.is_none(), "its own setting: messages between computers stay as they were");
    desk.set_peers_start(false);
    assert!(!crate::desk::intents::KeptIntents::open(&at).now.peers_start.unwrap().wanted);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn computers_taking_sessions_from_each_other_is_off_until_he_turns_it_on_and_every_computer_is_owed_it() {
    let dir = std::env::temp_dir().join(format!("airband-peers-move-{}", random_hex(4)));
    std::fs::create_dir_all(&dir).unwrap();
    let at = dir.display().to_string();
    let desk = Desk::alone(&at, Arc::new(Watching(false.into())));
    desk.shared.state.lock().unwrap().intents = crate::desk::intents::KeptIntents::open(&at);
    assert!(!desk.peers_move_on() && !desk.view().settings.is_some_and(|s| s.peers_move), "off until he turns it on");
    assert!(desk.shared.state.lock().unwrap().intents.now.peers_move.is_none(), "no computer is told anything until then");
    desk.set_peers_move(true);
    let kept = crate::desk::intents::KeptIntents::open(&at).now;
    assert!(kept.peers_move.as_ref().unwrap().wanted && kept.peers_move.unwrap().owed(&StationId::new("mini")));
    assert!(kept.peers.is_none() && kept.peers_start.is_none(), "its own setting: the others stay as they were");
    desk.set_peers_move(false);
    assert!(!crate::desk::intents::KeptIntents::open(&at).now.peers_move.unwrap().wanted);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn allowing_every_request_is_off_until_he_turns_it_on_and_every_computer_is_owed_it() {
    let dir = std::env::temp_dir().join(format!("airband-approve-all-{}", random_hex(4)));
    std::fs::create_dir_all(&dir).unwrap();
    let at = dir.display().to_string();
    let desk = Desk::alone(&at, Arc::new(Watching(false.into())));
    desk.shared.state.lock().unwrap().intents = crate::desk::intents::KeptIntents::open(&at);
    assert!(!desk.approve_all_on() && !desk.view().settings.is_some_and(|s| s.approve_all), "off until he turns it on");
    assert!(desk.shared.state.lock().unwrap().intents.now.approve_all.is_none(), "no computer is told anything until then");
    desk.set_approve_all(true);
    assert!(desk.approve_all_on());
    let kept = crate::desk::intents::KeptIntents::open(&at).now;
    assert!(kept.approve_all.as_ref().unwrap().wanted && kept.approve_all.unwrap().owed(&StationId::new("mini")));
    assert!(kept.peers.is_none() && kept.peers_move.is_none(), "its own setting: the others stay as they were");
    desk.set_approve_all(false);
    assert!(!crate::desk::intents::KeptIntents::open(&at).now.approve_all.unwrap().wanted);
    // leaving every question to its agent is its own switch, told the same way
    assert!(!desk.your_call_all_on() && !desk.view().settings.is_some_and(|s| s.your_call_all));
    desk.set_your_call_all(true);
    let kept = crate::desk::intents::KeptIntents::open(&at).now;
    assert!(desk.your_call_all_on() && kept.your_call_all.unwrap().owed(&StationId::new("mini")) && !kept.approve_all.unwrap().wanted);
    // auto-switching accounts on usage limit is its own switch, off until turned on
    assert!(!desk.auto_switch_accounts_on() && !desk.view().settings.is_some_and(|s| s.auto_switch_accounts));
    desk.set_auto_switch_accounts(true);
    let kept = crate::desk::intents::KeptIntents::open(&at).now;
    assert!(desk.auto_switch_accounts_on() && kept.auto_switch_accounts.unwrap().owed(&StationId::new("mini")));
    // an older tower that does not know the switch refuses it clearly and is not retried until changed
    {
        let mut state = desk.shared.state.lock().unwrap();
        let mini = station("mini", 1, &[], Vec::new());
        let id = mini.id();
        state.computers.push(mini);
        state.intents.now.auto_switch_accounts.as_mut().unwrap().record::<()>(&id, &crate::desk::fanout::Reach::Refused("Update airband on this computer.".into()));
        assert!(!state.intents.now.auto_switch_accounts.as_ref().unwrap().owed(&id));
    }
    let intent = desk.view().intents.into_iter().find(|i| i.kind == IntentKind::AutoSwitchAccounts).expect("older tower refusal is surfaced");
    assert_eq!(intent.computers.len(), 1);
    assert_eq!(intent.computers[0].state, DeskDelivery::Refused { reason: "Update airband on this computer.".into() });
    desk.set_auto_switch_accounts(false);
    assert!(!crate::desk::intents::KeptIntents::open(&at).now.auto_switch_accounts.unwrap().wanted);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn words_an_agent_did_not_get_stay_where_he_sent_them_with_why_and_the_take_over_when_there_is_one() {
    use airband_core::radio::{Missed, NotReachable, Undelivered};
    let desk = Desk::through("", Arc::new(Watching(std::sync::atomic::AtomicBool::new(true))), |_| Arc::default());
    let mut mini = station("mini", 1, &[("shop two", "shop"), ("backoffice one", "backoffice")], Vec::new());
    // shop two was started where airband has nowhere to send it messages, and its computer can take it over
    mini.agents.iter_mut().filter(|a| a.id == "shop two").for_each(|a| (a.reaches, a.take_over) = (false, true));
    let radio = mini.radio.clone();
    let shop = mini.agents[0].room.clone();
    desk.shared.state.lock().unwrap().computers.push(mini);
    let kept = Outgoing { undelivered: Some(crate::NotDelivered::Agents { why: Undelivered::Missed { missed: vec![Missed { agent: "shop two".into(), why: NotReachable::NoWayIn }] } }), sent_from: crate::SentFrom { room: None, agent: Some("shop two".into()) }, to: vec!["shop two".into()], ..Outgoing::of("ship it".into()) };
    let id = kept.id.clone();
    radio.store.change(|s| s.outbox.push(kept));
    // where he sent it, and in its team, and with everyone: marked, with why, the words to copy, and the take-over
    for (room, agent) in [(None, Some("shop two".to_string())), (Some(shop.clone()), None), (None, None)] {
        let view = looked(&desk, room.clone(), agent.clone());
        let shown = view.sending.iter().find(|o| o.id == id).unwrap_or_else(|| panic!("not shown at {room:?} {agent:?}"));
        assert_eq!(shown.not_delivered.as_deref(), Some("Not delivered. airband can\u{2019}t send messages to shop two."));
        assert_eq!((shown.text.as_str(), shown.take_over.as_deref()), ("ship it", Some("shop two")));
    }
    // not with another agent he looks at
    assert!(looked(&desk, None, Some("backoffice one".into())).sending.is_empty());
    // said where he types, before he does, when he looks at that agent; never for one his words reach
    let view = looked(&desk, None, Some("shop two".into()));
    assert_eq!(view.no_way_in, Some(DeskNoWayIn { agent: "shop two".into(), line: "airband can\u{2019}t send messages to shop two.".into(), take_over: true }));
    assert_eq!(looked(&desk, None, Some("backoffice one".into())).no_way_in, None);
    // tried again: under a new id (his computer answered this one), to the agent it did not reach, once
    desk.send_again(id.clone());
    let now = radio.unsent();
    assert_eq!(now.len(), 1);
    assert!(now[0].id != id && now[0].undelivered.is_none() && now[0].to == ["shop two"] && now[0].text == "ship it");
    // let go only when he says so
    radio.store.change(|s| s.outbox[0].undelivered = Some(crate::NotDelivered::WhoFor { guesses: Vec::new(), question: None, all: false }));
    let again = radio.unsent()[0].id.clone();
    assert_eq!(desk.discard_unsent(again), Some("ship it".into()));
    assert!(radio.unsent().is_empty());
}

#[test]
fn typed_words_that_have_nowhere_to_go_yet_come_back_to_him() {
    let desk = Desk::through("", Arc::new(Watching(std::sync::atomic::AtomicBool::new(true))), |_| Arc::default());
    // nothing paired
    assert_eq!(desk.send("ship it".into(), None, None, None), Some("ship it".into()));
    // two computers, no main one chosen, and nothing in his words says which
    {
        let mut state = desk.shared.state.lock().unwrap();
        state.computers.push(station("mini", 1, &[("shop two", "shop")], Vec::new()));
        state.computers.push(station("macbook", 2, &[("ff one", "ff")], Vec::new()));
    }
    assert_eq!(desk.send("ship it".into(), None, None, None), Some("ship it".into()));
    // addressed to an agent: it goes, and nothing comes back
    assert_eq!(desk.send("ship it".into(), None, None, Some("ff one".into())), None);
}

#[test]
fn he_is_offered_every_agent_for_words_that_reached_none_the_guesses_then_the_team_he_is_in() {
    let desk = Desk::through("", Arc::new(Watching(std::sync::atomic::AtomicBool::new(true))), |_| Arc::default());
    let names: Vec<String> = (1..=10).map(|n| format!("shop {n}")).collect();
    let mut agents: Vec<(&str, &str)> = names.iter().map(|n| (n.as_str(), "shop")).collect();
    agents.extend([("site 1", "site"), ("site 2", "site")]);
    let mini = station("mini", 1, &agents, Vec::new());
    let (radio, at) = (mini.radio.clone(), mini.id());
    let site = mini.agents.iter().find(|a| a.id == "site 1").unwrap().room.clone();
    {
        let mut state = desk.shared.state.lock().unwrap();
        state.computers.push(mini);
        state.focus.room = Some(site);
    }
    let host = ComputerHost { shared: desk.shared.clone(), station: at };
    let unplaced = Outgoing { undelivered: Some(crate::NotDelivered::WhoFor { guesses: vec!["shop 3".into()], question: None, all: false }), ..Outgoing::of("ship it".into()) };
    radio.store.change(|s| s.outbox.push(unplaced.clone()));
    host.unplaced(unplaced, None, vec!["shop 3".into()]);
    let choices: Vec<String> = desk.view().asking.unwrap().choices.into_iter().map(|c| c.id).collect();
    // all twelve, never only the first few
    assert_eq!(choices.len(), 12);
    assert_eq!(choices[0], "shop 3");
    assert!(choices[1..3].iter().all(|c| c.starts_with("site")), "{choices:?}");
}

#[test]
fn words_waiting_to_be_told_who_they_are_for_stay_when_he_says_something_else() {
    let desk = Desk::through("", Arc::new(Watching(std::sync::atomic::AtomicBool::new(true))), |_| Arc::default());
    let mini = station("mini", 1, &[("shop two", "shop"), ("shop three", "shop")], Vec::new());
    let (radio, at) = (mini.radio.clone(), mini.id());
    desk.shared.state.lock().unwrap().computers.push(mini);
    let host = ComputerHost { shared: desk.shared.clone(), station: at };
    // the tower could not tell: the outbox keeps it as not delivered, and he is asked
    let unplaced = Outgoing { undelivered: Some(crate::NotDelivered::WhoFor { guesses: vec!["shop two".into()], question: None, all: false }), ..Outgoing::of("ship it".into()) };
    radio.store.change(|s| s.outbox.push(unplaced.clone()));
    host.unplaced(unplaced.clone(), None, vec!["shop two".into()]);
    assert!(desk.view().asking.is_some());
    // he puts it off: the question goes, the words stay
    desk.drop_ask();
    let view = desk.view();
    assert!(view.asking.is_none());
    assert_eq!(view.sending.iter().find(|o| o.id == unplaced.id).and_then(|o| o.not_delivered.clone()).as_deref(), Some("Not delivered. airband couldn\u{2019}t tell who it was for."));
    // it offers a pick of agent, not trying again as it was; picking asks again, with the tower's guesses first
    assert!(view.sending.iter().find(|o| o.id == unplaced.id).is_some_and(|o| o.pick));
    desk.pick_for(unplaced.id.clone());
    assert_eq!(desk.view().asking.map(|a| a.choices[0].id.clone()).as_deref(), Some("shop two"));
    // answered: it goes to that agent, and the kept copy leaves
    desk.choose("shop two".into());
    let now = radio.unsent();
    assert_eq!(now.len(), 1);
    assert!(now[0].id != unplaced.id && now[0].to == ["shop two"] && now[0].text == "ship it");
}

/// Words his computer held because it read them as for several agents he did not call on together: he is
/// offered "Send to all" with how many, and it sends them to every one of them together. Words it simply could
/// not place offer no such thing.
#[test]
fn words_held_as_for_several_agents_can_go_to_all_of_them_at_once() {
    let desk = Desk::through("", Arc::new(Watching(std::sync::atomic::AtomicBool::new(true))), |_| Arc::default());
    let mini = station("mini", 1, &[("shop two", "shop"), ("shop three", "shop"), ("garden one", "garden")], Vec::new());
    let (radio, at) = (mini.radio.clone(), mini.id());
    desk.shared.state.lock().unwrap().computers.push(mini);
    let host = ComputerHost { shared: desk.shared.clone(), station: at };
    let group = vec!["shop two".to_string(), "shop three".to_string()];
    let held = Outgoing { undelivered: Some(crate::NotDelivered::WhoFor { guesses: group.clone(), question: Some("q1".into()), all: true }), ..Outgoing::of("ship it".into()) };
    radio.store.change(|s| s.outbox.push(held.clone()));
    host.unplaced(held.clone(), None, group.clone());
    let asking = desk.view().asking.expect("he is asked");
    assert_eq!((asking.all, asking.choices[0].id.as_str(), asking.choices[1].id.as_str()), (2, "shop two", "shop three"));
    // put off and picked again from the chat, the offer is still there
    desk.drop_ask();
    desk.pick_for(held.id.clone());
    assert_eq!(desk.view().asking.map(|a| a.all), Some(2));
    desk.choose_all();
    assert!(desk.view().asking.is_none());
    let now = radio.unsent();
    assert_eq!(now.len(), 1);
    assert!(now[0].id != held.id && now[0].to == group && now[0].text == "ship it", "{:?}", now[0].to);
    // words it could not place offer one agent at a time, and "Send to all" sends nothing
    let unplaced = Outgoing { undelivered: Some(crate::NotDelivered::WhoFor { guesses: group.clone(), question: None, all: false }), ..Outgoing::of("leave it".into()) };
    radio.store.change(|s| s.outbox.push(unplaced.clone()));
    host.unplaced(unplaced.clone(), None, group);
    assert_eq!(desk.view().asking.map(|a| a.all), Some(0));
    desk.choose_all();
    assert!(desk.view().asking.is_some(), "nothing went");
}

/// A microphone held open until the test lets go, which says each status it is given.
#[derive(Default)]
struct HeldOpen {
    open: Mutex<bool>,
    let_go: Condvar,
    statuses: Mutex<Vec<RadioStatus>>,
    moved: Condvar,
}
impl Microphone for HeldOpen {
    fn record_start(&self, _: u32) -> bool {
        *self.open.lock().unwrap() = true;
        self.let_go.notify_all();
        true
    }
    fn record_read(&self) -> Vec<u8> {
        let mut open = self.open.lock().unwrap();
        while *open {
            open = self.let_go.wait(open).unwrap();
        }
        Vec::new()
    }
}
impl Speaker for HeldOpen {}
impl Screen for HeldOpen {
    fn told(&self, _: String) {}
    fn unplaced(&self, _: Outgoing, _: Option<String>, _: Vec<String>) {}
    fn status(&self, status: RadioStatus) {
        self.statuses.lock().unwrap().push(status);
        self.moved.notify_all();
    }
    fn outbox(&self, _: Vec<Outgoing>, _: Option<crate::Note>) {}
    fn hearing(&self, _: String) {}
}
impl Engine for HeldOpen {}
impl Typed for HeldOpen {}
/// Hand a radio his dictation as the desk does: what the microphone `mic` gives is written to a take from its
/// first sample, and the radio hears it from there.
fn dictate(radio: &Radio, senses: &Arc<Senses>, mic: Arc<HeldOpen>, done: Box<dyn FnOnce(Listened) + Send>) {
    let capture = Arc::new(senses.takes.capture(crate::takes::Aim::default()));
    {
        let (capture, mic, senses) = (capture.clone(), mic.clone(), senses.clone());
        thread::spawn(move || capture.record(&senses.takes, &*mic));
    }
    radio.dictate(capture, mic, done);
}
impl HeldOpen {
    /// Wait until it has been given `n` statuses.
    fn until(&self, n: usize) -> Vec<RadioStatus> {
        let (got, _) = self.moved.wait_timeout_while(self.statuses.lock().unwrap(), Duration::from_secs(10), |s| s.len() < n).unwrap();
        got.clone()
    }
}

#[test]
fn hearing_him_however_long_it_takes_never_holds_up_the_radios_other_work() {
    // A listening model that took minutes once held every job of the radio behind it: his next dictation by
    // any service, and everything read to him. Dictation has a lane of its own.
    let host = Arc::new(HeldOpen::default());
    let senses = Arc::new(Senses::default());
    // a listening model the host runs, not ready yet: the microphone is read to his end all the same
    let m = crate::models::Model { kind: "tiny".into(), name: "Tiny".into(), short: String::new(), job: airband_core::providers::Job::Ears, engine: "host-only".into(), version: "1".into(), base: "https://airband.dev/models/tiny".into(), files: Vec::new(), voices: Vec::new(), usual_voice: String::new(), credit: String::new(), by_arch: None, with: [(crate::models::field::PREPARE.name().to_string(), serde_json::json!("Getting it ready"))].into() };
    senses.ears.set(Some(crate::ears::Own::Model(crate::engines::Held::of(&m, "/models/tiny/1".into(), crate::engines::DeviceKind::Phone))));
    let radio = Radio::start_with("airband://pair?url=http%3A%2F%2F127.0.0.1%3A1&token=t&name=Mac".into(), host.clone(), senses.clone(), Kept::open("", host.clone()), None).unwrap();
    let (heard, got) = std::sync::mpsc::channel();
    dictate(&radio, &senses, host.clone(), Box::new(move |l| heard.send(matches!(l, Listened::Nothing)).unwrap()));
    // he is talking: the microphone is open and stays open
    assert_eq!(host.until(1), vec![RadioStatus::Listening]);
    // (the status is said just before it opens)
    let opened = host.let_go.wait_timeout_while(host.open.lock().unwrap(), Duration::from_secs(10), |open| !*open).unwrap().1;
    assert!(!opened.timed_out());
    // meanwhile the radio's other work goes on: something arrives to be read, and is dealt with at once
    let t: airband_core::radio::Transmission = serde_json::from_value(serde_json::json!({ "id": "t1", "callsign": "a", "kind": "report", "say": "done" })).unwrap();
    radio.jobs.lock().unwrap().send(Job::Transmission(t)).unwrap();
    assert_eq!(host.until(2)[1], RadioStatus::Idle);
    assert!(got.try_recv().is_err(), "the dictation ended before he did");
    // he closes the microphone: what he said is handed over
    *host.open.lock().unwrap() = false;
    host.let_go.notify_all();
    assert!(got.recv_timeout(Duration::from_secs(10)).unwrap());
    radio.stop();
}

#[test]
fn on_a_call_nothing_is_read_to_him_while_he_is_talking_and_it_is_read_once_he_has_finished() {
    // Something arriving while he spoke in the car was read over him. It waits for his turn to end.
    let host = Arc::new(HeldOpen::default());
    let senses = Arc::new(Senses::default());
    senses.mouth.set(Some(crate::mouth::Own::Host));
    let m = crate::models::Model { kind: "tiny".into(), name: "Tiny".into(), short: String::new(), job: airband_core::providers::Job::Ears, engine: "host-only".into(), version: "1".into(), base: "https://airband.dev/models/tiny".into(), files: Vec::new(), voices: Vec::new(), usual_voice: String::new(), credit: String::new(), by_arch: None, with: [(crate::models::field::PREPARE.name().to_string(), serde_json::json!("Getting it ready"))].into() };
    senses.ears.set(Some(crate::ears::Own::Model(crate::engines::Held::of(&m, "/models/tiny/1".into(), crate::engines::DeviceKind::Phone))));
    let radio = Radio::start_with("airband://pair?url=http%3A%2F%2F127.0.0.1%3A1&token=t&name=Mac".into(), host.clone(), senses.clone(), Kept::open("", host.clone()), None).unwrap();
    radio.calling.store(true, Ordering::SeqCst);
    let speaking = || host.statuses.lock().unwrap().iter().any(|s| matches!(s, RadioStatus::Speaking { .. }));
    let (heard, got) = std::sync::mpsc::channel();
    dictate(&radio, &senses, host.clone(), Box::new(move |l| heard.send(matches!(l, Listened::Nothing)).unwrap()));
    let opened = host.let_go.wait_timeout_while(host.open.lock().unwrap(), Duration::from_secs(10), |open| !*open).unwrap().1;
    assert!(!opened.timed_out());
    // something comes to be read while he is talking: it is not
    let t: airband_core::radio::Transmission = serde_json::from_value(serde_json::json!({ "id": "t1", "callsign": "a", "kind": "report", "say": "done" })).unwrap();
    radio.jobs.lock().unwrap().send(Job::Transmission(t)).unwrap();
    std::thread::sleep(Duration::from_millis(600));
    assert!(!speaking(), "read to him while he was talking");
    // he finishes: then it is read
    *host.open.lock().unwrap() = false;
    host.let_go.notify_all();
    assert!(got.recv_timeout(Duration::from_secs(10)).unwrap());
    let waited = host.moved.wait_timeout_while(host.statuses.lock().unwrap(), Duration::from_secs(10), |s| !s.iter().any(|s| matches!(s, RadioStatus::Speaking { .. }))).unwrap().1;
    assert!(!waited.timed_out(), "never read once he had finished");
    radio.stop();
}

#[test]
fn the_box_offers_the_commands_of_the_agent_it_is_for_that_run_from_here_narrowed_to_what_he_typed() {
    use super::slash::tests::{arrived, asked, command, on_its_way};
    let desk = Desk::through("", Arc::new(Watching(std::sync::atomic::AtomicBool::new(true))), |_| Arc::default());
    let tool = airband_core::catalog::current().tools[0].clone();
    let mut computer = station("studio", 1, &[("shop 1", "shop"), ("shop 2", "shop")], Vec::new());
    computer.agents.iter_mut().for_each(|a| a.harness = tool.id.clone());
    desk.shared.state.lock().unwrap().computers.push(computer);
    let view = || desk.view().commands;
    // closed until the box starts with a slash
    desk.typing("rev".into(), Some("shop 1".into()));
    assert!(view().is_none());
    // asked for as soon as his words go to it, and said to be on its way until it arrives. The ask goes to a
    // computer that is not there and comes back at once; what it said is set aside, so the test does not race it
    assert_eq!(asked(&desk.shared.state.lock().unwrap(), "shop 1"), 1);
    desk.typing("/".into(), Some("shop 1".into()));
    {
        let mut state = desk.shared.state.lock().unwrap();
        on_its_way(&mut state, "shop 1");
        assert!(super::slash::view(&state).unwrap().asking);
    }
    arrived(&mut desk.shared.state.lock().unwrap(), "shop 1", vec![command("code-review", true), command("review", true), command("compact", true), command("deploy-at-desk", false)]);
    let open = view().unwrap();
    assert_eq!(open.title, tool.commands.term, "headed by what its tool calls them");
    assert_eq!(open.items.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["code-review", "review", "compact"], "only the ones that run from here, in the tool's order");
    assert_eq!(open.items[0].kind.as_deref(), Some(tool.commands.skill.as_str()));
    assert_eq!(open.items[1].insert, "/review ");
    desk.typing("/rev".into(), Some("shop 1".into()));
    assert_eq!(view().unwrap().items.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["review", "code-review"]);
    desk.typing("/zz".into(), Some("shop 1".into()));
    assert!(view().unwrap().items.is_empty() && view().unwrap().note.is_some());
    // picked: the name and a space, and the list closes while he gives it what it takes
    desk.typing("/review main".into(), Some("shop 1".into()));
    assert!(view().is_none());
    // an agent none of whose commands runs from here shows them, so he sees what there is, under one line that
    // says where they run; one that can be taken over offers that
    arrived(&mut desk.shared.state.lock().unwrap(), "shop 2", vec![command("review", false)]);
    desk.typing("/".into(), Some("shop 2".into()));
    let shut = view().unwrap();
    assert_eq!(shut.items.iter().map(|c| (c.name.as_str(), c.runs)).collect::<Vec<_>>(), [("review", false)]);
    assert_eq!(shut.note.as_deref(), Some(super::slash::NOT_FROM_HERE));
    assert_eq!(shut.take_over, None);
    desk.shared.state.lock().unwrap().computers[0].agents.iter_mut().find(|a| a.id == "shop 2").unwrap().take_over = true;
    let shut = view().unwrap();
    assert_eq!((shut.note.as_deref(), shut.take_over.as_deref()), (Some(super::slash::TAKE_OVER_FIRST), Some("shop 2")));
    // words that would not go to one agent: a word for any tool's, and every agent's in view, each with whose it is
    desk.typing("/".into(), None);
    let anyone = view().unwrap();
    assert_eq!(anyone.title.as_str(), airband_core::commands::NEUTRAL);
    assert_eq!(anyone.items.iter().map(|c| (c.name.as_str(), c.agent.as_ref().map(|a| a.id.as_str()))).collect::<Vec<_>>(), [("code-review", Some("shop 1")), ("review", Some("shop 1")), ("compact", Some("shop 1"))], "shop 2's run only at its computer");
    assert_eq!(anyone.items[0].agent.as_ref().unwrap().callsign, "shop 1");
    desk.typing("/zz".into(), None);
    assert!(view().unwrap().items.is_empty() && view().unwrap().note.is_some());
    // the way into the list is named for the agent his words go to: the composer says it
    assert_eq!(desk.view().composer.commands_title, airband_core::commands::NEUTRAL);
    desk.look(None, Some("shop 1".into()));
    assert_eq!(desk.view().composer.commands_title, tool.commands.term);
}

#[test]
fn a_command_that_runs_only_at_its_computer_is_not_sent_as_words_and_once_the_agent_is_taken_over_it_goes() {
    use super::slash::tests::{arrived, command};
    let desk = Desk::through("", Arc::new(Watching(std::sync::atomic::AtomicBool::new(true))), |_| Arc::default());
    let mut computer = station("studio", 1, &[("shop 1", "shop")], Vec::new());
    computer.agents[0].take_over = true;
    desk.shared.state.lock().unwrap().computers.push(computer);
    arrived(&mut desk.shared.state.lock().unwrap(), "shop 1", vec![command("clear", false), command("review", false)]);
    // it stays in the box, and the list above it says why and offers to take the agent over
    assert_eq!(desk.send("/clear".into(), None, None, Some("shop 1".into())).as_deref(), Some("/clear"));
    assert!(desk.view().sending.is_empty(), "nothing went");
    desk.typing("/clear".into(), Some("shop 1".into()));
    let list = desk.view().commands.unwrap();
    assert_eq!((list.take_over.as_deref(), list.items.iter().map(|c| c.name.as_str()).collect::<Vec<_>>()), (Some("shop 1"), vec!["clear"]));
    // with what it is given, the list stays open on it while the box holds what he sent
    assert_eq!(desk.send("/review main".into(), None, None, Some("shop 1".into())).as_deref(), Some("/review main"));
    desk.typing("/review main".into(), Some("shop 1".into()));
    assert_eq!(desk.view().commands.unwrap().items.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["review"]);
    desk.typing("/review mai".into(), Some("shop 1".into()));
    assert!(desk.view().commands.is_none(), "he changed it: closed");
    // taken over: its computer lists them as running from here, and the same words go
    arrived(&mut desk.shared.state.lock().unwrap(), "shop 1", vec![command("clear", true)]);
    assert_eq!(desk.send("/clear".into(), None, None, Some("shop 1".into())), None);
}

#[test]
fn an_at_word_offers_the_agents_whose_names_hold_it_and_picking_one_leaves_the_rest_of_the_box() {
    let desk = Desk::through("", Arc::new(Watching(std::sync::atomic::AtomicBool::new(true))), |_| Arc::default());
    let computer = station("studio", 1, &[("shop 1", "shop"), ("shop 2", "shop"), ("site 1", "site")], Vec::new());
    desk.shared.state.lock().unwrap().computers.push(computer);
    let names = |text: &str| {
        desk.typing(text.into(), None);
        desk.view().mentions.map(|m| m.items.iter().map(|i| (i.agent.id.clone(), i.rest.clone())).collect::<Vec<_>>())
    };
    assert_eq!(names("fix it"), None, "no @ word: closed");
    assert_eq!(names("@").unwrap().len(), 3, "just the @: everyone");
    assert_eq!(names("fix the tax @shop2"), Some(vec![("shop 2".into(), "fix the tax ".into())]), "spaces in a name need not be typed");
    assert_eq!(names("@SI"), Some(vec![("site 1".into(), String::new())]), "any case");
    assert_eq!(names("@zz"), None, "no one by that name: closed");
    assert_eq!(names("@shop 1 now"), None, "past the word: closed");
}

#[test]
fn a_letter_typed_into_a_message_draws_nothing_again_and_only_a_change_to_the_list_above_the_box_does() {
    /// Counts how many times the screen was told to draw again.
    struct Drawn(std::sync::atomic::AtomicUsize);
    impl DeskHost for Drawn {
        fn vault(&self) -> Arc<dyn crate::Vault> {
            Arc::new(crate::vault::Memory::default())
        }
        fn play(&self, _: u32, _: Vec<u8>, _: bool) -> Option<String> { None }
        fn record_start(&self, _: u32) -> bool {
            false
        }
        fn record_read(&self) -> Vec<u8> {
            Vec::new()
        }
        fn record_stop(&self) {}
        fn changed(&self) {
            self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        }
        fn status(&self, _: RadioStatus) {}
        fn note(&self, _: String, _: NoteLevel) {}
        fn hearing(&self, _: String) {}
        fn words(&self, _: String, _: Vec<u32>, _: Vec<u32>) {}
        fn watching(&self) -> bool {
            true
        }
        fn device(&self) -> HostDevice {
            HostDevice::default()
        }
        fn run_model(&self, _: String, _: String, _: ChoiceJob, _: Vec<u8>) -> Option<Vec<u8>> {
            None
        }
    }
    let host = Arc::new(Drawn(std::sync::atomic::AtomicUsize::new(0)));
    let desk = Desk::through("", host.clone(), |_| Arc::default());
    let drawn = || host.0.load(std::sync::atomic::Ordering::SeqCst);
    // his words go to no one agent, so no list is asked for behind this
    let before = drawn();
    for text in ["h", "he", "hel", "hello", "hello there"] {
        desk.typing(text.into(), None);
    }
    assert_eq!(drawn(), before, "a message being typed changes nothing on screen");
    // the list opens: drawn once, and not again for the same list
    desk.typing("/".into(), None);
    assert_eq!(drawn(), before + 1, "the list opened");
    desk.typing("/r".into(), None);
    assert_eq!(drawn(), before + 1, "the same line in place of a list");
    // past the name it closes: drawn once more
    desk.typing("/review main".into(), None);
    assert_eq!(drawn(), before + 2, "the list closed");
    // the agents an "@" word offers: drawn as they come, not again while they are the same
    desk.shared.state.lock().unwrap().computers.push(station("studio", 1, &[("shop 1", "shop")], Vec::new()));
    let now = drawn();
    desk.typing("fix it @".into(), None);
    assert_eq!(drawn(), now + 1, "the agents for an @ word");
    desk.typing("fix it @shop".into(), None);
    assert_eq!(drawn(), now + 1, "the same agents");
}

/// A phone whose engine for its listening model gives back "ship it" for anything, and says nothing of steps.
struct Readied;
impl DeskHost for Readied {
    fn vault(&self) -> Arc<dyn crate::Vault> {
        Arc::new(crate::vault::Memory::default())
    }
    fn play(&self, _: u32, _: Vec<u8>, _: bool) -> Option<String> { None }
    fn record_start(&self, _: u32) -> bool {
        false
    }
    fn record_read(&self) -> Vec<u8> {
        Vec::new()
    }
    fn record_stop(&self) {}
    fn changed(&self) {}
    fn status(&self, _: RadioStatus) {}
    fn note(&self, _: String, _: NoteLevel) {}
    fn hearing(&self, _: String) {}
    fn words(&self, _: String, _: Vec<u32>, _: Vec<u32>) {}
    fn watching(&self) -> bool {
        false
    }
    fn device(&self) -> HostDevice {
        HostDevice { engines: airband_core::catalog::current().models.iter().map(|m| m.engine.clone()).collect(), os: "ios".into(), os_version: u32::MAX, team_colours: 0, arch: String::new(), os_build: "test".into(), kind: crate::engines::DeviceKind::Phone }
    }
    fn run_model(&self, _: String, _: String, job: ChoiceJob, _: Vec<u8>) -> Option<Vec<u8>> {
        (job == ChoiceJob::Ears).then(|| b"ship it".to_vec())
    }
}

#[test]
fn while_listening_gets_ready_the_ring_follows_facts_and_what_he_says_is_heard_once_it_is() {
    use crate::choices::{Readying, ReadyStep};
    use crate::ears::Got;
    use crate::takes::{Stage, Takes, Unheard};
    let dir = crate::takes::tests::Folder::new();
    let at = dir.path();
    let host: Arc<dyn DeskHost> = Arc::new(Readied);
    let chooser = crate::choices::Chooser::open(&at, host.device());
    let (takes, _) = Takes::open(&at, crate::engines::DeviceKind::Phone);
    let desk = Desk { shared: Arc::new(Shared::new(State::default(), host.clone(), chooser, Arc::new(Senses { takes, ..Senses::default() }), crate::keys::pretend, None)), data_dir: at.clone() };
    let chooser = &desk.shared.chooser;
    let m = crate::models::usual(&host.device(), airband_core::providers::Job::Ears).expect("a listening model this phone gets ready");
    let card = || desk.choices(ChoiceJob::Ears).into_iter().find(|c| c.id == m.kind).unwrap();
    // before he picks it, its card says how long getting it ready takes the first time
    assert!(card().line.ends_with(". Takes up to 15 minutes to get ready the first time"), "{}", card().line);
    // chosen and not here, nothing on its way: no ring, and the microphone stays shut with why
    chooser.apply(&*host, &desk.shared.senses);
    assert_eq!(desk.view().mic_readying, None);
    assert!(desk.cannot_listen().is_some());
    // on its way (a first run's download, waiting its turn): the ring says so, and the microphone opens
    chooser.work(ChoiceJob::Ears, &m.kind, "", true);
    chooser.apply(&*host, &desk.shared.senses);
    assert_eq!(desk.view().mic_readying.map(|r| r.step), Some(ReadyStep::WaitingTurn));
    assert_eq!(desk.cannot_listen(), None);
    // what he says meanwhile is kept, unheard for that reason alone, and the chat says it will show up
    let (id, _) = crate::takes::tests::recorded(&desk.shared.senses.takes, &crate::takes::tests::speech(2), Got::Failed(Unheard::NotReady { model: m.name.clone(), backup: None }));
    assert_eq!(desk.view().takes.iter().find(|t| t.id == id).map(|t| t.line.clone()), Some(format!("Your words show up once {} is ready.", m.name)));
    // its files are here (as the download leaves them), and its engine is getting it ready
    let folder = crate::models::version_folder(&at, &m);
    for airband_core::catalog::ModelFile { path: to, size, .. } in &m.files {
        let p = folder.join(to);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::File::create(&p).unwrap().set_len(*size).unwrap();
    }
    std::fs::write(folder.join(crate::models::WHOLE), "").unwrap();
    chooser.rest(ChoiceJob::Ears);
    chooser.work(ChoiceJob::Ears, &m.kind, "Getting it ready", false);
    // the engine has not said how many steps: its whole part is under way, nothing more is done
    let r = desk.view().mic_readying.unwrap();
    assert_eq!((r.step, r.step_ends), (ReadyStep::Preparing { done: 0, of: 0 }, 1.0));
    // one of three encoders done, as the engine says: that much filled, the next under way
    crate::models::model_steps(folder.display().to_string(), 1, 3);
    let r: Readying = desk.view().mic_readying.unwrap();
    assert_eq!(r.step, ReadyStep::Preparing { done: 1, of: 3 });
    assert!(r.done > 0.2 && r.step_ends > r.done && r.step_ends < 1.0, "{r:?}");
    assert!(matches!(card().state, ChoiceState::Working { fraction: Some(f), .. } if (f - 1.0 / 3.0).abs() < 1e-9));
    // ready: the ring is gone, what he said is heard by it with nothing for him to do, and the card says
    // nothing more of how long it takes
    chooser.rest(ChoiceJob::Ears);
    desk.prepare_models();
    assert_eq!(desk.view().mic_readying, None);
    assert_eq!(crate::models::steps_in(&folder), None);
    assert_eq!(desk.shared.senses.takes.all().into_iter().find(|t| t.id == id).map(|t| t.stage), Some(Stage::Unsent { text: "ship it".into() }));
    assert_eq!(card().line, "Runs on this phone");
}

#[test]
fn the_tile_holds_who_waits_with_the_question_the_news_not_yet_read_and_who_is_working() {
    let host = Arc::new(Watching(std::sync::atomic::AtomicBool::new(false)));
    let news = |id: &str, seq: u64, from: &str, is: bool| ChatMessage { news: is, text: format!("**{id}** said"), ..msg(id, seq, from, "shop", false) };
    let mut computer = station("mini", 1, &[("shop two", "shop"), ("shop three", "shop"), ("shop four", "shop")], vec![msg("q1", 1, "shop two", "shop", true), news("r0", 2, "shop three", true), news("r1", 3, "shop three", true), news("r2", 4, "shop four", false), news("r3", 5, "shop two", true)]);
    computer.agents[0].state = AgentState::Asking;
    computer.agents[1].state = AgentState::Idle;
    computer.agents[2].doing = Some("Running the tests".into());
    let state = State { computers: vec![computer], ..State::default() };
    let desk = Desk { shared: Arc::new(Shared::new(state, host.clone(), crate::choices::Chooser::open("", HostDevice::default()), Arc::default(), crate::keys::pretend, None)), data_dir: String::new() };
    let tile = desk.tile();
    // the one waiting on him, with its question in the chat's words
    assert_eq!(tile.waiting.iter().map(|l| (l.agent.as_str(), l.message.as_str(), l.text.as_str())).collect::<Vec<_>>(), [("shop two", "q1", "q1")]);
    // its newer line is not news on the tile while it waits; of another agent's, only the latest; and a line that
    // stopped being news is not there
    assert_eq!(tile.news.iter().map(|l| (l.message.as_str(), l.text.as_str())).collect::<Vec<_>>(), [("r1", "r1 said")]);
    assert_eq!(tile.working.iter().map(|w| (w.callsign.as_str(), w.doing.as_deref())).collect::<Vec<_>>(), [("shop four", Some("Running the tests"))]);
    // once he has had the chat in front of him, what he read is not news on the tile
    host.0.store(true, std::sync::atomic::Ordering::SeqCst);
    desk.shown();
    assert!(desk.tile().news.is_empty());
}

#[test]
fn the_foot_of_the_chat_names_who_is_at_work_in_what_he_is_looking_at() {
    let state = two();
    let shop = room(&state, "shop");
    let desk = desk_of(state);
    let view = desk.view();
    let at_work = |view: &DeskView, room: Option<&str>| -> Vec<String> {
        view.rooms.iter().filter(|r| room.is_none_or(|x| r.id == x)).flat_map(|r| r.members.iter()).filter(|m| m.state == AgentState::Working).map(|m| m.id.clone()).collect()
    };
    let named = |view: &DeskView| view.working.iter().map(|w| w.id.clone()).collect::<Vec<_>>();
    // everyone: every agent at work, each with its team's colour
    assert!(!view.working.is_empty());
    assert_eq!(named(&view), at_work(&view, None));
    for w in &view.working {
        assert_eq!(w.colour, view.rooms.iter().find(|r| r.members.iter().any(|m| m.id == w.id)).unwrap().colour);
    }
    // one team: only its own
    desk.look(Some(shop.clone()), None);
    let team = desk.view();
    assert_eq!(named(&team), at_work(&team, Some(&shop)));
    // one agent: that one, when it is at work
    let one = team.working.first().map(|w| w.id.clone()).expect("an agent at work in the shop");
    desk.look(Some(shop), Some(one.clone()));
    assert_eq!(named(&desk.view()), [one]);
}

#[test]
fn active_workers_count_with_their_lead_even_when_it_is_idle() {
    let mut state = two();
    let shop = room(&state, "shop");
    state.computers[0].agents[0].defined_as = Some("director".into());
    state.computers[0].agents[1].reports_to = Some("director".into());
    state.computers[1].agents[0].reports_to = Some("backoffice login fix".into());
    let desk = desk_of(state);
    let view = desk.view();
    assert_eq!(working_summary(view.working), "shop two+2 is working");
    desk.look(Some(shop.clone()), None);
    assert_eq!(working_summary(desk.view().working), "shop two+2 is working");
    desk.look(None, Some("ff one".into()));
    assert_eq!(working_summary(desk.view().working), "1 active worker");

    desk.shared.state.lock().unwrap().computers[0].agents[0].state = AgentState::Idle;
    desk.look(Some(shop.clone()), Some("shop two".into()));
    assert_eq!(working_summary(desk.view().working), "2 active workers");
    desk.shared.state.lock().unwrap().computers[0].agents[1].state = AgentState::Stalled;
    assert_eq!(working_summary(desk.view().working), "1 active worker");
    // In shop two's own chat, Poke targets shop two itself, never its stalled worker.
    assert_eq!(desk.view().poked.iter().map(|w| w.id.as_str()).collect::<Vec<_>>(), ["shop two"]);
    desk.look(Some(shop.clone()), None);
    assert!(desk.view().poked.is_empty());
    desk.look(Some(shop), Some("shop two".into()));
    desk.shared.state.lock().unwrap().computers[1].agents[0].hidden = true;
    assert!(desk.view().working.is_empty());
}

#[test]
fn the_poke_button_shows_whoever_a_poke_would_set_going_in_the_room_he_is_looking_at() {
    let desk = Desk::through("", Arc::new(Watching(std::sync::atomic::AtomicBool::new(true))), |_| Arc::default());
    let mut computer = station("studio", 1, &[("shop 1", "shop"), ("shop 2", "shop"), ("back 1", "back")], Vec::new());
    computer.agents[0].state = AgentState::Stalled;
    computer.agents[1].state = AgentState::Working;
    computer.agents[2].state = AgentState::Stalled;
    desk.shared.state.lock().unwrap().computers.push(computer);
    let poked = |view: &DeskView| { let mut ids: Vec<String> = view.poked.iter().map(|w| w.id.clone()).collect(); ids.sort(); ids };
    // everyone: every agent that stopped without finishing, and none at work, each with its team's colour
    let view = desk.view();
    assert_eq!(poked(&view), ["back 1", "shop 1"]);
    for w in &view.poked {
        assert_eq!(w.colour, view.rooms.iter().find(|r| r.members.iter().any(|m| m.id == w.id)).unwrap().colour);
    }
    // one team: only its own
    let shop = view.rooms.iter().find(|r| r.members.iter().any(|m| m.id == "shop 1")).unwrap().id.clone();
    desk.look(Some(shop.clone()), None);
    assert_eq!(poked(&desk.view()), ["shop 1"]);
    // looking at one agent while it is actively working: Poke is disabled and does not poke other stalled agents
    desk.look(Some(shop.clone()), Some("shop 2".into()));
    let radio = desk.shared.state.lock().unwrap().computers[0].radio.clone();
    assert!(desk.view().poked.is_empty());
    desk.poke(Some(shop.clone()));
    assert!(radio.unsent().is_empty());
    // once that focused agent stops (Idle, Stalled, or Asking): Poke targets just it directly
    desk.shared.state.lock().unwrap().computers[0].agents[1].state = AgentState::Idle;
    assert_eq!(poked(&desk.view()), ["shop 2"]);
    desk.poke(Some(shop.clone()));
    let sent = radio.unsent();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].to, ["shop 2"]);
    assert_eq!(sent[0].scope, None);
    assert_eq!(sent[0].act, None);
    assert_eq!(sent[0].text, airband_core::routing::KEEP_GOING);
    assert_eq!(sent[0].label.as_deref(), Some("Poked shop 2"));
    radio.store.change(|s| s.outbox.clear());
    // unreachable or archived focused agent cannot be poked
    desk.shared.state.lock().unwrap().computers[0].agents[1].reaches = false;
    assert!(desk.view().poked.is_empty());
    desk.poke(Some(shop.clone()));
    assert!(radio.unsent().is_empty());
    desk.shared.state.lock().unwrap().computers[0].agents[1].reaches = true;
    // back to the team view with nobody stopped: nobody, and the button does nothing
    desk.look(Some(shop), None);
    desk.shared.state.lock().unwrap().computers[0].agents[0].state = AgentState::Idle;
    assert!(desk.view().poked.is_empty());
    // a worker that reports to another agent never appears on group Poke and is never poked by All/Team Desk::poke,
    // but opening that worker's own chat lets him poke that worker directly
    {
        let mut state = desk.shared.state.lock().unwrap();
        state.computers[0].agents[0].state = AgentState::Stalled;
        state.computers[0].agents[0].reports_to = Some("shop 2".into());
        state.computers[0].agents[2].reports_to = Some("shop 2".into());
        state.poke = None;
    }
    desk.look(None, None);
    assert!(desk.view().poked.is_empty());
    desk.poke(None);
    assert!(desk.view().poking.is_none(), "Desk::poke must not fire when only workers are stalled");
    desk.look(None, Some("shop 1".into()));
    assert_eq!(poked(&desk.view()), ["shop 1"]);
    desk.poke(None);
    let sent = radio.unsent();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].to, ["shop 1"]);
    assert_eq!(sent[0].label.as_deref(), Some("Poked shop 1"));
}

#[test]
fn a_team_with_anyone_at_work_shows_at_work_unless_one_is_waiting_on_him() {
    let desk = Desk::through("", Arc::new(Watching(std::sync::atomic::AtomicBool::new(true))), |_| Arc::default());
    let mut computer = station("studio", 1, &[("shop 1", "shop"), ("shop 2", "shop")], Vec::new());
    computer.agents[0].state = AgentState::Stalled;
    computer.agents[1].state = AgentState::Working;
    desk.shared.state.lock().unwrap().computers.push(computer);
    assert_eq!(desk.view().rooms[0].state, AgentState::Working, "one stopped, one at work: at work");
    desk.shared.state.lock().unwrap().computers[0].agents[0].state = AgentState::Asking;
    let room = desk.view().rooms.remove(0);
    assert_eq!((room.state, room.working), (AgentState::Asking, true), "one waiting on him: that, with the other at work");
}

#[test]
fn an_agent_goes_by_its_own_name_alone_on_this_device_unless_another_computer_has_an_agent_called_the_same() {
    let desk = Desk::through("", Arc::new(Watching(std::sync::atomic::AtomicBool::new(true))), |_| Arc::default());
    let own = |c: &mut Computer, id: &str, number: &str| {
        let a = c.agents.iter_mut().find(|a| a.id == id).unwrap();
        (a.number, a.number_kept, a.named) = (number.into(), number.into(), true);
    };
    let mut mini = station("mini", 1, &[("companies airband airband", "companies airband"), ("companies airband two", "companies airband")], vec![msg("companies airband airband", 1, "companies airband airband", "companies airband", false)]);
    own(&mut mini, "companies airband airband", "airband");
    desk.shared.state.lock().unwrap().computers.push(mini);
    desk.shared.state.lock().unwrap().name_everyone();
    let view = desk.view();
    let mut members: Vec<String> = view.rooms.iter().flat_map(|r| r.members.iter().map(|m| m.callsign.clone())).collect();
    members.sort();
    assert_eq!(members, ["airband", "companies airband 2"]);
    assert_eq!(view.feed.iter().map(|m| m.from.as_str()).collect::<Vec<_>>(), ["airband"]);
    // another computer has an agent with the same name of its own: both go by their whole callsigns
    let mut laptop = station("laptop", 2, &[("site airband", "site")], Vec::new());
    own(&mut laptop, "site airband", "airband");
    desk.shared.state.lock().unwrap().computers.push(laptop);
    desk.shared.state.lock().unwrap().name_everyone();
    let mut members: Vec<String> = desk.view().rooms.iter().flat_map(|r| r.members.iter().map(|m| m.callsign.clone())).collect();
    members.sort();
    assert_eq!(members, ["companies airband 2", "companies airband airband", "site airband"]);
}

/// A session bound to a defined agent (`defined_as`) uses that defined agent's name and initials everywhere
/// (drawer, heading, chat headers, peer headers, working footer, and @mention search), while keeping its
/// underlying callsign parts for tower tags.
#[test]
fn a_defined_agent_uses_its_defined_name_and_badge_consistently_everywhere() {
    let desk = Desk::through("", Arc::new(Watching(std::sync::atomic::AtomicBool::new(true))), |_| Arc::default());
    let own = serde_json::json!({
        "seq": 1, "id": "m1", "at": 10, "from": "shop world one", "group": "shop", "team": "shop",
        "agent": "a1", "text": "Finished checks."
    });
    let peer = serde_json::json!({
        "seq": 2, "id": "m2", "at": 20, "from": "pc · helper → mac · shop world one", "group": "shop", "team": "shop",
        "kind": "fyi", "text": "Files ready.",
        "peer": {
            "thread": "t1", "agent": "a1",
            "writer": { "computer": "pc", "agent": "helper", "id": "a2", "here": false },
            "reader": { "computer": "mac", "agent": "shop world one", "id": "a1", "here": true }
        }
    });
    let mut mac = station(
        "mac",
        1,
        &[("shop world one", "shop")],
        vec![
            crate::chat::chat(serde_json::from_value(own).unwrap()),
            crate::chat::chat(serde_json::from_value(peer).unwrap()),
        ],
    );
    mac.agents[0].id = "a1".into();
    (mac.agents[0].number, mac.agents[0].number_kept, mac.agents[0].named) = ("world one".into(), "world one".into(), true);
    mac.agents[0].defined_as = Some("quality lead".into());
    mac.agents[0].state = AgentState::Working;
    let mut pc = station("pc", 2, &[("shop helper", "shop")], Vec::new());
    pc.agents[0].id = "a2".into();
    (pc.agents[0].number, pc.agents[0].number_kept, pc.agents[0].named) = ("helper".into(), "helper".into(), true);
    {
        let mut state = desk.shared.state.lock().unwrap();
        state.computers.push(mac);
        state.computers.push(pc);
        state.name_everyone();
    }
    let view = looked(&desk, None, Some("a1".into()));
    let member = view.rooms.iter().flat_map(|r| r.members.iter()).find(|m| m.id == "a1").unwrap();
    assert_eq!((member.callsign.as_str(), member.number.as_str(), member.badge.as_str()), ("quality lead", "quality lead", "QL"));
    assert_eq!((member.agent_card.name.as_str(), member.agent_card.badge.as_str()), ("quality lead", "QL"));
    let worker = view.working.iter().find(|w| w.id == "a1").unwrap();
    assert_eq!((worker.callsign.as_str(), worker.badge.as_str()), ("quality lead", "QL"));
    let m1 = view.feed.iter().find(|m| m.id == "m1").unwrap();
    assert_eq!((m1.from.as_str(), m1.badge.as_str(), m1.writer.name.as_str(), m1.writer.badge.as_str()), ("quality lead", "QL", "quality lead", "QL"));
    let m2 = view.feed.iter().find(|m| m.id == "m2").unwrap();
    let reader = m2.reader.as_ref().unwrap();
    assert_eq!((reader.name.as_str(), reader.badge.as_str()), ("quality lead", "QL"));
    // @mention search finds the defined name while inserting the underlying tower tag
    desk.typing("@qual".into(), None);
    let mentions = desk.view().mentions.expect("mention matches defined name");
    assert_eq!(mentions.items[0].agent.callsign, "quality lead");
    assert_eq!(mentions.items[0].insert, "@shopworldone ");
}

#[test]
fn on_a_call_each_agent_waiting_on_him_has_a_banner_and_off_a_call_none_does() {
    let mut state = two();
    state.computers[0].agents[0].state = AgentState::Asking;
    state.computers[1].agents[0].state = AgentState::Asking;
    let desk = desk_of(state);
    assert!(desk.view().banners.is_empty(), "a banner off a call");
    desk.shared.state.lock().unwrap().calling = true;
    let view = desk.view();
    assert!(view.calling);
    let shown: Vec<(&str, &str)> = view.banners.iter().map(|b| (b.agent.as_str(), b.line.as_str())).collect();
    // its open question's words, or how to answer when it asked nothing that shows
    assert_eq!(shown, [("ff one", "q2"), ("shop two", "q1")]);
}

#[test]
fn a_call_goes_on_with_the_app_away_only_hands_free() {
    let desk = desk_of(two());
    assert!(!desk.put_away(false), "no call to end");
    desk.shared.state.lock().unwrap().calling = true;
    assert!(!desk.put_away(true), "ended through headphones");
    assert!(desk.view().calling);
    assert!(desk.put_away(false));
    assert!(!desk.view().calling);
}

#[test]
fn send_now_checks_the_original_queue_even_after_a_change_of_chat() {
    let mut state = two();
    let mut mine = msg("mine", 9, "you", "shop", false);
    mine.queued = true;
    mine.to_agents = vec!["shop two".into()];
    state.computers[0].messages.push(mine);
    for agent in &mut state.computers[0].agents {
        agent.stops = Some(true);
    }
    let desk = desk_of(state);
    let elsewhere = looked(&desk, None, Some("ff one".into()));
    assert!(!elsewhere.feed.iter().any(|m| m.id == "mine"));
    let send = |agent: &str| desk.send_queued_now(agent.into(), "mine".into());
    // A test computer refuses the request. Only the right queue should reach it.
    assert_eq!(send("backoffice login fix"), Ok(()));
    assert!(send("shop two").is_err());
    desk.shared.state.lock().unwrap().changing().computers[0].messages.last_mut().unwrap().queued = false;
    assert_eq!(send("shop two"), Ok(()));
}

#[test]
fn the_line_under_his_latest_message_says_delivered_or_read_and_only_for_one_that_went() {
    let mut state = two();
    let mut mine = msg("m1", 9, "you", "shop", false);
    mine.to = vec!["shop two".into()];
    mine.to_agents = vec!["shop two".into()];
    state.computers[0].messages.push(mine.clone());
    let desk = desk_of(state);
    assert_eq!(desk.view().latest, Some(DeskLatest { message: "m1".into(), read_at: None, sending: false }));
    // the agent took it in
    desk.shared.state.lock().unwrap().changing().computers[0].messages.last_mut().unwrap().seen = Some(77);
    assert_eq!(desk.view().latest, Some(DeskLatest { message: "m1".into(), read_at: Some(77), sending: false }));
    // waiting its turn, or held on his computer: no line
    desk.shared.state.lock().unwrap().changing().computers[0].messages.last_mut().unwrap().queued = true;
    assert_eq!(desk.view().latest, None);
    // a newer one of his to nobody yet says nothing of the older
    let mut newer = msg("m2", 10, "you", "shop", false);
    newer.to.clear();
    desk.shared.state.lock().unwrap().changing().computers[0].messages.push(newer);
    assert_eq!(desk.view().latest, None);
}

#[test]
fn the_host_is_given_only_the_parts_of_the_screens_that_changed() {
    // the app once read the chat, every choice and the tile again on each change, and compared them itself
    let desk = Desk::through("", Arc::new(Watching(std::sync::atomic::AtomicBool::new(true))), |_| Arc::default());
    let first = desk.update();
    assert!(first.view.is_some(), "the first update did not give everything");
    let again = desk.update();
    assert!(again.view.is_none(), "nothing changed, and something was given: {again:?}");
    // something arrives: the chat is given again, with it in
    desk.shared.state.lock().unwrap().changing().computers.push(station("studio", 1, &[("shop two", "shop")], vec![msg("q1", 1, "shop two", "shop", true)]));
    let arrived = desk.update();
    assert!(arrived.view.is_some_and(|v| v.feed.iter().any(|m| m.id == "q1")));
    assert!(desk.update().view.is_none());
    // a screen of choices opens: given again, with what it chooses among; then nothing until something changes
    desk.settings_open(true);
    let choosing = desk.update();
    assert!(choosing.view.is_some_and(|v| v.settings.is_some_and(|s| !s.jobs.is_empty())), "the choices were not given as Settings opened");
    let after = desk.update();
    assert!(after.view.is_none(), "nothing changed, and something was given: {after:?}");
}

#[test]
fn a_host_that_looks_at_the_desk_while_asked_whether_he_is_watching_does_not_hang_it() {
    // the desk asked the host whether the chat was in front of him with its own lock held: a host that looked
    // at the desk as it answered waited on that lock for ever
    struct Looking(std::sync::OnceLock<std::sync::Weak<Shared>>);
    impl DeskHost for Looking {
        fn vault(&self) -> Arc<dyn crate::Vault> {
            Arc::new(crate::vault::Memory::default())
        }
        fn play(&self, _: u32, _: Vec<u8>, _: bool) -> Option<String> { None }
        fn record_start(&self, _: u32) -> bool {
            false
        }
        fn record_read(&self) -> Vec<u8> {
            Vec::new()
        }
        fn record_stop(&self) {}
        fn changed(&self) {}
        fn status(&self, _: RadioStatus) {}
        fn note(&self, _: String, _: NoteLevel) {}
        fn hearing(&self, _: String) {}
        fn words(&self, _: String, _: Vec<u32>, _: Vec<u32>) {}
        fn watching(&self) -> bool {
            if let Some(shared) = self.0.get().and_then(std::sync::Weak::upgrade) {
                let _ = Desk { shared, data_dir: String::new() }.view();
            }
            true
        }
        fn device(&self) -> HostDevice {
            HostDevice::default()
        }
        fn run_model(&self, _: String, _: String, _: ChoiceJob, _: Vec<u8>) -> Option<Vec<u8>> {
            None
        }
    }
    let host = Arc::new(Looking(std::sync::OnceLock::new()));
    let desk = Desk::through("", host.clone(), |_| Arc::default());
    host.0.set(Arc::downgrade(&desk.shared)).ok();
    let (done, finished) = std::sync::mpsc::channel();
    thread::spawn(move || {
        desk.shown();
        done.send(()).unwrap();
    });
    assert!(finished.recv_timeout(Duration::from_secs(5)).is_ok(), "the desk hung");
}

/// What is on screen in front of him goes to his computer as just that, all of it: what seeing a line does is
/// the tower's to say. A computer of `airband.radio/8` had no such word, and is told it as 8 said it.
#[test]
fn what_is_on_screen_is_told_as_seen_and_a_tower_of_8_is_told_it_as_8_said_it() {
    use airband_core::radio::{Feed, Message, wire::{Done, at}};
    let line = |id: &str, kind: &str| -> Message { serde_json::from_value(serde_json::json!({ "seq": 1, "id": id, "at": 1, "from": "shop 1", "group": "shop", "kind": kind, "text": "words", "agent": "a1" })).unwrap() };
    let tower = Arc::new(fake::FakeTower::default());
    tower.answers::<at::Feed>(&Feed { station: "studio".into(), messages: vec![line("r1", "report"), line("q1", "needs-you")], ..Feed::default() });
    tower.answers::<at::Seen>(&Done {}).answers::<at::Heard>(&Done {});
    let real = tower.clone();
    let desk = Desk::through("", Arc::new(Watching(std::sync::atomic::AtomicBool::new(true))), move |_| real.clone());
    desk.set_links(vec!["airband://pair?url=http%3A%2F%2F127.0.0.1%3A9&token=t&name=studio".into()]);
    for _ in 0..300 {
        if tower.asked_on::<at::Seen>() > 0 {
            break;
        }
        thread::sleep(Duration::from_millis(10));
    }
    assert!(tower.asked_on::<at::Seen>() > 0 && tower.asked_on::<at::Heard>() == 0, "{:?}", tower.asked.lock().unwrap());
    desk.stop();
    // the whole of what is on screen to a tower of 9; to one of 8, `heard` for each line not his and not waiting
    // on him, and nothing on a call
    let shown = [msg("r1", 1, "shop one", "shop", false), msg("q1", 2, "shop one", "shop", true), msg("h1", 3, "you", "shop", false)];
    use crate::radio::OnScreen;
    assert_eq!(OnScreen::of(9, false, &shown), OnScreen::Seen(vec!["r1".into(), "q1".into(), "h1".into()]));
    assert_eq!(OnScreen::of(9, true, &shown), OnScreen::Seen(vec!["r1".into(), "q1".into(), "h1".into()]));
    assert_eq!(OnScreen::of(8, false, &shown), OnScreen::Heard(vec!["r1".into()]));
    assert_eq!(OnScreen::of(8, true, &shown), OnScreen::Heard(Vec::new()));
}

#[test]
fn a_long_message_opens_to_all_it_wrote_and_says_why_when_it_cannot() {
    let wait = |desk: &Desk, id: &str| {
        for _ in 0..200 {
            match desk.view().whole.get(id) {
                Some(DeskWhole::Loading) | None => thread::sleep(Duration::from_millis(10)),
                Some(done) => return done.clone(),
            }
        }
        panic!("still loading");
    };
    let long = |id: &str| ChatMessage { long: true, ..msg(id, 1, "shop two", "shop", false) };
    // a computer that has it: all of what it wrote, kept through every view after
    let (port, asked) = tower_answering_after(r#"{"text":"all of it"}"#, Duration::ZERO);
    let desk = desk_of(State { computers: vec![station("mini", port, &[("shop two", "shop")], vec![long("r1")])], ..State::default() });
    desk.open_whole("r1".into());
    assert_eq!(wait(&desk, "r1"), DeskWhole::Here { text: "all of it".into() });
    desk.open_whole("r1".into());
    assert_eq!(desk.view().whole.get("r1"), Some(&DeskWhole::Here { text: "all of it".into() }));
    assert_eq!(asked.lock().unwrap().as_slice(), ["GET /v1/radio/message/r1?form=full HTTP/1.1"], "asked again for what it has");
    // the first computer with it does not answer, the second does: it is had from the second
    let gone = tower_saying(410, r#"{"refusal":"gone"}"#);
    let (port, _) = tower_answering_after(r#"{"text":"from the other"}"#, Duration::ZERO);
    let desk = desk_of(State { computers: vec![station("mini", gone, &[("shop two", "shop")], vec![long("r2")]), station("macbook", port, &[], vec![long("r2")])], ..State::default() });
    desk.open_whole("r2".into());
    assert_eq!(wait(&desk, "r2"), DeskWhole::Here { text: "from the other".into() });
    // none can give it: why, and asking again tries again
    let desk = desk_of(State { computers: vec![station("mini", gone, &[("shop two", "shop")], vec![long("r3")])], ..State::default() });
    desk.open_whole("r3".into());
    assert!(matches!(wait(&desk, "r3"), DeskWhole::Failed { .. }));
    desk.open_whole("r3".into());
    assert!(matches!(desk.view().whole.get("r3"), Some(DeskWhole::Loading | DeskWhole::Failed { .. })));
}

#[test]
fn a_poke_says_how_it_went_and_goes_once_however_often_he_taps() {
    let mut state = two();
    // shop two (mini) and ff one (macbook) stopped without finishing
    for c in state.computers.iter_mut() {
        c.agents.iter_mut().filter(|a| a.id == "shop two" || a.id == "ff one").for_each(|a| a.state = AgentState::Stalled);
    }
    let desk = desk_of(state);
    let radios: Vec<Arc<Radio>> = desk.shared.state.lock().unwrap().computers.iter().map(|c| c.radio.clone()).collect();
    assert_eq!(desk.view().poking, None);
    desk.poke(None);
    // on its way: one message to each computer, shown as one line of his naming how many he poked
    assert_eq!(desk.view().poking, Some(DeskPoking::Sending));
    let sent: Vec<Outgoing> = radios.iter().flat_map(|r| r.unsent()).collect();
    assert_eq!(sent.len(), 2);
    assert!(sent.iter().all(|o| o.label.as_deref() == Some("Poked 2 agents") && o.text == airband_core::routing::KEEP_GOING));
    // a second tap meanwhile sends nothing more
    desk.poke(None);
    assert_eq!(radios.iter().map(|r| r.unsent().len()).sum::<usize>(), 2);
    // the mini has it; the macbook turned it away: why, for that one only
    radios[0].store.change(|s| s.outbox.clear());
    let why = "It could not be sent.".to_string();
    radios[1].store.change(|s| s.outbox.iter_mut().for_each(|o| o.undelivered = Some(crate::NotDelivered::Refused { why: why.clone() })));
    let Some(DeskPoking::Failed { why: said }) = desk.view().poking else { panic!("not told it failed") };
    assert_eq!(said.len(), 1);
    // both have it: done
    radios[1].store.change(|s| s.outbox.clear());
    assert_eq!(desk.view().poking, Some(DeskPoking::Done));
}

#[test]
fn a_poke_of_one_agent_names_it() {
    assert_eq!(super::poke::line(&["shop two".into()]), "Poked shop two");
    assert_eq!(super::poke::line(&["a".into(), "b".into(), "c".into()]), "Poked 3 agents");
}

#[test]
fn an_agent_he_put_away_is_listed_apart_and_left_out_of_everything_but_its_own_chat() {
    let mut state = two();
    state.computers[0].agents.iter_mut().filter(|a| a.id == "backoffice login fix").for_each(|a| a.archived = true);
    let desk = desk_of(state);
    let view = desk.view();
    // listed apart, with what the list shows of it; in no team, its line not in everyone's chat
    assert_eq!(view.archived.iter().map(|a| a.callsign.as_str()).collect::<Vec<_>>(), ["backoffice login fix"]);
    assert!(!view.rooms.iter().flat_map(|r| r.members.iter()).any(|m| m.id == "backoffice login fix"));
    assert!(!view.feed.iter().any(|m| m.id == "d1") && view.feed.iter().any(|m| m.id == "q1"));
    // its own chat still has what it said, to read, and its menu brings it back and nothing else
    desk.look(None, Some("backoffice login fix".into()));
    let view = desk.view();
    assert!(view.feed.iter().any(|m| m.id == "d1"));
    let menu = view.agent_menu.unwrap();
    assert!(menu.archived && menu.items == [super::agent_menu::DeskMenuItem::Unarchive, super::agent_menu::DeskMenuItem::Remove]);
}

/// Words whose tries have gone on a while: his line stays where it is in the chat, and how the tries go is
/// Words tried for a while move from the feed into `sending` with how the tries go, so the chat never draws two
/// bubbles (one white "sending" and one grey "Trying since ...") for the same message. Once handed off to
/// `landing`, the line returns cleanly to `feed` until the tower's own copy arrives.
#[test]
fn words_still_being_tried_move_to_sending_without_duplicating_in_the_chat() {
    let mut state = State::default();
    state.computers.push(station("mini", 1, &[("shop two", "shop")], Vec::new()));
    let desk = desk_of(state);
    let now = airband_core::clock::now_ms();
    let fresh = Outgoing { at: now, ..Outgoing::new("fresh".into(), "just said".into(), None, None, None, Vec::new(), Vec::new()) };
    let long = Outgoing { at: now - 20_000, last_tried: now, tries: 3, trail: vec!["The relay could not be reached.".into()], ..Outgoing::new("long".into(), "said a while ago".into(), None, None, None, Vec::new(), Vec::new()) };
    {
        let state = desk.shared.state.lock().unwrap();
        let radio = &state.computers[0].radio;
        radio.queue_as(fresh, crate::radio::Carry::Nothing);
        radio.queue_as(long.clone(), crate::radio::Carry::Nothing);
    }
    let v = desk.view();
    assert_eq!(v.sending.iter().map(|o| o.id.as_str()).collect::<Vec<_>>(), ["long"], "only the one tried a while is with what is being sent");
    assert!(v.sending[0].trying.is_some());
    assert!(v.feed.iter().any(|m| m.id == "fresh" && m.his && m.sending), "fresh send stays in the feed");
    assert!(!v.feed.iter().any(|m| m.id == "long"), "long-retrying send must not duplicate in feed while shown in sending");

    // Connectivity returns: `long` leaves the outbox and enters `landing` while the tower feed catches up.
    {
        let mut state = desk.shared.state.lock().unwrap();
        state.changed();
        state.computers[0].radio.store.change(|s| s.outbox.retain(|x| x.id != "long"));
        state.computers[0].landing.push((long, std::time::Instant::now()));
    }
    let v = desk.view();
    assert!(v.sending.is_empty(), "once handed off, `long` leaves sending");
    assert_eq!(v.feed.iter().filter(|m| m.id == "long" && m.his && m.sending).count(), 1, "landing keeps `long` visible once in feed");
}

/// Settling a message queued for a busy agent carries a note ("Waiting for ..."), so it used to skip
/// `landing` and vanish from the chat until the feed caught up. With explicit landing, it stays visible in
/// the agent's chat until the tower's own copy arrives, while withdrawn or non-chat items do not linger.
#[test]
fn a_message_queued_for_a_busy_agent_stays_visible_in_chat_while_waiting_for_the_feed() {
    use airband_core::radio::{Came, Outcome, Reply};
    let mut state = State::default();
    state.computers.push(station("mini", 1, &[("shop one", "shop")], Vec::new()));
    let computer_id = state.computers[0].id();
    let desk = desk_of(state);
    let shop = room(&desk.shared.state.lock().unwrap(), "shop");
    desk.look(Some(shop.clone()), Some("shop one".into()));
    let radio = desk.shared.state.lock().unwrap().computers[0].radio.clone();
    let host = station_host::ComputerHost { shared: desk.shared.clone(), station: computer_id };
    let queued = Outgoing {
        stage: crate::Stage::Taken,
        to: vec!["shop one".into()],
        sent_from: crate::SentFrom { room: Some(shop.clone()), agent: Some("shop one".into()) },
        ..Outgoing::new("q-busy".into(), "check this next".into(), None, None, None, Vec::new(), Vec::new())
    };
    let withdrawn = Outgoing {
        stage: crate::Stage::Trying,
        to: vec!["shop one".into()],
        sent_from: crate::SentFrom { room: Some(shop.clone()), agent: Some("shop one".into()) },
        ..Outgoing::new("q-drop".into(), "never mind".into(), None, None, None, Vec::new(), Vec::new())
    };
    radio.store.change(|s| {
        s.outbox.push(queued);
        s.outbox.push(withdrawn);
    });
    assert!(desk.view().feed.iter().any(|m| m.id == "q-busy" && m.his && m.sending));

    // Tower queues the message behind a busy turn and replies with a note ("Waiting for shop one.").
    crate::outbox::settle(&radio.store, &host, &desk.shared.senses.takes, "q-busy", Outcome::Answered {
        reply: Reply { say: "Waiting for shop one.".into(), came: Came::Told, ..Reply::default() },
    });
    let v = desk.view();
    assert_eq!(v.feed.iter().filter(|m| m.id == "q-busy" && m.his && m.sending).count(), 1, "queued message must stay visible in landing until feed arrives");

    // Withdrawing another message removes it from the chat without putting it in landing.
    assert!(radio.withdraw("q-drop"));
    let v = desk.view();
    assert!(!v.feed.iter().any(|m| m.id == "q-drop"), "withdrawn message must not stay in feed");
    assert_eq!(v.feed.iter().filter(|m| m.id == "q-busy" && m.his && m.sending).count(), 1);

    // Once the tower's own queued line arrives in the feed, it replaces the landing copy with no duplicate.
    {
        let mut state = desk.shared.state.lock().unwrap();
        let mut real = msg("q-busy", 10, "you", "shop", false);
        real.to = vec!["shop one".into()];
        real.to_agents = vec!["shop one".into()];
        real.queued = true;
        real.text = "check this next".into();
        state.changing().computers[0].messages.push(real);
    }
    let v = desk.view();
    assert_eq!(v.feed.iter().filter(|m| m.id == "q-busy" && m.his && !m.sending && m.queued).count(), 1, "real queued line replaces landing copy once");
}

/// The list of his agents: teams by name, and each team's agents by name, case left aside; whoever speaks, nothing
/// moves.
#[test]
fn his_agents_are_listed_by_name_and_do_not_move_when_one_speaks() {
    let said = |id: &str, at: u64, from: &str| ChatMessage { at, ..msg(id, at, from, "", false) };
    let mut state = State::default();
    state.computers.push(station("mini", 1, &[("shop two", "shop"), ("Shop one", "shop"), ("ff two", "ff"), ("ff one", "ff")], vec![said("a", 10, "ff two"), said("b", 20, "shop two")]));
    let desk = desk_of(state);
    let order = |v: &DeskView| v.listed.iter().map(|r| (r.name.clone(), r.members.iter().map(|m| m.callsign.clone()).collect::<Vec<_>>())).collect::<Vec<_>>();
    let pair = |team: &str, members: &[&str]| (team.to_string(), members.iter().map(|m| m.to_string()).collect::<Vec<_>>());
    desk.show_agents(true);
    let open = desk.view();
    assert_eq!(order(&open), [pair("ff", &["ff one", "ff two"]), pair("shop", &["Shop one", "shop two"])]);
    // ff two speaks: nothing moves, now or the next time the list opens
    desk.shared.state.lock().unwrap().changing().computers[0].messages.push(said("c", 30, "ff two"));
    assert_eq!(order(&desk.view()), order(&open));
    desk.show_agents(false);
    desk.show_agents(true);
    assert_eq!(order(&desk.view()), order(&open));
}

#[test]
fn the_merged_chat_is_made_once_for_each_change_to_what_it_is_made_from() {
    let mut state = two();
    let first = state.merged();
    // asked again with nothing changed: the same chat, not made again
    assert!(Arc::ptr_eq(&first, &state.merged()));
    state.computers_mut().next().unwrap().messages.push(msg("q3", 9, "shop two", "shop", true));
    let after = state.merged();
    assert!(!Arc::ptr_eq(&first, &after));
    assert_eq!(after.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(), ["q1", "d1", "q2", "q3"]);
}

#[test]
#[cfg(debug_assertions)]
#[should_panic(expected = "the host's changed while the desk's lock is held")]
fn the_host_told_while_the_desk_is_held_stops_a_debug_build() {
    let desk = desk_of(two());
    let _held = desk.shared.state.lock().unwrap();
    desk.shared.host.changed();
}

#[test]
fn the_host_told_once_the_desk_is_let_go_is_told() {
    let desk = desk_of(two());
    drop(desk.shared.state.lock().unwrap());
    // waiting on the lock and coming back counts the same
    let held = desk.shared.state.lock().unwrap();
    drop(desk.shared.state.wait_while(&desk.shared.moved, held, |_| false));
    desk.shared.host.changed();
}

#[test]
fn where_he_read_up_to_is_let_go_only_for_agents_no_computer_has_once_all_have_answered() {
    let mut state = two();
    state.read.marks.upto = HashMap::from([("shop two".into(), 5), ("gone".into(), 7), (String::new(), 9)]);
    // a computer has not answered yet: an agent may be on it
    assert!(super::follow::read_agents(&mut state).is_none());
    state.computers_mut().for_each(|c| c.answered_at = Some(std::time::Instant::now()));
    assert!(super::follow::read_agents(&mut state).is_some());
    let mut kept: Vec<&str> = state.read.marks.upto.keys().map(String::as_str).collect();
    kept.sort();
    assert_eq!(kept, ["", "shop two"]);
    // nothing more to let go: nothing to save
    assert!(super::follow::read_agents(&mut state).is_none());
}

#[test]
fn what_is_kept_about_a_computer_he_unpaired_goes() {
    let mut state = two();
    let (mini, macbook) = (state.computers[0].id(), state.computers[1].id());
    state.read.marks.pictures.insert(mini.to_string(), ComputerPicture::Laptop);
    state.read.marks.pictures.insert(macbook.to_string(), ComputerPicture::Laptop);
    let _ = state.intents.change(|i| i.want_peers(true));
    state.intents.now.peers.as_mut().unwrap().per.extend([(mini.clone(), Delivery::Done), (macbook.clone(), Delivery::Done)]);
    let saves = super::forget_unpaired(&mut state, &HashSet::from([mini.clone()]));
    assert_eq!(saves.len(), 2);
    assert_eq!(state.read.marks.pictures.keys().cloned().collect::<Vec<_>>(), [mini.to_string()]);
    assert_eq!(state.intents.now.peers.as_ref().unwrap().per.keys().collect::<Vec<_>>(), [&mini]);
    // the same again lets go of nothing
    assert!(super::forget_unpaired(&mut state, &HashSet::from([mini])).is_empty());
}

#[test]
fn several_answers_he_marked_go_together_by_their_places_with_their_words_shown() {
    let host = Arc::new(Watching(std::sync::atomic::AtomicBool::new(true)));
    let mut state = two();
    state.computers[0].messages[0].options = vec!["Redis".into(), "Kafka".into(), "S3".into()];
    state.computers[0].messages[0].multiple = true;
    let desk = Desk { shared: Arc::new(Shared::new(state, host, crate::choices::Chooser::open("", HostDevice::default()), Arc::default(), crate::keys::pretend, None)), data_dir: String::new() };
    let sent = |desk: &Desk| desk.shared.state.lock().unwrap().computers[0].radio.unsent().into_iter().map(|o| (o.text, o.re, o.act, o.picks)).collect::<Vec<_>>();
    // none marked, or one it did not offer: nothing goes
    desk.pick_several("q1".into(), Vec::new()).unwrap();
    desk.pick_several("q1".into(), vec![0, 9]).unwrap();
    assert!(sent(&desk).is_empty());
    // marked in any order, one twice: in the question's order, each once, their words what the chat shows
    desk.pick_several("q1".into(), vec![2, 0, 2]).unwrap();
    // a second send on the same question before the screen closes does not queue a duplicate
    desk.pick_several("q1".into(), vec![1]).unwrap();
    assert_eq!(sent(&desk), [("Redis, S3".to_string(), Some("q1".to_string()), None, vec![0, 2])]);
    // and the tower is sent their places
    let utterance = desk.shared.state.lock().unwrap().computers[0].radio.unsent()[0].utterance();
    assert_eq!((utterance.picks, utterance.re.map(|r| r.into_string())), (vec![0, 2], Some("q1".to_string())));
    assert_eq!(desk.pick_several("gone".into(), vec![0]), Err(RadioError::gone("message")));
}

/// A message between agents on two computers is on both under one id: it shows once, in the chat of the agent
/// on each that asked or was asked, and nowhere as an agent's own answer its chat already has. Other notes on
/// the way stay out of the chat.
#[test]
fn a_message_between_computers_shows_once_in_each_agents_chat_and_opens_its_conversation() {
    let peer = |agents: &[&str]| Some(ChatPeer { thread: "th".into(), agents: agents.iter().map(|a| a.to_string()).collect(), writer: None });
    let line = |id: &str, seq: u64, agents: &[&str]| ChatMessage { agent: None, fyi: true, peer: peer(agents), ..msg(id, seq, "mini · shop one → win · web one", "shop", false) };
    let note = ChatMessage { fyi: true, ..msg("f1", 4, "shop one", "shop", false) };
    let state = State {
        computers: vec![
            station("mini", 1, &[("shop one", "shop")], vec![line("ask", 1, &["shop one"]), note]),
            station("win", 2, &[("web one", "web")], vec![line("ask", 1, &["web one"]), ChatMessage { group: "web".into(), team: "web".into(), ..line("own", 2, &[]) }]),
        ],
        ..State::default()
    };
    let desk = desk_of(state);
    let ids = |v: &DeskView| v.feed.iter().map(|m| m.id.clone()).collect::<Vec<_>>();
    assert_eq!(ids(&looked(&desk, None, Some("shop one".into()))), ["ask"]);
    assert_eq!(ids(&looked(&desk, None, Some("web one".into()))), ["ask"]);
    let everyone = looked(&desk, None, None);
    assert_eq!(ids(&everyone), ["ask"]);
    assert_eq!(everyone.feed[0].peer.as_ref().map(|p| p.thread.as_str()), Some("th"));
    // he taps it: the conversation is on its way, and closed it is let go
    desk.open_thread("th".into());
    assert_eq!(desk.view().thread.map(|t| t.id), Some("th".into()));
    desk.close_thread();
    assert_eq!(desk.view().thread, None);
}

/// What an agent answered an agent on another computer is in its own chat too. Its tower's copy says the
/// answer is its own line, and that line is a note kept out of the chat: the line between them stands for it
/// there. When its own line is a result for him and so in the chat, the line between them is not added to it.
#[test]
fn an_agents_answer_to_another_computers_agent_is_in_its_own_chat_once() {
    let peer = |agents: &[&str], writer: Option<&str>| Some(ChatPeer { thread: "th".into(), agents: agents.iter().map(|a| a.to_string()).collect(), writer: writer.map(Into::into) });
    let line = |agents: &[&str], writer: Option<&str>| ChatMessage { agent: None, fyi: true, peer: peer(agents, writer), ..msg("answer", 2, "mini · shop one → win · web one", "shop", false) };
    for (own_is_a_note, feed) in [(true, vec!["answer"]), (false, vec!["own"])] {
        let own = ChatMessage { fyi: own_is_a_note, ..msg("own", 1, "shop one", "shop", false) };
        let state = State {
            computers: vec![station("mini", 1, &[("shop one", "shop")], vec![own, line(&[], Some("shop one"))]), station("win", 2, &[("web one", "web")], vec![line(&["web one"], None)])],
            ..State::default()
        };
        let desk = desk_of(state);
        let ids = |v: &DeskView| v.feed.iter().map(|m| m.id.clone()).collect::<Vec<_>>();
        assert_eq!(ids(&looked(&desk, None, Some("shop one".into()))), feed);
        assert_eq!(ids(&looked(&desk, None, Some("web one".into()))), ["answer"]);
    }
}

/// A line to an agent on another computer names it only by its whole callsign, when its own computer's copy is
/// not there to say its id. The one agent he has that is called that is the one at the head of the line, with
/// its id, so its chat opens from there.
#[test]
fn an_end_named_only_in_words_is_the_one_agent_called_that() {
    let who = |name: &str, agent: Option<&str>| ChatWho { name: name.into(), agent: agent.map(Into::into), ..ChatWho::default() };
    let line = ChatMessage {
        agent: None, fyi: true,
        peer: Some(ChatPeer { thread: "th".into(), agents: vec!["shop one".into()], writer: Some("shop one".into()) }),
        writer: who("shop one", Some("shop one")), reader: Some(who("WEB ONE", None)),
        ..msg("ask", 1, "mini · shop one → win · web one", "shop", false)
    };
    let state = State { computers: vec![station("mini", 1, &[("shop one", "shop")], vec![line]), station("win", 2, &[("web one", "web"), ("web two", "web")], Vec::new())], ..State::default() };
    let feed = looked(&desk_of(state), None, Some("shop one".into())).feed;
    let reader = feed[0].reader.clone().unwrap();
    assert_eq!(reader.agent.as_deref(), Some("web one"));
    assert!(!reader.badge.is_empty(), "drawn as that agent is");
}

/// Reports between a worker and its lead stay in their own chats, even when the
/// two computers each supplied only their own participant for the shared message.
#[test]
fn worker_peer_messages_stay_in_the_participants_chats() {
    let line = |agent: &str| ChatMessage { agent: None, fyi: true, peer: Some(ChatPeer { thread: "th".into(), agents: vec![agent.into()], writer: None }), ..msg("report", 1, agent, "shop", false) };
    let mut worker = station("mini", 1, &[("research", "shop")], vec![line("research")]);
    worker.agents[0].reports_to = Some("lead".into());
    let lead = station("office", 2, &[("lead", "shop")], vec![line("lead")]);
    let desk = desk_of(State { computers: vec![worker, lead], ..State::default() });
    let all = looked(&desk, None, None);
    assert!(all.feed.is_empty());
    assert!(looked(&desk, Some(all.rooms[0].id.clone()), None).feed.is_empty());
    for agent in ["lead", "research"] {
        assert_eq!(looked(&desk, None, Some(agent.into())).feed[0].id, "report");
    }
}

#[test]
fn worker_lines_stay_out_of_shared_chats_and_their_swipe_preview_when_only_one_tower_reports() {
    let peer = |id: &str, reader: &str| ChatMessage {
        agent: None, fyi: true,
        peer: Some(ChatPeer { thread: id.into(), agents: vec!["lead".into()], writer: Some("lead".into()) }),
        reader: Some(ChatWho { agent: Some(reader.into()), ..Default::default() }),
        ..msg(id, 1, "lead", "shop", false)
    };
    let messages = vec![peer("to worker", "research"), peer("to colleague", "colleague"), msg("worker output", 2, "research", "shop", false)];
    for archived in [false, true] {
        let mut tower = station("mini", 1, &[("lead", "shop"), ("research", "shop"), ("colleague", "shop")], messages.clone());
        tower.agents[1].reports_to = Some("lead".into());
        tower.agents[1].archived = archived;
        let desk = desk_of(State { computers: vec![tower], ..State::default() });
        let ids = |lines: &[ChatMessage]| lines.iter().map(|m| m.id.clone()).collect::<Vec<_>>();
        let all = looked(&desk, None, None);
        assert_eq!(ids(&all.feed), ["to colleague"]);
        let room = looked(&desk, Some(all.rooms[0].id.clone()), None);
        assert_eq!(ids(&room.feed), ids(&all.feed));
        let lead = looked(&desk, None, Some("lead".into()));
        assert!(ids(&lead.feed).contains(&"to worker".into()));
        assert_eq!(ids(&lead.behind), ids(&all.feed));
        let worker = looked(&desk, None, Some("research".into()));
        assert!(ids(&worker.feed).contains(&"to worker".into()));
        let other = looked(&desk, None, Some("colleague".into()));
        assert!(!ids(&other.feed).contains(&"to worker".into()));
    }
}

/// What he types as the answer to a line an agent on one computer wrote to an agent on another goes to its
/// writer, on the computer that has it, by id: the other computer has no such agent to place it with.
#[test]
fn his_answer_to_a_line_between_computers_goes_to_the_agent_that_wrote_it_on_its_own_computer() {
    let line = |agent: &str, writer: Option<&str>| ChatMessage { agent: None, fyi: true, peer: Some(ChatPeer { thread: "th".into(), agents: vec![agent.into()], writer: writer.map(Into::into) }), ..msg("ask", 1, "win · web one → mini · shop one", "shop", false) };
    let state = State {
        computers: vec![station("mini", 1, &[("shop one", "shop")], vec![line("shop one", None)]), station("win", 2, &[("web one", "web")], vec![line("web one", Some("web one"))])],
        ..State::default()
    };
    let desk = desk_of(state);
    assert_eq!(desk.send("Use the other branch".into(), Some("ask".into()), None, None), None);
    let state = desk.shared.state.lock().unwrap();
    let unsent = |i: usize| state.computers[i].radio.unsent().into_iter().map(|o| (o.text, o.to, o.re)).collect::<Vec<_>>();
    assert_eq!(unsent(0), []);
    assert_eq!(unsent(1), [("Use the other branch".to_string(), vec!["web one".to_string()], None)]);
}

/// Of the two copies of a message between agents, the one a model summed up is the one shown, whichever
/// computer has it and whichever came first; with neither summed up, the first.
#[test]
fn a_message_between_computers_shows_the_copy_a_model_summed_up() {
    let peer = |agents: &[&str]| Some(ChatPeer { thread: "th".into(), agents: agents.iter().map(|a| a.to_string()).collect(), writer: None });
    let line = |text: &str, agents: &[&str], as_written: bool| ChatMessage { agent: None, fyi: true, peer: peer(agents), text: text.into(), long: !as_written, marks: if as_written { vec![LineMark::Unjudged] } else { Vec::new() }, ..msg("ask", 1, "mini · shop one → win · web one", "shop", false) };
    for (mini_written, win_written, shown) in [(true, false, "summed up on win"), (false, true, "summed up on mini"), (true, true, "as written on mini")] {
        let mini = line(if mini_written { "as written on mini" } else { "summed up on mini" }, &["shop one"], mini_written);
        let win = line(if win_written { "as written on win" } else { "summed up on win" }, &["web one"], win_written);
        let state = State { computers: vec![station("mini", 1, &[("shop one", "shop")], vec![mini]), station("win", 2, &[("web one", "web")], vec![win])], ..State::default() };
        let everyone = looked(&desk_of(state), None, None);
        let texts: Vec<&str> = everyone.feed.iter().map(|m| m.text.as_str()).collect();
        assert_eq!(texts, [shown]);
        // still in the chat of the agent on each computer
        assert_eq!(everyone.feed[0].peer.as_ref().map(|p| p.agents.len()), Some(2));
    }
    // the copy with the picture sent with it is the one shown, even while only the other is summed up
    let picture = crate::ChatPicture { id: "p1".into(), width: 4, height: 3, on_phone: None, seconds: None, sent: None, video: None };
    let mini = ChatMessage { pictures: vec![picture], ..line("as written on mini", &["shop one"], true) };
    let win = line("summed up on win", &["web one"], false);
    let state = State { computers: vec![station("win", 2, &[("web one", "web")], vec![win]), station("mini", 1, &[("shop one", "shop")], vec![mini])], ..State::default() };
    let everyone = looked(&desk_of(state), None, None);
    assert_eq!(everyone.feed.iter().map(|m| (m.text.as_str(), m.pictures.len())).collect::<Vec<_>>(), [("as written on mini", 1)]);
}

/// The icon badge counts the agents waiting on him on each computer that has answered: not working ones, not
/// unread ones, not ones he put away, and nothing for a computer not heard from yet (its last count is kept).
#[test]
fn the_agents_waiting_on_him_are_counted_by_computer_for_the_icon_badge() {
    let desk = desk_of(two());
    let (mini, macbook) = {
        let mut state = desk.shared.state.lock().unwrap();
        let ids = (state.computers[0].id().to_string(), state.computers[1].id().to_string());
        state.computers[0].answered_at = Some(std::time::Instant::now());
        state.computers[0].agents[0].state = AgentState::Asking;
        state.computers[0].agents[1].state = AgentState::Asking;
        // the macbook has not answered since the app started: its agents may be what it last kept
        state.computers[1].agents[0].state = AgentState::Asking;
        ids
    };
    let view = desk.view();
    assert_eq!(view.waiting_on_you, HashMap::from([(mini.clone(), 2)]));
    assert!(view.unread > 0, "unread lines do not count");
    {
        let mut state = desk.shared.state.lock().unwrap();
        state.computers[0].agents[1].archived = true;
        state.computers[1].answered_at = Some(std::time::Instant::now());
        state.computers[1].agents[0].state = AgentState::Working;
    }
    assert_eq!(desk.view().waiting_on_you, HashMap::from([(mini.clone(), 1), (macbook.clone(), 0)]));
    // with no shared folder the icon is left as it is
    assert_eq!(desk.view().badge, None);
    // kept in the folder the notification extension shares: a count a notification brought from the macbook
    // stands until the desk hears from it
    let dir = temp_dir("badge-shared");
    let folder = crate::SharedFolder::new(dir.display().to_string());
    assert_eq!(folder.keep_asking(HashMap::from([(macbook.clone(), 3)]), vec![mini.clone(), macbook.clone()]), Some(3));
    desk.shared.state.lock().unwrap().computers[1].answered_at = None;
    desk.use_shared(folder.clone());
    // kept on a thread of its own: the view after has it
    let badge = || {
        desk.view();
        desk.shared_kept();
        desk.view().badge
    };
    assert_eq!(badge(), Some(4));
    desk.shared.state.lock().unwrap().computers[1].answered_at = Some(std::time::Instant::now());
    assert_eq!(badge(), Some(1));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_agent_moves_to_his_other_computers_that_are_there_only_while_his_computers_may_talk_to_each_other() {
    let desk = desk_of(two());
    let to = |id: &str| desk.view().rooms.iter().flat_map(|r| r.members.iter()).find(|m| m.id == id).unwrap().move_to_computers.iter().map(|c| c.id.clone()).collect::<Vec<_>>();
    let mini = desk.shared.state.lock().unwrap().computers[0].id().to_string();
    let macbook = desk.shared.state.lock().unwrap().computers[1].id().to_string();
    assert!(to("shop two").is_empty(), "nowhere, until he lets his computers talk to each other");
    let _ = desk.shared.state.lock().unwrap().intents.change(|i| i.peers = Some(crate::desk::intents::Intent::after(None, true)));
    // each goes to the computers it is not on
    assert_eq!(to("shop two"), std::slice::from_ref(&macbook));
    assert_eq!(to("ff one"), std::slice::from_ref(&mini));
    // one that is not there is not offered
    desk.shared.state.lock().unwrap().computers[1].online = false;
    assert!(to("shop two").is_empty());
    // and an agent is not moved to the computer it is on
    let moved = desk.move_to_computer("shop two".into(), mini, false);
    assert!(matches!(&moved, Err(RadioError::Told { reason }) if reason == "It's on that computer already."), "{moved:?}");
}

#[test]
fn a_line_he_deletes_leaves_his_chat_on_this_phone_and_stays_gone() {
    let mut state = two();
    state.computers[0].messages.push(msg("lost", 9, "shop one", "shop", true));
    state.computers[0].messages.push(msg("kept", 10, "shop one", "shop", false));
    let desk = desk_of(state);
    let shown = |desk: &Desk| desk.view().feed.iter().map(|m| m.id.clone()).collect::<Vec<_>>();
    assert!(shown(&desk).contains(&"lost".to_string()));
    desk.delete_line("lost".into());
    assert!(!shown(&desk).contains(&"lost".to_string()));
    assert!(shown(&desk).contains(&"kept".to_string()));
    // the computer's own chat still has it: only this phone's view leaves it out
    assert!(desk.shared.state.lock().unwrap().computers[0].messages.iter().any(|m| m.id == "lost"));
    // deleted twice is deleted once
    desk.delete_line("lost".into());
    assert!(!shown(&desk).contains(&"lost".to_string()));
}

/// A worker of an agent team is its lead's: not in a team, the chips or everyone's chat, and not listed with the
/// ones he put away or hid; its own chat opens with what it said.
#[test]
fn a_worker_is_left_out_of_the_list_and_the_chat_and_its_own_chat_opens() {
    let mut state = two();
    state.computers[0].agents.iter_mut().filter(|a| a.id == "backoffice login fix").for_each(|a| a.reports_to = Some("shop lead".into()));
    let desk = desk_of(state);
    let view = desk.view();
    assert!(!view.rooms.iter().flat_map(|r| r.members.iter()).any(|m| m.id == "backoffice login fix"));
    assert!(view.archived.is_empty() && view.hidden.is_empty(), "a worker is neither put away nor hidden");
    assert!(!view.feed.iter().any(|m| m.id == "d1") && view.feed.iter().any(|m| m.id == "q1"));
    desk.look(None, Some("backoffice login fix".into()));
    assert!(desk.view().feed.iter().any(|m| m.id == "d1"));
}

#[test]
fn the_car_lists_a_worker_without_an_announcement_by_its_last_observed_activity() {
    let mut state = two();
    let station = &mut state.computers[0];
    let id = "backoffice login fix";
    let worker = station.agents.iter_mut().find(|a| a.id == id).unwrap();
    worker.reports_to = Some("shop lead".into());
    worker.active_at = Some(airband_core::clock::now_ms());
    station.messages.retain(|m| m.agent.as_deref() != Some(id));
    let desk = desk_of(state);
    let car = desk.car(Some(id.into()), CarRoom { rows: 20, sections: 1, tabs: 1 });
    let first = &car.tabs[0].sections[0].rows[1];
    assert_eq!(first.act, Some(CarAct::Open { agent: id.into() }));
    assert_eq!(first.detail.as_deref(), Some("now"));
    assert_eq!(car.agent.unwrap().id, id);
}

/// The agents list has each worker under its lead, found by its name in memory (its callsign, any case), and a
/// worker of a worker under that; one whose lead is listed nowhere goes under the lead's name, apart.
#[test]
fn workers_are_listed_under_their_lead_and_theirs_under_them() {
    let mut state = two();
    for a in state.computers[0].agents.iter_mut() {
        match a.id.as_str() {
            "backoffice login fix" => a.reports_to = Some("Shop Two".into()),
            "ff one" => a.reports_to = Some("backoffice login fix".into()),
            _ => {}
        }
    }
    for a in state.computers[1].agents.iter_mut().filter(|a| a.id == "ff one") {
        a.reports_to = Some("backoffice login fix".into());
    }
    let desk = desk_of(state);
    let rows: Vec<(String, Option<String>, u32)> = desk.view().workers.into_iter().map(|w| (w.id, w.under, w.depth)).collect();
    assert_eq!(rows, vec![("backoffice login fix".into(), Some("shop two".into()), 1), ("ff one".into(), Some("shop two".into()), 2)]);
    // its lead put away: the worker goes under the lead's name
    let mut state = two();
    state.computers[0].agents.iter_mut().filter(|a| a.id == "backoffice login fix").for_each(|a| a.reports_to = Some("watchdog".into()));
    let w = desk_of(state).view().workers;
    assert_eq!((w.len(), w[0].under.clone(), w[0].lead.as_str()), (1, None, "watchdog"));
}

/// A worker's card is made as a listed agent's: the menu shows it the same way, with its picture when it has one
/// in memory and the computer it is on.
#[test]
fn a_worker_has_its_own_card_with_its_picture_and_computer() {
    let mut state = two();
    for a in state.computers[0].agents.iter_mut().filter(|a| a.id == "backoffice login fix") {
        a.reports_to = Some("Shop Two".into());
        a.defined_as = Some("shop research".into());
    }
    state.avatars.insert("shop research".into(), "v3".into());
    let w = desk_of(state).view().workers;
    let card = &w[0].agent_card;
    assert_eq!(card.avatar.as_deref(), Some("v3"), "its picture in memory");
    assert!(card.computer.is_some(), "the computer it is on");
}

/// watchdog in memory runs in the session called "shop two": its callsign is not its name in memory. Once the
/// Agents page has said which session it runs in, its worker goes under that row.
#[test]
fn a_worker_goes_under_its_lead_found_by_the_session_it_runs_in() {
    let mut state = two();
    state.computers[0].agents.iter_mut().filter(|a| a.id == "backoffice login fix").for_each(|a| a.reports_to = Some("watchdog".into()));
    state.leads.insert("watchdog".into(), "shop two".into());
    let w = desk_of(state).view().workers;
    assert_eq!((w.len(), w[0].under.as_deref(), w[0].lead.as_str()), (1, Some("shop two"), "watchdog"));
}

/// A lead that says its name in memory (0.9.40 on) is found by it, whatever its callsign, with nothing asked of
/// the Agents page.
#[test]
fn a_worker_goes_under_the_agent_that_says_it_is_its_lead() {
    let mut state = two();
    for a in state.computers[0].agents.iter_mut() {
        match a.id.as_str() {
            "backoffice login fix" => a.reports_to = Some("Watchdog".into()),
            "shop two" => a.defined_as = Some("watchdog".into()),
            _ => {}
        }
    }
    let w = desk_of(state).view().workers;
    assert_eq!((w.len(), w[0].under.as_deref()), (1, Some("shop two")));
}

/// A poke of agents on two computers is one line in his chat, naming the agents on both, once each computer
/// has it.
#[test]
fn a_poke_of_agents_on_two_computers_is_one_line_naming_both() {
    let mut state = two();
    let mut on_mini = msg("p1", 20, "you", "shop", false);
    (on_mini.to, on_mini.to_agents) = (vec!["shop two".into()], vec!["shop two".into()]);
    let mut on_macbook = msg("p1", 7, "you", "ff", false);
    (on_macbook.to, on_macbook.to_agents) = (vec!["ff one".into()], vec!["ff one".into()]);
    state.computers[0].messages.push(on_mini);
    state.computers[1].messages.push(on_macbook);
    let desk = desk_of(state);
    let lines: Vec<ChatMessage> = desk.view().feed.into_iter().filter(|m| m.id == "p1").collect();
    assert_eq!(lines.len(), 1, "one line, not one per computer");
    let mut named = lines[0].to_agents.clone();
    named.sort();
    assert_eq!(named, ["ff one", "shop two"]);
}

/// An agent he hid, opened from the list: its chat shows, with its menu to follow it again.
#[test]
fn a_hidden_agent_opened_has_its_menu() {
    let mut state = two();
    state.computers[0].agents.iter_mut().filter(|a| a.id == "backoffice login fix").for_each(|a| a.hidden = true);
    let desk = desk_of(state);
    desk.look(None, Some("backoffice login fix".into()));
    let view = desk.view();
    let menu = view.agent_menu.expect("no menu for a hidden agent opened");
    assert_eq!(Some(&menu), desk.hidden_agent_menu("backoffice login fix".into()).as_ref());
    assert_eq!(menu.agent, "backoffice login fix");
    assert_eq!(menu.items, [super::agent_menu::DeskMenuItem::Show, super::agent_menu::DeskMenuItem::Archive, super::agent_menu::DeskMenuItem::Remove]);
}

/// Under each computer in Settings: how the phone reaches it, or how long it has not answered.
#[test]
fn each_computer_says_how_the_phone_reaches_it() {
    use super::view::link_line;
    assert_eq!(link_line("m".into(), true, true, None).line, "Reached directly, on your network");
    assert_eq!(link_line("m".into(), true, false, None).line, "Reached through the relay");
    let down = link_line("m".into(), false, false, Some(600));
    assert_eq!((down.line.as_str(), down.down), ("Not answering for 10 min", true));
    assert!(!link_line("m".into(), false, false, None).down, "not reached yet is not down");
}

/// Under each computer in Settings, its own calls to his others: directly, through the relay, or not getting
/// through and why.
#[test]
fn each_computer_says_how_its_calls_to_the_others_go() {
    use airband_core::radio::{LinkWay, PeerLink};
    use super::view::peer_line;
    let link = |reachable, way, error: Option<&str>| PeerLink { computer: "pc-bb".into(), reachable, way, ok_at: None, error: error.map(Into::into), error_at: None };
    assert_eq!(peer_line(&link(Some(true), Some(LinkWay::Direct), None)).line, "directly, on your network");
    assert_eq!(peer_line(&link(Some(true), Some(LinkWay::Relay), Some("timed out"))).line, "through the relay");
    let down = peer_line(&link(Some(false), None, Some("it did not answer in time")));
    assert_eq!((down.line.as_str(), down.down), ("not getting through: it did not answer in time", true));
    assert_eq!(peer_line(&link(None, None, None)).line, "not called yet");
}

/// Two of his agents on one computer talk: each one's chat has both sides, what it said and what the other
/// said to it; a third agent's chat has neither.
#[test]
fn a_conversation_between_two_agents_shows_in_each_ones_chat() {
    let mut ask = msg("ask", 1, "pc astra", "airband", false);
    ask.to_agents = vec!["airband android".into()];
    let mut answer = msg("answer", 2, "airband android", "airband", false);
    answer.to_agents = vec!["pc astra".into()];
    let mut state = State::default();
    state.computers.push(station("pc", 1, &[("pc astra", "airband"), ("airband android", "airband"), ("other one", "airband")], vec![ask, answer]));
    state.computers[0].settle_rooms();
    let desk = desk_of(state);
    let ids = |v: &DeskView| v.feed.iter().map(|m| m.id.clone()).collect::<Vec<_>>();
    for who in ["pc astra", "airband android"] {
        desk.look(None, Some(who.into()));
        assert_eq!(ids(&desk.view()), ["ask", "answer"], "{who}'s chat");
    }
    desk.look(None, Some("other one".into()));
    assert!(ids(&desk.view()).is_empty(), "a third agent's chat shows their conversation");
}

/// A member of his chats that is an agent defined in memory shows its picture with no screen of the app asking:
/// the agents defined in memory are fetched once, in the background, and not again on every feed after.
#[test]
fn a_member_defined_in_memory_has_its_picture_fetched_once_with_no_screen_asking() {
    use airband_core::radio::{Feed, wire::{Done, at}};
    let tower = Arc::new(fake::FakeTower::default());
    let roster: Vec<airband_core::radio::RosterEntry> = serde_json::from_value(serde_json::json!([{ "id": "a1", "callsign": { "project": "store", "number": "watchdog", "named": true }, "team": "t1", "harness": "claude-code", "waiting": true, "state": "idle", "reach": { "kind": "reaches" }, "defined_as": "watchdog" }])).unwrap();
    tower.answers::<at::Feed>(&Feed { station: "mini".into(), roster, ..Feed::default() });
    tower.answers::<at::Seen>(&Done {}).answers::<at::Heard>(&Done {});
    let listed: airband_core::engine::EngineListed = serde_json::from_value(serde_json::json!({ "on": true, "memory": "", "agents": [{ "name": "watchdog", "path": "agents/watchdog.md", "state": "here", "agent": "a1", "avatar": "v1" }] })).unwrap();
    tower.answers::<at::Agents>(&listed);
    let real = tower.clone();
    let desk = Desk::through("", Arc::new(Watching(std::sync::atomic::AtomicBool::new(true))), move |_| real.clone());
    desk.set_links(vec!["airband://pair?url=http%3A%2F%2F127.0.0.1%3A9&token=t&name=mini".into()]);
    let mut shown = None;
    for _ in 0..300 {
        shown = desk.shared.state.lock().unwrap().avatars.get("watchdog").cloned();
        if shown.is_some() && tower.asked_on::<at::Feed>() > 5 {
            break;
        }
        thread::sleep(Duration::from_millis(10));
    }
    desk.stop();
    assert_eq!(shown.as_deref(), Some("v1"), "its picture, with no screen asking");
    assert_eq!(tower.asked_on::<at::Agents>(), 1, "asked once, not on every feed");
}

/// "Remove all" on the archived list asks the computer to forget every archived agent and only those, and they
/// leave his lists at once; an archived chat he has open has a menu that removes it.
#[test]
fn removing_every_archived_agent_asks_its_computer_and_leaves_the_rest() {
    use airband_core::radio::{Feed, RemoveAgents, wire::{Done, at}};
    let tower = Arc::new(fake::FakeTower::default());
    let entry = |id: &str, archived: bool, hidden: bool| serde_json::json!({ "id": id, "callsign": { "project": "shop", "number": id, "named": true }, "team": "t1", "harness": "claude-code", "waiting": true, "state": "idle", "reach": { "kind": "reaches" }, "archived": archived, "hidden": hidden });
    let roster: Vec<airband_core::radio::RosterEntry> = serde_json::from_value(serde_json::json!([entry("kept", false, false), entry("old", true, false), entry("older", true, false), entry("quiet", false, true)])).unwrap();
    tower.answers::<at::Feed>(&Feed { station: "mini".into(), roster, ..Feed::default() });
    tower.answers::<at::Seen>(&Done {}).answers::<at::Heard>(&Done {});
    let asked = Arc::new(Mutex::new(Vec::new()));
    let seen = asked.clone();
    tower.makes::<at::Remove>(move |r: &RemoveAgents| {
        seen.lock().unwrap().push(r.agents.iter().map(|a| a.as_str().to_string()).collect::<Vec<_>>());
        Ok(Done {})
    });
    let real = tower.clone();
    let desk = Desk::through("", Arc::new(Watching(std::sync::atomic::AtomicBool::new(true))), move |_| real.clone());
    desk.set_links(vec!["airband://pair?url=http%3A%2F%2F127.0.0.1%3A9&token=t&name=mini".into()]);
    for _ in 0..300 {
        if desk.shared.state.lock().unwrap().everyone().len() == 4 {
            break;
        }
        thread::sleep(Duration::from_millis(10));
    }
    // an archived chat he opens has a menu, and it can remove it
    desk.shared.state.lock().unwrap().focus.agent = Some("old".into());
    let menu = desk.shared.state.lock().unwrap().agent_menu(&[]).expect("a menu for an archived chat");
    assert!(menu.archived && menu.items.contains(&agent_menu::DeskMenuItem::Remove), "{:?}", menu.items);
    desk.remove_all_put_away(false).unwrap();
    let left: Vec<String> = desk.shared.state.lock().unwrap().everyone().iter().map(|a| a.id.clone()).collect();
    desk.stop();
    let mut sent = asked.lock().unwrap().clone();
    sent.iter_mut().for_each(|s| s.sort());
    assert_eq!(sent, [vec!["old".to_string(), "older".to_string()]], "only the archived ones, in one ask");
    assert!(left.contains(&"kept".to_string()) && left.contains(&"quiet".to_string()) && !left.iter().any(|a| a.starts_with("old")), "{left:?}");
}

/// Picking a peer message from a managed worker inside a direct-report agent's chat replies to that direct-report
/// agent (with the peer message's id in `re` so the tower injects context), instead of hijacking to the worker.
/// Outside the worker's own chat, picking a managed worker's message routes to its top-level lead; opening the
/// worker's own chat explicitly still lets him address it directly and shows `can_stop` on its report row.
#[test]
fn picking_a_managed_workers_peer_message_stays_with_the_direct_report_or_lead() {
    let mut computer = station("mini", 1, &[("arcady world quality", "arcady"), ("arcady production lead", "arcady"), ("arcady midsummer", "arcady")], Vec::new());
    computer.agents[0].id = "wq".into();
    computer.agents[1].id = "lead".into();
    computer.agents[1].defined_as = Some("arcady production lead".into());
    computer.agents[2].id = "midsummer".into();
    computer.agents[2].reports_to = Some("arcady production lead".into());
    computer.agents[2].stops = Some(true);
    let peer_line = ChatMessage {
        from: "pc-bb · arcady midsummer → pc-bb · arcady world quality".into(),
        text: "Scene 88 stills are done.".into(),
        agent: None,
        writer: ChatWho { agent: Some("midsummer".into()), name: "arcady midsummer".into(), team: Some("arcady".into()), badge: "MS".into(), colour: None, computer: None },
        reader: Some(ChatWho { agent: Some("wq".into()), name: "arcady world quality".into(), team: Some("arcady".into()), badge: "WQ".into(), colour: None, computer: None }),
        peer: Some(ChatPeer { thread: "th-1".into(), agents: vec!["wq".into()], writer: Some("midsummer".into()) }),
        ..msg("peer-1", 10, "arcady midsummer", "arcady", false)
    };
    let worker_line = ChatMessage { agent: Some("midsummer".into()), text: "Stills built.".into(), ..msg("w-line", 11, "arcady midsummer", "arcady", false) };
    computer.messages = vec![peer_line, worker_line];
    let radio = computer.radio.clone();
    let desk = desk_of(State { computers: vec![computer], ..State::default() });

    // Inside World Quality's chat: picking Midsummer -> World Quality keeps World Quality as recipient + keeps `re`.
    desk.look(None, Some("wq".into()));
    desk.pick(Some("peer-1".into()));
    let view = desk.view();
    assert_eq!(view.composer.agent.as_deref(), Some("wq"));
    assert_eq!(view.composer.to.as_deref(), Some("arcady world quality"));
    assert!(view.workers.iter().any(|w| w.id == "midsummer" && w.can_stop), "worker can_stop exposed for Send now");
    assert_eq!(desk.send("did they remove lighting?".into(), None, None, Some("wq".into())), None);
    let sent = radio.unsent().pop().unwrap();
    assert_eq!(sent.to, vec!["wq".to_string()]);
    assert_eq!(sent.re.as_deref(), Some("peer-1"), "same-computer peer id kept so tower injects context");

    // In All chat: picking a managed worker's own line routes to its top-level lead with `re`.
    desk.look(None, None);
    desk.pick(Some("w-line".into()));
    let view = desk.view();
    assert_eq!(view.composer.agent.as_deref(), Some("lead"));
    assert_eq!(view.composer.to.as_deref(), Some("arcady production lead"));
    assert_eq!(desk.send("have them fix lighting".into(), None, None, None), None);
    let sent = radio.unsent().pop().unwrap();
    assert_eq!(sent.to, vec!["lead".to_string()]);
    assert_eq!(sent.re.as_deref(), Some("w-line"));

    // Explicitly opening the worker's own chat still addresses the worker directly.
    desk.look(None, Some("midsummer".into()));
    desk.pick(Some("w-line".into()));
    let view = desk.view();
    assert_eq!(view.composer.agent.as_deref(), Some("midsummer"));
    assert_eq!(view.composer.to.as_deref(), Some("arcady midsummer"));
}

/// Taking back a queued message restores its already-uploaded photo/video/file attachments straight back into the
/// tray as Ready on that computer (with their `look` intact), so resending reuses them without re-uploading.
#[test]
fn taking_back_a_queued_message_restores_its_attachments_to_the_tray_without_reuploading() {
    use airband_core::radio::{Feed, wire::{Done, at}};
    let tower = Arc::new(fake::FakeTower::default());
    let roster: Vec<airband_core::radio::RosterEntry> = serde_json::from_value(serde_json::json!([
        { "id": "a1", "callsign": { "project": "shop", "number": "1", "named": false }, "team": "t1", "harness": "claude-code", "waiting": false, "state": "working", "reach": { "kind": "reaches" } }
    ])).unwrap();
    tower.answers::<at::Feed>(&Feed { station: "mini".into(), roster, ..Feed::default() });
    tower.answers::<at::Seen>(&Done {}).answers::<at::Heard>(&Done {}).answers::<at::Unsend>(&Done {});
    let real = tower.clone();
    let desk = Desk::through("", Arc::new(Watching(std::sync::atomic::AtomicBool::new(true))), move |_| real.clone());
    desk.set_links(vec!["airband://pair?url=http%3A%2F%2F127.0.0.1%3A9&token=t&name=mini".into()]);
    for _ in 0..300 {
        if !desk.shared.state.lock().unwrap().everyone().is_empty() {
            break;
        }
        thread::sleep(Duration::from_millis(10));
    }
    let (station, radio) = {
        let state = desk.shared.state.lock().unwrap();
        (state.computers[0].id(), state.computers[0].radio.clone())
    };
    let photo_look = DeskLook { still: "/tmp/thumb.jpg".into(), width: 800, height: 600, seconds: None, video: false };
    {
        let mut state = desk.shared.state.lock().unwrap();
        state.uploads.push(Upload {
            shown: DeskUpload { id: "att-photo".into(), name: "photo-1.jpg".into(), sent: 1200, total: 1200, state: UploadState::Ready, why: None, part: Some(1.0), look: Some(photo_look.clone()) },
            station: station.clone(),
            message: None,
            dropped: Arc::default(),
            file_path: String::new(),
            name: "photo-1.jpg".into(),
            look: Some(photo_look.clone()),
        });
        state.uploads.push(Upload {
            shown: DeskUpload { id: "att-pdf".into(), name: "spec.pdf".into(), sent: 4200, total: 4200, state: UploadState::Ready, why: None, part: Some(1.0), look: None },
            station: station.clone(),
            message: None,
            dropped: Arc::default(),
            file_path: String::new(),
            name: "spec.pdf".into(),
            look: None,
        });
    }
    assert_eq!(desk.send("check these".into(), None, None, Some("a1".into())), None);
    let sent_id = {
        let out = radio.unsent().pop().expect("queued outgoing");
        assert_eq!(out.attachments, vec!["att-photo".to_string(), "att-pdf".to_string()]);
        out.id
    };
    // Simulate the tower feed having recorded this queued message, then user taps Take back.
    {
        let mut state = desk.shared.state.lock().unwrap();
        assert!(state.uploads.is_empty(), "tray emptied on send");
        state.computers[0].messages.push(ChatMessage { his: true, queued: true, text: "check these".into(), to_agents: vec!["a1".into()], ..msg(&sent_id, 50, "you", "", false) });
    }
    desk.unsend(sent_id).unwrap();
    let view = desk.view();
    assert_eq!(view.uploads.len(), 2, "both attachments restored to tray");
    assert_eq!(view.uploads[0].id, "att-photo");
    assert_eq!(view.uploads[0].state, UploadState::Ready);
    assert_eq!(view.uploads[0].look, Some(photo_look));
    assert_eq!(view.uploads[1].id, "att-pdf");
    assert_eq!(view.uploads[1].state, UploadState::Ready);
    assert_eq!(view.uploads[1].name, "spec.pdf");
    assert_eq!(view.uploads[1].total, 4200);

    // Sending again reuses the exact same server attachment ids without re-uploading.
    assert_eq!(desk.send("check these again".into(), None, None, Some("a1".into())), None);
    let resent = radio.unsent().pop().expect("resent outgoing");
    assert_eq!(resent.attachments, vec!["att-photo".to_string(), "att-pdf".to_string()]);
    desk.stop();
}

/// An utterance stuck in Stage::Taken (empty trail) past the grace window moves out of `sending...` into
/// `view.sending` with a status message and can be deleted via `discard_unsent` instead of becoming a zombie.
#[test]
fn an_overdue_taken_message_moves_to_sending_and_can_be_discarded() {
    let state = two();
    let radio = state.computers[0].radio.clone();
    let desk = desk_of(state);
    let long_ago = now_ms().saturating_sub(60_000);
    let out = Outgoing { id: "stuck-taken".into(), at: long_ago, taken_at: Some(long_ago), stage: Stage::Taken, to: vec!["shop two".into()], ..Outgoing::of("video post".into()) };
    radio.queue_as(out, Carry::Nothing);
    let view = desk.view();
    assert!(!view.feed.iter().any(|m| m.id == "stuck-taken"), "must leave on_its_way feed bubble once overdue");
    let row = view.sending.iter().find(|s| s.id == "stuck-taken").expect("shown in view.sending with Delete");
    assert_eq!(row.trying.as_deref(), Some("Waiting for your computer to finish."));
    assert_eq!(desk.discard_unsent("stuck-taken".into()).as_deref(), Some("video post"));
    assert!(radio.unsent().is_empty(), "zombie message cleanly deleted");
}

/// `agent_media` merges tower media history with local messages newest-first and registers their station so
/// opening historical pictures/videos/files works even when they scrolled past the feed window.
#[test]
fn agent_media_returns_newest_first_and_registers_owner_for_older_messages() {
    use airband_core::radio::{Feed, Message, wire::{Done, Lines, at}};
    let tower = Arc::new(fake::FakeTower::default());
    let roster: Vec<airband_core::radio::RosterEntry> = serde_json::from_value(serde_json::json!([
        { "id": "a1", "callsign": { "project": "shop", "number": "1", "named": false }, "team": "t1", "harness": "claude-code", "waiting": true, "state": "idle", "reach": { "kind": "reaches" } }
    ])).unwrap();
    tower.answers::<at::Feed>(&Feed { station: "mini".into(), roster, ..Feed::default() });
    tower.answers::<at::Seen>(&Done {}).answers::<at::Heard>(&Done {});
    let old: Message = serde_json::from_value(serde_json::json!({
        "seq": 5, "id": "old-pic-msg", "at": 1000, "from": "shop 1", "group": "shop", "text": "older pic", "agent": "a1",
        "pictures": [{ "id": "pic-old", "width": 640, "height": 480, "bytes": 123 }]
    })).unwrap();
    let newer: Message = serde_json::from_value(serde_json::json!({
        "seq": 20, "id": "new-pic-msg", "at": 2000, "from": "shop 1", "group": "shop", "text": "newer pic", "agent": "a1",
        "pictures": [{ "id": "pic-new", "width": 640, "height": 480, "bytes": 456 }]
    })).unwrap();
    tower.answers::<at::Media>(&Lines { messages: vec![old, newer] });
    let real = tower.clone();
    let desk = Desk::through("", Arc::new(Watching(std::sync::atomic::AtomicBool::new(true))), move |_| real.clone());
    desk.set_links(vec!["airband://pair?url=http%3A%2F%2F127.0.0.1%3A9&token=t&name=mini".into()]);
    for _ in 0..300 {
        if !desk.shared.state.lock().unwrap().everyone().is_empty() {
            break;
        }
        thread::sleep(Duration::from_millis(10));
    }
    let got = desk.agent_media("a1".into());
    assert_eq!(got.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(), vec!["new-pic-msg", "old-pic-msg"]);
    assert!(desk.owner("old-pic-msg").is_ok(), "older media message resolves its station for fetching pictures/videos");
    desk.stop();
}
