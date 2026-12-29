//! The chat as a tower gives it: its messages, the agents on the roster, what is waiting, and the notice that
//! wakes the phone.
use super::*;

/// Why something an agent said was not read out to him on a call.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Enum))]
#[serde(rename_all = "snake_case")]
pub enum NotRead {
    /// The judge found nothing in it for his ears.
    Routine,
    /// Its agent said something newer before he heard it.
    Superseded,
    /// It was waiting on him, and he has since spoken to its agent, or the agent has gone back to work.
    Answered,
    /// He let the question go.
    Dismissed,
    /// It was waiting on him, and its agent has gone.
    AgentGone,
    /// It was said long before he turned reading aloud on.
    Stale,
    /// The request for leave it put to him is over.
    PermissionEnded,
}

/// An agent on another of his computers, as his screen shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Other {
    /// The agent's id on the computer that has it: what the tower answers with when the words are for it.
    pub id: crate::ids::AgentId,
    pub callsign: String,
    pub group: String,
    /// Its team's id on the computer that has it: what is kept and sent about the team. `group` is only shown.
    pub team: crate::ids::TeamId,
    /// Its two characters, as that computer gave them.
    #[serde(default)]
    pub badge: String,
    /// The last thing it said, in its short form. Empty if it has said nothing.
    #[serde(default)]
    pub said: String,
    /// How long ago that was, in seconds.
    #[serde(default)]
    pub ago: u64,
}

/// A notification, as the tower seals it for the phone (`airband.relay/1`, direction "push"). Neither the relay
/// nor the push service can read it; the phone opens it and shows it. Everything the phone needs to show it and
/// to answer it is here, because the app may not be running.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Notice {
    /// The message's id: what an answer is sent as the answer to (`re`).
    pub id: String,
    /// The agent's callsign as a screen shows it, and its team.
    pub from: String,
    /// The agent's id, the same as in the roster.
    #[serde(default)]
    pub agent: Option<String>,
    /// Its two characters.
    #[serde(default)]
    pub badge: String,
    #[serde(default)]
    pub group: String,
    /// Its team's id on that computer. `group` is only shown.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub team: Option<crate::ids::TeamId>,
    /// What this computer is called.
    #[serde(default)]
    pub station: String,
    /// The short version of the message.
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<Kind>,
    /// Answers he can give with one tap.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<String>,
    /// It is a request for permission: the only answers are Allow, Deny, or his own words, which refuse it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub permission: bool,
    /// `text` is the opening of something longer. On a request for permission it means no Allow is offered from
    /// the lock screen: he reads all of what would run first.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub cut: bool,
    /// An agent is held, waiting on his answer to this: a request for leave, or a question put through its
    /// tool's own asking. Shown so it breaks through a focus he has on.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub holding: bool,
    /// The line's change count when this was sent: a phone opened from it has the line in this form once its
    /// chat is followed to here.
    pub rev: u64,
    /// When the tool stops waiting on it, in seconds since 1970, if the tool said. Past it the notification is
    /// worth nothing, and is not kept for a phone that is off.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub until: Option<u64>,
    /// It is the line's notification again, in the words the line has now (its summary, made after he was
    /// first woken with the message as written), and takes the place of the one shown under the same tag:
    /// quietly, with no sound, no banner and the screen left dark, and not at all once he has put that one
    /// away.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub replacing: bool,
    /// What its agent is doing as this is sent, as the roster says it. New in `airband.radio/9`: nothing from an
    /// older tower, and then it is not known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state: Option<super::AgentState>,
    /// The tower could not tell which agent words of his were for, and asks him ("Who is that for?"): the words,
    /// held on his computer until he says, and the agents they could be for. Then `id` is the id they are held
    /// under, and no agent's line is about it. Added within `airband.radio/9`: a phone that does not read it
    /// shows `text`, which asks the same in words.
    #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "crate::radio::tolerant::or_none")]
    pub who_for: Option<WhoFor>,
    /// How many of this computer's agents wait on him as this is sent (the roster's `asking`, archived ones
    /// left out): the phone adds it to the last count of each of his other computers for its icon badge. Added
    /// within `airband.radio/9`: nothing from an older tower, and then the badge is left as it is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asking: Option<u32>,
}

