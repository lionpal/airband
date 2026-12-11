//! When he began what he is saying, and the agent's message to him that was the newest at that moment: his words
//! with nobody picked lean towards that agent ([`airband_core::radio::Utterance::began_after`]). Set at his first
//! keystroke in an empty box, or as the microphone opens (kept with its take, [`crate::takes::Aim::began`]); what
//! arrives while he writes or speaks never moves it. Let go of when the box is emptied or what he typed is sent.
use super::*;

/// How many of the last lines in front of him go with words his computer works out who they are for, and how
/// much of each, in characters.
const RECENT_LINES: usize = 8;
const RECENT_SAID_MOST: usize = 300;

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
    /// The last lines of what he is looking at now (one team, or everyone's), oldest first, each with who said
    /// it: what his computer reads his words against when it works out who they are for. His own lines and
    /// agents' lines to him; not routine ones, not one agent's message to another, not airband's own.
    pub(super) fn recent(&self, room: Option<&str>) -> Vec<airband_core::radio::RecentLine> {
        let now = now_ms();
        let mut lines: Vec<airband_core::radio::RecentLine> = self
            .merged()
            .iter()
            .rev()
            .filter(|m| room.is_none_or(|r| m.room == r) && !m.fyi && m.peer.is_none())
            .filter_map(|m| {
                let agent = m.agent.as_deref().filter(|a| !a.is_empty() && !m.his);
                (m.his || agent.is_some()).then(|| airband_core::radio::RecentLine {
                    agent: agent.map(Into::into),
                    his: m.his,
                    to: if m.his { m.to_agents.iter().map(|a| a.as_str().into()).collect() } else { Vec::new() },
                    said: m.text.chars().take(RECENT_SAID_MOST).collect(),
                    ago: now.saturating_sub(m.at) / 1000,
                })
            })
            .take(RECENT_LINES)
            .collect();
        lines.reverse();
        lines
    }
    /// The box he types in holds `text` now. Empty, nothing was begun; from empty to something, he began now.
    /// Anything else he types keeps when he began.
    pub(super) fn box_holds(&mut self, text: &str) {
        if text.is_empty() {
            self.began = None;
            self.let_go_of_named();
        } else if self.began.is_none() {
            self.began = Some(Began { at: now_ms(), last_to_him: self.last_to_him() });
        }
    }
    /// What he typed is on its way: the message he began it after goes with it, and the box begins afresh.
    pub(super) fn take_began(&mut self) -> Option<Began> {
        self.began.take()
    }
}
