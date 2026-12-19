//! Opened from a notification: the message it was about is shown at once, in the words the notification had,
//! while the app follows that computer's chat up to it; then the chat's own line takes its place, or the app
//! says why there is none. He is never left waiting on a computer that is not answering.
use super::*;

/// The message he opened the app from a notification for, until he looks somewhere else.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Opening {
    station: StationId,
    pub(super) message: String,
    /// The message's change count when the notification was sent.
    rev: u64,
    /// Where the notification said it belongs: its team's room and its agent, either empty when it had none.
    room: String,
    agent: String,
    /// Who it is from and what it says, as the notification showed them: what stands in for the chat's line
    /// until the chat has it. Empty when the host had no words to hand over.
    from: String,
    words: String,
    /// When he opened it, in milliseconds since 1970: where its stand-in sits in the chat.
    at: u64,
}

/// Where opening a message from a notification stands.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct DeskOpening {
    /// The message, by id: the feed has it under this id once it is [`OpeningState::Here`].
    pub message: String,
    pub state: OpeningState,
}

/// Where opening a message from a notification stands.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum OpeningState {
    /// This phone's copy of that computer's chat is older than the notification and the notification's words
    /// were not handed over: it is being followed up to it, and its computer is answering or not yet tried.
    CatchingUp,
    /// It is in the feed, as the chat has it or in the notification's words until it does: scroll to it and
    /// mark it.
    Here,
    /// It is not in the chat, and why, in words for him.
    Gone { why: OpeningGone, said: String },
}

/// Why a message opened from a notification is not in the chat.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum OpeningGone {
    /// The computer it came from is no longer paired with this phone.
    NotPaired,
    /// The chat has been followed past the notification and does not hold it: the computer has let it go.
    NotKept,
    /// Its computer is not answering, and there are no words of the notification's to show meanwhile. It is
    /// shown when the computer is back.
    OutOfReach,
}

impl OpeningGone {
    /// In words for him. `computer` is what the computer it came from is called.
    pub(crate) fn said(self, computer: &str) -> String {
        match self {
            OpeningGone::NotPaired => UNPAIRED.into(),
            OpeningGone::NotKept => "That message is no longer in the chat.".into(),
            OpeningGone::OutOfReach if computer.trim().is_empty() => "Can\u{2019}t reach your computer. The message shows when it is back.".into(),
            OpeningGone::OutOfReach => format!("Can\u{2019}t reach {computer}. The message shows when it is back."),
        }
    }
}

impl Opening {
    /// A message he found by searching, as one he opened: the chat is given it before this is set
    /// ([`Desk::open_found`]), so it is in view at once.
    pub(super) fn found(station: StationId, message: String, agent: String, at: u64) -> Opening {
        Opening { station, message, rev: 0, room: String::new(), agent, from: String::new(), words: String::new(), at }
    }
}

impl From<&crate::Arrived> for Opening {
    /// A notification that arrived while the app was away, as one he opened: in its words until the chat has it.
    fn from(a: &crate::Arrived) -> Opening {
        Opening { station: StationId::new(a.station.clone()), message: a.message.clone(), rev: a.rev, room: a.room.clone(), agent: a.agent.clone(), from: a.from.clone(), words: a.words.clone(), at: a.at }
    }
}

/// The messages the notifications that arrived while the app was away brought, each in its notification's words,
/// oldest first: those its computer's chat does not have yet and has not been followed past. Not the one he
/// opened from its notification, which stands in for itself.
pub(super) fn brought(state: &State, all: &[ChatMessage]) -> Vec<ChatMessage> {
    let mut brought: Vec<ChatMessage> = state.arrived.iter().filter(|a| state.opening.as_ref().is_none_or(|o| o.message != a.message)).filter_map(|a| stand_in(state, all, &Opening::from(a))).collect();
    brought.sort_by_key(|m| m.at);
    brought
}

/// Is the chat still to reach the notification, with the message not in it yet?
fn behind(state: &State, all: &[ChatMessage], o: &Opening) -> bool {
    let held = all.iter().any(|m| m.id == o.message && m.station.as_deref().is_none_or(|s| s == o.station.as_str()));
    !held && state.computer(&o.station).is_some_and(|c| c.radio.followed_to() < o.rev)
}