/// "Who is that for?" put to him in a notification. He answers it as he would in the app: an utterance with
/// `answers` set to `held`, `to` the one agent he picked, and no words. The tower sends the words it holds, once.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WhoFor {
    /// The id his words are held under: the question the tower asked him back (`Reply::question`).
    pub held: crate::ids::QuestionId,
    /// His words, as he said them, cut to fit when they are long (`cut`). What goes to the agent he picks is the
    /// whole of what the tower holds.
    pub words: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub cut: bool,
    /// The agents they could be for, in the order the tower ranks them: the likeliest first.
    pub candidates: Vec<Candidate>,
}

/// An agent his words could be for, as his screen shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Candidate {
    pub agent: crate::ids::AgentId,
    /// What it is called, as a screen shows it ("shop 2").
    pub name: String,
    /// Its two characters.
    pub badge: String,
    /// The computer that has it, by what that computer is called.
    pub computer: String,
}

/// What a sealed notification does on the phone. There is one notification per line, kept by the phone's
/// system under that line's tag ([`crate::relay::Keys::notice_tag`]). Once shown it stays in his notification
/// history: a line that stops being news (heard, read elsewhere, a newer line, his answer, the request over)
/// leaves its notification where it is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "act", rename_all = "snake_case")]
#[expect(clippy::large_enum_variant, reason = "made once for each notification and sealed as it is")]
pub enum Pushed {
    /// Show this line.
    Show { notice: Notice },
    /// Sent only by an older tower: the line with this id stopped being news, for this reason. A phone keeps
    /// the notification shown for it, and takes only the count.
    Withdraw {
        id: String,
        why: Withdrawn,
        /// How many of this computer's agents wait on him now, as on [`Notice::asking`]. Added within
        /// `airband.radio/9`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        asking: Option<u32>,
    },
    /// Fewer of this computer's agents wait on him than the phone's icon badge may show, and nothing else told it:
    /// how many wait now, as on [`Notice::asking`]. Nothing is shown for it; it reaches the app in the background
    /// (`PushRequest::quiet`). Added within `airband.radio/9`; a phone that does not read it leaves its badge.
    Count { asking: u32 },
}

impl Pushed {
    /// The line it is about: what it is kept under on the phone. Nothing for a count, which is about no line.
    pub fn line(&self) -> Option<&str> {
        match self {
            Pushed::Show { notice } => Some(&notice.id),
            Pushed::Withdraw { id, .. } => Some(id),
            Pushed::Count { .. } => None,
        }
    }
    /// How many of its computer's agents wait on him, as it says. Nothing from an older tower.
    pub fn asking(&self) -> Option<u32> {
        match self {
            Pushed::Show { notice } => notice.asking,
            Pushed::Withdraw { asking, .. } => *asking,
            Pushed::Count { asking } => Some(*asking),
        }
    }
}

/// Why a line stopped being news.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Enum))]
#[serde(tag = "why", rename_all = "snake_case")]
pub enum Withdrawn {
    /// He heard it read aloud.
    Heard,
    /// He had it on screen in the chat on another of his devices.
    Read,
    /// It left the queue of things to read him, for this reason (a newer line from its agent, his answer, the
    /// request being over, and the rest).
    NotRead { reason: NotRead },
}

/// What deserves a notification: a message that needs him, a report, or one no model read. Never chatter, a
/// stall, or his own words.
pub fn deserves_notice(kind: Option<Kind>) -> bool {
    matches!(kind, Some(Kind::NeedsYou | Kind::Report | Kind::Unjudged))
}
/// A message older than this when its short version is made is history, not news: no notification for it.
pub const NOTICE_STALE_MS: u64 = 15 * 60 * 1000;
/// The most characters of a message a notification shows. A request for leave longer than this is shown by its
/// opening, and offers no Allow: he opens it and reads all of what would run first.
pub const NOTICE_MOST: usize = 400;

/// How many bytes of a picture go in one part.
pub const PICTURE_PART: usize = 120 * 1024;

/// A picture that goes with a message: one the agent looked at or made for him. The tower holds a compressed
/// copy (JPEG, 4096 pixels at most on its long side); `picture/<id>` has it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Picture {
    pub id: String,
    pub width: u32,
    pub height: u32,
    /// How large the copy is, so a client can decide when to fetch it.
    pub bytes: u32,
    /// The picture is a video's first frame: the video itself, which `video/<id>` has. Nothing for a picture.
    /// New in `airband.radio/9`; left out by an older tower.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub video: Option<PictureVideo>,
}

