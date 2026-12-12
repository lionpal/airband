//! `airband.radio/9` ([`SCHEMA`], read back to [`SPEAKS`]`.oldest`): what goes between the tower and a radio (the app on the phone, in the car, on a desk).
//!
//! The radio asks; the tower answers. All under `/v1/radio/`; every route, with the types it takes and gives,
//! is one [`wire::Endpoint`] in [`wire::at`]. Sent straight to the tower with
//! `Authorization: Bearer <token>`, or sealed and passed through a relay (`airband.relay/1`):
//! - `GET next`: held open up to 25 seconds. 200 with a [`Transmission`], or 200 with `null` when nothing is waiting.
//!   A transmission is words: the radio speaks them with the voice he chose on it. The tower makes no sound
//!   and hears none; what listens and what speaks are the radio's alone.
//! - `POST heard` [`Heard`]: that transmission was spoken to the end. `POST unheard` [`Unheard`]: it made no
//!   sound, and why.
//! - `POST utterance` [`Utterance`] → [`Outcome`]: what he said. Answered at once: the tower has it. What came
//!   of it arrives in the feed ([`Feed::answers`]), and asking again under the same id says the same.
//! - `POST ready`: the radio is free for the next transmission.
//! - `POST presence` [`Presence`]: whether the radio is on a call and whether the chat is in front of him.
//!   Said when either changes; every other request carries it too.
//!
//! Those are call mode: one transmission at a time, spoken. Chat mode reads the same messages as a feed:
//! - `GET feed?…` [`wire::FeedQuery`] → [`Feed`]: what was said, each cut to a line or two; all of it, one team's or
//!   one agent's.
//! - `GET message/<id>?form=detail|full` → [`wire::MessageText`]: the fuller spoken version, or exactly what the agent wrote;
//!   `part=asked` ([`Part::Asked`]): its line as a call reads it, who said it in front of the chat's words.
//! - `POST utterance` is also how chat sends: leading `@tags` say who it is for (`@shop2`, `@shop`, `@all`).
//! - `GET thread/<id>` → [`PeerThread`]: a conversation between agents on two of his computers, whole; a line that
//!   is one of its messages says which ([`Message::peer`]).
//! - Starting a new agent is `POST project` ([`NewProject`]), in a folder from `GET recent` or `POST folders`.
use serde::{Deserialize, Serialize};

mod asks;
mod feed;
mod thread;
pub mod contract;
pub mod rules;
mod versions;
pub mod tolerant;
pub mod wire;
pub use asks::*;
pub use feed::*;
pub use thread::*;
pub use versions::InVersion;

/// The versions of this protocol this build reads and answers in. A tower answers a radio in the version the
/// radio said; a radio speaks the newest version its tower reads (docs/protocols.md, "Compatibility").
pub const SPEAKS: crate::schema::Speaks = crate::schema::Speaks { name: "airband.radio", oldest: 8, newest: 9 };
/// What this build writes: [`SPEAKS`] at its newest.
pub const SCHEMA: &str = "airband.radio/9";

/// The radio protocol, for a [`crate::schema::Schema`] field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Protocol;
impl crate::schema::Versioned for Protocol {
    const SPEAKS: crate::schema::Speaks = SPEAKS;
}

/// Where every request of a radio's goes on the tower. A radio's token opens these and nothing else.
pub const PATH: &str = "/v1/radio/";
/// The header a radio names itself in, so each has its own place in a call. A radio paired by a secret (through
/// the relay, or straight to the tower sealed) is known by its pairing's relay channel and never by a name, and
/// sends nothing here. Only one that comes straight to the tower with the tower's token names itself here, and
/// a request of that kind that names no radio is refused.
pub const RADIO_HEADER: &str = "x-airband-radio";
/// The header the tower's own link puts on a radio's request to say how it came, by a word of the tower's own
/// (`relay`, `relay_kept`, `own_network`). Only the tower reads it.
pub const VIA_HEADER: &str = "x-airband-via";
/// The header a radio says where it stands in, as JSON ([`Presence`]). A radio that comes through the relay
/// says it inside the sealed request, and the relay link puts it here.
pub const PRESENCE_HEADER: &str = "x-airband-presence";
/// The header a radio says which version of this protocol it speaks in ([`SCHEMA`]), on every request it makes
/// straight to a tower. One that comes through the relay says it inside the sealed request (`Call.schema`), and
/// the relay link puts it here. A request that says another version, or none, is refused with
/// [`wire::Refusal::OtherVersion`].
pub const SCHEMA_HEADER: &str = "x-airband-schema";

