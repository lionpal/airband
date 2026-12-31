use super::*;

const ON_CALL: airband_core::radio::Presence = airband_core::radio::Presence { on_call: true, showing_chat: false };

fn agent(id: &str, cwd: &str, title: Option<&str>) -> Agent {
    airband_core::agent::Agent { cwd: Some(cwd.into()), title: title.map(String::from), ..crate::adapters::agent_with(id, "test") }
}
/// An agent reports in, and is taken in.
fn joins(inner: &mut Inner, agent: &Agent) -> Callsign {
    inner.check_in(agent).expect("taken in")
}
/// A folder as this computer reads its path: a folder's team is known by that (`/x/shop` is `\x\shop` on Windows).
fn real(folder: &str) -> String {
    edges::folders::Folders::real(&edges::folders::Disk, folder)
}
fn says(inner: &mut Inner, agent_id: &str, kind: Kind, text: &str) -> String {
    let s = inner.find(agent_id).unwrap().clone();
    let id = format!("m{}", inner.seq() + 1);
    inner.record(Entry::said(id.clone(), &s, Some(kind), text.into()));
    id
}
fn names(inner: &Inner) -> Vec<String> {
    inner.sessions.iter().map(|s| s.callsign.text()).collect()
}

#[test]
fn disconnecting_a_tool_removes_only_its_external_sessions() {
    let mut inner = Inner::default();
    for (id, harness, held) in [("external", "agy", false), ("managed", "agy", true), ("selected", "codex", false)] {
        let mut a = agent(id, "/work", None);
        a.harness = harness.into();
        a.deliver = held.then_some(Deliver::Held);
        joins(&mut inner, &a);
        inner.session(id).unwrap().listed = true;
    }
    inner.uses_tools(vec!["codex".into()]);
    assert!(!inner.follows_tool("agy"));
    assert!(inner.find("external").is_none());
    assert!(inner.find("managed").is_some());
    assert!(inner.find("selected").is_some());
}

#[test]
fn confirmed_helpers_leave_the_sessions_and_both_saved_lists_together() {
    let mut inner = Inner::default();
    for id in ["parent", "child", "old", "hidden", "snapshot", "held", "other"] {
        joins(&mut inner, &agent(id, "/work", None));
    }
    for id in ["old", "snapshot", "parent"] { assert!(inner.archive(id, true)); }
    assert!(inner.hide("hidden", true));
    inner.remove("snapshot");
    inner.session("other").unwrap().agent.harness = "different".into();
    assert!(inner.external_sessions("test", false).is_empty());
    let mut candidates = inner.external_sessions("test", true);
    assert_eq!(candidates, ["child", "held", "hidden", "old", "parent", "snapshot"]);
    // Ownership could change while the adapter checks its records.
    inner.session("held").unwrap().agent.deliver = Some(Deliver::Held);
    candidates.retain(|id| id != "parent");
    candidates.push("other".into());
    inner.forget_children("test", &candidates);
    assert_eq!(inner.external_sessions("test", true), ["parent"]);
    assert_eq!(inner.archived.len(), 1);
    assert!(inner.is_archived(Some("parent")));
    assert!(inner.hidden.is_empty());
    assert!(inner.find("held").is_some() && inner.find("other").is_some());
    assert_eq!(inner.sessions.len(), 3);
}

#[test]
fn retiring_a_helper_quiets_its_old_report_even_if_a_summary_arrives_later() {
    let mut inner = Inner::default();
    for id in ["parent", "child"] { joins(&mut inner, &agent(id, "/work", None)); }
    let parent = says(&mut inner, "parent", Kind::Report, "Here is the result");
    let child = says(&mut inner, "child", Kind::Report, "Sent the image back");
    let direct = says(&mut inner, "child", Kind::Report, "A deliberate message");
    inner.meant.insert(direct.clone());
    inner.record(Entry::his("ask".into(), &[inner.find("child").unwrap().clone()], "Anything else?".into()));
    let answer = says(&mut inner, "child", Kind::Report, "Yes");
    inner.set_aloud(&child, Aloud::Waiting);
    let before = inner.entry(&child).unwrap();
    let rev = before.rev;
    let late = judge::Judged::unread(&inner.item(before));
    assert!(inner.hide("child", true));
    inner.forget_children("test", &["child".into()]);
    inner.fill(&child, &late);
    let line = inner.entry(&child).unwrap();
    assert!(line.rev > rev);
    assert_eq!(line.full, "Sent the image back");
    assert_eq!(line.aloud, Aloud::No);
    assert_eq!(inner.message(line).kind, Some(Kind::Fyi));
    for id in [parent, direct, answer] {
        assert_eq!(inner.entry(&id).unwrap().kind, Some(Kind::Report));
    }
}

#[test]
fn archiving_a_hidden_agent_keeps_one_archived_entry_even_after_it_ends() {
    for still_running in [true, false] {
        let mut inner = Inner::default();
        joins(&mut inner, &agent("a", "/work", None));
        assert!(inner.hide("a", true));
        if !still_running {
            inner.sessions.clear();
        }
        assert!(inner.archive("a", true));
        assert!(!inner.is_hidden(Some("a")));
        assert!(inner.is_archived(Some("a")));
        assert_eq!(inner.archived.len(), 1);
        assert!(inner.archive("a", false));
        assert!(!inner.is_archived(Some("a")));
    }
}

/// Removing agents he put away or hid forgets them from both lists and the radio; one not put away is left.
#[test]
fn removing_put_away_agents_forgets_them_and_leaves_the_rest() {
    let mut inner = Inner::default();
    for (id, cwd) in [("a", "/work"), ("b", "/work"), ("c", "/work")] {
        joins(&mut inner, &agent(id, cwd, None));
    }
    assert!(inner.archive("a", true));
    assert!(inner.hide("b", true));
    inner.sessions.retain(|s| s.agent.id != "b");
    let ids = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    assert_eq!(inner.remove_put_away(&ids(&["a", "b", "c"])), (2, Vec::new()), "c was neither: left");
    assert!(inner.archived.is_empty() && inner.hidden.is_empty());
    assert!(inner.find("a").is_none(), "off the radio too");
    assert!(inner.find("c").is_some());
    assert_eq!(inner.remove_put_away(&ids(&["a"])), (0, Vec::new()), "known no more");
}

/// One put away or hid that has ended and cannot be brought back is let go once it has been so a while; one
/// still on the radio stays.
#[test]
fn put_away_agents_that_are_gone_are_let_go_after_a_while() {
    let mut inner = Inner::default();
    joins(&mut inner, &agent("a", "/work", None));
    joins(&mut inner, &agent("b", "/work", None));
    assert!(inner.archive("a", true));
    assert!(inner.hide("b", true));
    // b ends; a is still running in his terminal
    inner.sessions.retain(|s| s.agent.id != "b");
    let gone = crate::tower::sessions::GONE_FOR;
    assert!(inner.let_go_of_gone(1_000), "b is first seen gone");
    assert!(!inner.let_go_of_gone(1_000 + gone - 1), "not yet");
    assert!(inner.is_hidden(Some("b")));
    assert!(inner.let_go_of_gone(1_000 + gone));
    assert!(!inner.is_hidden(Some("b")), "let go");
    assert!(inner.is_archived(Some("a")), "still running: stays");
    assert!(!inner.let_go_of_gone(10 * gone));
}

#[test]
fn hidden_and_archived_sessions_stay_put_away_when_they_check_back_in_or_restart_under_same_charter() {
    let mut inner = Inner::default();
    joins(&mut inner, &agent("h1", "/work", None));
    joins(&mut inner, &agent("a1", "/work", None));
    assert!(inner.hide("h1", true));
    assert!(inner.archive("a1", true));
    // Both leave the active sessions and age past GONE_FOR so the drawers drop their dead snapshots.
    inner.sessions.clear();
    let gone = crate::tower::sessions::GONE_FOR;
    assert!(inner.let_go_of_gone(1_000));
    assert!(inner.let_go_of_gone(1_000 + gone));
    assert!(!inner.is_hidden(Some("h1")));
    assert!(!inner.is_archived(Some("a1")));

    // When the same session IDs check back in later, they immediately stay hidden / archived.
    joins(&mut inner, &agent("h1", "/work", None));
    joins(&mut inner, &agent("a1", "/work", None));
    assert!(inner.is_hidden(Some("h1")), "returning hidden session must stay hidden");
    assert!(inner.is_archived(Some("a1")) && inner.find("a1").unwrap().archived, "returning archived session must stay archived");

    // Explicitly showing / unarchiving clears remembered IDs so future check-ins stay visible.
    assert!(inner.hide("h1", false));
    assert!(inner.archive("a1", false));
    inner.sessions.clear();
    joins(&mut inner, &agent("h1", "/work", None));
    joins(&mut inner, &agent("a1", "/work", None));
    assert!(!inner.is_hidden(Some("h1")));
    assert!(!inner.is_archived(Some("a1")) && !inner.find("a1").unwrap().archived);

    // Named agent hidden by immutable charter ID stays hidden when restarted under a fresh session ID.
    joins(&mut inner, &agent("named-old", "/work", None));
    inner.defined_id.insert("named-old".into(), "charter-xyz".into());
    assert!(inner.hide("named-old", true));
    inner.sessions.retain(|s| s.agent.id != "named-old");
    assert!(inner.let_go_of_gone(2_000));
    assert!(inner.let_go_of_gone(2_000 + gone));

    joins(&mut inner, &agent("named-new", "/work", None));
    inner.defined_id.insert("named-new".into(), "charter-xyz".into());
    inner.restore_put_away("named-new");
    assert!(inner.is_hidden(Some("named-new")), "restarted named agent must inherit hidden state via charter id");

    inner.unhide_charter("charter-xyz");
    assert!(!inner.is_hidden(Some("named-new")), "explicitly starting charter must unhide it");
}