/// A file with no picture to show (a PDF, a spreadsheet, a zip), that he attached or an agent sent him: what it is
/// called on his computer and how large it is. A client shows it as a chip in its line. Added within
/// `airband.radio/9`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SentFile {
    /// Its name as the tower keeps it, made safe: the name the agent was given.
    pub name: String,
    pub bytes: u64,
    /// For a file an agent sent him: its id on the tower, where `file/<id>` has it, in parts as a picture's are.
    /// Nothing for one he attached, which his phone has. Added within `airband.radio/9`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
}

/// The video a picture is the first frame of.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PictureVideo {
    /// Its id on the tower: `video/<id>` has it, in parts.
    pub id: String,
    /// How large it is.
    pub bytes: u64,
}

/// `GET picture/<id>?from=<byte>`: the next part of a picture's file. The radio asks again from `next` until
/// `done`. In parts because one sealed message through a relay has a size limit.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PicturePart {
    /// Base64.
    pub data: String,
    pub next: u32,
    pub done: bool,
    /// How long the whole file is, in bytes, so a radio that asked for the first part can ask for the rest
    /// several at once. Added within `airband.radio/9`; left out by an older tower, whose parts are asked for
    /// one after another.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub total: Option<u64>,
}

/// One line in the chat: something an agent said, cut down, or something he said.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Message {
    /// Position in the tower's log; pass the highest one seen as `after`.
    pub seq: u64,
    pub id: crate::ids::MessageId,
    /// Milliseconds since 1970.
    pub at: u64,
    /// What to show it as coming from: its sender's callsign as a screen shows it.
    pub from: String,
    /// Two characters for whoever said it, or for the one agent his message went to, while that agent is here.
    /// Empty once it has gone.
    #[serde(default)]
    pub badge: String,
    /// He said it. A client goes by this and never by what `from` reads.
    #[serde(default)]
    pub his: bool,
    /// What the team this belongs to is called, to show; empty for a message of his to several teams.
    pub group: String,
    /// That team's id on this computer: what views and colours go by. None when `group` is empty.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub team: Option<crate::ids::TeamId>,
    /// For his messages: the callsigns it went to, as a screen shows them.
    #[serde(default)]
    pub to: Vec<String>,
    /// For his messages: the ids of the agents it went to.
    #[serde(default)]
    pub to_agents: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<Kind>,
    /// The short version.
    pub text: String,
    /// There is more than `text` says: `message/<id>` has it.
    #[serde(default)]
    pub long: bool,
    /// Answers he can give with one tap, when the agent asked something he can answer by picking: short labels,
    /// in the order the agent put them (up to three from a message, up to four from a question its tool put). Sending one as an utterance with `re` set to this message answers it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<String>,
    /// Which of `options` the agent itself recommended, when it said so. Nothing otherwise: a client must not
    /// make one answer look preferred just because it is listed first.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recommended: Option<u32>,
    /// He may pick several of `options`, not just one: a question its tool put that takes several answers, while
    /// it still waits on him. A client lets him mark any of them and sends all he marked at once, as an utterance
    /// with `re` set to this message and `picks` their places. Added within `airband.radio/9`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub multiple: bool,
    /// The message holds something he asked to see or has to read whole before he can decide (a draft email, a
    /// plan, a list): what it is, in two or three words ("the refund email"). A client offers the whole message
    /// to read under that name. Nothing when a line is enough.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub read: Option<String>,
    /// The agent says it will take this answer only from him in its own session, not from a message passed on
    /// to it. For an agent the tower does not run, an answer from a radio is such a message: a client says so,
    /// and offers to take the agent over, after which his words reach it as his own.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub own_session: bool,
    /// For something he said: whether it is waiting, held at his computer, or did not go. On the wire as
    /// `queued`, `held_there` and `cancelled`, at most one of them.
    #[serde(flatten)]
    pub delivery: Delivery,
    /// For something he said: when the agent it went to took it in, in milliseconds since 1970, once that is
    /// known. An agent in the middle of something may not read a message for a long while after it is delivered.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seen: Option<u64>,
    /// This is a request for permission to do one thing, and its answer lets that thing happen on his computer.
    /// The only answers are the two given (allow, deny) or his own words, which refuse it and are passed on as
    /// the reason. A client must not offer a "do what you think best" answer on it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub permission: bool,
    /// With `permission`: its tool also offers to allow it from now on, without asking again, and this says what
    /// that would allow, in words that finish "Always allow …" ("commands that start with `npm test` in this
    /// project"). A client offers it as a third answer, sent as the verdict with `always`. Nothing when the tool
    /// offers no such answer. Added within `airband.radio/9`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub always: Option<String>,
    /// Pictures that go with it, the ones the agent meant him to see first.
    #[serde(default, skip_serializing_if = "Vec::is_empty", deserialize_with = "crate::radio::tolerant::list")]
    pub pictures: Vec<Picture>,
    /// The files that went with it that have no picture, each by its name and size: ones he attached to
    /// something he said, or ones an agent sent him (which carry an id to fetch them by). Added within
    /// `airband.radio/9`.
    #[serde(default, skip_serializing_if = "Vec::is_empty", deserialize_with = "crate::radio::tolerant::list")]
    pub files: Vec<SentFile>,
    /// The agent that said it: the same id as in the roster, and the same for as long as that agent runs.
    /// `from` is only what it is called, which can change and can later belong to another agent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<crate::ids::AgentId>,
    /// When this message last changed (its short version was made, its sender was renamed), as a count that
    /// only goes up. Pass the feed's `rev` back as `since` to get everything changed after it.
    #[serde(default)]
    pub rev: u64,
    /// The web addresses that go with it: ones the agent wrote, and things its tool said it made (an artifact,
    /// a pull request). The short version leaves them out, so a client shows each as a card.
    #[serde(default, skip_serializing_if = "Vec::is_empty", deserialize_with = "crate::radio::tolerant::list")]
    pub links: Vec<crate::links::Link>,
    /// It needs him and nothing has answered it yet: the agent is still stopped, he has not replied, and the
    /// agent has said nothing since. These are what an inbox shows, and what he is reminded of.
    #[serde(default)]
    pub open: bool,
    /// It was to be read out to him while he had reading aloud on, and was not: why. A client marks the line.
    #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "crate::radio::tolerant::or_none")]
    pub not_read: Option<NotRead>,
    /// It is news: something of an agent's that deserves a notification and is still to be heard. False from
    /// the moment it stops being news (heard, superseded, answered, let go, the request over, its agent gone),
    /// and the line is sent again with this false. Its notification stays on his phone.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub news: bool,
    /// What airband says about the agent in its own voice, with the tool's words after it: the agent is held at
    /// its keyboard, or its turn failed. `text` already starts with it; a client may mark the line.
    #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "crate::radio::tolerant::or_none")]
    pub note: Option<Note>,
    /// It is a message between agents on two of his computers: the conversation it is part of, which
    /// `thread/{id}` has whole, and the agent here it is about. New within `airband.radio/9`.
    #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "crate::radio::tolerant::or_none")]
    pub peer: Option<PeerLine>,
    /// The tower chose the original for the chat. The client opens the full message
    /// from the start when there is more than its plain line. New within `airband.radio/9`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub whole: bool,
    /// A request for leave that is no longer waiting on him: how it ended, typed. The line offers no answer
    /// (`options` empty, `permission` false, never `open`); a client draws it folded, as what was asked and how
    /// it ended, in its own words. `text` says the same in the tower's words, for a client that does not read
    /// this. New within `airband.radio/9`; left out by a tower from before it.
    #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "crate::radio::tolerant::or_none")]
    pub ended: Option<LeaveEnded>,
    /// It is a message between agents (or an answer) that carried files: who sent what to whom, a secret one
    /// marked. New within `airband.radio/9`; left out by a tower from before it.
    #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "crate::radio::tolerant::or_none")]
    pub transfer: Option<crate::peer::files::PeerTransfer>,
    /// It is the card that asks him to let one secret file go to another agent: which, from whom, to whom, and
    /// why. Its `permission`, options and answers are a request for leave's. New within `airband.radio/9`.
    #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "crate::radio::tolerant::or_none")]
    pub secret_send: Option<crate::peer::files::SecretSend>,
    /// The call a request for leave asks to make, typed, when its tool's row has no words for it: a client draws
    /// the call itself (`tool_call`), and `text` says it in the tower's words for a client that does not read
    /// this. Kept on the line once the request is over. New within `airband.radio/9`.
    #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "crate::radio::tolerant::or_none")]
    pub call: Option<crate::tool_call::ToolCall>,
    /// It tells him of a failure that is his account's (its usage limit, its sign-in, its bill), which switching
    /// to another account fixes: a client puts the accounts of the computer it came from a tap away. `text` says
    /// what went wrong. New within `airband.radio/9`; left out by a tower from before it.
    #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "crate::radio::tolerant::or_none")]
    pub account: Option<crate::failure::AccountProblem>,
}

