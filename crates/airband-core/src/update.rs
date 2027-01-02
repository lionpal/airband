//! Whether a tower updates itself to the release airband.dev names, and why not when it does not: every rule of it
//! that does not touch the disk or the network, so it is the same on each system and tested here. Getting the files
//! and putting them in place is the tower's (`airband-cli`'s `update`).
//!
//! What it reads is `releases/latest.json`, which is not signed: it only says which version to look at, what that
//! version speaks, and to how many computers it goes yet. Whatever is installed is still taken only once its own
//! signed list holds ([`crate::release`]), and this never goes back to an older version unless the one running was
//! pulled, which only `releases/pulled.json` says, signed with the release key ([`open_pulled`]). So a
//! `latest.json` someone changed can at worst hold an update back, or name a newer genuine release early.
use crate::schema::Range;
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;

/// A version as releases are numbered: `major.minor.patch`, with `-<pre>` for a prerelease (`1.0.0-beta.2`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Version {
    pub numbers: [u64; 3],
    /// The prerelease's parts, after the `-`: none for a release.
    pub pre: Vec<String>,
}

impl Version {
    /// None for anything a release is not numbered as. Build metadata (`+…`) is not part of what is compared.
    pub fn parse(text: &str) -> Option<Version> {
        let text = text.trim().trim_start_matches('v');
        let text = text.split_once('+').map_or(text, |(v, _)| v);
        let (numbers, pre) = match text.split_once('-') {
            Some((n, p)) => (n, p.split('.').map(str::to_string).collect::<Vec<_>>()),
            None => (text, Vec::new()),
        };
        if pre.iter().any(|p| p.is_empty() || !p.bytes().all(|b| b.is_ascii_alphanumeric())) {
            return None;
        }
        let parts: Vec<u64> = numbers.split('.').map(|n| if n.is_empty() || !n.bytes().all(|b| b.is_ascii_digit()) { None } else { n.parse().ok() }).collect::<Option<_>>()?;
        let numbers: [u64; 3] = parts.try_into().ok()?;
        Some(Version { numbers, pre })
    }
    pub fn is_prerelease(&self) -> bool {
        !self.pre.is_empty()
    }
}

impl Ord for Version {
    /// As semver orders them: by the numbers, then a release after any prerelease of it, then the prerelease's
    /// parts in turn, a number before a word and numbers by their value.
    fn cmp(&self, other: &Self) -> Ordering {
        self.numbers.cmp(&other.numbers).then_with(|| match (self.pre.is_empty(), other.pre.is_empty()) {
            (true, true) => Ordering::Equal,
            (true, false) => Ordering::Greater,
            (false, true) => Ordering::Less,
            (false, false) => {
                for (a, b) in self.pre.iter().zip(&other.pre) {
                    let by = match (a.parse::<u64>(), b.parse::<u64>()) {
                        (Ok(a), Ok(b)) => a.cmp(&b),
                        (Ok(_), Err(_)) => Ordering::Less,
                        (Err(_), Ok(_)) => Ordering::Greater,
                        (Err(_), Err(_)) => a.cmp(b),
                    };
                    if by != Ordering::Equal {
                        return by;
                    }
                }
                self.pre.len().cmp(&other.pre.len())
            }
        })
    }
}

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// What a release speaks, as `airband version --json` and `latest.json` say it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Speaks {
    pub radio: Range,
    pub agent: Range,
}

/// `releases/latest.json`, as the Release workflow writes it (`scripts/release-speaks.py`). Each field past
/// `version` may be missing, and one this build does not know is passed over: the file is read by every tower
/// ever installed, so what is added to it must never stop an older one reading it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Latest {
    pub version: String,
    /// What it speaks. The workflow writes it only once that version reads every protocol version the app builds
    /// that are out speak (apps/apple/live-builds.json); a tower takes no version that does not say.
    #[serde(default)]
    pub speaks: Option<Speaks>,
    /// How many computers in a hundred take `version` now: each takes it once its own fixed number
    /// ([`State::bucket`]) is below this. Missing: all of them.
    #[serde(default)]
    pub rollout: Option<u8>,
}

/// What a tower knows of itself when it decides.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Here<'a> {
    /// The version running.
    pub version: &'a str,
    /// The version of the agent protocol this build writes: what its hooks, running now, send until they are run
    /// from the new binary. The new one must still read it.
    pub agent_writes: u32,
    /// The version of the radio protocol each paired radio last spoke, by its name: a phone or a client that is
    /// updated on its own schedule, which the new one must still answer.
    pub radios: &'a [(String, u32)],
    /// Versions that were installed here and did not come up: never tried again ([`Turned::Back`]).
    pub bad: &'a [String],
    /// Versions taken back, as the signed `pulled.json` says ([`open_pulled`]): never installed, and a tower on one
    /// moves to the version `latest.json` names even when it is older.
    pub pulled: &'a [String],
    /// This computer's own number from 0 to 99, for a release given to some computers first.
    pub bucket: u8,
}

