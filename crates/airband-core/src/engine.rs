//! The engine (docs/design/agents.md): memory kept as markdown on every one of his computers, events published
//! on any of them and seen on all, and agents each defined by one file in memory, whose triggers the tower that
//! holds the agent runs. What passes between his computers (`/v1/peer/sync`) and what an agent asks its own
//! tower (`/v1/agent/event`, `/v1/agent/recall`, `/v1/agent/engine`) are here; nothing here reads a file.
//!
//! The work itself is never modelled: an agent's file is its name, where it runs, its triggers, and its charter
//! in his words. What a run decides is the agent's.
use crate::peer::local::Sender;
use crate::schedule::{Listed, Run};
use serde::{Deserialize, Serialize};

/// The topic of the trigger every agent in memory has besides its own: being asked to run now
/// (`/v1/agent/engine/run`). No event can be published under it, as it is not a topic that reads.
pub const ASKED: &str = "(asked)";
/// The topic on which what an agent that reports to another would have told the user goes to that one, when it
/// is something only he could act on: `needs.<lead>`. It runs the lead at once.
pub const NEEDS: &str = "needs.";
/// The topic of an agent's other reports to the one it reports to: `reports.<lead>`. They run nothing by
/// themselves, and go with the lead's next run, whatever runs it.
pub const REPORTS: &str = "reports.";

/// The topic of a run that failed, which the tower publishes with why. A worker's goes to its lead as what it
/// needs (`needs.<lead>`) and does not reach that lead again under this topic.
pub const RUN_FAILED: &str = "run.failed";

/// What `lead` is told on, by the two kinds above: its name as one word of a topic.
pub fn needs_topic(lead: &str) -> String {
    format!("{NEEDS}{}", topic_word(lead))
}
pub fn reports_topic(lead: &str) -> String {
    format!("{REPORTS}{}", topic_word(lead))
}

/// A name as one word of a topic: lower case, with anything but letters, digits, `-` and `_` made `-`.
pub fn topic_word(name: &str) -> String {
    let word: String = name.trim().to_lowercase().chars().map(|c| if c.is_alphanumeric() || c == '_' { c } else { '-' }).collect();
    let word = word.split('-').filter(|w| !w.is_empty()).collect::<Vec<_>>().join("-");
    if word.is_empty() { "-".into() } else { word }
}

/// Whether events of this topic go with the next run rather than starting one.
pub fn rides_along(topic: &str) -> bool {
    topic.starts_with(REPORTS)
}

/// Where agents' files are kept in memory: `agents/<name>.md`.
pub const AGENTS_FOLDER: &str = "agents";
/// Where agents' pictures are kept by immutable charter id: `avatars/<id>.jpg`.
pub const AVATARS_FOLDER: &str = "avatars";
/// Prefix for an immutable charter id comment inside an agent file's TOML head (`# airband-id: <id>`).
/// Stored as a TOML comment so older towers with `deny_unknown_fields` on [`AgentHead`] still read the file.
pub const CHARTER_ID_COMMENT: &str = "# airband-id:";

/// Path in memory for an agent's picture, keyed by its immutable charter id.
pub fn avatar_path_for_id(id: &str) -> String {
    format!("{AVATARS_FOLDER}/{id}.jpg")
}