/// A request for leave that is over, as its line carries it ([`Message::ended`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LeaveEnded {
    /// How it ended.
    pub how: RequestEnded,
    /// What it asked, as its line said while it waited, without the question at its end: "Wants to run `make`."
    pub asked: String,
    /// The kind of client he answered it on, when he answered it from one that said ([`RequestEnded::Allowed`],
    /// [`RequestEnded::Refused`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on: Option<crate::join::ClientKind>,
    /// The coding tool of the agent that asked, by its id in the catalogue (`claude-code`): where it was settled,
    /// or what stopped waiting. Empty when not known.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub harness: String,
}

/// How a request for leave ended. Every way is typed here, and nothing is read from the line's words. Waiting
/// never becomes a yes: only [`RequestEnded::Allowed`] is one, and only he gives it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RequestEnded {
    /// The harness stopped waiting for the phone: the agent asks at its own keyboard now.
    AtKeyboard,
    /// It was settled at the tool's own keyboard.
    SettledThere,
    /// The time the tool gave it ran out (its hook's wait), and the tool settled it itself.
    RanOut,
    /// The tool refused it itself, by its own rules, with nobody's answer.
    RefusedByTool,
    /// The tool could no longer be heard while it was on his phone; it is put to him again once it can be.
    ToolLost,
    /// The same agent asked something newer.
    Replaced,
    /// Nobody asked after it any more: the agent moved on (answered at the keyboard, or its hook ended).
    Gone,
    /// The agent that asked has ended.
    AgentGone,
    /// The tower started again while it waited, and no harness waits on anything asked before that.
    TowerRestarted,
    /// He allowed it, from a radio.
    Allowed,
    /// He refused it, from a radio.
    Refused,
    /// A way a later tower knows and this build does not: over, all the same.
    #[serde(other)]
    Other,
}