#[test]
fn indexed_roster_asking_and_stalled_match_per_session_state() {
    let mut inner = Inner::default();
    let now = now_ms();
    for id in ["work", "idle", "ask", "stall", "quiet", "bg"] {
        joins(&mut inner, &agent(id, "/work", None));
    }
    // working agent
    inner.session("work").unwrap().active_at = now;
    // idle agent
    inner.session("idle").unwrap().waiting = true;
    // asking agent
    {
        let s = inner.session("ask").unwrap().clone();
        inner.session("ask").unwrap().waiting = true;
        inner.record(Entry::said("q1".into(), &s, Some(Kind::NeedsYou), "Need input?".into()));
    }
    // stalled agent
    {
        let s = inner.session("stall").unwrap().clone();
        inner.session("stall").unwrap().waiting = true;
        inner.record(Entry::said("st1".into(), &s, Some(Kind::Stalled), "Stuck".into()));
    }
    // quiet held turn (>60m without activity -> Stalled on roster, Working in state_at)
    {
        let s = inner.session("quiet").unwrap();
        s.agent.deliver = Some(Deliver::Held);
        s.waiting = false;
        s.active_at = now.saturating_sub(61 * 60 * 1000);
    }
    // background wait -> Working when heard after background entry
    {
        let s = inner.session("bg").unwrap().clone();
        let mut e = Entry::said("bg1".into(), &s, Some(Kind::Report), "Running build".into());
        e.background = true;
        e.at = now.saturating_sub(10_000);
        inner.record(e);
        let s = inner.session("bg").unwrap();
        s.waiting = true;
        s.active_at = now;
    }

    let holding = crate::tower::held::Holding::default();
    let roster = inner.roster_entries(&holding);
    let open = inner.open_ids();
    for entry in &roster {
        let s = inner.find(entry.id.as_str()).unwrap();
        let expected = if !s.calling && inner.quiet_turn(s, &open, now) { AgentState::Stalled } else { inner.state_at(s, &open, now) };
        assert_eq!(entry.state, expected, "roster state mismatch for {}", entry.id);
    }
    assert_eq!(inner.asking().keys().map(String::as_str).collect::<Vec<_>>(), vec!["ask"]);
    assert_eq!(inner.stalled().into_iter().map(|s| s.agent.id).collect::<Vec<_>>(), vec!["stall"]);
}

#[test]
fn a_new_agent_can_be_started_by_name_in_a_folder_a_coding_tool_has_worked_in() {
    let here = std::env::temp_dir().join(format!("airband-recent-{}", config::random_hex(6)));
    let folder = |name: &str| {
        std::fs::create_dir_all(here.join(name)).unwrap();
        here.join(name).display().to_string()
    };
    let (shop, back, other_shop) = (folder("shop"), folder("back-office"), folder("elsewhere/shop"));
    let mut inner = Inner::default();
    joins(&mut inner, &agent("a", &shop, None));
    let worked = vec![(back.clone(), vec!["some-tool".into()], 9), (other_shop.clone(), vec!["other-tool".into()], 7), (shop.clone(), vec!["other-tool".into(), "some-tool".into()], 5)];
    let recent = inner.recent(&worked);
    let listed: Vec<(&str, &str, bool, u64)> = recent.iter().map(|r| (r.name.as_str(), r.folder.as_str(), r.team.is_some(), r.at)).collect();
    // the folder with a team carries that team's id
    assert_eq!(recent.iter().find(|r| r.folder == shop).and_then(|r| r.team.clone()), inner.team_at(&shop));
    // newest first; a folder is called as its team is when it has one, and as a team there would be when not
    // another folder called as his team is would be a team of its own, its parent's name in front
    assert_eq!(listed, [("back office", back.as_str(), false, 9), ("elsewhere shop", other_shop.as_str(), false, 7), ("shop", shop.as_str(), true, 5)]);
    // by name: his team keeps its name, and a folder that is only recent never takes it
    let launchable: BTreeMap<String, String> = inner.launchable(&worked).into_iter().map(|p| (p.name, p.folder)).collect();
    assert_eq!(launchable.get("shop").map(|f| edges::folders::Folders::real(&edges::folders::Disk, f)), Some(edges::folders::Folders::real(&edges::folders::Disk, &shop)));
    assert_eq!(launchable.get("elsewhere shop"), Some(&other_shop));
    assert_eq!(launchable.get("back office"), Some(&back));
    assert_eq!(inner.teams.len(), 1);
    // a team no tool has a record of is still listed, last
    let worked = vec![(back.clone(), vec!["some-tool".into()], 9)];
    assert_eq!(inner.recent(&worked).iter().map(|r| (r.name.as_str(), r.team.is_some(), r.at)).collect::<Vec<_>>(), [("back office", false, 9), ("shop", true, 0)]);
    let _ = std::fs::remove_dir_all(&here);
}

#[test]
fn two_recent_folders_that_would_be_called_alike_are_both_places_to_start_in() {
    let inner = Inner::default();
    let worked = vec![("/a/x/shop".into(), vec!["some-tool".into()], 9), ("/b/y/shop".into(), vec!["some-tool".into()], 7)];
    let folders: Vec<String> = inner.launchable(&worked).into_iter().map(|p| p.folder).collect();
    assert_eq!(folders, ["/a/x/shop", "/b/y/shop"]);
}

#[test]
fn a_team_is_a_folder_and_two_folders_that_read_alike_are_two_teams_called_apart() {
    let mut inner = Inner { here: "Laptop".into(), ..Inner::default() };
    assert_eq!(joins(&mut inner, &agent("a", "/a/work/shop", None)).text(), "shop one");
    // another folder of the same name: its parent's name goes in front, so the two are never said alike
    assert_eq!(joins(&mut inner, &agent("b", "/b/work/shop", None)).text(), "work shop one");
    // and a third goes up one more
    assert_eq!(joins(&mut inner, &agent("c", "/c/work/shop", None)).text(), "c work shop one");
    // a second agent in a folder joins that folder's team, however the path is written
    assert_eq!(joins(&mut inner, &agent("d", "/b/work/shop/", None)).text(), "work shop two");
    assert_eq!(joins(&mut inner, &agent("e", "/a/work/shop", None)).text(), "shop two");
    let named = |inner: &Inner, folder: &str| inner.team_name(&inner.team_at(folder).unwrap()).unwrap().to_string();
    assert_eq!(named(&inner, "/b/work/shop"), "work shop");
    let d = inner.folder_team("/d/shop").unwrap();
    assert_eq!((d.as_str(), inner.team_name(&d).unwrap()), (real("/d/shop").as_str(), "d shop"));
}

#[test]
fn a_folder_whose_name_another_computer_has_takes_this_computers_name_in_front() {
    let theirs = |team: &str| Callsign { project: team.into(), number: "one".into(), named: false, with_team: false };
    let mut inner = Inner { here: "Laptop".into(), ..Inner::default() };
    // told first: a new folder's team keeps off the name
    inner.taken_elsewhere(airband_core::radio::Taken { callsigns: vec![theirs("shop")], teams: vec![], ..Default::default() });
    assert_eq!(joins(&mut inner, &agent("a", "/x/shop", None)).text(), "laptop shop one");
    // told after: a team here that has the name is renamed, and its agents go with it
    assert_eq!(joins(&mut inner, &agent("b", "/x/garden", None)).text(), "garden one");
    assert!(inner.taken_elsewhere(airband_core::radio::Taken { callsigns: vec![theirs("shop"), theirs("garden")], teams: vec![], ..Default::default() }));
    assert_eq!(names(&inner), ["laptop shop one", "laptop garden one"]);
    let garden = inner.team_at("/x/garden").unwrap();
    assert_eq!(inner.team_name(&garden), Some("laptop garden"));
    // he cannot give a team a name a team on another of his computers has: names stay distinct
    assert!(inner.rename_team(&garden, "garden").is_err());
    // a name he gave a team is his: it stays, and only numbers that clash move
    inner.rename_team(&garden, "orchard").unwrap();
    assert!(inner.taken_elsewhere(airband_core::radio::Taken { callsigns: vec![theirs("shop"), theirs("garden"), theirs("orchard")], teams: vec![], ..Default::default() }));
    assert_eq!(names(&inner), ["laptop shop one", "orchard two"]);
}

#[test]
fn a_team_whose_every_name_is_taken_keeps_none_that_clashes() {
    let theirs = |team: &str| Callsign { project: team.into(), number: "one".into(), named: false, with_team: false };
    let mut inner = Inner { here: "Laptop".into(), ..Inner::default() };
    joins(&mut inner, &agent("a", "/x/shop", None));
    let shop = inner.team_at("/x/shop").unwrap();
    // every name its folder could have, with or without this computer's name, is a team elsewhere
    inner.taken_elsewhere(airband_core::radio::Taken { callsigns: vec![theirs("shop"), theirs("x shop"), theirs("laptop shop"), theirs("laptop x shop")], teams: vec![], ..Default::default() });
    assert_eq!(inner.team_name(&shop), Some("shop"));
    // no name is free for its folder: none is made up
    assert!(inner.name_for_folder("/x/shop").is_none());
}

