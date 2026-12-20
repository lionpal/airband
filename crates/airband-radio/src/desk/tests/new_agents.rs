//! His defaults for new agents, and the New agent card: what his computers say each tool has, his defaults kept
//! the same on every computer (one away told when it is back, the newest of each winning), the question before
//! a default that lets new agents do everything, and the card's start. Against stand-in towers that keep the
//! defaults as a tower does ([`airband_core::defaults::AgentDefaults::take`]).
use super::fake::FakeTower;
use super::*;
use airband_core::defaults::{AgentDefaults, DefaultRow, DefaultsHere, FolderGuess, ToolDefaults};
use airband_core::radio::wire::{Done, at};
use airband_core::radio::{Feed, ProjectMade, RosterEntry};
use airband_core::settings::{Role, SettingChoice};

fn link(n: u8) -> String {
    format!("airband://pair?url=http%3A%2F%2F127.0.0.1%3A9&token=t{n}&name=computer%20{n}")
}
fn entry(id: &str, team: &str) -> RosterEntry {
    serde_json::from_value(serde_json::json!({ "id": id, "callsign": { "project": "shop", "number": "one", "named": false }, "team": team, "harness": "tool", "waiting": false, "state": "idle", "subagents": 0, "held": true, "reach": { "kind": "reaches" } })).unwrap()
}
fn choice(id: &str, widest: bool) -> SettingChoice {
    SettingChoice { id: id.into(), name: id.to_uppercase(), widest }
}
/// What the tool's row says, as a computer reads it: a model, a mode whose widest is `all`, and a setting no
/// code in the app knows of.
fn tools() -> Vec<ToolDefaults> {
    vec![ToolDefaults {
        harness: "tool".into(),
        name: "Tool".into(),
        settings: vec![
            DefaultRow { opens_with: None, id: "model".into(), role: Role::Model, name: "Model".into(), choices: vec![choice("big", false), choice("small", false)] },
            DefaultRow { opens_with: None, id: "mode".into(), role: Role::Access, name: "Permissions".into(), choices: vec![choice("ask", false), choice("all", true)] },
            DefaultRow { opens_with: None, id: "voice".into(), role: Role::Speed, name: "Voice".into(), choices: vec![choice("loud", false), choice("quiet", false)] },
        ],
        found: true,
    }]
}
/// A stand-in computer with one agent in the team `/w/shop`, that keeps his defaults as a tower does.
fn tower(name: &str) -> (Arc<FakeTower>, Arc<Mutex<AgentDefaults>>) {
    let t = Arc::new(FakeTower::default());
    t.answers::<at::Feed>(&Feed { station: name.into(), roster: vec![entry(&format!("{name}-a1"), "/w/shop")], seq: 1, ..Feed::default() });
    t.answers::<at::Teams>(&Done {});
    t.answers::<at::Tools>(&Done {});
    t.answers::<at::Project>(&ProjectMade { say: "Started.".into(), team: "shop".into(), id: airband_core::ids::TeamId::new("/w/shop"), effect: None });
    let held = Arc::new(Mutex::new(AgentDefaults::default()));
    let kept = held.clone();
    t.makes::<at::Defaults>(move |ask| {
        let mut h = kept.lock().unwrap();
        h.take(ask.defaults.clone());
        let folder = ask.team.as_ref().map(|t| FolderGuess { path: t.to_string(), shown: "~/shop".into(), make: false, name: String::new() });
        Ok(DefaultsHere { defaults: h.clone(), tools: tools(), folder, usual: Some("tool".into()) })
    });
    (t, held)
}
fn desk_with(dir: &std::path::Path, towers: Vec<(String, Arc<FakeTower>)>) -> Desk {
    let host = Arc::new(Watching(std::sync::atomic::AtomicBool::new(true)));
    Desk::through(dir.to_str().unwrap(), host, move |l| towers.iter().find(|(k, _)| k == l).map(|(_, t)| t.clone()).unwrap_or_default())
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
fn temp(what: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("airband-new-agents-{what}-{}", random_hex(4)));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}
fn mode(d: &Mutex<AgentDefaults>) -> Option<String> {
    d.lock().unwrap().value("tool", "mode").map(String::from)
}
/// The page, once a computer has said what it starts.
fn page(desk: &Desk) -> crate::desk::new_agents::DeskNewAgents {
    assert!(until(|| {
        desk.load_new_agents();
        !desk.new_agents().tools.is_empty()
    }));
    desk.new_agents()
}

