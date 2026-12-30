//! What the phone's screens once worked out for themselves and the desk now says: the message he picked and the
//! words of the place he types, the first run's screens, what Settings show and when, pairing, and what the desk
//! keeps in the folder shared with the app's extensions.
use super::*;

fn link(n: u8) -> String {
    format!("airband://pair?url=http%3A%2F%2F127.0.0.1%3A9&token=t{n}&name=computer%20{n}")
}

#[test]
fn the_message_he_picked_names_where_his_words_go_until_they_are_sent_or_he_looks_elsewhere() {
    let desk = desk_of(two());
    let composer = || desk.view().composer;
    // nothing picked, nobody looked at: his words go wherever they are for
    assert_eq!((composer().picked, composer().placeholder.as_str(), composer().line), (None, "say anything", None));
    // looking at an agent: its name
    desk.look(None, Some("ff one".into()));
    assert_eq!((composer().agent.as_deref(), composer().placeholder.as_str(), composer().shows_to), (Some("ff one"), "message ff one", false));
    // a message picked: whoever wrote it, and a tap on the line lets go of it
    desk.pick(Some("q1".into()));
    let picked = composer();
    assert_eq!((picked.picked.as_deref(), picked.agent.as_deref(), picked.to.as_deref()), (Some("q1"), Some("shop two"), Some("shop two")));
    assert_eq!((picked.placeholder.as_str(), picked.line.as_deref(), picked.shows_to), ("reply to shop two", Some("to shop two \u{b7} tap to deselect"), true));
    desk.pick(None);
    assert_eq!(composer().picked, None);
    // looking elsewhere lets go of it
    desk.pick(Some("q1".into()));
    desk.look(None, None);
    assert_eq!(composer().picked, None);
    // a message no longer in the chat is not picked
    desk.pick(Some("gone".into()));
    assert_eq!((composer().picked, composer().agent), (None, None));
    // what he sends next answers it, and it stays picked
    desk.pick(Some("q1".into()));
    let _ = desk.send("yes".into(), None, None, None);
    assert_eq!(composer().picked.as_deref(), Some("q1"));
    assert_eq!(desk.shared.state.lock().unwrap().computers[0].radio.unsent().last().and_then(|u| u.re.clone()).as_deref(), Some("q1"));
}