#[test]
fn an_agent_taken_over_keeps_its_name_and_the_radios_are_told() {
    let mut inner = Inner::default();
    let first = joins(&mut inner, &agent("a", "/x/shop", None));
    let s = inner.find("a").cloned().unwrap();
    inner.record(Entry::said("m1".into(), &s, None, "done".into()));
    // back from a new process under another number, as checking in again can give it
    inner.session("a").unwrap().callsign.number = "two".into();
    let (rev, roster) = (inner.rev(), inner.roster_rev(&Default::default()));
    assert!(inner.keep_name("a", first.clone()));
    assert_eq!(inner.find("a").unwrap().callsign, first);
    // the radios are told by the roster; its lines are not sent again
    assert_ne!(inner.roster_rev(&Default::default()), roster);
    assert!(inner.log.iter().find(|e| e.id == "m1").unwrap().rev <= rev);
    // a name someone else has taken meanwhile is not taken from them
    joins(&mut inner, &agent("b", "/x/shop", None));
    let b = inner.find("b").unwrap().callsign.clone();
    assert!(!inner.keep_name("a", b));
}

#[test]
fn renaming_a_team_changes_only_what_it_is_called() {
    let mut inner = Inner::default();
    joins(&mut inner, &agent("a", "/x/shop", Some("refunds")));
    joins(&mut inner, &agent("b", "/x/shop", None));
    let shop = inner.team_at("/x/shop").unwrap();
    assert_eq!(inner.rename_team(&shop, "Store Front"), Ok(TeamName::new("store front").unwrap()));
    assert_eq!(names(&inner), ["store front refunds", "store front one"]);
    // its folder is still its folder: a new agent there joins it
    assert_eq!(joins(&mut inner, &agent("c", "/x/shop", None)).text(), "store front two");
    // a name another team has, or none, is refused in words
    joins(&mut inner, &agent("d", "/x/garden", None));
    let garden = inner.team_at("/x/garden").unwrap();
    assert_eq!(inner.rename_team(&garden, "store front"), Err("You already have a team called store front.".to_string()));
    assert!(inner.rename_team(&garden, "!!").is_err());
    // a team is found by its id, and never by what it is called
    assert!(inner.rename_team(&TeamId::new("garden"), "x").is_err());
}

#[test]
fn a_renamed_team_keeps_its_lines_its_folder_and_its_id() {
    let mut inner = Inner { here: "Laptop".into(), ..Inner::default() };
    joins(&mut inner, &agent("a", "/x/shop", None));
    let shop = inner.team_at("/x/shop").unwrap();
    says(&mut inner, "a", Kind::Report, "done");
    // its agent goes away; what it said stays in the team's view after the team is renamed
    inner.remove("a");
    inner.rename_team(&shop, "store").unwrap();
    let line = inner.log.last().unwrap().clone();
    assert!(inner.in_view(&line, Some(&shop), None));
    let m = inner.message(&line);
    assert_eq!((m.team.as_ref().map(|t| t.as_str()), m.group.as_str()), (Some(shop.as_str()), "store"));
    // renamed by the tower (another computer has the name): the id, and so the phone's room and colour, stay
    joins(&mut inner, &agent("b", "/x/garden", None));
    let garden = inner.team_at("/x/garden").unwrap();
    let theirs = Callsign { project: "garden".into(), number: "one".into(), named: false, with_team: false };
    assert!(inner.taken_elsewhere(airband_core::radio::Taken { callsigns: vec![theirs], teams: vec![], ..Default::default() }));
    let b = inner.find("b").unwrap();
    assert_eq!((b.team.as_str(), b.callsign.project.as_str()), (garden.as_str(), "laptop garden"));
    assert_eq!(inner.roster_entries(&Default::default())[0].team, garden);
}

#[test]
fn a_colour_he_chooses_for_a_team_is_kept_with_it_and_said_to_every_radio_in_the_roster() {
    let mut inner = Inner { here: "Laptop".into(), ..Inner::default() };
    joins(&mut inner, &agent("a", "/x/shop", None));
    joins(&mut inner, &agent("b", "/x/shop", None));
    joins(&mut inner, &agent("c", "/x/garden", None));
    let (shop, garden) = (inner.team_at("/x/shop").unwrap(), inner.team_at("/x/garden").unwrap());
    let colours = |inner: &Inner| inner.roster_entries(&Default::default()).into_iter().map(|r| (r.id.to_string(), r.team_colour)).collect::<BTreeMap<_, _>>();
    // none chosen: no radio is told one, and each draws its own
    assert!(colours(&inner).values().all(Option::is_none));
    let before = inner.roster_rev(&Default::default());
    inner.recolour_team(&shop, 3).unwrap();
    let now = colours(&inner);
    assert_eq!((now["a"], now["b"], now["c"]), (Some(3), Some(3), None), "every agent of the team, and no other");
    assert_ne!(inner.roster_rev(&Default::default()), before, "radios look at the roster again");
    // a radio of 8 is not told it
    let roster = airband_core::radio::Feed { roster: inner.roster_entries(&Default::default()), ..Default::default() };
    assert!(airband_core::radio::InVersion::in_version(roster, 8).roster.iter().all(|r| r.team_colour.is_none()));
    // renamed, it keeps its colour; a team that is gone is refused
    inner.rename_team(&shop, "store").unwrap();
    assert_eq!(colours(&inner)["a"], Some(3));
    assert!(inner.recolour_team(&TeamId::new("gone"), 1).is_err());
    // chosen on another radio for the project: its team here takes it, as its name does
    let mut told = airband_core::radio::TeamChoices::default();
    told.colour(inner.key_of(&garden).cloned().unwrap(), 5, 1);
    assert!(inner.chosen(told));
    assert_eq!(colours(&inner)["c"], Some(5));
}

#[test]
fn a_configured_team_with_no_agents_is_one_team_and_can_be_renamed() {
    let here = std::env::temp_dir().join(format!("airband-configured-{}", config::random_hex(6)));
    std::fs::create_dir_all(here.join("Shop")).unwrap();
    let folder = here.join("Shop").display().to_string();
    let listed: BTreeMap<String, String> = [("Shop".to_string(), folder.clone()), ("!!".to_string(), folder.clone())].into();
    let mut inner = Inner::default();
    inner.configure_teams(&listed);
    // listed once, under its configured name; a name with nothing in it is left out
    assert_eq!(inner.folder_teams().into_iter().collect::<Vec<_>>(), [("shop".to_string(), edges::folders::Folders::real(&edges::folders::Disk, &folder))]);
    let shop = inner.team_at(&folder).unwrap();
    assert_eq!(inner.rename_team(&shop, "store"), Ok(TeamName::new("store").unwrap()));
    assert_eq!(inner.folder_teams().into_keys().collect::<Vec<_>>(), ["store"]);
    // read from the configuration again at the next start: his name stays, and there is still one team
    inner.configure_teams(&listed);
    assert_eq!(inner.folder_teams().into_keys().collect::<Vec<_>>(), ["store"]);
    // an agent that starts there joins it
    assert_eq!(joins(&mut inner, &agent("a", &folder, None)).text(), "store one");
    let _ = std::fs::remove_dir_all(&here);
}

#[test]
fn one_found_by_its_tools_list_goes_to_the_team_it_was_started_under_when_it_says_so() {
    let mut inner = Inner::default();
    // first heard of from its tool's list: no name, so it is in its folder's team
    assert_eq!(joins(&mut inner, &agent("a", "/x/shop", None)).text(), "shop one");
    // its own first report has the name it was started under
    let mut named = agent("a", "/x/shop", None);
    named.name = Some("garden".into());
    assert_eq!(joins(&mut inner, &named).text(), "garden one");
    // and stays there on every report after
    assert_eq!(joins(&mut inner, &named).text(), "garden one");
    // one he moved himself is left where he put it
    joins(&mut inner, &agent("b", "/x/shop", None));
    let orchard = inner.new_team("orchard", true).unwrap();
    inner.move_to("b", &orchard, Mover::Him);
    let mut late = agent("b", "/x/shop", None);
    late.name = Some("garden".into());
    assert_eq!(joins(&mut inner, &late).project, "orchard");
}

/// A request for leave from `agent_id`, as `permit::ask` records it.
fn asks_leave(inner: &mut Inner, agent_id: &str, permit: &str, what: &str) -> String {
    let s = inner.find(agent_id).unwrap().clone();
    let id = format!("m{}", inner.seq() + 1);
    let request = permit::Request::waiting(what);
    let line = request.line().unwrap();
    inner.record(Entry { short: Some(line.clone()), options: vec![permit::ALLOW.into(), permit::DENY.into()], permit: Some(permit.into()), leave: Some(request), ..Entry::said(id.clone(), &s, Some(Kind::NeedsYou), line) });
    inner.permits.insert(permit.into(), Permit { always: None, agent_id: agent_id.into(), entry: id.clone(), decided: None, asked: Instant::now(), polled: Instant::now(), question: None, multiple: false, until: None, asker: None });
    id
}
fn card(inner: &Inner, id: &str) -> airband_core::radio::Message {
    inner.message(inner.log.iter().find(|e| e.id == id).unwrap())
}

#[test]
fn a_request_for_leave_offers_an_answer_only_while_the_harness_waits() {
    let mut inner = Inner::default();
    joins(&mut inner, &agent("a", "/x/shop", None));
    let line = asks_leave(&mut inner, "a", "p1", "run `make`");
    assert!(card(&inner, &line).permission && card(&inner, &line).options.len() == 2);
    // the harness stopped asking after it (its tool ended it, and shows its own prompt): the next sweep closes
    // it, and the line says where it went
    inner.permits.get_mut("p1").unwrap().polled = Instant::now().checked_sub(Duration::from_secs(61)).unwrap();
    let looked = Looked::now(&inner);
    inner.reap(&looked);
    let over = card(&inner, &line);
    assert!(!over.permission && over.options.is_empty() && inner.permits.is_empty());
    assert_eq!(over.text, "Wants to run `make`. It's asking at the keyboard now.");
    // it is still known as a request for leave, so a late answer is not taken for words to the agent
    assert!(inner.log.iter().any(|e| e.id == line && e.leave.is_some()));
}

