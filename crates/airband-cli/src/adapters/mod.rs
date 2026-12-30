//! Adapters: each turns one harness's own notifications into `airband.agent/1` events and posts them to the tower
//! on this machine. An adapter never holds its harness up: it gives up on the tower after a second and a half,
//! and keeps what the tower did not answer for when it is back (`tower_client`).
//!
//! To put another coding tool on the radio:
//! - with no code, call `airband report` from whatever the tool can run (see `report.rs`);
//! - or give it a row and a folder. Its row, one file in `catalog/tools/`, says what it is called, how the tower
//!   starts one (a tool the tower holds through the Agent Client Protocol needs nothing more for that), and the
//!   facts its code asks of it (`with`: its folder, its program, its files). Its folder, `tools/<tool>/`, holds
//!   everything of that tool's: a `mod.rs` that says what it can do (its [`Harness`]), its account code, its tests and their
//!   fixtures; two lines in `tools/mod.rs` register it (its `mod`, and its entry in
//!   `HARNESSES`). Nothing outside the tool's
//!   folder and its row names it (a test, `named_only_in_their_folders`, reads the shared code for its id). A tool says only what it has: one that reports through hooks says which
//!   (`hooks.rs` puts them in its file and reads the parts every such tool shares), one that is a server to
//!   watch says how (`watch`), and either says how his words get into a session of its own (`reach`, or
//!   `socket` for a session that takes them on a socket of its own), which of its sessions are open now and
//!   which folders it has worked in (`sessions`). Each folder's
//!   `golden.rs` holds its adapter to what it made of real-shaped fixtures (`golden.rs` here).
pub(crate) mod commands;
pub(crate) mod hooks;
pub(crate) mod leave;
pub(crate) mod lines;
pub(crate) mod mcp_servers;
pub(crate) mod report;
pub(crate) mod resets;
pub(crate) mod socket;
pub(crate) mod titles;
pub(crate) mod words;
pub(crate) mod tools;
#[cfg(test)]
mod golden;
#[cfg(test)]
pub(crate) mod move_fixture;
use tools::HARNESSES;
mod accounts;
pub(crate) mod logins;
mod tower_client;
pub(crate) use accounts::*;
pub(crate) use tower_client::*;

use crate::config;
use airband_core::agent::{Agent, AgentEvent, Event, PermissionAsk};
use airband_core::radio::Accounts;
use serde_json::Value;
use std::io::Read;
use std::time::Duration;

/// Conversations a tool started inside another conversation.
type Children = fn(&[String]) -> Vec<String>;
/// The option a launcher takes to carry a chat on under another sign-in, given its name, its command and the
/// session.
pub(crate) type AccountResume = fn(&str, &[String], &str) -> Option<&'static str>;

/// Finds the command a line of his calls, with the commands the agent listed when it has listed them.
pub(crate) type Commands = fn(&Agent, Option<&[airband_core::commands::Listed]>) -> Option<commands::Found>;
/// Puts away a session by its id.
pub(crate) type RestoreSession = Option<Box<dyn FnOnce() -> Result<(), String> + Send>>;
pub(crate) type ReleaseSession = fn(&str) -> Result<RestoreSession, String>;
pub(crate) type PutAway = fn(&str) -> Result<(), String>;
/// A request for leave from an agent held through the Agent Client Protocol, as he is asked it.
pub(crate) type AcpAsk = fn(&Value, &Agent) -> Option<Box<PermissionAsk>>;
/// The record of what an agent held through the Agent Client Protocol has done, for its session.
pub(crate) type AcpRecordOf = fn(&str) -> Box<dyn AcpRecord>;
/// Query usage for an inactive saved login placed in an isolated tool-home directory.
pub(crate) type ReadUsageInDir = fn(&std::path::Path) -> Result<Vec<airband_core::radio::Limit>, &'static str>;
/// Cheap local passive read of the active account's rate limits (e.g. recent session log tail).
pub(crate) type ReadPassiveUsage = fn() -> Option<Vec<airband_core::radio::Limit>>;

/// One coding tool the tower can hear from, by the id its row in the catalogue has, and what it can do: each
/// ability is a set of functions of its own, there or not, so a tool says only what it has.
pub(crate) struct Harness {
    /// What `airband hook <name>` is called with, and what `Agent::harness` says.
    pub(crate) name: &'static str,
    /// For a tool that reports through hooks.
    pub(crate) hooks: Option<&'static Hooked>,
    /// For a tool with no hooks that the tower watches instead: watch it for as long as the tower runs, telling
    /// the tower what is seen. Run on a thread of its own.
    pub(crate) watch: Option<fn(Tower)>,
    /// For a tool that keeps a record of its sessions: which are open now, and where it has worked.
    pub(crate) sessions: Option<&'static Sessions>,
    /// Which conversations belong to another conversation and have no session of their own.
    pub(crate) children: Option<Children>,
    /// For a tool that takes his words into one of its open sessions in a way of its own (`Deliver::Harness`).
    pub(crate) reach: Option<&'static Reach>,
    /// For a tool whose sessions take his words on a socket of their own (`Deliver::Socket`).
    pub(crate) socket: Option<&'static socket::SocketWay>,
    /// A look at one of its agents, when the tool keeps this somewhere the tower can read cheaply. Asked every
    /// couple of seconds while a radio is looking, so it must be quick.
    pub(crate) glance: Option<fn(&Agent) -> Glance>,
    /// For a tool whose record of a session the tower reads as it goes.
    pub(crate) prompts: Option<PromptReader>,
    pub(crate) record: Option<&'static Record>,
    /// For a tool held through the Agent Client Protocol that reads some of it in a way of its own.
    pub(crate) acp: Option<&'static Acp>,
    /// A launcher that accepts an explicit account change on a resumed print turn.
    pub(crate) account_resume: Option<AccountResume>,
    /// What one of its sessions runs with (model, effort, permission mode), as its own typed records say: what a
    /// take-over carries it on with. Blocks: it may read the tool's files or ask its server.
    pub(crate) ran: Option<fn(&Agent) -> Ran>,
    pub(crate) access: Option<&'static TerminalAccess>,
    /// Reading previous conversation points and resuming at one.
    pub(crate) usage: Option<logins::usage::ReadUsage>,
    /// Run on a background thread after airband switches this tool to another saved account.
    pub(crate) after_account_switch: Option<fn()>,
    /// Query usage for an inactive saved login placed in an isolated tool-home directory.
    pub(crate) usage_in_dir: Option<ReadUsageInDir>,
    /// Cheap local passive read of the active account's rate limits (e.g. recent session log tail).
    pub(crate) passive_usage: Option<ReadPassiveUsage>,
    pub(crate) history: Option<&'static History>,
    /// For a tool whose sessions can be moved to another of his computers (`airband move`): which files make
    /// one, and where they go on the computer it moves to.
    pub(crate) moves: Option<&'static Moves>,
    /// The commands and skills an agent of this tool takes as a turn of his that starts with `/` and a name, for
    /// the folder it works in and on this computer, each with whether its way in runs it, and the files whose
    /// change means the list must be read again. `listed` is what the tool itself listed for the agent's
    /// session, for a tool that lists them that way (held through the Agent Client Protocol). Nothing when the
    /// tool cannot say. Blocks: it may start the tool for a moment to ask it.
    pub(crate) commands: Option<Commands>,
    /// For a tool whose own user-level settings can list MCP servers for its agents: the folder its row's
    /// `mcp_servers.file` is under, when the tool is on this computer (`mcp_servers.rs`).
    pub(crate) mcp: Option<fn() -> Option<std::path::PathBuf>>,
    /// What he still has to set or change for the tool to work with airband, when anything: said by `airband
    /// install` after its own line (a setting of his that keeps what he says from the phone from its sessions,
    /// say, or a version of it airband cannot follow). Nothing when all is well, or for a tool with nothing such.
    pub(crate) advice: Option<fn() -> Option<String>>,
    /// Remove known boilerplate diagnostic warnings emitted inline by the tool before classifying or showing text.
    pub(crate) scrub_text: Option<fn(&str) -> String>,
    /// Install or remove its terminal integration when the user installs or removes airband.
    pub(crate) terminal_plugin: Option<fn(bool) -> Result<(), String>>,
    /// What its row says that only its own code reads, by name: each tool's `Row`. A row is held to these and
    /// `airband_core::catalog::ToolKey` by a test, which is all that reads it.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) row: &'static [&'static str],
}