/// How much a message deserves his attention. Deciding this is the tower's main job.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
    /// The agent is stopped until he answers or acts, or something broke that he must know now.
    /// Interrupts in call mode; flagged in chat.
    #[serde(rename = "needs-you")]
    NeedsYou,
    /// It finished a piece of work, or found or decided something he would want to know.
    #[serde(rename = "report")]
    Report,
    /// Progress chatter, an acknowledgement, a restatement: he would not miss it. Never spoken; shown
    /// dimmed in chat and still there in full if he looks.
    #[serde(rename = "fyi")]
    Fyi,
    /// It said what it would do next, or that it was carrying on, and then stopped: the work is not finished and
    /// nothing was asked of him. It needs a nudge, not an answer ("poke").
    #[serde(rename = "stalled")]
    Stalled,
    /// No model read it, so nothing says what it is. Shown as the agent wrote it and marked so; he is told of
    /// it as he is of a report, since nothing says it is routine.
    /// A kind a later tower knows and this build does not reads as this: shown as written, and told as a report.
    #[serde(rename = "unjudged", other)]
    Unjudged,
}

/// One thing an agent has to say.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Transmission {
    pub id: crate::ids::MessageId,
    /// The agent that said it, by id; empty for airband's own words.
    #[serde(default)]
    pub agent: crate::ids::AgentId,
    pub callsign: String,
    pub kind: Kind,
    /// The words to speak, callsign first.
    pub say: String,
    /// The line in `say` without who said it in front: the chat's very words. Empty from a tower older than this
    /// field.
    #[serde(default)]
    pub words: String,
    /// How many more are waiting behind this one.
    #[serde(default)]
    pub waiting: u32,
}

/// `POST heard`: that transmission was read out to him to the end.
#[derive(Debug, Serialize, Deserialize)]
pub struct Heard {
    pub id: crate::ids::MessageId,
}

/// `POST seen` (new in `airband.radio/9`): these lines of the chat are on screen in front of him. What that does
/// is the tower's to say ([`rules::seen_is_read`]); a radio says only what is on screen.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Seen {
    pub ids: Vec<crate::ids::MessageId>,
}

/// `POST unheard`: that transmission made no sound on this radio, and why, in words for the log. The tower keeps
/// it queued and hands this radio nothing more for a minute.
#[derive(Debug, Serialize, Deserialize)]
pub struct Unheard {
    pub id: crate::ids::MessageId,
    pub why: String,
}

#[derive(Default, Serialize, Deserialize)]
pub struct Utterance {
    pub text: String,
    /// Random, the same on every retry of this utterance: the tower takes each id once, and tells what came
    /// of it under this id.
    pub id: crate::ids::UtteranceId,
    /// The message this answers, when the radio knows: the transmission just spoken, or the chat line he
    /// replied to. With it the tower need not work out who it is for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub re: Option<crate::ids::MessageId>,
    /// The team whose room he was looking at when he said it, by the team's id. With it, and no tag, the tower
    /// chooses only among that team's agents (with `re`, when the agent that wrote that message has gone). Left
    /// out, it chooses among all of them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scope: Option<crate::ids::TeamId>,
    /// When this is a quick message: the two words on the button he tapped. `text` is then the whole
    /// instruction it stands for. The chat shows the label; the agent gets the text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// Files he attached, by the ids they were sent under (`POST attachment`). The agent is told where each is.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attachments: Vec<String>,
    /// Agents on his screen that this tower does not have: they are on another of his computers. With them the
    /// tower reads his words against everything he can see, and can answer that they are for one of these.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub others: Vec<Other>,
    /// The agents he addressed by picking them on his screen, by id. With these the tower reads nothing to
    /// find who it is for.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub to: Vec<crate::ids::AgentId>,
    /// What he did, when it was a button and not words. Words are never read as one of these: text is only
    /// ever what he said.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub act: Option<Act>,
    /// The question of the tower's this answers, by the id its reply gave it (`Reply::question`): the next
    /// thing he said to that computer after it asked. With it the tower reads these words as the answer, and
    /// without it they answer nothing it asked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answers: Option<crate::ids::QuestionId>,
    /// He said these words aloud: a model reads whether they ask the agent's tool to run one of its commands
    /// ("slash compact", "use the review skill"). Typed words say a command as the tool takes it, starting
    /// with `/`, and are passed on as they are.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub spoken: bool,
    /// The answers he picked of a message that takes several (`Message::multiple`), each by its place in the
    /// message's `options`; `re` names the message. `text` is their words together, which is what the chat
    /// shows and what a tower that does not read this passes on. Added within `airband.radio/9`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub picks: Vec<u32>,
    /// The agent whose message to him was the newest in the chat he was looking at when he began these words
    /// (his first keystroke in an empty box, or the moment the microphone opened), and that message. Messages
    /// that came while he wrote or spoke are not it. Sent only when the tower works out who his words are for (no
    /// tag, no `re`, nobody in `to`): it leans towards this agent unless his words name another or are plainly
    /// about something else. Added within `airband.radio/9`; a tower that does not read it reads his words as before.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub began_after: Option<BeganAfter>,
    /// The last lines of the chat he was looking at when he said these words, oldest first, each with who said
    /// it: what the tower reads his words against, across every computer his screen shows ("why does 142 still…"
    /// answers the agent that just told him about 142). Sent only with `began_after`'s conditions: no tag, no `re`,
    /// nobody in `to`. Added within `airband.radio/9`; without it the tower reads its own chat's last lines.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub recent: Vec<RecentLine>,
}

