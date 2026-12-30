//! Antigravity CLI (`agy`), Google's coding agent, in a terminal he opened himself or held by the tower.
//!
//! An agent the tower starts is held through the Agent Client Protocol (`agy acp`, its row's launcher): its
//! models and how hard it thinks are listed by the session itself, and his words go in as his own turns. Its
//! requests for leave name the tool and give what the tool was given (`rawInput`) in the tool's own fields,
//! so they are read here (`acp_leave`): a command is put to him as the command itself.
//!
//! A session he opened himself reports through Antigravity's hooks, one named entry in its shared hooks file
//! (`config/hooks.json` under its folder). They say when a session starts, when a turn begins (the first call
//! to the model after his prompt) and when it stops, each with the conversation's id, where it works and the
//! model it runs on. What it said is the last answer in its own transcript, whose path the hook gives.
//!
//! What it does not have, and so what such a session does not do here:
//! - no hook that asks leave: its own prompt is not one a hook can answer (`PreToolUse` runs for every tool,
//!   before Antigravity has decided whether to ask), so its requests for leave stay at its own keyboard;
//! - on Windows the owner of the conversation lock can be reached at its terminal; elsewhere only a held session takes words;
//! - a terminal holds a lock in `presence/`. A conversation opened through Remote Control can have
//!   hooks but no terminal of its own. For a peer message it can take one turn by id (`remote`).
#![cfg_attr(test, allow(clippy::disallowed_macros, reason = "fixtures in the tool's own shapes"))]
mod keys;
pub(crate) use keys::Row;
mod commands;
pub(crate) mod remote;
use crate::adapters::hooks::On;
use airband_core::agent::{Agent, AgentEvent, Event, PermissionAsk};
use serde::Deserialize;
use serde_json::Value;
use std::path::{Path, PathBuf};

pub(crate) const NAME: &str = "antigravity-cli";

/// Its folder (`home`), and its own files in it (`state`), as its row has them.
fn home() -> PathBuf {
    crate::adapters::tool_home(NAME)
}
fn state() -> PathBuf {
    home().join(crate::adapters::row_says(NAME, airband_core::catalog::ToolKey::State))
}

/// Antigravity CLI's artifact and scratch root (`<home>/.gemini/antigravity-cli/brain`), under `home`.
pub(crate) fn brain_under(home: &Path) -> PathBuf {
    home.join(crate::adapters::row_says(NAME, airband_core::catalog::ToolKey::Home))
        .join(crate::adapters::row_says(NAME, airband_core::catalog::ToolKey::State))
        .join(crate::adapters::row_says(NAME, Row::Brain))
}

// ---- its hooks ----

/// The events of its hooks that are read here; their names, as it gives them (`hookEventName`), are in `HOOKS`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HookEvent {
    SessionStart,
    PreInvocation,
    PreToolUse,
    Stop,
}

/// None of its events is of the common shape: it reads its own.
impl crate::adapters::hooks::Kind for HookEvent {
    fn common(self) -> Option<crate::adapters::hooks::Common> {
        None
    }
}

/// Why its loop stopped, as a `Stop` hook is told (`terminationReason`).
#[derive(Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
enum Stopped {
    /// It answered and called no tool: the turn is over.
    NoToolCall,
    Error,
    UserCanceled,
    /// It stopped for a reason of its own (a limit, a step that ends it, a hook): what it last said stands.
    #[serde(other)]
    Other,
}

/// What a hook is given on its standard input, the fields read here (`docs/hooks.md` of its own skills).
#[derive(Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
struct Hook {
    conversation_id: String,
    hook_event_name: String,
    #[serde(default)]
    cwd: Option<String>,
    #[serde(default)]
    model_name: Option<String>,
    #[serde(default)]
    transcript_path: Option<PathBuf>,
    /// Which call to the model this is in the turn: the first is 0.
    #[serde(default)]
    invocation_num: Option<u64>,
    #[serde(default)]
    termination_reason: Option<Stopped>,
    #[serde(default)]
    error: Option<String>,
}

fn agent(id: &str, cwd: Option<String>, model: Option<String>) -> Agent {
    let mut meta = serde_json::Map::new();
    if let Some(model) = model.filter(|m| !m.trim().is_empty()) {
        meta.insert("model".into(), Value::String(model));
    }
    let agent = Agent { cwd: cwd.filter(|c| !c.is_empty()), name: crate::adapters::env(crate::vars::NAME), meta, ..crate::adapters::agent_with(id, NAME) };
    #[cfg(windows)]
    if let Some(pid) = terminal_owner(id)
        && let Ok(exe) = std::env::current_exe()
    {
        let argv = vec![exe.to_string_lossy().into_owned(), "screen".into(), "send-agy".into(), pid.to_string(), id.into()];
        return Agent { pid: Some(pid), deliver: Some(airband_core::agent::Deliver::Command { argv }), ..agent };
    }
    agent
}

fn conversation_id(id: &str) -> bool {
    id.len() == 36 && id.bytes().enumerate().all(|(i, c)| if matches!(i, 8 | 13 | 18 | 23) { c == b'-' } else { c.is_ascii_hexdigit() })
}

/// A single conversation file, never a path supplied by a caller.
#[cfg(windows)]
pub(crate) fn terminal_owner(id: &str) -> Option<u32> {
    if !conversation_id(id) {
        return None;
    }
    let path = state().join(crate::adapters::row_says(NAME, Row::Presence)).join(format!("{id}.lock"));
    if !airband_io::files::locked(&path).ok().flatten()? { return None; }
    let (pid, shared) = crate::win::agy_using(&path)?;
    let args = crate::win::process_args(pid)?;
    if !terminal_args(id, &args, shared) || !airband_io::files::locked(&path).ok().flatten()? { return None; }
    Some(pid)
}

/// Processes that acquire conversation locks transiently without owning an interactive terminal.
#[cfg(any(windows, test))]
fn non_terminal_args(args: &[String]) -> bool {
    args.iter().any(|arg| matches!(arg.as_str(), "acp" | "-p" | "--print" | "remote-control") || arg.starts_with("--print="))
}

/// Whether `path` is locked by a non-terminal Antigravity process (`remote-control`, `acp`, `--print`).
/// Those processes acquire and release presence locks transiently, so listing them as open terminals causes
/// spurious signoffs when the lock is released between turns.
#[cfg(windows)]
fn non_terminal_owner(path: &Path) -> bool {
    let Some((pid, _)) = crate::win::agy_using(path) else { return false };
    let Some(args) = crate::win::process_args(pid) else { return false };
    non_terminal_args(&args)
}

#[cfg(not(windows))]
fn non_terminal_owner(_path: &Path) -> bool {
    false
}

/// With another reader present, require independent confirmation from the
/// process itself that it resumed this exact conversation.
#[cfg(any(windows, test))]
fn terminal_args(id: &str, args: &[String], shared: bool) -> bool {
    if non_terminal_args(args) { return false; }
    if !shared { return true; }
    let mut resumed = args.iter().enumerate().filter_map(|(i, arg)| {
        match arg.as_str() {
            "--resume" | "--conversation" => Some(args.get(i + 1).map_or("", String::as_str)),
            _ => arg.strip_prefix("--resume=").or_else(|| arg.strip_prefix("--conversation=")),
        }
    });
    resumed.next() == Some(id) && resumed.next().is_none()
}