/// Whether `id` is a valid immutable charter identifier (8 to 64 ASCII letters, digits, `-` or `_`).
pub fn charter_id_reads(id: &str) -> bool {
    let len = id.len();
    (8..=64).contains(&len) && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// Deterministic fallback charter id derived from a charter's memory path (`agents/<file>.md`), so every
/// computer computes the exact same id for pre-existing files without rewriting them or invalidating approvals.
pub fn path_charter_id(path: &str) -> String {
    use sha2::{Digest, Sha256};
    let normalized = path.trim().replace('\\', "/").to_ascii_lowercase();
    let digest = Sha256::digest(format!("airband-agent-path:{normalized}").as_bytes());
    crate::encode::hex(&digest[..8])
}

/// Immutable charter id for an agent file: the explicit `# airband-id: <id>` comment in its TOML head when
/// present, else the deterministic id derived from its path ([`path_charter_id`]).
pub fn charter_id(path: &str, body: &str) -> String {
    if let Ok((head, _)) = split_agent_file(body) {
        for line in head.lines() {
            if let Some(rest) = line.trim().strip_prefix(CHARTER_ID_COMMENT) {
                let candidate = rest.trim();
                if charter_id_reads(candidate) {
                    return candidate.to_string();
                }
            }
        }
    }
    path_charter_id(path)
}

/// Ensure an agent file carries its immutable `# airband-id: <id>` comment in its TOML head. If absent, inserts
/// the file's current deterministic id so the id never changes when stamped and survives future file renames.
pub fn ensure_charter_id(path: &str, body: &str) -> Result<(String, String), String> {
    let (head, charter) = split_agent_file(body)?;
    let id = charter_id(path, body);
    let already = head.lines().any(|l| l.trim().strip_prefix(CHARTER_ID_COMMENT).is_some_and(|v| charter_id_reads(v.trim())));
    if already {
        return Ok((id, body.to_string()));
    }
    let mut stamped = format!("{CHARTER_ID_COMMENT} {id}\n{head}");
    if !stamped.ends_with('\n') {
        stamped.push('\n');
    }
    Ok((id, format!("+++\n{stamped}+++\n{charter}")))
}
/// How long events are kept, on every computer: long enough for one that was away to catch up.
pub const EVENTS_KEPT_SECS: u64 = 3 * 24 * 3600;
/// The most of a file in memory that is kept and passed on: memory is words, not data.
pub const DOC_LARGEST: usize = 1024 * 1024;
/// The most of an event's words that are kept.
pub const EVENT_LONGEST: usize = 4000;

/// One event: a topic, and words. Published by the tower (a run that ended or failed, an answer he gave), by an
/// agent (`publish_event`) or by a script (`airband event`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Event {
    pub id: String,
    pub topic: String,
    #[serde(default)]
    pub text: String,
    /// Who published it: `<computer>/<agent>`, or `<computer>` for the tower itself.
    pub from: String,
    /// The publishing session’s relationship, established on its tower. Old agent events carry only a display name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author: Option<crate::peer::Family>,
    /// When, in seconds since 1970.
    pub at: u64,
}

/// Does an event's topic match a trigger's? Exactly; everything under a pattern ending `.*`; or all, for `*`.
pub fn topic_matches(pattern: &str, topic: &str) -> bool {
    let pattern = pattern.trim();
    if pattern == "*" {
        return true;
    }
    match pattern.strip_suffix(".*") {
        Some(under) => topic == under || topic.strip_prefix(under).is_some_and(|rest| rest.starts_with('.')),
        None => pattern == topic,
    }
}

/// A topic is words of letters, digits, `-` and `_`, joined by dots: `run.failed`, `shops.new-list`.
pub fn topic_reads(topic: &str) -> bool {
    !topic.is_empty() && topic.len() <= 120 && topic.split('.').all(|w| !w.is_empty() && w.chars().all(|c| c.is_alphanumeric() || c == '-' || c == '_'))
}

/// One file of memory, as passed between computers: its path under the memory folder, its words, and which
/// version it is. The newest version wins everywhere; `gone` is a file removed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Doc {
    pub path: String,
    #[serde(default)]
    pub body: String,
    /// A file that is not text (a picture): its bytes, in base64, and `body` empty. An older airband reads past
    /// this and writes the file empty, which reads as no file of that kind.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bytes: Option<String>,
    /// When this version was written, in milliseconds since 1970, and on which computer.
    pub at: u64,
    pub by: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub gone: bool,
}

impl Doc {
    /// Is this version newer than that one? By time, then by computer, so every computer picks the same.
    pub fn newer_than(&self, other: &Doc) -> bool {
        (self.at, &self.by) > (other.at, &other.by)
    }
}