/// A line of the chat he was looking at, one of the last few before he spoke ([`Utterance::recent`]).
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecentLine {
    /// The agent that said it, by its id on the computer that has it. Nothing for his own line.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<crate::ids::AgentId>,
    /// He said it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub his: bool,
    /// For his own line: the agents it went to, by id.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub to: Vec<crate::ids::AgentId>,
    /// What his screen shows it saying, in its short form, up to a few hundred characters.
    pub said: String,
    /// How long before he spoke it was said, in seconds.
    #[serde(default)]
    pub ago: u64,
}

/// What a line says (his own words among them) is left out of its debug form: its length only.
impl std::fmt::Debug for RecentLine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RecentLine").field("agent", &self.agent).field("his", &self.his).field("to", &self.to).field("said", &crate::redact::Withheld(&self.said)).field("ago", &self.ago).finish()
    }
}

/// An agent's message to him, the newest before he began what he says ([`Utterance::began_after`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BeganAfter {
    pub message: crate::ids::MessageId,
    pub agent: crate::ids::AgentId,
}

/// His words, and the label of the button he tapped, are left out of its debug form: their length only.
impl std::fmt::Debug for Utterance {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        use crate::redact::Withheld;
        f.debug_struct("Utterance")
            .field("text", &Withheld(&self.text))
            .field("id", &self.id)
            .field("re", &self.re)
            .field("scope", &self.scope)
            .field("label", &self.label.as_deref().map(Withheld))
            .field("attachments", &self.attachments)
            .field("others", &self.others)
            .field("to", &self.to)
            .field("act", &self.act)
            .field("answers", &self.answers)
            .field("spoken", &self.spoken)
            .field("picks", &self.picks)
            .field("began_after", &self.began_after)
            .field("recent", &self.recent)
            .finish()
    }
}

/// Something he did with a button.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Act {
    /// Yes or no to the request for leave that `re` names. `text` is then only what the chat shows.
    Verdict {
        allow: bool,
        /// With `allow`: allow it from now on as its tool offered ([`Message::always`]), not only this once.
        /// Added within `airband.radio/9`; a tower from before it takes it as allowing this once.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        always: bool,
    },
    /// One of the controls the tower answers itself.
    Control { control: crate::routing::Control },
    /// Start a new agent.
    Launch(Launch),
    /// He tapped one of the answers the message `re` offered: which, by its place in the list. `text` is its
    /// words, which are what the agent gets.
    Option { index: u32 },
    /// He handed the question `re` back to the agent that asked it: it decides. The agent gets
    /// [`crate::routing::YOUR_CALL`]; `text` is only what the chat shows.
    YourCall,
}

/// A new agent to start: where, with what, and on what. Each is an id from a list the tower gave.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Launch {
    /// The team it joins, by the team's id on that computer.
    pub team: crate::ids::TeamId,
    /// The coding tool, by id. Nothing is the computer's usual one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort: Option<String>,
    /// What it should do, in his words. Empty for one that waits for his first message.
    #[serde(default)]
    pub task: String,
    /// What it is started with in place of his defaults (`crate::defaults`), by the setting's id in its tool's
    /// row: a value as the tool calls it, or nothing to pass nothing. A setting left out has his default. Added
    /// within `airband.radio/9`: an older tower leaves it out.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub settings: std::collections::BTreeMap<String, Option<String>>,
    /// The account it starts signed in as, by its id in `asks::Accounts` for its tool: that tool is switched to
    /// it first when it is not the one in use. Nothing starts it as whichever is in use. Added within
    /// `airband.radio/9`: an older tower leaves it out and starts it as the one in use.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account: Option<String>,
}

/// The task is in his words: its debug form says how long it is, never what it says.
impl std::fmt::Debug for Launch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Launch").field("team", &self.team).field("tool", &self.tool).field("model", &self.model).field("effort", &self.effort).field("task", &crate::redact::Withheld(&self.task)).field("settings", &self.settings).field("account", &self.account.as_ref().map(|_| "an account")).finish()
    }
}

/// Where something he said stands with the tower.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum Outcome {
    /// This is what came of it.
    Answered { reply: Reply },
    /// The tower would not take it. Nothing was done with it.
    Rejected { why: Rejected },
    /// The tower has it, written down under its id, and is working out what to do with it. Nothing waits on
    /// that: what comes of it arrives in the feed. A state a later tower knows and this build does not reads as
    /// this: what came of it is still to come.
    #[serde(other)]
    Taken,
}

