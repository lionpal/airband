//! `airband.agent/1`: what an agent's harness tells the tower, and how the tower can speak back to it.
//!
//! Its own protocol, versioned apart from the radio's: nothing here is a radio type, so a change to what a
//! radio is told ([`crate::radio::SPEAKS`]) never changes what an agent may say. What both carry is
//! [`crate::wire`]'s, and versioned with both. Its routes are [`at`].
//!
//! One JSON document per event, `POST /v1/agent/events`. An adapter is whatever turns a harness's own
//! notifications into these: `airband hook <tool>` does it for a coding tool with hooks; `airband report` does it from any
//! script. The adapters are the tower's own binary, so this is read as written: a `type` or `kind` the tower
//! does not have is refused, never skipped.
use serde::{Deserialize, Serialize};

/// The versions of this protocol this build reads.
pub const SPEAKS: crate::schema::Speaks = crate::schema::Speaks { name: "airband.agent", oldest: 1, newest: 1 };
/// What this build writes: [`SPEAKS`] at its newest.
pub const SCHEMA: &str = "airband.agent/1";

/// The agent protocol, for a [`crate::schema::Schema`] field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Protocol;
impl crate::schema::Versioned for Protocol {
    const SPEAKS: crate::schema::Speaks = SPEAKS;
}

pub use crate::wire::{Task, TaskStatus};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentEvent {
    /// The version it is in: one this build reads, or it is not read.
    pub schema: crate::schema::Schema<Protocol>,
    /// Random, made when the event is: a report sent again after a timeout is the same report, and the tower
    /// takes it once.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub id: String,
    pub agent: Agent,
    pub event: Event,
    /// How it came to be reported, when the reporter says. A tool that is heard two ways (its hooks and its
    /// own server) is heard through its hooks once they have reported, and this is how the tower knows they have.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub via: Option<Via>,
    /// When the event was made, in milliseconds since 1970. Lets the tower ignore stale progress events that
    /// arrive out of order after a turn has already ended.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<u64>,
}

impl AgentEvent {
    /// A new event of this agent's, with a fresh id.
    pub fn new(agent: Agent, event: Event) -> Self {
        AgentEvent {
            schema: crate::schema::Schema::newest(),
            id: crate::encode::random_hex(12),
            agent,
            event,
            via: None,
            at: Some(crate::clock::now_ms()),
        }
    }
    /// Reported this way.
    pub fn via(mut self, via: Via) -> Self {
        self.via = Some(via);
        self
    }
}

/// How an event came to be reported.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Via {
    /// The tool's own hook ran `airband hook`.
    Hook,
}

/// The key in an agent's `meta` for the title its tool made for its session by itself, from what was said in it
/// ("japanese"), when he gave it no name: what the tower calls it, in place of a number, until he names it.
pub const MADE_TITLE: &str = "made_title";

/// Who is reporting. Sent in full with every event, so the tower can restart without losing anyone.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Agent {
    /// Stable for the life of the agent's session; unique on this machine.
    pub id: String,
    /// Which coding tool runs it, by the id the tool's catalogue row gives it. For display and for adapters; the
    /// tower has no rules per tool.
    pub harness: String,
    /// The folder it works in. Its last part names the callsign unless `name` is given.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cwd: Option<String>,
    /// The spoken name to use instead of the folder's ("shop" → "Shop two").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// The name he gave this session in the harness itself ("shop 2", "warehouse removals"), when he gave
    /// one. The tower uses it as the callsign in place of a number handed out in order of arrival.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// The harness process; when it dies the agent is dropped. Without it the agent stays until it signs off.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pid: Option<u32>,
    /// How to get a message to it. Without one the agent can be heard but not answered.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deliver: Option<Deliver>,
    /// Anything else an adapter wants on record about the agent: its model, a branch, a ticket, what kind of
    /// agent it is. The tower keeps it and shows it; it has no rules about what is in it. This is where a new
    /// kind of agent puts what makes it different, without a new protocol version.
    #[serde(default, skip_serializing_if = "serde_json::Map::is_empty")]
    pub meta: serde_json::Map<String, serde_json::Value>,
}