/// Something airband says about an agent in its own voice, never in the agent's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Note {
    /// The tool says the agent needs him at its keyboard.
    AtKeyboard,
    /// The tool says it asks him leave at its keyboard for something (with no word of what).
    LeaveAtKeyboard,
    /// The agent's turn failed and it stopped.
    TurnFailed,
    /// The tower moved the agent to this team, where its work belongs. The words are the name it had before.
    Moved,
}

impl Note {
    /// The line, with the tool's own words after it. The one place these words are written.
    pub fn said(self, text: &str) -> String {
        match self {
            Note::AtKeyboard | Note::LeaveAtKeyboard => format!("Needs you at the keyboard: {text}"),
            Note::TurnFailed => format!("Its turn failed, and it has stopped. {text}"),
            Note::Moved => format!("Moved here from {text}: what it is working on belongs to this team."),
        }
    }
}

/// What an agent is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentState {
    Working,
    /// It has a question open for him.
    Asking,
    /// It stopped without finishing or asking: a poke sets it going again.
    Stalled,
    /// It finished and reported. A state a later tower knows and this build does not reads as this: nothing
    /// for him to do about it.
    #[serde(other)]
    Idle,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RosterEntry {
    /// The agent's id: stable while it runs. What messages refer to.
    pub id: crate::ids::AgentId,
    /// What it is called, as its typed parts: its team's name, and what tells it from the others of its team
    /// (a number the tower handed out, or a name he gave it). Every form it is shown in is made from these.
    pub callsign: crate::routing::Callsign,
    /// Its team's id on this computer: what views, colours, moves and renames go by. The callsign's team name
    /// is only shown.
    pub team: crate::ids::TeamId,
    pub harness: String,
    /// Finished a turn and waiting on him.
    pub waiting: bool,
    /// What it is doing.
    pub state: AgentState,
    /// How many subagents it has running, when its harness reports them.
    #[serde(default)]
    pub subagents: u32,
    /// What it is doing right now, in a few words, while it is working and that is known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub doing: Option<String>,
    /// The tower runs this agent itself and holds its input, so what he says reaches it as his own words. One
    /// he started in a terminal of his own is reached as a message from outside, which it treats with more care.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub held: bool,
    /// It runs in a terminal of his: the tower types into its pane, or it is a session its tool started at its
    /// command line (for a tool whose sessions are listed only from there). False says nothing of where one
    /// runs that the tower does not run: another tool's session may be in that tool's own app.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub terminal: bool,
    /// He can end it from a phone: the tower runs it, or its tool has a way to put a session away.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub ends: bool,
    /// The model it runs on, as a person would say it ("Opus 4.7"), when its harness can tell.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// How hard it is set to think ("high"), when its harness has such a setting and can tell.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort: Option<String>,
    /// Whether his words can reach it.
    pub reach: crate::radio::Reach,
    /// Whether he can stop what it is doing from a radio (`POST stop`), by its computer's own rule
    /// ([`crate::radio::rules::stops`]). New in `airband.radio/9`: a tower that speaks only 8 does not say, and
    /// then it is not known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stops: Option<bool>,
    /// Whether he can give it back to a terminal of his own (`POST giveback`): airband runs it, and its tool's
    /// row says how it is carried on there with the settings it has. Not said by a tower from before it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gives_back: Option<bool>,
    /// How many times its tool has listed its commands and skills anew for its session: a radio that holds its
    /// list asks for it again when this changes (`GET commands`). Zero for a tool that lists them only when asked.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub commands: u64,
    /// Its task list, in order, when its tool keeps one: a radio shows how far along it is. Empty when there is
    /// none. A radio that does not know this field leaves it.
    #[serde(default, skip_serializing_if = "Vec::is_empty", deserialize_with = "crate::radio::tolerant::list")]
    pub tasks: Vec<crate::agent::Task>,
    /// A take-over he asked for that is under way, or the last one, when it failed. Nothing once it is done
    /// (the agent is then held), and nothing from a tower older than this field.
    #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "crate::radio::tolerant::or_none")]
    pub taking_over: Option<crate::radio::TakingOver>,
    /// How many times its settings have been changed from a radio: a radio that holds them asks for them again
    /// when this changes (`GET settings`). New in `airband.radio/9`.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub settings: u64,
    /// He put it away (`POST archive`): it is left out of the chat and its teams, and kept for him to find. One
    /// that ended is still listed while it is archived. New in `airband.radio/9`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub archived: bool,
    /// He hid it (`POST hide`): it is not followed at all. Nothing of it reaches a radio (its lines are left out, it
    /// is never read aloud or notified, his words are never guessed to be for it), what it asks him stays at its
    /// own keyboard, and it goes on running. Unlike `archived` it is not brought back when it asks him something,
    /// and never ended. Added within `airband.radio/9`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hidden: bool,
    /// He can give it a name of its own from a radio (`POST agent/rename`). Not said by a tower from before it,
    /// and then a radio offers no Rename.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub renames: Option<bool>,
    /// One it reaches that he can still take over from where it runs (`POST agent/take-over`): one with no way in
    /// says so in its `reach`. Not said by a tower from before it, and then a radio offers it only for those.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub takes_over: Option<bool>,
    /// Which project its team is, the same on every computer of his ([`crate::routing::TeamKey`]): a radio shows
    /// the agents of every computer whose teams have the same key in one room. New in `airband.radio/9`; not said
    /// by a tower from before it, and then its team is that computer's alone.
    #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "crate::radio::tolerant::or_none")]
    pub team_key: Option<crate::routing::TeamKey>,
    /// Which project the folder it was opened in is: what a radio names when he moves it, so every agent opened
    /// there goes where he put it ([`crate::radio::TeamMove`]). New in `airband.radio/9`, as `team_key` is.
    #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "crate::radio::tolerant::or_none")]
    pub folder_key: Option<crate::routing::TeamKey>,
    /// The colour he chose for its team (`POST team/colour`, or his choices, `POST teams`): a place in a radio's
    /// list of team colours, the same on every radio of his. Left out while he chose none, and by a tower from
    /// before it: a radio then colours the team as it chooses. Added within `airband.radio/9`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub team_colour: Option<u8>,
    /// When it was given the number it goes by, in milliseconds since 1970 by its computer's clock: given once,
    /// when it first appeared, and kept while it runs. Of two agents on his computers given one number before
    /// either knew of the other, the one that had it first keeps it ([`crate::radio::Taken`]). Nothing for an
    /// agent with a name of its own, and from a tower from before it. Added within `airband.radio/9`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub numbered_at: Option<u64>,
    /// The minute it or one of its helpers last worked, in milliseconds since 1970. The roster only
    /// changes once per minute for activity alone. Older towers omit it (added within airband.radio/9).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_at: Option<u64>,
    /// The agent in his memory it reports to, by name (`reports_to` in its file): what it would tell him goes to
    /// that one, and its lines come quietly, waking nothing. A radio may show it under that one. Nothing for one
    /// that reports to nobody, and from a tower from before it. Added within `airband.radio/9`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reports_to: Option<String>,
    /// The agent in his memory this session runs, by its name there (its file's `name`): what another agent's
    /// `reports_to` names, whatever this session is called. Nothing for a session that runs no agent defined in
    /// memory, and from a tower from before it. Added within `airband.radio/9`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub defined_as: Option<String>,
    /// The immutable charter id of the agent in memory this session runs ([`crate::engine::charter_id`]): stable
    /// across renames, restarts, and handoffs. Nothing for an ordinary session or from an older tower. Added
    /// within `airband.radio/9`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub defined_id: Option<String>,
    /// While this session is an open Agent Builder started from another chat, that source chat's id on this
    /// computer. Nothing once it becomes a defined agent or is closed, and from a tower from before it. Added
    /// within `airband.radio/9`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub builder_for: Option<String>,
    /// The tower runs it and has not started it since the tower itself started: its process ended with the
    /// computer's restart, or by itself. It is kept with its chat, and started when it is next spoken to or when
    /// he asks (`POST restart`). Added within `airband.radio/9`; a tower from before it starts every such agent
    /// as it starts.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub unstarted: bool,
    /// With `unstarted`: it was in the middle of a turn when its process ended. That turn is over; a radio
    /// offers it first among the ones to start. Added within `airband.radio/9`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub was_working: bool,
}

