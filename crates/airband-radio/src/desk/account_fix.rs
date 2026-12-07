//! What a line telling him of a failure that is his account's offers ([`crate::ChatMessage::account`]): his
//! accounts on the computer it came from, a tap away, since switching to another account is what fixes it. The
//! words are here so every app says the same.
use airband_core::failure::AccountProblem;

/// The way to his accounts on a line whose failure is the account's.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct AccountFix {
    /// The link's own words.
    pub label: String,
    /// What it does, for a tooltip and a screen reader.
    pub help: String,
}

/// The way to his accounts on a line whose failure is the account's, for that kind of failure.
#[uniffi::export]
pub fn account_fix(problem: AccountProblem) -> AccountFix {
    let why = match problem {
        AccountProblem::UsageLimit => "Its account has used all it may for now.",
        AccountProblem::SignIn => "Its account needs signing in again, which is done at that computer.",
        AccountProblem::Billing | AccountProblem::Other => "Its account cannot be used now.",
    };
    AccountFix { label: "Switch account".into(), help: format!("{why} Opens the accounts on that computer, to move its agents to another.") }
}