#[test]
fn a_pick_stays_through_sends_until_he_lets_go_of_it() {
    let desk = desk_of(two());
    // words for nobody in particular go to the main computer, the one with shop two
    {
        let mut state = desk.shared.state.lock().unwrap();
        state.read.marks.main = Some(state.computers[0].id());
    }
    let last = || desk.shared.state.lock().unwrap().computers[0].radio.unsent().last().map(|u| (u.re.clone(), u.to.clone(), u.text.clone()));
    // on everyone's chat he taps a line of shop two's, and sends twice
    desk.pick(Some("q1".into()));
    assert_eq!(desk.send("first".into(), None, None, None), None);
    // the first answers the line he picked, and is for its agent by id: nothing is read to find who it is for
    assert_eq!(last(), Some((Some("q1".into()), vec!["shop two".to_string()], "first".into())), "the first answers the line he picked");
    let shown = desk.view().composer;
    let to = shown.send_to.expect("the bubble stays");
    assert_eq!((shown.picked.as_deref(), to.name.as_str(), to.undo.as_deref()), (Some("q1"), "shop two", Some("tap to deselect")));
    assert_eq!(shown.placeholder, "message shop two");
    assert_eq!(desk.send("second".into(), None, None, None), None);
    assert_eq!(last(), Some((None, vec!["shop two".to_string()], "second".into())), "the next goes to the same agent");
    // a quick message goes the same way, and the pick stays
    desk.quick("go on".into(), "go on".into(), None, None, None);
    assert_eq!(last().map(|l| l.1), Some(vec!["shop two".to_string()]));
    assert_eq!(desk.view().composer.picked.as_deref(), Some("q1"));
    // he taps the bubble: it is let go, and the next goes wherever the tower works out
    desk.pick(None);
    assert!(desk.view().composer.send_to.is_none());
    assert_eq!(desk.send("third".into(), None, None, None), None);
    assert_eq!(last().map(|l| (l.0, l.1)), Some((None, vec![])));
    // picking another line answers that one first
    desk.pick(Some("q1".into()));
    let _ = desk.send("again".into(), None, None, None);
    desk.pick(Some("d1".into()));
    let _ = desk.send("other".into(), None, None, None);
    assert_eq!(last().map(|l| l.0), Some(Some("d1".into())));
    // answering it with a button keeps it picked: what he types next goes to its agent
    desk.pick(Some("q1".into()));
    let _ = desk.tap("q1".into(), Tapped::Allow);
    assert_eq!(desk.view().composer.picked.as_deref(), Some("q1"));
    let _ = desk.send("and this".into(), None, None, None);
    assert_eq!(last().map(|l| (l.0, l.1)), Some((None, vec!["shop two".to_string()])));
    // looking again where he is keeps it; looking elsewhere lets go of it
    desk.look(None, None);
    assert_eq!(desk.view().composer.picked.as_deref(), Some("q1"));
    desk.look(None, Some("ff one".into()));
    assert_eq!(desk.view().composer.picked, None);
    // its agent put away: no longer picked, and the box is as usual
    desk.look(None, None);
    desk.pick(Some("q1".into()));
    let put_away = |archived: bool| {
        let mut state = desk.shared.state.lock().unwrap();
        state.computers[0].agents[0].archived = archived;
        state.changed();
    };
    put_away(true);
    let shown = desk.view().composer;
    assert_eq!((shown.picked, shown.send_to, shown.placeholder.as_str()), (None, None, "say anything"));
    let _ = desk.send("nobody".into(), None, None, None);
    assert_eq!(last().map(|l| (l.0, l.1)), Some((None, vec![])));
    // its agent ended: the same
    put_away(false);
    desk.pick(Some("q1".into()));
    assert_eq!(desk.view().composer.picked.as_deref(), Some("q1"));
    {
        let mut state = desk.shared.state.lock().unwrap();
        state.computers[0].agents.remove(0);
        state.changed();
    }
    assert_eq!(desk.view().composer.picked, None);
}

#[test]
fn what_settings_show_is_said_only_while_a_screen_of_them_is_open() {
    let desk = desk_of(State::default());
    assert!(desk.view().settings.is_none());
    desk.settings_open(true);
    let shown = desk.view().settings.expect("open: said");
    assert!(!shown.jobs.is_empty() && shown.first_run.is_none());
    desk.settings_open(false);
    assert!(desk.view().settings.is_none());
}

#[test]
fn the_first_run_asks_for_the_coding_agent_then_each_job_then_the_computer_command() {
    let first_run = |desk: &Desk| desk.view().settings.and_then(|s| s.first_run).expect("a first run is open");
    let desk = desk_of(State::default());
    desk.first_run_open(0);
    let start = first_run(&desk);
    let settings = desk.view().settings.unwrap();
    let jobs = settings.jobs.len() as u32;
    let first_tool = settings.coding_tools[0].clone();
    let tool_with_note = settings.coding_tools.iter().find(|t| !t.first.trim().is_empty()).cloned();
    // screen 0 asks which coding agent he uses, and Continue waits until one is picked
    assert_eq!((start.page, start.steps, start.back, start.can_go), (FirstRunPage::Tools, jobs + 2, false, false));
    assert_eq!(desk.first_run_go(), FirstRunNext::Nothing);
    // picking a coding agent enables Continue, defaults summaries to its sign-in, and tailors the last screen
    desk.set_tools(vec![first_tool.id.clone()]);
    let picked = first_run(&desk);
    assert!(picked.can_go);
    assert!(picked.computer.open.contains(&first_tool.name), "{}", picked.computer.open);
    assert_eq!(picked.computer.command, "curl -fsSL https://airband.dev/install.sh | sh");
    assert_eq!(picked.computer.alt_command, "irm https://airband.dev/install.ps1 | iex");
    assert_eq!(picked.computer.tool_note.as_deref(), (!first_tool.first.trim().is_empty()).then_some(first_tool.first.trim()));
    assert_eq!(desk.first_run_go(), FirstRunNext::Moved);
    // every job, then the computer's screen, whose button scans
    for n in 1..=jobs {
        assert!(matches!(first_run(&desk).page, FirstRunPage::Job { .. }), "screen {n}");
        assert_eq!(desk.first_run_go(), FirstRunNext::Moved);
    }
    let computer = first_run(&desk);
    assert_eq!((computer.page, computer.go, computer.paste, computer.done), (FirstRunPage::Computer, FirstRunGo::Scan, true, false));
    assert_eq!(desk.first_run_go(), FirstRunNext::Scan);
    desk.first_run_back();
    assert!(matches!(first_run(&desk).page, FirstRunPage::Job { .. }));
    desk.first_run_close();
    assert!(desk.view().settings.is_none());
    // paired already: the last job finishes it, and there is no computer's screen
    let paired = desk_of(two());
    if let Some(tool) = tool_with_note {
        paired.set_tools(vec![tool.id]);
        paired.first_run_open(jobs);
        let last_job = first_run(&paired);
        assert_eq!(last_job.steps, jobs + 1);
        assert_eq!(last_job.computer.tool_note.as_deref(), Some(tool.first.trim()));
    } else {
        paired.first_run_open(jobs);
        assert_eq!(first_run(&paired).steps, jobs + 1);
    }
    assert_eq!(paired.first_run_go(), FirstRunNext::Finish);
}