/// Why the tower would not take something he said.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Rejected {
    /// It was left with the relay more than a week ago: too late to act on.
    TooOld,
}

/// What came of one thing he said, as the feed tells the radio that said it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Settled {
    /// The utterance's id.
    pub id: crate::ids::UtteranceId,
    #[serde(flatten)]
    pub outcome: Outcome,
}

/// Whether a radio is there, as the radio itself says. The tower infers none of this.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Presence {
    /// He has reading aloud on: the radio takes transmissions and speaks them.
    #[serde(default)]
    pub on_call: bool,
    /// The chat is in front of him: what the radio is sent, he sees.
    #[serde(default)]
    pub showing_chat: bool,
}

/// A quick message: something he says all the time, sent with one tap. The label is what the button says; the
/// text is the whole instruction the agent gets.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Quick {
    pub label: String,
    pub text: String,
}

/// The quick messages every tower offers. A tower adds his own after these (`quick` in its configuration).
pub fn quick_defaults() -> Vec<Quick> {
    [
        ("Screenshot", "Send me a picture of the result."),
        ("Test it", "Run the tests and fix what fails."),
        ("Double-check", "Verify it actually works before saying it's done."),
        ("Secure?", "Review what you changed for security problems and fix them."),
        ("Ship it", "Commit, push and deploy."),
        ("Status?", "What's done and what's left, in two sentences."),
    ]
    .into_iter()
    .map(|(label, text)| Quick { label: label.into(), text: text.into() })
    .collect()
}

/// How an utterance came out, as far as what the tower says back goes. One of three, never two.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "CameOnTheWire", into = "CameOnTheWire")]
pub enum Came {
    /// Not as he asked, or not whole: `say` tells him what happened, and a radio with a screen shows it.
    #[default]
    Told,
    /// What he asked was done, whole, and `say` only confirms it. A radio with a screen already shows it (his
    /// words are in the chat), so it does not show `say`.
    Done,
    /// It answered a request for leave that had ended already: nothing was allowed or refused, and `say` says so.
    RequestOver,
}

/// [`Came`] as the wire has always said it: two flags, at most one set.
#[derive(Serialize, Deserialize)]
struct CameOnTheWire {
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    done: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    request_over: bool,
}

impl TryFrom<CameOnTheWire> for Came {
    type Error = &'static str;
    fn try_from(w: CameOnTheWire) -> Result<Came, &'static str> {
        match (w.done, w.request_over) {
            (false, false) => Ok(Came::Told),
            (true, false) => Ok(Came::Done),
            (false, true) => Ok(Came::RequestOver),
            (true, true) => Err("an answer is not both done and over"),
        }
    }
}

impl From<Came> for CameOnTheWire {
    fn from(c: Came) -> CameOnTheWire {
        CameOnTheWire { done: c == Came::Done, request_over: c == Came::RequestOver }
    }
}

/// The tower's answer to an utterance.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Reply {
    /// Words to speak back ("Sent to shop two."); empty for nothing.
    #[serde(default)]
    pub say: String,
    /// How it came out, as far as `say` goes: done whole, a request for leave already over, or neither. On the
    /// wire as `done` and `request_over`, never both.
    #[serde(flatten)]
    pub came: Came,
    /// Open the microphone again after speaking.
    #[serde(default)]
    pub listen: bool,
    /// The tower could not tell who his words are for: the agents it could be, likeliest first. A radio with a
    /// screen offers them to tap; `say` asks the same thing in words for one without.
    /// By agent id; each is one this tower has, or one of the utterance's `others`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ask: Vec<crate::ids::AgentId>,
    /// The tower read his words as for every agent in `ask`, and he did not call on them together outright: it
    /// held them to check. A radio with a screen offers to send them to all of these, beside picking one.
    /// Added within `airband.radio/9`; a radio that does not read it offers `ask` one at a time.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub ask_all: bool,
    /// His words are for this agent, which another of his computers has (one of the utterance's `others`).
    /// Nothing was delivered: the radio sends them there.
    /// By the agent's id, as `others` gave it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub elsewhere: Option<crate::ids::AgentId>,
    /// The tower asked him something back ("Which project is that for?"): its id. The next thing he says to
    /// this computer carries it as `Utterance::answers`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub question: Option<crate::ids::QuestionId>,
    /// His words did not reach everyone they were for, and why. The radio keeps them, marked as not delivered,
    /// until he sends them again or lets them go. Nothing when they reached everyone, or were not words for
    /// agents (a control, an answer to a request for leave).
    /// Boxed: most answers have none, and every answer is moved about whole.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub undelivered: Option<Box<Undelivered>>,
    /// Agents whose tool took his words and has yet to say whether it lets them in: it may hold them at his
    /// computer for him to let in there, or turn them away. By id. The radio keeps the message until the tower
    /// answers the same utterance again with none of these left: then each is among `undelivered` or got it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pending: Vec<crate::ids::AgentId>,
    /// What he said answered this "Who is that for?" of the tower's (`question` of an earlier answer), and the
    /// words he was asked it about went with it: the radio lets go of them, kept as not delivered.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub settles: Option<crate::ids::QuestionId>,
    /// What came of it, as data: what `say` tells him in words. Nothing for an answer that only asks him
    /// something back (`ask`, `question`), hands his words to another computer (`elsewhere`) or is a control's.
    /// Boxed, as `undelivered` is.
    #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "crate::radio::tolerant::or_none")]
    pub effect: Option<Box<Effect>>,
    /// What he said answered a "Who is that for?" (`Utterance::answers`) whose words the tower no longer
    /// holds, and why: nothing was sent. Added within `airband.radio/9`; a radio that does not read it reads
    /// `say`.
    #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "crate::radio::tolerant::or_none")]
    pub stale_answer: Option<StaleAnswer>,
}

