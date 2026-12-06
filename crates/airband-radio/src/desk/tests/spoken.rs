//! Words the Mac's screens put together that Windows needs too ([`super::super::spoken`]).
use super::*;
use crate::accounts::{AccountEntry, AccountLimit, AccountRow, AccountWho, StationAccounts};

fn who(name: &str, team: Option<&str>, computer: Option<&str>) -> ChatWho {
    ChatWho { agent: Some(name.into()), name: name.into(), team: team.map(Into::into), badge: "A1".into(), colour: Some(0), computer: computer.map(Into::into) }
}

#[test]
fn a_header_is_read_out_by_name_team_and_computer() {
    assert_eq!(who_spoken(who("airband 1", Some("airband"), Some("mini")), Some("Mac mini".into())), "airband 1 in airband on Mac mini");
    assert_eq!(who_spoken(who("shop", None, None), None), "shop", "a team not known, and one computer: the name alone");
    let line = head_spoken(who("airband 1", Some("airband"), None), None, Some(who("site 2", Some("site"), None)), None);
    assert_eq!(line, "airband 1 in airband to site 2 in site", "between agents: the writer to the one it wrote to");
}

#[test]
fn who_his_words_go_to_names_them_and_says_a_tap_lets_go_of_a_pick() {
    let picked = send_to_words(DeskSendTo { badge: Some("S2".into()), colour: Some(1), name: "shop two".into(), undo: Some("tap to deselect".into()) });
    assert_eq!(picked.lead, "to");
    assert_eq!(picked.button, "Send to shop two");
    assert_eq!(picked.spoken, "to shop two, tap to deselect");
    let looking = send_to_words(DeskSendTo { badge: None, colour: Some(1), name: "shop".into(), undo: None });
    assert_eq!(looking.spoken, "to shop", "nothing to undo while he only looks at a team");
    assert_eq!(keyboard_label(), "Type");
}

fn row(label: &str, live: bool, used: f64) -> AccountRow {
    let entry = AccountEntry { id: label.into(), harness: "claude".into(), label: label.into(), who: AccountWho::Known, live, limits: vec![AccountLimit { name: "session".into(), used: 0.2, resets_at: None }, AccountLimit { name: "week".into(), used, resets_at: Some(1) }], problem: None, limits_from: None };
    AccountRow { station: "mini".into(), computer_name: String::new(), shown: label.into(), entry }
}

#[test]
fn a_switch_is_asked_first_and_warns_of_an_allowance_used_up() {
    let ask = account_switch("Mac mini".into(), "Claude Code".into(), row("work@example.com", false, 0.4));
    assert_eq!(ask.question, "Switch Mac mini\u{2019}s Claude Code to work@example.com?");
    assert_eq!(ask.used_up, None);
    assert_eq!((ask.switch.as_str(), ask.cancel.as_str()), ("Switch", "Cancel"));
    let spent = account_switch("Mac mini".into(), "Claude Code".into(), row("home@example.com", false, 1.0));
    let limit = spent.used_up.expect("its week is used up");
    assert_eq!(limit.name, "week");
    assert_eq!(account_used_up(limit.clone(), Some("Mon 3:40 PM".into())), "Its week is used up until Mon 3:40 PM.");
    assert_eq!(account_used_up(limit, None), "Its week is used up.");
}

#[test]
fn the_account_in_use_comes_first_in_its_tool() {
    let entry = |label: &str, live| row(label, live, 0.1).entry;
    let accounts = vec![StationAccounts { station: "mini".into(), name: "Mac mini".into(), accounts: vec![entry("a", false), entry("b", true), entry("c", false)], note: None, checked_at: 0 }];
    let shown = accounts_shown(accounts);
    let rows: Vec<&str> = shown[0].tools[0].rows.iter().map(|r| r.shown.as_str()).collect();
    assert_eq!(rows, ["b", "a", "c"], "the one in use, then the rest in their order");
}