/// Permission controls for a thread opened outside the tower.
pub(crate) struct TerminalAccess {
    pub(crate) read: fn(&str) -> Option<airband_core::settings::Setting>,
    pub(crate) set: fn(&str, &str) -> Result<(), String>,
}

pub(crate) fn terminal_access(agent: &Agent) -> Option<(&'static TerminalAccess, &str)> {
    let Some(airband_core::agent::Deliver::Harness { name, session }) = &agent.deliver else { return None };
    if name != &agent.harness || session != &agent.id { return None; }
    Some((harness(name)?.access?, session))
}

impl Harness {
    /// A tool known by its id and nothing else: every ability is added to what this returns.
    pub(crate) const fn named(name: &'static str) -> Harness {
        Harness { name, hooks: None, watch: None, sessions: None, children: None, reach: None, socket: None, glance: None, prompts: None, record: None, acp: None, account_resume: None, ran: None, access: None, usage: None, after_account_switch: None, usage_in_dir: None, passive_usage: None, history: None, moves: None, commands: None, mcp: None, scrub_text: None, advice: None, terminal_plugin: None, row: &[] }
    }
}

/// How a tool that reports through hooks is set up and heard.
pub(crate) struct Hooked {
    /// Its hooks file and the events wanted in it. Nothing when the tool is not on this computer.
    pub(crate) file: fn() -> Option<hooks::File>,
    /// A notification of the tool's, as JSON, to the events it means (none, when it means nothing to the tower).
    pub(crate) events: fn(&Value) -> Vec<AgentEvent>,
    /// The tool runs a hook only once he has trusted it, and asks again whenever its file changes.
    pub(crate) trusted: bool,
    /// What the tool wants printed by a hook that has nothing to tell it; nothing for a tool that wants nothing.
    pub(crate) quiet: Option<&'static str>,
    /// For a tool that lets something else answer its permission prompts.
    pub(crate) permission: Option<&'static Permission>,
    /// For a multi-conversation harness whose pre-tool hook identifies which session is about to invoke an
    /// airband MCP tool through a shared daemon process.
    pub(crate) mcp_claim: Option<fn(&Value) -> Option<airband_core::peer::local::McpClaim>>,
}

/// How a tool's permission prompt is put to him through its hook.
pub(crate) struct Permission {
    /// Its notification as the request to put to him, or nothing when the notification is not one.
    pub(crate) ask: fn(&Value) -> Option<PermissionAsk>,
    /// For a tool whose agent can ask him several things in one prompt: the questions in that notification, in
    /// the agent's order, each with the answers it offered. Each is put to him on its own (`ask_each`), and his
    /// answers go back together. Nothing for a tool that asks one thing at a time.
    pub(crate) questions: Option<fn(&Value) -> Vec<airband_core::agent::Asked>>,
    /// For a tool that also shows its prompt itself while the hook waits, and writes down how each call came
    /// out (`PermissionAsk::settled_in`): a watch on that record, asked every few seconds by the tower, which
    /// says once the prompt has been settled at the tool, and how. Nothing where the tool writes nothing of it;
    /// then the request stands until he answers or the time runs out.
    pub(crate) settled: Option<fn(&airband_core::agent::CallRecord) -> Watch>,
    /// How long, in seconds, the tool lets its permission hook run before it ends it with no word: the hook stops
    /// waiting on him a little before that, however many questions are still to put, and says the prompt is
    /// asked at the keyboard now. Ended by the tool first, it could say nothing.
    pub(crate) runs_for: u64,
}

/// How long before its tool ends a permission hook the hook stops waiting on him, so it can still say so.
const HOOK_ENDS_SAY_SO: Duration = Duration::from_secs(20);

/// What a tool's own record says of its sessions.
pub(crate) struct Sessions {
    /// The sessions of this tool's that are open on this computer right now, by the tool's own record of them,
    /// each as an agent the tower can put on the radio and reach. Nothing when the tool cannot say (it is not on
    /// this computer, it is not running): then the tower learns of its sessions only as they report. Asked
    /// every few seconds, so it must be quick. Given the ids of the tool's sessions on the radio now, for a tool
    /// whose record does not say which are open (what is on the radio already is what is known of it).
    pub(crate) open: fn(on_radio: &[String]) -> Option<Listing>,
    /// The folders this tool has had sessions in, by its own record, each with when the last one was.
    pub(crate) worked: fn() -> Vec<Worked>,
}

/// How his words get into a session of a tool's own that is already open.
pub(crate) struct Reach {
    /// Put his words into the session, as a turn of his own (`Deliver::Harness`).
    pub(crate) deliver: fn(&str, &str) -> Result<(), String>,
    /// Put the session away, for a tool that has such a thing: it is then no longer one of the open ones, and
    /// what it did is kept.
    pub(crate) put_away: Option<PutAway>,
    /// Put away the native record if its server still advertises a session after its holder ends.
    pub(crate) after_held_end: Option<PutAway>,
    /// Release just this live session for a holder, keeping its history available for resume.
    pub(crate) release_session: fn(&Agent) -> Option<ReleaseSession>,
}

/// How a tool's sessions move to another of his computers ([`airband_core::peer::moving`]). The tool's own
/// files are the session: what is moved is what it reads when it carries one on, and nothing else of its.
pub(crate) struct Moves {
    /// The files that make this agent's session, read where they are now. Blocks: it reads the tool's files.
    pub(crate) files: fn(&Agent) -> Result<Moving, String>,
    /// Put a session's files where the tool looks for a session that works in `cwd`, saying in them that it
    /// works there now. Blocks: it writes the tool's files.
    pub(crate) place: fn(&Placing) -> Result<(), String>,
}

/// One session's files, as they leave.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Moving {
    /// What its tool calls the session: what carries it on.
    pub(crate) session: String,
    /// Each file by the name it moves under (a path below the place its tool keeps sessions, `/` between
    /// names, as [`airband_core::peer::moving::name_fits`] takes it) and its bytes, read whole.
    pub(crate) files: Vec<(String, Vec<u8>)>,
}

/// One session's files, as they arrive.
pub(crate) struct Placing<'a> {
    pub(crate) session: &'a str,
    /// The folder it worked in on the computer it came from, as that computer writes it.
    pub(crate) was: &'a str,
    /// The folder it works in here.
    pub(crate) cwd: &'a str,
    pub(crate) files: &'a [(String, Vec<u8>)],
}

/// The replies a tool can branch from, and how it persists the selected history.
pub(crate) struct History {
    pub(crate) read: fn(&Agent) -> Result<airband_core::history::ConversationHistory, String>,
    /// Materialize a new native session and return its id. Some tools assign their own.
    pub(crate) branch: fn(&Agent, &str, &str, &str) -> Result<String, String>,
}

pub(crate) fn history(name: &str) -> Option<&'static History> {
    harness(name)?.history
}

/// How sessions of this tool move, when they can.
pub(crate) fn moves(harness: &str) -> Option<&'static Moves> {
    self::harness(harness).and_then(|h| h.moves)
}

/// Read new user prompts and return the cursor just past the last complete record.
pub(crate) type PromptReader = fn(&Agent, u64) -> (Vec<Told>, u64);

/// What a tool's record of a session says as it goes.
pub(crate) struct Record {
    /// The files and commands of an agent's latest steps, newest first, as the tool wrote them. For working
    /// out which project it is working on; asked now and then, not on every look.
    pub(crate) touched: fn(&Agent) -> Vec<String>,
    /// The steps an agent has taken since a moment (milliseconds since 1970), oldest first, each as the few
    /// words the tool has for it: what it set out to do, not how it went.
    pub(crate) steps: fn(&Agent, u64) -> Vec<String>,
    /// Where its latest turn stands, by what the tool's record says last: for a turn whose end the tool sent no
    /// word of. Read only of one thought at work that has written nothing for a while.
    pub(crate) turn: fn(&Agent) -> Turn,
    /// What its latest turn said as it ended, by the tool's record: for a turn that ended with no word from its
    /// tool. Nothing for a turn still going, one that ended any other way, or one that said nothing.
    pub(crate) closing: fn(&Agent) -> Option<Closing>,
    /// When its record and its helpers' records were last written, and whether a tool call in it is open now:
    /// what says whether it is doing anything, for a turn whose tool sends no word as it goes.
    pub(crate) heard: fn(&Agent) -> Heard,
    /// What its latest turn's record says of why it failed: for a turn that failed with no word from its tool.
    pub(crate) failed: fn(&Agent) -> Failed,
}