/// How much one folder at the top of memory (an agent's, as a rule) may hold, in bytes: what is past it is not
/// copied, and the agent is told so.
pub const FOLDER_BUDGET: usize = 10 * 1024 * 1024;

/// A path in memory may be passed on and written: relative, forward slashes, no `..`, no hidden part, and no
/// file that holds secrets by its name (keys, certificates, `.env`). Any other file is kept, whatever its kind:
/// what an agent's work needs (a gate's script, a list) goes with it to every computer that may run it.
pub fn path_reads(path: &str) -> bool {
    !path.is_empty()
        && path.len() <= 300
        && !path.starts_with('/')
        && !path.contains('\\')
        && path.split('/').all(|p| !p.is_empty() && p != ".." && !p.starts_with('.'))
        && !secret_by_name(path.rsplit('/').next().unwrap_or(path))
}

/// A file whose name says it holds secrets: never put in memory, which is copied to every computer.
pub fn secret_by_name(name: &str) -> bool {
    let name = name.to_lowercase();
    let kind = name.rsplit_once('.').map(|(_, k)| k).unwrap_or("");
    ["pem", "key", "p12", "pfx", "keychain", "kdbx", "gpg", "asc"].contains(&kind)
        || name.starts_with("id_rsa")
        || name.starts_with("id_ed25519")
        || name.starts_with("id_ecdsa")
        || name.contains("credentials")
        || name.contains("secret")
        || name == "env"
        || name.ends_with(".env")
}

/// A file in the memory folder that is not copied to his other computers, and why: the agent whose folder it is
/// is told, and `airband engine` lists it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Skipped {
    pub path: String,
    pub why: String,
}

/// His Allow of one version of an agent's file, by its digest: only an allowed version runs, on any computer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Allowed {
    pub path: String,
    pub digest: String,
    /// When he allowed it (seconds since 1970), and on which computer's card.
    pub at: u64,
    pub by: String,
}

/// Which computer holds an agent that may run on more than one: the one named, until `until` (seconds since
/// 1970), renewed while it is there. `released`: it gave the agent back to one earlier in the agent's list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Lease {
    pub agent: String,
    pub station: String,
    pub until: u64,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub released: bool,
}

/// An item passed on, with its place in the sender's own log, so the receiver knows where to ask from next.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Numbered<T> {
    pub n: u64,
    #[serde(flatten)]
    pub item: T,
}

/// How far into the other computer's logs this one has taken.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Since {
    #[serde(default)]
    pub events: u64,
    #[serde(default)]
    pub docs: u64,
}

/// `POST /v1/peer/sync`, both ways: what one computer has that the other has not taken (by the place the other
/// said it had taken to), the leases it holds, and how far it has taken the other's. Each side keeps its own
/// place in the other's logs, so nothing is lost when a call is.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sync {
    /// The computer sending it (its station).
    pub from: String,
    /// How far the sender has taken the receiver's logs: the receiver sends from there.
    #[serde(default)]
    pub since: Since,
    /// How far into the sender's own logs what it sends reaches, items it left out (the receiver's own) among
    /// them: where the receiver asks from next.
    #[serde(default)]
    pub upto: Since,
    #[serde(default)]
    pub events: Vec<Numbered<Event>>,
    /// Agent events go in a separate list so towers without subscription checks cannot turn them into prompts.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub agent_events: Vec<Numbered<Event>>,
    #[serde(default)]
    pub docs: Vec<Numbered<Doc>>,
    #[serde(default)]
    pub allowed: Vec<Allowed>,
    #[serde(default)]
    pub leases: Vec<Lease>,
    /// There is more after these: ask again.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub more: bool,
    /// The engine is off on the computer answering: it took nothing, and sends nothing.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub off: bool,
}

