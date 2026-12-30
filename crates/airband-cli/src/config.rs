//! ~/.airband: the config (port, token, which model summarises), state and log.
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Permission for one saved chat to continue on one sign-in. This stays on
/// this computer. A shared project name or an agent message is not permission.
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct AccountResume {
    pub(crate) launcher: String,
    pub(crate) cwd: String,
    pub(crate) account: String,
    pub(crate) organization: String,
}

/// The settings. Their `Debug` shows what is plain and leaves every token, key and pairing secret out.
#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct Config {
    /// Why these settings came without their keys, when they did: the keychain could not be read where they
    /// were read. Never in the file. What needs a key says so and stops, and these settings are never saved.
    #[serde(skip)]
    pub(crate) keyless: Option<String>,
    #[serde(default = "default_port")]
    pub(crate) port: u16,
    /// The tower's own token: everything on its port, including reporting as an agent. Stays on this machine.
    #[serde(default = "new_token")]
    pub(crate) token: String,
    /// What a radio paired directly is given instead: good for `/v1/radio/` and nothing else, so a pairing link
    /// cannot be used to report as an agent (an agent can name a command for the tower to run).
    #[serde(default = "new_secret_token")]
    pub(crate) radio_token: Secret,
    /// What this computer is called on a phone paired with several. Left out, its short host name is used.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) station: Option<String>,
    /// Let a paired radio on the same network reach this tower straight, without the relay: faster, and it
    /// works when the relay does not. The tower then listens on this computer's local network addresses, for
    /// sealed requests only. `airband lan off` turns it off.
    #[serde(default = "airband_core::yes")]
    pub(crate) lan: bool,
    /// Bring back the chats in his terminals that a restart of the computer ended: the tower carries each on,
    /// held, with the same session and name, once it starts after the restart. Off unless he turns it on
    /// (`airband resume on`). The agents and chats airband runs itself are kept with their chats and started
    /// when he next speaks to them. While this is off nothing else starts one of those either: not its
    /// schedule, and not a message from another agent. On, they do, as before 0.9.136.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(crate) resume_terminal_chats: bool,
    /// Whether the tower starts each time he logs in: his answer when `airband start` asked, a flag, or `airband
    /// startup on|off`. Nothing until he has answered, which is on: a computer set up before it was asked, or
    /// with nobody at the keyboard to ask, keeps starting as it always did.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) start_at_login: Option<bool>,
    /// What cuts a long message down to a sentence or two: the one he chose, on his phone, in `airband setup` or
    /// with `airband model`. Until he has chosen, the usual one ([`usual_reader`]) when it is on this computer,
    /// the same on every kind of computer; else nothing does, and he gets each message as it was written. When
    /// it does not answer he is told so; no other model is asked in its place, and nothing is ever worked out
    /// from the words themselves in place of a model. Its key is its provider's kept key (`keys`), and is
    /// written there only. Changed with [`Config::choose_reader`], which keeps `summaries_off` with it.
    #[serde(default, serialize_with = "without_key")]
    pub(crate) summarizer: Summarizer,
    /// He chose that nothing reads ("None" in `airband setup`, `airband model none`): kept apart from never
    /// having chosen, so the usual reader never takes the place of his "none".
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(crate) summaries_off: bool,
    /// How the model that writes his summaries is to write them, in his own words, set on his phone; nothing
    /// for the usual text (`airband_core::summary`). Only that part of the question is his. Never logged.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) summary_brief: Option<String>,
    /// The keys he has given, each under the id of the provider it is for. What uses a key (summaries) holds
    /// its value in memory, and is read with it from here.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(crate) keys: BTreeMap<String, StoredKey>,
    /// The relay radios reach this tower through: airband's own unless he names another (`airband relay <url>`)
    /// or turns it off (`airband relay off`, written as null). With none, a radio reaches this computer at its
    /// own addresses and nowhere else.
    #[serde(default = "default_relay")]
    pub(crate) relay: Option<String>,
    /// The key the relay asks for before it opens a channel, if it asks for one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) relay_admission: Option<Secret>,
    /// How to start a new agent, by name. The ones for the coding tools airband knows come with it (a tool's
    /// row, `catalog/tools/`), are here whenever the settings are read, and are never written to the file: a
    /// later version's correction to one reaches every computer. The file holds only the ones he added, under
    /// names of their own. To change one that came with airband, copy it under another name and make that the
    /// `launcher`.
    #[serde(default, serialize_with = "his_own", skip_serializing_if = "none_his_own")]
    pub(crate) launchers: BTreeMap<String, Launcher>,
    /// Native session id to the sign-in the owner has approved for its resume.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(crate) account_resumes: BTreeMap<String, AccountResume>,
    /// His usual launcher, when he has one: a new agent is started with it when it can start what he asked for
    /// (`launch::starter`). Set by his answer the first time he is asked which should start one, or by hand.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) launcher: Option<airband_core::ids::LauncherId>,
    /// Projects a new agent may be launched in, by spoken name, beyond the ones the tower has seen agents work
    /// in. Name to folder.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(crate) projects: BTreeMap<String, String>,
    /// The folder new projects are made and cloned in (`projects::folder`): `~/airband` when he has set none.
    /// Set with `airband projects <folder>`, once it is made and the tower can write in it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) projects_folder: Option<String>,
    /// How long, in seconds, a harness waits for him to allow or refuse something from the phone before it asks at
    /// the keyboard instead. 0: never ask the phone. Nothing is ever allowed by waiting: no answer is no answer.
    #[serde(default = "default_permission_wait", deserialize_with = "permission_wait_kept", skip_serializing_if = "is_default_permission_wait")]
    pub(crate) permission_wait: u64,
    /// His own quick messages, offered after the standard ones: things he finds himself telling agents again and
    /// again. `airband quick add "Make no mistakes"`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) quick: Vec<airband_core::radio::Quick>,
    /// One per paired radio. Removing an entry cuts that radio off.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) pairings: Vec<PairedRadio>,
    /// What is known of each paired client beyond its secret, by its pairing's name: what kind it is, which device,
    /// and, for one added from another client, when and by which (docs/pairing-from-phone.md). Apart from
    /// `pairings`, so a change here never changes what is served.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub(crate) clients: std::collections::BTreeMap<String, ClientNote>,
    /// His other computers this one was introduced to by his phone, one per pair ([`airband_core::peer`]): what
    /// lets an agent here ask an agent there. Each pair's secret is kept as every secret is.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) peers: Vec<Peer>,
    /// Messages between agents (on this computer and across paired computers): on by default so agents of any
    /// harness or model can message and spin up other agents without toggling a flag. Turn off with
    /// `airband peers off` or from Settings; off, it is introduced to nothing, opens no peer channel, and answers none.
    #[serde(default = "airband_core::yes")]
    pub(crate) peers_on: bool,
    /// Giving sessions away, an experimental setting that goes with messages between computers: on, another of
    /// his computers may ask for one of this computer's agents and carry its session on there, after which it
    /// ends here (`airband move`, `peers::moving`). Off (as on a new install), every such request is refused. By
    /// `airband peers move on|off`, or his switch on the phone.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(crate) peers_move: bool,
    /// Every request for leave is allowed by itself, an experimental setting: on, a request that offers Allow
    /// (a tool's, a secret file transfer's, an agent's card) is answered with Allow as it comes, with nobody
    /// asked (`permit`). Off (as on a new install), each waits on him. By his switch on the phone.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(crate) approve_all: bool,
    /// Every question an agent asks him is left to that agent, an experimental setting: on, each is answered
    /// with the words of his YOLO button as it comes (`route::your_calls`). A request for leave is not a
    /// question, and has its own switch above. Off (as on a new install), each waits on him. By his switch on
    /// the phone.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(crate) your_call_all: bool,
    /// Automatically switch to another saved account and resume held agents when a usage limit is hit, an
    /// experimental setting: on, each provider switches once per exhaustion (deduplicated across concurrent
    /// agents on this computer) and interrupted held agents resume on the new account. Off (as on a new
    /// install), account switching stays manual. By his switch on the phone.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(crate) auto_switch_accounts: bool,
    /// Whether a coding session he opened himself is given airband's tools (sending him files, and reaching his
    /// other agents while messages between computers are on): on unless he turns it off ([`SESSION_TOOLS`]).
    /// Agents airband runs, and those an agent defined in memory runs in, always have them.
    #[serde(default = "session_tools_default", skip_serializing_if = "is_session_tools_default")]
    pub(crate) session_tools: bool,
    /// His defaults for new agents airband starts, the same on each of his computers (`airband_core::defaults`):
    /// chosen on his phone or a client, and passed between his computers, the newest of each winning. Never
    /// written to a tool's own settings: a new agent is started with them (`tower::defaults`).
    #[serde(default, skip_serializing_if = "airband_core::defaults::AgentDefaults::is_empty")]
    pub(crate) agent_defaults: airband_core::defaults::AgentDefaults,
    /// Where memory is backed up, as a git remote (`git@github.com:me/agents-memory.git`), or nothing (as on a new
    /// install): off. The whole of memory goes as one repo, from this computer, with what never goes anywhere
    /// left out (a file holding a secret). Signed in as he is with git; airband keeps no key for it.
    /// `airband engine git <remote> | off`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) memory_git: Option<String>,
    /// He turned off the tower updating itself (`airband update off`): on unless written off, so it is on for a
    /// new install and for one from before it could.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(crate) updates_off: bool,
    /// Settings this build does not know, as the file has them (a newer build's, of the same version of the
    /// file): written back as they were, so a change made here never takes them away. A secret among them stays
    /// kept too (`file::render`).
    #[serde(flatten)]
    pub(crate) others: serde_json::Map<String, serde_json::Value>,
}

