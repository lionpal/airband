//! `airband.peer/1`: an agent on one of his computers asking an agent on another, through the two towers.
//!
//! His phone introduces his towers to each other: it already holds each one's pairing secret, so it is the one
//! thing both trust. For each pair it makes a fresh 32-byte secret and gives it to both towers over their sealed
//! radio channels (`POST /v1/radio/peer`, [`Change`]). Neither tower ever gets the phone's own secret for the
//! other, so a tower can never act as his phone.
//!
//! From the pair's secret come two relay channels, one toward each tower ([`crate::relay::Keys::derive_peer`],
//! salted with [`SCHEMA`], so a peer key can never open a radio's request). Each tower pulls the channel toward it
//! and calls the other's, as a radio calls. The relay passes them like any channel. Inside each sealed call is an
//! A2A 1.0 JSON-RPC request ([`a2a`]) on `POST /v1/peer/a2a`, or `GET /v1/peer/cards` for the other computer's
//! agents. A request a peer key opened reaches those two routes and nothing else: never a radio route, so never a
//! permission card, a setting, a launch or an install.
//!
//! What the asking agent's tower adds to every message is the teammate extension ([`Teammate`]): which computer
//! and agent asked, and the hop count. The hop is the tower's to say, from its own delivery records, never the
//! agent's ([`hop_after`]); past [`HOP_MOST`] nothing is sent. Each pair has its limits ([`Limits`]).
use crate::schema::Speaks;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

pub mod a2a;
pub mod files;
pub mod moving;

/// The versions of this protocol this build reads.
pub const SPEAKS: Speaks = Speaks { name: "airband.peer", oldest: 1, newest: 1 };
/// What this build writes.
pub const SCHEMA: &str = "airband.peer/1";
/// Every route a peer key opens is under this.
pub const PATH: &str = "/v1/peer/";
/// The version of A2A carried inside (`A2A-Version`).
pub const A2A_VERSION: &str = "1.0";
/// The A2A binding his towers declare (A2A §12 allows one of one's own): JSON-RPC inside a sealed call.
pub const BINDING: &str = "https://airband.dev/a2a/binding/peer/1";
/// The extension every message between his towers carries: who asked, and the hop.
pub const TEAMMATE: &str = "https://airband.dev/a2a/ext/teammate/v1";
/// The most hops a message may be from an agent acting on its own or for him.
pub const HOP_MOST: u8 = 3;
/// The most messages one thread may carry in one direction between two computers.
pub const THREAD_MOST: u32 = 20;
/// The most tasks on one other computer a tower follows at once, each by a call held open through the relay
/// until the task changes. Well under the calls a relay lets a channel have open at once, so a new message always
/// has room to go.
pub const FOLLOWING_MOST: usize = 8;

/// The peer protocol, for a [`crate::schema::Schema`] field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Protocol;
impl crate::schema::Versioned for Protocol {
    const SPEAKS: Speaks = SPEAKS;
}

/// One lifecycle action an agent may ask a tower to take on another agent (`manage_agent`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ManageAction {
    Stop,
    End,
    Archive,
    Unarchive,
    Hide,
    Unhide,
    Remove,
    Rename,
    Restart,
}

/// `POST /v1/peer/manage`: an agent on one computer asks another computer's tower to manage an agent there.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PeerManage {
    pub from: Teammate,
    pub agent: String,
    pub action: ManageAction,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

/// What came of a [`PeerManage`] or [`local::Manage`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "managed", rename_all = "snake_case")]
pub enum Managed {
    Done {
        agent: String,
        callsign: String,
        action: ManageAction,
    },
    Refused {
        why: String,
    },
}