/// What a tool says of a turn that failed ([`Record::failed`]): why, typed, by a code its row names, its own
/// words for it, and when the account's allowance comes back if they say ([`resets::read`]). Any can be missing;
/// the tower tells him all the same (`airband_core::failure::line`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Failed {
    pub(crate) failure: Option<airband_core::failure::Failure>,
    pub(crate) words: Option<String>,
    pub(crate) resets: Option<airband_core::failure::Resets>,
}

impl Failed {
    /// A tool's code and words for a failed turn, with when it resets read out of the words by its row.
    pub(crate) fn read(tool: &str, failure: Option<airband_core::failure::Failure>, words: Option<String>) -> Failed {
        let (words, resets) = resets::read(tool, words);
        Failed { failure, words, resets }
    }
}

/// What a tool's code for a failure is, by its row in the catalogue in use (`failures`), so a code a tool adds
/// later is read once a later copy names it.
pub(crate) fn failure(tool: &str, code: &str) -> Option<airband_core::failure::Failure> {
    airband_core::catalog::current().tools.iter().find(|t| t.id == tool).and_then(|t| airband_core::failure::of(t, code))
}

/// What an agent's record says of whether it is doing anything now ([`Record::heard`]).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Heard {
    /// When its own record was last written, in milliseconds since 1970.
    pub(crate) written: Option<u64>,
    /// When the record of any helper of its own (a subagent) was last written.
    pub(crate) helpers: Option<u64>,
    /// A tool call it made has no result yet: it is at work however long the call runs.
    pub(crate) calling: bool,
    /// What an open call in the record says it is doing right now (for example, an intentional sleep or wait).
    pub(crate) doing: Option<String>,
}

/// What a session runs with, each as its tool's own records say: what a take-over carries it on with, and
/// never anything in place of what they do not say.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Ran {
    pub(crate) model: Said,
    pub(crate) effort: Said,
    pub(crate) mode: Said,
}

impl Ran {
    /// What its records do not say taken as none set, so it is carried on with what its tool gives a session
    /// that sets none (his defaults for new chats): for one the computer's restart ended, which would otherwise
    /// not run at all.
    pub(crate) fn unsaid_as_unset(self) -> Ran {
        let unset = |said: Said| if said == Said::Unsaid { Said::Unset } else { said };
        Ran { model: unset(self.model), effort: unset(self.effort), mode: unset(self.mode) }
    }
}

/// One of the settings a session runs with, as its tool's records say.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) enum Said {
    /// This one, by its tool's own id for it: for a permission mode, the id the tool's held launcher has for it.
    Is(String),
    /// None is set: it runs with what its tool gives a session that sets none, as one carried on with none does.
    Unset,
    /// Its records do not say.
    #[default]
    Unsaid,
    /// They say, and it is none that its held launcher has: for Codex, an approval and sandbox that are not one
    /// of the modes its held program offers.
    Unlisted,
}

/// What this agent's session runs with, as its tool's records say. Nothing is said for a tool that cannot.
pub(crate) fn ran(agent: &Agent) -> Ran {
    harness(&agent.harness).and_then(|h| h.ran).map(|ran| ran(agent)).unwrap_or_default()
}

/// Where an agent's latest turn stands, by its tool's record.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Turn {
    /// Still going: a tool call it made has no result yet, or the model has yet to answer.
    Going,
    /// Over, and how.
    Ended(airband_core::agent::TurnEnded),
    /// The record does not say: none, or it ends part way through a line.
    Unsaid,
}

/// What a turn said as it ended, as its tool's record has it ([`Record::closing`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Closing {
    /// Its last answer, whole.
    pub(crate) text: String,
    /// The record's own id for that answer, when it gives one. The tool's word of the same turn's end carries
    /// it too, so whichever comes second is known for the same turn.
    pub(crate) turn: Option<String>,
}

/// The tool can recognize an update from a holder that predates marked commentary.
pub(crate) type RecoverUpdate = fn(&str, &str, Option<&str>) -> Option<String>;

/// How to check a preview from an older holder against the tool's own public messages.
pub(crate) fn recover_update(name: &str) -> Option<RecoverUpdate> {
    harness(name)?.acp?.recover
}

/// Strip known tool-emitted boilerplate diagnostic warnings from an incoming event before classification or
/// display. Returns `false` when the event carried only that warning and should be dropped.
pub(crate) fn scrub_event(tool: &str, event: &mut Event) -> bool {
    let Some(scrub) = harness(tool).and_then(|h| h.scrub_text) else { return true };
    match event {
        Event::Activity { text, .. } | Event::Notice { text, .. } => {
            *text = scrub(text);
            !text.is_empty()
        }
        Event::Said { text, .. } => {
            *text = scrub(text);
            if text.is_empty() {
                *event = Event::Stopped { why: None, ended: None, failure: None, resets: None };
            }
            true
        }
        Event::Stopped { why, .. } => {
            if let Some(text) = why {
                *text = scrub(text);
                if text.is_empty() {
                    *why = None;
                }
            }
            true
        }
        _ => true,
    }
}

/// Some holders report a provider error as an answer, even when the turn failed.
/// Recognize it at the tower so holders running since before an update work too.
pub(crate) fn held_failure(tool: &str, event: &Event) -> Option<Event> {
    use airband_core::agent::TurnEnded;
    let read = harness(tool)?.acp?.failure_in_text?;
    let words = match event {
        Event::Said { text, turn: None, .. } => text,
        Event::Stopped { why: Some(text), ended: None | Some(TurnEnded::Failed), failure: None, .. } => text,
        _ => return None,
    };
    let told = Failed::read(tool, Some(read(words)?), Some(words.clone()));
    Some(Event::Stopped { why: told.words, ended: Some(TurnEnded::Failed), failure: told.failure, resets: told.resets })
}

type FailureInText = fn(&str) -> Option<airband_core::failure::Failure>;

/// What a tool held through the Agent Client Protocol reads in a way of its own.
pub(crate) struct Acp {
    /// Settings that apply only when the holder reports for this program.
    pub(crate) prepare: Option<fn(&mut std::process::Command)>,
    /// The program reads the login once, when it starts.
    pub(crate) login_at_start: bool,
    /// A failure the tool can return as the complete text of a normal answer.
    pub(crate) failure_in_text: Option<FailureInText>,
    /// Given the session, preview and preceding activity, recover the agent's words.
    pub(crate) recover: Option<RecoverUpdate>,
    /// For a tool whose requests for leave say what will be done in a way of its own (its own tool names, its
    /// own fields): the request as he is asked it, or nothing when it says nothing he could answer (it is then
    /// not asked, and so not allowed). The protocol's own reading (`acp.rs`) is used for any other.
    pub(crate) leave: Option<AcpAsk>,
    /// For a tool whose protocol server can end a turn before what it was given is over (one that hands a
    /// command on and ends the turn as it does), and that writes down in a record of its own when each turn is
    /// over and what it said: that record, for one of its sessions. A turn of such a tool is over when its
    /// record says so.
    pub(crate) record: Option<AcpRecordOf>,
    /// For a tool whose forms (`elicitation/create`) put each field's question somewhere of its own rather than
    /// where the protocol has it: that question, read from one field's schema. The protocol's own reading
    /// (`acp.rs`) is used when it gives nothing, and for any other tool.
    pub(crate) form_question: Option<fn(&Value) -> Option<String>>,
}

/// How a request for leave of an agent held through the Agent Client Protocol is put to him.
pub(crate) enum AcpLeave {
    /// By the protocol's own reading of it, the same for every tool.
    Protocol,
    /// By its tool's own reading: the request, or nothing when it says nothing he could answer (it is then not
    /// asked, and so not allowed).
    Own(Option<Box<PermissionAsk>>),
}