/// The versions of the settings file this build reads, and the one it writes, as its `schema`. 0 is a file from
/// before versions, which has the shape of 1. A setting added is not a new version (an older build keeps it as
/// one of its `others`); a setting whose meaning changes is. `Use`, the provider in use for summaries, is kept
/// only in this file, and a change to its shape is a change to this file's version.
pub(crate) const CONFIG: airband_core::schema::Speaks = airband_core::schema::Speaks { name: "airband.kept.config", oldest: 0, newest: 1 };

/// What reads is a provider in use: a row of the catalogue, a key, and what is set differently from the row.
/// (What listens and what speaks are the phone's, chosen and run there.)
mod here;
pub(crate) use here::*;
pub(crate) use crate::providers::Use;
pub(crate) type Summarizer = Use;

pub(crate) use airband_core::tools::{Held, Launcher};

/// The launchers that come with airband and work on this kind of computer: every coding tool's, in the order the
/// tools are listed, each tool's preferred one first.
fn built_in() -> impl Iterator<Item = &'static Launcher> {
    // always this build's own: a catalogue taken later never brings or changes a program to run
    airband_core::catalog::built().tools.iter().flat_map(|t| t.launchers.iter()).filter(|l| l.runs_here())
}
/// The settings as read from the file, made whole: his own launchers, and the ones that come with airband.
fn with_built_in(own: BTreeMap<String, Launcher>) -> BTreeMap<String, Launcher> {
    let mut all: BTreeMap<String, Launcher> = own.into_iter().map(|(name, l)| (name.clone(), Launcher { name, ..l })).collect();
    all.extend(built_in().map(|l| (l.name.clone(), l.clone())));
    all
}
fn none_his_own(all: &BTreeMap<String, Launcher>) -> bool {
    all.keys().all(|name| built_in().any(|b| b.name == *name))
}
fn his_own<S: serde::Serializer>(all: &BTreeMap<String, Launcher>, to: S) -> Result<S::Ok, S::Error> {
    // the name is the key it is written under
    to.collect_map(all.iter().filter(|(name, _)| !built_in().any(|b| b.name == **name)).map(|(name, l)| (name, Launcher { name: String::new(), ..l.clone() })))
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct StoredKey {
    /// The provider it is for, by the name its row in `catalog/providers/` gives it.
    pub(crate) provider: String,
    pub(crate) secret: Secret,
}

/// What reads until he chooses, on every kind of computer: the summary offer the catalogue marks `usual`. Used
/// only when it is here ([`crate::programs::reader_here`]); none when no row is marked.
pub(crate) fn usual_reader() -> Summarizer {
    airband_core::providers::in_order(airband_core::providers::Job::Summary).into_iter().find(|(_, o)| o.usual).map(|(p, o)| Use::of(&p.id, &o.id)).unwrap_or_default()
}

/// Where he has said what reads, as these settings have it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ReaderChoice {
    /// He never has: no provider is named and he did not choose none.
    Never,
    /// He chose that nothing reads.
    Nothing,
    /// He chose a provider (one this build may lack).
    Provider,
}