#[test]
fn every_way_a_request_ends_closes_its_line_and_says_whether_the_agent_waits() {
    let mut inner = Inner::default();
    joins(&mut inner, &agent("a", "/x/shop", None));
    let waits = |inner: &mut Inner| inner.session("a").unwrap().waiting;
    let open = |inner: &mut Inner, permit: &str| {
        let line = asks_leave(inner, "a", permit, "run `make`");
        inner.set_aloud(&line, Aloud::Waiting);
        inner.session("a").unwrap().waiting = true;
        line
    };
    // he answered: his answer waits to be collected, the line offers nothing more, and the agent goes on
    let line = open(&mut inner, "p1");
    inner.close_permit("p1", permit::Ended::Answered { allow: true, reason: String::new(), picked: Vec::new(), on: None });
    assert_eq!(inner.permits["p1"].decided, Some(permit::Decided { allow: true, reason: String::new(), picked: Vec::new(), always: false }));
    assert!(card(&inner, &line).options.is_empty() && !card(&inner, &line).permission && inner.unheard().next().is_none() && !waits(&mut inner));
    assert_eq!(card(&inner, &line).text, "Wants to run `make`. Allowed.", "and says how he answered");
    // the harness gave up waiting and asks at its keyboard: the line says so, and the agent still waits
    let line = open(&mut inner, "p2");
    inner.close_permit("p2", permit::Ended::AtKeyboard);
    assert!(card(&inner, &line).options.is_empty() && !inner.permits.contains_key("p2") && inner.unheard().next().is_none() && waits(&mut inner));
    assert_eq!(card(&inner, &line).text, permit::Request { ended: Some(permit::RequestEnded::AtKeyboard), ..permit::Request::waiting("run `make`") }.line().unwrap());
    // it asked something newer: the older line is closed
    let line = open(&mut inner, "p3");
    inner.close_permit("p3", permit::Ended::Replaced);
    assert!(card(&inner, &line).options.is_empty() && !inner.permits.contains_key("p3") && inner.unheard().next().is_none());
    assert_eq!(card(&inner, &line).text, "Wants to run `make`. It asked something newer.", "never that it asks at the keyboard");
    // nobody asks after it any more: it was answered at the keyboard, or the agent has gone
    let line = open(&mut inner, "p4");
    inner.close_permit("p4", permit::Ended::Gone);
    assert!(card(&inner, &line).options.is_empty() && !inner.permits.contains_key("p4") && inner.unheard().next().is_none() && !waits(&mut inner));
    assert_eq!(card(&inner, &line).text, "Wants to run `make`. It stopped waiting for your answer.", "never that it asks at the keyboard");
    // a request that is already over is not ended twice
    inner.close_permit("p4", permit::Ended::Answered { allow: true, reason: String::new(), picked: Vec::new(), on: None });
    assert!(!inner.permits.contains_key("p4"));
}

#[test]
fn a_request_from_before_the_tower_started_is_over() {
    let mut inner = Inner::default();
    joins(&mut inner, &agent("a", "/x/shop", None));
    let line = asks_leave(&mut inner, "a", "p1", "run `make`");
    // what a restart leaves: the line as saved, and no record of anyone waiting
    inner.permits.clear();
    inner.log.iter_mut().for_each(|e| e.permit = None);
    inner.close_requests_from_before();
    let c = card(&inner, &line);
    assert!(!c.permission && c.options.is_empty(), "{c:?}");
    assert_eq!(c.text, "Wants to run `make`. airband restarted before you answered.", "never that it asks at the keyboard");
    assert!(inner.log.iter().any(|e| e.id == line && e.leave.is_some()));
}

#[test]
fn numbers_in_order_and_a_name_that_reads_as_a_taken_number_takes_none_from_its_agent() {
    let mut inner = Inner::default();
    joins(&mut inner, &agent("a", "/x/shop", None));
    joins(&mut inner, &agent("b", "/x/shop", None));
    assert_eq!(names(&inner), ["shop one", "shop two"]);
    // a third session called "shop 2" in its tool: two is b's, given when b appeared, so the new one takes the
    // next free number and b keeps its own
    joins(&mut inner, &agent("c", "/x/shop", Some("shop 2")));
    let called = |inner: &Inner, id: &str| inner.find(id).unwrap().callsign.text();
    assert_eq!((called(&inner, "b"), called(&inner, "c")), ("shop two".to_string(), "shop three".to_string()));
    // the same name again changes nothing; a new name renames
    joins(&mut inner, &agent("c", "/x/shop", Some("shop 2")));
    assert_eq!(called(&inner, "c"), "shop three");
    joins(&mut inner, &agent("c", "/x/shop", Some("questions")));
    assert_eq!(names(&inner), ["shop one", "shop two", "shop questions"]);
    // a name another session has is not taken from it: the newcomer takes the lowest free number
    joins(&mut inner, &agent("d", "/x/shop", Some("shop questions")));
    assert_eq!(called(&inner, "d"), "shop three");
    assert_eq!(called(&inner, "c"), "shop questions");
}

#[test]
fn a_question_stays_open_through_a_rename_and_follows_the_agent() {
    let mut inner = Inner::default();
    joins(&mut inner, &agent("a", "/x/backoffice", None));
    let q = says(&mut inner, "a", Kind::NeedsYou, "Ship it?");
    let (before, roster) = (inner.rev(), inner.roster_rev(&Default::default()));
    joins(&mut inner, &agent("a", "/x/backoffice", Some("backoffice login fix")));
    assert!(inner.open_ids().contains(&q));
    let m = inner.message(&inner.log[0]);
    // the room is the project, however many words the name has; the agent goes by the name he gave it alone
    assert_eq!((m.from.as_str(), m.group.as_str()), ("login fix", "backoffice"));
    // and radios are told by the roster, without the line being sent again
    assert_ne!(inner.roster_rev(&Default::default()), roster);
    assert!(inner.log[0].rev <= before);
}

#[test]
fn a_dead_agents_question_does_not_pass_to_whoever_takes_its_callsign() {
    let mut inner = Inner::default();
    joins(&mut inner, &agent("old", "/x/shop", None));
    let q = says(&mut inner, "old", Kind::NeedsYou, "Rewrite them?");
    inner.remove("old");
    joins(&mut inner, &agent("new", "/x/shop", None));
    assert_eq!(names(&inner), ["shop one"]);
    assert!(inner.open_ids().is_empty());
    // the old line still says who asked, and is nobody's now
    assert!(inner.sender(&inner.log.iter().find(|e| e.id == q).unwrap().clone()).is_none());
}

#[test]
fn open_means_asked_and_not_yet_answered() {
    let mut inner = Inner::default();
    joins(&mut inner, &agent("a", "/x/shop", None));
    joins(&mut inner, &agent("b", "/x/backoffice", None));
    let qa = says(&mut inner, "a", Kind::NeedsYou, "Rewrite them?");
    let qb = says(&mut inner, "b", Kind::NeedsYou, "Ship it?");
    says(&mut inner, "a", Kind::Fyi, "Still here.");
    assert_eq!(inner.open_ids(), HashSet::from([qa.clone(), qb.clone()]));
    // he answers one
    let to = vec![inner.find("a").unwrap().clone()];
    inner.record(Entry::his("r1".into(), &to, "rewrite".into()));
    assert_eq!(inner.open_ids(), HashSet::from([qb.clone()]));
    assert!(inner.item(inner.entry(&qa).unwrap()).asked.is_none());
    // the other goes on to report something: its question is still his to answer
    says(&mut inner, "b", Kind::Report, "Also fixed the footer.");
    assert_eq!(inner.open_ids(), HashSet::from([qb.clone()]));
    // but once it has spoken past it three times it is let go: it has decided for itself by then
    says(&mut inner, "b", Kind::Report, "And the header.");
    assert_eq!(inner.open_ids(), HashSet::from([qb.clone()]));
    says(&mut inner, "b", Kind::Report, "And the sidebar.");
    assert!(inner.open_ids().is_empty());
    // a newer question of its own is open again
    let qb2 = says(&mut inner, "b", Kind::NeedsYou, "Ship it now, or after the weekend?");
    assert_eq!(inner.open_ids(), HashSet::from([qb2]));
}

#[test]
fn what_an_agent_is_doing() {
    let mut inner = Inner::default();
    for id in ["w", "q", "s", "d"] {
        joins(&mut inner, &agent(id, &format!("/x/{id}"), None));
    }
    let q = says(&mut inner, "q", Kind::NeedsYou, "Ship it?");
    says(&mut inner, "s", Kind::Stalled, "Two done. I'll do the third next.");
    says(&mut inner, "d", Kind::Report, "Shipped.");
    for id in ["q", "s", "d"] {
        inner.session(id).unwrap().waiting = true;
    }
    // at work on a turn, and heard from a moment ago
    inner.session("w").unwrap().active_at = now_ms();
    let open = inner.open_ids();
    assert_eq!(open, HashSet::from([q]));
    let state = |id: &str| inner.state_of(inner.find(id).unwrap(), &open);
    assert_eq!([state("w"), state("q"), state("s"), state("d")], [AgentState::Working, AgentState::Asking, AgentState::Stalled, AgentState::Idle]);
    assert_eq!(inner.stalled().iter().map(|s| s.agent.id.as_str()).collect::<Vec<_>>(), ["s"]);
}

#[test]
fn each_radio_has_its_own_call() {
    let mut inner = Inner::default();
    for radio in ["phone", "desk"] {
        let c = inner.call(radio);
        c.presence.says(ON_CALL);
        c.ready = true;
    }
    inner.call("desk").held = true;
    assert_eq!(inner.free_radio().as_deref(), Some("phone"));
    joins(&mut inner, &agent("a", "/x/shop", None));
    let t = queued(&mut inner, "a", Kind::NeedsYou, "Ship it?");
    inner.call("phone").outbox = Some(Transmission { id: t.as_str().into(), agent: Default::default(), callsign: "shop one".into(), kind: Kind::NeedsYou, say: String::new(), words: String::new(), waiting: 0 });
    inner.call("phone").ready = false;
    // the agent goes back to work: what the phone was about to say is withdrawn, and only there
    inner.no_longer_waiting("a");
    assert!(inner.call("phone").outbox.is_none() && inner.call("phone").ready);
}

