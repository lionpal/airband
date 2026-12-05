//! What a desktop app (the Mac's, Windows') draws that a phone does not, decided once here so every desktop
//! decides it the same: who is on the grid of agents at work, which questions it tells him of with a notification
//! of its own (nothing wakes a desktop app, so it tells him itself while it runs), the colours teams are drawn in,
//! and the words of its own screens.
use super::*;

/// One team on the grid: the team as the view has it, with only its agents the grid shows.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct DeskGridTeam {
    pub room: DeskRoom,
    /// Its agents at work or waiting on him, in the team's order.
    pub agents: Vec<DeskMember>,
}

/// The grid of agents at work: each team with any agent working or waiting on him, in the order the view gives
/// the teams. Empty when none is: then the grid says [`DeskWords::nobody_at_work`].
#[uniffi::export]
pub fn grid(rooms: Vec<DeskRoom>) -> Vec<DeskGridTeam> {
    rooms
        .into_iter()
        .filter_map(|room| {
            let agents: Vec<DeskMember> = room.members.iter().filter(|m| on_grid(m.state)).cloned().collect();
            (!agents.is_empty()).then_some(DeskGridTeam { room, agents })
        })
        .collect()
}

/// An agent is on the grid while it is at work or has something waiting on him.
fn on_grid(state: AgentState) -> bool {
    matches!(state, AgentState::Working | AgentState::Asking)
}

/// A notification a desktop app shows itself: an agent has started waiting on him.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct DeskNotice {
    /// The question, by its message id: the notification's own id, so one question is told of once.
    pub question: String,
    pub agent: String,
    /// The agent's team, by its room id: a click opens that agent's chat in it.
    pub room: String,
    pub title: String,
    pub body: String,
}

/// An agent waiting on him, in a notification's title.
pub(super) fn needs_you(callsign: &str) -> String {
    format!("{callsign} needs you")
}

#[uniffi::export]
impl Desk {
    /// After the view changed (`rooms` is the view's): a notification for each agent waiting on him with a
    /// question not waiting when this was last asked. None the first time (what was waiting when the app opened
    /// he finds in the app), and none while he is looking at the app ([`DeskHost::watching`]): those questions
    /// count as told.
    pub fn notices(&self, rooms: Vec<DeskRoom>) -> Vec<DeskNotice> {
        let watching = self.shared.host.watching();
        let waiting: Vec<(&DeskRoom, &DeskMember)> = rooms.iter().flat_map(|r| r.members.iter().map(move |m| (r, m))).filter(|(_, m)| !m.question_id.is_empty()).collect();
        let now: HashSet<String> = waiting.iter().map(|(_, m)| m.question_id.clone()).collect();
        let told = self.shared.state.lock().unwrap().told.replace(now);
        let Some(told) = told.filter(|_| !watching) else { return Vec::new() };
        waiting
            .into_iter()
            .filter(|(_, m)| !told.contains(&m.question_id))
            .map(|(r, m)| DeskNotice { question: m.question_id.clone(), agent: m.id.clone(), room: r.id.clone(), title: needs_you(&m.callsign), body: m.question.clone() })
            .collect()
    }
}

/// A colour, each part from 0 to 1.
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Record)]
pub struct Rgb {
    pub red: f64,
    pub green: f64,
    pub blue: f64,
}
const fn rgb(red: f64, green: f64, blue: f64) -> Rgb {
    Rgb { red, green, blue }
}

/// The colours that mean something, the same in every app: each team's, and the ones for at work and waiting.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct DeskColours {
    /// A colour for each team, in the order the desk hands them out ([`DeskRoom::colour`] is a place in this
    /// list): blue, orange, violet, magenta, amber, green. Checked as a set for telling apart, including by people
    /// who do not see red and green apart; a badge's letters say who it is in any case. A host gives its length as
    /// [`HostDevice::team_colours`].
    pub teams: Vec<Rgb>,
    /// For a team not given a colour yet: a plain grey, no team's.
    pub no_team: Rgb,
    /// Green: someone is at work; and the answer an agent itself recommends.
    pub working: Rgb,
    /// Amber: someone is waiting on him.
    pub waiting: Rgb,
    /// What everything is drawn on, and the words on it.
    pub ground: Rgb,
    pub ink: Rgb,
}

#[expect(clippy::approx_constant, reason = "magenta's green is a colour, not 1/π")]
const TEAMS: [Rgb; 6] = [rgb(0.224, 0.529, 0.898), rgb(0.851, 0.349, 0.149), rgb(0.565, 0.522, 0.914), rgb(0.835, 0.318, 0.506), rgb(0.788, 0.522, 0.0), rgb(0.098, 0.620, 0.439)];

#[uniffi::export]
pub fn colours() -> DeskColours {
    DeskColours { teams: TEAMS.to_vec(), no_team: rgb(0.557, 0.557, 0.576), working: rgb(0.24, 0.86, 0.59), waiting: rgb(0.96, 0.77, 0.32), ground: rgb(0.043, 0.043, 0.047), ink: rgb(0.957, 0.957, 0.941) }
}

/// What a desktop app's own screens say: pairing by pasting the link (a desktop has no camera to scan with), the
/// grid with nobody on it, and the small words around his messages, as the phone's screens say them.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct DeskWords {
    /// The command that pairs a computer, as he types it there: drawn as a command.
    pub pair_command: String,
    /// How to pair: these words, the command, then `how_to_pair_after`.
    pub how_to_pair_before: String,
    pub how_to_pair_after: String,
    pub paste_link: String,
    pub try_demo: String,
    pub connecting: String,
    /// The grid, when no agent is at work or waiting on him.
    pub nobody_at_work: String,
    /// The chat, when nobody has reported yet.
    pub no_messages: String,
    /// Under a message of his: waiting for the agent to stop what it is doing, and the way to take it back.
    pub waiting_turn: String,
    pub take_back: String,
    /// Under a message of his the agent's tool holds on his computer until he lets it in there.
    pub held_there: String,
    /// Under his latest message: on its way, got there, and read (these words, then the time).
    pub sending: String,
    pub delivered: String,
    pub read_at: String,
    /// A long message, opened to all of what it wrote and closed again.
    pub show_all: String,
    pub show_less: String,
    /// The grid's button and menu item, each way.
    pub show_grid: String,
    pub show_chat: String,
}

#[uniffi::export]
pub fn desk_words() -> DeskWords {
    DeskWords {
        pair_command: "airband pair".into(),
        how_to_pair_before: "Run ".into(),
        how_to_pair_after: " on your computer, copy the link it prints, then paste it here.".into(),
        paste_link: "Paste link".into(),
        try_demo: "Try the demo".into(),
        connecting: "Connecting".into(),
        nobody_at_work: "No agents at work right now.".into(),
        no_messages: "No messages yet".into(),
        waiting_turn: "waiting its turn".into(),
        take_back: "take back".into(),
        held_there: "waiting on your computer".into(),
        sending: "sending".into(),
        delivered: "delivered".into(),
        read_at: "read".into(),
        show_all: "Show all".into(),
        show_less: "Show less".into(),
        show_grid: "Show Grid".into(),
        show_chat: "Show Chat".into(),
    }
}

/// How many agents wait on him, in a few words for a desktop's title and its icon's tooltip ("2 waiting on you").
/// Empty when none does.
#[uniffi::export]
pub fn waiting_words(count: u32) -> String {
    if count == 0 { String::new() } else { format!("{count} waiting on you") }
}
