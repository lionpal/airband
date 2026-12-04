//! One agent's newest lines, read without looking at it: for a screen that shows several agents' chats at once
//! (the Mac's grid of who is at work), where [`Desk::look`] has room for one.
use super::*;

impl State {
    /// The questions his answer to is on its way: answered, so the card and his answer change together, once.
    pub(super) fn answering(&self) -> HashSet<String> {
        self.computers.iter().flat_map(|s| s.radio.unsent()).filter(|o| o.undelivered.is_none()).filter_map(|o| o.re).collect()
    }
}

#[uniffi::export]
impl Desk {
    /// The newest `last` lines of one agent's chat, by its id, oldest first: what it said, and what he said to it,
    /// as its own chat shows them (a question still waiting on him has `open`). Changes nothing: what he is looking
    /// at stays as it is, and nothing is marked read. Empty for an agent no computer has.
    pub fn recent(&self, agent: String, last: u32) -> Vec<ChatMessage> {
        let state = self.shared.state.lock().unwrap();
        if state.with_agent(&agent).is_none() {
            return Vec::new();
        }
        let answering = state.answering();
        let all = state.merged();
        let theirs = |m: &&ChatMessage| !m.fyi && if m.his { m.to_agents.contains(&agent) } else { m.agent.as_deref() == Some(agent.as_str()) };
        let mut lines: Vec<ChatMessage> = all.iter().rev().filter(theirs).take(last as usize).cloned().collect();
        lines.reverse();
        for m in &mut lines {
            m.open = state.is_open(&m.id) && !answering.contains(&m.id);
        }
        lines
    }
}