/// Something an agent said that is in the reading queue, as `intake::enqueue` leaves it once judged.
fn queued(inner: &mut Inner, agent_id: &str, kind: Kind, text: &str) -> String {
    let s = inner.find(agent_id).unwrap().clone();
    let id = format!("m{}", inner.seq() + 1);
    inner.record(Entry { aloud: Aloud::Waiting, short: Some(text.into()), ..Entry::said(id.clone(), &s, Some(kind), text.into()) });
    id
}
fn aloud(inner: &Inner, id: &str) -> Aloud {
    inner.log.iter().find(|e| e.id == id).unwrap().aloud.clone()
}
fn dropped(why: Dropped) -> Aloud {
    Aloud::dropped(why)
}

#[test]
fn a_report_he_has_not_heard_is_kept_when_he_speaks_to_its_agent_and_its_question_is_not() {
    let mut inner = Inner::default();
    joins(&mut inner, &agent("a", "/x/shop", None));
    let report = queued(&mut inner, "a", Kind::Report, "Shipped.");
    let question = queued(&mut inner, "a", Kind::NeedsYou, "Ship the next one?");
    inner.no_longer_waiting("a");
    assert_eq!((aloud(&inner, &report), aloud(&inner, &question)), (Aloud::Waiting, dropped(Dropped::Answered)));
    // something newer from the same agent still takes the place of what it said before
    inner.supersede("a", false);
    assert_eq!(aloud(&inner, &report), dropped(Dropped::Superseded));
    assert_eq!(inner.unheard().count(), 0);
}

#[test]
fn every_way_out_of_the_reading_queue_is_written_down_with_its_reason() {
    let mut inner = Inner::default();
    joins(&mut inner, &agent("a", "/x/shop", None));
    joins(&mut inner, &agent("b", "/x/backoffice", None));
    // routine: the judge found nothing for his ears
    let routine = queued(&mut inner, "a", Kind::Report, "Still going.");
    inner.fill(&routine, &judge::Judged { kind: Kind::Fyi, say: "Still going.".into(), cut: false, options: Vec::new(), recommended: None, read: None, background: false, own_session: false, whole: false });
    assert_eq!(aloud(&inner, &routine), dropped(Dropped::Routine));
    // dismissed, and a request for leave that is over
    let leave = asks_leave(&mut inner, "a", "p1", "run `make`");
    inner.set_aloud(&leave, Aloud::Waiting);
    inner.close_permit("p1", permit::Ended::Gone);
    assert_eq!(aloud(&inner, &leave), dropped(Dropped::PermissionEnded));
    // its agent has gone: the question goes, the report is still his news
    let report = queued(&mut inner, "b", Kind::Report, "Refunds sent.");
    let question = queued(&mut inner, "b", Kind::NeedsYou, "Send the rest?");
    inner.remove("b");
    assert_eq!((aloud(&inner, &report), aloud(&inner, &question)), (Aloud::Waiting, dropped(Dropped::AgentGone)));
    // said long before he turned reading aloud on
    inner.log.iter_mut().find(|e| e.id == report).unwrap().at = 1;
    inner.leave_old_news();
    assert_eq!(aloud(&inner, &report), dropped(Dropped::Stale));
    // each of those is in the trail `airband status` shows, with what it was and what it became
    for (line, why) in [(&routine, Dropped::Routine), (&leave, Dropped::PermissionEnded), (&question, Dropped::AgentGone), (&report, Dropped::Stale)] {
        assert!(inner.aloud_trail.iter().any(|c| &c.line == line && c.from == Aloud::Waiting && c.to == dropped(why)), "{why:?}");
    }
    assert!(inner.unheard().next().is_none());
}

#[test]
fn a_line_dropped_while_he_was_listening_is_marked_as_missed_with_its_reason() {
    let mut inner = Inner::default();
    joins(&mut inner, &agent("a", "/x/shop", None));
    // nobody on a call: a report replaced by a newer one was never going to be read, and is not marked
    let early = queued(&mut inner, "a", Kind::Report, "Half done.");
    inner.set_aloud(&early, Aloud::dropped(Dropped::Superseded));
    assert_eq!(inner.message(inner.log.iter().find(|e| e.id == early).unwrap()).not_read, None);
    // a radio on a call: the same thing is something he was listening for and did not hear
    inner.radio_says("car", ON_CALL);
    let report = queued(&mut inner, "a", Kind::Report, "Shipped.");
    let before = inner.rev();
    inner.set_aloud(&report, Aloud::dropped(Dropped::Superseded));
    let line = inner.log.iter().find(|e| e.id == report).unwrap();
    assert_eq!(inner.message(line).not_read, Some(Dropped::Superseded));
    // and the line counts as changed, so a radio showing the chat is sent it again with the mark
    assert!(line.rev > before);
    // what was never for his ears, or was said before he turned reading on, is not something he missed
    for why in [Dropped::Routine, Dropped::Stale] {
        let id = queued(&mut inner, "a", Kind::Report, "Still going.");
        inner.set_aloud(&id, Aloud::dropped(why));
        assert_eq!(inner.message(inner.log.iter().find(|e| e.id == id).unwrap()).not_read, None, "{why:?}");
    }
    // one he heard and that is then let go was not missed
    let heard = queued(&mut inner, "a", Kind::NeedsYou, "Ship it?");
    inner.set_aloud(&heard, Aloud::Heard { radio: "car".into(), at: 1 });
    inner.set_aloud(&heard, Aloud::dropped(Dropped::Dismissed));
    assert_eq!(inner.message(inner.log.iter().find(|e| e.id == heard).unwrap()).not_read, None);
}

#[test]
fn a_radio_is_where_it_says_it_is() {
    use airband_core::radio::Presence as Said;
    let mut inner = Inner::default();
    joins(&mut inner, &agent("a", "/x/shop", None));
    // it says it is showing the chat and not on a call: there is someone to ask, and nobody to read to
    inner.radio_says("phone", Said { on_call: false, showing_chat: true });
    assert!(inner.following() && !inner.connected() && inner.call("phone").presence.showing_chat());
    assert_eq!(inner.free_radio(), None);
    // it says it is on a call: it is free to be handed something, from that moment
    inner.radio_says("phone", ON_CALL);
    assert!(inner.connected() && !inner.call("phone").presence.showing_chat());
    assert_eq!(inner.free_radio().as_deref(), Some("phone"));
    // what it took and never said it heard goes back in the queue when it comes on a call again
    let report = queued(&mut inner, "a", Kind::Report, "Shipped.");
    inner.set_aloud(&report, Aloud::Handed { radio: "phone".into(), at: 1 });
    inner.radio_says("phone", Said::default());
    assert!(!inner.connected());
    inner.radio_says("phone", ON_CALL);
    assert_eq!(aloud(&inner, &report), Aloud::Waiting);
}

#[test]
fn what_came_of_what_he_said_is_told_to_the_radio_that_said_it() {
    use airband_core::radio::Outcome;
    let mut inner = Inner::default();
    let before = inner.rev();
    inner.settle("phone", "u1", Outcome::Answered { reply: Reply { say: "Sent to shop one.".into(), ..Reply::default() } });
    inner.settle("desk", "u2", Outcome::Rejected { why: airband_core::radio::Rejected::TooOld });
    // each radio is told its own, once it asks from before the outcome
    assert_eq!(inner.settled_for("phone", Some(before)).iter().map(|s| s.id.as_str()).collect::<Vec<_>>(), ["u1"]);
    assert_eq!(inner.settled_for("desk", None).iter().map(|s| s.id.as_str()).collect::<Vec<_>>(), ["u2"]);
    // and not again once it has asked from after it
    assert!(inner.settled_for("phone", Some(inner.rev())).is_empty());
    // only so many are kept; the database has the rest for a radio that asks again by id
    (0..SETTLED_KEEP + 5).for_each(|n| inner.settle("phone", &format!("n{n}"), Outcome::Taken));
    assert_eq!(inner.settled.len(), SETTLED_KEEP);
}

#[test]
fn what_a_radio_took_and_did_not_hear_goes_back_in_the_queue() {
    let mut inner = Inner::default();
    joins(&mut inner, &agent("a", "/x/shop", None));
    let report = queued(&mut inner, "a", Kind::Report, "Shipped.");
    inner.set_aloud(&report, Aloud::Handed { radio: "phone".into(), at: 1 });
    inner.call("phone").handed = Some(Transmission { id: report.as_str().into(), agent: Default::default(), callsign: "shop one".into(), kind: Kind::Report, say: String::new(), words: String::new(), waiting: 0 });
    assert_eq!(inner.unheard().count(), 1);
    inner.give_back("phone");
    assert_eq!(aloud(&inner, &report), Aloud::Waiting);
    assert!(inner.call("phone").handed.is_none());
    // heard: it is out of the queue, and stays on record as heard
    inner.set_aloud(&report, Aloud::Heard { radio: "phone".into(), at: 2 });
    inner.give_back("phone");
    assert!(matches!(aloud(&inner, &report), Aloud::Heard { .. }) && inner.unheard().next().is_none());
}