impl Config {
    /// Where he has said what reads.
    pub(crate) fn reader_choice(&self) -> ReaderChoice {
        match (self.summarizer.kind.is_empty(), self.summaries_off) {
            (false, _) => ReaderChoice::Provider,
            (true, true) => ReaderChoice::Nothing,
            (true, false) => ReaderChoice::Never,
        }
    }
    /// What he chose to read: a provider, or none (`Use::default()`), which is kept as his choice.
    pub(crate) fn choose_reader(&mut self, chosen: Summarizer) {
        self.summaries_off = chosen.kind.is_empty();
        self.summarizer = chosen;
    }
    /// Until he has chosen what reads, the usual reader when `here` says it is on this computer. Never in place
    /// of a choice of his, "none" included. Done as the settings are read; reading writes nothing, and the next
    /// change to the settings writes it with the rest.
    pub(crate) fn with_usual_reader(&mut self, here: impl FnOnce(&Summarizer) -> bool) {
        if self.reader_choice() == ReaderChoice::Never {
            let usual = usual_reader();
            if here(&usual) {
                self.summarizer = usual;
            }
        }
    }
    /// Whether the keys were read with these settings: the one refusal, for whatever needs them.
    pub(crate) fn keys_read(&self) -> Result<(), String> {
        match &self.keyless {
            Some(why) => Err(format!("airband's keys could not be read here ({why})")),
            None => Ok(()),
        }
    }
    /// The key he gave for a provider. The one rule: a provider has one key here, kept under the provider's id.
    pub(crate) fn key_of(&self, provider: &str) -> Option<String> {
        self.keys.get(provider).map(|k| k.secret.to_string())
    }
    /// Keep a provider's key, under the provider's own id. A new one takes the place of the one before, wherever
    /// that one was in use.
    pub(crate) fn keep_key(&mut self, provider: &str, secret: String) {
        let was = self.key_of(provider);
        if self.summarizer.kind == provider && Some(&self.summarizer.key) == was.as_ref() {
            self.summarizer.key = secret.clone();
        }
        self.keys.insert(provider.to_string(), StoredKey { provider: provider.to_string(), secret: secret.into() });
    }
    /// The harnesses a new agent can be started with, each once. Which starts one is `launch::starter`'s alone to
    /// say, and never by where it stands here.
    pub(crate) fn tools(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        self.launchers.values().for_each(|l| if !out.contains(&l.harness) { out.push(l.harness.clone()) });
        out.retain(|h| !h.is_empty());
        out
    }
}