/// What came of looking at `latest.json`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Decision {
    /// Install this version: it is newer, or the one running was pulled.
    Install { version: String, pulled_from: bool },
    /// Stay on the version running, and why, in words for the log.
    Stay(Stay),
}

/// Why a tower stays on the version it runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stay {
    /// It runs the version named, or a newer one.
    Current,
    /// The version named is not numbered as a release is.
    Unreadable(String),
    /// The version named is a prerelease, and this is not one.
    Prerelease(String),
    /// The version named was pulled.
    Pulled(String),
    /// It was installed here before and did not come up.
    FailedHere(String),
    /// `latest.json` does not say what it speaks.
    SpeaksUnsaid(String),
    /// It would not answer a radio paired here: which, and the version it speaks.
    WouldDropRadio { version: String, radio: String, speaks: u32 },
    /// It would not read what this build's hooks send.
    WouldDropHooks { version: String, writes: u32 },
    /// It goes to some computers first, and not yet this one.
    NotYet { version: String, rollout: u8 },
}

impl std::fmt::Display for Stay {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Stay::Current => f.write_str("this is the current version"),
            Stay::Unreadable(v) => write!(f, "the version named ({v}) is not numbered as a release is"),
            Stay::Prerelease(v) => write!(f, "{v} is a prerelease, and this is not one"),
            Stay::Pulled(v) => write!(f, "{v} was pulled"),
            Stay::FailedHere(v) => write!(f, "{v} was installed here before and did not come up, or hung, so it is not tried again"),
            Stay::SpeaksUnsaid(v) => write!(f, "airband.dev does not say what {v} speaks, so it cannot be told it still talks to your phone"),
            Stay::WouldDropRadio { version, radio, speaks } => write!(f, "{version} does not read airband.radio/{speaks}, which {radio} speaks: update {radio} first"),
            Stay::WouldDropHooks { version, writes } => write!(f, "{version} does not read airband.agent/{writes}, which this version's hooks send"),
            Stay::NotYet { version, rollout } => write!(f, "{version} goes to {rollout} computers in a hundred first, and this is not one of them yet"),
        }
    }
}

/// Whether to install what `latest.json` names. Never an older version, unless the one running was pulled; never a
/// prerelease, unless one runs; never one that would stop talking to a radio paired here or to the hooks running.
pub fn decide(here: &Here, latest: &Latest) -> Decision {
    let stay = Decision::Stay;
    let named = latest.version.trim();
    let (Some(running), Some(offered)) = (Version::parse(here.version), Version::parse(named)) else { return stay(Stay::Unreadable(named.into())) };
    let pulled = |v: &str| here.pulled.iter().any(|p| Version::parse(p).is_some_and(|p| Version::parse(v).is_some_and(|v| v == p)));
    if pulled(named) {
        return stay(Stay::Pulled(named.into()));
    }
    let running_pulled = pulled(here.version);
    if offered == running {
        return stay(Stay::Current);
    }
    // the one way back to an older version: off one that was pulled, to the newest good one
    if offered < running && !running_pulled {
        return stay(Stay::Current);
    }
    if offered.is_prerelease() && !running.is_prerelease() {
        return stay(Stay::Prerelease(named.into()));
    }
    if here.bad.iter().any(|b| Version::parse(b).is_some_and(|b| b == offered)) {
        return stay(Stay::FailedHere(named.into()));
    }
    let Some(speaks) = latest.speaks else { return stay(Stay::SpeaksUnsaid(named.into())) };
    if let Some((radio, v)) = here.radios.iter().find(|(_, v)| !speaks.radio.reads(*v)) {
        return stay(Stay::WouldDropRadio { version: named.into(), radio: radio.clone(), speaks: *v });
    }
    if !speaks.agent.reads(here.agent_writes) {
        return stay(Stay::WouldDropHooks { version: named.into(), writes: here.agent_writes });
    }
    // a release taken back is left as soon as can be, whoever is first
    if let Some(rollout) = latest.rollout.filter(|r| !running_pulled && here.bucket >= *r) {
        return stay(Stay::NotYet { version: named.into(), rollout });
    }
    Decision::Install { version: named.into(), pulled_from: running_pulled }
}