/// A way to put text in front of an agent as its next instruction. Its debug form never shows a socket's token.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum Deliver {
    /// A socket on this machine that takes his words in the lines the agent's tool reads, after a line that
    /// shows `token` when it asks for one. What those lines are is the tool's adapter's to say: a tool whose
    /// adapter writes none cannot be reached this way.
    Socket {
        path: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        token: Option<String>,
        /// The folder in which a socket of the sender's own has to be for the session to say what came of each
        /// message ([`Came`]): held for him to let in at his computer, let in, or turned away. Each message
        /// names that socket, in the tool's own way. With none, the session says nothing back.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        replies: Option<String>,
    },
    /// Run a command with the message on its standard input. `AIRBAND_AGENT_ID` is set in its environment.
    Command { argv: Vec<String> },
    /// The tower started this agent and holds its input: his words are written there as his own turn, with
    /// nothing around them. Nothing else can reach it this way.
    Held,
    /// Type the message into a terminal and press Enter: works for any harness that runs in one. `terminal`
    /// is its row in `catalog/terminals/`, `pane` the pane there.
    Keys { terminal: String, pane: String },
    /// Through the agent's own tool, by whatever way that tool takes a turn of his into a session that is
    /// already open (its queue, its server). The tower's adapter for `name` knows how.
    Harness { name: String, session: String },
}

impl std::fmt::Debug for Deliver {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Deliver::Socket { path, token, replies } => f.debug_struct("Socket").field("path", path).field("token", &token.as_deref().map(crate::redact::Shown)).field("replies", replies).finish(),
            Deliver::Command { argv } => f.debug_struct("Command").field("argv", argv).finish(),
            Deliver::Held => f.write_str("Held"),
            Deliver::Keys { terminal, pane } => f.debug_struct("Keys").field("terminal", terminal).field("pane", pane).finish(),
            Deliver::Harness { name, session } => f.debug_struct("Harness").field("name", name).field("session", session).finish(),
        }
    }
}

/// Whether the harness stops the turn while it waits for an answer to a question.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QuestionBehavior {
    Blocking,
    Nonblocking,
}

/// A harness asks, on its agent's behalf, whether the agent may do something it needs permission for. Posted to
/// `/v1/agent/permission`; the answer is then fetched from `/v1/agent/permission/<id>`. The tower puts it to him
/// as a question with Allow and Deny, and never decides it itself.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PermissionAsk {
    /// The version it is in: one this build reads, or it is not read.
    pub schema: crate::schema::Schema<Protocol>,
    pub agent: Agent,
    /// What the agent wants to do, as words that finish "wants to …": "run `npm run deploy`". This is what he
    /// reads before he says yes, so it must say exactly what will happen, not a summary of it.
    pub what: String,
    /// Everything about the request, for when he wants to see all of it: the tool and its whole input.
    #[serde(default)]
    pub detail: String,
    /// Set when the agent is not asking leave to do something but asking him something, through a tool of its
    /// harness that would otherwise put the question on its own screen. It is put to him as a question, with
    /// these answers to tap if it offered any, and whatever he answers goes back as its reply: there is nothing
    /// to allow or deny.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub question: Option<Asked>,
    /// Older adapters omit this and are treated as waiting for the answer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub question_behavior: Option<QuestionBehavior>,
    /// When the tool stops waiting and settles the request itself, in seconds since 1970, if the tool says.
    /// Nothing when it waits for as long as it takes. Past it, an answer from him would do nothing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub until: Option<u64>,
    /// Where the tool writes down how the call this request is for came out, for a tool that also shows its own
    /// prompt meanwhile and can settle it there: the tower watches it, so a request settled at the tool is closed
    /// on the phone however the hook that asked ended. Nothing for a tool that writes no such record.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub settled_in: Option<CallRecord>,
    /// The call it asks leave to make, typed, when its tool's row has no words of its own for it: a radio draws
    /// the call itself (`tool_call`), and `what` and `detail` say it in words. Nothing for a call put in its row's
    /// words, and from an adapter from before this.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub call: Option<crate::tool_call::ToolCall>,
    /// Its tool also offers to allow it from now on without asking again: what that would allow, in words that
    /// finish "Always allow …". Nothing when the tool offers no such answer, and from an adapter from before this.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub always: Option<String>,
}

