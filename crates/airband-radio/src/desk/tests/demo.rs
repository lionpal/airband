//! The demo, as the app uses it: opened, read, answered, spoken to and left, through the desk and the outbox any
//! computer's chat goes through.
use super::fake::FakeTower;
use super::*;
use airband_core::radio::{Feed, wire::at};

fn host() -> Arc<dyn DeskHost> {
    Arc::new(Watching(std::sync::atomic::AtomicBool::new(true)))
}
fn temp(name: &str) -> String {
    let dir = std::env::temp_dir().join(format!("airband-demo-{name}-{}", random_hex(4)));
    std::fs::create_dir_all(&dir).unwrap();
    dir.display().to_string()
}
/// A desk with no computers, as the app opens it on this folder.
fn opened(dir: &str) -> Desk {
    let desk = Desk::alone(dir, host());
    {
        let mut state = desk.shared.state.lock().unwrap();
        state.demo = KeptDemo::open(dir);
        state.read = ReadMarks::load(dir);
        state.colours = colours::Colours::open(dir, 6);
    }
    desk
}
/// What the desk shows once this is so of it.
fn until(desk: &Desk, what: &str, fact: impl Fn(&DeskView) -> bool) -> DeskView {
    for _ in 0..500 {
        desk.shown();
        let view = desk.view();
        if fact(&view) {
            return view;
        }
        thread::sleep(Duration::from_millis(10));
    }
    panic!("never: {what}. The chat: {:?}, waiting {:?}", desk.view().feed.iter().map(|m| m.text.clone()).collect::<Vec<_>>(), desk.view().sending.len());
}
/// The demo opened on it, once its chat is here.
fn in_demo(desk: &Desk) -> DeskView {
    desk.open_demo();
    until(desk, "the demo's chat", |v| v.online && v.feed.len() == 4)
}
fn radio(desk: &Desk) -> Arc<Radio> {
    desk.shared.state.lock().unwrap().computers.iter().find(|c| c.is_demo()).map(|c| c.radio.clone()).unwrap()
}
/// How many times a line of his reads this, in the chat and on its way to it.
fn times(v: &DeskView, text: &str) -> usize {
    v.feed.iter().filter(|m| m.his && m.text == text).count() + v.sending.iter().filter(|o| o.text == text).count()
}
/// The lines agents said after his line that reads this.
fn after(v: &DeskView, text: &str) -> Vec<String> {
    let his = v.feed.iter().position(|m| m.his && m.text == text).unwrap();
    v.feed[his + 1..].iter().take_while(|m| !m.his).map(|m| m.text.clone()).collect()
}
fn went(desk: &Desk, text: &str) -> DeskView {
    until(desk, text, |v| v.sending.is_empty() && times(v, text) > 0 && !after(v, text).is_empty())
}