pub mod peer_at {
    use crate::wire::Nothing;
    crate::wire::endpoints! {
        /// What each computer has of memory, events, his allows and leases that the other has not taken.
        Sync: Post "/v1/peer/sync", Nothing, super::Sync => super::Sync;
    }
}

/// A card sentence without cutting a word or printing part of the next sentence.
pub fn purpose_sentence(text: &str) -> Option<String> {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let end = text.char_indices().find(|&(i, c)| matches!(c, '.' | '!' | '?') && text[i + c.len_utf8()..].starts_with(' ')).map(|(i,c)| i + c.len_utf8()).unwrap_or(text.len());
    let first = text[..end].trim();
    (!first.is_empty() && first.chars().count() <= 175).then(|| first.to_owned())
}

/// While no reader is available, use an explicit goal or responsibility from anywhere in the charter.
pub fn stated_goal(charter: &str) -> Option<String> {
    let clauses: Vec<_> = charter.split_inclusive(['.', '!', '?', '\n']).map(str::trim).collect();
    for prefix in ["Your goal is to ", "Your responsibility is to ", "Your job is to ", "You are responsible for ", "You "] {
        for clause in &clauses {
            if let Some(body) = clause.strip_prefix(prefix)
                && !body.starts_with("are ") && !body.starts_with("must ") && !body.starts_with("should ")
                && let Some(goal) = purpose_sentence(body)
                && let Some(first) = goal.chars().next()
            {
                return Some(format!("{}{}", first.to_uppercase(), &goal[first.len_utf8()..]));
            }
        }
    }
    None
}

/// The head of an agent's file (TOML between `+++` lines), before its charter: all airband reads of it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AgentHead {
    /// What it is called: its name in his chat.
    pub name: String,
    /// Where it works: a team's name, a folder (`~/` for his home), or nothing for the memory folder itself.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<String>,
    /// The computer it runs on (its name in airband), and those that take it over, in order, when that one is
    /// away. With no home, the computer where the file was written.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub home: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub also: Vec<String>,
    /// Its coding tool (`claude-code`, `codex`, ...). With none, `claude-code`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub harness: Option<String>,
    /// Which session its runs go to: `keep` (the usual: one session of its own, carried on, started anew when it
    /// cannot be), `fresh` (a new one each run), or the name (or id) of an agent already on the radio, carried on
    /// once it has ended.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<String>,
    /// Its coding tool's settings for a session started for it, by the ids that tool's adapter declares
    /// (`model = "sonnet"`, `effort = "low"`, `mode = "acceptEdits"`): what the user would choose on the phone.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub settings: std::collections::BTreeMap<String, String>,
    /// Nothing runs while it is paused.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub paused: bool,
    /// The agent in memory it works for, by name: what it would tell the user goes to that one instead, which
    /// decides what reaches him. Its lines stay in his chat, quietly: they wake nobody and are not read out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reports_to: Option<String>,
    /// It may make, change and retire the agents that report to it (`set_worker`): what it writes for them runs
    /// without the user's card, as his Allow of this file says. Never so for its own file, nor for a worker that
    /// would manage others.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub manages: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub when: Vec<Trigger>,
    /// What it decides on its own, in a few words each: shown on its card.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub may: Vec<String>,
    /// What it brings to the user before doing: shown on its card.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub asks: Vec<String>,
    /// What it never does: shown on its card, each kept by airband when it names the tools it means (`deny`),
    /// and only the agent's word when it does not.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub never: Vec<Never>,
}

/// One thing an agent never does: words alone (its word), or words with the tools airband refuses it for them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Never {
    Said(String),
    Kept {
        says: String,
        /// Its coding tool's names for the tools it may not use, `*` for any run of characters
        /// (`mcp__*gmail*__send*`, `Bash(git push*)`).
        deny: Vec<String>,
    },
}