/// A tool call as its tool writes it down: the file it is written in, and the tool and input it was made with.
/// The record's shape is the tool's own, read by its adapter.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CallRecord {
    pub record: String,
    pub tool: String,
    pub input: serde_json::Value,
}

/// A question an agent put through its harness's own asking tool.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Asked {
    pub text: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub choices: Vec<String>,
    /// He may pick several of `choices`, not just one: all he picks go back as his answer.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub multiple: bool,
}

/// Where a request for leave stands, for the harness that asked.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Leave {
    /// No answer yet: ask again.
    Pending,
    /// His answer.
    Allow,
    Deny,
    /// It was not put to him, so the harness should ask in its own way at once: putting requests to him is
    /// turned off, no radio is there and no phone can be woken, the agent could not be put on the radio, or the
    /// time its tool gave was over before it came.
    Nobody,
    /// The tower no longer knows this request.
    #[default]
    Gone,
}

/// Where a permission request stands.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PermissionState {
    /// For asking again.
    #[serde(default)]
    pub id: String,
    pub state: Leave,
    /// With `deny`: his own words, if he gave a reason. The agent should be told them.
    #[serde(default)]
    pub message: String,
    /// With `pending`: how many seconds in all the harness should keep waiting before asking in its own way.
    #[serde(default)]
    pub wait_seconds: u64,
    /// With `deny`, for a question that takes several answers ([`Asked::multiple`]): the answers he picked, in
    /// the order the question offered them. `message` then says them together, for a harness that takes words.
    /// Empty when he answered in his own words.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub picked: Vec<String>,
    /// With `allow`: he allowed it from now on, as its tool offered ([`PermissionAsk::always`]).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub always: bool,
}