pub(crate) mod secret;
pub(crate) use secret::Secret;

/// The summarizer as the settings file has it: without its key, which is its provider's kept key.
fn without_key<S: serde::Serializer>(using: &Summarizer, to: S) -> Result<S::Ok, S::Error> {
    Summarizer { key: String::new(), ..using.clone() }.serialize(to)
}

#[derive(Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub(crate) struct PairedRadio {
    pub(crate) name: String,
    /// 32 random bytes as hex, shared with that radio and nobody else, the relay included.
    pub(crate) secret: Secret,
}

/// What is known of one paired client beyond its secret. Every field is optional: a pairing made by `airband
/// pair` has none until its client says which device it is.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct ClientNote {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) kind: Option<airband_core::join::ClientKind>,
    /// The device id it says it is: a label that groups its pairings on his computers, never who it is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) device: Option<String>,
    /// When it was added from another client, in seconds since 1970.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) added: Option<u64>,
    /// The pairing name of the client that added it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) added_by: Option<String>,
    /// A hash of the one-time key it was added for: the same key asked again gets this pairing again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) key: Option<String>,
}

/// Another of his computers, as his phone introduced it to this one.
#[derive(Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub(crate) struct Peer {
    /// What the other computer is called (its station), as the phone said it.
    pub(crate) name: String,
    /// Which side of the pair this computer is: it pulls the channel toward this side, and calls the other.
    pub(crate) side: airband_core::peer::Side,
    /// The pair's 32 random bytes as hex, which the phone made for these two computers alone.
    pub(crate) secret: Secret,
    /// The relay the other computer pulls at.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) relay: Option<String>,
}