impl Never {
    pub fn says(&self) -> &str {
        match self {
            Never::Said(s) | Never::Kept { says: s, .. } => s,
        }
    }
    pub fn deny(&self) -> &[String] {
        match self {
            Never::Said(_) => &[],
            Never::Kept { deny, .. } => deny,
        }
    }
}

/// One line of an agent's card under "never": the words, and whether airband keeps it to them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NeverListed {
    pub says: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub kept: bool,
}

/// One trigger of an agent: exactly one of `cron`, `every` (minutes), `at` (a local or exact time) or `on` (an
/// event's topic), with what to say and an optional gate.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Trigger {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cron: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub every: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on: Option<String>,
    /// What the agent is told when it fires, after its charter.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt: Option<String>,
    /// A command run first in its folder: exit 0 wakes the agent with what it printed, 1 is nothing to do.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gate: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gate_seconds: Option<u32>,
    /// How long a run may take, in minutes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub within: Option<u32>,
}

/// An agent's file split: its head as written, and its charter (everything after the head).
pub fn split_agent_file(text: &str) -> Result<(&str, &str), String> {
    let text = text.trim_start_matches('\u{feff}');
    let rest = text.strip_prefix("+++").ok_or("an agent's file starts with +++, then its settings, then +++")?;
    let rest = rest.strip_prefix("\r\n").or_else(|| rest.strip_prefix('\n')).ok_or("+++ is alone on its line")?;
    let end = rest.find("\n+++").ok_or("its settings end with +++ on a line of its own")?;
    let head = &rest[..end];
    let after = &rest[end + 4..];
    let charter = after.strip_prefix("\r\n").or_else(|| after.strip_prefix('\n')).unwrap_or(after);
    Ok((head, charter))
}

/// Where an agent defined in memory stands on this computer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentState {
    /// Its file does not read: why is said.
    Broken,
    /// This version waits on his Allow.
    Asking,
    /// He refused this version.
    Refused,
    Paused,
    /// Allowed, and this computer holds it: its triggers run here.
    Here,
    /// Allowed, and another computer holds it (or should).
    Elsewhere,
}

/// One agent defined in memory, as listed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentListed {
    /// Immutable charter id (persists across renames, restarts, handoffs, and file moves).
    /// Omitted by older towers; clients fall back to [`path_charter_id`] of `path`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    pub name: String,
    /// Its file's path in memory.
    pub path: String,
    /// The team or folder name it works in (derived from `AgentHead::folder`), so dormant agents group under their
    /// team instead of appearing ungrouped. Omitted by older towers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub team: Option<String>,
    pub state: AgentState,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
    /// The computer that holds it, as far as this one knows.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub holder: Option<String>,
    /// The agent on the radio its runs go to, when it has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
    /// The agent in memory it reports to, by name (`AgentHead::reports_to`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reports_to: Option<String>,
    /// It manages the agents that report to it (`AgentHead::manages`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub manages: bool,
    /// What it is for: a short sentence about its responsibility and intended outcome.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub purpose: Option<String>,
    /// While it waits on his Allow: the id of the open line in his chat that asks, which a verdict answers.
    /// Only on the computer that put the card to him.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub card: Option<String>,
    #[serde(default)]
    pub triggers: Vec<Listed>,
    /// Its coding tool and model, as its file says (none: the defaults).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub harness: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// The computers that may run it, in order: its home first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub computers: Vec<String>,
    /// The version of its picture, when it has one ([`AVATAR`] in its folder in memory): fetch it by name with
    /// `GET /v1/radio/agent/avatar`, and keep it by this version. Nothing: its initials.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub avatar: Option<String>,
    /// Its card's three lists (`AgentHead::may`, `asks`, `never`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub may: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub asks: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub never: Vec<NeverListed>,
}