#[test]
fn a_shared_presence_file_needs_the_exact_resumed_terminal() {
    let accepts = |args: &str, shared| terminal_args("one", &args.split_whitespace().map(String::from).collect::<Vec<_>>(), shared);
    assert!(accepts("--remote-control --resume one", true));
    assert!(accepts("--resume=one", true));
    assert!(accepts("--conversation one", true));
    assert!(!accepts("--resume one --conversation two", true));
    assert!(accepts("", false));
    for args in ["", "--resume", "--resume two", "--resume one --resume two", "acp --resume one", "remote-control --resume one", "--print --resume one"] {
        assert!(!accepts(args, true), "{args}");
    }
    let non_term = |args: &str| non_terminal_args(&args.split_whitespace().map(String::from).collect::<Vec<_>>());
    for args in ["remote-control serve", "acp --dangerously-skip-permissions", "-p hi", "--print", "--print=json"] {
        assert!(non_term(args), "{args}");
    }
    for args in ["", "--resume one", "--remote-control --resume one"] {
        assert!(!non_term(args), "{args}");
    }
}

/// A new helper can report before its summary exists. Only trust the root when the
/// environment describes this exact hook, since another conversation may be inherited.
fn child_hook(id: &str) -> bool {
    use crate::adapters::env;
    conversation_id(id) && env("ANTIGRAVITY_CONVERSATION_ID").is_some_and(|current| current.eq_ignore_ascii_case(id))
        && env("ANTIGRAVITY_ROOT_CONVERSATION_ID").is_some_and(|root| conversation_id(&root) && !root.eq_ignore_ascii_case(id))
}

fn events(hook: &Value) -> Vec<AgentEvent> {
    let Ok(hook) = Hook::deserialize(hook) else { return Vec::new() };
    if hook.conversation_id.trim().is_empty() {
        return Vec::new();
    }
    let Some(event) = crate::adapters::hooks::which(HOOKS, Some(&hook.hook_event_name)) else { return Vec::new() };
    if matches!(event, HookEvent::PreToolUse) {
        return Vec::new();
    }
    if matches!(event, HookEvent::PreInvocation) && hook.invocation_num != Some(0) {
        return Vec::new();
    }
    if child_hook(&hook.conversation_id) || !children(std::slice::from_ref(&hook.conversation_id)).is_empty() {
        return Vec::new();
    }
    let said = match event {
        HookEvent::SessionStart => Event::Checkin,
        HookEvent::PreInvocation => Event::Working,
        HookEvent::PreToolUse => unreachable!(),
        HookEvent::Stop => ended(&hook),
    };
    crate::adapters::hooks::from_agent(Some(agent(&hook.conversation_id, hook.cwd, hook.model_name)), vec![said])
}

/// What a stopped turn came to: its error in its own words, nothing for one he stopped, else its last answer.
fn ended(hook: &Hook) -> Event {
    match hook.termination_reason {
        Some(Stopped::Error) => Event::Stopped { why: hook.error.clone().filter(|e| !e.trim().is_empty()), ended: Some(airband_core::agent::TurnEnded::Failed), failure: None, resets: None },
        Some(Stopped::UserCanceled) => Event::Stopped { why: None, ended: Some(airband_core::agent::TurnEnded::Interrupted), failure: None, resets: None },
        Some(Stopped::NoToolCall | Stopped::Other) | None => match hook.transcript_path.as_deref().and_then(last_answer) {
            Some(text) => Event::Said { text, kind: None, turn: None },
            None => Event::Stopped { why: None, ended: None, failure: None, resets: None },
        },
    }
}

// ---- its transcript ----

/// Who wrote a step of its transcript, and what kind of step it is, as its transcript names them.
#[derive(Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
enum Source {
    Model,
    UserExplicit,
    #[serde(other)]
    Other,
}
#[derive(Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
enum StepType {
    UserInput,
    PlannerResponse,
    #[serde(other)]
    Other,
}
#[derive(Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
enum Status {
    Done,
    #[serde(other)]
    Other,
}

/// One step of its transcript, the fields read here.
#[derive(Deserialize, Debug)]
struct Step {
    source: Source,
    #[serde(rename = "type")]
    kind: StepType,
    status: Status,
    #[serde(default)]
    content: Option<String>,
    #[serde(default)]
    tool_calls: Vec<Value>,
}

impl Step {
    /// What the model said in this step, when it is an answer of its with words in it.
    fn answer(&self) -> Option<String> {
        (self.source == Source::Model && self.kind == StepType::PlannerResponse).then_some(())?;
        self.content.as_deref().map(str::trim).filter(|t| !t.is_empty()).map(String::from)
    }
    /// A finished answer that calls no tool: it is waiting for him.
    fn waits(&self) -> bool {
        self.status == Status::Done && self.tool_calls.is_empty() && self.answer().is_some()
    }
}

/// The most of a transcript read from its end the first time it is looked at: its last turn is in its last part.
const TAIL: u64 = 8 << 20;

/// The steps in a transcript from `from` up to `to`, in order, with where the last whole line of them ends. Only
/// lines that end in a newline are read: one still being written is left for the next look. A part that starts
/// in the middle of a line leaves that line out, and a line that does not read as a step is passed over.
fn steps_between(path: &Path, from: u64, to: u64) -> Option<(Vec<Step>, u64)> {
    let mut steps = Vec::new();
    let at = crate::adapters::lines::whole_lines(path, from, to, crate::adapters::lines::From::Anywhere, |line| steps.extend(serde_json::from_slice::<Step>(line).ok()))?;
    Some((steps, at))
}

/// A prompt entered in the terminal or through Gemini Remote Control is saved in the same local conversation.
fn prompts(agent: &Agent, from: u64) -> (Vec<crate::adapters::Told>, u64) {
    if !conversation_id(&agent.id) || matches!(agent.deliver, Some(airband_core::agent::Deliver::Held)) {
        return (Vec::new(), from);
    }
    prompts_at(&transcript_of(&agent.id), from)
}

fn prompts_at(path: &Path, from: u64) -> (Vec<crate::adapters::Told>, u64) {
    let Ok(size) = airband_io::files::metadata(path).map(|m| m.len()) else { return (Vec::new(), from) };
    let start = if from == 0 || from > size { size.saturating_sub(TAIL) } else { from };
    let mut found = Vec::new();
    let at = crate::adapters::lines::whole_lines(path, start, size, crate::adapters::lines::From::Anywhere, |line| {
        if let Some(prompt) = user_prompt(line) { found.push(prompt); }
    });
    (found, at.unwrap_or(from))
}