#[test]
fn at_start_a_gone_agents_question_goes_and_its_recent_report_stays() {
    let mut inner = Inner::default();
    joins(&mut inner, &agent("a", "/x/shop", None));
    joins(&mut inner, &agent("b", "/x/backoffice", None));
    let live = queued(&mut inner, "a", Kind::NeedsYou, "Ship it?");
    let report = queued(&mut inner, "b", Kind::Report, "Refunds sent.");
    let old = queued(&mut inner, "b", Kind::Report, "Started.");
    let question = queued(&mut inner, "b", Kind::NeedsYou, "Send the rest?");
    inner.log.iter_mut().find(|e| e.id == old).unwrap().at = 1;
    inner.set_aloud(&live, Aloud::Handed { radio: "phone".into(), at: 1 });
    inner.sessions.retain(|s| s.agent.id != "b");
    inner.settle_reading();
    assert_eq!([aloud(&inner, &live), aloud(&inner, &report)], [Aloud::Waiting, Aloud::Waiting]);
    assert_eq!((aloud(&inner, &old), aloud(&inner, &question)), (dropped(Dropped::Stale), dropped(Dropped::AgentGone)));
}

#[test]
fn a_radio_that_only_reads_and_types_keeps_who_it_was_talking_to() {
    let mut inner = Inner::default();
    joins(&mut inner, &agent("a", "/x/shop", None));
    // never on a call: it has not polled for anything to play
    inner.call("phone").focus = Some("a".into());
    let looked = Looked::now(&inner);
    inner.reap(&looked);
    assert_eq!(inner.calls.get("phone").and_then(|c| c.focus.as_deref()), Some("a"));
}

fn kept_session(id: &str, cwd: Option<&str>, project: &str) -> Session {
    // kept in a team that is no longer there
    Session::new(Agent { cwd: cwd.map(String::from), ..agent(id, "", None) }, Callsign { project: project.into(), number: "one".into(), named: false, with_team: false }, TeamId::new(format!("/gone/{project}")))
}

#[test]
fn an_agent_no_team_can_be_found_for_is_not_taken_in_under_a_made_up_team() {
    let mut inner = Inner::default();
    // no name it was started under, and a folder with no name in its path
    let _ = inner.check_in(&agent("a", "/", None));
    assert!(inner.sessions.is_empty());
    assert!(inner.teams.is_empty());
}

#[test]
fn a_kept_agent_whose_team_is_gone_goes_to_its_folders_team_or_is_let_go() {
    let mut inner = Inner { sessions: vec![kept_session("a", Some("/x/shop"), "gone"), kept_session("b", None, "!!")], ..Inner::default() };
    inner.settle_teams();
    // no team is made from a name nothing has, and nobody is left in no team
    assert_eq!(inner.teams.values().map(|t| t.name.as_str()).collect::<Vec<_>>(), ["shop"]);
    assert_eq!(inner.sessions.iter().map(|s| (s.agent.id.as_str(), s.team.as_str())).collect::<Vec<_>>(), [("a", real("/x/shop").as_str())]);
}

#[test]
fn an_agent_started_under_a_name_comes_back_to_its_team_after_he_renames_it() {
    let mut inner = Inner::default();
    let mut garden = agent("a", "/x/shop", None);
    garden.name = Some("garden".into());
    assert_eq!(joins(&mut inner, &garden).text(), "garden one");
    let team = inner.team_called("garden").unwrap();
    inner.rename_team(&team, "orchard").unwrap();
    // it goes away and checks in again, still started under the old name
    inner.remove("a");
    assert_eq!(joins(&mut inner, &garden).text(), "orchard one");
    assert_eq!(inner.teams.len(), 1);
}

#[test]
fn a_name_an_agent_is_started_under_keeps_team_names_distinct_and_short() {
    let mut inner = Inner { here: "Laptop".into(), elsewhere: airband_core::radio::Taken { callsigns: vec![Callsign { project: "garden".into(), number: "one".into(), named: false, with_team: false }], ..Default::default() }, ..Inner::default() };
    let mut a = agent("a", "/x/shop", None);
    a.name = Some("garden".into());
    let _ = inner.check_in(&a);
    let mut b = agent("b", "/x/shop", None);
    b.name = Some("a name far longer than any team may have".into());
    let _ = inner.check_in(&b);
    // neither is a team here: one is the name of a team on another computer, the other is too long
    assert!(inner.teams.values().all(|t| t.name != "garden" && t.name.as_str().chars().count() <= 24), "{:?}", inner.teams);
}

#[test]
fn a_clash_with_another_computer_that_no_name_settles_is_not_said_to_be_a_rename() {
    let mut inner = Inner { here: "Laptop".into(), ..Inner::default() };
    let shop = inner.folder_team("/shop").unwrap();
    let theirs = |t: &str| Callsign { project: t.into(), number: "nine".into(), named: false, with_team: false };
    assert!(!inner.taken_elsewhere(airband_core::radio::Taken { callsigns: vec![theirs("shop"), theirs("laptop shop")], teams: vec![], ..Default::default() }));
    assert_eq!(inner.team_name(&shop), Some("shop"));
}

#[test]
fn a_new_team_is_never_an_old_one_by_its_name_and_a_models_name_is_not_his() {
    let mut inner = Inner::default();
    inner.folder_team("/x/shop").unwrap();
    assert!(inner.new_team("shop", false).is_err());
    assert_eq!(inner.teams.len(), 1);
    let orchard = inner.new_team("orchard", false).unwrap();
    assert!(!inner.teams[&orchard].named);
}

#[test]
fn a_start_keeps_the_name_he_gave_a_configured_team_and_makes_no_ghost() {
    let listed: BTreeMap<String, String> = [("shop".to_string(), "/x/shop".to_string())].into();
    let mut inner = Inner::default();
    inner.new_folder_team("/x/shop", TeamName::new("garden").unwrap(), true);
    let mut kept = kept_session("a", Some("/x/shop"), "garden");
    kept.team = TeamId::new(real("/x/shop"));
    inner.sessions.push(kept);
    inner.teams_at_start(&listed);
    assert_eq!(inner.teams.iter().map(|(id, t)| (id.as_str(), t.name.as_str(), t.named)).collect::<Vec<_>>(), [(real("/x/shop").as_str(), "garden", true)]);
    assert_eq!(inner.sessions[0].callsign.text(), "garden one");
}

#[test]
fn a_start_keeps_the_name_the_tower_gave_a_configured_team_to_stay_distinct() {
    let listed: BTreeMap<String, String> = [("shop".to_string(), "/x/shop".to_string())].into();
    let mut inner = Inner { here: "Laptop".into(), ..Inner::default() };
    inner.configure_teams(&listed);
    assert!(inner.taken_elsewhere(airband_core::radio::Taken { callsigns: vec![Callsign { project: "shop".into(), number: "one".into(), named: false, with_team: false }], teams: vec![], ..Default::default() }));
    assert_eq!(inner.team_name(&TeamId::new(real("/x/shop"))), Some("laptop shop"));
    // the next start knows nothing of the other computer yet: the name it was given stays
    let mut next = Inner { here: "Laptop".into(), teams: inner.teams.clone(), ..Inner::default() };
    next.configure_teams(&listed);
    assert_eq!(next.team_name(&TeamId::new(real("/x/shop"))), Some("laptop shop"));
}

#[test]
fn a_renamed_teams_agents_never_take_a_callsign_another_agent_has() {
    let mut inner = Inner::default();
    let shop = inner.folder_team("/x/shop").unwrap();
    let garden = inner.folder_team("/x/garden").unwrap();
    let mut a = kept_session("a", Some("/x/shop"), "shop");
    a.team = shop.clone();
    // one in another team still called by a name the renamed team now takes
    let mut b = kept_session("b", Some("/x/garden"), "orchard");
    b.team = garden;
    inner.sessions = vec![a, b];
    inner.rename_team(&shop, "orchard").unwrap();
    assert_eq!(names(&inner), ["orchard two", "orchard one"]);
}

#[test]
fn an_agent_started_under_a_name_no_team_can_have_goes_in_its_folders_team() {
    let mut inner = Inner::default();
    let mut a = agent("a", "/x/shop", None);
    a.name = Some("a name far longer than any team may have".into());
    assert_eq!(inner.check_in(&a).map(|c| c.text()).as_deref(), Some("shop one"));
}

#[test]
fn a_team_is_let_go_only_when_nothing_is_in_it_and_its_folder_is_gone() {
    let here = std::env::temp_dir().join(format!("airband-unused-{}", config::random_hex(6)));
    let folder = |name: &str| {
        std::fs::create_dir_all(here.join(name)).unwrap();
        here.join(name).display().to_string()
    };
    let (kept, gone, talked) = (folder("kept"), folder("gone"), folder("talked"));
    let mut inner = Inner::default();
    let ids: Vec<TeamId> = [&kept, &gone, &talked].iter().map(|f| inner.folder_team(f).unwrap()).collect();
    joins(&mut inner, &agent("a", &talked, None));
    says(&mut inner, "a", Kind::Report, "done");
    inner.remove("a");
    let named = inner.new_team("errands", true).unwrap();
    std::fs::remove_dir_all(here.join("gone")).unwrap();
    std::fs::remove_dir_all(here.join("talked")).unwrap();
    let missing = Looked::now(&inner).missing;
    assert!(inner.drop_unused_teams(&missing));
    // a folder still there keeps its team; one whose chat lines remain keeps it; a team with no folder and
    // nothing in it goes, as does the one whose folder went
    assert!(inner.teams.contains_key(&ids[0]));
    assert!(!inner.teams.contains_key(&ids[1]));
    assert!(inner.teams.contains_key(&ids[2]));
    assert!(!inner.teams.contains_key(&named));
    assert!(!inner.drop_unused_teams(&missing));
    let _ = std::fs::remove_dir_all(&here);
}

