//! What a desktop app draws that a phone does not ([`super::super::desktop`]).
use super::*;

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
fn every_team_colour_a_desk_hands_out_is_in_the_shared_list() {
    let c = colours();
    assert_eq!(c.teams.len(), 6);
    let parts = |x: Rgb| [x.red, x.green, x.blue];
    assert!(c.teams.iter().chain([&c.no_team, &c.working, &c.waiting, &c.ground, &c.ink]).flat_map(|x| parts(*x)).all(|p| (0.0..=1.0).contains(&p)));
    assert!(desk_words().how_to_pair_after.contains("paste"));
    assert_eq!((waiting_words(0).as_str(), waiting_words(2).as_str()), ("", "2 waiting on you"));
}