/// How an update that was put in place turned out.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Turned {
    /// The new version came up and answered.
    Up,
    /// It did not, in time: the one before it was put back.
    Back,
}

/// What a tower keeps of its updates, in `~/.airband/update.json`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct State {
    /// This computer's number from 0 to 99, chosen once at random: whether it is among the first to take a release
    /// given out by degrees.
    #[serde(default)]
    pub bucket: Option<u8>,
    /// When it last looked at `latest.json`, in seconds since 1970.
    #[serde(default)]
    pub checked_at: Option<u64>,
    /// What it found then, in words.
    #[serde(default)]
    pub found: Option<String>,
    /// Versions put in place here that did not come up: never tried again.
    #[serde(default)]
    pub bad: Vec<String>,
    /// An update put in place and not yet seen to come up.
    #[serde(default)]
    pub trying: Option<Trying>,
    /// The last update, and how it turned out.
    #[serde(default)]
    pub last: Option<Last>,
    /// The times the tower hung and was started again by its guard, the newest last ([`HANGS_KEPT`]).
    #[serde(default)]
    pub hung: Vec<Hung>,
}

/// One time the tower was running and did not answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hung {
    /// The version that hung, when it had said.
    #[serde(default)]
    pub version: Option<String>,
    /// In seconds since 1970.
    pub at: u64,
    /// The version put in its place for it, when it was the second time.
    #[serde(default)]
    pub back_to: Option<String>,
    /// He was told of it.
    #[serde(default)]
    pub told: bool,
}

/// How long an update is new: while it is, a second hang puts the version before it back.
pub const NEW_FOR: u64 = 24 * 60 * 60;
/// How many hangs are kept.
const HANGS_KEPT: usize = 20;

/// An update put in place, waiting to be seen to come up.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Trying {
    pub from: String,
    pub to: String,
    /// When it was put in place, in seconds since 1970.
    pub at: u64,
    /// The new tower's process, once it has started.
    #[serde(default)]
    pub pid: Option<u32>,
}

/// An update that is over.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Last {
    pub from: String,
    pub to: String,
    pub at: u64,
    pub turned: Turned,
}

impl State {
    /// The version that did not come up is never tried again, and the one before it runs.
    pub fn turned_back(&mut self, now: u64) {
        if let Some(t) = self.trying.take() {
            if !self.bad.contains(&t.to) {
                self.bad.push(t.to.clone());
            }
            self.last = Some(Last { from: t.from, to: t.to, at: now, turned: Turned::Back });
        }
    }
    /// The new version came up.
    pub fn came_up(&mut self, now: u64) {
        if let Some(t) = self.trying.take() {
            self.last = Some(Last { from: t.from, to: t.to, at: now, turned: Turned::Up });
        }
    }
    /// Was the last update put in place within the last day ([`NEW_FOR`])?
    pub fn new_here(&self, now: u64) -> bool {
        self.last.as_ref().is_some_and(|l| l.turned == Turned::Up && now < l.at + NEW_FOR)
    }
    /// The tower hung: kept, and the update to undo when it is a new one that hung since it came, once before.
    pub fn hung(&mut self, version: Option<&str>, now: u64) -> Option<Last> {
        self.hung.push(Hung { version: version.map(str::to_string), at: now, back_to: None, told: false });
        let over = self.hung.len().saturating_sub(HANGS_KEPT);
        self.hung.drain(..over);
        let last = self.last.clone().filter(|l| self.new_here(now) && version.is_none_or(|v| v == l.to))?;
        let since = self.hung.iter().filter(|h| h.at >= last.at && h.version.as_ref().is_none_or(|v| *v == last.to)).count();
        (since >= 2).then_some(last)
    }
    /// The update that hung was undone: its version is never tried again.
    pub fn given_up(&mut self, last: &Last, now: u64) {
        if !self.bad.contains(&last.to) {
            self.bad.push(last.to.clone());
        }
        if let Some(h) = self.hung.last_mut() {
            h.back_to = Some(last.from.clone());
        }
        self.last = Some(Last { at: now, turned: Turned::Back, ..last.clone() });
    }
}

/// How long after the tower starts it first looks, at the least and at the most: soon, but not with every other
/// tower that was started at the same moment (after a release, or a power cut).
pub const FIRST_LOOK: (u64, u64) = (2 * 60, 10 * 60);
/// How often it looks after that, and by how much either way that is moved at random: often, so a fix reaches
/// every computer of his within minutes of its release, not a day later.
pub const LOOK_EVERY: u64 = 15 * 60;
pub const LOOK_JITTER: u64 = 2 * 60;