/// How a turn ended that ended with nothing said ([`Event::Stopped`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TurnEnded {
    /// An error ended it: the model's service refused or failed.
    Failed,
    /// He stopped it part way (Esc), or something acting for him did.
    Interrupted,
    /// The session was taken from under it: ended or moved on another device, or signed in to another account.
    Disconnected,
    /// Its record shows it ended, and its tool sent no word of that.
    Unsaid,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum Event {
    /// The agent exists. Any other event also checks it in.
    Checkin,
    /// It has been given something to do; whatever it last said is stale.
    Working,
    /// It finished a turn and this is what it wrote. `kind` is set only when the harness knows whether it is
    /// blocked; otherwise the tower works it out.
    Said {
        text: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        kind: Option<Attention>,
        /// The tool's own id for the turn this ends, when it has one. A tool that can be heard from two ways
        /// (its hooks and its server) says the same turn by both: the tower takes what a turn said once.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        turn: Option<String>,
    },
    /// It needs him at the keyboard (a permission prompt, a login): something a spoken reply cannot do.
    /// `leave` says the tool is asking leave there, as it says it: a request already put to him on the radio
    /// is not told of again.
    Notice {
        text: String,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        leave: bool,
    },
    /// It looked at a picture, or made one for him: a file on the tower's machine. The tower keeps a small copy
    /// and shows it with the next thing the agent says. `shown` means the agent meant him to see it (it sent
    /// him the file), not only that it looked at it itself.
    Picture {
        path: String,
        #[serde(default)]
        shown: bool,
    },
    /// Its tool made something that lives at a web address (it published an artifact), and says so itself:
    /// where it is, what it is called, and which kind of thing it is by the id of that kind's row
    /// (`links.rs`). The tower shows it with the next thing the agent says.
    Made {
        address: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        title: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        kind: Option<String>,
    },
    /// It started a subagent to do part of the work, or one of its subagents finished. For showing how much is
    /// going on under one agent; nothing is decided from it.
    Subagent {
        /// False when one starts, true when one finishes.
        #[serde(default)]
        done: bool,
        /// What the subagent was asked to do, in a few words.
        #[serde(default)]
        what: String,
    },
    /// How much work it set going in the background is still running, of the kinds that end by themselves (a
    /// helper agent): sent as a turn ends, and again as each finishes. Their running alone is not work: after its
    /// turn has ended it is at work only while a helper is heard from (one finishing, its record written).
    Helpers { running: u32 },
    /// What it is doing right now. A tool label is only shown while it works.
    Activity {
        #[serde(default)]
        text: String,
        /// The agent wrote this to the user on the way to its answer. Send false on tool
        /// labels so a receiver can distinguish those from older, unmarked activity.
        #[serde(default)]
        commentary: bool,
    },
    /// The model it is running on and how hard it is set to think, as a person would say them ("Opus 4.7",
    /// "high"). Shown beside its name. Sent when known and again when either changes.
    Model {
        #[serde(default)]
        name: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        effort: Option<String>,
    },
    /// Its turn is over and it wrote nothing: it was stopped, it had nothing to say, or the turn failed. It
    /// is waiting from now, like after anything it says. `why` is set when the turn failed, in the tool's own
    /// words, and he is told.
    Stopped {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        why: Option<String>,
        /// How it ended, when the harness knows: failed, stopped part way, taken away. Nothing from a harness
        /// that does not say, or from one older than this field.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        ended: Option<TurnEnded>,
        /// Why it failed, typed, when its tool says by a code its row names (`crate::failure`): what tells a
        /// failure that is the account's from any other. `why` is then the tool's own words, if it has any, and
        /// the tower makes his line from both. Nothing from a harness that does not say.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        failure: Option<crate::failure::Failure>,
        /// When the account's allowance comes back, as its tool's adapter read it from the tool's own words: a
        /// moment in seconds since 1970, or the tool's own short phrase ("3pm", "in 2 hours"). `why` is then
        /// the words with a moment taken out of them, and a phrase left in. Nothing when they do not say.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        resets: Option<crate::failure::Resets>,
    },
    /// The commands and skills its tool says this session takes, in the tool's own words: sent by a tool that
    /// lists them for a session (one held through the Agent Client Protocol), when it opens and again when the
    /// list changes. Each list replaces the one before.
    Commands { list: Vec<crate::commands::Listed> },
    /// Its task list changed, for a tool that keeps one (`TaskChange`). For showing how far along it is; nothing
    /// is decided from it.
    Tasks { change: TaskChange },
    /// It has taken in what the tower gave it under `receipt` (`airband_core::agent::Deliver::Held`): the
    /// messages that delivery carried are marked read. For a tool whose own record does not name the receipt.
    Took { receipt: String },
    /// It is gone.
    Signoff,
}

/// How much what an agent said deserves his attention, as its harness knows it: the agent protocol's own values,
/// spelled as they go on the wire. A value the radio protocol gains is not one an agent can say until this
/// protocol has it too.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Attention {
    /// It is stopped until he answers or acts.
    NeedsYou,
    /// It finished a piece of work, or found something he would want to know.
    Report,
    /// Chatter he would not miss.
    Fyi,
    /// It said what it would do next and stopped.
    Stalled,
    /// Nothing read it: shown as written.
    Unjudged,
}

impl From<Attention> for crate::radio::Kind {
    fn from(kind: Attention) -> Self {
        match kind {
            Attention::NeedsYou => crate::radio::Kind::NeedsYou,
            Attention::Report => crate::radio::Kind::Report,
            Attention::Fyi => crate::radio::Kind::Fyi,
            Attention::Stalled => crate::radio::Kind::Stalled,
            Attention::Unjudged => crate::radio::Kind::Unjudged,
        }
    }
}

/// `DELETE permission/{id}`: why the harness takes its request back.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WithdrawQuery {
    #[serde(default)]
    pub why: LeaveWithdrawn,
}

/// Why a request for leave is taken back before he answered it from the phone.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum LeaveWithdrawn {
    /// He did not answer in the time allowed: the tool asks at its own keyboard now.
    #[default]
    Unanswered,
    /// The tool says the request is settled already: answered at its keyboard, or refused by the tool itself.
    SettledThere,
    /// The time the tool gave the request ran out (its [`PermissionAsk::until`]): the tool
    /// settles it itself.
    RanOut,
    /// The tool settled it itself, by its own rules, with nobody's answer: refused it (Claude Code blocking a
    /// request at the end of its countdown, rather than hold up a session it takes for unattended).
    RefusedByTool,
    /// The tool could no longer be heard (its connection ended) while the request was on his phone: whether it
    /// still waits is not known, so it is put to him again once the tool can be heard.
    ToolLost,
}

