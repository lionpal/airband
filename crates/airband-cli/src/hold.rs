//! `airband hold`: keeps one agent's program running, apart from the tower, and drives it.
//!
//! The tower starts one of these for each agent it runs itself, and then only ever talks to it through a
//! socket. So the agent does not end when the tower does: a tower that is updated or restarted finds the socket
//! again and carries on, and whatever the agent was in the middle of goes on undisturbed.
//!
//!   airband hold --sock <path> --cwd <folder> --id <agent id> --harness <tool> --by <lines|acp> [--model <name>] [--effort <name>] […] -- <program> [arguments...]
//!   airband hold --menu --cwd <folder> --id <id> --harness <tool> --by acp -- <program> [arguments...]: open a session only to print
//!   what it can be set to ([`Menu`]), then end it
//!
//! What the tower says to it is one JSON line a connection, answered with one line, the same whatever the program is ([`Tell`]): his
//! words for the agent, stop what you are doing, finish, and how are you. How that reaches the program is the
//! driver's business (`--by`, the two kinds a launcher's row can name, `airband_core::tools::Held`):
//!
//! - `lines`: the program reads one message a line on its standard input (`--line` is what a line looks like,
//!   `--stop` the line that stops it) and reports to the tower by itself.
//! - `acp`: the program speaks the Agent Client Protocol; `acp.rs` speaks it back and reports for the agent.
//!   The agent says what models and efforts it can be set to when its session opens. `--model` and `--effort`
//!   name the ones he asked for, and an agent that has no such one never starts.
//!
//! To "how are you" it answers where it has got to ([`State`]): still starting, ready, or failed and why, with
//! the last of what the program printed as an error. The tower tells him an agent is there only once it is.
//!
//! Every line either says, it says in `airband.hold/<n>` ([`HOLD`]), as its `schema` beside what it says. A holder
//! outlives the tower that started it, so the tower after an update talks to holders of the build before: a line
//! with no `schema` is from before versions, and has the shape of version 1. A holder told something in a version
//! it does not read answers [`Answer::OtherVersion`], saying which versions it reads and which side is older.
//!
//! What the two say to each other is here, the same on every system; the holder itself is in `holder.rs`. It
//! listens on a socket file only this user can open on unix, and on a named pipe only this account can open on
//! Windows.
pub(crate) const SIGN_IN: &str = "Sign in to the agent's tool on this computer, then retry. The tool requires authentication.";
pub(crate) const CHECK_ACCOUNT: &str = "Resume blocked. Check the approved folder, account and organization for this conversation.";
pub(crate) const WRONG_SESSION: &str = "Resume blocked. The tool returned a different conversation.";

mod holder;
pub(crate) use holder::{Held, Msg, SET_WAIT, run};

/// A tool may fail after the socket was ready and before its first hook.
/// Only the holder of this session can report that its resume target was missing.
pub(crate) fn missing_resume(id: &str, holder: u32) -> std::path::PathBuf {
    use sha2::{Digest, Sha256};
    let key = airband_core::encode::hex(&Sha256::digest(id.as_bytes())[..16]);
    crate::config::dir().join(format!("missing-resume-{key}-{holder}"))
}

/// What the tower says to a holder.
pub(crate) enum Tell {
    /// His words, as the agent's next turn, and the id this delivery of them goes under.
    Say(String, String),
    /// Leave off what you are doing.
    Stop,
    /// Interrupt work for a queued message, preserving any earlier undelivered words.
    SendNow,
    /// Finish: the program's input is closed, and it ends.
    End,
    /// Change one of the agent's settings, by its id, to this value. New in `airband.hold/2`.
    Set { setting: String, value: String },
}

/// The versions of the hold protocol this build reads, and the one it writes.
pub(crate) const HOLD: Speaks = Speaks { name: "airband.hold", oldest: 1, newest: 2 };
/// The version that added changing a setting ([`Tell::Set`], [`Answer::NotSet`]). Every other line is written
/// in version 1, which has it, so a holder of a build before 2 still takes it.
const SET: u32 = 2;
use airband_core::schema::{Older, Range, Said, Speaks};