#[test]
fn a_setting_a_tools_row_has_is_on_the_page_with_no_code_for_it_and_unset_is_the_tools_own() {
    let dir = temp("rows");
    let (laptop, _) = tower("laptop");
    let desk = desk_with(&dir, vec![(link(1), laptop)]);
    desk.set_links(vec![link(1)]);
    let page = page(&desk);
    desk.stop();
    let tool = &page.tools[0];
    assert_eq!(tool.settings.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(), ["model", "mode", "voice"]);
    let voice = &tool.settings[2];
    assert_eq!((voice.value.as_deref(), voice.shown.as_str(), voice.choices.len()), (None, airband_core::defaults::UNSET, 2));
    assert!(voice.choices.iter().all(|c| !c.chosen && c.asks_first.is_none()));
}

#[test]
fn a_default_that_lets_new_agents_do_everything_is_made_at_once_and_reaches_every_computer() {
    let dir = temp("widest");
    let (laptop, held) = tower("laptop");
    let desk = desk_with(&dir, vec![(link(1), laptop)]);
    desk.set_links(vec![link(1)]);
    page(&desk);
    // he is never asked first
    desk.set_new_agent_default("tool".into(), "mode".into(), Some("all".into())).unwrap();
    assert!(desk.new_agents().asking.is_none());
    assert!(until(|| mode(&held).as_deref() == Some("all")));
    let shown = desk.new_agents();
    assert!(shown.tools[0].settings[1].choices.iter().find(|c| c.id == "all").is_some_and(|c| c.chosen && c.asks_first.is_none()));
    // a value that does not ask is made at once; cleared, it is the tool's own
    desk.set_new_agent_default("tool".into(), "model".into(), Some("big".into())).unwrap();
    desk.set_new_agent_default("tool".into(), "mode".into(), None).unwrap();
    assert!(until(|| mode(&held).is_none() && held.lock().unwrap().value("tool", "model") == Some("big")));
    let shown = desk.new_agents();
    desk.stop();
    assert_eq!(shown.tools[0].settings[0].shown, "BIG");
}

#[test]
fn a_computer_away_during_a_change_is_told_when_it_is_back_and_one_made_elsewhere_reaches_the_others() {
    let dir = temp("away");
    let (laptop, on_laptop) = tower("laptop");
    let (mini, on_mini) = tower("mini");
    mini.away.store(true, std::sync::atomic::Ordering::SeqCst);
    let desk = desk_with(&dir, vec![(link(1), laptop.clone()), (link(2), mini.clone())]);
    desk.set_links(vec![link(1), link(2)]);
    page(&desk);
    desk.set_new_agent_default("tool".into(), "mode".into(), Some("ask".into())).unwrap();
    assert!(until(|| mode(&on_laptop).as_deref() == Some("ask")));
    assert_eq!(mode(&on_mini), None);
    // back: it catches up from this phone
    mini.away.store(false, std::sync::atomic::Ordering::SeqCst);
    assert!(until(|| mode(&on_mini).as_deref() == Some("ask")));
    // a newer one made on another device reaches the laptop: this phone takes it, and passes it on
    on_laptop.lock().unwrap().set("tool", "mode", Some("all".into()), "other-device", airband_core::clock::now_ms() + 60_000);
    desk.load_new_agents();
    assert!(until(|| mode(&on_mini).as_deref() == Some("all")));
    // an older one arriving late changes nothing
    on_mini.lock().unwrap().take(AgentDefaults { tools: [("tool".to_string(), [("mode".to_string(), airband_core::defaults::DefaultValue { value: Some("ask".into()), stamp: airband_core::defaults::Stamp { at: 1, by: "old".into() } })].into())].into() });
    desk.load_new_agents();
    thread::sleep(Duration::from_millis(100));
    let shown = desk.new_agents().tools[0].settings[1].value.clone();
    desk.stop();
    assert_eq!((mode(&on_laptop).as_deref(), mode(&on_mini).as_deref(), shown.as_deref()), (Some("all"), Some("all"), Some("all")));
}

