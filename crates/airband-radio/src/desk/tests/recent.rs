//! One agent's newest lines, read without looking at it ([`Desk::recent`]).
use super::*;

#[test]
fn an_agents_newest_lines_are_its_own_and_his_to_it_and_leave_what_he_looks_at_alone() {
    let mut state = two();
    let mut his = msg("h1", 4, "you", "shop", false);
    his.agent = None;
    his.to_agents = vec!["shop two".into()];
    let mut chatter = msg("f1", 5, "shop two", "shop", false);
    chatter.fyi = true;
    let shop = &mut state.computers[0];
    shop.messages.extend([his, chatter, msg("r1", 6, "shop two", "shop", false)]);
    shop.settle_rooms();
    let desk = desk_of(state);
    desk.look(None, Some("ff one".into()));

    let lines = desk.recent("shop two".into(), 10);
    let ids: Vec<&str> = lines.iter().map(|m| m.id.as_str()).collect();
    assert_eq!(ids, ["q1", "h1", "r1"], "its lines and his to it, oldest first, without the chatter or another's");
    assert!(lines[0].open && !lines[2].open, "its question still waiting on him is open");
    assert_eq!(desk.recent("shop two".into(), 2).iter().map(|m| m.id.as_str()).collect::<Vec<_>>(), ["h1", "r1"], "only the newest");
    assert!(desk.recent("nobody".into(), 10).is_empty());
    assert_eq!(desk.view().focus.agent.as_deref(), Some("ff one"), "what he looks at is left as it was");
}