/// An answer to a "Who is that for?" that came after its words were no longer held.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StaleAnswer {
    /// The question it answered, by its id.
    pub question: crate::ids::QuestionId,
    pub why: Stale,
}

/// Why the words a "Who is that for?" held are no longer there to send.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stale {
    /// An earlier answer to it sent them on, to the agent it named (in the app, or from a notification).
    Sent,
    /// An earlier answer settled it without them: new words of his took their place, or a button did.
    LetGo,
    /// The tower holds nothing under that id: let go after newer questions, or the tower started again since.
    /// Whether they went is not known. A reason a later tower knows and this build does not reads as this.
    #[serde(other)]
    NotHeld,
}

/// What came of something he said, as data, for whatever reads the answer without reading `say`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "effect", rename_all = "snake_case")]
pub enum Effect {
    /// His words went to these agents, by id. Any he meant them for that they did not reach are in
    /// `Reply::undelivered`.
    Sent { to: Vec<String> },
    /// He answered a request for leave from here: it is allowed, or refused.
    Leave { allow: bool },
    /// He answered a question an agent's tool put to him: his answer went back to the tool.
    Answered,
    /// What he said to a request for leave neither allows nor refuses it: nothing was decided.
    NeedsYesOrNo,
    /// He asked the agents that had stopped to go on, and none had.
    NobodyStopped,
    /// A new agent is starting.
    Launching(Launching),
    /// No agent was started, and why.
    NotLaunched { why: NotLaunched },
}

/// A new agent that is starting.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Launching {
    /// The new session when the launcher returns its id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
    /// The team it starts in, by the name it is called.
    pub team: String,
    /// The model and the effort it was asked to run on, each by its tool's own id; nothing for the tool's own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort: Option<String>,
    /// It was given something to do. Without, it is there with nothing to do yet, waiting for his first word.
    pub task: bool,
}

/// Why no agent was started.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum NotLaunched {
    /// The folder the team works in is gone.
    FolderGone,
    /// Nothing on this computer starts an agent of the tool he named, or on the model or effort he named.
    NothingStarts,
    /// The way he chose of starting one cannot start this one.
    NotThatOne,
    /// What he named is offered under the same name more than once: which, he is asked.
    WhichOne,
    /// The way of starting it is no longer set up.
    NoLauncher,
    /// An agent started this way needs something to do from the start.
    NeedsTask,
    /// A model or an effort he named is not one this way of starting it offers: what he asked for, and what it
    /// can be (nothing when it offers none).
    NotOffered { setting: Setting, asked: String, can_be: Vec<String> },
    /// Its program did not start, or stopped with an error. The computer's log says why.
    DidNotStart,
    /// airband would not start it, for a reason of its own (no team to put it in). A reason a later tower knows
    /// and this build does not reads as this.
    #[serde(other)]
    Refused,
}

/// A setting an agent is started on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Setting {
    Model,
    Effort,
}

/// Why words of his for agents were not delivered.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "why", rename_all = "snake_case")]
pub enum Undelivered {
    /// These agents, each by id with why, did not get them. Any others they were for did, and the chat has them.
    Missed { missed: Vec<Missed> },
    /// No agent is running on this computer.
    NobodyRunning,
    /// Files that came with them had not arrived on this computer, or there were more than it takes at once.
    Files,
    /// They were to start a new agent in a team this computer no longer has, or whose folder is gone.
    TeamGone,
}

/// One agent words of his did not reach.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Missed {
    pub agent: crate::ids::AgentId,
    pub why: NotReachable,
}