/// An agent's picture: this file in the folder named for it in memory, a square JPEG or PNG the phone made (256 pixels a
/// side, as a rule). It goes to every computer with the rest of memory.
pub const AVATAR: &str = "avatar.jpg";
/// Memory versions a binary file by the digest of its base64 body. The list shows the first 16 hex digits.
pub fn avatar_version(encoded: &str) -> String {
    use sha2::{Digest, Sha256};
    crate::encode::hex(&Sha256::digest(encoded.as_bytes())[..8])
}
/// The most an agent's picture may be, in bytes.
pub const AVATAR_LARGEST: usize = 256 * 1024;

/// `POST /v1/radio/agent/avatar/set`: the user gave an agent a picture (JPEG or PNG in base64, in the original wire field), or took it
/// away (none).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetAvatar {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub jpeg: Option<String>,
}

/// `GET /v1/radio/agent/avatar`: an agent's picture, by its id or name.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AvatarQuery {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    pub name: String,
}

/// An agent's picture: its version (as [`AgentListed::avatar`]) and the encoded image, in the original JPEG field.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Avatar {
    pub name: String,
    pub version: String,
    pub jpeg: String,
}

/// `POST /v1/radio/agent/new`: the user wants a new agent of their own (New agent, on the Agents page): a chat
/// starts, on their defaults, with an agent that helps them hand off one piece of ongoing work, starting from
/// what they said, if anything.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewAgent {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub said: Option<String>,
    /// Change on an agent's card: the agent, by name, the chat is about changing instead.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub change: Option<String>,
    /// Create agent in a chat's menu: that agent, by its id on this computer, whose conversation Agent Builder
    /// reads to suggest what an agent could keep doing for the user. A tower from before it starts it blank.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
    /// The coding tool the chat runs in, by its harness, when the user picked one other than their usual; nothing
    /// for their usual. A new session of that tool on that computer, like any other agent airband starts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool: Option<String>,
    /// The folder the agent works in (and where Agent Builder runs), when the user picked one; nothing to run in
    /// the memory folder as before. A tower from before it starts in the memory folder.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<String>,
    /// The settings the user changed for it (model, effort, permissions), by id; nothing for their defaults. A
    /// tower from before these two starts the chat on the user's usual tool and defaults.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub settings: std::collections::BTreeMap<String, Option<String>>,
}

/// What one coding tool on a computer can reach beyond its built-in tools: the names of the MCP servers in its own
/// settings, as the tool lists them. Names only.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reach {
    pub harness: String,
    pub servers: Vec<String>,
}

/// `GET /v1/radio/agent/file`: one agent defined in memory, by id or name.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentFileQuery {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    pub name: String,
}

/// An agent's file, whole, and the notes kept in the memory folder named for it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentFile {
    pub name: String,
    pub path: String,
    pub file: String,
    #[serde(default)]
    pub notes: Vec<Note>,
}

/// A file of an agent's notes in memory.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Note {
    pub path: String,
    /// When it was last written, in seconds since 1970.
    pub at: u64,
    pub size: u64,
}

/// `POST /v1/radio/agent/pause`: he pauses an agent defined in memory, or lets it run again.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PauseAgent {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    pub name: String,
    pub paused: bool,
}

/// `GET /v1/agent/engine`: whether it is on here, where memory is, every agent defined in it, and the newest
/// events.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EngineListed {
    pub on: bool,
    /// The memory folder on this computer.
    pub memory: String,
    pub agents: Vec<AgentListed>,
    #[serde(default)]
    pub events: Vec<Event>,
    /// The files in the memory folder here that are not copied, and why.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub skipped: Vec<Skipped>,
    /// What each coding tool on this computer can reach ([`Reach`]): for an agent helping the user hand work off.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reach: Vec<Reach>,
}

/// `POST /v1/agent/engine/run`: run an agent now, by its id or name, as if a trigger without a gate had fired.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunNow {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    pub name: String,
    /// What to tell it, beyond its charter.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<Sender>,
}

/// `POST /v1/agent/engine/worker`: an agent defined in memory makes, changes or retires
/// one that reports to it: its whole file, or nothing to retire it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetWorker {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<Sender>,
}