/// One line of the hold protocol as it is written: what it says, with the version it says it in.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct Line<T> {
    /// `airband.hold/<n>`. Nothing from a build from before versions, whose lines have the shape of 1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    schema: Option<String>,
    #[serde(flatten)]
    pub(crate) said: T,
}
impl<T: serde::Serialize> Line<T> {
    /// `said`, in the version this build writes, as one line of JSON.
    pub(crate) fn written(said: T) -> String {
        Line::written_in(1, said)
    }
    /// `said`, in version `version`, as one line of JSON.
    pub(crate) fn written_in(version: u32, said: T) -> String {
        serde_json::to_string(&Line { schema: Some(HOLD.at(version)), said }).expect("a line of the hold protocol writes as JSON")
    }
}
/// The version a line says it is in, read alone: before the rest of it, which another version may shape
/// differently.
pub(crate) fn version_of(line: &str) -> Said {
    #[derive(serde::Deserialize)]
    struct Version {
        #[serde(default)]
        schema: Option<serde_json::Value>,
    }
    match serde_json::from_str::<Version>(line).map(|v| v.schema) {
        // from before versions: the shape of 1
        Ok(None) => Said::Speaks(1),
        Ok(Some(serde_json::Value::String(said))) => HOLD.read(&said),
        _ => Said::Other,
    }
}

/// One line from the tower to a holder, as it is written on the socket: typed both ways.
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(tag = "line", rename_all = "kebab-case")]
enum ToHolder {
    Say { text: String, receipt: String },
    Stop {
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        send_now: bool,
    },
    End,
    /// Where it has got to: answered with a [`State`].
    Status,
    /// New in 2.
    Set { setting: String, value: String },
}

impl Tell {
    pub(crate) fn line(&self) -> String {
        let line = match self {
            Tell::Say(text, receipt) => ToHolder::Say { text: text.clone(), receipt: receipt.clone() },
            Tell::Stop | Tell::SendNow => ToHolder::Stop { send_now: matches!(self, Tell::SendNow) },
            Tell::End => ToHolder::End,
            Tell::Set { setting, value } => return Line::written_in(SET, ToHolder::Set { setting: setting.clone(), value: value.clone() }),
        };
        Line::written(line)
    }
}
/// A holder's answer to anything but a status ask: whether it took what it was told. The tower counts words as
/// given only on `Taken`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "answer", rename_all = "kebab-case")]
pub(crate) enum Answer {
    Taken,
    Refused { why: String },
    /// What it was told is in a version of the protocol it does not read: the versions it reads, and which side
    /// is to be updated. Nothing was done.
    OtherVersion { speaks: Range, older: Older },
    /// A setting was not changed, and why. New in 2: only ever the answer to [`Tell::Set`].
    NotSet { why: NotSet },
}

/// Why a setting was not changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum NotSet {
    /// The agent has no such setting.
    NoSuchSetting,
    /// The setting has no such value.
    NoSuchValue,
    /// The agent's tool would not take it: its own words go to the log alone.
    ToolRefused,
    /// Not now: it is still starting, or it did not answer in time.
    NotNow,
}

impl Answer {
    /// The answer to a line said in `said`, when the holder does not read that version.
    pub(crate) fn other_version(said: &Said) -> Option<Answer> {
        HOLD.older(said).map(|older| Answer::OtherVersion { speaks: HOLD.range(), older })
    }
    /// Why a holder that answered `OtherVersion` did nothing, for the log.
    pub(crate) fn why_other_version(speaks: Range, older: Older) -> String {
        format!("its holder speaks airband.hold/{} to {} and this tower {HOLD}: {}", speaks.oldest, speaks.newest, Answer::whose_older(older))
    }
    /// Which of the two is older, for the log: the tower asks, its holder answers.
    pub(crate) fn whose_older(older: Older) -> &'static str {
        match older {
            Older::Asker => "this tower is older than its holder",
            Older::Answerer => "its holder is older than this tower",
        }
    }
}

/// The line that asks a holder where it has got to. The answer is a [`State`].
pub(crate) fn status_line() -> String {
    Line::written(ToHolder::Status)
}
/// The same, in version 2: a holder that reads it answers in 2, and says its settings; one before 2 says it
/// does not read it.
pub(crate) fn status_line_with_settings() -> String {
    Line::written_in(SET, ToHolder::Status)
}

/// The choices the tower gave this Claude process, including later changes
/// the tool accepted. Tool output alone never supplies a permission grant.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct ClaudeLaunch {
    pub id: String,
    pub cwd: String,
    pub child: u32,
    pub mode: Option<String>,
    pub model: Option<String>,
    pub effort: Option<String>,
    pub deny: Vec<String>,
}

