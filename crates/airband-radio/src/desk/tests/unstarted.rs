//! The agents a computer has not started since it restarted: shown for that computer alone, the one that worked
//! latest first, with the ones that were at work ticked, and the ones he closed the card on are put away.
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
    // closed, they are put away: neither the card nor the row in his agents shows them again
    let kept = desk.close_unstarted(mini.computer.clone());
    assert_eq!(kept.len(), 2);
    assert!(desk.view().unstarted.is_empty());
    // one that has worked since, and is cut short by another restart, is shown again; the other stays put away
    {
        let mut state = desk.shared.state.lock().unwrap();
        let again = state.computers[0].agents.iter_mut().find(|a| a.callsign == "shop two").unwrap();
        again.active_at = Some(9 * HOUR);
    }
    let shown = desk.view().unstarted;
    assert_eq!(shown[0].agents.iter().map(|a| a.name.as_str()).collect::<Vec<_>>(), ["two"]);
    // what he put away is kept by the app and given back when it opens again
    desk.shared.state.lock().unwrap().unstarted_closed.clear();
    assert_eq!(desk.view().unstarted[0].agents.len(), 2);
    desk.restore_unstarted_closed(kept);
    assert_eq!(desk.view().unstarted[0].agents.len(), 1);
}
