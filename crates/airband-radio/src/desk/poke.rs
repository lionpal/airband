//! A poke: every agent that stopped without finishing is told to keep going, one message to each computer
//! with such an agent. The button that sends it says how it went: on its way, done, or why not.
use super::*;

/// The poke he sent last: its messages, one for each computer, by id.
#[derive(Debug, Clone)]
pub(crate) struct Poke {
    pub(crate) ids: Vec<String>,
}

/// How his last poke went, as the button shows it.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum DeskPoking {
    /// On its way to the computers.
    Sending,
    /// Every computer has it.
    Done,
    /// It did not reach some of the computers: why, for each of those. The ones it reached have it.
    Failed { why: Vec<String> },
}

/// "Poked shop two", or "Poked 3 agents": the chat's line for a poke, as he would put it.
pub(super) fn line(names: &[String]) -> String {
    match names {
        [one] => format!("Poked {one}"),
        many => format!("Poked {} agents", many.len()),
    }
}

/// Whether some of it is still on its way: in an outbox, and not given up on.
pub(super) fn going(state: &State, poke: &Poke) -> bool {
    state.computers.iter().any(|s| s.radio.unsent().iter().any(|o| poke.ids.contains(&o.id) && o.undelivered.is_none()))
}

/// How his last poke went, for the view: nothing before his first.
pub(super) fn poking(state: &State) -> Option<DeskPoking> {
    let poke = state.poke.as_ref()?;
    if going(state, poke) {
        return Some(DeskPoking::Sending);
    }
    let agents = state.everyone();
    let named = |id: &str| agents.iter().find(|a| a.id == id).map(|a| a.callsign.clone()).unwrap_or_else(|| "an agent that has gone".into());
    let why: Vec<String> = state.computers.iter().flat_map(|s| s.radio.unsent()).filter(|o| poke.ids.contains(&o.id) && o.undelivered.is_some()).map(|o| crate::outbox::not_delivered_why(&o, &named)).collect();
    Some(if why.is_empty() { DeskPoking::Done } else { DeskPoking::Failed { why } })
}
