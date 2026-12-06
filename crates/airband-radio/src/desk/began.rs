//! When he began what he is saying, and the agent's message to him that was the newest at that moment: his words
//! with nobody picked lean towards that agent ([`airband_core::radio::Utterance::began_after`]). Set at his first
//! keystroke in an empty box, or as the microphone opens (kept with its take, [`crate::takes::Aim::began`]); what
//! arrives while he writes or speaks never moves it. Let go of when the box is emptied or what he typed is sent.
use super::*;

/// The words in the box he types in, as they began: when, and the agent's message to him that was the newest in
/// what he was looking at then.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Began {
    /// In milliseconds since 1970.
    pub(crate) at: u64,
    pub(crate) last_to_him: Option<crate::LastToHim>,
}

impl State {
    /// The newest message an agent wrote to him in what he is looking at now (one team, or one agent; everyone's
    /// when neither): not his own, not a routine line, not one agent's message to another.
    pub(super) fn last_to_him(&self) -> Option<crate::LastToHim> {
        let (room, agent) = (self.focus.room.as_deref(), self.focus.agent.as_deref());
        self.merged().iter().rev().filter(|m| room.is_none_or(|r| m.room == r)).find_map(|m| {
            let by = m.agent.as_deref().filter(|a| !a.is_empty() && agent.is_none_or(|x| x == *a))?;
            (!m.his && !m.fyi && m.peer.is_none()).then(|| crate::LastToHim { message: m.id.clone(), agent: by.to_string() })
        })
    }
    /// The box he types in holds `text` now. Empty, nothing was begun; from empty to something, he began now.
    /// Anything else he types keeps when he began.
    pub(super) fn box_holds(&mut self, text: &str) {
        if text.is_empty() {
            self.began = None;
        } else if self.began.is_none() {
            self.began = Some(Began { at: now_ms(), last_to_him: self.last_to_him() });
        }
    }
    /// What he typed is on its way: the message he began it after goes with it, and the box begins afresh.
    pub(super) fn take_began(&mut self) -> Option<Began> {
        self.began.take()
    }
}
