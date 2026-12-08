//! Words he says in a team's room, with no agent picked and nobody tagged: whichever way they are sent, the
//! computer they go to is told the team (`scope`), so its tower chooses only among that team's agents, and is
//! told of the agents his other computers have in that room alone. His line shows in the room as it goes.
use super::*;
use airband_core::routing::TeamKey;

/// The airband team on two computers (with a different id on each), one more team on each, and a third computer
/// with neither: `main` is his main one.
fn spanning(main: usize) -> Desk {
    let mut computers = vec![
        station("mini", 1, &[("airband one", "/mini/airband"), ("shop two", "shop")], vec![msg("q1", 1, "airband one", "/mini/airband", false)]),
        station("macbook", 2, &[("airband two", "/mac/airband"), ("ff one", "ff")], vec![msg("q2", 2, "airband two", "/mac/airband", false), msg("q3", 3, "ff one", "ff", false)]),
        station("pc", 3, &[("garden one", "garden")], Vec::new()),
    ];
    for c in &mut computers {
        for a in c.agents.iter_mut().filter(|a| a.team.ends_with("/airband")) {
            a.team_key = Some(TeamKey::Named("airband".into()));
        }
        c.settle_rooms();
    }
    let desk = desk_of(State { computers, ..State::default() });
    {
        let mut state = desk.shared.state.lock().unwrap();
        state.read.marks.main = Some(state.computers[main].id());
    }
    desk
}
fn airband(desk: &Desk) -> String {
    room(&desk.shared.state.lock().unwrap(), "/mini/airband")
}
/// Everything waiting to go, by the computer it waits on.
fn going(desk: &Desk) -> Vec<(String, Outgoing)> {
    let state = desk.shared.state.lock().unwrap();
    state.computers.iter().flat_map(|c| c.radio.unsent().into_iter().map(|o| (c.name.clone(), o))).collect()
}
fn only(desk: &Desk) -> (String, Outgoing) {
    let mut all = going(desk);
    assert_eq!(all.len(), 1, "{:?}", all.iter().map(|(c, _)| c).collect::<Vec<_>>());
    all.remove(0)
}

#[test]
fn words_said_in_a_room_on_two_computers_go_with_its_team_whichever_is_his_main_computer() {
    // his main computer has the room: its team there, and the other computer's agents in the room alone
    let desk = spanning(0);
    let room = airband(&desk);
    assert_eq!(desk.send("ship it".into(), None, Some(room.clone()), None), None);
    let (at, o) = only(&desk);
    assert_eq!((at.as_str(), o.scope.as_deref()), ("mini", Some("/mini/airband")));
    assert_eq!(o.others.iter().map(|x| x.id.as_str()).collect::<Vec<_>>(), ["airband two"], "agents outside the room were offered");
    assert_eq!(o.utterance().scope.map(|t| t.to_string()).as_deref(), Some("/mini/airband"));
    // his main computer has no agent in the room: once it went there with no team, and its tower chose among
    // all of its agents. It goes to a computer that has the room, with the team's id there
    let desk = spanning(2);
    assert_eq!(desk.send("ship it".into(), None, Some(room.clone()), None), None);
    let (at, o) = only(&desk);
    assert_eq!((at.as_str(), o.scope.as_deref()), ("mini", Some("/mini/airband")));
    assert_eq!(o.others.iter().map(|x| x.id.as_str()).collect::<Vec<_>>(), ["airband two"]);
}

#[test]
fn every_way_words_are_sent_in_a_room_takes_its_team() {
    let desk = spanning(0);
    let room = airband(&desk);
    let shop = room_of_team(&desk, "shop");
    // a quick message
    desk.quick("Go on".into(), "go on".into(), None, Some(room.clone()), None);
    // words said aloud, by the room they were aimed at
    let _ = super::super::send::deliver(&desk.shared, "ship it".into(), None, None, Some(room.clone()), None, None, None, None);
    // the room as a notification named it before its team was keyed: the room it is in now
    let old = desk.shared.state.lock().unwrap().computers[0].own_room("/mini/airband");
    assert_eq!(desk.send("and the docs".into(), None, Some(old), None), None);
    // a message he picked to answer: the team goes too, for when its agent has gone
    assert_eq!(desk.send("yes".into(), Some("q1".into()), Some(room.clone()), None), None);
    // a room only one computer has
    assert_eq!(desk.send("tidy".into(), None, Some(shop), None), None);
    let scopes: Vec<(String, Option<String>)> = going(&desk).into_iter().map(|(at, o)| (at, o.scope)).collect();
    assert_eq!(scopes.len(), 5, "{scopes:?}");
    assert_eq!(scopes.iter().filter(|(_, s)| s.as_deref() == Some("/mini/airband")).count(), 4, "{scopes:?}");
    assert!(scopes.contains(&("mini".into(), Some("shop".into()))), "{scopes:?}");
    // a tag leaves the room, and an agent he is looking at is who it is for: neither goes with the team
    let desk = spanning(0);
    assert_eq!(desk.send("@ff1 stop".into(), None, Some(room.clone()), None), None);
    assert_eq!(desk.send("stop".into(), None, Some(room), Some("airband one".into())), None);
    assert!(going(&desk).iter().all(|(_, o)| o.scope.is_none()), "{:?}", going(&desk).iter().map(|(_, o)| o.scope.clone()).collect::<Vec<_>>());
}

