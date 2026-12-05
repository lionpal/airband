//! What his agents have been saying and doing lately, as it comes in: the panel he slides up from the line that
//! says who is at work. Kept only while that panel is open, and never more than the last [`LIVE_MOST`] lines of
//! it: closing it lets all of it go.
use super::*;
use std::collections::VecDeque;

/// How many of the latest lines the live panel keeps. Enough to scroll back through several minutes of a few
/// agents at work; few enough that it is a few kilobytes, and drawing all of it again on each change is cheap.
/// The oldest goes as each new one comes.
pub(crate) const LIVE_MOST: usize = 100;
/// The most characters of one line that are kept: the panel shows each on one line, and its whole is in its chat.
const LINE_MOST: usize = 200;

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

/// The live panel's lines while it is open ([`Desk::show_live`]).
#[derive(Debug, Default)]
pub(crate) struct Live {
    /// The lines, oldest first, each with its number.
    lines: VecDeque<(u64, Line)>,
    /// The number the next line gets.
    next: u64,
    /// What each agent was last seen doing, by id: the same again is not a new line.
    doing: HashMap<String, String>,
    /// The last message taken from each computer, by its order there (`seq`): only what comes after is new.
    read_to: HashMap<StationId, u64>,
}

impl Live {
    /// Opened now: the latest of what the agents said, then what each at work is doing.
    pub(crate) fn opened(state: &State, now: u64) -> Live {
        let mut live = Live::default();
        let mut said: Vec<(Line, StationId, u64)> = Vec::new();
        for c in &state.computers {
            let id = c.id();
            said.extend(c.messages.iter().filter_map(|m| line_of(state, m).map(|l| (l, id.clone(), m.seq))));
        }
        said.sort_by_key(|(l, _, _)| l.at);
        let skip = said.len().saturating_sub(LIVE_MOST);
        for (line, computer, seq) in said.into_iter().skip(skip) {
            live.see(&computer, seq);
            live.push(line);
        }
        // a computer with nothing to show yet still counts from where its chat is now
        for c in &state.computers {
            live.see(&c.id(), c.messages.iter().map(|m| m.seq).max().unwrap_or(0));
        }
        live.doings(state, now);
        live
    }

    /// What came in since it last looked: each computer's new messages in its order, then each new step.
    pub(crate) fn take(&mut self, state: &State, now: u64) {
        for c in &state.computers {
            let id = c.id();
            let from = self.read_to.get(&id).copied().unwrap_or(0);
            let mut new: Vec<&ChatMessage> = c.messages.iter().filter(|m| m.seq > from).collect();
            new.sort_by_key(|m| m.seq);
            for m in new {
                self.see(&id, m.seq);
                if let Some(line) = line_of(state, m) {
                    self.push(line);
                }
            }
        }
        self.doings(state, now);
    }

    /// The lines as the panel shows them, oldest first, each in its team's colour now.
    /// The lines for where he is looking: every agent's on everyone's chat, a team's in its room, one agent's
    /// in its chat. A filter over at most [`LIVE_MOST`] kept lines, so changing where he looks costs nothing.
    pub(crate) fn shown(&self, state: &State, room: Option<&str>, agent: Option<&str>) -> Vec<LiveItem> {
        self.lines
            .iter()
            .filter(|(_, l)| agent.is_none_or(|a| l.agent == a) && room.is_none_or(|r| l.room == r))
            .map(|(n, l)| LiveItem { id: n.to_string(), agent: l.agent.clone(), callsign: l.callsign.clone(), badge: l.badge.clone(), colour: state.colour(&l.room), kind: l.kind, text: l.text.clone(), at: l.at })
            .collect()
    }

    /// Each agent at work whose step has changed since it was last seen gives a line.
    fn doings(&mut self, state: &State, now: u64) {
        for a in state.everyone().into_iter().filter(|a| !a.archived && !a.hidden && a.state == AgentState::Working) {
            let Some(doing) = a.doing.as_ref().filter(|d| !d.trim().is_empty()) else { continue };
            self.push(Line { agent: a.id.clone(), callsign: a.callsign.clone(), badge: a.badge.clone(), room: a.room.clone(), kind: LiveKind::Doing, text: airband_core::prose::clip(doing, LINE_MOST), at: now });
        }
    }

    fn see(&mut self, computer: &StationId, seq: u64) {
        let to = self.read_to.entry(computer.clone()).or_default();
        *to = (*to).max(seq);
    }

    /// One more line at the end, and the oldest gone past [`LIVE_MOST`]. A step an agent is still on is one line
    /// however many times it is seen.
    fn push(&mut self, line: Line) {
        if line.kind == LiveKind::Doing {
            if self.doing.get(&line.agent) == Some(&line.text) {
                return;
            }
            self.doing.insert(line.agent.clone(), line.text.clone());
        }
        self.lines.push_back((self.next, line));
        self.next += 1;
        while self.lines.len() > LIVE_MOST {
            self.lines.pop_front();
        }
    }

    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.lines.len()
    }
}

/// A message as a line in the panel: only what an agent said, and never one he put away.
fn line_of(state: &State, m: &ChatMessage) -> Option<Line> {
    if m.his {
        return None;
    }
    let id = m.agent.as_ref()?;
    let agent = state.everyone().into_iter().find(|a| a.id == *id);
    if agent.is_some_and(|a| a.archived || a.hidden) {
        return None;
    }
    let kind = if m.needs_you {
        LiveKind::NeedsYou
    } else if m.fyi {
        LiveKind::Note
    } else {
        LiveKind::Said
    };
    // by what it is called now, when it is still there
    let (callsign, badge) = agent.map_or_else(|| (m.from.clone(), m.badge.clone()), |a| (a.callsign.clone(), a.badge.clone()));
    Some(Line { agent: id.clone(), callsign, badge, room: m.room.clone(), kind, text: airband_core::prose::clip(&airband_core::prose::plain(&m.text), LINE_MOST), at: m.at })
}

/// Milliseconds since 1970, now.
pub(crate) fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

#[uniffi::export]
impl Desk {
    /// Open or close the live panel: what the agents say and do as it comes in ([`DeskView::live`]). Kept only
    /// while it is open; closing it lets all of it go.
    pub fn show_live(&self, open: bool) {
        {
            let mut state = self.shared.state.lock().unwrap();
            if open == state.live.is_some() {
                return;
            }
            state.live = open.then(|| Live::opened(&state, now_ms()));
        }
        self.shared.host.changed();
    }
}

impl State {
    /// What came in is added to the live panel, while it is open.
    pub(crate) fn live_take(&mut self) {
        if let Some(mut live) = self.live.take() {
            live.take(self, now_ms());
            self.live = Some(live);
        }
    }
}
