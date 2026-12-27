//! His teams across his computers: the agents of one project on two computers in one room, and what he chooses
//! about a team (its name, where a folder's agents go) told to every computer, one away told when it is back.
//! Against stand-in towers ([`super::fake::FakeTower`]).
use super::fake::FakeTower;
use super::*;
use airband_core::radio::wire::{Done, at};
use airband_core::radio::{Feed, Message, Moved, RosterEntry, TeamChoices, TeamRenamed};
use airband_core::routing::TeamKey;

fn link(n: u8) -> String {
    format!("airband://pair?url=http%3A%2F%2F127.0.0.1%3A9&token=t{n}&name=computer%20{n}")
}
fn shop() -> TeamKey {
    TeamKey::Remote("github.com/him/shop".into())
}
/// An agent on a computer's roster: in the team `team` (its id there) called `project`, of the project `key`,
/// opened in a folder of the project `folder`.
fn entry(id: &str, project: &str, team: &str, key: Option<TeamKey>, folder: Option<TeamKey>) -> RosterEntry {
    let mut e: RosterEntry = serde_json::from_value(serde_json::json!({ "id": id, "callsign": { "project": project, "number": id, "named": true }, "team": team, "harness": "h", "waiting": false, "state": "idle", "subagents": 0, "held": false, "reach": { "kind": "reaches" } })).unwrap();
    (e.team_key, e.folder_key) = (key, folder);
    e
}
/// A line one agent said, in its team.
fn said(id: &str, seq: u64, agent: &str, team: &str) -> Message {
    serde_json::from_value(serde_json::json!({ "seq": seq, "id": id, "at": seq, "from": agent, "badge": "", "his": false, "group": "shop", "team": team, "text": "done", "agent": agent, "rev": seq })).unwrap()
}
/// A stand-in for the computer called `name`, with these agents and lines, that takes his choices about teams.
fn tower(name: &str, roster: Vec<RosterEntry>, messages: Vec<Message>) -> Arc<FakeTower> {
    let t = Arc::new(FakeTower::default());
    t.answers::<at::Feed>(&Feed { station: name.into(), roster, messages, seq: 9, ..Feed::default() });
    t.answers::<at::Teams>(&Done {});
    t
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
    let dir = std::env::temp_dir().join(format!("airband-teams-{what}-{}", random_hex(4)));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}
/// The last choices about teams this computer was sent.
fn told(t: &FakeTower) -> Option<TeamChoices> {
    t.bodies.lock().unwrap().iter().rev().find(|(p, _)| p == "/v1/radio/teams").map(|(_, b)| serde_json::from_value(b.clone()).unwrap())
}

#[test]
fn the_agents_of_one_project_on_two_computers_are_in_one_room_and_another_computers_own_team_stays_apart() {
    let dir = temp("rooms");
    // the same project in different folders on each, so with different team ids; a team the mini's older
    // airband does not key stays the mini's own
    let laptop = tower("laptop", vec![entry("a1", "shop", "/Users/him/shop", Some(shop()), Some(shop()))], vec![said("l1", 1, "a1", "/Users/him/shop")]);
    let mini = tower("mini", vec![entry("b1", "shop", "/home/him/code/shop-main", Some(shop()), Some(shop())), entry("b2", "notes", "/home/him/notes", None, None)], vec![said("m1", 2, "b1", "/home/him/code/shop-main")]);
    let desk = desk_with(&dir, vec![(link(1), laptop), (link(2), mini)]);
    desk.set_links(vec![link(1), link(2)]);
    assert!(until(|| looked(&desk, None, None).rooms.iter().map(|r| r.members.len()).sum::<usize>() == 3));
    let view = looked(&desk, None, None);
    desk.stop();
    let _ = std::fs::remove_dir_all(&dir);
    let rooms: Vec<(String, Vec<String>)> = view.rooms.iter().map(|r| (r.name.clone(), r.members.iter().map(|m| m.id.clone()).collect())).collect();
    assert_eq!(rooms, [("notes".to_string(), vec!["b2".to_string()]), ("shop".to_string(), vec!["a1".to_string(), "b1".to_string()])]);
    let shop_room = view.rooms.iter().find(|r| r.name == "shop").unwrap();
    // what both computers' agents said is in that room
    let lines: Vec<&str> = view.feed.iter().filter(|m| m.room == shop_room.id).map(|m| m.id.as_str()).collect();
    assert_eq!(lines, ["l1", "m1"]);
    // a team only an older computer has, and keys not, is that computer's alone: an agent elsewhere cannot join
    // it, and its own agent can join the project's team there
    let notes = view.rooms.iter().find(|r| r.name == "notes").unwrap();
    assert!(shop_room.members.iter().find(|m| m.id == "a1").unwrap().move_to.is_empty());
    assert_eq!(notes.members[0].move_to, vec![shop_room.id.clone()]);
}