#[test]
fn the_card_has_his_defaults_in_place_and_starts_the_agent_with_what_he_chose() {
    let dir = temp("card");
    let (laptop, _) = tower("laptop");
    let desk = desk_with(&dir, vec![(link(1), laptop.clone())]);
    desk.set_links(vec![link(1)]);
    page(&desk);
    desk.set_new_agent_default("tool".into(), "model".into(), Some("small".into())).unwrap();
    let room = looked(&desk, None, None).rooms[0].id.clone();
    let card = desk.new_agent_card(room.clone(), None, None).unwrap();
    assert_eq!((card.tool.as_deref(), card.can_start, card.computers.len()), (Some("tool"), true, 1));
    assert_eq!(card.folder.as_ref().map(|f| f.path.as_str()), Some("/w/shop"));
    let model = card.settings.iter().find(|s| s.id == "model").unwrap();
    assert_eq!(model.value.as_deref(), Some("small"));
    // the widest asks nothing first
    let mode = card.settings.iter().find(|s| s.id == "mode").unwrap();
    assert!(mode.choices.iter().find(|c| c.id == "all").unwrap().asks_first.is_none());
    // the same for one tool on one computer, as the agent's own menu shows a setting
    let menu = desk.agent_defaults(None, "tool".into()).unwrap();
    assert_eq!(menu.iter().find(|s| s.id == "model").map(|s| s.now.as_str()), Some("SMALL"));
    assert_eq!(desk.computer_tools(None).unwrap().iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), ["tool"]);
    // started with what he chose: the model he changed, and nothing for the voice
    let picks = vec![crate::desk::new_agents::DeskSettingPick { id: "model".into(), value: Some("big".into()) }, crate::desk::new_agents::DeskSettingPick { id: "voice".into(), value: None }];
    let computer = card.computer.clone().unwrap();
    let all = vec![crate::desk::new_agents::DeskSettingPick { id: "mode".into(), value: Some("all".into()) }];
    assert!(desk.start_new_agent(room.clone(), computer.clone(), "tool".into(), card.folder.clone().unwrap(), all, false).is_ok(), "the widest needs no yes");
    desk.start_new_agent(room, computer, "tool".into(), card.folder.unwrap(), picks, false).unwrap();
    let sent = laptop.bodies.lock().unwrap().iter().rev().find(|(p, _)| p == "/v1/radio/project").map(|(_, b)| b.clone()).unwrap();
    desk.stop();
    assert_eq!(sent["settings"], serde_json::json!({ "model": "big", "voice": null }));
    assert_eq!((sent["folder"].as_str(), sent["tool"].as_str()), (Some("/w/shop"), Some("tool")));
}

/// A new team started as an account asks its computer for that account with the team, and switches nothing first;
/// started with none, it names none.
#[test]
fn a_new_team_started_as_an_account_names_it_to_its_computer() {
    let dir = temp("team-account");
    let (laptop, _) = tower("laptop");
    let desk = desk_with(&dir, vec![(link(1), laptop.clone())]);
    desk.set_links(vec![link(1)]);
    page(&desk);
    let sent = |laptop: &FakeTower| laptop.bodies.lock().unwrap().iter().rev().find(|(p, _)| p == "/v1/radio/project").map(|(_, b)| b.clone()).unwrap();
    desk.new_team_as(None, "shop".into(), "/w/shop".into(), false, Some("tool".into()), Some("work".into()), HashMap::new()).unwrap();
    assert_eq!(sent(&laptop)["account"].as_str(), Some("work"));
    assert!(laptop.bodies.lock().unwrap().iter().all(|(p, _)| !p.contains("accounts")), "nothing switched first");
    desk.new_team_as(None, "shop".into(), "/w/shop".into(), false, Some("tool".into()), None, HashMap::new()).unwrap();
    desk.stop();
    assert!(sent(&laptop).get("account").is_none());
}