/// Why an agent could not be given his words.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NotReachable {
    /// It was started in a way that gives airband nowhere to send it messages ([`Reach::NoWayIn`]).
    NoWayIn,
    /// It is not running any more.
    Gone,
    /// Its tool took them and then turned them away: held at his computer and not let in there (he said no, or
    /// nobody did in time), or refused or dropped by the session.
    TurnedAway,
    /// Its tool took them and was to say whether it let them in, and the tower restarted before it said: it is
    /// not known whether the agent has them.
    Untold,
    /// There is a way in, and handing them over that way failed. A reason a later tower knows and this build
    /// does not reads as this.
    #[serde(other)]
    Failed,
}

/// Whether his words can reach an agent, as its computer knows it now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Reach {
    /// airband has nowhere to send it messages. `take_over`: its computer can take it over (it ends where it
    /// runs and goes on run by airband), after which they reach it.
    NoWayIn { take_over: bool },
    /// They do. A way a later tower knows and this build does not reads as this: his words are sent, and its
    /// computer says what came of them.
    #[serde(other)]
    Reaches,
}

/// A take-over he asked for (`POST takeover`), as its computer knows it: under way, or failed and why. Once it
/// is done the agent is held ([`feed::RosterEntry::held`]) and this is gone.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TakingOver {
    /// Its terminal session is being ended and carried on by airband.
    Taking,
    /// It was not taken over, and why.
    Failed { why: TakeOverFailed },
}

/// The answer to `POST takeover`. A computer answers as soon as the take-over is under way: ending a terminal
/// session and carrying it on takes longer than a radio waits for an answer, so what came of it is said on the
/// roster ([`TakingOver`]). Read as `Done` by a radio from before this, and from a computer from before it as
/// `under_way: false`, which was an answer given once it was done.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TakeOverAnswer {
    /// It is under way, and the roster says how it ends.
    #[serde(default)]
    pub under_way: bool,
}

/// Why an agent was not taken over.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TakeOverFailed {
    /// It is no longer running.
    NotRunning,
    /// airband runs it already.
    AlreadyHeld,
    /// No launcher on that computer runs this tool's agents itself.
    NoLauncher { tool: String },
    /// Several launchers could carry it on and none is the usual one: it was left running.
    SeveralLaunchers { launchers: Vec<String> },
    /// The computer does not know which folder it is in.
    NoFolder,
    /// The computer cannot find it running.
    NoProcess,
    /// It is in the middle of something.
    Busy,
    /// No team could hold it, so it was left running in its terminal.
    NoTeam,
    /// It runs in a permission mode its launcher here cannot carry, or one its tool did not say: left running
    /// in its terminal, and why.
    NotInMode { why: String },
    /// Its terminal session did not end.
    DidNotEnd,
    /// Its terminal session ended, but it could not be carried on, with what went wrong.
    NotCarriedOn { why: String },
    /// It was carried on, but no team could hold it, so it was stopped.
    Stopped,
}

impl TakeOverFailed {
    /// In words for him.
    pub fn said(&self) -> String {
        match self {
            TakeOverFailed::NotRunning => "That agent is no longer running.".into(),
            TakeOverFailed::AlreadyHeld => "airband already runs this one.".into(),
            TakeOverFailed::NoLauncher { tool } => format!("No launcher here runs {tool} agents itself."),
            TakeOverFailed::SeveralLaunchers { launchers } => format!("Several launchers could run it ({}). Choose your usual one first.", rules::either(launchers)),
            TakeOverFailed::NoFolder => "airband does not know which folder it is in.".into(),
            TakeOverFailed::NoProcess => "airband cannot find it running. Close it in its terminal, then start it from here.".into(),
            TakeOverFailed::Busy => "It is in the middle of something. Take it over when it has stopped.".into(),
            TakeOverFailed::NoTeam => "airband has no team to put it in, so it stays in its terminal.".into(),
            TakeOverFailed::NotInMode { why } => why.clone(),
            TakeOverFailed::DidNotEnd => "It did not end in its terminal. Close it there, then try again.".into(),
            TakeOverFailed::NotCarriedOn { why } => format!("It ended in its terminal, but airband could not carry it on: {}", crate::prose::clip(why, 80)),
            TakeOverFailed::Stopped => "airband has no team to put it in, so it was stopped.".into(),
        }
    }
}

/// Which form of a message a radio asks for (`GET message/{id}`).
#[derive(Debug, Serialize, Deserialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Form {
    /// The whole message as it is read aloud, for the radio to read in its own voice.
    Spoken,
    /// The whole message as written.
    Full,
    /// What it holds that he should be able to read whole.
    Detail,
}