impl Peer {
    /// What both computers call the pair ([`airband_core::peer::pair_of`]).
    pub(crate) fn pair(&self) -> String {
        airband_core::peer::pair_of(&self.secret).unwrap_or_default()
    }
}

impl std::fmt::Debug for Peer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Peer").field("name", &self.name).field("side", &self.side).field("relay", &self.relay).finish_non_exhaustive()
    }
}

#[cfg(test)]
impl PairedRadio {
    /// It as a settings file written by hand has it, secret and all: for a test's settings.
    pub(crate) fn in_the_clear(&self) -> serde_json::Value {
        serde_json::json!({ "name": self.name, "secret": &*self.secret })
    }
}

impl std::fmt::Debug for Config {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Config").field("port", &self.port).field("station", &self.station).field("relay", &self.relay).field("pairings", &self.pairings).field("peers", &self.peers).field("peers_on", &self.peers_on).field("peers_move", &self.peers_move).finish_non_exhaustive()
    }
}
impl std::fmt::Debug for StoredKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StoredKey").field("provider", &self.provider).finish_non_exhaustive()
    }
}
impl std::fmt::Debug for PairedRadio {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PairedRadio").field("name", &self.name).finish_non_exhaustive()
    }
}

/// airband's own relay. It is open to anyone, sees only sealed messages, and limits how much each may ask.
pub(crate) const RELAY: &str = "https://relay.airband.dev";
fn default_relay() -> Option<String> {
    Some(RELAY.into())
}
/// The port the tower listens on unless the settings say another.
pub(crate) const DEFAULT_PORT: u16 = 7373;
fn default_port() -> u16 {
    DEFAULT_PORT
}
/// This computer's account that airband runs as, as the system has it (not as the environment says, which a
/// test or a tool may have changed).
pub(crate) struct Account {
    pub(crate) login: String,
    pub(crate) home: String,
}
#[cfg(unix)]
pub(crate) fn account() -> Option<Account> {
    let text = |p: *const libc::c_char| if p.is_null() { String::new() } else { unsafe { std::ffi::CStr::from_ptr(p) }.to_string_lossy().into_owned() };
    let pw = unsafe { libc::getpwuid(libc::getuid()) };
    if pw.is_null() {
        return None;
    }
    let (login, home) = unsafe { (text((*pw).pw_name), text((*pw).pw_dir)) };
    Some(Account { login, home })
}
/// On Windows: his sign-in name and profile folder, as Windows sets them for every program he runs.
#[cfg(windows)]
pub(crate) fn account() -> Option<Account> {
    let login = std::env::var("USERNAME").ok().filter(|n| !n.is_empty())?;
    // his real profile folder, never a test's stand-in for it
    Some(Account { login, home: std::env::var("USERPROFILE").unwrap_or_default() })
}
pub(crate) use airband_core::encode::random_hex;
/// How long, in seconds, a harness waits for him on the phone when his settings do not say: fifteen minutes,
/// which is as long as Claude Code lets its permission hook run (`HOOKS` in its adapter).
fn default_permission_wait() -> u64 {
    900
}
/// The default before it was fifteen minutes. Every settings file saved until then holds it, though nothing ever
/// asked for it, so it is read as the default: the user gets today's, and a file saved now leaves it out.
const OLD_DEFAULT_PERMISSION_WAIT: u64 = 180;
fn permission_wait_kept<'de, D: serde::Deserializer<'de>>(d: D) -> Result<u64, D::Error> {
    let kept = <u64 as serde::Deserialize>::deserialize(d)?;
    Ok(if kept == OLD_DEFAULT_PERMISSION_WAIT { default_permission_wait() } else { kept })
}
fn is_default_permission_wait(wait: &u64) -> bool {
    *wait == default_permission_wait()
}
/// A new token, kept as a secret.
fn new_secret_token() -> Secret {
    new_token().into()
}
fn new_token() -> String {
    random_hex(24)
}