/// A computer that starts no agent of a tool, and one that does: a default he sets for that tool shows set on the
/// page, and stays set as both computers answer again.
#[test]
fn a_default_for_a_tool_only_one_computer_starts_shows_and_stays_set() {
    let dir = temp("one-has-it");
    let (mac, mac_held) = tower("mac");
    // the mac starts no agent of any tool
    mac.makes::<at::Defaults>(move |ask| {
        let mut h = mac_held.lock().unwrap();
        h.take(ask.defaults.clone());
        Ok(DefaultsHere { defaults: h.clone(), tools: Vec::new(), folder: None, usual: None })
    });
    let (pc, _) = tower("pc");
    let desk = desk_with(&dir, vec![(link(1), mac), (link(2), pc)]);
    desk.set_links(vec![link(1), link(2)]);
    page(&desk);
    desk.set_new_agent_default("tool".into(), "model".into(), Some("big".into())).unwrap();
    for _ in 0..3 {
        desk.load_new_agents();
        thread::sleep(Duration::from_millis(100));
        let shown = desk.new_agents();
        let model = &shown.tools[0].settings[0];
        assert_eq!((model.value.as_deref(), model.shown.as_str()), (Some("big"), "BIG"));
    }
    desk.stop();
}

#[test]
fn starting_airband_uses_the_reviewed_settings_and_names_the_new_chat() {
    use airband_core::radio::{Effect, Launching, Reply};

    let dir = temp("creation-chat");
    let (computer, _) = tower("laptop");
    computer.makes::<at::RenameAgent>(|ask| {
        assert_eq!(ask.agent.as_str(), "builder");
        assert_eq!(ask.to, "Agent Builder");
        Ok(airband_core::radio::AgentRenamed { callsign: airband_core::routing::Callsign::given("agents", &ask.to).unwrap() })
    });
    let updated = Arc::downgrade(&computer);
    computer.makes::<at::NewAgent>(move |ask| {
        updated.upgrade().unwrap().answers::<at::Feed>(&Feed { station: "laptop".into(), roster: vec![entry("builder", "agents")], seq: 2, ..Feed::default() });
        assert_eq!(ask.tool.as_deref(), Some("tool"));
        assert_eq!(ask.folder.as_deref(), Some("/w/shop"));
        assert_eq!(ask.settings["mode"].as_deref(), Some("ask"));
        Ok(Reply {
            effect: Some(Box::new(Effect::Launching(Launching { agent: Some("builder".into()), team: "agents".into(), model: None, effort: None, task: true }))),
            ..Reply::default()
        })
    });
    let desk = desk_with(&dir, vec![(link(1), computer)]);
    desk.set_links(vec![link(1)]);
    page(&desk);
    assert_eq!(desk.start_named_agent_chat(None, "tool".into(), Some("/w/shop".into()), HashMap::from([("mode".into(), "ask".into())])).unwrap().as_deref(), Some("builder"));
    desk.stop();
}

