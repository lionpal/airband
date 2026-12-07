//! The way to his accounts on a line whose failure is the account's ([`super::super::account_fix`]).
use super::*;
use airband_core::failure::AccountProblem;

#[test]
fn every_account_problem_offers_to_switch_account_and_says_why() {
    for problem in [AccountProblem::UsageLimit, AccountProblem::SignIn, AccountProblem::Billing, AccountProblem::Other] {
        let fix = account_fix(problem);
        assert_eq!(fix.label, "Switch account", "{problem:?}");
        assert!(fix.help.ends_with("Opens the accounts on that computer, to move its agents to another."), "{problem:?}");
    }
    assert!(account_fix(AccountProblem::UsageLimit).help.starts_with("Its account has used all it may for now."));
}

#[test]
fn a_failed_turn_that_is_the_accounts_reaches_the_chat_marked() {
    let line: airband_core::radio::Message = serde_json::from_value(serde_json::json!({ "seq": 1, "id": "m1", "at": 1, "from": "shop one", "group": "shop", "kind": "needs-you", "text": "Its turn failed, and it has stopped. It hit its usage limit. It resets at 3pm.", "note": "turn-failed", "account": "usage-limit" })).unwrap();
    let chat = crate::chat::chat(line.clone());
    assert_eq!((chat.account, chat.needs_you), (Some(AccountProblem::UsageLimit), true));
    // one from a tower before it has none
    let older: airband_core::radio::Message = serde_json::from_value(serde_json::json!({ "seq": 1, "id": "m1", "at": 1, "from": "shop one", "group": "shop", "text": "x" })).unwrap();
    assert_eq!(crate::chat::chat(older).account, None);
}