/// `GET permission/{id}`: how many seconds to wait for his answer.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WaitQuery {
    #[serde(default)]
    pub wait: u64,
}

/// `POST share`: files an agent sends him on purpose, to see on his phone (the `send_to_user` tool of `airband
/// mcp`, and the files an agent driven over the Agent Client Protocol puts in what it says). Each is named by its
/// path on this computer: a whole path, or one from the agent's own folder. A picture is shown as one, a video
/// by its first frame and plays, and any other file is a chip he can open. With `caption` they go to him at once,
/// as a line of their own with those words; without, they go with the next thing the agent says.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Share {
    pub from: crate::peer::local::Sender,
    pub files: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub caption: Option<String>,
}

/// What came of a [`Share`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "said", rename_all = "snake_case")]
pub enum Shared {
    /// Taken: what became of each file, in the order given, and when what was taken reaches him.
    Taken { files: Vec<ShareOutcome>, goes: ShareGoes },
    /// The tower knows no agent by what the asker gave: nothing is sent.
    UnknownSender,
    /// Direct user messaging is disabled for this agent by its team org policy.
    Refused { why: String },
}

/// When the files that were taken reach him.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShareGoes {
    /// Now, in a line of their own.
    Now,
    /// With the next thing the agent says; in a line of their own if it says nothing for a while
    /// ([`SHARE_ALONE_AFTER_SECS`]) or ends its turn with nothing said.
    WithNextMessage,
    /// Nothing was taken.
    Nothing,
}

/// How long files sent with no caption wait for the agent's next words before they go to him alone.
pub const SHARE_ALONE_AFTER_SECS: u64 = 60;
/// The most files one [`Share`] takes.
pub const SHARE_MOST: usize = 8;

/// What became of one file of a [`Share`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "as", rename_all = "snake_case")]
pub enum ShareOutcome {
    /// Shown as a picture.
    Picture,
    /// Shown by its first frame, and plays.
    Video,
    /// Shown as a file he can open.
    File,
    /// Not sent, and why.
    Refused { why: NotShared },
}

/// Why a file was not sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NotShared {
    /// No file is there (or a path from the agent's folder, when its folder is not known).
    NotThere,
    /// It is where his keys and secrets live: a dotfile, a hidden folder in his home folder, his
    /// Library or AppData, or airband's own folder. Never sent, whoever asks.
    Private,
    /// Larger than a file he can be sent ([`crate::radio::rules::ATTACHMENT_MOST`]).
    TooLarge,
    /// More than one share takes ([`SHARE_MOST`]).
    TooMany,
    /// It is there and could not be read or kept.
    Unreadable,
}

/// The agent protocol's routes, one type each.
pub mod at {
    use super::*;
    use crate::wire::{Done, Nothing};