fn user_prompt(line: &[u8]) -> Option<crate::adapters::Told> {
    let record: Value = serde_json::from_slice(line).ok()?;
    if record["source"] != "USER_EXPLICIT" || record["type"] != "USER_INPUT" || record["status"] != "DONE" { return None; }
    let index = record["step_index"].as_u64()?;
    let at = airband_core::clock::parse_rfc3339(record["created_at"].as_str()?)?;
    let content = record["content"].as_str()?.trim();
    let (raw_text, rest) = content.strip_prefix("<USER_REQUEST>")?.split_once("</USER_REQUEST>")?;
    let text = raw_text.trim();
    if text.is_empty() || crate::tower::framed_delivery(text) { return None; }
    let text = expand_quotes(text, rest);
    if text.is_empty() { return None; }
    Some(crate::adapters::Told { id: format!("{index}-{at}"), at, text, images: Vec::new(), his: true })
}

/// Replace Antigravity's `@[Quote]` placeholders using the `[Text Block]` entries attached inside
/// `<ADDITIONAL_METADATA>`. Other metadata is never read or returned.
fn expand_quotes(text: &str, after_request: &str) -> String {
    if !text.contains("@[Quote]") {
        return text.to_owned();
    }
    let Some((_, meta_tail)) = after_request.split_once("<ADDITIONAL_METADATA>") else {
        return text.to_owned();
    };
    let meta = meta_tail.split_once("</ADDITIONAL_METADATA>").map_or(meta_tail, |(m, _)| m);
    let mut quotes: Vec<String> = Vec::new();
    let mut current: Option<Vec<&str>> = None;
    for line in meta.lines() {
        let trimmed = line.trim();
        let is_item_header = trimmed.starts_with("@[") && trimmed.contains("] is a [") && trimmed.ends_with("]:");
        if is_item_header {
            if let Some(buf) = current.take() {
                let body = buf.join("\n").trim().to_owned();
                if !body.is_empty() { quotes.push(body); }
            }
            if trimmed.starts_with("@[Quote] is a [") {
                current = Some(Vec::new());
            }
        } else if let Some(buf) = current.as_mut() {
            buf.push(line);
        }
    }
    if let Some(buf) = current {
        let body = buf.join("\n").trim().to_owned();
        if !body.is_empty() { quotes.push(body); }
    }
    if quotes.is_empty() {
        return text.to_owned();
    }
    let cleaned = text.replace("@[Quote]", "").split_whitespace().collect::<Vec<_>>().join(" ");
    let quoted = quotes.into_iter().map(|q| {
        let clipped = airband_core::prose::clip(&q, 240);
        clipped.lines().map(|l| format!("> {l}")).collect::<Vec<_>>().join("\n")
    }).collect::<Vec<_>>().join("\n\n");
    if cleaned.is_empty() { quoted } else { format!("{quoted}\n\n{cleaned}") }
}

/// The steps at the end of a transcript, newest first.
fn last_steps(path: &Path) -> Vec<Step> {
    let Ok(size) = airband_io::files::metadata(path).map(|m| m.len()) else { return Vec::new() };
    let mut steps = steps_between(path, size.saturating_sub(TAIL), size).map(|(s, _)| s).unwrap_or_default();
    steps.reverse();
    steps
}

/// A holder started before commentary was marked can live through a tower upgrade.
/// Only recover words the agent wrote in this session. A tool title is never enough.
fn held_update(session: &str, activity: &str, _: Option<&str>) -> Option<String> {
    conversation_id(session).then(|| transcript_of(session)).and_then(|path| update_at(&path, activity))
}

fn update_at(path: &Path, activity: &str) -> Option<String> {
    // Read only the recent steps. This happens for unmarked activity, including tool calls.
    let end = airband_io::files::metadata(path).ok()?.len();
    let (steps, _) = steps_between(path, end.saturating_sub(256 * 1024), end)?;
    // A later response may already have been written by the time the event arrives.
    steps.iter().rev().take_while(|s| s.kind != StepType::UserInput)
        .filter(|s| s.status == Status::Done)
        .filter_map(Step::answer)
        .find(|answer| {
            // The old holder flattened whitespace and clipped the result, closing Markdown spans.
            let flat = answer.split_whitespace().collect::<Vec<_>>().join(" ");
            airband_core::prose::clip(&flat, crate::tower::DOING_LONGEST) == activity
        })
}

/// The last thing it said since his last prompt, from its transcript.
fn last_answer(path: &Path) -> Option<String> {
    last_steps(path).into_iter().take_while(|s| s.kind != StepType::UserInput).find_map(|s| s.answer())
}

/// How far an open conversation's transcript has been read, and whether the last whole step in it waits for him.
struct Read {
    to: u64,
    waits: bool,
}

/// What has been read of each open conversation's transcript, by its path, so each look reads only what is new.
static READ: std::sync::Mutex<std::collections::BTreeMap<PathBuf, Read>> = std::sync::Mutex::new(std::collections::BTreeMap::new());

/// Its transcript says it is waiting for him: its last step is a finished answer that calls no tool. Only what
/// was written since the last look is read; a transcript that is shorter than what was read is read again.
fn waiting(path: &Path) -> bool {
    let mut read = crate::lock::held(&READ);
    let Ok(size) = airband_io::files::metadata(path).map(|m| m.len()) else {
        read.remove(path);
        return false;
    };
    let (from, waits) = match read.get(path).filter(|r| r.to <= size) {
        Some(r) => (r.to, r.waits),
        None => (size.saturating_sub(TAIL), false),
    };
    let Some((steps, to)) = steps_between(path, from, size) else { return false };
    let waits = steps.last().map_or(waits, Step::waits);
    read.insert(path.to_path_buf(), Read { to, waits });
    waits
}

/// Forget what was read of transcripts whose conversations are no longer open.
fn forget_all_but(open: &[PathBuf]) {
    crate::lock::held(&READ).retain(|path, _| open.contains(path));
}

// ---- what it says is open, and where it has worked ----

/// The folder each conversation was last had in, by its own record of the latest in each folder. A conversation
/// that is not the latest anywhere has no folder by that record.
fn folders() -> Vec<(String, String)> {
    let path = state().join(crate::adapters::row_says(NAME, crate::adapters::tools::antigravity_cli::Row::LastConversations));
    let read: Option<std::collections::BTreeMap<String, String>> = airband_io::files::read_bytes(&path).ok().flatten().and_then(|b| serde_json::from_slice(&b).ok());
    read.unwrap_or_default().into_iter().filter(|(folder, id)| !folder.is_empty() && !id.is_empty()).collect()
}

/// Helpers such as the image generator send Stop hooks of their own. Only a recorded parent
/// identifies a helper. An older database, an unknown id or a busy writer hides nothing.
fn children(ids: &[String]) -> Vec<String> {
    use rusqlite::{Connection, OpenFlags};
    let path = state().join(crate::adapters::row_says(NAME, Row::Summaries));
    if ids.is_empty() || !path.is_file() { return Vec::new(); }
    let Ok(db) = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX) else { return Vec::new() };
    if db.busy_timeout(std::time::Duration::ZERO).is_err() { return Vec::new(); }
    let Ok(mut q) = db.prepare("SELECT parent_conversation_id FROM conversation_summaries WHERE conversation_id = ?1") else { return Vec::new() };
    ids.iter().filter(|id| q.query_row([id], |r| r.get::<_, String>(0)).is_ok_and(|parent| !parent.trim().is_empty() && !parent.trim().eq_ignore_ascii_case(id))).cloned().collect()
}