#[test]
fn an_agent_can_join_a_project_team_only_another_computer_has() {
    let dir = temp("roam");
    let ideas = TeamKey::Named("ideas".into());
    let laptop = tower("laptop", vec![entry("a3", "ideas", "team-1", Some(ideas.clone()), None)], Vec::new());
    let mini = tower("mini", vec![entry("b2", "garden", "/home/him/garden", Some(TeamKey::Folder("garden".into())), Some(TeamKey::Folder("garden".into())))], Vec::new());
    let desk = desk_with(&dir, vec![(link(1), laptop), (link(2), mini.clone())]);
    desk.set_links(vec![link(1), link(2)]);
    assert!(until(|| looked(&desk, None, None).rooms.len() == 2));
    let view = looked(&desk, None, None);
    let ideas_room = view.rooms.iter().find(|r| r.name == "ideas").unwrap().id.clone();
    let b2 = view.rooms.iter().flat_map(|r| r.members.iter()).find(|m| m.id == "b2").unwrap().clone();
    assert_eq!(b2.move_to, vec![ideas_room.clone()], "its computer knows projects, so it can join one only another computer has");
    desk.move_agent("b2".into(), DeskTeamPick::Room { room: ideas_room }).unwrap();
    assert!(until(|| told(&mini).is_some_and(|c| c.moves.len() == 1)));
    let to_mini = told(&mini).unwrap();
    let asked_move = mini.asked_on::<at::Team>();
    desk.stop();
    let _ = std::fs::remove_dir_all(&dir);
    let m = &to_mini.moves[0];
    assert_eq!((&m.from, &m.to, m.agent.as_ref().map(|a| a.as_str())), (&TeamKey::Folder("garden".into()), &ideas, Some("b2")));
    assert_eq!(asked_move, 0, "its own computer makes the team from his choice, not from a move it cannot make");
}

#[test]
fn a_team_he_renames_and_an_agent_he_moves_are_told_to_every_computer_and_one_away_is_told_when_it_is_back() {
    let dir = temp("told");
    let laptop = tower("laptop", vec![entry("a1", "shop", "/Users/him/shop", Some(shop()), Some(shop())), entry("a2", "scratch", "/Users/him/scratch", Some(TeamKey::Folder("scratch".into())), Some(TeamKey::Folder("scratch".into())))], Vec::new());
    let mini = tower("mini", vec![entry("b1", "shop", "/home/him/shop", Some(shop()), Some(shop()))], Vec::new());
    laptop.answers::<at::RenameTeam>(&TeamRenamed { team: "storefront".into() });
    let desk = desk_with(&dir, vec![(link(1), laptop.clone()), (link(2), mini.clone())]);
    desk.set_links(vec![link(1), link(2)]);
    assert!(until(|| desk.shared.state.lock().unwrap().computers.iter().filter(|c| c.online).count() == 2));
    assert!(until(|| looked(&desk, None, None).rooms.len() == 2));
    // the mini is away when he chooses
    mini.away.store(true, std::sync::atomic::Ordering::SeqCst);
    let mini_id = {
        let mut state = desk.shared.state.lock().unwrap();
        let c = state.computers.iter_mut().find(|c| c.origin.link() == Some(link(2).as_str())).unwrap();
        c.online = false;
        c.id()
    };
    let view = looked(&desk, None, None);
    let shop_room = view.rooms.iter().find(|r| r.name == "shop").unwrap().id.clone();
    assert_eq!(desk.rename_team(shop_room.clone(), "storefront".into()).unwrap(), "storefront");
    // an agent moved into the project's team its own computer has: moved there at once, and where it went is
    // told to every computer, for the agents opened in its folder
    laptop.answers::<at::Team>(&Moved { callsign: airband_core::routing::Callsign { project: "storefront".into(), number: "a2".into(), named: true, with_team: false }, team: airband_core::ids::TeamId::new("/Users/him/shop"), team_key: Some(shop()) });
    desk.move_agent("a2".into(), DeskTeamPick::Room { room: shop_room.clone() }).unwrap();
    assert!(until(|| told(&laptop).is_some_and(|c| c.moves.len() == 1 && c.name_of(&shop()) == Some("storefront"))), "the laptop was told both");
    let to_laptop = told(&laptop).unwrap();
    let laptop_team_asks = laptop.asked_on::<at::Team>();
    assert_eq!(mini.asked_on::<at::Teams>(), 0, "nothing reaches a computer that is away");
    let pending = desk.shared.state.lock().unwrap().intents.now.teams.as_ref().and_then(|i| i.per.get(&mini_id).cloned());
    // it is back: it is sent his choices, whole, by its own connection
    mini.away.store(false, std::sync::atomic::Ordering::SeqCst);
    let done = until(|| desk.shared.state.lock().unwrap().intents.now.teams.as_ref().and_then(|i| i.per.get(&mini_id).cloned()) == Some(super::super::intents::Delivery::Done));
    let to_mini = told(&mini);
    let lines = looked(&desk, None, None).intents;
    desk.stop();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(pending.as_ref().is_none_or(|p| *p == super::super::intents::Delivery::Pending), "{pending:?}");
    assert!(done, "the mini took them once it was back");
    assert_eq!(to_mini.as_ref(), Some(&to_laptop), "every computer is told the same");
    let m = &to_laptop.moves[0];
    assert_eq!((&m.from, &m.to, m.agent.as_ref().map(|a| a.as_str())), (&TeamKey::Folder("scratch".into()), &shop(), Some("a2")));
    assert_eq!(laptop_team_asks, 1, "its own computer has a team of that project, so it was moved there at once");
    assert!(lines.iter().all(|i| i.kind != IntentKind::Teams), "his choices about teams are not listed among his settings");
}