/// A held agent's tool's own record of its session's turns (`Acp::record`).
pub(crate) trait AcpRecord: Send {
    /// The files that change as the record is written: each is watched, and the record read again when one
    /// changes.
    fn files(&self) -> Vec<std::path::PathBuf>;
    /// Where the record stands now, before a turn is begun: that turn is read from after here. Nothing when the
    /// record cannot be read.
    fn mark(&self) -> Option<u64>;
    /// The turn begun after `mark`, once the record says it is over: what the agent wrote in it, empty when it
    /// wrote nothing. Nothing while the record does not say it is over.
    fn over(&self, mark: u64) -> Option<String>;
}

/// The record a held agent's tool keeps of one of its sessions' turns, for a tool that keeps one its turns are
/// read by.
pub(crate) fn acp_record(harness_name: &str, session: &str) -> Option<Box<dyn AcpRecord>> {
    harness(harness_name)?.acp?.record.map(|record| record(session))
}

/// How a held agent's tool asks the question of one field of a form, when it has a way of its own.
pub(crate) fn acp_form_question(harness_name: &str) -> Option<fn(&Value) -> Option<String>> {
    harness(harness_name)?.acp?.form_question
}

pub(crate) fn prepare_acp(name: &str, command: &mut std::process::Command) {
    if let Some(prepare) = harness(name).and_then(|h| h.acp).and_then(|acp| acp.prepare) {
        prepare(command);
    }
}

/// A request for leave of a held agent, as its tool reads it.
pub(crate) fn acp_leave(request: &Value, agent: &Agent) -> AcpLeave {
    match harness(&agent.harness).and_then(|h| h.acp).and_then(|acp| acp.leave) {
        Some(leave) => AcpLeave::Own(leave(request, agent)),
        None => AcpLeave::Protocol,
    }
}

/// A session its tool says is open: who it is, where, and how his words reach it.
#[derive(Debug, Clone)]
pub(crate) struct Open {
    pub(crate) agent: Agent,
    /// Its tool says it is doing nothing right now. One the tower first learns of this way starts out
    /// waiting for him, not working; what it does after that comes with its own reports.
    pub(crate) idle: bool,
}

/// What a tool says is open now, and whether that is all of it.
#[derive(Debug, Clone)]
pub(crate) struct Listing {
    pub(crate) open: Vec<Open>,
    /// Every record the tool keeps of an open session was read. One that could not be (the tool was writing it
    /// just then) may be a session that is still open: none that is missing from `open` is taken to have ended
    /// on this look. A session's end is then told by its process going.
    pub(crate) whole: bool,
}
impl Listing {
    /// What a tool lists in one answer: all of it.
    pub(crate) fn whole(open: Vec<Open>) -> Listing {
        Listing { open, whole: true }
    }
}

/// A folder a tool has had a session in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Worked {
    pub(crate) folder: String,
    /// When its latest session there was last written to, in milliseconds since 1970.
    pub(crate) at: u64,
}

/// Sessions on the radio outside a holder, including those heard only through hooks when asked.
pub(crate) type Listed = Box<dyn Fn(&str, bool) -> Vec<String> + Send>;

/// Forget a batch of helpers the tool identified, including their archived or hidden rows.
type ForgetChildren = Box<dyn Fn(&str, &[String]) + Send>;

/// What a watcher is given of the tower it runs in.
pub(crate) struct Tower {
    /// Hand the tower an event. False when it was not taken: it should be offered again.
    pub(crate) event: Box<dyn Fn(AgentEvent) -> bool + Send>,
    /// Is this session of the tool's one the tower runs itself? Those are reported by their own driver.
    pub(crate) holds: Box<dyn Fn(&str) -> bool + Send>,
    /// A session its tool lists as open. The tower puts it on the radio if it is not there, and marks it as
    /// one its tool lists. False when it was not taken: it should be offered again.
    pub(crate) found: Box<dyn Fn(Agent, bool) -> bool + Send>,
    /// Sessions listed as open now or before the tower last stopped. Pass true to include hook-only
    /// and put-away rows when checking for helpers. Absence from an open list alone means nothing.
    pub(crate) listed: Listed,
    pub(crate) forget_children: ForgetChildren,
    /// Has this session reported by its tool's hooks? One that has asks for leave by its hook.
    #[cfg_attr(not(unix), allow(dead_code, reason = "asked only by a watcher that runs on unix"))]
    pub(crate) hooked: Box<dyn Fn(&str) -> bool + Send>,
}

/// Something he said to an agent directly, at its keyboard.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Told {
    /// The harness's own id for it: the same words are never taken twice.
    pub(crate) id: String,
    /// When he said it, in milliseconds since 1970.
    pub(crate) at: u64,
    /// His words, as he typed them. Empty when he gave it only a picture.
    pub(crate) text: String,
    /// Pictures he gave it with those words, as the files' own bytes. At most four.
    pub(crate) images: Vec<Vec<u8>>,
    /// False for something the tower passed on to the agent, seen here at the moment the agent took it in:
    /// that is how the tower knows a message of his has been read.
    pub(crate) his: bool,
}

/// What a look at an agent can tell. Anything the harness cannot say is left out.
#[derive(Default, Debug, PartialEq, Eq)]
pub(crate) struct Glance {
    /// What it is doing right now, in a few words.
    pub(crate) doing: Option<String>,
    /// The model it runs on, as a person would say it, as its tool names it.
    pub(crate) model: Option<String>,
    /// How hard it is set to think: "high".
    pub(crate) effort: Option<String>,
}

/// What a coding tool's row tells the code that speaks to it (`Tool::with`): the program's name, an address.
/// Always from the rows this build came with. Empty when the row does not say.
pub(crate) fn row_says(tool: &str, what: impl airband_core::catalog::Key) -> String {
    tool_row(tool).map(|t| t.told(what).to_string()).unwrap_or_default()
}

/// A coding tool's row as built into this program: what the code that speaks to it does is never a fetched
/// copy's to change. The one lookup of a tool's row by its id for that; only names shown to him come from the
/// copy in use (`called`).
/// The environment airband sets for a program of this tool it starts itself, as its row says (`own_env`).
pub(crate) fn own_env(tool: &str) -> Vec<(String, String)> {
    tool_row(tool)
        .and_then(|t| t.said(airband_core::catalog::ToolKey::OwnEnv))
        .and_then(Value::as_object)
        .map(|m| m.iter().filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_string()))).collect())
        .unwrap_or_default()
}

pub(crate) fn tool_row(tool: &str) -> Option<&'static airband_core::catalog::Tool> {
    airband_core::catalog::built().tools.iter().find(|t| t.id == tool)
}

/// What a coding tool and its maker are called, as its row has them.
pub(crate) fn called(tool: &str) -> (String, String) {
    airband_core::catalog::current().tools.iter().find(|t| t.id == tool).map(|t| (t.name.clone(), t.maker.clone())).unwrap_or_default()
}


/// How a request for leave was settled at the tool itself, as its record of the call says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Settled {
    /// At its keyboard, by him: allowed or refused there.
    There,
    /// By the tool itself, by its own rules, with nobody's answer: refused.
    RefusedByTool,
}

/// A watch on the record of one call: nothing while its prompt still waits, how it was settled once it is.
pub(crate) type Watch = Box<dyn FnMut() -> Option<Settled> + Send>;

/// The watch on where this call's outcome is written down, by the harness the request came from.
pub(crate) fn settled(harness_name: &str, record: &airband_core::agent::CallRecord) -> Option<Watch> {
    Some(harness(harness_name)?.hooks?.permission?.settled?(record))
}

fn harness(name: &str) -> Option<&'static Harness> {
    // shared tests also reach made-up tools, which no list of the real ones has
    #[cfg(test)]
    if name == socket::fixture::ADAPTER.name {
        return Some(&socket::fixture::ADAPTER);
    }
    #[cfg(test)]
    if name == move_fixture::NAME {
        return Some(&move_fixture::ADAPTER);
    }
    HARNESSES.iter().copied().find(|h| h.name == name)
}