#[test]
fn create_agent_from_is_idempotent_and_links_the_open_builder_on_the_source_chat() {
    use airband_core::radio::{Effect, Launching, Reply};

    let dir = temp("create-from-idempotent");
    let (computer, _) = tower("laptop");
    let mut source = entry("src-1", "shop");
    source.callsign = airband_core::routing::Callsign { project: "shop".into(), number: "promo".into(), named: true, with_team: false };
    let mut builder = entry("builder-1", "shop");
    builder.callsign = airband_core::routing::Callsign { project: "shop".into(), number: "Agent Builder".into(), named: true, with_team: false };
    builder.builder_for = Some("src-1".into());
    computer.answers::<at::Feed>(&Feed { station: "laptop".into(), roster: vec![source.clone()], seq: 1, ..Feed::default() });
    let updated = Arc::downgrade(&computer);
    let source_after = source.clone();
    let builder_after = builder.clone();
    let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let calls_seen = calls.clone();
    computer.makes::<at::NewAgent>(move |ask| {
        calls_seen.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        assert_eq!(ask.from.as_deref(), Some("src-1"));
        updated.upgrade().unwrap().answers::<at::Feed>(&Feed { station: "laptop".into(), roster: vec![source_after.clone(), builder_after.clone()], seq: 2, ..Feed::default() });
        Ok(Reply {
            effect: Some(Box::new(Effect::Launching(Launching { agent: Some("builder-1".into()), team: "shop".into(), model: None, effort: None, task: true }))),
            ..Reply::default()
        })
    });
    let desk = desk_with(&dir, vec![(link(1), computer)]);
    desk.set_links(vec![link(1)]);
    page(&desk);
    desk.look(None, Some("src-1".into()));
    assert_eq!(desk.create_agent_from("src-1".into()).unwrap().as_deref(), Some("builder-1"));
    // Second call returns the existing open builder without calling the tower again
    assert_eq!(desk.create_agent_from("src-1".into()).unwrap().as_deref(), Some("builder-1"));
    assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 1);
    let view = desk.view();
    let link_view = view.builder.expect("source chat links to its open Agent Builder");
    assert!(link_view.ready);
    assert_eq!(link_view.agent.as_deref(), Some("builder-1"));
    desk.stop();
}

#[test]
fn builder_timeout_clears_starting_state_so_user_can_retry() {
    use airband_core::radio::{Effect, Launching, Reply};
    use std::time::Duration;

    let dir = temp("builder-timeout-clears");
    let (computer, _) = tower("laptop");
    let source = entry("src-1", "shop");
    computer.answers::<at::Feed>(&Feed { station: "laptop".into(), roster: vec![source.clone()], seq: 1, ..Feed::default() });
    computer.makes::<at::NewAgent>(move |_| {
        Ok(Reply {
            effect: Some(Box::new(Effect::Launching(Launching { agent: Some("ghost-1".into()), team: "shop".into(), model: None, effort: None, task: true }))),
            ..Reply::default()
        })
    });
    let desk = desk_with(&dir, vec![(link(1), computer)]);
    desk.set_links(vec![link(1)]);
    page(&desk);
    desk.look(None, Some("src-1".into()));
    let (radio, station) = desk.station_of(None).unwrap();
    desk.shared.state.lock().unwrap().builders_from.insert("src-1".into(), StartingBuilder { agent: None });
    let ask = airband_core::engine::NewAgent { from: Some("src-1".into()), ..Default::default() };
    assert_eq!(desk.builder_chat_within(radio, station, ask, Some("src-1"), Duration::from_millis(20)).unwrap(), None);
    assert!(desk.view().builder.is_none(), "timed-out builder must not leave the spinner stuck");
    assert!(!desk.shared.state.lock().unwrap().builders_from.contains_key("src-1"));
    desk.stop();
}

#[test]
fn starting_in_a_shared_room_uses_the_selected_computers_local_team_id() {
    let desk = desk_of(two());
    let (room, selected, local_team) = {
        let mut state = desk.shared.state.lock().unwrap();
        let room = state.computers[0].agents[0].room.clone();
        let selected = &mut state.computers[1];
        selected.agents[0].room = room.clone();
        (room, selected.id().to_string(), selected.agents[0].team.clone())
    };
    desk.new_agent_set_on(room.clone(), Some(selected), None, HashMap::new()).unwrap();
    assert!(desk.new_agent_set_on(room, Some("missing".into()), None, HashMap::new()).is_err());
    let state = desk.shared.state.lock().unwrap();
    assert!(state.computers[0].radio.unsent().is_empty());
    let sent = state.computers[1].radio.unsent();
    assert!(matches!(sent[0].act.as_ref(), Some(Act::Launch(l)) if l.team.as_str() == local_team));
}

