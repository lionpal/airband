//! The commands offered when his words go to no one agent: one row a command of a team, with a pile of the agents
//! that have it, and a second step to pick which of them runs it when there are several.
use super::*;
use crate::desk::slash::tests::{arrived, command};
use airband_core::routing::TeamKey;

/// A desk of these computers, each agent's list of commands already here, and the box opened on `/`.
fn listing(computers: Vec<Computer>, lists: &[(&str, &[&str])], agent: Option<&str>) -> Desk {
    let desk = desk_of(State { computers, ..State::default() });
    {
        let mut state = desk.shared.state.lock().unwrap();
        for (id, names) in lists {
            arrived(&mut state, id, names.iter().map(|n| command(n, true)).collect());
        }
    }
    desk.typing("/".into(), agent.map(String::from));
    desk
}

fn shape(rows: &[DeskCommandRow]) -> Vec<(&str, &str, Vec<&str>)> {
    rows.iter().map(|r| (r.name.as_str(), r.team.as_str(), r.agents.iter().map(|a| a.id.as_str()).collect())).collect()
}

#[test]
fn agents_of_one_team_with_the_same_command_make_one_row_with_both_badges_and_teams_apart_make_rows_apart() {
    let desk = listing(vec![station("studio", 1, &[("shop 1", "shop"), ("shop 2", "shop"), ("garden 1", "garden")], Vec::new())], &[("shop 1", &["design", "review"]), ("shop 2", &["design"]), ("garden 1", &["design"])], None);
    let rows = desk.command_rows().unwrap();
    assert_eq!(shape(&rows), [("design", "garden", vec!["garden 1"]), ("design", "shop", vec!["shop 1", "shop 2"]), ("review", "shop", vec!["shop 1"])]);
    let design = &rows[1];
    assert_eq!(design.agents.iter().map(|a| a.badge.as_str()).collect::<Vec<_>>(), ["S1", "S2"], "each agent's own badge in the pile");
    assert_eq!((design.about.as_str(), design.insert.as_str()), ("about design", "/design "), "one about for the row");
    // looking at one team: its rows alone
    let room = rows[1].room.clone();
    desk.look(Some(room), None);
    desk.typing("/".into(), None);
    assert_eq!(shape(&desk.command_rows().unwrap()), [("design", "shop", vec!["shop 1", "shop 2"]), ("review", "shop", vec!["shop 1"])]);
}

#[test]
fn a_row_of_one_agent_fills_the_box_for_it_at_once() {
    let desk = listing(vec![station("studio", 1, &[("shop 1", "shop"), ("shop 2", "shop")], Vec::new())], &[("shop 1", &["design", "review"]), ("shop 2", &["design"])], None);
    let review = desk.command_rows().unwrap().into_iter().find(|r| r.name == "review").unwrap();
    assert!(desk.command_agents(review.clone()).is_empty(), "nothing to ask");
    assert_eq!(desk.pick_command(review, None), "/review ");
    assert_eq!(desk.view().focus.agent.as_deref(), Some("shop 1"), "his words go to it now");
}

#[test]
fn a_row_of_several_agents_asks_which_and_the_pick_goes_to_that_one() {
    let desk = listing(vec![station("studio", 1, &[("shop 1", "shop"), ("shop 2", "shop")], Vec::new())], &[("shop 1", &["design"]), ("shop 2", &["design"])], None);
    let design = desk.command_rows().unwrap().remove(0);
    assert_eq!(design.which, "Which agent runs /design?");
    let asked = desk.command_agents(design.clone());
    assert_eq!(asked.iter().map(|a| (a.agent.id.as_str(), a.computer.as_deref())).collect::<Vec<_>>(), [("shop 1", None), ("shop 2", None)], "one computer: not named");
    assert_eq!(desk.pick_command(design, Some("shop 2".into())), "/design ");
    let view = desk.view();
    assert_eq!(view.focus.agent.as_deref(), Some("shop 2"));
    assert_eq!(view.focus.room.as_deref(), Some(view.rooms[0].id.as_str()));
}

#[test]
fn the_agents_to_pick_from_are_named_with_their_computer_only_when_they_are_on_different_ones() {
    let mut computers = vec![station("mini", 1, &[("shop 1", "shop"), ("shop 2", "shop")], Vec::new()), station("laptop", 2, &[("shop 3", "shop")], Vec::new())];
    for c in &mut computers {
        c.agents.iter_mut().for_each(|a| a.team_key = Some(TeamKey::Named("shop".into())));
        c.settle_rooms();
    }
    let desk = listing(computers, &[("shop 1", &["design", "review"]), ("shop 2", &["review"]), ("shop 3", &["design"])], None);
    let rows = desk.command_rows().unwrap();
    assert_eq!(shape(&rows), [("design", "shop", vec!["shop 1", "shop 3"]), ("review", "shop", vec!["shop 1", "shop 2"])], "one team across both computers");
    let apart = desk.command_agents(rows[0].clone());
    assert_eq!(apart.iter().map(|a| a.computer.as_deref()).collect::<Vec<_>>(), [Some("mini"), Some("laptop")]);
    let together = desk.command_agents(rows[1].clone());
    assert!(together.iter().all(|a| a.computer.is_none()), "both on one computer, though he has two");
}

#[test]
fn inside_one_agents_chat_the_list_is_its_own_with_no_rows() {
    let desk = listing(vec![station("studio", 1, &[("shop 1", "shop"), ("shop 2", "shop")], Vec::new())], &[("shop 1", &["design"]), ("shop 2", &["design"])], Some("shop 1"));
    assert!(desk.command_rows().is_none());
    let list = desk.view().commands.unwrap();
    assert_eq!(list.items.iter().map(|c| (c.name.as_str(), c.agent.is_none())).collect::<Vec<_>>(), [("design", true)]);
}