/// `POST /v1/agent/engine/finish`: the job an agent defined in memory was made for is done (the issue it watched
/// is resolved), so it ends: asked by the agent itself (its session), or by the lead it reports to. Its file is
/// set aside in memory under [`FINISHED_FOLDER`], where it can be brought back, and `why` is said to the user.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Finish {
    pub name: String,
    pub why: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<Sender>,
}

/// Where the files of agents that finished are kept in memory: moved back under [`AGENTS_FOLDER`] unchanged, one
/// runs again as the user allowed it.
pub const FINISHED_FOLDER: &str = "finished";

/// What came of a [`SetWorker`]: where its file is, and that it runs; or why not.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "set", rename_all = "snake_case")]
pub enum WorkerSet {
    Done { path: String },
    Refused { why: String },
}

/// What came of a [`RunNow`]: the run, or why not.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "ran", rename_all = "snake_case")]
pub enum Ran {
    Started { run: Run },
    Refused { why: String },
}

/// `POST /v1/agent/event`: an event published, from an agent (`from`) or his command line (none).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Publish {
    pub topic: String,
    #[serde(default)]
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<Sender>,
}

/// What came of a [`Publish`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "published", rename_all = "snake_case")]
pub enum Published {
    Done { event: Event },
    Refused { why: String },
}

/// `POST /v1/agent/recall`: search memory and the newest events.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Recall {
    pub query: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub most: Option<u32>,
}

/// One thing found: a file of memory (its path, and the passage), or an event.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Found {
    /// A file's path in memory, or `event:<topic>` for an event.
    pub path: String,
    pub text: String,
    /// When it was written, in seconds since 1970.
    pub at: u64,
}