/// The message in the notification's words, to show until the chat has its own line for it: nothing once it
/// does, or once the chat has been followed past the notification, or when no words were handed over. A plain
/// line: its answers are offered by the chat's own, which is the one that knows whether they still stand.
pub(super) fn stand_in(state: &State, all: &[ChatMessage], o: &Opening) -> Option<ChatMessage> {
    if o.words.trim().is_empty() || !behind(state, all, o) {
        return None;
    }
    let several = state.computers.len() > 1;
    let agent = state.everyone().into_iter().find(|a| a.id == o.agent);
    let room = agent.map_or_else(|| o.room.clone(), |a| a.room.clone());
    let m = ChatMessage {
        seq: u64::MAX,
        id: o.message.clone(),
        at: o.at,
        from: if o.from.is_empty() { agent.map(|a| a.callsign.clone()).unwrap_or_default() } else { o.from.clone() },
        his: false,
        group: agent.map(|a| a.group.clone()).unwrap_or_default(),
        team: agent.map(|a| a.team.clone()).unwrap_or_default(),
        colour: state.colours.of(&room),
        room,
        to: Vec::new(),
        to_agents: Vec::new(),
        needs_you: false,
        fyi: false,
        stalled: false,
        marks: Vec::new(),
        text: o.words.clone(),
        long: false,
        queued: false,
        held_there: false,
        seen: None,
        options: Vec::new(),
        recommended: None,
        multiple: false,
        permission: false,
        always: None,
        pictures: Vec::new(),
        files: Vec::new(),
        links: Vec::new(),
        agent: Some(o.agent.clone()).filter(|a| !a.is_empty()),
        station: several.then(|| o.station.to_string()),
        computer_name: several.then(|| state.computer_name(&o.station)),
        open: false,
        badge: agent.map(|a| a.badge.clone()).unwrap_or_default(),
        read: None,
        own_session: false,
        answer_apart: false,
        news: false,
        sending: false,
        peer: None,
        writer: ChatWho::default(),
        reader: None,
        starts: Fold::Folded,
        call: None,
        account: None,
    };
    // who said it, drawn as every other line's header is
    Some(ChatMessage { writer: m.said_by(agent.as_slice()), ..m })
}

/// Where opening stands, from what the phone holds: the computers paired, how far each one's chat has been
/// followed, and the messages it holds.
pub(super) fn opening_state(state: &State, all: &[ChatMessage], o: &Opening) -> DeskOpening {
    let gone = |why: OpeningGone| OpeningState::Gone { why, said: why.said(&state.computer_name(&o.station)) };
    let now = match state.computer(&o.station) {
        None => gone(OpeningGone::NotPaired),
        // the chat has it, however far it has been followed: he does not wait for more than the message
        Some(_) if all.iter().any(|m| m.id == o.message && m.station.as_deref().is_none_or(|s| s == o.station.as_str())) => OpeningState::Here,
        Some(c) if c.radio.followed_to() >= o.rev => gone(OpeningGone::NotKept),
        // still behind it: shown in the notification's words meanwhile
        Some(_) if !o.words.trim().is_empty() => OpeningState::Here,
        // nothing to show meanwhile: a computer that is not answering is said to be, and he is not left waiting
        Some(c) if c.tried && !c.online => gone(OpeningGone::OutOfReach),
        Some(_) => OpeningState::CatchingUp,
    };
    DeskOpening { message: o.message.clone(), state: now }
}

#[uniffi::export]
impl Desk {
    /// He opened the app from the notification for `message` (as [`OpenedNotice`] gave it: its computer, its
    /// change count, its team and agent, and who it is from and what it says, `from` and `words`). What he
    /// looks at becomes that agent, and [`DeskView::opening`] says where the message stands until he looks
    /// somewhere else ([`Desk::look`]) or lets it go ([`Desk::close_opening`]). Until the chat has the
    /// message it is in the feed in the notification's words. A chat that is behind the notification is asked
    /// for afresh, now: the request that was open when the app went away is dead and says so only much later.
    #[expect(clippy::too_many_arguments, reason = "what one notification carries, as the host has it")]
    pub fn open_message(&self, station: String, message: String, rev: u64, room: String, agent: String, from: String, words: String) {
        let station = StationId::new(station);
        let ask = {
            let mut state = self.shared.state.lock().unwrap();
            let made = state.focus.made.clone();
            // a notification names the room its team had before teams were keyed
            let looking = Some(room.clone()).filter(|r| !r.is_empty()).map(|r| state.room_now(&r).unwrap_or(r));
            state.focus = Focus { room: looking, agent: Some(agent.clone()).filter(|a| !a.is_empty()), made };
            let opening = Opening { station: station.clone(), message, rev, room, agent, from, words, at: airband_core::clock::now_ms() };
            let all = state.merged();
            let ask = behind(&state, &all, &opening);
            state.opening = Some(opening);
            // he is on that message now: one he had picked before is let go
            state.set_picked(None);
            ask
        };
        if ask {
            self.reconnect_these(vec![station]);
        }
        self.shared.host.changed();
    }
    /// What the notifications that arrived while the app was away said, as the notification extension kept it
    /// ([`crate::SharedFolder::arrived`]). Each message is in the feed at once, in its notification's words, until
    /// its computer's chat has it or has been followed past it: what needs him is on screen before any computer
    /// is asked. Call it as the app opens and each time it comes forward.
    pub fn arrived(&self, arrived: Vec<crate::Arrived>) {
        self.shared.state.lock().unwrap().arrived = arrived;
        self.shared.host.changed();
    }
    /// Done with the message opened from a notification: it is no longer marked.
    pub fn close_opening(&self) {
        self.shared.state.lock().unwrap().opening = None;
        self.shared.host.changed();
    }
}