/// The routes a peer key opens, one type each.
pub mod at {
    use crate::wire::Nothing;
    crate::wire::endpoints! {
        /// An A2A JSON-RPC request.
        A2a: Post "/v1/peer/a2a", Nothing, super::a2a::Request => super::a2a::Response;
        /// One card for each agent on this computer.
        Cards: Get "/v1/peer/cards", Nothing, Nothing => super::Cards;
        /// One part of a file this computer offered the one asking, with a message or an answer ([`super::files`]).
        File: Post "/v1/peer/file", Nothing, super::files::FilePartAsk => crate::radio::PicturePart;
        /// Manage an agent on this computer (stop, end, archive, hide, remove, rename, restart).
        Manage: Post "/v1/peer/manage", Nothing, super::PeerManage => super::Managed;
    }
}

/// Which of the two towers of a pair: the phone says which each is when it introduces them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    A,
    B,
}

impl Side {
    pub fn other(self) -> Side {
        match self {
            Side::A => Side::B,
            Side::B => Side::A,
        }
    }
    /// What the channel toward this side is derived under.
    pub fn label(self) -> &'static str {
        match self {
            Side::A => "toward a",
            Side::B => "toward b",
        }
    }
}

/// `POST /v1/radio/peer`: the phone introduces this computer to another, or ends that.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "change", rename_all = "snake_case")]
pub enum Change {
    /// His switch for messages between his computers (experimental, off until he turns it on): sent to each
    /// computer before any introduction, and again whenever he changes it. Off, a computer is introduced to
    /// nothing and answers no other.
    Switch { on: bool },
    /// The old switch for agents starting agents, from a radio before they always could: taken, and changes
    /// nothing.
    Starts { on: bool },
    /// His switch for giving sessions away (experimental, off until he turns it on): on, another of his computers
    /// may take one of this computer's agents and carry its session on there ([`moving`]). A tower that does not
    /// know it refuses it, and gives none away.
    Moves { on: bool },
    /// His switch for agent teams ([`crate::engine`]), from a phone of before they always ran: a tower of now
    /// takes it, on turning on messages between his computers as it always did, and off changing nothing. A
    /// tower older than the switch refuses it.
    Engine { on: bool },
    /// His switch for allowing every request for leave by itself (experimental, off until he turns it on): on,
    /// this computer answers each request that offers Allow with Allow as it comes, and those that already
    /// wait. A tower that does not know it refuses it, and goes on asking him.
    Approves { on: bool },
    /// His switch for leaving every question to the agent that asked it (experimental, off until he turns it
    /// on): on, this computer answers each question an agent asks him with [`crate::routing::YOUR_CALL`], as
    /// his YOLO button does. A request for leave is not a question. A tower that does not know it refuses it,
    /// and goes on asking him.
    YourCalls { on: bool },
    /// His switch for switching accounts automatically when a usage limit is hit (experimental, off until he
    /// turns it on): on, this computer switches to another saved account of the same coding tool once per
    /// exhaustion and resumes interrupted held agents. A tower that does not know it refuses it, and leaves
    /// account switching manual.
    AutoSwitchAccounts { on: bool },
    Introduce(Introduction),
    /// The pair this tower knows by [`pair_of`] is over: both its channels close.
    Stop { pair: String },
}

/// One computer introduced to another. The secret is never shown: not in a Debug form, a log or a screen.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Introduction {
    /// 32 random bytes as hex, made by the phone for this pair alone.
    pub secret: String,
    /// Which side of the pair this computer is.
    pub side: Side,
    /// What the other computer is called (its station).
    pub name: String,
    /// The relay the other computer pulls at, when it has one: calls to it go there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub relay: Option<String>,
}

impl std::fmt::Debug for Introduction {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Introduction").field("side", &self.side).field("name", &self.name).field("relay", &self.relay).finish_non_exhaustive()
    }
}