/// The answer to a [`Recall`], best first.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Recalled {
    pub found: Vec<Found>,
    /// The memory folder on this computer, to read a file whole.
    pub memory: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_keeps_an_agents_notes_and_the_text_files_its_work_uses_and_nothing_hidden_or_outside() {
        for kept in ["watchdog/brief.md", "watchdog/due-gate.sh", "lists/eu.csv", "a/b/state.json", "notes.txt", "photo.jpg", "bin/tool"] {
            assert!(path_reads(kept), "{kept}");
        }
        for not in ["a/.secret.md", "../x.md", "/abs.md", "a\\b.md", "w/server.pem", "w/id_rsa", "w/prod.env", "w/aws-credentials.json", "w/api.key"] {
            assert!(!path_reads(not), "{not}");
        }
    }

    #[test]
    fn an_agents_card_says_what_it_may_do_asks_about_and_never_does_kept_where_tools_are_named() {
        let head: AgentHead = serde_json::from_value(serde_json::json!({
            "name": "watchdog",
            "may": ["approve outreach drafts"],
            "asks": ["anything that costs money"],
            "never": ["promises a merchant a date", { "says": "sends email itself", "deny": ["mcp__gmail", "Bash(sendmail:*)"] }],
        })).unwrap();
        assert_eq!(head.may, ["approve outreach drafts"]);
        assert_eq!(head.asks, ["anything that costs money"]);
        assert_eq!(head.never.iter().map(Never::says).collect::<Vec<_>>(), ["promises a merchant a date", "sends email itself"]);
        assert!(head.never[0].deny().is_empty());
        assert_eq!(head.never[1].deny(), ["mcp__gmail", "Bash(sendmail:*)"]);
        // a never with tools named and no words, or a word airband does not read, is not a file that runs
        assert!(serde_json::from_value::<AgentHead>(serde_json::json!({ "name": "a", "never": [{ "deny": ["Write"] }] })).is_err());
    }

    #[test]
    fn a_lead_is_told_on_topics_that_read() {
        assert_eq!(needs_topic("Shops lead"), "needs.shops-lead");
        assert_eq!(reports_topic("  shops’s  lead "), "reports.shops-s-lead");
        assert!(topic_reads(&needs_topic("a / b")) && topic_reads(&reports_topic("lead")));
        assert!(rides_along(&reports_topic("lead")) && !rides_along(&needs_topic("lead")));
    }

    #[test]
    fn topics_match_exactly_under_a_dot_star_or_all() {
        assert!(topic_matches("run.failed", "run.failed"));
        assert!(!topic_matches("run.failed", "run.failed.more"));
        assert!(topic_matches("shops.*", "shops.new-list"));
        assert!(topic_matches("shops.*", "shops"));
        assert!(!topic_matches("shops.*", "shopss.x"));
        assert!(topic_matches("*", "anything.at.all"));
        assert!(topic_reads("shops.new-list") && !topic_reads("a..b") && !topic_reads("a b") && !topic_reads(""));
    }

    #[test]
    fn a_path_in_memory_is_relative_plain_and_words() {
        for good in ["brief.md", "shops/notes/replies.md", "agents/lead.md", "a.txt", "x.json"] {
            assert!(path_reads(good), "{good}");
        }
        for bad in ["/etc/passwd.md", "../x.md", "a/../b.md", ".hidden/x.md", "a/.x.md", "a//b.md", "a\\b.md", ""] {
            assert!(!path_reads(bad), "{bad}");
        }
    }

    #[test]
    fn the_newest_version_wins_the_same_way_everywhere() {
        let doc = |at, by: &str| Doc { path: "a.md".into(), body: String::new(), bytes: None, at, by: by.into(), gone: false };
        assert!(doc(2, "a").newer_than(&doc(1, "b")));
        assert!(doc(1, "b").newer_than(&doc(1, "a")));
        assert!(!doc(1, "a").newer_than(&doc(1, "a")));
    }

    #[test]
    fn an_agents_file_is_its_head_then_its_charter() {
        let text = "+++\nname = \"lead\"\n[[when]]\nevery = 120\n+++\nYou watch research.\n";
        let (head, charter) = split_agent_file(text).unwrap();
        assert_eq!(head, "name = \"lead\"\n[[when]]\nevery = 120");
        assert_eq!(charter, "You watch research.\n");
        assert!(split_agent_file("name = \"x\"").is_err());
        assert!(split_agent_file("+++\nname = \"x\"\n").is_err());
    }

    #[test]
    fn a_sync_keeps_its_shape() {
        let sync = Sync { from: "mini".into(), since: Since { events: 3, docs: 4 }, events: vec![Numbered { n: 5, item: Event { id: "e".into(), topic: "run.done".into(), text: "ok".into(), from: "mini".into(), author: None, at: 9 } }], ..Sync::default() };
        let text = serde_json::to_string(&sync).unwrap();
        assert!(text.contains(r#"{"n":5,"id":"e""#), "{text}");
        assert_eq!(serde_json::from_str::<Sync>(&text).unwrap(), sync);
    }

    #[test]
    fn charter_id_is_deterministic_stamps_as_comment_and_survives_file_moves() {
        let raw = "+++\nname = \"lead\"\n+++\nYou coordinate.\n";
        let fallback = charter_id("agents/lead.md", raw);
        assert_eq!(fallback, path_charter_id("agents/lead.md"));
        assert!(charter_id_reads(&fallback));
        let (stamped_id, stamped_body) = ensure_charter_id("agents/lead.md", raw).unwrap();
        assert_eq!(stamped_id, fallback);
        assert!(stamped_body.starts_with(&format!("+++\n{CHARTER_ID_COMMENT} {fallback}\nname = \"lead\"")));
        // Stamping again is idempotent, and the stamped id survives moving/renaming the file on disk.
        let (again_id, again_body) = ensure_charter_id("agents/renamed-lead.md", &stamped_body).unwrap();
        assert_eq!(again_id, fallback);
        assert_eq!(again_body, stamped_body);
        assert_eq!(charter_id("agents/renamed-lead.md", &stamped_body), fallback);
    }
}