/// What to tell him once a tool's hooks are in place; `changed` when the file was written.
pub(crate) fn installed(name: &str, hooked: &Hooked, file: &hooks::File, changed: bool) -> String {
    let called = called(name).0;
    match (hooked.trusted, changed) {
        (true, true) => format!("{called} reports to airband once you allow it: open a new {called} session and trust airband\u{2019}s hooks when it asks. (Set in {}.)", file.path.display()),
        (true, false) => format!("{called} reports to airband (set in {}).", file.path.display()),
        (false, _) => format!("{called} now reports to airband (set in {}).", file.path.display()),
    }
}

/// `airband install`: set up every harness that can be. One line to say for each, then what each still needs
/// him to set or change (`Harness::advice`), hooks or not.
pub(crate) fn install(exe: &std::path::Path, tools: &[String]) -> Result<Vec<String>, String> {
    let mut said = Vec::new();
    for (name, hooked, file) in HARNESSES.iter().filter(|h| tools.is_empty() || tools.iter().any(|t| t == h.name)).filter_map(|h| h.hooks.and_then(|hooked| Some((h.name, hooked, (hooked.file)()?)))) {
        said.push(installed(name, hooked, &file, file.install(exe)?));
    }
    set_terminal_plugins(tools, true)?;
    said.extend(HARNESSES.iter().filter_map(|h| h.advice.and_then(|advice| advice())));
    Ok(said)
}
pub(crate) fn set_terminal_plugins(tools: &[String], on: bool) -> Result<(), String> {
    HARNESSES.iter().filter(|h| tools.is_empty() || tools.iter().any(|t| t == h.name))
        .filter_map(|h| h.terminal_plugin).try_for_each(|plugin| plugin(on))
}

pub(crate) fn uninstall() -> Result<(), String> {
    set_terminal_plugins(&[], false)?;
    HARNESSES.iter().filter_map(|h| (h.hooks?.file)()).try_for_each(|file| file.uninstall())
}

/// What this agent is doing right now and what it runs on, as far as its harness's adapter can tell.
pub(crate) fn glance(agent: &Agent) -> Glance {
    harness(&agent.harness).and_then(|h| h.glance).map(|glance| glance(agent)).unwrap_or_default()
}

/// The files and commands of this agent's latest steps, if its harness's adapter can tell.
pub(crate) fn touched(agent: &Agent) -> Vec<String> {
    harness(&agent.harness).and_then(|h| h.record).map(|r| (r.touched)(agent)).unwrap_or_default()
}

/// The steps this agent has taken since `since`, if its harness's adapter can tell.
pub(crate) fn steps(agent: &Agent, since: u64) -> Vec<String> {
    harness(&agent.harness).and_then(|h| h.record).map(|r| (r.steps)(agent, since)).unwrap_or_default()
}

/// What this agent's record says of whether it is doing anything now; nothing for a tool that keeps none.
pub(crate) fn heard(agent: &Agent) -> Heard {
    harness(&agent.harness).and_then(|h| h.record).map(|r| (r.heard)(agent)).unwrap_or_default()
}

/// Whether this agent's harness's adapter reads its record, so what it does can be heard there.
pub(crate) fn has_record(harness_id: &str) -> bool {
    harness(harness_id).is_some_and(|h| h.record.is_some())
}

/// Where this agent's latest turn stands, if its harness's adapter can tell.
pub(crate) fn turn(agent: &Agent) -> Turn {
    harness(&agent.harness).and_then(|h| h.record).map(|r| (r.turn)(agent)).unwrap_or(Turn::Unsaid)
}

/// What this agent's latest turn said as it ended, if its harness's adapter can read that from its record.
pub(crate) fn closing(agent: &Agent) -> Option<Closing> {
    harness(&agent.harness).and_then(|h| h.record).and_then(|r| (r.closing)(agent))
}

/// What this agent's latest turn's record says of why it failed, if its harness's adapter can read that.
pub(crate) fn failed(agent: &Agent) -> Failed {
    harness(&agent.harness).and_then(|h| h.record).map(|r| (r.failed)(agent)).unwrap_or_default()
}

/// What he has typed to this agent at its keyboard since `from`, if its harness's adapter can tell.
pub(crate) fn told(agent: &Agent, from: u64) -> (Vec<Told>, u64) {
    harness(&agent.harness).and_then(|h| h.prompts).map(|read| read(agent, from)).unwrap_or((Vec::new(), from))
}

/// Start watching every tool that is watched and not hooked, each on a thread of its own. `tower` makes
/// what each is given.
pub(crate) fn watch_all(tower: impl Fn() -> Tower) {
    for watch in HARNESSES.iter().filter_map(|h| h.watch) {
        let tower = tower();
        std::thread::spawn(move || watch(tower));
    }
}

/// Keep the tower's roster in step with what every tool says is open, for as long as the tower runs: a
/// session its tool lists that the tower does not have is put on the radio, and one the tool listed before
/// and lists no longer is signed off. One way for every tool; a tool that cannot say what is open is left
/// to its own reports. Blocks: run it on a thread of its own.
pub(crate) fn find_all(tower: Tower, follows: impl Fn(&str) -> bool) {
    /// How often every tool is asked what is open.
    const FIND_ALL_EVERY: Duration = Duration::from_secs(3);
    // what was last handed to the tower of each session, so that only news is handed over
    let mut told: std::collections::HashMap<String, Value> = Default::default();
    loop {
        for h in HARNESSES.iter().copied().filter(|h| follows(h.name)) {
            if let Some(sessions) = h.sessions {
                let mut listing = (sessions.open)(&(tower.listed)(h.name, false));
                if let Some(children) = h.children {
                    skip_children(h.name, children, listing.as_mut(), &tower, &mut told);
                }
                look(h.name, listing, &tower, &mut told);
            }
        }
        std::thread::sleep(FIND_ALL_EVERY);
    }
}

/// A hook may arrive before the tool records a helper's parent. Check again on each scan, including
/// sessions that never had an open file. Removing a row leaves the parent and its work alone.
fn skip_children(name: &str, children: Children, listing: Option<&mut Listing>, tower: &Tower, told: &mut std::collections::HashMap<String, Value>) {
    let mut ids = (tower.listed)(name, true);
    let on_radio = ids.len();
    if let Some(l) = &listing {
        ids.extend(l.open.iter().map(|o| o.agent.id.clone()));
    }
    let helpers = children(&ids);
    if helpers.is_empty() { return; }
    if let Some(l) = listing {
        l.open.retain(|o| !helpers.contains(&o.agent.id));
    }
    ids.truncate(on_radio);
    ids.retain(|id| helpers.contains(id) && !(tower.holds)(id));
    if !ids.is_empty() {
        (tower.forget_children)(name, &ids);
        for id in ids { told.remove(&id); }
    }
}

/// One look at what one tool lists as open: nothing when it cannot say just now.
fn look(name: &str, listing: Option<Listing>, tower: &Tower, told: &mut std::collections::HashMap<String, Value>) {
    let Some(Listing { open, whole }) = listing else { return };
    // the ones the tower runs itself are reported by their own driver
    // and one session is one session: listed twice in a look, it is taken as the tool first listed it, or the
    // two would be handed over by turns on every look, renaming it each time
    let mut seen = std::collections::HashSet::new();
    let open: Vec<Open> = open.into_iter().filter(|o| !(tower.holds)(&o.agent.id) && seen.insert(o.agent.id.clone())).collect();
    let listed = (tower.listed)(name, false);
    for o in &open {
        let now = serde_json::to_value(&o.agent).expect("an agent writes");
        if (!listed.contains(&o.agent.id) || told.get(&o.agent.id) != Some(&now)) && (tower.found)(o.agent.clone(), o.idle) {
            told.insert(o.agent.id.clone(), now);
        }
    }
    // a session whose record could not be read just now is not one that has ended
    if !whole {
        return;
    }
    for id in listed.iter().filter(|id| !open.iter().any(|o| o.agent.id == **id)) {
        let gone = crate::adapters::agent_with(id.clone(), name);
        if (tower.event)(AgentEvent::new(gone, airband_core::agent::Event::Signoff)) {
            told.remove(id);
        }
    }
}