/// When to look next, in seconds since 1970: `random` is any number, of which the part used is taken here.
pub fn next_look(checked_at: Option<u64>, started_at: u64, now: u64, random: u64) -> u64 {
    match checked_at {
        // looked at lately (before a restart): [`LOOK_EVERY`] after that, moved a little
        Some(at) if at + LOOK_EVERY > now => at + LOOK_EVERY - LOOK_JITTER + random % (2 * LOOK_JITTER),
        _ => started_at + FIRST_LOOK.0 + random % (FIRST_LOOK.1 - FIRST_LOOK.0),
    }
}

/// The schema of `releases/pulled.json`: the versions taken back, signed with the release key (`pulled.json.sig`).
pub const PULLED_SCHEMA: &str = "airband.pulled/1";

/// `releases/pulled.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct PulledList {
    schema: String,
    pulled: Vec<String>,
}

/// The document for these versions taken back, as it is published and signed; None when one is not numbered as a
/// release is.
pub fn pulled_document(versions: &[String]) -> Option<String> {
    if versions.iter().any(|v| Version::parse(v).is_none()) {
        return None;
    }
    let list = PulledList { schema: PULLED_SCHEMA.into(), pulled: versions.to_vec() };
    serde_json::to_string_pretty(&list).ok().map(|text| text + "
")
}

/// The versions `pulled.json` takes back, only once its signature by this key holds and it is of its shape (a
/// release's list, signed with the same key, is not).
pub fn open_pulled(key: &[u8; 32], document: &[u8], signature: &str) -> Result<Vec<String>, crate::release::Refused> {
    use crate::release::{self, Refused};
    release::signed_by(key, document, signature)?;
    let list: PulledList = serde_json::from_slice(document).map_err(|e| Refused::Unreadable(e.to_string()))?;
    if list.schema != PULLED_SCHEMA {
        return Err(Refused::OtherShape(list.schema));
    }
    Ok(list.pulled)
}

/// How long a release ready to go in waits for a radio's call to end: a call picks up again once the tower is
/// back, so past this it waits only for the agents.
pub const CALL_WAIT_MOST: u64 = 10 * 60;

/// How long a release ready to go in waits for an agent waiting on his answer, and for one at work. An agent keeps
/// running while the tower restarts (its holder is a process apart) and its question is still there after, so the
/// wait only keeps a turn's end from coming while the tower is down; a computer whose agents run around the clock
/// would otherwise never take a release. A fix is worth more than the moments a restart takes, so neither is waited
/// for long.
pub const ASKING_WAIT_MOST: u64 = 10 * 60;
pub const WORKING_WAIT_MOST: u64 = 10 * 60;

/// How long one thing he said may be worked out and still hold a release back. An answer takes seconds; one still
/// open after this is stuck, and would otherwise keep the computer on its old version for as long as it runs.
pub const ANSWERING_WAIT_MOST: u64 = 10 * 60;

/// What keeps a tower from restarting now: an agent working or waiting on his answer, or him on a call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Busy {
    Working(String),
    Asking(String),
    OnACall,
    Answering,
}

impl std::fmt::Display for Busy {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Busy::Working(who) => write!(f, "{who} is working"),
            Busy::Asking(who) => write!(f, "{who} is waiting on your answer"),
            Busy::OnACall => f.write_str("a radio is on a call"),
            Busy::Answering => f.write_str("something you said is being worked out"),
        }
    }
}

/// The first thing that keeps the tower from restarting, if any: each agent by its name and state, whether a radio
/// is on a call, how many things he said are being worked out (none that has been for longer than
/// [`ANSWERING_WAIT_MOST`]), and how long the release has waited, in seconds (a
/// call holds it back for [`CALL_WAIT_MOST`] at most, an agent waiting on his answer for [`ASKING_WAIT_MOST`], and
/// one at work for [`WORKING_WAIT_MOST`]).
pub fn busy(agents: &[(String, crate::radio::AgentState)], on_call: bool, answering: usize, waited: u64) -> Option<Busy> {
    use crate::radio::AgentState;
    if let Some((who, _)) = agents.iter().find(|(_, s)| *s == AgentState::Working).filter(|_| waited < WORKING_WAIT_MOST) {
        return Some(Busy::Working(who.clone()));
    }
    if let Some((who, _)) = agents.iter().find(|(_, s)| *s == AgentState::Asking).filter(|_| waited < ASKING_WAIT_MOST) {
        return Some(Busy::Asking(who.clone()));
    }
    if on_call && waited < CALL_WAIT_MOST {
        return Some(Busy::OnACall);
    }
    (answering > 0).then_some(Busy::Answering)
}

#[cfg(test)]
mod tests;