#[test]
fn the_demo_is_read_answered_spoken_to_and_left_and_each_line_of_his_is_there_once() {
    let dir = temp("whole");
    let desk = opened(&dir);
    assert!(!desk.view().paired);
    let v = in_demo(&desk);
    // a computer that says it is a demo, with its agents, their report, a question and a request for leave
    assert!(v.paired && v.demo && !v.near && v.main_computer.as_deref() == Some("demo"), "{:?}", v.stations);
    assert_eq!(v.stations.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["Demo computer"]);
    assert!(v.rooms.len() == 2 && v.rooms.iter().all(|r| r.name.starts_with("demo ") && r.colour.is_some()));
    assert!(v.rooms.iter().flat_map(|r| &r.members).all(|m| m.tool_name.is_empty() && m.model.is_empty()));
    let question = v.feed.iter().find(|m| m.open && !m.permission).unwrap().clone();
    let leave = v.feed.iter().find(|m| m.open && m.permission).unwrap().clone();
    assert_eq!((question.options.len(), leave.options.clone()), (2, vec!["Allow".to_string(), "Deny".to_string()]));
    // a report opens whole
    let report = v.feed.iter().find(|m| m.long).unwrap();
    let script = crate::demo::script();
    let line = |id: &str| script.lines.iter().find(|l| l.id == id).unwrap();
    assert_eq!(desk.full(report.id.clone()).unwrap(), line(&report.id).whole.clone().unwrap());

    desk.tap(leave.id.clone(), Tapped::Allow).unwrap();
    let v = went(&desk, "Allow");
    let crate::demo::Is::Permission { allow, .. } = &line(&leave.id).is else { panic!("{} is a permission", leave.id) };
    assert_eq!((times(&v, "Allow"), after(&v, "Allow")), (1, vec![allow.clone()]));
    assert!(v.feed.iter().all(|m| m.id != leave.id || !m.open));

    desk.tap(question.id.clone(), Tapped::Option { index: 1 }).unwrap();
    let v = went(&desk, "Keep both");
    assert_eq!((times(&v, "Keep both"), after(&v, "Keep both").len()), (1, 1));
    let crate::demo::Is::Question { options } = &line(&question.id).is else { panic!("{} is a question", question.id) };
    assert_eq!(after(&v, "Keep both"), [options[1].reply.clone()]);
    until(&desk, "nobody waits on him", |v| v.rooms.iter().flat_map(|r| &r.members).all(|m| m.state != AgentState::Asking));

    // words to the agent he is looking at
    assert_eq!(desk.send("How is it going?".into(), None, None, Some("demo-shop-1".into())), None);
    let v = went(&desk, "How is it going?");
    assert_eq!((times(&v, "How is it going?"), after(&v, "How is it going?").len()), (1, 1));
    assert_eq!(after(&v, "How is it going?"), std::slice::from_ref(&script.reply));
    // words with nothing to say who they are for: nothing is read into them, and he is asked
    assert_eq!(desk.send("demo shop two, stop".into(), None, None, None), None);
    let v = until(&desk, "who is it for", |v| v.asking.is_some());
    assert_eq!(v.asking.map(|a| a.choices.len()), Some(4));
    desk.choose("demo-site-1".into());
    let v = went(&desk, "demo shop two, stop");
    assert_eq!((times(&v, "demo shop two, stop"), after(&v, "demo shop two, stop").len()), (1, 1));
    // a tag names one
    desk.send("@demoshop2 thanks".into(), None, None, None);
    let v = went(&desk, "@demoshop2 thanks");
    assert_eq!((times(&v, "@demoshop2 thanks"), after(&v, "@demoshop2 thanks").len()), (1, 1));
    // words he said aloud go the same way, under the id of their recording, which then goes
    let rec = desk.shared.senses.takes.begin(crate::takes::Aim::default());
    let take = rec.id.clone();
    desk.shared.senses.takes.ended(rec, crate::ears::Got::Words(Some("spoken words".into())));
    let back = send::deliver(&desk.shared, "spoken words".into(), None, None, None, Some("demo-site-1".into()), Some(take.clone()), None, None);
    assert_eq!(back, None);
    let v = went(&desk, "spoken words");
    assert_eq!((times(&v, "spoken words"), after(&v, "spoken words").len(), v.takes.len()), (1, 1, 0));
    assert!(v.feed.iter().any(|m| m.id == take) && desk.shared.senses.takes.all().is_empty());
    // every line of his is in the chat once, by id
    let mut ids: Vec<&String> = v.feed.iter().map(|m| &m.id).collect();
    ids.sort();
    let all = ids.len();
    ids.dedup();
    assert_eq!(ids.len(), all);

    // nothing of it went over a network: the link has no way to one, and the demo gave no address to try
    let link = &radio(&desk).link;
    assert!(link.off_network() && !link.by_relay() && !link.untried());
    assert!(link.lines().iter().all(|l| matches!(l, crate::link::Line::Step(s) if s.way == crate::link::Way::Paired)), "{:?}", link.trail());

    desk.leave_demo();
    let v = desk.view();
    assert!(!v.paired && !v.demo && v.feed.is_empty() && v.stations.is_empty() && v.focus == DeskFocus::default());
    // and nothing of it is left on the device
    let marks = ReadMarks::load(&dir).marks;
    assert!(marks.upto.keys().all(|a| !a.starts_with("demo")), "{:?}", marks.upto);
    assert!(desk.shared.state.lock().unwrap().colours.all().is_empty());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_demo_is_there_again_after_the_app_closes_until_it_is_left() {
    let dir = temp("again");
    let desk = opened(&dir);
    in_demo(&desk);
    desk.stop();
    // opened again with no computer paired: there, from its beginning
    let desk = opened(&dir);
    assert!(desk.set_links(Vec::new()).links.is_empty());
    let v = until(&desk, "the demo's chat", |v| v.online && v.feed.len() == 4);
    assert!(v.demo);
    // a connection made afresh is to the same demo
    desk.send("hello".into(), None, None, Some("demo-shop-1".into()));
    went(&desk, "hello");
    desk.reconnect();
    let v = until(&desk, "asked afresh", |v| v.online);
    assert_eq!(times(&v, "hello"), 1);
    desk.leave_demo();
    let desk = opened(&dir);
    desk.set_links(Vec::new());
    assert!(!desk.view().paired);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_demo_goes_when_a_computer_is_paired_and_is_told_nothing_about_this_phone() {
    let link = "airband://pair?url=http%3A%2F%2F127.0.0.1%3A9&token=t&name=studio".to_string();
    let dir = temp("paired");
    let tower = Arc::new(FakeTower::default());
    tower.answers::<at::Feed>(&Feed { station: "studio".into(), ..Feed::default() });
    tower.answers::<at::Push>(&Default::default());
    let real = tower.clone();
    let desk = Desk::through(&dir, host(), move |_| real.clone());
    desk.shared.state.lock().unwrap().demo = KeptDemo::open(&dir);
    in_demo(&desk);
    desk.set_push(PushService::Apns, "where-to-wake-it".into());
    desk.set_tools(vec!["some-tool".into()]);
    desk.set_summary_brief("Short.".into()).unwrap();
    // what a round tells a computer it is owed: none of it is owed the demo, sent to it, or shown as owed
    let (id, epoch) = { let state = desk.shared.state.lock().unwrap(); (state.computers[0].id(), state.computers[0].epoch) };
    tell::tell_owed(&desk.shared, &radio(&desk), &id, epoch);
    {
        let state = desk.shared.state.lock().unwrap();
        let told = &state.intents.now;
        assert!(told.push.as_ref().is_some_and(|i| i.per.is_empty()) && told.tools.as_ref().is_some_and(|i| i.per.is_empty()) && told.brief.as_ref().is_some_and(|i| i.per.is_empty()), "{told:?}");
    }
    assert!(desk.view().intents.is_empty());
    // a link that is not one changes nothing
    assert!(desk.set_links(vec!["nonsense".into()]).unread.is_some());
    assert!(desk.view().demo);
    // a computer of his: the demo goes, and it is told where this phone is
    assert_eq!(desk.set_links(vec![link.clone()]).links, vec![link]);
    let v = until(&desk, "his computer", |v| v.online && !v.demo);
    assert_eq!(v.stations.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["studio"]);
    until(&desk, "his computer is told where this phone is", |_| tower.asked_on::<at::Push>() > 0);
    // and with one paired the demo does not open, now or when it is gone again
    desk.open_demo();
    assert!(!desk.view().demo);
    desk.set_links(Vec::new());
    assert!(!desk.view().paired);
    desk.stop();
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn what_is_answered_on_the_demo_twice_is_answered_once_and_what_it_cannot_do_it_says() {
    let desk = Desk::alone("", host());
    let v = in_demo(&desk);
    let leave = v.feed.iter().find(|m| m.permission).unwrap().id.clone();
    let link = radio(&desk).link.clone();
    let say = |u: &Utterance| link.call::<at::Utterance>(None, &Default::default(), u).unwrap();
    let no = Utterance { id: "u1".into(), text: "Deny".into(), re: Some(leave.as_str().into()), act: Some(Act::Verdict { allow: false, always: false }), ..Default::default() };
    say(&no);
    say(&no);
    // another answer to a request that is over does nothing
    let again = Utterance { id: "u2".into(), act: Some(Act::Verdict { allow: true, always: false }), ..Utterance { text: "Allow".into(), re: Some(leave.as_str().into()), ..Default::default() } };
    assert!(matches!(say(&again), airband_core::radio::Outcome::Answered { reply } if (reply.came == airband_core::radio::Came::RequestOver)));
    let v = went(&desk, "Deny");
    assert_eq!((times(&v, "Deny"), times(&v, "Allow"), after(&v, "Deny").len()), (1, 0, 1));
    // what only a real computer does is refused in words that say so
    assert_eq!(radio(&desk).recent().err(), Some(RadioError::Told { reason: crate::demo::script().cannot }));
    desk.leave_demo();
}

#[test]
fn what_answers_him_is_handed_to_be_read_aloud_until_it_is_heard() {
    let tower = crate::demo::DemoTower::open();
    let link = crate::link::Link::through(tower.clone(), crate::link::Trail::open(None, crate::engines::DeviceKind::Phone));
    let said = Utterance { id: "u1".into(), text: "hello".into(), to: vec!["demo-shop-1".into()], ..Default::default() };
    let say = || link.call::<at::Utterance>(None, &Default::default(), &said).unwrap();
    say();
    say();
    let t = link.next(false, "").unwrap().unwrap();
    let script = crate::demo::script();
    let shop_one = script.agents.iter().find(|a| a.id.as_str() == "demo-shop-1").unwrap();
    assert_eq!((t.agent.as_str(), t.say.clone(), t.words.clone()), ("demo-shop-1", crate::demo::aloud(shop_one, &script.reply), script.reply.clone()));
    // lost on the way: handed again
    assert_eq!(link.next(false, "").unwrap().map(|again| again.id), Some(t.id.clone()));
    link.call::<at::Heard>(None, &Default::default(), &Heard { id: t.id }).unwrap();
    assert_eq!(link.call::<at::Ready>(None, &Default::default(), &Default::default()).unwrap().waiting, 0);
    // left: whatever waits on it ends, and nothing more is answered
    let waiting = thread::spawn(move || link.next(false, ""));
    tower.leave();
    assert!(waiting.join().unwrap().is_err());
}

#[test]
fn a_demo_chat_reply_stays_in_chat_while_the_live_panel_is_open() {
    let dir = temp("live");
    let desk = opened(&dir);
    in_demo(&desk);
    desk.show_live(true);
    let before = desk.view().live;
    // what the agents said, and the step the one at work is on
    assert!(before.iter().any(|i| i.kind == LiveKind::Doing && i.agent == "demo-site-2"), "{before:?}");
    let existing = desk.view().feed.iter().filter(|m| !m.his && m.agent.as_deref() == Some("demo-shop-1")).count();
    assert_eq!(desk.send("How is it going?".into(), None, None, Some("demo-shop-1".into())), None);
    let v = until(&desk, "the answer in chat", |v| v.feed.iter().filter(|m| !m.his && m.agent.as_deref() == Some("demo-shop-1")).count() > existing);
    assert!(v.live.iter().all(|i| matches!(i.kind, LiveKind::Doing | LiveKind::Note)));
    desk.show_live(false);
    assert!(desk.view().live.is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_empty_demo_is_a_computer_that_answers_with_no_agents_and_says_so_once_it_has() {
    let dir = temp("empty");
    let desk = opened(&dir);
    // a demo with its agents open already (from an earlier launch) is left for the empty one
    in_demo(&desk);
    desk.open_empty_demo();
    let view = until(&desk, "the empty demo answering with no agents", |v| v.online && v.no_agents);
    assert!(view.rooms.is_empty() && view.feed.is_empty(), "the empty demo has agents or lines: {:?}", view.rooms);
    // with no agent to name, the hint is the one that starts one
    assert_eq!(view.composer.hint, Some(DeskMicHint { example: None }));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_agent_in_the_demo_is_renamed_from_its_menu_and_a_name_another_has_is_refused() {
    let dir = temp("rename");
    let desk = opened(&dir);
    in_demo(&desk);
    let member = |id: &str| desk.view().rooms.iter().flat_map(|r| r.members.clone()).find(|m| m.id == id).unwrap();
    assert!(member("demo-shop-1").renames, "its computer says it can be renamed");
    desk.look(None, Some("demo-shop-1".into()));
    let items = desk.view().agent_menu.map(|m| m.items).unwrap_or_default();
    assert!(items.contains(&crate::desk::agent_menu::DeskMenuItem::Rename) && items.contains(&crate::desk::agent_menu::DeskMenuItem::CreateAgent), "{items:?}");
    // with its team's name in front, shown as he typed it, at once and on the next look
    assert_eq!(desk.rename_agent("demo-shop-1".into(), "  Demo Shop Invoices ".into()), Ok("demo shop invoices".into()));
    assert_eq!((member("demo-shop-1").callsign, member("demo-shop-1").badge), ("demo shop invoices".to_string(), "DI".to_string()));
    until(&desk, "the roster carries the new name", |v| v.rooms.iter().flat_map(|r| r.members.iter()).any(|m| m.id == "demo-shop-1" && m.callsign == "demo shop invoices"));
    // without it, the same name, shown alone
    assert_eq!(desk.rename_agent("demo-shop-1".into(), "invoices".into()), Ok("demo shop invoices".into()));
    until(&desk, "the roster carries the name shown alone", |v| v.rooms.iter().flat_map(|r| r.members.iter()).any(|m| m.id == "demo-shop-1" && m.callsign == "invoices"));
    // the same name for another agent of its team is refused, saying why, and nothing changes
    let refused = desk.rename_agent("demo-shop-2".into(), "invoices".into());
    assert_eq!(refused, Err(RadioError::Told { reason: "You already have an agent called demo shop invoices.".into() }));
    assert_eq!(member("demo-shop-2").callsign, "demo shop 2");
    let _ = std::fs::remove_dir_all(dir);
}

/// The demo's pretend adding and clients, for development builds and UI tests: the words of a real adding at each
/// stage, his yes going on to the demo's computer, and a pretend client disconnected. None of it with a computer
/// of his paired, and no meeting is ever opened.
#[test]
fn the_demos_pretend_adding_and_clients_say_what_a_real_one_says() {
    let dir = temp("demo-join");
    let desk = opened(&dir);
    in_demo(&desk);
    desk.demo_join("inviter-asking".into());
    let asking = desk.join_view().expect("the pretend adding");
    assert_eq!((asking.stage, asking.title.as_str(), asking.yes.as_deref(), asking.owner), (JoinStage::Asking, "Add PC?", Some("Add"), true));
    assert!(asking.code.as_deref().is_some_and(|c| c.len() == 7), "no check code: {:?}", asking.code);
    desk.join_yes();
    let start = std::time::Instant::now();
    while desk.join_view().is_some_and(|v| v.stage != JoinStage::Done) {
        assert!(start.elapsed() < Duration::from_secs(10), "the pretend adding never ended");
        thread::sleep(Duration::from_millis(20));
    }
    let done = desk.join_view().unwrap();
    assert_eq!(done.title, "PC was added");
    assert!(done.computers.iter().all(|c| c.added) && !done.computers.is_empty());
    desk.join_cancel();
    assert!(desk.join_view().is_none());

    desk.demo_join("joiner-showing".into());
    let showing = desk.join_view().unwrap();
    assert!(showing.qr.is_some() && showing.link.is_none() && showing.copy.is_none(), "a joiner's code is a QR alone");
    desk.join_cancel();

    let list = desk.clients();
    let names: Vec<&str> = list.rows.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(names, ["iPhone (this phone)", "Mac", "PC"]);
    assert!(list.rows[0].you && list.rows[0].disconnect.is_none() && list.rows[1..].iter().all(|r| r.disconnect.as_ref().is_some_and(|d| d.owner)));
    let said = desk.disconnect_client(list.rows[2].id.clone());
    assert!(said.starts_with("PC was disconnected from "), "{said}");
    assert_eq!(desk.clients().rows.len(), 2);
    drop(std::fs::remove_dir_all(&dir));
}

#[test]
fn the_demos_agents_list_commands_and_one_team_shares_its_own() {
    let dir = temp("commands");
    let desk = opened(&dir);
    in_demo(&desk);
    desk.typing("/".into(), None);
    until(&desk, "every agent's list", |v| v.commands.as_ref().is_some_and(|c| !c.asking));
    let rows = desk.command_rows().unwrap();
    let pile = |name: &str, team: &str| rows.iter().find(|r| r.name == name && r.team == team).map(|r| r.agents.iter().map(|a| a.id.as_str()).collect::<Vec<_>>());
    assert_eq!(pile("design", "demo shop"), Some(vec!["demo-shop-1", "demo-shop-2"]));
    assert_eq!(pile("design", "demo site"), Some(vec!["demo-site-1", "demo-site-2"]));
    assert_eq!(pile("refunds", "demo shop"), Some(vec!["demo-shop-1"]));
    let _ = std::fs::remove_dir_all(&dir);
}

/// The demo computer says its terminal chats do not come back after a restart, and the New chat card offers its
/// two pretend accounts: the screens that show them can be seen in the demo.
#[test]
fn the_demo_offers_its_accounts_and_its_terminal_chats_switch() {
    let dir = temp("starts");
    let desk = opened(&dir);
    let v = in_demo(&desk);
    let demo = v.stations[0].id.clone();
    assert!(!desk.terminal_chats_come_back(demo.clone(), None).unwrap());
    assert!(desk.terminal_chats_come_back(demo.clone(), Some(true)).unwrap());
    let starts = desk.chat_starts(Some(demo)).unwrap();
    // one row a tool, each as the account it uses now: the one not in use is not offered
    let accounts: Vec<&str> = starts.iter().filter_map(|s| s.account.as_deref()).collect();
    assert!(accounts.contains(&"personal") && !accounts.contains(&"work"), "{accounts:?}");
    assert_eq!(starts.iter().map(|s| s.tool.as_str()).collect::<HashSet<_>>().len(), starts.len());
}
