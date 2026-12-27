//! The agents he pinned: the few he works with of the many he has open, each one tap away at the top of the view
//! of everyone, beside "all". Kept on the phone in `pins.json`, in the order he pinned them.
//!
//! A pin stays while its agent is away (its computer offline, the agent archived) and shows again when it is
//! back; it is let go when he pins or unpins once every paired computer has answered and none of them has the
//! agent, so the file never fills with agents that have ended.
use super::*;

/// What `pins.json` holds (`airband.kept.pins/1`): the agents he pinned, by id, in the order he pinned them.
#[derive(Default, Clone, serde::Serialize, serde::Deserialize)]
pub(super) struct Pinned {
    agents: Vec<String>,
}
impl airband_core::schema::Versioned for Pinned {
    const SPEAKS: airband_core::schema::Speaks = airband_core::schema::Speaks { name: "airband.kept.pins", oldest: 1, newest: 1 };
}
impl airband_io::kept::Keepable for Pinned {}

impl crate::kept::Rejoin for Pinned {
    /// The pins the file holds stay, in their order; one pinned since comes after them.
    fn rejoin(&mut self, since: Pinned) {
        for id in since.agents {
            if !self.agents.contains(&id) {
                self.agents.push(id);
            }
        }
    }
}

/// The agents he pinned, as this device keeps them.
#[derive(Default)]
pub(super) struct KeptPins {
    now: Pinned,
    /// `pins.json`. Its `opened` is what he is to be told about it when the desk opens: it could not be read.
    pub(super) file: crate::kept::File<Pinned>,
}

impl KeptPins {
    pub(super) fn open(dir: &str) -> KeptPins {
        let (now, file) = crate::kept::File::open(dir, "pins.json", "Your pinned agents", "Your pinned agents are not kept if the app closes.");
        KeptPins { now, file }
    }
    /// Whether he pinned this agent.
    pub(super) fn has(&self, agent: &str) -> bool {
        self.now.agents.iter().any(|a| a == agent)
    }
    /// The agents he pinned, by id, in the order he pinned them.
    pub(super) fn all(&self) -> &[String] {
        &self.now.agents
    }
    /// Pin an agent, after the others, or unpin it; with `known`, every agent his computers have when all of them
    /// have answered, a pin for an agent none of them has is let go too. The save, when anything changed.
    fn set(&mut self, agent: &str, pinned: bool, known: Option<&HashSet<&str>>) -> Option<crate::kept::Save> {
        self.file.again(&mut self.now);
        let before = self.now.agents.clone();
        self.now.agents.retain(|a| (a != agent || pinned) && known.is_none_or(|k| a == agent || k.contains(a.as_str())));
        // one pinned already keeps its place
        if pinned && !self.has(agent) {
            self.now.agents.push(agent.to_string());
        }
        (self.now.agents != before).then(|| self.file.save(&self.now))
    }
    /// Move a pinned agent to another pinned agent's position, shifting the ones between them.
    fn move_pin(&mut self, agent: &str, to: &str) -> Option<crate::kept::Save> {
        self.file.again(&mut self.now);
        let from_idx = self.now.agents.iter().position(|a| a == agent)?;
        let to_idx = self.now.agents.iter().position(|a| a == to)?;
        if from_idx == to_idx {
            return None;
        }
        let moved = self.now.agents.remove(from_idx);
        self.now.agents.insert(to_idx, moved);
        Some(self.file.save(&self.now))
    }
}

impl State {
    /// The agents he pinned that are here to go to, in the order he pinned them, while he is looking at everyone:
    /// inside a team or one agent's chat there are none. One that is archived, or that no computer has now, is
    /// left out.
    pub(super) fn pinned(&self, rooms: &[DeskRoom]) -> Vec<DeskPin> {
        if self.focus.room.is_some() || self.focus.agent.is_some() {
            return Vec::new();
        }
        let members = || rooms.iter().flat_map(|r| r.members.iter().map(move |m| (r.colour, m)));
        self.pins.all().iter().filter_map(|id| members().find(|(_, m)| m.id == *id)).map(|(colour, m)| DeskPin { agent: m.id.clone(), callsign: m.callsign.clone(), badge: m.badge.clone(), colour, state: m.state, unread: m.unread }).collect()
    }
}

#[uniffi::export]
impl Desk {
    /// Pin an agent, by its id, to the top of the view of everyone ([`DeskView::pinned`]), after the ones pinned
    /// before it. Kept on the device.
    pub fn pin(&self, agent: String) {
        self.set_pin(&agent, true);
    }
    /// Unpin an agent, by its id: it leaves the top of the view of everyone. Kept on the device.
    pub fn unpin(&self, agent: String) {
        self.set_pin(&agent, false);
    }
    /// Reorder a pinned agent by moving `agent` to the position of `to`. Kept on the device.
    pub fn move_pin(&self, agent: String, to: String) {
        let lost = {
            let mut state = self.shared.state.lock().unwrap();
            let save = state.pins.move_pin(&agent, &to);
            if save.is_some() {
                state.changed();
            }
            save
        };
        if let Some(lost) = lost.and_then(|s| s.write(self.shared.chooser.kind())) {
            self.shared.host.note(lost, NoteLevel::Error);
        }
        self.shared.host.changed();
    }
}

impl Desk {
    fn set_pin(&self, agent: &str, pinned: bool) {
        let lost = {
            let mut state = self.shared.state.lock().unwrap();
            // the agents every computer has, once each has answered: a pin for one none of them has is let go
            let all_answered = !state.computers.is_empty() && state.computers.iter().all(|c| c.answered_at.is_some());
            let known: HashSet<String> = state.computers.iter().flat_map(|c| c.agents.iter().map(|a| a.id.clone())).collect();
            let known: Option<HashSet<&str>> = all_answered.then(|| known.iter().map(String::as_str).collect());
            state.pins.set(agent, pinned, known.as_ref())
        };
        if let Some(lost) = lost.and_then(|s| s.write(self.shared.chooser.kind())) {
            self.shared.host.note(lost, NoteLevel::Error);
        }
        self.shared.host.changed();
    }
}