/// Every folder a coding tool here has had a session in, with the tools that did and when the last one
/// was, newest first. Folders that are gone are left out. Reads each tool's records: not for a hot path.
pub(crate) fn worked_all(follows: impl Fn(&str) -> bool) -> Vec<(String, Vec<String>, u64)> {
    let mut all: Vec<(String, Vec<String>, u64)> = Vec::new();
    for h in HARNESSES.iter().filter(|h| h.sessions.is_some() && follows(h.name)) {
        for w in h.sessions.map(|s| (s.worked)()).unwrap_or_default() {
            match all.iter_mut().find(|(folder, _, _)| *folder == w.folder) {
                Some((_, tools, at)) => {
                    if !tools.iter().any(|t| t == h.name) {
                        tools.push(h.name.to_string());
                    }
                    *at = (*at).max(w.at);
                }
                None => all.push((w.folder, vec![h.name.to_string()], w.at)),
            }
        }
    }
    // Not the ones that are gone, nor the ones in a temporary folder: nothing lasting is there. Which folders
    // are temporary is the system's to say: the one it gives this user (`temp_dir`), and `/tmp`, which POSIX
    // sets aside for that. Each is compared as the disk has it, links followed.
    let passing: Vec<std::path::PathBuf> = [std::env::temp_dir(), "/tmp".into()].into_iter().filter_map(|temp| airband_io::files::real_path(&temp).ok()).collect();
    all.retain(|(folder, _, _)| airband_io::files::real_path(std::path::Path::new(folder)).is_ok_and(|real| real.is_dir() && !passing.iter().any(|temp| real.starts_with(temp))));
    all.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| a.0.cmp(&b.0)));
    all
}

/// The newest record of each folder: many sessions in one folder are one folder.
pub(crate) fn newest(found: impl IntoIterator<Item = Worked>) -> Vec<Worked> {
    let mut by: std::collections::HashMap<String, u64> = Default::default();
    for w in found {
        let at = by.entry(w.folder).or_insert(0);
        *at = (*at).max(w.at);
    }
    by.into_iter().map(|(folder, at)| Worked { folder, at }).collect()
}

/// When a file was last written, in milliseconds since 1970.
pub(crate) fn written(path: &std::path::Path) -> Option<u64> {
    crate::config::stamp_of(path).and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_millis() as u64)
}

/// The commands and skills this agent's tool takes, if its adapter can tell. Blocks.
pub(crate) fn commands(agent: &Agent, listed: Option<&[airband_core::commands::Listed]>) -> Option<commands::Found> {
    harness(&agent.harness)?.commands?(agent, listed)
}

/// His words into a session of a tool's own, by that tool's way in. Blocks.
pub(crate) fn deliver(name: &str, session: &str, words: &str) -> Result<(), String> {
    let h = harness(name).ok_or_else(|| format!("there is no adapter for \"{name}\""))?;
    (h.reach.ok_or_else(|| format!("{name} sessions cannot be reached this way."))?.deliver)(session, words)
}

/// Put a session of a tool's own away, by that tool's way. Blocks.
pub(crate) fn put_away(name: &str, session: &str) -> Result<(), String> {
    match put_away_of(name) {
        Some(put_away) => put_away(session),
        None => Err("Only an agent airband runs can be ended from here.".into()),
    }
}
/// How to release this session without stopping its shared server.
pub(crate) fn session_release(agent: &Agent) -> Option<ReleaseSession> {
    let Some(airband_core::agent::Deliver::Harness { name, session }) = &agent.deliver else { return None };
    if name != &agent.harness || session != &agent.id { return None; }
    (harness(name)?.reach?.release_session)(agent)
}

pub(crate) fn after_held_end(name: &str) -> Option<PutAway> {
    harness(name)?.reach?.after_held_end
}

pub(crate) fn puts_away(name: &str) -> bool {
    put_away_of(name).is_some()
}
fn put_away_of(name: &str) -> Option<PutAway> {
    harness(name)?.reach?.put_away
}

pub(crate) fn names() -> Vec<&'static str> {
    HARNESSES.iter().map(|h| h.name).collect()
}

/// An agent known by its id and its tool alone: no folder, name, process, way in or notes yet. The one
/// constructor for it; anything more is set on what it returns.
pub(crate) fn agent_with(id: impl Into<String>, harness: impl Into<String>) -> Agent {
    Agent { id: id.into(), harness: harness.into(), cwd: None, name: None, title: None, pid: None, deliver: None, meta: Default::default() }
}

/// His words are never in a Debug form: their length only.
impl std::fmt::Debug for Told {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Told").field("id", &self.id).field("at", &self.at).field("text", &crate::unshown(&self.text)).field("images", &self.images.len()).field("his", &self.his).finish()
    }
}

/// A variable this process was started with, empty taken as unset. A test never reads the real environment:
/// it sees only what it put in its own (`test_env::set`), so a test run inside one of his sessions reads nothing
/// of that session's.
pub(crate) fn env(k: &str) -> Option<String> {
    #[cfg(test)]
    return test_env::get(k);
    #[cfg(not(test))]
    std::env::var(k).ok().filter(|v| !v.is_empty())
}

/// A switch only the end-to-end suites set (a stand-in address, a shorter wait, a trace): read only by a build
/// made with the `stand-ins` feature, and by tests. The airband he installs never reads one.
pub(crate) fn stand_in(k: &str) -> Option<String> {
    if cfg!(feature = "stand-ins") || cfg!(test) { env(k) } else { None }
}

/// The path a `file://` address names (RFC 8089, on this computer: no host, or `localhost`), its escapes undone.
/// Nothing for any other address, or one whose path is not text.
pub(crate) fn file_path(uri: &str) -> Option<String> {
    let rest = uri.strip_prefix("file://")?;
    let path = rest.strip_prefix("localhost").unwrap_or(rest);
    path.starts_with('/').then_some(())?;
    let bytes = path.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = std::str::from_utf8(bytes.get(i + 1..i + 3)?).ok()?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    let path = String::from_utf8(out).ok().filter(|p| p.len() > 1)?;
    // on Windows a drive's path is written after the slash (`file:///C:/x`)
    let drive = path.as_bytes().get(1).is_some_and(u8::is_ascii_alphabetic) && path.as_bytes().get(2) == Some(&b':');
    Some(if cfg!(windows) && drive { path[1..].to_string() } else { path })
}

#[cfg(test)]
pub(crate) mod test_env {
    use std::cell::RefCell;
    use std::collections::HashMap;
    thread_local!(static VARS: RefCell<HashMap<String, String>> = RefCell::new(HashMap::new()));
    /// Set a variable in this test thread's own environment.
    pub(crate) fn set(k: &str, v: &str) {
        VARS.with(|m| m.borrow_mut().insert(k.into(), v.into()));
    }
    pub(crate) fn get(k: &str) -> Option<String> {
        VARS.with(|m| m.borrow().get(k).cloned()).filter(|v| !v.is_empty())
    }
    pub(crate) fn clear() {
        VARS.with(|m| m.borrow_mut().clear());
    }
}

/// The folder a coding tool was told to keep its own files in instead of its usual one, by the variable its row
/// names (`home_env`).
pub(crate) fn moved_home(tool: &str) -> Option<std::path::PathBuf> {
    env(&row_says(tool, airband_core::catalog::ToolKey::HomeEnv)).map(std::path::PathBuf::from)
}
/// Where a coding tool keeps its own files: the moved folder, or its usual one under his home (`home`), as its
/// row has them. The one rule for every tool.
pub(crate) fn tool_home(tool: &str) -> std::path::PathBuf {
    home_given(tool, moved_home(tool))
}
fn home_given(tool: &str, moved: Option<std::path::PathBuf>) -> std::path::PathBuf {
    moved.unwrap_or_else(|| crate::config::home().join(row_says(tool, airband_core::catalog::ToolKey::Home)))
}