    crate::wire::endpoints! {
        /// An agent's reporter: one event.
        Events: Post "/v1/agent/events", Nothing, AgentEvent => Done;
        Permission: Post "/v1/agent/permission", Nothing, PermissionAsk => PermissionState;
        PermissionAnswer: Get "/v1/agent/permission/{id}", WaitQuery, Nothing => PermissionState;
        PermissionWithdraw: Delete "/v1/agent/permission/{id}", WithdrawQuery, Nothing => Done;
        /// A message for an agent on another of his computers ([`crate::peer`]): answered at once with its task.
        Send: Post "/v1/agent/send", Nothing, crate::peer::local::Send => crate::peer::local::TaskView;
        /// Is this local command running inside a session the tower knows, including by its process ancestry?
        Caller: Post "/v1/agent/caller", Nothing, crate::peer::local::Sender => bool;
        /// Is this session one the tower runs itself, or one an agent defined in memory runs in? Only those are
        /// given the engine's tools.
        Managed: Post "/v1/agent/managed", Nothing, crate::peer::local::Sender => bool;
        /// The computers this one is linked to, and their agents, with this computer's own first.
        Peers: Get "/v1/agent/peers", Nothing, Nothing => crate::peer::local::Peers;
        /// The same, as the agent that asks sees them: this computer's agents but itself.
        Agents: Post "/v1/agent/agents", Nothing, crate::peer::local::Sender => crate::peer::local::Peers;
        /// A task this computer's agents asked for: held open up to `wait` seconds until it changes.
        Task: Get "/v1/agent/task/{id}", crate::peer::local::TaskQuery, Nothing => crate::peer::local::TaskView;
        /// Cancel a task this computer's agents asked for.
        Cancel: Delete "/v1/agent/task/{id}", Nothing, Nothing => crate::peer::local::TaskView;
        /// Manage an agent on this computer or another linked computer.
        Manage: Post "/v1/agent/manage", Nothing, crate::peer::local::Manage => crate::peer::Managed;
        /// MCP `tools/list` served by the running tower so long-lived sessions pick up new tools after updates.
        McpTools: Post "/v1/agent/mcp/tools", Nothing, crate::peer::local::Sender => serde_json::Value;
        /// MCP `tools/call` executed by the running tower on behalf of the calling session.
        McpCall: Post "/v1/agent/mcp/call", Nothing, crate::peer::local::McpCall => crate::peer::local::McpCalled;
        /// A harness's pre-tool hook claims which session is about to invoke an MCP tool under a shared daemon.
        McpClaim: Post "/v1/agent/mcp/claim", Nothing, crate::peer::local::McpClaim => ();
        /// Bring a session here from another of his computers ([`crate::peer::moving`]).
        Move: Post "/v1/agent/move", Nothing, crate::peer::local::Move => crate::peer::local::Moved;
        /// Files an agent sends him on purpose ([`Share`]).
        Share: Post "/v1/agent/share", Nothing, super::Share => super::Shared;
        /// Files to go back with the answer an agent here is writing to another agent's task.
        AnswerFiles: Post "/v1/agent/answer-files", Nothing, crate::peer::files::AnswerFiles => crate::peer::files::AnswerTaken;
        /// An event published to every one of his computers ([`crate::engine`]).
        PublishEvent: Post "/v1/agent/event", Nothing, crate::engine::Publish => crate::engine::Published;
        /// Memory and the newest events searched.
        Recall: Post "/v1/agent/recall", Nothing, crate::engine::Recall => crate::engine::Recalled;
        /// The agents defined in memory, their triggers and runs, and the newest events.
        Engine: Get "/v1/agent/engine", Nothing, Nothing => crate::engine::EngineListed;
        /// An agent defined in memory run now.
        RunAgent: Post "/v1/agent/engine/run", Nothing, crate::engine::RunNow => crate::engine::Ran;
        /// An agent that manages others makes, changes or retires one that reports to it.
        SetWorker: Post "/v1/agent/engine/worker", Nothing, crate::engine::SetWorker => crate::engine::WorkerSet;
        /// An agent defined in memory whose job is done ends: its own session asks, or its lead.
        Finish: Post "/v1/agent/engine/finish", Nothing, crate::engine::Finish => crate::engine::WorkerSet;
        /// A question put to him on purpose, as a card; his answer comes back to the agent.
        Ask: Post "/v1/agent/ask", Nothing, crate::schedule::Ask => crate::schedule::Question;
        /// Where a question stands, and his answer.
        Asked: Get "/v1/agent/ask/{id}", Nothing, Nothing => crate::schedule::Question;
        /// Read or update a team's org and communication policy (writes require a top-level agent).
        TeamOrg: Post "/v1/agent/org", Nothing, crate::org::AgentOrgRequest => crate::org::AgentOrgAnswer;
        /// Settle a worker's pending question or approval request from its designated manager.
        Decide: Post "/v1/agent/decide", Nothing, crate::org::DecideRequest => crate::org::DecideAnswer;
    }
}