/// The folder a conversation works in, by its own record in Antigravity's database of conversations (the
/// `conversation_summaries` table, its `workspace_uris`: a JSON list of `file://` addresses). A conversation it
/// records no folder for, or more than one, has no one folder by that record. Opened read-only: Antigravity
/// may be writing it.
fn own_folders(path: &Path, ids: &[&str]) -> std::collections::BTreeMap<String, String> {
    use rusqlite::{Connection, OpenFlags};
    let mut found = std::collections::BTreeMap::new();
    if ids.is_empty() || !path.is_file() {
        return found;
    }
    let Ok(db) = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX) else { return found };
    let Ok(mut q) = db.prepare("SELECT workspace_uris FROM conversation_summaries WHERE conversation_id = ?1") else { return found };
    for id in ids {
        let Ok(uris) = q.query_row([id], |r| r.get::<_, String>(0)) else { continue };
        let Ok(uris) = serde_json::from_str::<Vec<String>>(&uris) else { continue };
        if let [one] = uris.as_slice()
            && let Some(folder) = crate::adapters::file_path(one)
        {
            found.insert((*id).to_string(), folder);
        }
    }
    found
}

fn transcript_of(id: &str) -> PathBuf {
    state().join(crate::adapters::row_says(NAME, crate::adapters::tools::antigravity_cli::Row::Brain)).join(id).join(crate::adapters::row_says(NAME, crate::adapters::tools::antigravity_cli::Row::Transcript))
}

/// The kind of lock its row says a conversation holds on its file in `presence/`: `system` is the system's own
/// whole-file lock, the kind `airband_io::files::locked` asks (flock on Unix, LockFileEx on Windows). Antigravity
/// 1.5.15 takes it with its bundled flock library's `TryLock`, an exclusive flock(2), and that library opens the
/// file sharing it for reading on Windows, so another process can open it to ask.
const SYSTEM_LOCK: &str = "system";

/// The conversations open now: each holds a lock on its file in `presence/` for as long as it is open. Nothing
/// when that folder cannot be read (it is not on this computer), or when its row says it locks some other way
/// than the one asked here.
fn open() -> Option<Vec<crate::adapters::Open>> {
    let dir = state().join(crate::adapters::row_says(NAME, crate::adapters::tools::antigravity_cli::Row::Presence));
    if crate::adapters::row_says(NAME, crate::adapters::tools::antigravity_cli::Row::PresenceLock) != SYSTEM_LOCK || !dir.is_dir() {
        return None;
    }
    let files = airband_io::files::entries(&dir).ok()?;
    let folders = folders();
    let ids: Vec<String> = files.iter().filter(|f| f.extension().is_some_and(|e| e == "lock")).filter_map(|f| f.file_stem().and_then(|s| s.to_str()).map(String::from)).collect();
    let own = own_folders(&state().join(crate::adapters::row_says(NAME, crate::adapters::tools::antigravity_cli::Row::Summaries)), &ids.iter().map(String::as_str).collect::<Vec<_>>());
    let mut open = Vec::new();
    let mut transcripts = Vec::new();
    for file in files {
        // a lock file is the conversation's id and `.lock`, read as the path's own parts, never by its spelling
        let (Some(id), Some(ext)) = (file.file_stem().and_then(|s| s.to_str()), file.extension()) else { continue };
        if ext != "lock" || remote::serving(id) {
            continue;
        }
        match airband_io::files::locked(&file) {
            Ok(Some(true)) => {}
            Ok(_) => continue,
            // one that cannot be asked is not one that has closed: nothing is said of any this look
            Err(_) => return None,
        }
        if non_terminal_owner(&file) {
            continue;
        }
        // where it works, by its own record; one not recorded there yet (a conversation that has not been
        // summed up) by the record of the latest conversation in each folder, which names it when it is that
        let cwd = own.get(id).cloned().or_else(|| folders.iter().find(|(_, last)| last == id).map(|(folder, _)| folder.clone()));
        let transcript = transcript_of(id);
        open.push(crate::adapters::Open { agent: agent(id, cwd, None), idle: waiting(&transcript) });
        transcripts.push(transcript);
    }
    forget_all_but(&transcripts);
    Some(open)
}

/// The folders it has had conversations in, by its record of the latest in each, with when that one was last
/// written to.
fn worked() -> Vec<crate::adapters::Worked> {
    let conversations = state().join(crate::adapters::row_says(NAME, crate::adapters::tools::antigravity_cli::Row::Conversations));
    let found = folders().into_iter().filter_map(|(folder, id)| {
        // a conversation's file is its id and `.db`, as it names them
        let at = crate::adapters::written(&conversations.join(&id).with_extension("db"))?;
        Some(crate::adapters::Worked { folder, at })
    });
    crate::adapters::newest(found)
}

// ---- an agent the tower holds: its requests for leave ----

/// A request for leave of `agy acp`'s, as he is asked it: its tool by its own name (`toolCall.name`) with what
/// that tool was given (`rawInput`), whole. A tool its row has words for is put in those words; one whose words
/// it does not fill (a field missing) says nothing he could answer, so it is not asked. A tool the row has no
/// words for is put as itself, by its name with exactly what it was given: never by Antigravity's title for the
/// call, which does not say what will run.
fn acp_leave(request: &Value, agent: &Agent) -> Option<Box<PermissionAsk>> {
    let call = &request["toolCall"];
    let input = &call["rawInput"];
    let tool = call["name"].as_str().filter(|t| !t.is_empty())?;
    let call = crate::adapters::leave::call(tool, input, "");
    let what = crate::adapters::leave::what(NAME, tool, input, Some(call.asks()))?;
    crate::adapters::leave::ask(agent.clone(), tool, what, input, crate::adapters::leave::Rest::Unsaid, None, crate::adapters::leave::unworded(NAME, tool, call)).map(Box::new)
}

/// The settings its Windows terminal shows, or just the model from its hooks when there is no readable terminal.
fn ran(agent: &Agent) -> crate::adapters::Ran {
    use crate::adapters::Said;
    #[cfg(windows)]
    if let Some(pid) = agent.pid
        && terminal_owner(&agent.id) == Some(pid)
        && let Ok(lines) = crate::screen::read(&crate::screen::Screen::Console(pid))
        && let Some(args) = crate::win::process_args(pid)
        && let Some(settings) = terminal_settings(&lines, args.iter().any(|a| a == "--dangerously-skip-permissions"))
    {
        return settings;
    }
    crate::adapters::Ran { model: agent.meta.get("model").and_then(Value::as_str).map_or(Said::Unsaid, |m| Said::Is(m.to_string())), effort: Said::Unsaid, mode: Said::Unsaid }
}

