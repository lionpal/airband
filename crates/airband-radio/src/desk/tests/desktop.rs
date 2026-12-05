//! What a desktop app draws that a phone does not ([`super::super::desktop`]).
use super::*;
use std::sync::atomic::{AtomicBool, Ordering};

#[test]
fn the_grid_has_each_team_with_agents_at_work_or_waiting_and_only_those() {
    let mut state = two();
    // the login fix has finished: it is off the grid, and its team with it
    state.computers[0].agents.iter_mut().filter(|a| a.team == "backoffice").for_each(|a| a.state = AgentState::Idle);
    state.computers[1].agents[0].state = AgentState::Asking;
    let desk = desk_of(state);
    let teams = grid(desk.view().rooms);
    let shown: Vec<(&str, Vec<&str>)> = teams.iter().map(|t| (t.room.name.as_str(), t.agents.iter().map(|a| a.callsign.as_str()).collect())).collect();
    assert_eq!(shown, [("ff", vec!["ff one"]), ("shop", vec!["shop two"])], "teams in the view's order, each with its agents working or asking");
    assert_eq!(teams[0].room.members.len(), 1, "the team itself is the view's");

    let mut idle = two();
    idle.computers.iter_mut().flat_map(|c| c.agents.iter_mut()).for_each(|a| a.state = AgentState::Stalled);
    assert!(grid(desk_of(idle).view().rooms).is_empty(), "nobody at work: an empty grid, which says so");
}

#[test]
fn a_desktop_tells_him_of_a_question_once_when_it_is_new_and_he_is_not_looking() {
    let host = Arc::new(Watching(AtomicBool::new(false)));
    let desk = Desk { shared: Arc::new(Shared::new(two(), host.clone(), crate::choices::Chooser::open("", HostDevice::default()), Arc::default(), crate::keys::pretend, None)), data_dir: String::new() };
    assert!(desk.notices(desk.view().rooms).is_empty(), "what was waiting when the app opened is not told of");

    let ask = |desk: &Desk, id: &str, seq: u64| {
        let mut state = desk.shared.state.lock().unwrap();
        let shop = &mut state.computers[0];
        shop.messages.push(msg(id, seq, "backoffice login fix", "backoffice", true));
        shop.open.insert(id.into());
        state.changed();
    };
    ask(&desk, "q3", 7);
    let told = desk.notices(desk.view().rooms);
    assert_eq!(told.len(), 1, "{told:?}");
    assert_eq!((told[0].question.as_str(), told[0].agent.as_str(), told[0].title.as_str(), told[0].body.as_str()), ("q3", "backoffice login fix", "backoffice login fix needs you", "q3"));
    assert!(!told[0].room.is_empty(), "a click opens its team");
    assert!(desk.notices(desk.view().rooms).is_empty(), "told once");

    // while he is looking at the app it is on his screen: nothing, and it counts as told
    host.0.store(true, Ordering::SeqCst);
    ask(&desk, "q4", 8);
    assert!(desk.notices(desk.view().rooms).is_empty());
    host.0.store(false, Ordering::SeqCst);
    assert!(desk.notices(desk.view().rooms).is_empty(), "what he saw is not told of later");
}

#[test]
fn every_team_colour_a_desk_hands_out_is_in_the_shared_list() {
    let c = colours();
    assert_eq!(c.teams.len(), 6);
    let parts = |x: Rgb| [x.red, x.green, x.blue];
    assert!(c.teams.iter().chain([&c.no_team, &c.working, &c.waiting, &c.ground, &c.ink]).flat_map(|x| parts(*x)).all(|p| (0.0..=1.0).contains(&p)));
    assert!(desk_words().how_to_pair_after.contains("paste"));
    assert_eq!((waiting_words(0).as_str(), waiting_words(2).as_str()), ("", "2 waiting on you"));
}