/// His home folder. A test never gets his real one: it gets a folder of its own under the system's temporary
/// one, or the one it put in place (`tests_home::set`).
pub(crate) fn home() -> PathBuf {
    #[cfg(test)]
    return tests_home::get();
    // Windows' own say first there: HOME is often unset, and set by a shell (Git Bash, which runs some coding tools'
    // hooks) it can be somewhere else, and a hook and the tower would then keep their files apart
    #[cfg(all(not(test), windows))]
    return std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(PathBuf::from).expect("no home directory (USERPROFILE or HOME)");
    #[cfg(all(not(test), not(windows)))]
    std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).map(PathBuf::from).expect("no home directory (HOME or USERPROFILE)")
}
pub(crate) fn dir() -> PathBuf {
    home().join(".airband")
}

#[cfg(test)]
pub(crate) mod tests_home {
    use std::path::PathBuf;
    thread_local!(static HOME: std::cell::RefCell<Option<PathBuf>> = const { std::cell::RefCell::new(None) });
    /// Give this test thread a home of its own.
    pub(crate) fn set(home: PathBuf) {
        HOME.with(|h| *h.borrow_mut() = Some(home));
    }
    pub(crate) fn get() -> PathBuf {
        HOME.with(|h| h.borrow().clone()).unwrap_or_else(|| std::env::temp_dir().join(format!("airband-test-home-{}", std::process::id())))
    }
}