fn tool_here(harness: &str, found: bool) -> ToolDefaults {
    ToolDefaults { harness: harness.into(), name: format!("{harness} name"), settings: Vec::new(), found }
}
fn account_of(harness: &str, id: &str, label: &str, live: bool) -> airband_core::radio::Account {
    serde_json::from_value(serde_json::json!({ "id": id, "harness": harness, "label": label, "live": live })).unwrap()
}

fn chat_pick() -> super::super::new_agents::DeskChatStart {
    super::super::new_agents::chat_starts(&tools(), &[account_of("tool", "work", "work", true)]).remove(0)
}

fn launched(agent: &str) -> Option<Box<airband_core::radio::Effect>> {
    use airband_core::radio::{Effect, Launching};
    Some(Box::new(Effect::Launching(Launching { agent: Some(agent.into()), team: "shop".into(), model: None, effort: None, task: false })))
}

fn shop_folder() -> super::super::new_agents::DeskCardFolder {
    super::super::new_agents::DeskCardFolder { path: "/w/shop".into(), shown: "~/shop".into(), name: "shop".into(), make: false }
}

#[test]
fn the_folder_reply_names_the_chat_even_when_two_agents_arrive_and_does_not_move_focus() {
    let dir = temp("folder-chat");
    let (computer, _) = tower("laptop");
    let updated = Arc::downgrade(&computer);
    computer.makes::<at::Project>(move |ask| {
        assert_eq!(ask.account.as_deref(), Some("work"));
        updated.upgrade().unwrap().answers::<at::Feed>(&Feed { station: "laptop".into(), roster: vec![entry("laptop-a1", "/w/shop"), entry("other", "/w/shop"), entry("mine", "/w/shop")], seq: 2, ..Feed::default() });
        Ok(ProjectMade { say: String::new(), team: "shop".into(), id: airband_core::ids::TeamId::new("/w/shop"), effect: launched("mine") })
    });
    let desk = desk_with(&dir, vec![(link(1), computer.clone())]);
    desk.set_links(vec![link(1)]);
    page(&desk);
    desk.look(None, Some("laptop-a1".into()));
    let id = desk.start_chat_and_wait(station_id(&link(1)).to_string(), None, Some(shop_folder()), chat_pick(), HashMap::new()).unwrap();
    assert_eq!(id.as_deref(), Some("mine"));
    assert_eq!(desk.view().focus.agent.as_deref(), Some("laptop-a1"));
    assert_eq!(computer.asked_on::<at::Project>(), 1);
    desk.stop();
}

#[test]
fn a_queued_chat_waits_for_the_agent_named_in_its_answer() {
    use airband_core::radio::Outcome;
    let dir = temp("queued-chat");
    let (computer, _) = tower("laptop");
    computer.answers::<at::Utterance>(&Outcome::Answered { reply: Reply { effect: launched("mine"), ..Reply::default() } });
    let desk = desk_with(&dir, vec![(link(1), computer.clone())]);
    desk.set_links(vec![link(1)]);
    page(&desk);
    let room = desk.view().rooms[0].id.clone();
    thread::scope(|scope| {
        let waiting = scope.spawn(|| desk.start_chat_and_wait(station_id(&link(1)).to_string(), Some(room), None, chat_pick(), HashMap::new()));
        assert!(until(|| computer.asked_on::<at::Utterance>() == 1 && desk.shared.state.lock().unwrap().computers[0].radio.unsent().is_empty()));
        computer.answers::<at::Feed>(&Feed { station: "laptop".into(), roster: vec![entry("other", "/w/shop")], seq: 2, ..Feed::default() });
        assert!(until(|| desk.view().rooms[0].members[0].id == "other"));
        assert!(!waiting.is_finished());
        computer.answers::<at::Feed>(&Feed { station: "laptop".into(), roster: vec![entry("other", "/w/shop"), entry("mine", "/w/shop")], seq: 3, ..Feed::default() });
        assert_eq!(waiting.join().unwrap().unwrap().as_deref(), Some("mine"));
    });
    assert_eq!(computer.asked_on::<at::Utterance>(), 1);
    desk.stop();
}