/// What both towers of a pair call it: made from its secret, and saying nothing of it. 16 hex characters.
/// What a phone tells each of two computers to introduce them: the same `secret` (made on the phone for these
/// two alone), a side each, and the other's name and the relay it pulls at. The first named is side A.
pub fn introductions(secret: &str, a: (&str, Option<String>), b: (&str, Option<String>)) -> (Change, Change) {
    let to = |side: Side, other: (&str, Option<String>)| Change::Introduce(Introduction { secret: secret.into(), side, name: other.0.into(), relay: other.1 });
    (to(Side::A, b.clone()), to(Side::B, a))
}

pub fn pair_of(secret_hex: &str) -> Option<String> {
    let secret = crate::encode::unhex(secret_hex.trim()).filter(|s| s.len() == 32)?;
    let mut out = [0u8; 8];
    hkdf::Hkdf::<sha2::Sha256>::new(Some(SCHEMA.as_bytes()), &secret).expand(b"pair", &mut out).expect("8 bytes is a valid length");
    Some(crate::encode::hex(&out))
}

/// How a new agent asked for by another agent (`start: true`) should start: which coding tool, model, effort
/// and name to give it, and whether the asking agent ran in its own tool's widest (bypass / full-access)
/// permission mode so the child inherits commensurate permissions. Every field is optional; older towers ignore it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StartOptions {
    /// Coding tool / harness id or name (e.g. `codex`, `claude-code`, `opencode`, `antigravity-cli`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool: Option<String>,
    /// Model id or display name (e.g. `gpt-5.4`, `opus`); omitted uses the user's default or the tool's latest.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// Reasoning effort (e.g. `low`, `medium`, `high`, `xhigh`, `max`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort: Option<String>,
    /// Name (callsign) to give the new agent so it is easy to identify and message again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Set by the asking agent's tower when the asking agent runs in its own tool's widest (bypass) permission
    /// mode. Never trusted from raw MCP input; the receiving tower maps it to the target tool's widest mode.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub bypass: bool,
}

impl StartOptions {
    pub fn is_empty(&self) -> bool {
        self.tool.is_none() && self.model.is_none() && self.effort.is_none() && self.name.is_none() && !self.bypass
    }
}

/// Who asked, on every message between his towers ([`TEAMMATE`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Teammate {
    /// The asking computer, by its station.
    pub computer: String,
    /// The asking agent's id there.
    pub agent: String,
    pub callsign: String,
    pub hop: u8,
    /// The session's identity, supplied by its tower from its own records.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub family: Option<Family>,
    /// The session the sender checked, when addressing a known agent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to_id: Option<String>,
    /// The agent asked for, as the asking agent named it (`<computer>/<agent>`'s second part).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<String>,
    /// The asking agent wants a new agent started in the team or folder `to` names, whether or not one is
    /// running there (`start_agent`). Started as any other start is: by his card, or by itself when he lets
    /// agents start agents. A tower that does not know it reads it as a message for that team.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub start: bool,
    /// Ask to interrupt this turn. Only a sender enabled by the user can do so.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub send_now: bool,
    /// Optional tool, model, effort, name and inherited permission level when `start` is true.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_as: Option<StartOptions>,
}

/// The hop of a message an agent sends: 1 on its own or for him, one more than the message that started its
/// turn when a peer's message did.
pub fn hop_after(turn_started_by: Option<u8>) -> u8 {
    turn_started_by.map_or(1, |h| h.saturating_add(1))
}

/// Whether a message of this hop may go.
pub fn hop_allowed(hop: u8) -> bool {
    (1..=HOP_MOST).contains(&hop)
}

/// Why a pair stopped carrying messages for now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Paused {
    /// This thread has carried [`THREAD_MOST`].
    Thread,
    /// Older towers can still return this refusal or have it saved in a task.
    Hour,
}

/// Each thread has its own count, so a busy pair can still start new conversations.
#[derive(Debug, Default, Clone)]
pub struct Limits {
    threads: HashMap<String, u32>,
}