/// How an agent's task list changed, as its tool says: the whole list, or one task added, changed or taken off.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum TaskChange {
    /// The whole list, in order: it replaces what was known.
    All { tasks: Vec<Task> },
    /// One added at the end.
    Added { task: Task },
    /// One changed: what is given is new, what is not stays.
    Changed {
        id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        title: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        status: Option<TaskStatus>,
    },
    /// One taken off the list.
    Removed { id: String },
}

impl TaskChange {
    /// Which kind of change it is, for a log.
    fn op(&self) -> &'static str {
        match self {
            TaskChange::All { .. } => "all",
            TaskChange::Added { .. } => "added",
            TaskChange::Changed { .. } => "changed",
            TaskChange::Removed { .. } => "removed",
        }
    }

    /// The list after this change. A change to a task the list does not have changes nothing: the list as known
    /// stands until the tool says the whole of it again. One added with an id the list has already replaces it.
    pub fn apply(self, list: &mut Vec<Task>) {
        match self {
            TaskChange::All { tasks } => *list = tasks,
            TaskChange::Added { task } => match list.iter_mut().find(|t| t.id == task.id) {
                Some(was) => *was = task,
                None => list.push(task),
            },
            TaskChange::Changed { id, title, status } => {
                if let Some(t) = list.iter_mut().find(|t| t.id == id) {
                    if let Some(title) = title {
                        t.title = title;
                    }
                    if let Some(status) = status {
                        t.status = status;
                    }
                }
            }
            TaskChange::Removed { id } => list.retain(|t| t.id != id),
        }
    }
}

/// What it wrote and what it needs him for are words from his session: their debug form says how long they
/// are, never what they say. Every other kind is shown as it goes on the wire.
impl std::fmt::Debug for Event {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        use crate::redact::Withheld;
        match self {
            Event::Said { text, kind, turn } => f.debug_struct("Said").field("text", &Withheld(text)).field("kind", kind).field("turn", turn).finish(),
            Event::Activity { text, commentary } => f.debug_struct("Activity").field("text", &Withheld(text)).field("commentary", commentary).finish(),
            Event::Notice { text, leave } => f.debug_struct("Notice").field("text", &Withheld(text)).field("leave", leave).finish(),
            // the tasks' titles are the agent's words about his work: how many, never what
            Event::Tasks { change } => f.debug_struct("Tasks").field("op", &change.op()).finish(),
            other => f.write_str(&serde_json::to_string(other).map_err(|_| std::fmt::Error)?),
        }
    }
}

/// What came of a message his words went in, as the session it went to says afterwards
/// ([`Deliver::Socket::replies`]), whatever its tool's own words for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Came {
    /// It waits at his computer for him to let it in.
    Held,
    /// The session has it.
    Delivered,
    /// The session will never have it, and why.
    TurnedAway(TurnedAway),
}