fn is_zero(n: &u64) -> bool {
    *n == 0
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Feed {
    /// The version of the radio protocol it is in: the one the radio asked in.
    pub schema: crate::schema::Schema<Protocol>,
    /// The log's change count as of this answer: pass it back as `since`. Lower than the one a client holds
    /// means the tower's log was reset, and the client should start again from nothing.
    #[serde(default)]
    pub rev: u64,
    #[serde(deserialize_with = "crate::radio::tolerant::list")]
    pub messages: Vec<Message>,
    #[serde(deserialize_with = "crate::radio::tolerant::list")]
    pub roster: Vec<RosterEntry>,
    /// The log's latest position, whether or not this scope had anything new.
    pub seq: u64,
    /// The quick messages to offer: the standard ones, then his own.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub quick: Vec<Quick>,
    /// What this tower's computer is called ("mini", "macbook"), for a client paired with more than one.
    #[serde(default)]
    pub station: String,
    /// The identifier of this tower's computer's model, as its system gives it: what the radio shows the
    /// computer's shape by. Empty when the system gives none.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub model: String,
    /// Addresses a radio may try to reach this tower at without the relay, when it is on the same network:
    /// `http://<address>:<port>`. A radio paired through a relay posts the same sealed request it would give
    /// the relay to `<address>/v1/sealed/<channel>` and gets the sealed answer back, so nothing on that network
    /// can read it or stand in for the tower. Empty when the tower offers none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub direct: Vec<String>,
    /// What reads the agents' messages on this tower and makes the short of them, by its provider's name for
    /// showing. Empty when nothing does.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub reads: String,
    /// Why what reads could not, the last time it was asked. Nothing while it works. Until it does again he
    /// gets each message as it was written.
    #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "crate::radio::tolerant::or_none")]
    pub reads_failed: Option<crate::providers::Trouble>,
    /// What reads, by its ids: what a radio tells by that what reads there has changed. New in
    /// `airband.radio/9`: a tower that speaks only 8 does not say, and then it is not known.
    #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "crate::radio::tolerant::or_none")]
    pub reading: Option<crate::radio::Reading>,
    /// The ids of every message that needs him and is still unanswered, whether or not it is in `messages`:
    /// the whole inbox, current as of this answer.
    #[serde(default)]
    pub open: Vec<String>,
    /// A number that changes whenever anything in `roster` does. Pass it back as `roster=` and a waiting
    /// `GET feed` also returns when the roster changes, not only when a message does.
    #[serde(default)]
    pub roster_rev: u64,
    /// What has come of things this radio said, since the change count it asked from: each under its
    /// utterance's id. One may be told more than once; a radio that has dealt with an id ignores it.
    #[serde(default, skip_serializing_if = "Vec::is_empty", deserialize_with = "crate::radio::tolerant::list")]
    pub answers: Vec<Settled>,
    /// The id of the chat this tower keeps, made once with the file it keeps it in. A radio that sees it change
    /// is following another chat than the one it holds lines of (the file was made again, or replaced), and
    /// starts again from nothing, as when `rev` goes back. Empty from a tower that does not say. 147 passes over
    /// it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub log: String,
    /// Added within `airband.radio/9`: agent teams (the engine that runs the agents defined in memory) run at
    /// this computer. Always sent by a tower of now, where they always run, for a phone that still reads it;
    /// left out by a tower from before them, or one where they were off.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub engine_on: bool,
    /// Added within `airband.radio/9`: how this computer's calls to each of his other computers linked to it go,
    /// one for each. Current as of this answer; a change in it alone does not end a waiting `GET feed`. Empty
    /// with no computer linked, and from a tower from before it.
    #[serde(default, skip_serializing_if = "Vec::is_empty", deserialize_with = "crate::radio::tolerant::list")]
    pub links: Vec<PeerLink>,
}

/// How this computer reaches another of his computers it is linked to: what the last call to it came to, and how
/// it went. Each computer says its own way out, so the way back is what the other computer's tower says.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PeerLink {
    /// The other computer, by the name this one knows it by (the one `list_agents` gives).
    pub computer: String,
    /// Whether the last call to it got through. Nothing before this tower has called it since it started.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reachable: Option<bool>,
    /// How the last call that got through went. Nothing when none has yet, and for a way this radio does not know.
    #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "crate::radio::tolerant::or_none")]
    pub way: Option<LinkWay>,
    /// When a call to it last got through, in ms since the epoch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ok_at: Option<u64>,
    /// Why the last call that did not get through did not, in words: kept after calls get through again, with
    /// `error_at`, so a link that comes and goes shows it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// When that was, in ms since the epoch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error_at: Option<u64>,
}