mod file;
pub(crate) use file::*;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_launcher_for_other_kinds_of_computer_is_not_offered_here() {
        let all: Vec<&Launcher> = airband_core::catalog::built().tools.iter().flat_map(|t| t.launchers.iter()).collect();
        let elsewhere: Vec<&str> = all.iter().filter(|l| !l.runs_here()).map(|l| l.name.as_str()).collect();
        assert!(!elsewhere.is_empty() || cfg!(not(windows)), "the one in tmux is for Macs and Linux only");
        let here = with_built_in(BTreeMap::new());
        assert!(elsewhere.iter().all(|name| !here.contains_key(*name)));
        assert_eq!(here.len(), all.len() - elsewhere.len());
        // what says nothing of where it works works everywhere
        assert!(Launcher::default().runs_on("windows") && Launcher { os: vec!["macos".into()], ..Launcher::default() }.runs_on("macos"));
        assert!(!Launcher { os: vec!["macos".into(), "linux".into()], ..Launcher::default() }.runs_on("windows"));
    }

    #[test]
    fn a_hook_reaches_the_tower_by_port_and_token_alone_and_a_file_it_cannot_read_says_why() {
        let home = std::env::temp_dir().join(format!("airband-reach-{}", random_hex(4)));
        tests_home::set(home.clone());
        assert!(reach().unwrap().is_none(), "no file: nothing to reach");
        std::fs::create_dir_all(dir()).unwrap();
        // the keys' places hold marks the vault would have to open; reaching the tower never asks it
        std::fs::write(file(), serde_json::json!({ "port": 7400, "token": "own", "radio_token": { "kept": "radio_token" } }).to_string()).unwrap();
        let r = reach().unwrap().unwrap();
        assert_eq!((r.port, r.token.as_str()), (7400, "own"));
        std::fs::write(file(), "not json").unwrap();
        assert!(reach().is_err());
        assert!(read_from(&file()).is_err(), "why it cannot be read is said, never taken as no file");
        let _ = std::fs::remove_dir_all(home);
    }

    #[test]
    fn the_old_three_minute_default_is_read_as_todays_and_a_wait_of_the_users_own_is_kept() {
        let wait = |v: serde_json::Value| serde_json::from_value::<Config>(serde_json::json!({ "token": "t", "permission_wait": v })).unwrap().permission_wait;
        assert_eq!(wait(serde_json::json!(180)), 900, "the old default, saved into every file, moves on");
        assert_eq!(wait(serde_json::json!(60)), 60);
        assert_eq!(wait(serde_json::json!(0)), 0, "asking on the phone turned off stays off");
        assert_eq!(serde_json::from_value::<Config>(serde_json::json!({ "token": "t" })).unwrap().permission_wait, 900);
        // the file leaves the default out (the whole file is written only through the vault, so the rule is asked)
        assert!(is_default_permission_wait(&900) && !is_default_permission_wait(&60));
    }

    #[test]
    fn the_settings_debug_shows_no_token_key_or_pairing_secret() {
        let cfg: Config = serde_json::from_value(serde_json::json!({ "token": "TOKEN-ONE", "radio_token": "TOKEN-TWO", "pairings": [{ "name": "phone", "secret": "SECRET-THREE" }] })).unwrap();
        let shown = format!("{cfg:?} {:?}", StoredKey { provider: "maker".into(), secret: "SECRET-FOUR".into() });
        assert!(shown.contains("phone") && shown.contains("maker"));
        for secret in ["TOKEN-ONE", "TOKEN-TWO", "SECRET-THREE", "SECRET-FOUR"] {
            assert!(!shown.contains(secret), "{secret} is shown");
        }
    }

    #[test]
    fn a_change_is_made_to_the_settings_as_the_file_has_them_then() {
        let dir = std::env::temp_dir().join(format!("airband-change-{}", random_hex(6)));
        airband_io::files::make_folder(&dir).unwrap();
        // its keys are kept beside it, never with his
        crate::vault::tests_folder::set(dir.clone());
        let path = dir.join("config.json");
        change_at(&path, |c| {
            c.pairings.push(PairedRadio { name: "phone".into(), secret: "s1".into() });
            Ok(())
        })
        .unwrap();
        // read by one command, then a pairing made by another before the first one writes
        let stale = read_from(&path).unwrap().unwrap();
        change_at(&path, |c| {
            c.pairings.push(PairedRadio { name: "pad".into(), secret: "s2".into() });
            Ok(())
        })
        .unwrap();
        change_at(&path, |c| {
            c.lan = !stale.lan;
            Ok(())
        })
        .unwrap();
        let now = read_from(&path).unwrap().unwrap();
        assert_eq!(now.pairings.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["phone", "pad"], "the pairing made in between is kept");
        assert_eq!(now.lan, !stale.lan);
        // a change that refuses writes nothing
        let before = airband_io::files::read_text(&path).unwrap();
        assert!(change_at(&path, |_| Err::<(), _>("no".to_string())).is_err());
        assert_eq!(airband_io::files::read_text(&path).unwrap(), before);
        airband_io::files::remove_folder(&dir).ok();
    }

    #[test]
    fn a_settings_file_that_cannot_be_read_is_an_error_never_no_file() {
        let dir = std::env::temp_dir().join(format!("airband-cfg-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.json");
        assert!(existing(&path).unwrap().is_none(), "no file is no file");
        std::fs::write(&path, b"{\"token\": \"\xff\"}").unwrap();
        assert!(existing(&path).is_err(), "a byte that is not text is an error, not an empty file");
        assert_eq!(std::fs::read(&path).unwrap(), b"{\"token\": \"\xff\"}", "and the file is left as it was");
        std::fs::write(&path, "{ not json").unwrap();
        assert!(existing(&path).is_err());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    #[cfg(unix)]
    fn a_save_whose_file_cannot_be_written_leaves_every_key_its_file_marks() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("airband-cfg-keys-{}", random_hex(4)));
        std::fs::create_dir_all(dir.join("vault")).unwrap();
        crate::vault::tests_folder::set(dir.join("vault"));
        let path = dir.join("config.json");
        let key = |provider: &str| StoredKey { provider: provider.into(), secret: format!("sk-{provider}-0123456789").into() };
        let mut cfg = parse("{}", &path).unwrap();
        cfg.keys.insert("one".into(), key("one"));
        cfg.keys.insert("two".into(), key("two"));
        save_at(&cfg, &path, &hold_at(&path).unwrap()).unwrap();
        let first = crate::vault::get().unwrap().len();
        // "two" is dropped, and the file cannot be written: the file still marks it, so it is still kept
        cfg.keys.remove("two");
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o500)).unwrap();
        let failed = save_at(&cfg, &path, &hold_at(&path).unwrap());
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).unwrap();
        assert!(failed.is_err());
        let kept = parse(&std::fs::read_to_string(&path).unwrap(), &path).expect("every key its file marks is there");
        assert_eq!(kept.keys.len(), 2);
        assert_eq!(crate::vault::get().unwrap().len(), first);
        // written: only what it marks is kept
        save_at(&cfg, &path, &hold_at(&path).unwrap()).unwrap();
        assert_eq!(crate::vault::get().unwrap().len(), first - 1);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn keys_that_could_not_be_had_once_do_not_block_every_later_read() {
        // settings read without their keys are never saved; the next read, which has them, is its own
        let mut without = parse("{}", &file()).unwrap();
        without.keyless = Some("the keychain was locked".into());
        assert!(render(&without, &file()).is_err());
        assert_eq!(parse("{}", &file()).unwrap().keyless, None);
    }

    #[test]
    fn nothing_is_chosen_until_he_chooses_it() {
        let cfg = parse("{}", &file()).unwrap();
        // no model writes summaries and no launcher is the usual one
        assert!(cfg.summarizer.is_none() && cfg.launcher.is_none());
        // his usual, once he has one, is read and written as its id
        let cfg = parse(r#"{"launcher":"mine"}"#, &file()).unwrap();
        assert_eq!(cfg.launcher, Some(airband_core::ids::LauncherId::new("mine")));
        assert_eq!(secret::seal(&cfg).unwrap().0["launcher"], "mine");
    }

    #[test]
    fn no_secret_of_the_settings_is_ever_written_in_the_clear() {
        let dir = std::env::temp_dir().join(format!("airband-cfg-clear-{}", random_hex(4)));
        std::fs::create_dir_all(dir.join("vault")).unwrap();
        crate::vault::tests_folder::set(dir.join("vault"));
        let path = dir.join("config.json");
        let mut cfg = parse("{}", &path).unwrap();
        cfg.radio_token = "SECRET-ONE".into();
        cfg.relay_admission = Some("SECRET-TWO".into());
        cfg.pairings.push(PairedRadio { name: "phone".into(), secret: "SECRET-THREE".into() });
        cfg.keep_key("maker", "SECRET-FOUR".into());
        cfg.summarizer = crate::providers::Use { kind: "other".into(), offer: "small".into(), key: "SECRET-FIVE".into(), set: Default::default() };
        // the settings are written sealed or not at all
        assert!(serde_json::to_string(&cfg).is_err());
        save_at(&cfg, &path, &hold_at(&path).unwrap()).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        for secret in ["SECRET-ONE", "SECRET-TWO", "SECRET-THREE", "SECRET-FOUR", "SECRET-FIVE"] {
            assert!(!text.contains(secret), "{secret} is in the file");
        }
        // and read back whole, the summarizer's key as its provider's kept key
        let back = parse(&text, &path).unwrap();
        assert_eq!((&*back.radio_token, back.relay_admission.as_deref(), &*back.pairings[0].secret, back.key_of("maker").as_deref()), ("SECRET-ONE", Some("SECRET-TWO"), "SECRET-THREE", Some("SECRET-FOUR")));
        assert_eq!((back.summarizer.key.as_str(), back.key_of("other").as_deref()), ("SECRET-FIVE", Some("SECRET-FIVE")));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_provider_has_one_key_and_a_new_one_takes_its_place() {
        let mut cfg = parse("{}", &file()).unwrap();
        assert_eq!(cfg.key_of("maker"), None);
        cfg.keep_key("maker", "first".into());
        cfg.summarizer = crate::providers::Use { kind: "maker".into(), offer: "small".into(), key: "first".into(), set: Default::default() };
        cfg.keep_key("maker", "second".into());
        assert_eq!((cfg.key_of("maker").as_deref(), cfg.keys.len(), cfg.summarizer.key.as_str()), (Some("second"), 1, "second"));
        // another provider's key is its own
        cfg.keep_key("other", "third".into());
        assert_eq!((cfg.key_of("maker").as_deref(), cfg.key_of("other").as_deref()), (Some("second"), Some("third")));
    }
}

/// Whether his own coding sessions get airband's tools when he has not said: the one place to change it.
pub(crate) const SESSION_TOOLS: bool = true;
fn session_tools_default() -> bool {
    SESSION_TOOLS
}
fn is_session_tools_default(on: &bool) -> bool {
    *on == SESSION_TOOLS
}