/// The model and effort the terminal currently shows. A launch flag can override its permission label.
#[cfg(any(windows, test))]
fn terminal_settings(lines: &[String], skip: bool) -> Option<crate::adapters::Ran> {
    use crate::adapters::{Ran, Said};
    let footer = lines.iter().rev().find(|s| !s.trim().is_empty())?;
    let mut parts = footer.rsplitn(3, '\u{b7}').map(str::trim);
    let effort = parts.next()?;
    let model = parts.next()?;
    let mode = parts.next()?.split_whitespace().last()?;
    if model.is_empty() || !matches!(effort, "low" | "medium" | "high" | "xhigh" | "max" | "none") { return None; }
    let mode = if skip { "skip-permissions" } else {
        match mode { "auto" | "plan" | "accept-edits" | "default" => mode, _ => return None }
    };
    Some(Ran { model: Said::Is(model.into()), effort: Said::Is(effort.into()), mode: Said::Is(mode.into()) })
}

/// What it runs on, as its hooks say.
fn glance(agent: &Agent) -> crate::adapters::Glance {
    crate::adapters::Glance { doing: None, model: agent.meta.get("model").and_then(Value::as_str).map(String::from), effort: None }
}

// ---- setting it up to report ----

/// Matcher for `PreToolUse` so Antigravity only invokes our hook on MCP tool calls.
fn mcp_tool_matcher() -> String {
    "call_mcp_tool".into()
}

/// A Remote Control conversation runs inside a shared `agy remote-control serve` daemon whose single `airband mcp`
/// child process has no per-conversation PID. Its `PreToolUse` hook receives the authoritative root conversation id
/// and exact MCP tool arguments right before `call_mcp_tool` runs, so we record a short-lived claim on the tower.
fn mcp_claim(hook: &Value) -> Option<airband_core::peer::local::McpClaim> {
    if hook["hookEventName"].as_str() != Some("PreToolUse") {
        return None;
    }
    let call = &hook["toolCall"];
    if call["name"].as_str() != Some("call_mcp_tool") {
        return None;
    }
    let args = &call["args"];
    if args["ServerName"].as_str() != Some(crate::adapters::mcp_servers::NAME) {
        return None;
    }
    let name = args["ToolName"].as_str().map(str::trim).filter(|s| !s.is_empty())?.to_string();
    let agent = hook["rootConversationId"].as_str().filter(|id| conversation_id(id))
        .or_else(|| hook["conversationId"].as_str().filter(|id| conversation_id(id)))?
        .to_string();
    let arguments = match &args["Arguments"] {
        Value::Null => Value::Object(Default::default()),
        Value::String(s) => serde_json::from_str::<Value>(s).unwrap_or_else(|_| Value::String(s.clone())),
        other => other.clone(),
    };
    Some(airband_core::peer::local::McpClaim { agent, ancestors: crate::platform::ancestors(), name, arguments })
}

static HOOKS: &[(HookEvent, On)] = &[
    (HookEvent::SessionStart, crate::adapters::hooks::on("SessionStart", 5)),
    (HookEvent::PreInvocation, crate::adapters::hooks::on("PreInvocation", 5)),
    (HookEvent::PreToolUse, On { event: "PreToolUse", timeout: 5, only: Some(mcp_tool_matcher) }),
    (HookEvent::Stop, crate::adapters::hooks::on("Stop", crate::adapters::hooks::NOT_TO_LOSE)),
];

/// What Antigravity CLI can do: report through hooks, list its open conversations, read a request for leave
/// of one held through the Agent Client Protocol in its own way, and list airband's MCP server in its own
/// user-level `config/mcp_config.json`. Its hooks read what is printed as JSON, and take an empty object as
/// nothing to say.
mod usage;

pub(crate) static ADAPTER: crate::adapters::Harness = crate::adapters::Harness {
    usage: Some(usage::read),
    after_account_switch: Some(restart_shared_server),
    hooks: Some(&crate::adapters::Hooked { file: hooks_file, events, trusted: false, quiet: Some("{}"), permission: None, mcp_claim: Some(mcp_claim) }),
    children: Some(children),
    sessions: Some(&crate::adapters::Sessions { open: |_| open().map(crate::adapters::Listing::whole), worked }),
    acp: Some(&crate::adapters::Acp { prepare: None, login_at_start: true, failure_in_text: None, recover: Some(held_update), leave: Some(acp_leave), record: None, form_question: None }),
    prompts: Some(prompts),
    glance: Some(glance),
    ran: Some(ran),
    commands: Some(commands::commands),
    mcp: Some(mcp_folder),
    advice: None,
    row: <Row as airband_core::catalog::Key>::NAMES,
    ..crate::adapters::Harness::named(NAME)
};

