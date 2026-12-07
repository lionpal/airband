//! Words the Mac's screens put together themselves and Windows needs as well: who a line's header names, as a
//! screen reader says it; who his typed words go to, on the send button and the bubble over the box; and the
//! question before he switches a computer's account. Made once here, so every host says them the same.
use super::*;
use crate::accounts::{AccountLimit, AccountRow, ComputerAccounts, StationAccounts};

/// One agent of a line's header, as it is read out: "airband 1 in airband on Mac mini". `computer` is the name
/// of [`ChatWho::computer`], when the header shows its picture.
#[uniffi::export]
pub fn who_spoken(who: ChatWho, computer: Option<String>) -> String {
    let team = who.team.map(|t| format!(" in {t}")).unwrap_or_default();
    let on = computer.filter(|c| !c.is_empty()).map(|c| format!(" on {c}")).unwrap_or_default();
    format!("{}{team}{on}", who.name)
}

/// A line's whole header, as it is read out: its writer, and for a line between agents "to" the one it was
/// written to.
#[uniffi::export]
pub fn head_spoken(writer: ChatWho, writer_computer: Option<String>, reader: Option<ChatWho>, reader_computer: Option<String>) -> String {
    let first = who_spoken(writer, writer_computer);
    match reader {
        Some(reader) => format!("{first} to {}", who_spoken(reader, reader_computer)),
        None => first,
    }
}

/// The words around who his typed words go to ([`DeskComposer::send_to`]).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct SendToWords {
    /// Before the badge and the name in the bubble over the box: "to".
    pub lead: String,
    /// The send button, as a screen reader names it: "Send to shop two".
    pub button: String,
    /// The bubble, as a screen reader reads it: "to shop two, tap to deselect".
    pub spoken: String,
}

#[uniffi::export]
pub fn send_to_words(to: DeskSendTo) -> SendToWords {
    let spoken = std::iter::once(format!("to {}", to.name)).chain(to.undo.clone()).collect::<Vec<_>>().join(", ");
    SendToWords { lead: "to".into(), button: format!("Send to {}", to.name), spoken }
}

/// The question before he switches a computer's coding tool to another account: a switch moves every session
/// running there at once.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct AccountSwitch {
    /// "Switch Mac mini's Claude Code to work@example.com?"
    pub question: String,
    /// The first of the account's allowances with nothing left: said under the question
    /// ([`account_used_up`]), and the switch is drawn as one that does harm. Nothing when it has some of each.
    pub used_up: Option<AccountLimit>,
    pub switch: String,
    pub cancel: String,
}

/// What a tap on an account not in use asks: `computer` and `tool` by the names he sees.
#[uniffi::export]
pub fn account_switch(computer: String, tool: String, row: AccountRow) -> AccountSwitch {
    AccountSwitch {
        question: format!("Switch {computer}\u{2019}s {tool} to {}?", row.shown),
        used_up: row.entry.limits.iter().find(|l| l.used >= 1.0).cloned(),
        switch: "Switch".into(),
        cancel: "Cancel".into(),
    }
}

/// Under that question, for an account with an allowance used up: until when, in the host's own way of saying a
/// day and a time ("Mon 3:40 PM"), when it is known.
#[uniffi::export]
pub fn account_used_up(limit: AccountLimit, until: Option<String>) -> String {
    match until.filter(|u| !u.is_empty()) {
        Some(until) => format!("Its {} is used up until {until}.", limit.name),
        None => format!("Its {} is used up.", limit.name),
    }
}

/// Every computer's accounts as the accounts screen lists them: each computer, its tools in the catalogue's order,
/// and in each tool the account in use first. With several computers each opens a page of its own.
#[uniffi::export]
pub fn accounts_shown(accounts: Vec<StationAccounts>) -> Vec<ComputerAccounts> {
    let mut computers = crate::accounts::accounts_by_computer(accounts);
    for computer in &mut computers {
        for tool in &mut computer.tools {
            // a stable sort: the rest keep their order
            tool.rows.sort_by_key(|r| !r.entry.live);
        }
    }
    computers
}

/// The keyboard button beside the microphone: while he talks, what he said goes into the box he types in
/// ([`Desk::record_to_keyboard`]) to carry on by hand.
#[uniffi::export]
pub fn keyboard_label() -> String {
    "Type".into()
}
