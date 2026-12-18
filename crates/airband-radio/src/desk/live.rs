//! Recent working steps and quiet notes, including those received while the panel was closed.
use super::*;
use std::collections::VecDeque;

/// Keep this many lines per agent. Show at most this many for the chat, team or whole feed.
pub(crate) const LIVE_MOST: usize = 100;
/// The most characters of one line that are kept: the panel shows up to eight lines of each, and its whole is in its
/// chat.
const LINE_MOST: usize = 600;

/// What a line in the live panel is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum LiveKind {
    /// What the agent is doing now, as its computer said it while it worked.
    Doing,
    /// A note on the way, not worth his attention on its own (an `fyi` message).
    Note,
    /// Something it said.
    Said,
    /// It is stopped until he answers.
    NeedsYou,
}

/// One line in the live panel, oldest first.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct LiveItem {
    /// Its own id, for as long as the panel is open.
    pub id: String,
    /// The agent it is from, by id: tapping the line opens its chat.
    pub agent: String,
    pub callsign: String,
    pub badge: String,
    /// Its team's colour.
    pub colour: Option<u8>,
    pub kind: LiveKind,
    pub text: String,
    /// When it came: milliseconds since 1970.
    pub at: u64,
}

/// A line as it is kept: the room it was in gives its colour when it is shown.
#[derive(Debug, Clone, PartialEq)]
struct Line {
    agent: String,
    callsign: String,
    badge: String,
    room: String,
    kind: LiveKind,
    text: String,
    at: u64,
}

/// The live panel's recent lines ([`Desk::show_live`]).
#[derive(Debug, Default)]
pub(crate) struct Live {
    /// Each agent keeps its own history. Line numbers give the order across all computers.
    lines: HashMap<String, VecDeque<(u64, Line)>>,
    /// The number the next line gets.
    next: u64,
    /// What each agent was last seen doing, by id: the same again is not a new line.
    doing: HashMap<String, String>,
    /// The last message taken from each computer, by its order there (`seq`): only what comes after is new.
    read_to: HashMap<StationId, u64>,
}

impl Live {
    /// Keep quiet notes in arrival order across computers, then each agent's current step.
    pub(crate) fn take(&mut self, state: &State, now: u64) {
        let mut notes = Vec::new();
        for c in &state.computers {
            let read = self.read_to.entry(c.id()).or_default();
            let from = *read;
            for m in c.messages.iter().filter(|m| m.seq > from) {
                *read = (*read).max(m.seq);
                if let Some(line) = quiet_note(state, m) {
                    notes.push(line);
                }
            }
        }
        notes.sort_by_key(|l| l.at);
        for line in notes {
            self.push(line);
        }
        self.doings(state, now);
    }

    /// The lines as the panel shows them, oldest first, each in its team's colour now.
    /// The lines for where he is looking: every agent's on everyone's chat, a team's in its room, one agent's
    /// in its chat. Take the latest lines after choosing whose history to show.
    pub(crate) fn shown(&self, state: &State, room: Option<&str>, agent: Option<&str>) -> Vec<LiveItem> {
        let mut lines: Vec<_> = state.everyone().into_iter()
            .filter(|a| !a.archived && !a.hidden && agent.is_none_or(|id| a.id == id))
            .filter_map(|a| self.lines.get(&a.id))
            .flatten()
            .filter(|(_, l)| room.is_none_or(|r| l.room == r))
            .collect();
        lines.sort_unstable_by_key(|(n, _)| *n);
        let skip = lines.len().saturating_sub(LIVE_MOST);
        lines.into_iter().skip(skip)
            .map(|(n, l)| LiveItem { id: n.to_string(), agent: l.agent.clone(), callsign: l.callsign.clone(), badge: l.badge.clone(), colour: state.colour(&l.room), kind: l.kind, text: l.text.clone(), at: l.at })
            .collect()
    }

    /// Each agent at work whose step has changed since it was last seen gives a line.
    fn doings(&mut self, state: &State, now: u64) {
        let mut current = HashSet::new();
        let mut listed = HashSet::new();
        for a in state.everyone().into_iter().filter(|a| !a.archived && !a.hidden) {
            listed.insert(a.id.as_str());
            if a.state != AgentState::Working {
                continue;
            }
            let Some(doing) = a.doing.as_ref().filter(|d| !d.trim().is_empty()) else { continue };
            current.insert(a.id.as_str());
            if self.doing.get(&a.id) == Some(doing) {
                continue;
            }
            self.doing.insert(a.id.clone(), doing.clone());
            self.push(Line { agent: a.id.clone(), callsign: a.callsign.clone(), badge: a.badge.clone(), room: a.room.clone(), kind: LiveKind::Doing, text: airband_core::prose::clip(doing, LINE_MOST), at: now });
        }
        self.lines.retain(|id, _| listed.contains(id.as_str()));
        self.doing.retain(|id, _| current.contains(id.as_str()));
    }

    /// One more line at the end, and the oldest gone past [`LIVE_MOST`]. A step an agent is still on is one line
    /// however many times it is seen.
    fn push(&mut self, line: Line) {
        let lines = self.lines.entry(line.agent.clone()).or_default();
        if lines.len() == LIVE_MOST {
            lines.pop_front();
        }
        lines.push_back((self.next, line));
        self.next += 1;
    }

    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.lines.values().map(VecDeque::len).sum()
    }
}

/// A message as a line in the panel: only what an agent said, and never one he put away.
fn quiet_note(state: &State, m: &ChatMessage) -> Option<Line> {
    if !m.fyi || m.his || m.needs_you || m.peer.is_some() {
        return None;
    }
    let id = m.agent.as_ref()?;
    let agent = state.everyone().into_iter().find(|a| a.id == *id);
    if agent.is_some_and(|a| a.archived || a.hidden) {
        return None;
    }
    // by what it is called now, when it is still there
    let (callsign, badge) = agent.map_or_else(|| (m.from.clone(), m.badge.clone()), |a| (a.callsign.clone(), a.badge.clone()));
    Some(Line { agent: id.clone(), callsign, badge, room: m.room.clone(), kind: LiveKind::Note, text: airband_core::prose::clip(&airband_core::prose::plain(&m.text), LINE_MOST), at: m.at })
}

/// Milliseconds since 1970, now.
pub(crate) fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

#[uniffi::export]
impl Desk {
    /// Show or hide the recent steps collected by the desk.
    pub fn show_live(&self, open: bool) {
        {
            let mut state = self.shared.state.lock().unwrap();
            if state.live_open == open {
                return;
            }
            state.live_open = open;
            if open {
                state.live_take();
            }
        }
        self.shared.host.changed();
    }
}

impl State {
    pub(crate) fn live_take(&mut self) {
        let mut live = std::mem::take(&mut self.live);
        live.take(self, now_ms());
        self.live = live;
    }
}