#[test]
fn a_team_keeps_its_colour_when_it_moves_into_its_projects_room_and_a_notification_finds_it() {
    let dir = temp("colour");
    let mut colours = super::super::colours::Colours::open(dir.to_str().unwrap(), 6);
    let _ = colours.see(["mini//w/garden".to_string(), "mini//w/shop".to_string()]).map(|s| s.write(crate::engines::DeviceKind::Phone));
    let was = colours.of("mini//w/shop");
    let room = format!("team:{}", shop().line());
    let _ = colours.alias(&[(room.clone(), "mini//w/shop".into())]).map(|s| s.write(crate::engines::DeviceKind::Phone));
    let _ = colours.see([room.clone()]).map(|s| s.write(crate::engines::DeviceKind::Phone));
    let _ = std::fs::remove_dir_all(&dir);
    assert!(was.is_some());
    assert_eq!(colours.of(&room), was, "the project's room has the colour its team had");
    assert_eq!(colours.of("mini//w/shop"), was, "and a notification naming the old room shows the same");
}

#[test]
fn a_colour_he_chooses_for_a_team_is_kept_and_everything_drawn_in_it_has_it() {
    let dir = temp("recolour");
    let laptop = tower("laptop", vec![entry("a1", "shop", "/Users/him/shop", Some(shop()), Some(shop())), entry("a2", "garden", "/Users/him/garden", None, None)], vec![said("m1", 1, "a1", "/Users/him/shop")]);
    laptop.answers::<at::RecolourTeam>(&Done {});
    let desk = desk_with(&dir, vec![(link(1), laptop.clone())]);
    desk.shared.state.lock().unwrap().colours = super::super::colours::Colours::open(dir.to_str().unwrap(), 6);
    desk.set_links(vec![link(1)]);
    assert!(until(|| looked(&desk, None, None).rooms.iter().filter(|r| r.colour.is_some()).count() == 2));
    let view = looked(&desk, None, None);
    let shop = view.rooms.iter().find(|r| r.name == "shop").unwrap().clone();
    let garden = view.rooms.iter().find(|r| r.name == "garden").unwrap().colour;
    // one no team has: the shop's colour is not its own choice
    let to = (0..6).find(|c| Some(*c) != shop.colour && Some(*c) != garden).unwrap();
    // on the team's own view its menu has its colour checked, and offers every other
    let menu = looked(&desk, Some(shop.id.clone()), None).team_menu.unwrap();
    let [DeskTeamMenuItem::Rename, DeskTeamMenuItem::Colour { choices }, DeskTeamMenuItem::Org, DeskTeamMenuItem::NewAgent] = menu.items.as_slice() else { panic!("{:?}", menu.items) };
    assert_eq!(choices.iter().filter(|c| c.chosen).map(|c| Some(c.place)).collect::<Vec<_>>(), [shop.colour]);
    assert_eq!(choices.len(), 6);
    // not while he looks at one of its agents alone: that chip opens the agent's menu
    assert!(looked(&desk, Some(shop.id.clone()), Some("a1".into())).team_menu.is_none());
    desk.pin("a1".into());
    desk.recolour_team(shop.id.clone(), to).unwrap();
    // its computer is asked to keep it with the team, and his choice for the project goes to every computer
    let asked: Option<airband_core::radio::RecolourTeam> = laptop.bodies.lock().unwrap().iter().rev().find(|(p, _)| p == "/v1/radio/team/colour").map(|(_, b)| serde_json::from_value(b.clone()).unwrap());
    let chosen = until(|| told(&laptop).is_some_and(|c| c.colour_of(&self::shop()) == Some(to)));
    let view = looked(&desk, None, None);
    let menu = looked(&desk, Some(shop.id.clone()), None).team_menu.unwrap();
    // a colour the host does not have, and a team that is not there, are refused
    let too_far = desk.recolour_team(shop.id.clone(), 6);
    let gone = desk.recolour_team("nowhere".into(), 1);
    desk.stop();
    let kept = super::super::colours::Colours::open(dir.to_str().unwrap(), 6).of(&shop.id);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(view.rooms.iter().find(|r| r.id == shop.id).unwrap().colour, Some(to), "its chip");
    assert_eq!(view.rooms.iter().find(|r| r.name == "garden").unwrap().colour, garden, "another team keeps its own");
    assert_eq!(view.pinned.iter().find(|p| p.agent == "a1").map(|p| p.colour), Some(Some(to)), "its agents' badges");
    assert_eq!(view.colours.get(&shop.id), Some(&to), "the colours a notification is drawn in");
    let line = view.feed.iter().find(|m| m.id == "m1").unwrap();
    assert_eq!(line.writer.colour, Some(to), "its agents' lines");
    assert!(matches!(menu.items.as_slice(), [_, DeskTeamMenuItem::Colour { choices }, _, _] if choices.iter().filter(|c| c.chosen).map(|c| c.place).eq([to])));
    assert_eq!(kept, Some(to), "kept for when the app opens again");
    assert!(too_far.is_err() && gone.is_err());
    assert_eq!(asked.map(|a| (a.team.to_string(), a.colour)), Some(("/Users/him/shop".to_string(), to)));
    assert!(chosen, "every computer is told his choice for the project");
}