/// `airband hook <harness>`: read the harness's notification from standard input, translate it, post it.
pub(crate) fn hook(name: Option<&str>) -> Result<(), String> {
    // said aloud, because this is a mistake in someone's setup, not a failure to hide from a running agent
    let unknown = || format!("there is an adapter for: {}. Any other harness can use `airband report`.", names().join(", "));
    let name = name.ok_or_else(|| format!("usage: airband hook <harness>; {}", unknown()))?;
    let adapter = harness(name).ok_or_else(|| format!("no adapter for \"{name}\"; {}", unknown()))?.hooks.ok_or_else(|| format!("{name} does not report through hooks; {}", unknown()))?;
    // what the tool wants to read from a hook that has nothing to say to it
    let quiet = || {
        if let Some(said) = adapter.quiet {
            println!("{said}");
        }
    };
    // the tower's own model calls, and an agent whose holder reports for it, must not report to the tower
    if env(crate::vars::INTERNAL).is_some() {
        quiet();
        return Ok(());
    }
    let mut input = String::new();
    if let Err(e) = std::io::stdin().read_to_string(&mut input) {
        eprintln!("airband: what the tool handed the hook could not be read ({e})");
    }
    let notification: Value = match input.trim() {
        // a hook a tool runs with nothing to hand it
        "" => Value::Null,
        text => serde_json::from_str(text).unwrap_or_else(|e| {
            eprintln!("airband: what the tool handed the hook is not JSON ({e}), so it is read as nothing");
            Value::Null
        }),
    };
    // the harness is about to ask for permission at the keyboard: ask him on the radio first
    if let Some((permission, mut request)) = adapter.permission.and_then(|p| Some((p, (p.ask)(&notification)?))) {
        as_held(&mut request.agent);
        // the tool ends this hook at its own time, however many of his answers are still to come
        let by = std::time::Instant::now() + Duration::from_secs(permission.runs_for).saturating_sub(HOOK_ENDS_SAY_SO);
        // several questions in one prompt: each is put to him on its own, and his answers go back together
        let questions = permission.questions.map(|q| q(&notification)).unwrap_or_default();
        if request.question.is_some() && questions.len() > 1 {
            // a hook gives the tool one reply: his answers together
            if let Ok(answers) = ask_each_by(&request, &questions, None, Some(by)) {
                println!("{}", hooks::decision(false, &one_reply(&questions, &answers), true, None));
            }
            return Ok(());
        }
        // a prompt settled at the tool meanwhile is seen by the tower, which takes the question back
        if let Some((allow, reason, always)) = ask_him_by(&request, by) {
            // from now on, as the tool offered it: its own offers go back as what it keeps
            let kept = always.then(|| &notification["permission_suggestions"]);
            println!("{}", hooks::decision(allow, &reason, request.question.is_some(), kept));
        }
        // no answer in time, or nobody there: print nothing, and the harness asks in its own way
        return Ok(());
    }
    if let Some(claim) = adapter.mcp_claim.and_then(|f| f(&notification)) {
        // Ensure a Remote Control or transiently signed-off session is checked in before the MCP tool call
        // resolves it on the tower, without overwriting its existing metadata or turn state.
        let mut ev = mcp_claim_checkin(name, &claim, &notification);
        as_held(&mut ev.agent);
        post(&ev);
        post_mcp_claim(&claim);
        quiet();
        return Ok(());
    }
    for mut event in (adapter.events)(&notification) {
        as_held(&mut event.agent);
        post(&event);
    }
    quiet();
    Ok(())
}

fn mcp_claim_checkin(harness: &str, claim: &airband_core::peer::local::McpClaim, notification: &Value) -> AgentEvent {
    let mut agent = agent_with(&claim.agent, harness);
    agent.cwd = notification["cwd"].as_str().map(str::trim).filter(|s| !s.is_empty()).map(String::from);
    AgentEvent::new(agent, airband_core::agent::Event::Checkin).via(airband_core::agent::Via::Hook)
}

/// Tell the local tower which session is about to make an MCP tool call under a shared harness daemon.
/// Best-effort: an unreachable or older tower never blocks the tool call.
fn post_mcp_claim(claim: &airband_core::peer::local::McpClaim) {
    let Ok(Some(reach)) = config::reach() else { return };
    drop(TowerHere::reached(&reach, Duration::from_millis(1500))
        .call::<airband_core::agent::at::McpClaim>(None, &Default::default(), Some(claim)));
}

use crate::vars::{HELD, HELD_ID};

/// Whether this hook runs inside an agent the tower holds. Decided here, once, for every harness.
pub(crate) fn held() -> bool {
    env(HELD).is_some() || env(HELD_ID).is_some()
}

/// An agent the tower holds, as it is reported: reached through the input its holder keeps and no other way,
/// with no title of the harness's making (a session carried on in a new process comes with one he never gave
/// it), and known by the id the tower gave it whatever its harness calls the session. True of any harness, so
/// it is said here and not in each adapter.
fn as_held(agent: &mut Agent) {
    if !held() {
        return;
    }
    agent.deliver = Some(airband_core::agent::Deliver::Held);
    agent.title = None;
    if let Some(id) = env(HELD_ID) {
        agent.id = id;
    }
}

#[cfg(test)]
mod held_tests {
    use super::*;

    #[test]
    fn an_agent_the_tower_holds_is_reported_as_held_whatever_its_harness_said() {
        test_env::clear();
        let mut agent = Agent { title: Some("made up by the tool".into()), deliver: Some(airband_core::agent::Deliver::Harness { name: "t".into(), session: "s".into() }), ..agent_with("s", "t") };
        as_held(&mut agent);
        assert_eq!((agent.id.as_str(), agent.title.as_deref()), ("s", Some("made up by the tool")), "not held: left as the harness said");
        assert!(matches!(agent.deliver, Some(airband_core::agent::Deliver::Harness { .. })));
        test_env::set(HELD, "1");
        test_env::set(HELD_ID, "given");
        as_held(&mut agent);
        assert_eq!((agent.id.as_str(), agent.title.as_deref()), ("given", None));
        assert!(matches!(agent.deliver, Some(airband_core::agent::Deliver::Held)));
        test_env::clear();
    }
}

#[cfg(test)]
mod finding {
    use super::*;
    use std::sync::{Arc, Mutex};