/// Why a session will never have a message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TurnedAway {
    Denied,
    Expired,
    Refused,
    Dropped,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The tower lets a radio's token into the radio's path and no other (`tower::http::auth`): so every route a
    /// radio calls is under it, and no route of an agent's is. An agent's route can name a command for the tower
    /// to run; one put under the radio's path would be open to a radio.
    #[test]
    fn no_route_of_an_agents_is_under_the_radios_path_and_every_radio_route_is() {
        for (name, _, path) in at::ALL {
            assert!(!path.starts_with(crate::radio::PATH), "{name} is an agent's route under the radio's path: {path}");
        }
        for (name, _, path) in crate::radio::wire::at::ALL {
            assert!(path.starts_with(crate::radio::PATH), "{name} is a radio's route outside the radio's path: {path}");
        }
    }

    #[test]
    fn what_an_agent_may_say_is_the_agent_protocols_own_and_spelled_as_version_1_spells_it() {
        // matched whole: a value added here does not build until it is spelled here, and the radio's own values
        // are not this list
        for kind in [Attention::NeedsYou, Attention::Report, Attention::Fyi, Attention::Stalled, Attention::Unjudged] {
            let one = match kind {
                Attention::NeedsYou => "needs-you",
                Attention::Report => "report",
                Attention::Fyi => "fyi",
                Attention::Stalled => "stalled",
                Attention::Unjudged => "unjudged",
            };
            assert_eq!(serde_json::to_value(kind).unwrap(), one);
            // and each is the radio value of the same name
            assert_eq!(serde_json::to_value(crate::radio::Kind::from(kind)).unwrap(), one);
        }
        // the agent protocol's routes are its own table, under its own path
        assert!(at::ALL.iter().all(|(_, _, p)| p.starts_with("/v1/agent/")));
        assert!(crate::radio::wire::at::ALL.iter().all(|(_, _, p)| p.starts_with(crate::radio::PATH)));
    }

    #[test]
    fn a_task_list_is_kept_by_each_change_and_a_change_to_a_task_it_does_not_have_changes_nothing() {
        let task = |id: &str, title: &str, status| Task { id: id.into(), title: title.into(), status };
        let mut list = Vec::new();
        TaskChange::Added { task: task("1", "write a", TaskStatus::Todo) }.apply(&mut list);
        TaskChange::Added { task: task("2", "write b", TaskStatus::Todo) }.apply(&mut list);
        TaskChange::Changed { id: "1".into(), title: None, status: Some(TaskStatus::Done) }.apply(&mut list);
        TaskChange::Changed { id: "2".into(), title: Some("write bee".into()), status: Some(TaskStatus::Active) }.apply(&mut list);
        TaskChange::Changed { id: "9".into(), title: Some("not there".into()), status: Some(TaskStatus::Done) }.apply(&mut list);
        assert_eq!(list, [task("1", "write a", TaskStatus::Done), task("2", "write bee", TaskStatus::Active)]);
        TaskChange::Removed { id: "1".into() }.apply(&mut list);
        assert_eq!(list, [task("2", "write bee", TaskStatus::Active)]);
        TaskChange::All { tasks: vec![task("3", "c", TaskStatus::Todo)] }.apply(&mut list);
        assert_eq!(list, [task("3", "c", TaskStatus::Todo)]);
        // as it goes on the wire, and what is logged of it says no title
        let event = Event::Tasks { change: TaskChange::Changed { id: "3".into(), title: None, status: Some(TaskStatus::Done) } };
        assert_eq!(serde_json::to_string(&event).unwrap(), r#"{"type":"tasks","change":{"op":"changed","id":"3","status":"done"}}"#);
        let logged = format!("{:?}", Event::Tasks { change: TaskChange::All { tasks: vec![task("4", "rename the payroll export", TaskStatus::Todo)] } });
        assert!(!logged.contains("payroll"), "{logged}");
    }

    #[test]
    fn round_trips_and_refuses_a_kind_it_does_not_have() {
        let j = r#"{"schema":"airband.agent/1",
            "agent":{"id":"a1","harness":"some-tool","cwd":"/x/shop","deliver":{"kind":"keys","terminal":"tmux","pane":"%3"},"meta":{"model":"gpt-5","branch":"fix/retry"}},
            "event":{"type":"said","text":"Done.","kind":"report"}}"#;
        let e: AgentEvent = serde_json::from_str(j).unwrap();
        assert_eq!(e.agent.deliver, Some(Deliver::Keys { terminal: "tmux".into(), pane: "%3".into() }));
        assert_eq!(e.agent.meta["model"], "gpt-5");
        assert_eq!(e.event, Event::Said { text: "Done.".into(), kind: Some(Attention::Report), turn: None });
        for odd in [
            r#"{"schema":"airband.agent/1","agent":{"id":"a1","harness":"x","deliver":{"kind":"carrier-pigeon"}},"event":{"type":"checkin"}}"#,
            r#"{"schema":"airband.agent/1","agent":{"id":"a1","harness":"x"},"event":{"type":"molting"}}"#,
            r#"{"schema":"airband.agent/1","agent":{"id":"a1","harness":"x"},"event":{"type":"said","text":"Done.","kind":"celebration"}}"#,
            // a version this build does not read is not read
            r#"{"schema":"airband.agent/2","agent":{"id":"a1","harness":"x"},"event":{"type":"checkin"}}"#,
            r#"{"schema":"airband.radio/9","agent":{"id":"a1","harness":"x"},"event":{"type":"checkin"}}"#,
        ] {
            assert!(serde_json::from_str::<AgentEvent>(odd).is_err(), "{odd}");
        }
    }
}