/// Which part of a spoken message.
#[derive(Debug, Serialize, Deserialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Part {
    /// Its line as a call reads it: who said it, then the chat's words and nothing else.
    Asked,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_this_build_writes_is_the_newest_version_it_reads() {
        assert_eq!(SCHEMA, SPEAKS.schema());
    }

    /// Every build of the app that is out, and the versions of this protocol each speaks
    /// (apps/apple/live-builds.json). A tower of this build talks to each, or it is not released: the release
    /// workflow checks the same (scripts/release-speaks.py) before anything is published.
    #[test]
    fn this_build_reads_a_version_every_live_app_build_speaks() {
        #[derive(serde::Deserialize)]
        struct Live {
            builds: Vec<Build>,
        }
        #[derive(serde::Deserialize)]
        struct Build {
            app: String,
            radio: crate::schema::Range,
        }
        let live: Live = serde_json::from_str(include_str!("../../../apps/apple/live-builds.json")).unwrap();
        assert!(!live.builds.is_empty());
        for b in live.builds {
            assert!(SPEAKS.common(b.radio).is_some(), "the app {} speaks {:?}, and this build reads none of it ({SPEAKS})", b.app, b.radio);
        }
        // and a phone of this build talks to a tower that speaks only the oldest of them
        assert!(SPEAKS.reads(SPEAKS.oldest));
    }

    #[test]
    fn an_agent_the_tower_does_not_say_in_full_is_not_read_and_a_kind_from_a_later_tower_is_unjudged() {
        // a kind a later tower knows and this build does not: read as one no model read, shown as written
        let t: Transmission = serde_json::from_str(r#"{"id":"a","callsign":"shop one","kind":"celebration","say":"x"}"#).unwrap();
        assert_eq!(t.kind, Kind::Unjudged);
        // an agent on the roster always has its team: one without is not made up
        let roster: Result<RosterEntry, _> = serde_json::from_str(r#"{"id":"a","callsign":{"project":"shop","number":"one"},"harness":"h","waiting":false,"state":"idle"}"#);
        assert!(roster.is_err());
        let roster: RosterEntry = serde_json::from_str(r#"{"id":"a","callsign":{"project":"shop","number":"one"},"team":"t1","harness":"h","waiting":false,"state":"idle","reach":{"kind":"no_way_in","take_over":true}}"#).unwrap();
        assert_eq!(roster.reach, Reach::NoWayIn { take_over: true });
        // whether his words reach it is always said: one that does not say is not read
        assert!(serde_json::from_str::<RosterEntry>(r#"{"id":"a","callsign":{"project":"shop","number":"one"},"team":"t1","harness":"h","waiting":false,"state":"idle"}"#).is_err());
        assert_eq!(roster.team, crate::ids::TeamId::new("t1"));
    }
    /// What is new in 9 is said to a radio of 9, and left out for one of 8, which has nothing for it; a tower
    /// of 8 that does not say it is read as not saying, never as a guess.
    #[test]
    fn whom_he_can_stop_and_what_reads_are_said_from_version_9_and_left_out_for_8() {
        let entry = r#"{"id":"a","callsign":{"project":"shop","number":"one"},"team":"t1","harness":"h","waiting":false,"state":"working","reach":{"kind":"reaches"}}"#;
        let from_8: RosterEntry = serde_json::from_str(entry).unwrap();
        assert_eq!(from_8.stops, None);
        let feed = Feed { roster: vec![RosterEntry { stops: Some(true), ..from_8 }], reading: Some(Reading::Offer(OfferName { provider: "p".into(), offer: "o".into() })), ..Feed::default() };
        let to_9 = serde_json::to_value(feed.clone().in_version(9)).unwrap();
        assert_eq!((&to_9["roster"][0]["stops"], &to_9["reading"]), (&serde_json::json!(true), &serde_json::json!({ "kind": "offer", "provider": "p", "offer": "o" })));
        let to_8 = serde_json::to_value(feed.in_version(8)).unwrap();
        assert!(to_8["roster"][0].get("stops").is_none() && to_8.get("reading").is_none(), "{to_8}");
        assert_eq!(serde_json::to_value(Reading::Nothing).unwrap(), serde_json::json!({ "kind": "nothing" }));
    }
    #[test]
    fn a_question_and_its_answer_are_one_typed_id_and_its_plain_string_on_the_wire() {
        let asked: Reply = serde_json::from_str(r#"{"say":"Which project?","question":"q1"}"#).unwrap();
        assert_eq!(asked.question, Some(crate::ids::QuestionId::new("q1")));
        let answer = Utterance { text: "shop".into(), answers: asked.question.clone(), ..Default::default() };
        let sent = serde_json::to_value(&answer).unwrap();
        assert_eq!(sent["answers"], "q1");
        assert_eq!(serde_json::from_value::<Utterance>(sent).unwrap().answers, asked.question);
        let other: Other = serde_json::from_str(r#"{"id":"a","callsign":"shop one","group":"shop","team":"t1"}"#).unwrap();
        assert_eq!(other.team, crate::ids::TeamId::new("t1"));
    }
    #[test]
    fn words_that_reached_nobody_are_said_so_by_kind_and_agent() {
        let reply = Reply { undelivered: Some(Box::new(Undelivered::Missed { missed: vec![Missed { agent: "a1".into(), why: NotReachable::NoWayIn }] })), ..Reply::default() };
        let sent = serde_json::to_value(&reply).unwrap();
        assert_eq!(sent["undelivered"], serde_json::json!({ "why": "missed", "missed": [{ "agent": "a1", "why": "no_way_in" }] }));
        assert_eq!(serde_json::from_value::<Reply>(sent).unwrap().undelivered, reply.undelivered);
        // an answer that says nothing of it reached everyone it was for
        assert_eq!(serde_json::from_str::<Reply>(r#"{"say":"Sent to shop two.","done":true}"#).unwrap().undelivered, None);
        assert_eq!(serde_json::to_value(Undelivered::NobodyRunning).unwrap(), serde_json::json!({ "why": "nobody_running" }));
    }
    #[test]
    fn team_choices_come_to_the_same_on_every_tower_whatever_order_they_are_told_in() {
        use crate::routing::TeamKey;
        let (shop, garden) = (TeamKey::Remote("github.com/him/shop".into()), TeamKey::Folder("work/garden".into()));
        let phone = |name: &str, at: u64| TeamChoices { teams: vec![TeamChoice { key: shop.clone(), name: Some(name.into()), colour: None, at }], moves: vec![TeamMove { from: garden.clone(), to: shop.clone(), agent: None, at }] };
        let (older, newer, same_moment) = (phone("store", 1), phone("front", 2), phone("shopfront", 2));
        let mut one = TeamChoices::default();
        let mut two = TeamChoices::default();
        for told in [older.clone(), newer.clone(), same_moment.clone()] {
            one.take(told);
        }
        for told in [same_moment, newer, older] {
            two.take(told);
        }
        assert_eq!(one, two);
        assert_eq!(one.name_of(&shop), Some("shopfront"), "at the same moment the greater counts");
        assert_eq!(one.move_of(&garden).map(|m| &m.to), Some(&shop));
        // what was kept before reads the same, and a tower that knows none of it reads `{}`
        assert_eq!(serde_json::from_str::<TeamChoices>("{}").unwrap(), TeamChoices::default());
        assert!(!format!("{one:?}").contains("shop"), "his words are not in its debug form");
        // only the newest are kept
        let mut many = TeamChoices::default();
        for at in 0..(TEAM_CHOICES_KEEP as u64 + 5) {
            many.name(TeamKey::Named(format!("t{at}")), "x".into(), at);
        }
        assert_eq!(many.teams.len(), TEAM_CHOICES_KEEP);
        assert!(many.name_of(&TeamKey::Named("t0".into())).is_none());
    }

    #[test]
    fn a_teams_name_and_colour_chosen_on_two_radios_are_both_kept_whatever_order_they_are_told_in() {
        use crate::routing::TeamKey;
        let shop = TeamKey::Remote("github.com/him/shop".into());
        let mut phone = TeamChoices::default();
        phone.name(shop.clone(), "store".into(), 1);
        let mut mac = TeamChoices::default();
        mac.colour(shop.clone(), 3, 2);
        let (mut one, mut two) = (TeamChoices::default(), TeamChoices::default());
        assert!(one.take(phone.clone()) && one.take(mac.clone()));
        assert!(two.take(mac) && two.take(phone));
        assert_eq!(one, two);
        assert_eq!((one.name_of(&shop), one.colour_of(&shop)), (Some("store"), Some(3)));
        // a later colour replaces the earlier and the name stays; the same told again changes nothing
        one.colour(shop.clone(), 5, 3);
        assert_eq!((one.name_of(&shop), one.colour_of(&shop)), (Some("store"), Some(5)));
        assert!(!one.clone().take(one.clone()));
        // a tower from before colours reads a choice that has one, and sends none back
        let old: serde_json::Value = serde_json::json!({ "teams": [{ "key": serde_json::to_value(&shop).unwrap(), "name": "store", "at": 1 }] });
        assert_eq!(serde_json::from_value::<TeamChoices>(old).unwrap().colour_of(&shop), None);
    }

    #[test]
    fn a_summary_brief_says_its_text_even_when_it_is_the_usual_one() {
        assert_eq!(serde_json::from_str::<SummaryBrief>(r#"{"text":null}"#).unwrap().text, None);
        assert_eq!(serde_json::from_str::<SummaryBrief>(r#"{"text":"Sir."}"#).unwrap().text.as_deref(), Some("Sir."));
        // a body that says nothing is not read as the usual text
        assert!(serde_json::from_str::<SummaryBrief>("{}").is_err());
    }
}
