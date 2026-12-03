//! The second half of the dispatcher: what his words are for (`utterance`, `understand`, `start`). What needs no reading comes first: what a
//! button sent as what it is (a verdict, a control, a new agent), the agents he picked, tags (airband-core's
//! parser), the message he tapped. Everything he says in his own words a model reads: which agent it is for
//! (a callsign he says, a team, all of them), or that he wants a new agent, where, and on which model and
//! effort.
use super::*;

mod command;
mod start;
mod receipt;
mod understand;
mod utterance;
use start::*;
use understand::*;
pub(super) use receipt::take;
#[cfg(test)]
use receipt::after_stopping;
pub(super) use utterance::on_utterance;

/// A new question put to him, under an id of its own: his answer comes back naming it.
fn new_question() -> airband_core::ids::QuestionId {
    airband_core::ids::QuestionId::new(config::random_hex(8))
}

/// Names as said in English, all of them: "a, b and c".
pub(super) fn list<S: AsRef<str>>(names: &[S]) -> String {
    joined(names, "and")
}
/// Names as said in English, one of them: "a, b or c".
pub(super) fn either<S: AsRef<str>>(names: &[S]) -> String {
    joined(names, "or")
}
fn joined<S: AsRef<str>>(names: &[S], word: &str) -> String {
    match names {
        [] => String::new(),
        [one] => one.as_ref().to_string(),
        [init @ .., last] => format!("{} {word} {}", init.iter().map(AsRef::as_ref).collect::<Vec<_>>().join(", "), last.as_ref()),
    }
}

/// How an untagged reply found its recipient.
pub(super) enum Routed {
    /// Certain: he named them, or the radio said which message he was answering.
    Sure(Vec<Session>),
    /// Nobody to choose from, or the choice could not be made: ask him, between these, likeliest first.
    Ask(Vec<Session>),
    /// It is not for anyone running: he wants a new agent started.
    New(Idea),
    /// It is for an agent on another of his computers.
    Elsewhere(airband_core::radio::Other),
}

pub(super) fn ago(ms: u64) -> String {
    match ms / 1000 {
        s if s < 90 => format!("{s} seconds"),
        s if s < 5400 => format!("{} minutes", s / 60),
        s => format!("{} hours", s / 3600),
    }
}