#[test]
fn the_feed_can_confirm_a_chat_already_visible_through_another_pairing() {
    use airband_core::radio::{Outcome, Settled};
    let dir = temp("chat-two-links");
    let (first, _) = tower("first");
    let (second, _) = tower("second");
    second.answers::<at::Utterance>(&Outcome::Taken);
    let desk = desk_with(&dir, vec![(link(1), first.clone()), (link(2), second.clone())]);
    desk.set_links(vec![link(1), link(2)]);
    let station = station_id(&link(2));
    assert!(until(|| desk.view().rooms.len() == 2));
    let room = room_id(&station, "/w/shop");
    thread::scope(|scope| {
        let waiting = scope.spawn(|| desk.start_chat_and_wait(station.to_string(), Some(room), None, chat_pick(), HashMap::new()));
        assert!(until(|| second.asked_on::<at::Utterance>() > 0));
        let radio = desk.shared.state.lock().unwrap().computer(&station).unwrap().radio.clone();
        let id = radio.unsent()[0].id.clone();
        let feed = Feed { roster: vec![entry("mine", "/w/shop")], seq: 2, ..Feed::default() };
        first.answers::<at::Feed>(&feed);
        second.answers::<at::Feed>(&feed);
        assert!(until(|| desk.shared.state.lock().unwrap().computers.iter().all(|c| c.agents.iter().any(|a| a.id == "mine"))));
        // The screen lists an agent only once. The answer on the other connection changes no room.
        assert_eq!(desk.view().rooms.len(), 1);
        let outcome = Outcome::Answered { reply: Reply { effect: launched("mine"), ..Reply::default() } };
        second.answers::<at::Feed>(&Feed { answers: vec![Settled { id: id.as_str().into(), outcome }], ..feed });
        assert_eq!(waiting.join().unwrap().unwrap().as_deref(), Some("mine"));
    });
    desk.stop();
}

#[test]
fn a_refused_launch_returns_its_reason_and_an_old_tower_can_still_open_a_chat() {
    use airband_core::radio::{Effect, NotLaunched};
    let dir = temp("old-chat");
    let (computer, _) = tower("laptop");
    computer.first::<at::Project>(&ProjectMade { say: "Could not start.".into(), team: "shop".into(), id: airband_core::ids::TeamId::new("/w/shop"), effect: Some(Box::new(Effect::NotLaunched { why: NotLaunched::DidNotStart })) });
    let desk = desk_with(&dir, vec![(link(1), computer.clone())]);
    desk.set_links(vec![link(1)]);
    page(&desk);
    let start = || desk.start_chat_and_wait(station_id(&link(1)).to_string(), None, Some(shop_folder()), chat_pick(), HashMap::new());
    assert!(matches!(start(), Err(RadioError::Told { reason }) if reason == "Could not start."));
    computer.refuses::<at::Utterance>(409, &airband_core::radio::wire::Refusal::Told { reason: "No such team.".into() });
    let room = desk.view().rooms[0].id.clone();
    let answer = desk.start_chat_and_wait(station_id(&link(1)).to_string(), Some(room), None, chat_pick(), HashMap::new());
    assert!(matches!(answer, Err(RadioError::Told { reason }) if reason.contains("No such team.")));
    thread::scope(|scope| {
        let waiting = scope.spawn(start);
        assert!(until(|| computer.asked_on::<at::Project>() == 2));
        computer.answers::<at::Feed>(&Feed { station: "laptop".into(), roster: vec![entry("other", "/w/other"), entry("mine", "/w/shop")], seq: 2, ..Feed::default() });
        assert_eq!(waiting.join().unwrap().unwrap().as_deref(), Some("mine"));
    });
    desk.stop();
}