#[test]
fn no_way_of_naming_a_team_gives_it_a_name_another_team_has() {
    let here = std::env::temp_dir().join(format!("airband-samename-{}", config::random_hex(6)));
    let folder = |name: &str| {
        std::fs::create_dir_all(here.join(name)).unwrap();
        here.join(name).display().to_string()
    };
    let (shop, back) = (folder("shop"), folder("back"));
    let mut inner = Inner::default();
    let shop_id = inner.folder_team(&shop).unwrap();
    let back_id = inner.folder_team(&back).unwrap();
    assert_eq!(inner.team_name(&shop_id), Some("shop"));
    assert_eq!(inner.team_name(&back_id), Some("back"));
    assert!(inner.rename_team(&back_id, "shop").is_err());
    let _ = std::fs::remove_dir_all(&here);
}

#[test]
fn whether_there_is_more_to_read_is_the_verdict_kept_on_the_line_never_a_comparison_of_words() {
    let mut inner = Inner::default();
    joins(&mut inner, &agent("a", "/x/shop", None));
    let id = queued(&mut inner, "a", Kind::Report, "Refunds sent. All forty of them, each checked against the order.");
    let verdict = |say: &str, cut: bool| judge::Judged { kind: Kind::Report, say: say.into(), cut, options: Vec::new(), recommended: None, read: None, background: false, own_session: false, whole: false };
    // the model cut it down, though its line reads like the start of the message
    inner.fill(&id, &verdict("Refunds sent.", true));
    let e = inner.log.iter().find(|e| e.id == id).unwrap().clone();
    assert!(inner.message(&e).long);
    // the model said it is fine as written, though its words differ from the message's
    inner.fill(&id, &verdict("Refunds sent, all forty checked.", false));
    let e = inner.log.iter().find(|e| e.id == id).unwrap().clone();
    assert!(!inner.message(&e).long);
}

#[test]
fn a_line_not_yet_summarised_has_more_to_read_exactly_when_its_opening_stops_short() {
    let line = |full: &str| Entry { id: "l".into(), full: full.into(), ..Entry::default() };
    assert!(!line("Refunds sent.").more_to_read());
    assert!(!line("Refunds sent. All forty.").more_to_read());
    assert!(line("Refunds sent. All forty. Each checked against the order.").more_to_read());
}