/// Where a holder has got to with its program.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "state", rename_all = "kebab-case")]
pub(crate) enum State {
    Starting,
    /// The agent is there and takes his words. `session` is what the agent's own tool calls its session, when
    /// that is not the id the tower gave it: what carries it on later.
    /// `offers` is what the agent itself said a session of its can be set to, when it says.
    Ready {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        session: Option<String>,
        /// Fingerprint of the account the program started with, when it keeps that login.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        login: Option<String>,
        #[serde(default)]
        offers: airband_core::tools::Offers,
        /// Its settings as it last said them, by id. Read by a tower of 2; one of 1 passes over it.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        settings: Vec<HeldSetting>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        launch: Option<Box<ClaudeLaunch>>,
    },
    /// It did not start, and never will: why, in the program's own words where it had any.
    Failed { why: String },
    /// It did not start because the agent has no such setting as he asked for: airband's own refusal, which
    /// he is told.
    NoSuch(NoSuch),
}

/// One of a held agent's settings, as its tool says it: its id (the protocol's word for its kind, for an agent
/// that speaks the Agent Client Protocol; its row's id, for one driven by lines), its value now when said, and
/// the values it lists, when it lists them.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct HeldSetting {
    pub(crate) id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) now: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) choices: Vec<airband_core::tools::Choice>,
}

/// What `airband hold --menu` prints: what a new session of the program can be set to, and every setting it lists
/// with the value it opens with (the tool's own default).
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct Menu {
    pub(crate) offers: airband_core::tools::Offers,
    #[serde(default)]
    pub(crate) settings: Vec<HeldSetting>,
}

/// Which of an agent's settings he asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum SettingKind {
    Model,
    Effort,
}

/// A setting he asked for that the agent does not have, with what the agent does have (its own ids for them;
/// none when it has no such setting at all).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct NoSuch {
    pub(crate) setting: SettingKind,
    pub(crate) asked: String,
    #[serde(default)]
    pub(crate) can_be: Vec<String>,
}

impl NoSuch {
    /// What it can be is named when it is this many or fewer: few enough to say.
    const NAMED_MOST: usize = 8;
    /// Why it cannot be had, in words for him. What it can be is named when that is few enough to say.
    pub(crate) fn said(&self) -> String {
        let (noun, what) = match self.setting {
            SettingKind::Model => ("model", "a model"),
            SettingKind::Effort => ("effort", "an effort"),
        };
        let asked = &self.asked;
        match self.can_be.len() {
            0 => format!("it cannot be given {what}"),
            1..=Self::NAMED_MOST => format!("it has no {noun} called {asked}. It can be {}", self.can_be.join(", ")),
            _ => format!("it has no {noun} called {asked}"),
        }
    }
}

/// Why a holder's program never became an agent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum NotStarted {
    /// The agent has no such setting as he asked for: he is told so.
    NoSuch(NoSuch),
    /// airband's own refusal, in its own words: he is told so.
    Told(String),
    /// The program or its holder failed: why, which can be the program's own words, for the log alone.
    Failed(String),
    /// Its holder and the tower speak no version of `airband.hold` in common: which side is the older, and so
    /// is to be updated (the tower asks; its holder answers).
    OtherVersion(Older),
}

impl From<String> for NotStarted {
    fn from(why: String) -> NotStarted {
        NotStarted::Failed(why)
    }
}
impl From<&str> for NotStarted {
    fn from(why: &str) -> NotStarted {
        NotStarted::Failed(why.to_string())
    }
}
impl NotStarted {
    /// Why, in words for him, said after "could not start it: ". What the program or its holder said stays in
    /// the log: it can be the tool's own words, and long.
    pub(crate) fn said(&self) -> String {
        match self {
            NotStarted::NoSuch(no) => no.said(),
            NotStarted::Told(why) => why.clone(),
            NotStarted::Failed(_) => "airband's log here says why".into(),
            NotStarted::OtherVersion(_) => "update airband on this computer".into(),
        }
    }
}

impl std::fmt::Display for NotStarted {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            NotStarted::NoSuch(no) => f.write_str(&no.said()),
            NotStarted::Told(why) | NotStarted::Failed(why) => f.write_str(why),
            NotStarted::OtherVersion(older) => f.write_str(Answer::whose_older(*older)),
        }
    }
}

/// How a holder drives its program: the two kinds a launcher's row can name (`airband_core::tools::Held`), by
/// the word that row's `by` uses. The one place the word on the command line is read or written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum By {
    Lines,
    Acp,
}
impl By {
    /// The kind a row of this shape names.
    pub(crate) fn of(held: &airband_core::tools::Held) -> By {
        match held {
            airband_core::tools::Held::Lines { .. } => By::Lines,
            airband_core::tools::Held::Acp { .. } => By::Acp,
        }
    }
    /// As `--by` gives it: the row's own word for the kind.
    pub(crate) fn word(self) -> &'static str {
        match self {
            By::Lines => "lines",
            By::Acp => "acp",
        }
    }
}