#[test]
fn on_windows_the_computer_setup_shows_powershell_first() {
    let host = Arc::new(Watching(std::sync::atomic::AtomicBool::new(true)));
    let pc = HostDevice { kind: DeviceKind::Pc, ..HostDevice::default() };
    let desk = Desk { shared: Arc::new(Shared::new(State::default(), host, crate::choices::Chooser::open("", pc), Arc::default(), crate::keys::pretend, None)), data_dir: String::new() };
    desk.first_run_open(0);
    let last_tool = desk.view().settings.unwrap().coding_tools.last().unwrap().clone();
    desk.set_tools(vec![last_tool.id]);
    let setup = desk.view().settings.and_then(|s| s.first_run).unwrap().computer;
    assert!(setup.open.contains(&last_tool.name), "{}", setup.open);
    assert_eq!(setup.command, "irm https://airband.dev/install.ps1 | iex");
    assert_eq!(setup.alt_command, "curl -fsSL https://airband.dev/install.sh | sh");
    assert!(setup.then.contains("paste here"), "{}", setup.then);
}

#[test]
fn a_device_added_by_another_of_his_goes_on_to_choose_only_what_listens_and_what_speaks() {
    let first_run = |desk: &Desk| desk.view().settings.and_then(|s| s.first_run).expect("a first run is open");
    let desk = desk_of(two());
    desk.first_run_open(0);
    desk.first_run_joined();
    let ears = first_run(&desk);
    assert_eq!((ears.page, ears.at, ears.steps, ears.back, ears.can_go, ears.paste, ears.done), (FirstRunPage::Job { job: ChoiceJob::Ears }, 0, 2, false, true, false, false));
    assert_eq!(desk.first_run_go(), FirstRunNext::Moved);
    let voice = first_run(&desk);
    assert_eq!((voice.page, voice.back), (FirstRunPage::Job { job: ChoiceJob::Voice }, true));
    desk.first_run_back();
    assert_eq!(first_run(&desk).page, FirstRunPage::Job { job: ChoiceJob::Ears });
    assert_eq!(desk.first_run_go(), FirstRunNext::Moved);
    assert_eq!(desk.first_run_go(), FirstRunNext::Finish);
    // with no first run open it changes nothing
    desk.first_run_close();
    desk.first_run_joined();
    assert!(desk.view().settings.is_none());
}