#[test]
fn of_two_free_radios_the_one_he_showed_was_there_last_takes_it_never_the_first_by_name() {
    let mut inner = Inner::default();
    for radio in ["zed", "alpha"] {
        let c = inner.call(radio);
        c.presence.says(ON_CALL);
        c.ready = true;
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(inner.free_radio().as_deref(), Some("alpha"));
    // a request from the other shows it is there now
    inner.call("zed");
    assert_eq!(inner.free_radio().as_deref(), Some("zed"));
}

/// What the model reading a line made of it, as nothing worth his attention.
fn routine(say: &str) -> judge::Judged {
    judge::Judged { kind: Kind::Fyi, say: say.into(), cut: false, options: Vec::new(), recommended: None, read: None, background: true, own_session: false, whole: false }
}
/// He said something to this agent from a radio, and it went.
fn he_says(inner: &mut Inner, agent_id: &str, text: &str) -> String {
    let s = inner.find(agent_id).unwrap().clone();
    let id = format!("h{}", inner.seq() + 1);
    inner.record(Entry::his(id.clone(), std::slice::from_ref(&s), text.into()));
    id
}
fn kind_of(inner: &Inner, id: &str) -> Option<Kind> {
    inner.log.iter().find(|e| e.id == id).unwrap().kind
}

#[test]
fn what_an_agent_says_back_to_him_is_never_left_out_as_routine() {
    let mut inner = Inner::default();
    joins(&mut inner, &agent("a", "/x/shop", None));
    // on its own, a line the model calls routine is left out of the chat and not read out
    let chatter = queued(&mut inner, "a", Kind::Report, "Still going.");
    inner.fill(&chatter, &routine("Still going."));
    assert_eq!((kind_of(&inner, &chatter), aloud(&inner, &chatter)), (Some(Kind::Fyi), dropped(Dropped::Routine)));
    // he asks it something: the first thing it says next is its answer, shown and read to him as a report
    he_says(&mut inner, "a", "are you still working?");
    let answer = queued(&mut inner, "a", Kind::Report, "Yes, still on the importer.");
    assert!(inner.answers_him(&answer));
    // the judge is told so, with his words beside it
    let item = inner.item(inner.entry(&answer).unwrap());
    assert!(item.answers && item.asked.as_deref() == Some("are you still working?"));
    inner.fill(&answer, &routine("Still on the importer."));
    assert_eq!((kind_of(&inner, &answer), aloud(&inner, &answer)), (Some(Kind::Report), Aloud::Waiting));
    assert!(!card(&inner, &answer).kind.is_some_and(|k| k == Kind::Fyi), "the radio is not told it is routine");
    // what it says after that, unasked, is judged as it is
    let later = queued(&mut inner, "a", Kind::Report, "Still going.");
    assert!(!inner.answers_him(&later));
    assert_eq!(inner.item(inner.entry(&later).unwrap()).asked.as_deref(), Some("are you still working?"));
    inner.fill(&later, &routine("Still going."));
    assert_eq!(kind_of(&inner, &later), Some(Kind::Fyi));
}

/// He asks while the agent is at work, and its turn is stopped to let his words in. What it wrote as it stopped
/// is routine and left out. Its answer to him comes after that, and is still the first he sees: it is kept,
/// whatever the model made of it.
#[test]
fn a_routine_line_left_out_of_his_chat_does_not_count_as_the_answer_to_him() {
    let mut inner = Inner::default();
    joins(&mut inner, &agent("a", "/x/shop", None));
    he_says(&mut inner, "a", "can you publish it?");
    let stopped = queued(&mut inner, "a", Kind::Fyi, "Both test runs are going.");
    let answer = queued(&mut inner, "a", Kind::Report, "Almost there: it publishes once the runs finish.");
    assert!(inner.answers_him(&answer));
    inner.fill(&answer, &routine("It publishes once the runs finish."));
    assert_eq!((kind_of(&inner, &answer), aloud(&inner, &answer)), (Some(Kind::Report), Aloud::Waiting));
    assert_eq!(kind_of(&inner, &stopped), Some(Kind::Fyi));
    // one answer is enough: what follows it is judged as it is
    let later = queued(&mut inner, "a", Kind::Report, "Still going.");
    inner.fill(&later, &routine("Still going."));
    assert_eq!(kind_of(&inner, &later), Some(Kind::Fyi));
}

#[test]
fn a_request_for_leave_or_airbands_own_note_between_his_words_and_the_answer_does_not_hide_it() {
    let mut inner = Inner::default();
    joins(&mut inner, &agent("a", "/x/shop", None));
    he_says(&mut inner, "a", "are you still working?");
    // its tool asks leave for a command at the same moment, and airband notes what it is doing
    asks_leave(&mut inner, "a", "p1", "run `make`");
    let s = inner.find("a").unwrap().clone();
    inner.record(Entry { short: Some("Running the build.".into()), ..Entry::said("note".into(), &s, Some(Kind::Fyi), "Running the build.".into()) });
    let notice = queued(&mut inner, "a", Kind::NeedsYou, "It needs your permission.");
    inner.log.iter_mut().find(|e| e.id == notice).unwrap().notice = true;
    let answer = queued(&mut inner, "a", Kind::Report, "Yes, building now.");
    inner.fill(&answer, &routine("Building now."));
    assert_eq!((kind_of(&inner, &answer), aloud(&inner, &answer)), (Some(Kind::Report), Aloud::Waiting));
    // the request is still there for him to answer, as it was
    let card = inner.entry(&inner.permits["p1"].entry).unwrap();
    assert!(card.kind == Some(Kind::NeedsYou) && inner.permits["p1"].decided.is_none());
}

#[test]
fn a_delayed_summary_sees_only_what_the_agent_was_told_before_the_message() {
    let mut inner = Inner::default();
    joins(&mut inner, &agent("a", "/x/shop", None));
    he_says(&mut inner, "a", "Check the totals.");
    let line = queued(&mut inner, "a", Kind::Report, "The count is right.");
    he_says(&mut inner, "a", "Should we send a refund?");
    let item = inner.item(inner.entry(&line).unwrap());
    assert_eq!(item.asked.as_deref(), Some("Check the totals."));
    assert!(item.answers);
}

#[test]
fn a_scheduled_run_does_not_inherit_the_previous_conversations_question() {
    let mut inner = Inner::default();
    joins(&mut inner, &agent("a", "/x/shop", None));
    he_says(&mut inner, "a", "Should we send a refund?");
    inner.record(Entry { id: "timer".into(), to_agents: vec!["a".into()], full: "Check the totals.".into(), ..Entry::default() });
    let line = queued(&mut inner, "a", Kind::Report, "The count is right.");
    let item = inner.item(inner.entry(&line).unwrap());
    assert_eq!(item.asked, None);
    assert!(!item.answers);
}

#[test]
fn words_of_his_that_have_not_reached_the_agent_are_not_what_it_answers() {
    let mut inner = Inner::default();
    joins(&mut inner, &agent("a", "/x/shop", None));
    for held in [Held::Queued, Held::There, Held::Cancelled, Held::TurnedAway] {
        let his = he_says(&mut inner, "a", "and the tests?");
        inner.log.iter_mut().find(|e| e.id == his).unwrap().held = Some(held);
        let line = queued(&mut inner, "a", Kind::Report, "Still going.");
        assert!(!inner.answers_him(&line), "{held:?}");
        assert_eq!(inner.item(inner.entry(&line).unwrap()).asked, None, "{held:?}");
        inner.fill(&line, &routine("Still going."));
        assert_eq!(kind_of(&inner, &line), Some(Kind::Fyi), "{held:?}");
    }
    // words to another agent are not this one's to answer
    joins(&mut inner, &agent("b", "/x/backoffice", None));
    he_says(&mut inner, "b", "are you still working?");
    let line = queued(&mut inner, "a", Kind::Report, "Still going.");
    assert!(!inner.answers_him(&line));
}

/// Every way a request for leave stops waiting marks its line at once with how it ended, typed, and sends the
/// line to every radio again (its change count moves on): it offers no answer, is never open, and says how it
/// ended as data, what it asked beside it. Nothing here is ever a yes but his own Allow.
#[test]
fn a_request_that_stops_waiting_is_marked_how_it_ended_on_every_radio() {
    use airband_core::join::ClientKind;
    use airband_core::radio::{LeaveEnded, RequestEnded as How};
    let mut inner = Inner::default();
    joins(&mut inner, &agent("a", "/x/shop", None));
    // asked, then ended by `end`: what every radio is sent of its line
    fn ends(inner: &mut Inner, permit: &str, end: impl FnOnce(&mut Inner)) -> LeaveEnded {
        let line = asks_leave(inner, "a", permit, "run `make`");
        assert!(inner.open_ids().contains(&line) && card(inner, &line).permission, "open while it waits");
        let before = inner.rev();
        end(inner);
        let c = card(inner, &line);
        assert!(c.rev > before, "every radio is sent it again");
        assert!(!c.permission && c.options.is_empty() && !c.multiple, "{c:?}");
        assert!(!inner.open_ids().contains(&line), "it waits on nobody");
        assert!(!inner.permits.get(permit).is_some_and(|p| p.decided.is_none()), "nothing of it is waiting");
        c.ended.expect("how it ended, typed")
    }
    let answered = |allow: bool, on: Option<ClientKind>| move |inner: &mut Inner| inner.close_permit(if allow { "p1" } else { "p2" }, permit::Ended::Answered { allow, reason: String::new(), picked: Vec::new(), on });
    // answered here, by him, on which device
    let allowed = ends(&mut inner, "p1", answered(true, Some(ClientKind::Mac)));
    assert_eq!((allowed.how, allowed.on, allowed.asked.as_str()), (How::Allowed, Some(ClientKind::Mac), "Wants to run `make`."));
    let refused = ends(&mut inner, "p2", answered(false, Some(ClientKind::Phone)));
    assert_eq!((refused.how, refused.on), (How::Refused, Some(ClientKind::Phone)));
    // settled at the computer, in the tool itself; and every way the harness stops waiting
    for (permit, end, how) in [
        ("p3", permit::Ended::SettledThere, How::SettledThere),
        ("p4", permit::Ended::RefusedByTool, How::RefusedByTool),
        ("p5", permit::Ended::AtKeyboard, How::AtKeyboard),
        ("p6", permit::Ended::RanOut, How::RanOut),
        ("p7", permit::Ended::ToolLost, How::ToolLost),
        ("p8", permit::Ended::Replaced, How::Replaced),
        ("p9", permit::Ended::Gone, How::Gone),
    ] {
        let ended = ends(&mut inner, permit, |inner| inner.close_permit(permit, end));
        assert_eq!((ended.how, ended.on), (how, None), "{permit}");
    }
    // the tool's hook timed out (the time it gave ran out), with no word from it: the sweep closes it at once
    let ran_out = ends(&mut inner, "p10", |inner| {
        inner.permits.get_mut("p10").unwrap().until = Some(airband_core::clock::now_secs().saturating_sub(1));
        assert!(inner.close_unwaited());
    });
    assert_eq!(ran_out.how, How::RanOut);
    // its harness stopped asking after it with no word: its tool ended the hook, and asks at its keyboard
    let moved_on = ends(&mut inner, "p11", |inner| {
        inner.permits.get_mut("p11").unwrap().polled = Instant::now().checked_sub(Duration::from_secs(61)).unwrap();
        assert!(inner.close_unwaited());
    });
    assert_eq!(moved_on.how, How::AtKeyboard);
    assert!(!inner.close_unwaited(), "nothing left to close");
    // the tower restarted while it waited
    let restarted = ends(&mut inner, "p12", |inner| {
        inner.permits.clear();
        inner.log.iter_mut().for_each(|e| e.permit = None);
        inner.close_requests_from_before();
    });
    assert_eq!(restarted.how, How::TowerRestarted);
    // the agent ended: last, as it takes the agent away
    let line = asks_leave(&mut inner, "a", "p13", "run `make`");
    let before = inner.rev();
    inner.remove("a");
    let c = card(&inner, &line);
    assert!(c.rev > before && !c.permission && c.options.is_empty() && inner.permits.is_empty());
    assert_eq!(c.ended.map(|e| e.how), Some(How::AgentGone));
    assert_eq!(c.text, "Wants to run `make`. The agent ended.", "and a radio that does not read `ended` has it in words");
}

/// An agent the tower runs, left on a request his phone stopped offering, waits on a prompt no screen shows: it
/// is stuck, not at work, and he is told so once. One he answered goes on as at work; one heard from since went on.
#[test]
fn an_agent_held_here_left_on_a_closed_request_is_stuck_and_he_is_told() {
    let held = |id: &str| Agent { deliver: Some(airband_core::agent::Deliver::Held), ..agent(id, "/x/shop", None) };
    let mut inner = Inner::default();
    joins(&mut inner, &held("a"));
    joins(&mut inner, &held("b"));
    let state = |inner: &Inner, id: &str| {
        let s = inner.find(id).unwrap().clone();
        inner.state_of(&s, &inner.open_ids())
    };
    assert_eq!(state(&inner, "a"), AgentState::Working, "its turn is going");
    asks_leave(&mut inner, "a", "p1", "run `cmd //c exit`");
    inner.close_permit("p1", permit::Ended::Gone);
    assert_eq!(state(&inner, "a"), AgentState::Stalled, "stuck on what nobody can answer");
    let told = inner.last_said("a").unwrap();
    assert!(told.notice && told.kind == Some(Kind::Stalled) && told.full.starts_with("Stuck:"), "{:?}", told.full);
    assert!(inner.stalled().iter().any(|s| s.agent.id == "a"), "a poke is offered");
    joins(&mut inner, &held("form"));
    asks_leave(&mut inner, "form", "p-form", "a form handled by the tower");
    inner.close_permit("p-form", permit::Ended::RanOut);
    assert_ne!(state(&inner, "form"), AgentState::Stalled);
    assert!(inner.find("form").unwrap().at_keyboard.is_none());
    // heard from well after: it went on
    inner.session("a").unwrap().active_at = now_ms() + 120_000;
    assert_ne!(state(&inner, "a"), AgentState::Stalled);
    let recovered = inner.find("a").unwrap();
    assert_ne!(inner.state_at(recovered, &inner.open_ids(), recovered.active_at + 86_400_000), AgentState::Stalled, "later silence does not reopen an old request");
    // answered by him: it goes on, and nothing says it is stuck
    asks_leave(&mut inner, "b", "p2", "run `make`");
    inner.close_permit("p2", permit::Ended::Answered { allow: true, reason: String::new(), picked: Vec::new(), on: None });
    assert_eq!(state(&inner, "b"), AgentState::Working);
}

/// A chat he gave no name is called by the title its tool made for it ("japanese"), not a number, and by the
/// next one its tool makes; once he names it, a title the tool makes never takes his name's place.
#[test]
fn a_chat_he_did_not_name_is_called_by_the_title_its_tool_made() {
    let mut inner = Inner::default();
    let made = |title: Option<&str>| {
        let mut a = agent("a", "/x/shop", None);
        if let Some(t) = title {
            a.meta.insert(airband_core::agent::MADE_TITLE.into(), t.into());
        }
        a
    };
    // no title yet: a number
    assert_eq!(joins(&mut inner, &made(None)).text(), "shop one");
    // its tool titles it, then retitles it
    let _ = joins(&mut inner, &made(Some("japanese")));
    assert_eq!(names(&inner), ["shop japanese"]);
    let _ = joins(&mut inner, &made(Some("kana drills")));
    assert_eq!(names(&inner), ["shop kana drills"]);
    // he names it from his phone: the tool's next title leaves his name as it is
    inner.rename_agent("a", "tutor").unwrap();
    let _ = joins(&mut inner, &made(Some("grammar")));
    assert_eq!(names(&inner), ["shop tutor"]);
    // a new chat that comes with its tool's title is called by it from the start
    let mut b = made(Some("photo sorter"));
    b.id = "b".into();
    assert_eq!(joins(&mut inner, &b).text(), "shop photo sorter");
}

#[test]
fn a_session_taking_over_a_named_agent_is_not_archived_with_the_one_it_replaced() {
    let mut inner = Inner::default();
    joins(&mut inner, &agent("old", "/work", None));
    inner.defined_id.insert("old".into(), "charter-xyz".into());
    assert!(inner.archive_replaced("old"));
    assert!(inner.is_archived(Some("old")));

    joins(&mut inner, &agent("new", "/work", None));
    inner.defined_id.insert("new".into(), "charter-xyz".into());
    inner.restore_put_away("new");
    assert!(!inner.is_archived(Some("new")) && !inner.find("new").unwrap().archived);

    // the old one, in a terminal of his, checks in again: it stays put away, and the new one is left alone
    joins(&mut inner, &agent("old", "/work", None));
    inner.restore_put_away("old");
    assert!(inner.is_archived(Some("old")) && !inner.is_archived(Some("new")));
    inner.restore_put_away("new");
    assert!(!inner.is_archived(Some("new")));

    // put away by him, the agent stays put away in whichever session it runs next
    assert!(inner.archive("new", true));
    joins(&mut inner, &agent("next", "/work", None));
    inner.defined_id.insert("next".into(), "charter-xyz".into());
    inner.restore_put_away("next");
    assert!(inner.is_archived(Some("next")));
}