impl Limits {
    /// Count one more message in `thread` unless it has reached its limit.
    pub fn admit(&mut self, thread: &str) -> Result<(), Paused> {
        let count = self.threads.entry(thread.to_string()).or_default();
        if *count >= THREAD_MOST {
            return Err(Paused::Thread);
        }
        *count += 1;
        Ok(())
    }
}

/// Why a message was not taken, as data: on a task's metadata under [`TEAMMATE`] ([`Note`]), and to the agent
/// that asked.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "refused", rename_all = "snake_case")]
pub enum Refused {
    /// Messages between his computers are turned off on one of them (`airband peers off`).
    Off,
    /// Send Now has not been enabled for this sender.
    CannotInterrupt,
    /// The message would be past [`HOP_MOST`].
    HopLimit { hop: u8 },
    /// A limit of the pair's was reached; he is asked whether to go on.
    Paused { why: Paused },
    /// No agent there answers to that name, and no team of that name to start one in.
    NoSuchAgent { names: Vec<String> },
    /// The address names the asking agent itself: an agent cannot send a message to its own session.
    SelfAddress,
    /// Several agents answer to that name.
    Several { names: Vec<String> },
    /// The tower here does not know which of its agents asked.
    UnknownSender,
    /// He stopped this thread.
    Stopped,
    /// No computer of that name is linked to this one.
    NoSuchComputer { names: Vec<String> },
    /// The other computer could not be reached.
    Unreachable,
    /// The other computer's airband does not speak this protocol.
    OtherVersion,
    /// He refused to start an agent there, or did not answer.
    NotStarted,
    /// The agent's tool turned the message away.
    TurnedAway,
    /// A file it names cannot go: which, as the agent named it, and why (`too_large`: past
    /// [`files::FILE_MOST`]). Nothing was sent.
    File { file: String, why: crate::agent::NotShared },
    /// Its files together are more than one message carries ([`files::TRANSFER_MOST`]): how many bytes they are,
    /// and the most. Nothing was sent.
    TooMuch { bytes: u64, most: u64 },
    /// It is a secret transfer (marked so, or naming a file from where his secrets live) and gives no reason for
    /// him to read on the card. Nothing was sent.
    NeedsReason,
    /// It has neither words nor files.
    Empty,
    /// He did not allow the secret transfer, or his card ran out first. Nothing was sent.
    NotApproved,
}

/// Where a task stands beyond its A2A state: why it was refused, or what it waits on. On its metadata under
/// [`TEAMMATE`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Note {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refused: Option<Refused>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub waiting: Option<Waiting>,
    /// The agent there that has it, by callsign, once it is known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
    #[serde(default)]
    pub hop: u8,
}

/// What a task that has not yet reached its agent waits on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Waiting {
    /// The agent's session holds outside messages for him at the keyboard: nothing counts it delivered until
    /// the session takes it.
    AtKeyboard,
    /// The agent is in the middle of a turn: it gets the message when that ends.
    Queued,
    /// The agent is not running: a card on his phone asks whether to start one.
    StartCard,
    /// It names a file from where his secrets live: a card on his phone asks whether that one may go, and nothing
    /// is sent until he answers.
    Approval,
}

/// `GET /v1/peer/cards`: this computer, and one card for each of its agents.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Cards {
    /// This computer's station.
    pub computer: String,
    pub agents: Vec<a2a::AgentCard>,
    /// Where this computer takes the pair's sealed calls straight, on his own networks (a private network's
    /// address, and his local network's with `airband lan`): the other computer tries these before the relay.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub direct: Vec<String>,
    /// Coding tools (harnesses) this computer can start new held agents on.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tools: Vec<String>,
    /// Teams (project folders) on this computer that new agents can be started in.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub teams: Vec<String>,
}

/// The named agent a session runs and the lead it reports to. A harness child
/// with a parent on the same computer is a worker even without a named lead.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Family {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub worker: bool,
}