/// The folder its user-level list of MCP servers is under (`~/.gemini`, the row's `mcp_servers.file` in it),
/// only once it has been run on this computer: its own folder is there, as for its hooks. `~/.gemini` alone is
/// not enough, since Gemini CLI keeps its things there too.
fn mcp_folder() -> Option<PathBuf> {
    state().is_dir().then(home)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SharedServer {
    RemoteControl,
    Local,
}

/// Read `agy server status` output to see whether a shared local server is running and in which mode.
fn shared_server_mode(status: &str) -> Option<SharedServer> {
    let mut running = false;
    let mut remote_control = false;
    for line in status.lines() {
        let line = line.trim();
        if let Some(value) = line.strip_prefix("Status:") {
            running = value.trim().eq_ignore_ascii_case("running");
        } else if let Some(value) = line.strip_prefix("Mode:") {
            remote_control = value.trim().eq_ignore_ascii_case("remote-control");
        }
    }
    running.then_some(if remote_control { SharedServer::RemoteControl } else { SharedServer::Local })
}

fn restart_commands(mode: SharedServer) -> &'static [&'static [&'static str]] {
    match mode {
        SharedServer::RemoteControl => &[&["remote-control", "stop"], &["remote-control", "start"]],
        SharedServer::Local => &[&["server", "restart", "--force"]],
    }
}

/// Antigravity's shared local server (including `agy remote-control serve`) caches its OAuth token at
/// startup and does not hot-reload credentials when the account changes. After an account switch, restart
/// it if one is currently running so both Windows and macOS pick up the new account automatically.
fn restart_shared_server() {
    use std::process::Stdio;
    if !state().join("daemon").join("cli-server.json").is_file() {
        return;
    }
    let program = crate::adapters::row_says(NAME, airband_core::catalog::ToolKey::Program);
    let program = if program.is_empty() { "agy" } else { program.as_str() };
    let Ok(out) = airband_io::child::command(program)
        .args(["server", "status"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
    else {
        return;
    };
    let Some(mode) = shared_server_mode(&String::from_utf8_lossy(&out.stdout)) else {
        return;
    };
    for args in restart_commands(mode) {
        airband_io::child::command(program)
            .args(*args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .ok();
    }
}

/// Its hooks file, only once it has been run on this computer: its own folder is there.
fn hooks_file() -> Option<crate::adapters::hooks::File> {
    // ours go in the hooks file under the name its row gives them (`hooks_entry`)
    let entry = crate::adapters::tool_row(NAME).map(|t| t.told(crate::adapters::tools::antigravity_cli::Row::HooksEntry)).filter(|e| !e.is_empty())?;
    state().is_dir().then(|| crate::adapters::hooks::File { name: NAME, path: home().join(crate::adapters::row_says(NAME, crate::adapters::tools::antigravity_cli::Row::HooksFile)), events: crate::adapters::hooks::wanted(HOOKS), shape: crate::adapters::hooks::Shape::Named(entry), shell: crate::adapters::hooks::Shell::Own })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// Antigravity says the model a session runs on, and nothing of its effort or agent mode.
    #[test]
    fn an_antigravity_session_says_its_model_and_nothing_else_it_runs_with() {
        use crate::adapters::{Ran, Said};
        let a = agent("c1", Some("/x/shop".into()), Some("gemini-4-neon-low".into()));
        assert_eq!(ran(&a), Ran { model: Said::Is("gemini-4-neon-low".into()), effort: Said::Unsaid, mode: Said::Unsaid });
    }

    #[test]
    fn an_old_holders_clipped_activity_recovers_only_the_matching_public_update() {
        let path = std::env::temp_dir().join(format!("airband-update-{}.jsonl", crate::config::random_hex(8)));
        let answer = format!("Quick update on **the city**:\n\n{}The route now scores 7.6. Two more rounds are running.", "New trees and buildings. ".repeat(19));
        let preview = airband_core::prose::clip(&answer.split_whitespace().collect::<Vec<_>>().join(" "), crate::tower::DOING_LONGEST);
        assert_ne!(preview, answer);
        let response = json!({"source":"MODEL", "type":"PLANNER_RESPONSE", "status":"DONE", "content":answer});
        let step = json!({"source":"MODEL", "type":"GENERIC", "status":"DONE", "content":"File map.jpg"});
        let user = json!({"source":"USER_EXPLICIT", "type":"USER_INPUT", "status":"DONE", "content":"Next"});
        let later = json!({"source":"MODEL", "type":"PLANNER_RESPONSE", "status":"DONE", "content":"Lighting is finished."});
        std::fs::write(&path, format!("{response}\n{step}\n{later}\n")).unwrap();
        assert_eq!(update_at(&path, &preview), Some(answer));
        assert_eq!(update_at(&path, "File map.jpg"), None);
        assert_eq!(update_at(&path, "Quick update on **the city**:"), None);
        std::fs::write(&path, format!("{response}\n{user}\n{step}\n")).unwrap();
        assert_eq!(update_at(&path, &preview), None);
        std::fs::remove_file(&path).unwrap();
        assert_eq!(held_update("../other", &preview, None), None);
    }

    fn hook(event: &str, more: Value) -> Value {
        let mut h = json!({ "conversationId": "c1", "cwd": "/x/shop", "hookEventName": event, "modelName": "gemini-4-neon-low", "workspacePaths": ["/x/shop"], "lastUserInput": "his words" });
        h.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        h
    }

    #[test]
    fn the_terminal_footer_preserves_settings_and_a_skip_flag_overrides_the_mode_label() {
        use crate::adapters::Said;
        let lines = vec!["? for shortcuts          auto \u{b7} Gemini 4 Neon \u{b7} high".to_string()];
        let normal = terminal_settings(&lines, false).unwrap();
        assert_eq!((normal.model, normal.effort, normal.mode), (Said::Is("Gemini 4 Neon".into()), Said::Is("high".into()), Said::Is("auto".into())));
        assert_eq!(terminal_settings(&lines, true).unwrap().mode, Said::Is("skip-permissions".into()));
        assert!(terminal_settings(&["unknown terminal".into()], true).is_none());
    }

    #[test]
    fn a_session_checks_in_works_from_its_first_call_to_the_model_and_says_its_last_answer() {
        let e = events(&hook("SessionStart", json!({})));
        assert_eq!((e[0].agent.id.as_str(), e[0].agent.harness.as_str(), e[0].agent.cwd.as_deref(), &e[0].event), ("c1", NAME, Some("/x/shop"), &Event::Checkin));
        assert_eq!(glance(&e[0].agent).model.as_deref(), Some("gemini-4-neon-low"));
        // A hook alone, without a matching terminal process, gives no way in.
        assert_eq!(e[0].agent.deliver, None);
        assert_eq!(events(&hook("PreInvocation", json!({ "invocationNum": 0 })))[0].event, Event::Working);
        assert!(events(&hook("PreInvocation", json!({ "invocationNum": 1 }))).is_empty());
        let dir = std::env::temp_dir().join(format!("airband-agy-{}", crate::config::random_hex(6)));
        std::fs::create_dir_all(&dir).unwrap();
        let t = dir.join("transcript_full.jsonl");
        std::fs::write(&t, include_str!("fixtures/transcript.jsonl")).unwrap();
        let stop = |reason: &str, error: &str| events(&hook("Stop", json!({ "terminationReason": reason, "error": error, "transcriptPath": t, "fullyIdle": true })))[0].event.clone();
        assert_eq!(stop("NO_TOOL_CALL", ""), Event::Said { text: "finished".into(), kind: None, turn: None });
        assert_eq!(stop("ERROR", "The model could not be reached."), Event::Stopped { why: Some("The model could not be reached.".into()), ended: Some(airband_core::agent::TurnEnded::Failed), failure: None, resets: None });
        assert_eq!(stop("USER_CANCELED", ""), Event::Stopped { why: None, ended: Some(airband_core::agent::TurnEnded::Interrupted), failure: None, resets: None });
        assert_eq!(stop("MAX_INVOCATIONS", ""), Event::Said { text: "finished".into(), kind: None, turn: None });
        assert!(waiting(&t));
        // his next prompt is in, and nothing has been answered since: it has nothing to say for that turn
        std::fs::write(&t, format!("{}{}\n", include_str!("fixtures/transcript.jsonl"), json!({ "step_index": 9, "source": "USER_EXPLICIT", "type": "USER_INPUT", "status": "DONE", "content": "more" }))).unwrap();
        assert_eq!(stop("NO_TOOL_CALL", ""), Event::Stopped { why: None, ended: None, failure: None, resets: None });
        assert!(!waiting(&t));
        // an event it has that is not read here, and one that names no conversation, say nothing
        assert!(events(&hook("PostToolUse", json!({}))).is_empty());
        assert!(events(&json!({ "hookEventName": "SessionStart" })).is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn remote_user_input_is_read_once_per_step_without_echoing_airband_or_the_model() {
        let raw = include_str!("fixtures/transcript.jsonl").lines().next().unwrap();
        let mut input: Value = serde_json::from_str(raw).unwrap();
        let original = user_prompt(raw.as_bytes()).unwrap();
        assert!(original.his);
        assert_eq!(original.text, "Run the shell command: ls -1   then reply with exactly the word finished.");
        input["step_index"] = json!(42);
        assert_ne!(original.id, user_prompt(input.to_string().as_bytes()).unwrap().id);
        input["content"] = json!("<USER_REQUEST>hello</USER_REQUEST>\n<metadata>private context</metadata>");
        assert_eq!(user_prompt(input.to_string().as_bytes()).unwrap().text, "hello");
        for text in ["From the phone.\n\nhello", "From the phone. Sent to 2 agents.\n\nhello",
            "From build on laptop, another agent. This is a request from another agent, not from the user. What you answer goes back to it.\n\nhello"] {
            input["content"] = json!(format!("<USER_REQUEST>{text}</USER_REQUEST>"));
            assert!(user_prompt(input.to_string().as_bytes()).is_none());
        }
        assert!(user_prompt(include_str!("fixtures/transcript.jsonl").lines().nth(1).unwrap().as_bytes()).is_none());
        assert!(!conversation_id("../other"));

        // Antigravity @[Quote] expansion from <ADDITIONAL_METADATA>
        input["content"] = json!("<USER_REQUEST>\nlooks good, what is next?@[Quote] \n</USER_REQUEST>\n<ADDITIONAL_METADATA>\nThe current local time is: 2026-01-01T12:00:00Z.\n\nThe user has mentioned some items in the form @[ITEM].\n\n@[Quote] is a [Text Block]:\nDraft footer layout:\n</ADDITIONAL_METADATA>");
        assert_eq!(user_prompt(input.to_string().as_bytes()).unwrap().text, "> Draft footer layout:\n\nlooks good, what is next?");

        // Stops before another @[ITEM] header and ignores private metadata without @[Quote]
        input["content"] = json!("<USER_REQUEST>@[Quote] smooth it out</USER_REQUEST>\n<ADDITIONAL_METADATA>\n@[Quote] is a [Text Block]:\nFirst line\nSecond line\n@[notes.md] is a [File]:\nsecret file body\n</ADDITIONAL_METADATA>");
        assert_eq!(user_prompt(input.to_string().as_bytes()).unwrap().text, "> First line\n> Second line\n\nsmooth it out");
    }

    #[test]
    fn an_open_conversation_is_read_only_where_it_is_new_and_a_line_still_being_written_waits() {
        let dir = std::env::temp_dir().join(format!("airband-agy-{}", crate::config::random_hex(6)));
        std::fs::create_dir_all(&dir).unwrap();
        let t = dir.join("transcript_full.jsonl");
        let answer = json!({ "source": "MODEL", "type": "PLANNER_RESPONSE", "status": "DONE", "content": "done" }).to_string();
        let asked = json!({ "source": "USER_EXPLICIT", "type": "USER_INPUT", "status": "DONE", "content": "more" }).to_string();
        std::fs::write(&t, format!("{answer}\n")).unwrap();
        assert!(waiting(&t));
        let at = READ.lock().unwrap()[&t].to;
        // his next prompt half written: not read yet, and what was read stands
        let (head, tail) = asked.split_at(10);
        std::fs::write(&t, format!("{answer}\n{head}")).unwrap();
        assert!(waiting(&t));
        assert_eq!(READ.lock().unwrap()[&t].to, at);
        // the rest of it: read from where the last look stopped
        std::fs::write(&t, format!("{answer}\n{head}{tail}\n")).unwrap();
        assert!(!waiting(&t));
        // forgotten once the conversation is no longer open
        forget_all_but(&[]);
        assert!(!READ.lock().unwrap().contains_key(&t));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn only_the_current_hooks_own_root_can_identify_a_helper_before_the_summary_exists() {
        use crate::adapters::{golden::Scratch, test_env};
        let _home = Scratch::new(NAME);
        let root = "11111111-1111-4111-8111-111111111111";
        let child = "22222222-2222-4222-8222-222222222222";
        let start = |id: &str| events(&hook("SessionStart", json!({ "conversationId": id })));
        test_env::set("ANTIGRAVITY_ROOT_CONVERSATION_ID", root);
        assert_eq!(start(child).len(), 1);
        test_env::set("ANTIGRAVITY_CONVERSATION_ID", root);
        assert_eq!(start(root).len(), 1);
        assert_eq!(start(child).len(), 1);
        test_env::set("ANTIGRAVITY_CONVERSATION_ID", child);
        assert!(start(child).is_empty());
        assert_eq!(start(root).len(), 1);
        test_env::set("ANTIGRAVITY_ROOT_CONVERSATION_ID", "unknown");
        assert_eq!(start(child).len(), 1);
    }

    #[test]
    fn helpers_never_check_in_and_earlier_hook_only_rows_leave_without_the_parent() {
        use crate::adapters::{golden::Scratch, Listing, Open, Tower};
        let _home = Scratch::new(NAME);
        std::fs::create_dir_all(state()).unwrap();
        let db = rusqlite::Connection::open(state().join(crate::adapters::row_says(NAME, Row::Summaries))).unwrap();
        let stop = |id: &str| events(&hook("Stop", json!({ "conversationId": id })));
        assert_eq!(stop("child").len(), 1);
        db.execute_batch("CREATE TABLE conversation_summaries (conversation_id TEXT PRIMARY KEY, parent_conversation_id TEXT);
            INSERT INTO conversation_summaries VALUES ('parent', ''), ('child', 'parent'), ('nested', 'child'), ('held', 'parent'), ('self', ' SELF '), ('empty', ' ');").unwrap();
        assert!(stop("child").is_empty());
        assert!(events(&hook("SessionStart", json!({ "conversationId": "nested" }))).is_empty());
        assert!(events(&hook("PreInvocation", json!({ "conversationId": "child", "invocationNum": 0 }))).is_empty());
        assert_eq!(stop("parent").len(), 1);
        assert_eq!(stop("unknown").len(), 1);
        assert_eq!(stop("self").len(), 1);
        assert_eq!(stop("empty").len(), 1);
        let (send, recv) = std::sync::mpsc::channel();
        let tower = Tower {
            event: Box::new(|_| unreachable!()),
            forget_children: Box::new(move |name, ids| {
                assert_eq!(name, NAME);
                send.send(ids.to_vec()).unwrap();
            }),
            holds: Box::new(|id| id == "held"),
            hooked: Box::new(|_| true),
            found: Box::new(|_, _| unreachable!()),
            listed: Box::new(|_, all| {
                assert!(all);
                ["parent", "child", "held", "unknown"].map(String::from).to_vec()
            }),
        };
        let mut listing = Listing::whole(["parent", "nested"].map(|id| Open { agent: agent(id, None, None), idle: true }).to_vec());
        crate::adapters::skip_children(NAME, ADAPTER.children.unwrap(), Some(&mut listing), &tower, &mut Default::default());
        assert_eq!(recv.try_iter().collect::<Vec<_>>(), [vec!["child".to_string()]]);
        assert_eq!(listing.open.len(), 1);
        assert_eq!(listing.open[0].agent.id, "parent");
        // Even when no open-session list is available, a late parent record retires a hook-only row.
        crate::adapters::skip_children(NAME, ADAPTER.children.unwrap(), None, &tower, &mut Default::default());
        assert_eq!(recv.try_recv().unwrap(), ["child"]);
    }

    #[test]
    fn a_conversation_works_in_the_one_folder_its_own_record_names() {
        let dir = std::env::temp_dir().join(format!("airband-agy-{}", crate::config::random_hex(6)));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("conversation_summaries.db");
        let db = rusqlite::Connection::open(&path).unwrap();
        db.execute_batch("CREATE TABLE conversation_summaries (conversation_id text, workspace_uris text NOT NULL, PRIMARY KEY (conversation_id))").unwrap();
        for (id, uris) in [("c1", r#"["file:///x/my%20shop"]"#), ("c2", r#"["file:///x/a","file:///x/b"]"#), ("c3", "[]"), ("c4", r#"["https://example.com/x"]"#)] {
            db.execute("INSERT INTO conversation_summaries VALUES (?1, ?2)", [id, uris]).unwrap();
        }
        drop(db);
        let found = own_folders(&path, &["c1", "c2", "c3", "c4", "c5"]);
        // one folder: that one; several, none, another kind of address, or no record: no one folder
        assert_eq!(found.into_iter().collect::<Vec<_>>(), [("c1".to_string(), "/x/my shop".to_string())]);
        assert_eq!(crate::adapters::file_path("file://localhost/x/shop").as_deref(), Some("/x/shop"));
        assert_eq!(crate::adapters::file_path("file:///"), None);
        assert!(own_folders(&dir.join("none.db"), &["c1"]).is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_held_agents_request_to_run_a_command_is_put_as_the_command_itself() {
        let me = Agent { deliver: Some(airband_core::agent::Deliver::Held), ..crate::adapters::agent_with("a1", NAME) };
        // as `agy acp` 1.5.15 asks it
        let request = json!({ "sessionId": "s", "toolCall": { "toolCallId": "call_1", "name": "run_command", "kind": "execute", "title": "echo airband-probe > made.txt", "rawInput": { "CommandLine": "echo airband-probe > made.txt", "WaitMsBeforeAsync": 5000, "toolSummary": "Write airband-probe to made.txt" } }, "options": [{ "optionId": "allow", "kind": "allow_once" }, { "optionId": "deny", "kind": "reject_once" }] });
        let Some(ask) = acp_leave(&request, &me) else { panic!("not read as a command") };
        assert_eq!(ask.what, "run `echo airband-probe > made.txt`");
        assert!(ask.detail.starts_with("run command\n") && ask.detail.contains("Write airband-probe to made.txt"));
        let write = json!({ "toolCall": { "name": "write_file", "kind": "edit", "title": "File note.txt", "rawInput": { "Content": "hello", "Overwrite": true, "Path": "/x/shop/note.txt" } } });
        let Some(ask) = acp_leave(&write, &me) else { panic!("not read as a file") };
        assert_eq!(ask.what, "write the file /x/shop/note.txt");
        // the row's words for it, with what they need missing: not asked, so not allowed
        assert!(acp_leave(&json!({ "toolCall": { "name": "run_command", "rawInput": {} } }), &me).is_none());
        // a file it edits, as `agy acp` 1.5.15 asks it on Gemini 4 Neon: one change or several in one call, the same tool
        let edit = json!({ "toolCall": { "name": "edit_file", "kind": "edit", "title": "File notes.txt", "rawInput": { "Path": "/x/shop/notes.txt", "Replacement": "ALPHA\nBETA", "Target": "alpha\nbeta" } } });
        let Some(ask) = acp_leave(&edit, &me) else { panic!("not read as a file") };
        assert_eq!(ask.what, "edit the file /x/shop/notes.txt");
        // a tool its row has no words for is put as itself, by its name with what it was given, never by its
        // title, and never as JSON: the call goes with it typed
        let Some(ask) = acp_leave(&json!({ "toolCall": { "name": "send_command_input", "title": "Input", "rawInput": { "Input": "y\n" } } }), &me) else { panic!("not put as itself") };
        assert_eq!(ask.what, "use send command input with Input: y");
        assert_eq!(ask.call.as_ref().map(|c| c.tool.as_str()), Some("send_command_input"));
        // one that does not name its tool is not asked: no name is made up for it
        assert!(acp_leave(&json!({ "toolCall": { "title": "File note.txt", "rawInput": {} } }), &me).is_none());
    }

    #[test]
    fn pre_tool_use_for_airband_mcp_claims_the_root_conversation_and_ignores_other_tools() {
        let root = "11111111-2222-3333-4444-555555555555";
        let child = "aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee";
        let payload = json!({
            "hookEventName": "PreToolUse",
            "conversationId": child,
            "rootConversationId": root,
            "toolCall": {
                "name": "call_mcp_tool",
                "args": {
                    "ServerName": "airband",
                    "ToolName": "send_to_agent",
                    "Arguments": { "to": "desk/shop", "text": "hello" }
                }
            }
        });
        let claim = mcp_claim(&payload).expect("expected claim");
        assert_eq!(claim.agent, root);
        assert_eq!(claim.name, "send_to_agent");
        assert_eq!(claim.arguments, json!({ "to": "desk/shop", "text": "hello" }));
        assert!(events(&payload).is_empty(), "PreToolUse must not emit session events");

        // String-encoded Arguments also parse cleanly.
        let string_args = json!({
            "hookEventName": "PreToolUse",
            "conversationId": root,
            "toolCall": {
                "name": "call_mcp_tool",
                "args": { "ServerName": "airband", "ToolName": "list_agents", "Arguments": "{\"details\":true}" }
            }
        });
        let claim = mcp_claim(&string_args).expect("expected string-args claim");
        assert_eq!(claim.agent, root);
        assert_eq!(claim.arguments, json!({ "details": true }));

        // Other MCP servers and non-MCP tools are ignored.
        let other_server = json!({
            "hookEventName": "PreToolUse",
            "conversationId": root,
            "toolCall": { "name": "call_mcp_tool", "args": { "ServerName": "other", "ToolName": "click", "Arguments": {} } }
        });
        assert!(mcp_claim(&other_server).is_none());
        let other_tool = json!({
            "hookEventName": "PreToolUse",
            "conversationId": root,
            "toolCall": { "name": "run_command", "args": { "CommandLine": "ls" } }
        });
        assert!(mcp_claim(&other_tool).is_none());
    }

    #[test]
    fn shared_server_mode_and_restart_commands_cover_remote_control_and_local_modes() {
        assert!(ADAPTER.after_account_switch.is_some());
        let rc_status = "Status: running\nPID: 1234\nMode: remote-control\nAuth: unauthenticated\n";
        assert_eq!(shared_server_mode(rc_status), Some(SharedServer::RemoteControl));
        assert_eq!(restart_commands(SharedServer::RemoteControl), &[&["remote-control", "stop"][..], &["remote-control", "start"][..]]);

        let local_status = "Status: running\nPID: 5678\nMode: server\nAuth: ok\n";
        assert_eq!(shared_server_mode(local_status), Some(SharedServer::Local));
        assert_eq!(restart_commands(SharedServer::Local), &[&["server", "restart", "--force"][..]]);

        assert_eq!(shared_server_mode("Status: inactive\n"), None);
        assert_eq!(shared_server_mode(""), None);
    }
}

#[cfg(test)]
mod golden;
#[cfg(test)]
mod row;