/// How a call to another computer went.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LinkWay {
    /// Straight to it, at an address of it on his own networks (home network, tailnet).
    Direct,
    /// Through the relay.
    Relay,
}

/// Where something he said stands on its way to the agents it is for. One of four, never two.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "DeliveryOnTheWire", into = "DeliveryOnTheWire")]
pub enum Delivery {
    /// Nothing holds it: it went, or it is not something he said.
    #[default]
    Free,
    /// Waiting its turn: the agent is in the middle of something, and the tower holds this until it stops. He
    /// can still take it back (`POST unsend`).
    Queued,
    /// The agent's tool holds it at his computer until he lets it in there.
    HeldThere,
    /// It did not go: he took it back before it was delivered, or the tool of every agent it was for turned it
    /// away. A radio stops showing it (one turned away is kept in its outbox as not delivered).
    Cancelled,
}

/// [`Delivery`] as the wire has always said it: three flags, at most one set.
#[derive(Serialize, Deserialize)]
struct DeliveryOnTheWire {
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    queued: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    held_there: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    cancelled: bool,
}

impl TryFrom<DeliveryOnTheWire> for Delivery {
    type Error = &'static str;
    fn try_from(w: DeliveryOnTheWire) -> Result<Delivery, &'static str> {
        match (w.queued, w.held_there, w.cancelled) {
            (false, false, false) => Ok(Delivery::Free),
            (true, false, false) => Ok(Delivery::Queued),
            (false, true, false) => Ok(Delivery::HeldThere),
            (false, false, true) => Ok(Delivery::Cancelled),
            _ => Err("a message is in one place on its way, not two"),
        }
    }
}

impl From<Delivery> for DeliveryOnTheWire {
    fn from(d: Delivery) -> DeliveryOnTheWire {
        DeliveryOnTheWire { queued: d == Delivery::Queued, held_there: d == Delivery::HeldThere, cancelled: d == Delivery::Cancelled }
    }
}