fn room_of_team(desk: &Desk, team: &str) -> String {
    room(&desk.shared.state.lock().unwrap(), team)
}

#[test]
fn what_he_began_after_goes_with_words_in_a_room_only_when_it_is_that_rooms() {
    let desk = spanning(0);
    let room = airband(&desk);
    let outside = Some(crate::LastToHim { message: "q3".into(), agent: "ff one".into() });
    let _ = super::super::send::deliver(&desk.shared, "ship it".into(), None, None, Some(room.clone()), None, None, None, outside);
    let inside = Some(crate::LastToHim { message: "q2".into(), agent: "airband two".into() });
    let _ = super::super::send::deliver(&desk.shared, "and docs".into(), None, None, Some(room), None, None, None, inside.clone());
    let began: Vec<Option<crate::LastToHim>> = going(&desk).into_iter().map(|(_, o)| o.began_after).collect();
    assert_eq!(began, [None, inside]);
}

#[test]
fn his_words_show_in_the_room_he_said_them_in_as_they_go() {
    let desk = spanning(0);
    let room = airband(&desk);
    desk.look(Some(room.clone()), None);
    assert_eq!(desk.send("ship it".into(), None, Some(room), None), None);
    let (_, o) = only(&desk);
    let view = desk.view();
    let line = view.feed.iter().find(|m| m.id == o.id).expect("his line is not in the room he said it in");
    assert!(line.his && line.sending && line.to_agents.is_empty());
    // and not in another room
    desk.look(Some(room_of_team(&desk, "shop")), None);
    assert!(desk.view().feed.iter().all(|m| m.id != o.id));
}

#[test]
fn words_said_in_a_room_that_reached_nobody_are_offered_to_that_rooms_agents_alone() {
    let desk = spanning(0);
    let room = airband(&desk);
    let (radio, at) = {
        let state = desk.shared.state.lock().unwrap();
        (state.computers[0].radio.clone(), state.computers[0].id())
    };
    let host = ComputerHost { shared: desk.shared.clone(), station: at };
    let unplaced = Outgoing { undelivered: Some(crate::NotDelivered::WhoFor { guesses: vec!["airband one".into()], question: None, all: false }), sent_from: crate::SentFrom { room: Some(room), agent: None }, ..Outgoing::of("ship it".into()) };
    radio.store.change(|s| s.outbox.push(unplaced.clone()));
    host.unplaced(unplaced, None, vec!["airband one".into()]);
    let choices: Vec<String> = desk.view().asking.expect("he is asked").choices.into_iter().map(|c| c.id).collect();
    assert_eq!(choices, ["airband one", "airband two"]);
}

/// A new agent started in a folder whose team is keyed to a project: the room the computer's new-team call
/// gives back (this computer and its team) is the project's room the list shows it in, so the New agent card
/// finds it there and closes.
#[test]
fn a_team_made_where_one_is_keyed_is_the_room_the_list_shows() {
    let mut pc = station("pc", 3, &[("lionpal one", "C:\\Users\\him\\Companies\\lionpal\\lionpal")], Vec::new());
    pc.agents.iter_mut().for_each(|a| a.team_key = Some(TeamKey::Named("lionpal".into())));
    pc.settle_rooms();
    let listed = pc.agents[0].room.clone();
    let given = crate::desk::ids::room_id(&pc.id(), "C:\\Users\\him\\Companies\\lionpal\\lionpal");
    assert_ne!(given, listed, "the test needs the two to differ");
    assert_eq!(State::room_now_in(&[pc], &given), Some(listed));
}
