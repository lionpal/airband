//! The agents a computer has not started since it restarted: shown for that computer alone, the one that worked
//! latest first, with the ones that were at work ticked, and a card he closed stays closed.
use super::*;

#[test]
fn the_agents_a_computer_has_not_started_are_listed_for_him_to_choose_from() {
    let mut state = two();
    const HOUR: u64 = 3_600_000;
    for (callsign, at, working) in [("shop two", 2 * HOUR, false), ("backoffice login fix", 5 * HOUR, true)] {
        let a = state.computers[0].agents.iter_mut().find(|a| a.callsign == callsign).unwrap();
        (a.unstarted, a.active_at, a.was_working) = (true, Some(at), working);
    }
    let desk = desk_of(state);
    let shown = desk.view().unstarted;
    assert_eq!(shown.len(), 1, "only the computer that has some: {shown:?}");
    let mini = &shown[0];
    assert!(mini.card && mini.title == "mini restarted" && mini.line == "2 chats are not running. 1 was working.", "{mini:?}");
    // the one that worked latest first, and it was at work when its computer restarted
    assert_eq!(mini.agents.iter().map(|a| (a.name.as_str(), a.team.as_str(), a.working, a.active)).collect::<Vec<_>>(), [("login fix", "backoffice", true, true), ("two", "shop", false, false)]);
    // one that worked within two hours of the latest is taken as in use, though it was between turns
    desk.shared.state.lock().unwrap().computers[0].agents.iter_mut().find(|a| a.callsign == "shop two").unwrap().active_at = Some(4 * HOUR);
    assert!(desk.view().unstarted[0].agents.iter().all(|a| a.active));
    // closed, the card goes and the list stays for the row in his agents
    desk.close_unstarted(mini.computer.clone());
    let closed = desk.view().unstarted;
    assert!(!closed[0].card && closed[0].agents.len() == 2);
    // once they are all started nothing is shown, and the card is open again the next time
    for a in &mut desk.shared.state.lock().unwrap().computers[0].agents {
        a.unstarted = false;
    }
    assert!(desk.view().unstarted.is_empty());
    desk.shared.state.lock().unwrap().computers[0].agents[0].unstarted = true;
    assert!(desk.view().unstarted[0].card);
}