#[test]
fn on_a_mac_the_desk_says_mac_where_the_phone_says_phone() {
    // the kind is the host's, taken once as the desk is made
    let host = Arc::new(Watching(std::sync::atomic::AtomicBool::new(true)));
    let mac = HostDevice { kind: DeviceKind::Mac, ..HostDevice::default() };
    let desk = Desk { shared: Arc::new(Shared::new(State::default(), host, crate::choices::Chooser::open("", mac), Arc::default(), crate::keys::pretend, None)), data_dir: String::new() };
    let unread = desk.links_read(KeptLinks::Unread);
    assert_eq!(unread.told.as_deref(), Some("Can\u{2019}t read your pairings yet. Unlock your Mac."));
    assert_eq!(unread.not_kept, "Couldn\u{2019}t save your pairings on this Mac.");
    // the phone's words are as they were
    let phone = desk_of(State::default()).links_read(KeptLinks::Unread);
    assert_eq!(phone.told.as_deref(), Some("Can\u{2019}t read your pairings yet. Unlock your phone."));
    assert_eq!(phone.not_kept, "Couldn\u{2019}t save your pairings on this phone.");
}

#[test]
fn pairing_writes_nothing_over_links_it_has_not_read_and_keeps_each_link_once() {
    let desk = desk_of(State::default());
    let told = |why: &str| LinksNow { keep: None, told: Some(why.into()), not_kept: super::super::pairing::not_kept(DeviceKind::Phone) };
    let unread = told(&super::super::pairing::links_unread(DeviceKind::Phone));
    // what is not a link is said so, whatever else
    assert_eq!(desk.pair("hello".into()), told(super::super::pairing::NOT_A_LINK));
    // until the kept links are read, nothing is kept in their place
    assert_eq!(desk.pair(link(1)), unread);
    assert_eq!(desk.forget_all(), unread);
    assert_eq!(desk.links_read(KeptLinks::Unread), unread);
    assert_eq!(desk.links_read(KeptLinks::Found { links: vec![link(1)] }).keep, Some(vec![link(1)]));
    // read once: not again, so a later unlock does not undo what he did since
    assert_eq!(desk.links_read(KeptLinks::Nothing).keep, None);
    // a link he has already is nothing new; another is added
    assert_eq!(desk.pair(format!(" {} ", link(1))).keep, None);
    assert_eq!(desk.pair(link(2)).keep, Some(vec![link(1), link(2)]));
    assert_eq!(desk.forget_all().keep, Some(Vec::new()));
    desk.stop();
}

#[test]
fn the_desk_keeps_the_colours_and_the_tile_in_the_shared_folder_itself_when_they_change() {
    let dir = temp_dir("kept-shared");
    let mut state = two();
    state.computers[0].agents[0].state = AgentState::Asking;
    let desk = desk_of(state);
    // with no folder, nothing is kept and nothing is to be drawn
    assert_eq!(desk.view().tile, DeskTile::default());
    let folder = crate::SharedFolder::new(dir.display().to_string());
    desk.use_shared(folder.clone());
    // kept on a thread of its own: the view after has what became of it
    let kept = || {
        desk.view();
        desk.shared_kept();
        desk.view()
    };
    let view = kept();
    assert_eq!((view.tile.written, view.tile.shown), (1, 1));
    assert_eq!(folder.colours(), view.colours);
    assert!(matches!(folder.tile().small, crate::TileShows::Waiting { .. }));
    // nothing changed: nothing written again
    assert_eq!(desk.view().tile, view.tile);
    // what is waiting changes: written, and drawn again
    desk.shared.state.lock().unwrap().computers[0].agents[0].state = AgentState::Working;
    let after = kept().tile;
    assert_eq!((after.written, after.shown), (2, 2));
    assert!(!matches!(folder.tile().small, crate::TileShows::Waiting { .. }));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_page_open_on_his_screen_reads_its_part_of_the_view_and_only_while_it_is_open() {
    let desk = desk_of(two());
    let ids = |m: Vec<ChatMessage>| m.into_iter().map(|m| m.id).collect::<Vec<_>>();
    assert!(desk.view().context.is_none() && desk.view().reach.is_none());
    // the context of a question: what was said before it, the same as asked for it alone
    desk.context_open(Some("q1".into()));
    assert_eq!(desk.view().context.map(ids), Some(ids(desk.thread("q1".into()))));
    desk.context_open(None);
    assert!(desk.view().context.is_none());
    // the connection page: each computer
    desk.connection_open(true);
    assert_eq!(desk.view().reach.map(|r| r.len()), Some(2));
    desk.connection_open(false);
    assert_eq!(desk.view().reach, None);
}
