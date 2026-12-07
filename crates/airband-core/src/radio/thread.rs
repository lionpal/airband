//! A conversation between agents on two of his computers (`airband.peer/1`), as his phone shows it: a line in
//! the chat that is one of its messages says which conversation ([`PeerLine`]), and `GET thread/{id}` has all of
//! it ([`PeerThread`]). Both new within `airband.radio/9`.
use super::*;

/// What a line in the chat that is a message between agents on two computers carries: the conversation it is
/// part of, and the agent on this computer it is about.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PeerLine {
    /// The conversation (A2A's `contextId`): `thread/{id}` has all of it.
    pub thread: String,
    /// The agent on this computer that asked or was asked, by id, once one has it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<crate::ids::AgentId>,
    /// It is the answer that agent gave: its own line in the chat already says it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub own_answer: bool,
    /// That agent wrote it (it asked the other computer's agent), where otherwise it is the one written to. With
    /// `own_answer`, this is how a radio knows who a line is from by id: his answer to the line goes to its writer.
    /// Nothing from a computer whose airband is older.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub wrote: bool,
    /// The agent that wrote it, as typed parts: what a client draws the line's header from, never from `from`'s
    /// words. Nothing from a computer whose airband is older.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub writer: Option<PeerEnd>,
    /// The agent it was written to, likewise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reader: Option<PeerEnd>,
}

/// One end of a message between agents: the agent, and the computer it is on.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PeerEnd {
    /// The computer it is on, as the computer that made the line calls it.
    pub computer: String,
    /// What the agent is called there.
    pub agent: String,
    /// The agent's id on its own computer, when the computer that made the line knows it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<crate::ids::AgentId>,
    /// It is on the computer that made the line.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub here: bool,
    /// Its two characters, as that computer drew it when it made the line: what a client shows for an agent
    /// none of his computers has any more. Nothing for an agent on another computer, or from an older airband.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub badge: Option<String>,
    /// The colour he chose for its team, as `team_colour` in the roster then, likewise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub colour: Option<u8>,
}

impl PeerLine {
    /// Who it is from and to, in words: what a line's `from` says, for a notification or a screen reader. The
    /// one place these words are made; a client draws its header from [`Self::writer`] and [`Self::reader`].
    pub fn said(writer: &PeerEnd, reader: &PeerEnd) -> String {
        format!("{} · {} → {} · {}", writer.computer, writer.agent, reader.computer, reader.agent)
    }
}

/// `GET thread/{id}`: every message of one conversation this computer was part of, in the order they were
/// said. Refused `gone` when this computer has none of it (it was started again since).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PeerThread {
    pub id: String,
    #[serde(deserialize_with = "crate::radio::tolerant::list")]
    pub turns: Vec<PeerTurn>,
}

/// One message of a conversation: an agent asking another, or its answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PeerTurn {
    /// Its line in the chat (A2A's `messageId`), the same on both computers.
    pub id: crate::ids::MessageId,
    /// The task it asked for or answers (A2A's task id), the same on both computers.
    pub task: String,
    /// Milliseconds since 1970.
    pub at: u64,
    pub from: PeerParty,
    pub to: PeerParty,
    /// It is the answer to its task, not the asking.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub answer: bool,
    /// Its words, whole.
    pub text: String,
    /// Where its task stands now. A state a later tower knows and this build does not reads as under way.
    #[serde(deserialize_with = "under_way_if_not_known")]
    pub state: PeerState,
}

/// An agent in a conversation: the computer that has it and what it is called there.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct PeerParty {
    pub computer: String,
    pub agent: String,
}

/// A [`PeerState`], or [`PeerState::Working`] for one this build does not know. Read here rather than marked on
/// the enum: `#[serde(other)]` would have to move it to the end, and its order is part of the app's bindings.
fn under_way_if_not_known<'de, D: serde::Deserializer<'de>>(d: D) -> Result<PeerState, D::Error> {
    let said = serde_json::Value::deserialize(d)?;
    Ok(serde_json::from_value(said).unwrap_or(PeerState::Working))
}

/// Where a task between two computers stands, as his phone says it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Enum))]
#[serde(rename_all = "snake_case")]
pub enum PeerState {
    /// Sent, and not yet with the agent it is for (waiting for its turn to end, his yes to start it, or his
    /// keyboard).
    Waiting,
    /// The agent it is for has it.
    Working,
    /// The agent answered, or finished.
    Done,
    /// Its turn failed.
    Failed,
    /// Stopped before it ended: by the agent that asked, or by him.
    Stopped,
    /// Never taken: refused by the other computer's rules or turned away at its keyboard.
    TurnedDown,
}

impl From<crate::peer::a2a::TaskState> for PeerState {
    fn from(state: crate::peer::a2a::TaskState) -> Self {
        use crate::peer::a2a::TaskState;
        match state {
            TaskState::Submitted => PeerState::Waiting,
            TaskState::Working | TaskState::InputRequired | TaskState::AuthRequired => PeerState::Working,
            TaskState::Completed => PeerState::Done,
            TaskState::Failed => PeerState::Failed,
            TaskState::Canceled => PeerState::Stopped,
            TaskState::Rejected => PeerState::TurnedDown,
        }
    }
}