#[test]
fn a_colour_his_computer_keeps_for_a_team_is_drawn_over_the_one_this_device_gave_it() {
    let dir = temp("tower-colour");
    // the shop's colour was chosen on another device of his: its computer says it; the garden's was not
    let mut shop_entry = entry("a1", "shop", "/Users/him/shop", None, None);
    shop_entry.team_colour = Some(4);
    let laptop = tower("laptop", vec![shop_entry, entry("a2", "garden", "/Users/him/garden", None, None)], Vec::new());
    let desk = desk_with(&dir, vec![(link(1), laptop.clone())]);
    desk.shared.state.lock().unwrap().colours = super::super::colours::Colours::open(dir.to_str().unwrap(), 6);
    desk.set_links(vec![link(1)]);
    assert!(until(|| looked(&desk, None, None).rooms.iter().filter(|r| r.colour.is_some()).count() == 2));
    let view = looked(&desk, None, None);
    let colour = |name: &str| view.rooms.iter().find(|r| r.name == name).and_then(|r| r.colour);
    let (shop, garden) = (colour("shop"), colour("garden"));
    let shop_room = view.rooms.iter().find(|r| r.name == "shop").unwrap().id.clone();
    // written once the round lets go of its lock
    let kept = until(|| super::super::colours::Colours::open(dir.to_str().unwrap(), 6).of(&shop_room) == Some(4));
    desk.stop();
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(shop, Some(4), "the colour his computer keeps, over this device's");
    assert!(garden.is_some() && garden != shop, "one with none keeps this device's: {garden:?}");
    assert!(kept, "and this device keeps it too, for a notification and for when the computer is away");
}

#[test]
fn a_computer_older_than_team_colours_still_has_its_teams_drawn_and_one_he_chooses_kept_on_the_device() {
    let dir = temp("old-colour");
    // its roster says no colour, and it does not know `POST team/colour`
    let laptop = tower("laptop", vec![entry("a1", "shop", "/Users/him/shop", None, None)], Vec::new());
    let desk = desk_with(&dir, vec![(link(1), laptop.clone())]);
    desk.shared.state.lock().unwrap().colours = super::super::colours::Colours::open(dir.to_str().unwrap(), 6);
    desk.set_links(vec![link(1)]);
    assert!(until(|| looked(&desk, None, None).rooms.iter().any(|r| r.colour.is_some())));
    let room = looked(&desk, None, None).rooms[0].clone();
    let to = (0..6).find(|c| Some(*c) != room.colour).unwrap();
    let done = desk.recolour_team(room.id.clone(), to);
    let asked = laptop.asked.lock().unwrap().iter().any(|(_, p)| p == "/v1/radio/team/colour");
    // the next look at its feed, which says none, does not take it back
    let still = until(|| { desk.shared.state.lock().unwrap().changing(); looked(&desk, None, None).rooms[0].colour == Some(to) });
    desk.stop();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(done.is_ok(), "{done:?}");
    assert!(asked, "its computer was asked");
    assert!(still);
}