/// What a card says of an agent beyond A2A's fields: on its capabilities, under [`TEAMMATE`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Card {
    /// Whether this agent may ask for Send Now. Absent on towers without this feature.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub can_interrupt: Option<bool>,
    pub agent: String,
    pub callsign: String,
    pub team: String,
    pub working: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub family: Option<Family>,
    /// Coding tool / harness running this agent (e.g. `claude-code`, `codex`, `opencode`, `antigravity-cli`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub harness: Option<String>,
    /// Current model, when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// Short 1-line role from the team's org config, when set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    /// Group name from the team's org config, when set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    /// Lead this agent reports to (from engine definition or team org), when set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reports_to: Option<String>,
}

impl Card {
    /// The A2A card for this agent on `computer` (its station) at `tower` (its id).
    pub fn a2a(&self, tower: &str) -> a2a::AgentCard {
        a2a::AgentCard {
            name: self.callsign.clone(),
            description: format!("An agent in {}.", self.team),
            supported_interfaces: vec![a2a::AgentInterface { url: format!("tower://{tower}"), protocol_binding: BINDING.into(), protocol_version: A2A_VERSION.into() }],
            version: SCHEMA.into(),
            capabilities: a2a::AgentCapabilities { streaming: false, push_notifications: false, extensions: vec![a2a::AgentExtension { uri: TEAMMATE.into(), description: None, required: true, params: Some(serde_json::to_value(self).expect("a card writes")) }] },
            default_input_modes: vec!["text/plain".into()],
            default_output_modes: vec!["text/plain".into()],
            skills: Vec::new(),
        }
    }
    /// What an A2A card of his towers' says of its agent.
    pub fn of(card: &a2a::AgentCard) -> Option<Card> {
        card.capabilities.extensions.iter().find(|e| e.uri == TEAMMATE).and_then(|e| e.params.clone()).and_then(|p| serde_json::from_value(p).ok())
    }
}

/// An agent on another computer, as an agent names it: `<computer>/<agent>`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Address {
    pub computer: String,
    pub agent: String,
}

impl Address {
    /// An agent named with no computer: the one agent of that name on any of his computers, this one among them.
    pub fn anywhere(agent: &str) -> Address {
        Address { computer: String::new(), agent: agent.trim().into() }
    }
    /// No computer is named ([`Address::anywhere`]).
    pub fn anywhere_at_all(&self) -> bool {
        self.computer.trim().is_empty()
    }
    /// `mac/airband`: a computer and an agent, each named, with one `/` between.
    pub fn parse(said: &str) -> Option<Address> {
        let (computer, agent) = said.split_once('/')?;
        let (computer, agent) = (computer.trim(), agent.trim());
        (!computer.is_empty() && !agent.is_empty() && !agent.contains('/')).then(|| Address { computer: computer.into(), agent: agent.into() })
    }
}

impl std::fmt::Display for Address {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.anywhere_at_all() { write!(f, "{}", self.agent) } else { write!(f, "{}/{}", self.computer, self.agent) }
    }
}

/// What an agent on this computer is asking with, to its own tower (`/v1/agent/send` and the rest).
pub mod local {
    use super::*;

    /// Which agent is asking, as the command it ran can tell: the id a holder gave it, the id a delivery command
    /// is run with, and the processes it runs under. The tower takes the first it knows, and refuses one it
    /// knows by none.
    #[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
    pub struct Sender {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub held: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub agent: Option<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub ancestors: Vec<u32>,
    }