    /// A tool that lists whatever the test says is open.
    struct Lists(Mutex<Option<Vec<&'static str>>>, Mutex<bool>);
    impl Lists {
        fn open(&self) -> Option<Listing> {
            let open = self.0.lock().unwrap().clone()?;
            Some(Listing { open: open.into_iter().map(|id| Open { agent: airband_core::agent::Agent { cwd: Some("/x/shop".into()), ..crate::adapters::agent_with(id, "lists") }, idle: true }).collect(), whole: *self.1.lock().unwrap() })
        }
    }

    #[test]
    fn what_a_tool_lists_as_open_goes_on_the_radio_and_what_it_lists_no_longer_is_signed_off() {
        // the tower, as far as a look can tell: what it was handed, and which sessions it has marked as listed
        type Seen = Arc<Mutex<Vec<String>>>;
        let (found, events, listed): (Seen, Seen, Seen) = Default::default();
        let tower = {
            let (found, events, listed, marks) = (found.clone(), events.clone(), listed.clone(), listed.clone());
            Tower {
                event: Box::new(move |e| {
                    // by the event's kind as it is written down, never its debug form
                    let kind = serde_json::to_value(&e.event).ok().and_then(|v| v.get("type").and_then(|t| t.as_str()).map(String::from)).unwrap_or_default();
                    events.lock().unwrap().push(format!("{kind} {}", e.agent.id));
                    true
                }),
                holds: Box::new(|session| session == "held"),
                hooked: Box::new(|_| false),
                found: Box::new(move |agent, _idle| {
                    found.lock().unwrap().push(agent.id.clone());
                    marks.lock().unwrap().push(agent.id);
                    true
                }),
                forget_children: Box::new(|_, _| unreachable!()),
                listed: Box::new(move |_, _| listed.lock().unwrap().clone()),
            }
        };
        let tool = Lists(Mutex::new(Some(vec!["a", "b", "held"])), Mutex::new(true));
        let mut told = Default::default();
        look("lists", tool.open(), &tower, &mut told);
        // the two that are his, not the one the tower runs itself
        assert_eq!(*found.lock().unwrap(), ["a", "b"]);
        // nothing new: nothing is handed over again
        look("lists", tool.open(), &tower, &mut told);
        assert_eq!(found.lock().unwrap().len(), 2);
        assert!(events.lock().unwrap().is_empty());
        // one the tower has from before it last stopped, which the tool no longer lists, and one that closed
        listed.lock().unwrap().push("from-before".into());
        *tool.0.lock().unwrap() = Some(vec!["a"]);
        look("lists", tool.open(), &tower, &mut told);
        let mut gone = events.lock().unwrap().clone();
        gone.sort();
        assert_eq!(gone, ["signoff b", "signoff from-before"]);
        // a record that could not be read on this look ends nobody: "a" is missing from it, and stays
        events.lock().unwrap().clear();
        *tool.1.lock().unwrap() = false;
        *tool.0.lock().unwrap() = Some(vec![]);
        look("lists", tool.open(), &tower, &mut told);
        assert!(events.lock().unwrap().is_empty());
        *tool.1.lock().unwrap() = true;
        // a tool that cannot say what is open just now has nothing signed off on its silence
        *tool.0.lock().unwrap() = None;
        look("lists", tool.open(), &tower, &mut told);
        assert!(events.lock().unwrap().is_empty());
    }

    #[test]
    fn one_session_listed_twice_with_two_names_is_handed_over_once_and_then_left_alone() {
        let found: Arc<Mutex<Vec<Option<String>>>> = Default::default();
        let listed: Arc<Mutex<Vec<String>>> = Default::default();
        let tower = {
            let (found, marks, listed) = (found.clone(), listed.clone(), listed.clone());
            Tower {
                event: Box::new(|_| true),
                holds: Box::new(|_| false),
                hooked: Box::new(|_| false),
                found: Box::new(move |agent, _idle| {
                    found.lock().unwrap().push(agent.title.clone());
                    marks.lock().unwrap().push(agent.id);
                    true
                }),
                forget_children: Box::new(|_, _| unreachable!()),
                listed: Box::new(move |_, _| listed.lock().unwrap().clone()),
            }
        };
        let named = |title: &str| Open { agent: airband_core::agent::Agent { cwd: Some("/x/shop".into()), title: Some(title.into()), ..crate::adapters::agent_with("a", "lists") }, idle: true };
        let mut told = Default::default();
        for _ in 0..5 {
            look("lists", Some(Listing::whole(vec![named("shop"), named("(again) shop")])), &tower, &mut told);
        }
        assert_eq!(*found.lock().unwrap(), [Some("shop".to_string())]);
    }

    #[test]
    fn many_sessions_in_one_folder_are_one_folder_by_its_latest() {
        let mut once = newest([Worked { folder: "/x/shop".into(), at: 5 }, Worked { folder: "/x/garden".into(), at: 7 }, Worked { folder: "/x/shop".into(), at: 9 }]);
        once.sort_by(|a, b| a.folder.cmp(&b.folder));
        assert_eq!(once, [Worked { folder: "/x/garden".into(), at: 7 }, Worked { folder: "/x/shop".into(), at: 9 }]);
    }
}

#[cfg(test)]
mod rows {
    use super::*;

    #[test]
    fn every_coding_tool_in_the_catalogue_has_its_adapter_and_every_adapter_its_row() {
        let rows: Vec<&str> = airband_core::catalog::built().tools.iter().map(|t| t.id.as_str()).collect();
        let mut adapters: Vec<&str> = HARNESSES.iter().map(|h| h.name).collect();
        adapters.sort();
        let mut sorted = rows.clone();
        sorted.sort();
        assert_eq!(adapters, sorted);
        // each is called something, by its row and not by this code
        assert!(rows.iter().all(|id| !called(id).0.is_empty()));
        // and a row says only what its tool's code reads, under the names that code knows, and all of them
        for row in &airband_core::catalog::built().tools {
            let known = harness(&row.id).expect("every tool row has an adapter").row;
            let unknown = airband_core::catalog::unknown(row.with.keys(), &[<airband_core::catalog::ToolKey as airband_core::catalog::Key>::NAMES, known]);
            assert!(unknown.is_empty(), "the row of {} says what nothing reads: {unknown:?}", row.id);
            for name in known {
                assert!(row.with.contains_key(*name), "the row of {} says nothing for {name}", row.id);
            }
        }
    }
}

#[cfg(test)]
mod named_only_in_their_folders {
    use std::path::{Path, PathBuf};

    /// Every Rust file under `dir`, but a tool's own folder and test files.
    fn shared(dir: &Path, found: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(dir).unwrap().flatten() {
            let path = entry.path();
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or_default().to_string();
            if path.is_dir() {
                if !(path.ends_with("adapters/tools") || name == "tests") {
                    shared(&path, found);
                }
            } else if name.ends_with(".rs") && !name.starts_with("tests") && !["golden.rs", "move_fixture.rs"].contains(&name.as_str()) {
                found.push(path);
            }
        }
    }

    /// The lines of a file that are its program: no comments, and none of its test modules.
    fn code(text: &str) -> Vec<(usize, &str)> {
        let lines: Vec<&str> = text.lines().collect();
        let mut kept = Vec::new();
        let mut at = 0;
        while at < lines.len() {
            let line = lines[at].trim();
            if line == "#[cfg(test)]" {
                // a test module to the end of its file (they are last), or the one item under it
                if lines.get(at + 1).is_some_and(|next| next.trim_start().starts_with("mod ") && next.trim_end().ends_with('{')) {
                    break;
                }
                at += 2;
                continue;
            }
            if !line.starts_with("//") {
                kept.push((at + 1, lines[at]));
            }
            at += 1;
        }
        kept
    }

    /// "Nothing outside the tool's folder and its row names it" (this module's own words): no program line of the
    /// shared code (the tower, the phone core, the wire types, files and processes) has a coding tool's id as a
    /// word of its own. A tool's ways go in its folder, as one of its [`super::Harness`] abilities, or in its row.
    #[test]
    fn no_coding_tool_is_named_outside_its_own_folder_and_row() {
        let ids: Vec<String> = airband_core::catalog::built().tools.iter().map(|t| t.id.clone()).collect();
        let words: Vec<String> = ids.iter().flat_map(|id| [format!("\"{id}\""), format!("\"{}\"", id.replace('-', "_"))]).collect();
        let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let mut files = Vec::new();
        for krate in ["airband-cli", "airband-core", "airband-radio", "airband-io", "airband-relay"] {
            shared(&crates.join(krate).join("src"), &mut files);
        }
        let mut named = Vec::new();
        for file in &files {
            let text = std::fs::read_to_string(file).unwrap();
            for (n, line) in code(&text) {
                if let Some(word) = words.iter().find(|w| line.contains(w.as_str())) {
                    named.push(format!("{}:{n} names {word}", file.strip_prefix(crates).unwrap_or(file).display()));
                }
            }
        }
        assert!(!files.is_empty());
        assert!(named.is_empty(), "a coding tool named in shared code:\n{}", named.join("\n"));
    }

    #[test]
    fn mcp_claim_checkin_uses_claim_root_id_and_cwd_without_touching_metadata() {
        let claim = airband_core::peer::local::McpClaim {
            agent: "11111111-2222-3333-4444-555555555555".into(),
            ancestors: vec![42],
            name: "send_to_agent".into(),
            arguments: serde_json::json!({}),
        };
        let ev = super::mcp_claim_checkin("sample-tool", &claim, &serde_json::json!({
            "cwd": "/work/app",
            "modelName": "some-model",
        }));
        assert_eq!(ev.agent.id, claim.agent);
        assert_eq!(ev.agent.harness, "sample-tool");
        assert_eq!(ev.agent.cwd.as_deref(), Some("/work/app"));
        assert!(ev.agent.meta.is_empty());
        assert!(ev.agent.deliver.is_none());
        assert_eq!(ev.event, airband_core::agent::Event::Checkin);
        assert_eq!(ev.via, Some(airband_core::agent::Via::Hook));
    }
}

pub(crate) fn slow_opening(tool: &str) -> bool {
    cfg!(windows) && tool == tools::antigravity_cli::NAME
}

#[cfg(windows)]
pub(crate) use tools::antigravity_cli::{NAME as AGY_HARNESS, terminal_owner as agy_owner};