#[test]
fn a_cached_name_can_label_a_tool_without_switching_it_on_launch() {
    let dir = temp("chat-cached-account");
    let (computer, _) = tower("laptop");
    let desk = desk_with(&dir, vec![(link(1), computer.clone())]);
    desk.set_links(vec![link(1)]);
    page(&desk);
    let start = |checked_at| {
        computer.answers::<at::Accounts>(&airband_core::radio::Accounts {
            accounts: vec![account_of("tool", "work", "Work", true)], checked_at, ..Default::default()
        });
        desk.chat_starts(Some(station_id(&link(1)).to_string())).unwrap().remove(0)
    };
    let cached = start(0);
    assert_eq!(cached.label, "Work");
    assert!(cached.account.is_none());
    let checked = start(123);
    assert_eq!(checked.id, cached.id);
    assert_eq!(checked.account.as_deref(), Some("work"));
    desk.stop();
}

/// The New chat card keeps installed tools while the computer checks which account is in use.
#[test]
fn a_new_chat_starts_with_each_tool_as_the_account_it_uses_now() {
    let tools = [tool_here("codex", true), tool_here("claude-code", true), tool_here("opencode", true), tool_here("gemini", false)];
    let accounts = [account_of("claude-code", "w", "work@example.com", false), account_of("claude-code", "h", "home@example.com", true), account_of("codex", "c", "c@example.com", true)];
    let starts = super::super::new_agents::chat_starts(&tools, &accounts);
    let shown: Vec<(&str, Option<&str>, &str, bool)> = starts.iter().map(|s| (s.tool.as_str(), s.account.as_deref(), s.label.as_str(), s.live)).collect();
    let order = |h: &str| airband_core::catalog::current().tools.iter().position(|t| t.id == h).unwrap_or(usize::MAX);
    let mut want = vec![
        ("claude-code", Some("h"), "home@example.com", true),
        ("codex", Some("c"), "c@example.com", true),
        ("opencode", None, "", false),
    ];
    want.sort_by_key(|w| order(w.0));
    assert_eq!(shown, want);
    assert!(starts.iter().all(|s| s.tool != "gemini"), "not found and no account: not offered");
    // one row a tool, named, the account not in use left out
    assert!(starts.iter().all(|s| s.tool_name == format!("{} name", s.tool)));
    let none_live = super::super::new_agents::chat_starts(&tools, &[account_of("codex", "c", "c@example.com", false)]);
    assert_eq!(none_live.len(), 3);
    assert!(none_live.iter().all(|s| !s.live && s.account.is_none() && s.label.is_empty()));
    let partial = super::super::new_agents::chat_starts(&tools, &[accounts[0].clone(), accounts[2].clone()]);
    let waiting = partial.iter().find(|s| s.tool == "claude-code").unwrap();
    assert_eq!(waiting.id, starts.iter().find(|s| s.tool == "claude-code").unwrap().id);
    assert!(!waiting.live && waiting.account.is_none(), "a saved login must not cause a switch");
    // each says who makes its tool, as the catalogue does
    let maker = |h: &str| airband_core::catalog::current().tools.iter().find(|t| t.id == h).map(|t| t.maker.clone()).unwrap_or_default();
    assert!(starts.iter().all(|s| s.maker == maker(&s.tool)));
    assert!(starts.iter().any(|s| s.tool == "claude-code" && !s.maker.is_empty()));
    // each tells itself apart, to be kept as his last pick
    let ids: HashSet<&str> = starts.iter().map(|s| s.id.as_str()).collect();
    assert_eq!(ids.len(), starts.len());
}

/// An account for a tool the computer did not say it can start is offered all the same: an account is enough.
/// With no accounts and no tools found there is nothing to offer.
#[test]
fn an_active_account_is_enough_even_if_the_tool_was_not_detected() {
    let starts = super::super::new_agents::chat_starts(&[tool_here("codex", true)], &[account_of("gemini", "g", "g@example.com", true)]);
    assert!(starts.iter().any(|s| s.tool == "gemini" && s.account.as_deref() == Some("g")));
    let older = super::super::new_agents::chat_starts(&[tool_here("codex", false), tool_here("opencode", false)], &[]);
    assert!(older.is_empty());
}