    /// `POST /v1/agent/send`.
    #[derive(Clone, Serialize, Deserialize)]
    pub struct Send {
        pub from: Sender,
        pub to: Address,
        /// Its words: none when it carries files.
        #[serde(default)]
        pub text: String,
        /// The thread it goes on (A2A's `contextId`): a new one when not given.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub thread: Option<String>,
        /// Start a new agent in the team or folder `to` names, with `text` as its first message
        /// ([`super::Teammate::start`]).
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        pub start: bool,
        /// Ask to interrupt this turn. Only a sender enabled by the user can do so.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        pub send_now: bool,
        /// Optional tool, model, effort and name for a newly started agent (`start: true`).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub start_as: Option<StartOptions>,
        /// Files to go with it, each by its path on this computer, whole or from the agent's folder
        /// ([`super::files`]): up to [`crate::agent::SHARE_MOST`].
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub files: Vec<String>,
        /// Why a secret transfer must go: with it, the transfer waits for his approval on his phone; without, it
        /// is refused. Only his answer there lets it go.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub reason: Option<String>,
        /// The sending agent marks its files secret: the transfer is a secret one, as one that names a file from
        /// where his secrets live is, whatever the files are.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        pub secret: bool,
    }

    impl std::fmt::Debug for Send {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.debug_struct("Send").field("from", &self.from).field("to", &self.to).field("text", &crate::redact::Withheld(&self.text)).field("thread", &self.thread).field("start", &self.start).field("files", &self.files.len()).field("secret", &self.secret).finish()
        }
    }

    /// A task as the agent that asked sees it.
    #[derive(Clone, PartialEq, Serialize, Deserialize)]
    pub struct TaskView {
        /// Guidance for the caller, only when the user allows it to interrupt other agents.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub send_now_hint: Option<String>,
        pub id: String,
        pub to: Address,
        pub thread: String,
        pub state: a2a::TaskState,
        /// What the agent there answered, once it has.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub reply: Option<String>,
        #[serde(default)]
        pub note: Note,
        /// The files that came with the answer, where they were kept on this computer.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub files: Vec<String>,
    }

    impl std::fmt::Debug for TaskView {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.debug_struct("TaskView").field("id", &self.id).field("to", &self.to).field("state", &self.state).field("reply", &self.reply.as_deref().map(crate::redact::Withheld)).field("note", &self.note).finish()
        }
    }

    /// `GET /v1/agent/task/{id}`: held open up to `wait` seconds until the task changes.
    #[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
    pub struct TaskQuery {
        #[serde(default)]
        pub wait: u64,
    }

    /// `POST /v1/agent/manage`: an agent here asks to stop, end, archive, hide, remove, rename, or restart another agent.
    #[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
    pub struct Manage {
        pub from: Sender,
        pub to: Address,
        pub action: super::ManageAction,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub name: Option<String>,
    }

    /// `POST /v1/agent/mcp/call`: `airband mcp` proxies a tool call to the running tower so long-lived coding
    /// sessions automatically pick up new tools and fields after a tower update without restarting.
    #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
    pub struct McpCall {
        pub from: Sender,
        pub name: String,
        #[serde(default)]
        pub arguments: serde_json::Value,
    }

    /// `POST /v1/agent/mcp/claim`: a multi-conversation harness's pre-tool hook records which session is about
    /// to call an airband MCP tool under a shared daemon process so the matching `McpCall` resolves its sender.
    #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
    pub struct McpClaim {
        pub agent: String,
        #[serde(default)]
        pub ancestors: Vec<u32>,
        pub name: String,
        #[serde(default)]
        pub arguments: serde_json::Value,
    }

    /// The tower's answer to a proxied MCP tool call.
    #[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
    pub struct McpCalled {
        pub text: String,
        #[serde(default)]
        pub is_error: bool,
    }

    /// `POST /v1/agent/move`: bring a session here from another of his computers ([`super::moving`]).
    #[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
    pub struct Move {
        /// `<computer>/<agent>`: where it is, and which.
        pub from: Address,
        /// The work in its folder comes too: its branch and what is not yet committed.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        pub workspace: bool,
        /// The folder here to carry it on in, when he names one; else the copy of its project here.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub into: Option<String>,
    }

    /// What came of a [`Move`].
    #[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
    #[serde(tag = "moved", rename_all = "snake_case")]
    pub enum Moved {
        /// It runs here now, held by the tower, and has ended there.
        Here {
            agent: String,
            callsign: String,
            folder: String,
            /// What became of its work, in a sentence, when it came too.
            #[serde(default, skip_serializing_if = "Option::is_none")]
            work: Option<String>,
        },
        /// It did not move, and why, in a sentence for him. It is still where it was unless `ended` says.
        NotMoved {
            why: String,
            /// It had ended there by then: it is no longer running anywhere, and `why` says how to carry it on.
            #[serde(default, skip_serializing_if = "std::ops::Not::not")]
            ended: bool,
        },
    }

    /// `GET /v1/agent/peers` and `POST /v1/agent/agents`: this computer and the computers it is linked to, and
    /// their agents. This computer is first, marked [`Computer::here`]; the agent that asks is not among its agents.
    #[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
    pub struct Peers {
        /// Guidance for the caller, only when the user allows it to interrupt other agents.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub send_now_hint: Option<String>,
        /// Turned off here (`airband peers off`).
        pub off: bool,
        pub computers: Vec<Computer>,
    }

    #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
    pub struct Computer {
        pub name: String,
        /// It is this computer, the one the agent that asks runs on: a message to one of its agents is delivered
        /// here, by this computer's tower.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        pub here: bool,
        /// Its agents, when it answered.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub agents: Option<Vec<Card>>,
        /// Coding tools (harnesses) this computer can start new agents on.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub tools: Vec<String>,
        /// Teams on this computer that new agents can be started in.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub teams: Vec<String>,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_computers_are_told_one_secret_opposite_sides_and_each_others_name() {
        let secret = "ab".repeat(32);
        let (to_a, to_b) = introductions(&secret, ("mac", Some("https://r.one".into())), ("windows", None));
        let (Change::Introduce(a), Change::Introduce(b)) = (to_a, to_b) else { panic!("not introductions") };
        assert_eq!((a.side, a.name.as_str(), a.relay), (Side::A, "windows", None));
        assert_eq!((b.side, b.name.as_str(), b.relay.as_deref()), (Side::B, "mac", Some("https://r.one")));
        assert_eq!(pair_of(&a.secret), pair_of(&b.secret));
    }

    #[test]
    fn a_hop_is_one_on_its_own_and_one_more_in_a_turn_a_peer_started_and_three_is_the_most() {
        assert_eq!(hop_after(None), 1);
        assert_eq!(hop_after(Some(1)), 2);
        assert_eq!(hop_after(Some(3)), 4);
        assert!(hop_allowed(1) && hop_allowed(HOP_MOST));
        assert!(!hop_allowed(0) && !hop_allowed(HOP_MOST + 1) && !hop_allowed(hop_after(Some(HOP_MOST))));
        assert_eq!(hop_after(Some(u8::MAX)), u8::MAX);
    }

    #[test]
    fn only_the_thread_that_reaches_its_limit_is_paused() {
        let mut l = Limits::default();
        for n in 0..1_000 {
            let thread = format!("t{n}");
            for _ in 0..THREAD_MOST {
                l.admit(&thread).unwrap();
            }
            assert_eq!(l.admit(&thread), Err(Paused::Thread));
        }
        assert_eq!(l.admit("t0"), Err(Paused::Thread));
        assert_eq!(l.admit("new"), Ok(()));
    }

    #[test]
    fn an_older_towers_hourly_refusal_still_round_trips() {
        let saved = serde_json::json!({"refused": "paused", "why": "hour"});
        let refusal: Refused = serde_json::from_value(saved.clone()).unwrap();
        assert_eq!(refusal, Refused::Paused { why: Paused::Hour });
        assert_eq!(serde_json::to_value(refusal).unwrap(), saved);
    }

    #[test]
    fn a_pair_is_named_alike_at_both_ends_and_the_name_says_nothing_of_the_secret() {
        let secret = crate::relay::new_secret();
        let pair = pair_of(&secret).unwrap();
        assert_eq!(pair.len(), 16);
        assert_eq!(Some(pair.clone()), pair_of(&secret));
        assert!(!secret.contains(&pair));
        assert!(pair_of("abc").is_none());
    }

    #[test]
    fn an_introduction_never_shows_its_secret_and_reads_as_the_phone_writes_it() {
        let secret = crate::relay::new_secret();
        let intro = Change::Introduce(Introduction { secret: secret.clone(), side: Side::B, name: "mac".into(), relay: Some("https://relay.test".into()) });
        assert!(!format!("{intro:?}").contains(&secret));
        let written = serde_json::to_value(&intro).unwrap();
        assert_eq!((written["change"].as_str(), written["side"].as_str()), (Some("introduce"), Some("b")));
        assert_eq!(serde_json::from_value::<Change>(written).unwrap(), intro);
        assert_eq!(serde_json::from_str::<Change>(r#"{"change":"stop","pair":"0011"}"#).unwrap(), Change::Stop { pair: "0011".into() });
        assert_eq!(serde_json::to_value(Change::Starts { on: true }).unwrap(), serde_json::json!({ "change": "starts", "on": true }));
        assert_eq!(serde_json::from_str::<Change>(r#"{"change":"approves","on":true}"#).unwrap(), Change::Approves { on: true });
        assert_eq!(serde_json::from_str::<Change>(r#"{"change":"your_calls","on":true}"#).unwrap(), Change::YourCalls { on: true });
        assert_eq!(serde_json::from_str::<Change>(r#"{"change":"auto_switch_accounts","on":true}"#).unwrap(), Change::AutoSwitchAccounts { on: true });
    }

    #[test]
    fn a_request_to_start_an_agent_rides_with_the_teammate_and_an_ordinary_message_says_nothing_of_it() {
        let plain = Teammate { send_now: false, family: None, to_id: None, computer: "mac".into(), agent: "a1".into(), callsign: "airband one".into(), hop: 1, to: Some("airband".into()), start: false, start_as: None };
        let plain_json = serde_json::to_value(&plain).unwrap();
        assert!(plain_json.get("send_now").is_none());
        assert_eq!(serde_json::from_value::<Teammate>(plain_json.clone()).unwrap(), plain);
        assert!(plain_json.get("start").is_none() && plain_json.get("start_as").is_none(), "what an older tower reads, as before");
        let start = Teammate { start: true, start_as: Some(StartOptions { tool: Some("codex".into()), model: Some("gpt-5.4".into()), effort: Some("high".into()), name: Some("reviewer".into()), bypass: true }), ..plain };
        assert_eq!(serde_json::from_value::<Teammate>(serde_json::to_value(&start).unwrap()).unwrap(), start);
        let older: Teammate = serde_json::from_str(r#"{"computer":"mac","agent":"a1","callsign":"x","hop":1}"#).unwrap();
        assert!(!older.start && older.start_as.is_none());
    }

    #[test]
    fn an_address_is_a_computer_and_an_agent() {
        assert_eq!(Address::parse("mac/airband 2"), Some(Address { computer: "mac".into(), agent: "airband 2".into() }));
        for no in ["mac", "/airband", "mac/", "a/b/c", ""] {
            assert_eq!(Address::parse(no), None, "{no}");
        }
    }

    #[test]
    fn a_card_says_who_the_agent_is_and_is_read_back() {
        let c = Card { can_interrupt: None, family: None, agent: "a1".into(), callsign: "airband 2".into(), team: "airband".into(), working: true, harness: Some("codex".into()), model: Some("gpt-5.4".into()), role: None, group: None, reports_to: None };
        let card = c.a2a("0123");
        assert_eq!(card.supported_interfaces[0].protocol_binding, BINDING);
        assert_eq!(card.supported_interfaces[0].url, "tower://0123");
        assert_eq!(Card::of(&card), Some(c));
    }
}
