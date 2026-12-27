//! Pinned agents: the few he works with, one tap away at the top of the view of everyone, kept on the phone.
use super::*;
use crate::desk::agent_menu::DeskMenuItem;

/// Two computers' agents ([`two`]), with his pins kept in `dir`.
fn pinning(dir: &std::path::Path) -> Desk {
    desk_of(State { pins: crate::desk::pins::KeptPins::open(dir.to_str().unwrap()), ..two() })
}
fn pinned(view: &DeskView) -> Vec<&str> {
    view.pinned.iter().map(|p| p.agent.as_str()).collect()
}
fn member<'a>(view: &'a DeskView, id: &str) -> &'a DeskMember {
    view.rooms.iter().flat_map(|r| r.members.iter()).find(|m| m.id == id).unwrap()
}

#[test]
fn pinned_agents_are_at_the_top_of_everyone_in_the_order_he_pinned_them_with_badge_colour_and_state() {
    let dir = temp_dir("pins-order");
    let desk = pinning(&dir);
    desk.shared.state.lock().unwrap().computers[1].agents[0].state = AgentState::Asking;
    assert!(looked(&desk, None, None).pinned.is_empty());
    desk.pin("ff one".into());
    desk.pin("shop two".into());
    // pinned again: it keeps its place
    desk.pin("ff one".into());
    let view = looked(&desk, None, None);
    assert_eq!(pinned(&view), ["ff one", "shop two"]);
    let ff = &view.pinned[0];
    let team = view.rooms.iter().find(|r| r.members.iter().any(|m| m.id == "ff one")).unwrap();
    assert_eq!((ff.callsign.as_str(), ff.badge.as_str(), ff.colour, ff.state), ("ff one", member(&view, "ff one").badge.as_str(), team.colour, AgentState::Asking));
    assert_eq!(view.pinned[1].state, AgentState::Working);
    assert!(member(&view, "ff one").pinned && member(&view, "shop two").pinned && !member(&view, "backoffice login fix").pinned);
    desk.unpin("ff one".into());
    let view = looked(&desk, None, None);
    assert_eq!(pinned(&view), ["shop two"]);
    assert!(!member(&view, "ff one").pinned);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn pinned_agents_are_shown_only_on_the_view_of_everyone() {
    let dir = temp_dir("pins-home");
    let desk = pinning(&dir);
    desk.pin("shop two".into());
    let shop = room(&desk.shared.state.lock().unwrap(), "shop");
    let in_chat = looked(&desk, None, Some("ff one".into()));
    assert!(in_chat.pinned.is_empty(), "shown in an agent's chat");
    // the list of his agents still says which are pinned
    assert!(member(&in_chat, "shop two").pinned);
    assert!(looked(&desk, Some(shop), None).pinned.is_empty(), "shown inside a team");
    assert_eq!(pinned(&looked(&desk, None, None)), ["shop two"]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn pins_are_kept_on_the_phone_across_launches() {
    let dir = temp_dir("pins-kept");
    let desk = pinning(&dir);
    desk.pin("backoffice login fix".into());
    desk.pin("ff one".into());
    drop(desk);
    let kept: serde_json::Value = serde_json::from_slice(&std::fs::read(dir.join("pins.json")).unwrap()).unwrap();
    let again = pinning(&dir);
    let view = looked(&again, None, None);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(pinned(&view), ["backoffice login fix", "ff one"]);
    assert_eq!(kept["schema"].as_str(), Some("airband.kept.pins/1"), "{kept}");
}

#[test]
fn a_pinned_agent_that_is_archived_or_gone_leaves_the_top_and_its_pin_goes_once_every_computer_says_it_has_ended() {
    let dir = temp_dir("pins-gone");
    let desk = pinning(&dir);
    desk.pin("shop two".into());
    desk.pin("ff one".into());
    desk.pin("backoffice login fix".into());
    {
        let mut state = desk.shared.state.lock().unwrap();
        state.computers[0].agents.iter_mut().find(|a| a.id == "shop two").unwrap().archived = true;
        state.computers[1].agents.clear();
    }
    assert_eq!(pinned(&looked(&desk, None, None)), ["backoffice login fix"]);
    // brought back: its pin is there again
    desk.shared.state.lock().unwrap().computers[0].agents.iter_mut().find(|a| a.id == "shop two").unwrap().archived = false;
    assert_eq!(pinned(&looked(&desk, None, None)), ["shop two", "backoffice login fix"]);
    // a computer that has not answered may still have it: the pin stays
    desk.unpin("backoffice login fix".into());
    assert!(desk.shared.state.lock().unwrap().pins.has("ff one"));
    // every computer has answered, and none has it: it is let go at the next change
    desk.shared.state.lock().unwrap().computers.iter_mut().for_each(|c| c.answered_at = Some(std::time::Instant::now()));
    desk.pin("backoffice login fix".into());
    let state = desk.shared.state.lock().unwrap();
    assert_eq!(state.pins.all(), ["shop two", "backoffice login fix"]);
    drop(state);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_agents_own_menu_pins_it_and_unpins_one_he_pinned() {
    let dir = temp_dir("pins-menu");
    let desk = pinning(&dir);
    let items = |desk: &Desk| looked(desk, None, Some("shop two".into())).agent_menu.unwrap().items;
    let pins = |items: Vec<DeskMenuItem>| items.into_iter().filter(|i| matches!(i, DeskMenuItem::Pin | DeskMenuItem::Unpin)).collect::<Vec<_>>();
    assert_eq!(pins(items(&desk)), [DeskMenuItem::Pin]);
    desk.pin("shop two".into());
    assert_eq!(pins(items(&desk)), [DeskMenuItem::Unpin]);
    desk.unpin("shop two".into());
    assert_eq!(pins(items(&desk)), [DeskMenuItem::Pin]);
    desk.shared.state.lock().unwrap().computers[0].agents.iter_mut().find(|a| a.id == "shop two").unwrap().archived = true;
    assert_eq!(items(&desk), [DeskMenuItem::Unarchive, DeskMenuItem::Remove]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn pins_can_be_reordered_and_their_order_is_kept_across_launches() {
    let dir = temp_dir("pins-reorder");
    let desk = pinning(&dir);
    desk.pin("shop two".into());
    desk.pin("ff one".into());
    desk.pin("backoffice login fix".into());
    assert_eq!(pinned(&looked(&desk, None, None)), ["shop two", "ff one", "backoffice login fix"]);

    // Move first to last.
    desk.move_pin("shop two".into(), "backoffice login fix".into());
    assert_eq!(pinned(&looked(&desk, None, None)), ["ff one", "backoffice login fix", "shop two"]);

    // Move last back to first.
    desk.move_pin("shop two".into(), "ff one".into());
    assert_eq!(pinned(&looked(&desk, None, None)), ["shop two", "ff one", "backoffice login fix"]);

    // Move middle to first and verify persistence.
    desk.move_pin("ff one".into(), "shop two".into());
    assert_eq!(pinned(&looked(&desk, None, None)), ["ff one", "shop two", "backoffice login fix"]);
    drop(desk);

    let again = pinning(&dir);
    assert_eq!(pinned(&looked(&again, None, None)), ["ff one", "shop two", "backoffice login fix"]);
    let _ = std::fs::remove_dir_all(&dir);
}
