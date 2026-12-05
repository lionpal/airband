//! The words of moving an agent to another of his computers ([`Desk::move_to_computer`]): its line in the
//! agent's menu, and the question put before it, which asks whether its work goes too. The phone's screens say
//! these themselves (AgentsMenu.swift); held here, Windows says them the same, and the Mac and phone can take
//! them from here too.
use super::*;

/// What the menu and the question say about moving one agent to one computer.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct DeskComputerMove {
    /// The line in the agent's menu: "Move to Studio".
    pub item: String,
    /// The question's title: "Move shop one to Studio?"
    pub title: String,
    /// What a move does, under the title.
    pub line: String,
    /// Its two ways to go, the first the session with its branch and uncommitted work, and the way to leave it.
    pub with_work: String,
    pub conversation_only: String,
    pub cancel: String,
}

/// The words of moving the agent called `callsign` to the computer called `to`, from the one called `from`
/// (nothing when he has one computer shown, so it is named by what it is).
#[uniffi::export]
pub fn computer_move_words(callsign: String, to: String, from: Option<String>) -> DeskComputerMove {
    let from = from.filter(|f| !f.trim().is_empty()).unwrap_or_else(|| "its computer".into());
    DeskComputerMove {
        item: format!("Move to {to}"),
        title: format!("Move {callsign} to {to}?"),
        line: format!("It carries on there and ends on {from} once it\u{2019}s running. Its work is its branch and what isn\u{2019}t committed yet."),
        with_work: "With its work".into(),
        conversation_only: "Conversation only".into(),
        cancel: "Cancel".into(),
    }
}

/// How long ago something was, as a list says it beside a date: "now", "5 minutes ago", "yesterday", "3 weeks
/// ago". `at` is milliseconds since 1970, by the clock on the wall.
#[uniffi::export]
pub fn ago_words(at: u64) -> String {
    ago(live::now_ms().saturating_sub(at))
}

/// The same, by how long ago in milliseconds.
pub(crate) fn ago(gone_ms: u64) -> String {
    const MINUTE: u64 = 60_000;
    const HOUR: u64 = 60 * MINUTE;
    const DAY: u64 = 24 * HOUR;
    let of = |n: u64, unit: &str| if n == 1 { format!("1 {unit} ago") } else { format!("{n} {unit}s ago") };
    match gone_ms {
        g if g < MINUTE => "now".into(),
        g if g < HOUR => of(g / MINUTE, "minute"),
        g if g < DAY => of(g / HOUR, "hour"),
        g if g < 2 * DAY => "yesterday".into(),
        g if g < 7 * DAY => of(g / DAY, "day"),
        g if g < 31 * DAY => of(g / (7 * DAY), "week"),
        // a month as the calendar averages it, so a year is twelve of them
        g if g < 365 * DAY => of((g * 12 / (365 * DAY)).max(1), "month"),
        g => of(g / (365 * DAY), "year"),
    }
}

/// A text to the person who makes airband, where nothing on this device sends texts: what is copied for him to
/// paste into one from his phone, and what he is told about it.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ContactByHand {
    /// The number, then the message, as copied.
    pub copied: String,
    pub title: String,
    pub line: String,
}

/// What to copy and say when the text in `note` cannot be opened on this kind of device.
#[uniffi::export]
pub fn contact_by_hand(note: ContactNote, kind: crate::engines::DeviceKind) -> ContactByHand {
    let copied = if note.body.is_empty() { note.to.clone() } else { format!("{}\n\n{}", note.to, note.body) };
    let device = kind.this();
    let (title, line) = if note.body.is_empty() {
        ("Copied the number", format!("Nothing on {device} sends texts. Text {} from your phone.", note.to))
    } else {
        ("Copied the number and message", format!("Nothing on {device} sends texts. Paste the message into a text to {} on your phone.", note.to))
    };
    ContactByHand { copied, title: title.into(), line }
}
