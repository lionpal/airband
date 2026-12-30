//! Codex, in a terminal he opened himself or reached through its own server.
//!
//! Codex has hooks of the common shape (`hooks.rs`): a command run on an event, the event as JSON on its
//! standard input, and for a permission request the decision as JSON on its standard output. So this adapter
//! is short. Two things differ, and both in Codex's favour:
//!
//! - His words reach a session as a turn of his own. `codex queue` puts a message into a session that is
//!   already open, and the session takes it as if he had typed it. Nothing has to be taken over first.
//! - Its model comes with every event, so there is no transcript to read for it.
//!
//! - Codex runs one server on the computer that its sessions go through (a socket file in its folder). It
//!   says which sessions are open now, so one that was open before the tower started is found with nothing
//!   typed in it, and `codex queue` reaches it.
//! - What a session says comes two ways. Its hooks say it at once, but Codex reads those only when a session
//!   starts and only once he has trusted them. So the tower also watches the server, which says what every
//!   open session's newest turn came to, hooks or none. Both name the turn by Codex's own id for it, and the
//!   tower takes what a turn said once.
//!
//! One thing he has to do himself, once: Codex runs a hook only after he has looked at it and trusted it
//! (`/hooks` inside Codex), and again whenever it changes. `airband install` writes the hooks and says so.
#![expect(clippy::disallowed_macros, reason = "speaks the tool's own app-server protocol")]
mod keys;
pub(crate) use keys::Row;
mod commands;
mod async_questions;
mod held_hooks;
mod access;
mod history;
use crate::adapters::Still;
use crate::adapters::env;
use crate::adapters::hooks::{On, on, text};
use airband_core::agent::{Agent, AgentEvent, Deliver, Event, PermissionAsk};
use serde_json::Value;
use std::path::PathBuf;

const NAME: &str = "codex";

fn agent_of(hook: &Value) -> Option<Agent> {
    let id = text(hook, "session_id")?;
    let mut meta = serde_json::Map::new();
    if let Some(model) = text(hook, "model") {
        meta.insert("model".into(), Value::String(model));
    }
    // where its record of the session is, for what it runs with to be read there
    if let Some(record) = text(hook, "transcript_path") {
        meta.insert(RECORD.into(), Value::String(record));
    }
    Some(Agent {
        // What he says is queued for the session with the tool's own command (`deliver` below). The session takes
        // it as a turn of his. One the tower holds is reached through its holder (`crate::adapters::as_held`).
        deliver: Some(Deliver::Harness { name: NAME.into(), session: id.clone() }),
        cwd: text(hook, "cwd"),
        name: env(crate::vars::NAME),
        meta,
        ..crate::adapters::agent_with(id, NAME)
    })
}

pub(crate) fn events(hook: &Value) -> Vec<AgentEvent> {
    let events = crate::adapters::hooks::session_events(HOOKS, hook).unwrap_or_else(|| match crate::adapters::hooks::which(HOOKS, crate::adapters::hooks::named(hook)) {
        Some(at @ (Hook::SubagentStart | Hook::SubagentStop)) => vec![Event::Subagent { done: at == Hook::SubagentStop, what: text(hook, "agent_type").unwrap_or_default() }],
        _ => Vec::new(),
    });
    crate::adapters::hooks::from_agent(agent_of(hook), events)
}

/// Where a session's record (its rollout file) is kept among what it reports (`Agent::meta`).
const RECORD: &str = "transcript";

/// How much of the end of a session's record is read for what it runs with: its newest turn's settings are
/// near the end, after that turn's own lines.
const RAN_TAIL: u64 = 1024 * 1024;

/// What a session runs with, from the newest turn's settings in its record (`turn_context`): its model, its
/// reasoning effort (none when the record names none), and its approval and sandbox as the one mode of the
/// held program's that has exactly those (its row's `modes`). An approval and sandbox that no mode has exactly
/// is not carried on in the nearest.
fn ran(agent: &Agent) -> crate::adapters::Ran {
    let Some(path) = agent.meta.get(RECORD).and_then(Value::as_str) else { return crate::adapters::Ran::default() };
    let path = std::path::Path::new(path);
    let Ok(size) = airband_io::files::metadata(path).map(|m| m.len()) else { return crate::adapters::Ran::default() };
    let tail = airband_io::files::read_part(path, size.saturating_sub(RAN_TAIL), RAN_TAIL).unwrap_or_default();
    ran_in(&String::from_utf8_lossy(&tail))
}

fn ran_in(tail: &str) -> crate::adapters::Ran {
    use crate::adapters::Said;
    let Some(turn) = tail.lines().rev().filter_map(|l| serde_json::from_str::<Value>(l).ok()).find(|l| l["type"] == "turn_context").map(|l| l["payload"].clone()) else {
        return crate::adapters::Ran::default();
    };
    let model = turn["model"].as_str().filter(|m| !m.is_empty()).map_or(Said::Unsaid, |m| Said::Is(m.to_string()));
    let effort = match &turn["effort"] {
        Value::Null => Said::Unset,
        Value::String(e) if !e.is_empty() => Said::Is(e.clone()),
        _ => Said::Unsaid,
    };
    let mode = if turn["approval_policy"].is_null() || turn["sandbox_policy"].is_null() {
        Said::Unsaid
    } else {
        // the one mode every field of which the turn has exactly as written
        let modes = crate::adapters::tool_row(NAME).and_then(|t| t.said(Row::Modes)).and_then(Value::as_object);
        let mut matching = modes.into_iter().flatten().filter(|(_, fields)| fields.as_object().is_some_and(|f| !f.is_empty() && f.iter().all(|(k, v)| turn[k] == *v)));
        match (matching.next(), matching.next()) {
            (Some((id, _)), None) => Said::Is(id.clone()),
            _ => Said::Unlisted,
        }
    };
    crate::adapters::Ran { model, effort, mode }
}

/// Where a session's native id is passed for held sessions whose transcript path is not in `Agent::meta`.
const SESSION: &str = "session";
/// How much of the end of a rollout is read when checking what a working session is doing.
const HEARD_TAIL: u64 = 96 * 1024;
/// Grace period past an intentional sleep or wait deadline before treating the call as hung.
const SLEEP_OVERDUE_MS: u64 = 15 * 60 * 1000;

/// What it runs on, which every event of its says, plus an intentional sleep or background wait read from its record.
pub(crate) fn glance(agent: &Agent) -> crate::adapters::Glance {
    let doing = heard(agent).doing;
    crate::adapters::Glance { doing, model: agent.meta.get("model").and_then(Value::as_str).map(String::from), effort: None }
}

/// Locate a Codex session's rollout file from `Agent::meta["transcript"]` or its UUIDv7 session id.
fn rollout_path(agent: &Agent) -> Option<PathBuf> {
    if let Some(path) = agent.meta.get(RECORD).and_then(Value::as_str).filter(|p| !p.is_empty()) {
        return Some(PathBuf::from(path));
    }
    let session = agent.meta.get(SESSION).and_then(Value::as_str).filter(|s| !s.is_empty()).unwrap_or(&agent.id);
    let root = home().join(crate::adapters::row_says(NAME, Row::Sessions));
    let day = rollout_day(session)?;
    let ending = format!("-{session}.jsonl");
    let files = airband_io::files::entries(&root.join(day)).ok()?;
    files.into_iter().find(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.ends_with(&ending)))
}

/// When a Codex session's rollout was last written, whether a tool call in it is still open, and a short label
/// when that open call is an intentional sleep or long background wait.
pub(crate) fn heard(agent: &Agent) -> crate::adapters::Heard {
    let Some(path) = rollout_path(agent) else { return crate::adapters::Heard::default() };
    let Ok(size) = airband_io::files::metadata(&path).map(|m| m.len()) else { return crate::adapters::Heard::default() };
    let written = crate::adapters::written(&path);
    let tail = airband_io::files::read_part(&path, size.saturating_sub(HEARD_TAIL), HEARD_TAIL).unwrap_or_default();
    let (written, calling, doing) = rollout_state(&String::from_utf8_lossy(&tail), written, airband_core::clock::now_ms());
    crate::adapters::Heard { written, helpers: None, calling, doing }
}

struct OpenCall {
    call_id: String,
    namespace: Option<String>,
    name: String,
    args: String,
    at: Option<u64>,
}

fn rollout_state(tail: &str, written: Option<u64>, now_ms: u64) -> (Option<u64>, bool, Option<String>) {
    let mut last_at: Option<u64> = None;
    let mut open: Vec<OpenCall> = Vec::new();
    for line in tail.lines() {
        let Ok(record) = serde_json::from_str::<Value>(line) else { continue };
        let kind = record["type"].as_str().unwrap_or("");
        let at = record["timestamp"].as_str().and_then(airband_core::clock::parse_rfc3339);
        let payload = &record["payload"];
        let ptype = payload["type"].as_str().unwrap_or("");
        if matches!(kind, "response_item" | "event_msg") && ptype != "token_count"
            && let Some(ts) = at
        {
            last_at = Some(last_at.map_or(ts, |prev| prev.max(ts)));
        }
        if kind == "turn_context" || (kind == "event_msg" && matches!(ptype, "task_started" | "task_complete" | "turn_aborted")) {
            open.clear();
            continue;
        }
        if kind != "response_item" {
            continue;
        }
        match ptype {
            "function_call" | "custom_tool_call" => {
                let Some(call_id) = payload["call_id"].as_str().filter(|id| !id.is_empty()) else { continue };
                let name = payload["name"].as_str().unwrap_or("").to_string();
                let namespace = payload["namespace"].as_str().filter(|s| !s.is_empty()).map(str::to_string);
                let args = payload["arguments"].as_str().or_else(|| payload["input"].as_str()).unwrap_or("").to_string();
                open.retain(|c| c.call_id != call_id);
                open.push(OpenCall { call_id: call_id.to_string(), namespace, name, args, at });
            }
            "function_call_output" | "custom_tool_call_output" => {
                if let Some(call_id) = payload["call_id"].as_str() {
                    open.retain(|c| c.call_id != call_id);
                }
            }
            _ => {}
        }
    }
    let activity = match (last_at, written) {
        (Some(at), Some(file)) => Some(at.min(file)),
        (None, file) => file,
        (at, None) => at,
    };
    let Some(active) = open.last() else {
        return (activity, false, None);
    };
    let (calling, doing) = open_call_status(active, now_ms);
    (activity, calling, doing)
}

fn open_call_status(call: &OpenCall, now_ms: u64) -> (bool, Option<String>) {
    let is_sleep = (call.namespace.as_deref() == Some("clock") && call.name == "sleep")
        || call.name == "clock.sleep"
        || (call.name == "sleep" && json_u64(&call.args, "duration_ms").is_some());
    if is_sleep {
        if let Some(duration_ms) = json_u64(&call.args, "duration_ms") {
            if let Some(started) = call.at {
                let ends_at = started.saturating_add(duration_ms);
                if now_ms > ends_at.saturating_add(SLEEP_OVERDUE_MS) {
                    return (false, None);
                }
                let rem = ends_at.saturating_sub(now_ms);
                let label = if rem >= 60_000 {
                    format!("Sleeping ({} left)", format_duration_ms(rem))
                } else {
                    "Waking from sleep".into()
                };
                return (true, Some(label));
            }
            return (true, Some(format!("Sleeping {}", format_duration_ms(duration_ms))));
        }
        return (true, Some("Sleeping".into()));
    }
    let is_wait = call.name == "write_stdin"
        || (call.name == "exec" && (call.args.contains("write_stdin") || call.args.contains("Start-Sleep") || call.args.contains("yield_time_ms")));
    if is_wait {
        if let (Some(started), Some(yield_ms)) = (call.at, exec_yield_time_ms(&call.args))
            && now_ms > started.saturating_add(yield_ms).saturating_add(SLEEP_OVERDUE_MS)
        {
            return (false, None);
        }
        return (true, Some("Waiting on background job".into()));
    }
    (true, None)
}

fn json_u64(raw: &str, key: &str) -> Option<u64> {
    serde_json::from_str::<Value>(raw).ok()?.get(key)?.as_u64()
}

fn exec_yield_time_ms(raw: &str) -> Option<u64> {
    if let Some(v) = json_u64(raw, "yield_time_ms") {
        return Some(v);
    }
    let after = raw.split("yield_time_ms").nth(1)?;
    let digits: String = after.chars().skip_while(|c| !c.is_ascii_digit()).take_while(|c| c.is_ascii_digit()).collect();
    digits.parse().ok()
}

pub(crate) fn format_duration_ms(ms: u64) -> String {
    if ms >= 3_600_000 {
        let tenths = (ms + 180_000) / 360_000;
        if tenths.is_multiple_of(10) {
            format!("{}h", tenths / 10)
        } else {
            format!("{}.{}h", tenths / 10, tenths % 10)
        }
    } else if ms >= 60_000 {
        let mins = (ms + 30_000) / 60_000;
        if mins >= 60 { "1h".into() } else { format!("{mins}m") }
    } else {
        format!("{}s", ((ms + 500) / 1000).max(1))
    }
}

static CODEX_RECORD: crate::adapters::Record = crate::adapters::Record {
    touched: |_| Vec::new(),
    steps: |_, _| Vec::new(),
    turn: |_| crate::adapters::Turn::Unsaid,
    closing: |_| None,
    heard,
    failed: |_| crate::adapters::Failed::default(),
};

/// A request for leave, as he is asked it: whole, never cut, because what he reads is what will run.
pub(crate) fn permission(hook: &Value) -> Option<PermissionAsk> {
    let (tool, input) = crate::adapters::hooks::permission_hook(HOOKS, hook)?;
    // the row's words for one of Codex's own tools; any other says what it is doing itself
    // its row names no mark for a server's tool: any other tool is Codex's by its own name, carried typed for a
    // radio to draw as itself
    let call = crate::adapters::leave::call(tool, input, "");
    let what = crate::adapters::leave::what(NAME, tool, input, Some(text(input, "description").unwrap_or_else(|| call.asks())))?;
    // one too long to put in front of him whole is not asked on the phone: Codex asks at its keyboard
    crate::adapters::leave::ask(agent_of(hook)?, tool, what, input, crate::adapters::leave::Rest::AtKeyboard, None, crate::adapters::leave::unworded(NAME, tool, call))
}

/// His words into that session as a turn of his own, by Codex's own queue.
fn deliver(session: &str, words: &str) -> Result<(), String> {
    let program = crate::adapters::row_says(NAME, airband_core::catalog::ToolKey::Program);
    let argv = crate::adapters::tool_row(NAME).map(|t| t.command(crate::adapters::tools::codex::Row::Deliver, &[("program", &program), ("session", session), ("words", words)])).unwrap_or_default();
    let (program, args) = argv.split_first().ok_or("its row gives no way to hand it words")?;
    // what it writes on failing is its own, and can hold his words: never read to him or logged
    let done = airband_io::child::command(program).args(args).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).status().map_err(|e| format!("{} could not be started: {e}", crate::adapters::called(NAME).0))?;
    if done.success() { Ok(()) } else { Err(didnt_take(&crate::adapters::called(NAME).0, program)) }
}

/// End a watched thread through its server. Other threads can share the same server process.
fn put_away(session: &str) -> Result<(), String> {
    archive_idle(&mut Server::connect().ok_or("The session server could not be reached.")?, session)
}

fn archive_idle(server: &mut Server, session: &str) -> Result<(), String> {
    let params = serde_json::json!({ "threadId": session });
    let read = server.ask("thread/read", params.clone()).ok_or("The session could not be read.")?;
    let thread = &read["thread"];
    if thread["id"].as_str() != Some(session) || thread["status"]["type"].as_str() != Some("idle") {
        return Err("Only an idle session can be ended. Wait for its turn to finish.".into());
    }
    server.ask("thread/archive", params).map(|_| ()).ok_or_else(|| "The server did not confirm that the session was archived.".into())
}

/// Archiving unloads this thread from its clients. Restoring its saved record leaves it unloaded,
/// ready to resume in the holder. Neither operation stops the shared server.
fn release_session(session: &str) -> Result<crate::adapters::RestoreSession, String> {
    let mut server = Server::connect().ok_or("The session server could not be reached.")?;
    archive_idle(&mut server, session)?;
    let params = serde_json::json!({ "threadId": session });
    let restored = server.ask("thread/unarchive", params.clone()).or_else(|| Server::connect()?.ask("thread/unarchive", params));
    let thread = restored.as_ref().and_then(|r| r.get("thread")).ok_or("The thread was archived. Its history is saved, but restoring it was not confirmed.")?;
    if thread["id"].as_str() != Some(session) || thread["status"]["type"].as_str() != Some("notLoaded") {
        return Err("The thread did not stay released for takeover.".into());
    }
    let session = session.to_owned();
    Ok(Some(Box::new(move || {
        let restored = Server::connect().and_then(|mut s| s.ask("thread/resume", serde_json::json!({ "threadId": session })));
        if restored.as_ref().is_some_and(|r| r["thread"]["id"] == session) { Ok(()) } else { Err("The saved thread could not be reopened.".into()) }
    })))
}

/// What he is told when the tool's own command would not take his words: that it failed, and where to look.
fn didnt_take(tool: &str, program: &str) -> String {
    format!("{tool} did not take it: {program} stopped with an error. Running it in a terminal shows why.")
}

// ---- what Codex itself says is open, and where it has worked ----

/// The socket file Codex's server listens on. Codex makes it on Windows too, with the same kind of socket.
#[cfg(unix)]
type Stream = std::os::unix::net::UnixStream;
#[cfg(windows)]
type Stream = uds_windows::UnixStream;

/// How long Codex's server has to take or give one message.
const SOCKET_WITHIN: std::time::Duration = std::time::Duration::from_secs(3);
/// How many messages the server sends of its own accord are passed over while an answer is waited for, and
/// while a thread's pending request is looked for: it cannot go on for ever.
const PASSED_OVER_MOST: usize = 400;
const PENDING_LOOKED_AT_MOST: usize = 200;
/// The most pages of loaded threads asked for.
const PAGES_MOST: usize = 20;
/// The id the request to follow a thread goes under: far above the ids `Server::ask` counts up from one.
const RESUME_ID: u64 = 1_000_000;
/// While a request waits on him, how long one read of what the server says may take: the tool is asked every few
/// seconds whether it still waits, and a read never holds that up.
const HEARD_WITHIN: std::time::Duration = std::time::Duration::from_millis(200);
/// How many of the newest session files are read for the folder each was in.
const FILES_READ: usize = 300;

/// A conversation with Codex's own server on this computer: one request and its answer at a time.
struct Server {
    socket: tungstenite::WebSocket<Stream>,
    asked: u64,
}

impl Server {
    /// Nothing when the server is not running: it is Codex that starts it, never the tower.
    fn connect() -> Option<Server> {
        Self::with_experimental_api(false)
    }

    fn with_experimental_api(experimental: bool) -> Option<Server> {
        let stream = Stream::connect(control_socket()).ok()?;
        stream.set_read_timeout(Some(SOCKET_WITHIN)).ok()?;
        stream.set_write_timeout(Some(SOCKET_WITHIN)).ok()?;
        let (socket, _) = tungstenite::client("ws://localhost/", stream).ok()?;
        let mut server = Server { socket, asked: 0 };
        server.ask("initialize", serde_json::json!({ "capabilities": {"experimentalApi": experimental}, "clientInfo": { "name": "airband", "title": "airband", "version": env!("CARGO_PKG_VERSION") } }))?;
        server.socket.send(tungstenite::Message::text(serde_json::json!({ "jsonrpc": "2.0", "method": "initialized" }).to_string())).ok()?;
        Some(server)
    }
    /// The answer to one request. Nothing when the server refused it or did not answer in time.
    fn ask(&mut self, method: &str, params: Value) -> Option<Value> {
        self.asked += 1;
        self.socket.send(tungstenite::Message::text(serde_json::json!({ "jsonrpc": "2.0", "id": self.asked, "method": method, "params": params }).to_string())).ok()?;
        // what it says meanwhile of its own accord is passed over; it cannot go on for ever
        for _ in 0..PASSED_OVER_MOST {
            let tungstenite::Message::Text(text) = self.socket.read().ok()? else { continue };
            let said: Value = serde_json::from_str(text.as_str()).ok()?;
            if said["id"].as_u64() == Some(self.asked) {
                return said.get("result").cloned();
            }
        }
        None
    }
}

/// Every thread Codex's server has loaded, each as the server describes it. Nothing when any of them could
/// not be read just now: one that cannot be read is not one that has gone.
fn threads(server: &mut Server) -> Option<Vec<Value>> {
    let (mut threads, mut cursor) = (Vec::new(), Value::Null);
    for _ in 0..PAGES_MOST {
        let page = server.ask("thread/loaded/list", serde_json::json!({ "cursor": cursor }))?;
        for id in page["data"].as_array()?.iter().filter_map(Value::as_str) {
            threads.push(server.ask("thread/read", serde_json::json!({ "threadId": id }))?["thread"].clone());
        }
        cursor = page["nextCursor"].clone();
        if cursor.is_null() {
            break;
        }
    }
    Some(threads)
}

/// The sessions open now: the threads Codex's server had loaded at the watcher's last look (`watch`), each
/// read for where it is. The server is asked by the watcher alone. Nothing when that look could not say.
fn open() -> Option<Vec<crate::adapters::Open>> {
    crate::lock::held(&LAST_LOOK).clone()
}
/// What the watcher's last look at Codex's server found open: nothing when it could not say (the server was not
/// running, or a thread could not be read just then).
static LAST_LOOK: std::sync::Mutex<Option<Vec<crate::adapters::Open>>> = std::sync::Mutex::new(None);

/// One of Codex's threads, as it describes it, as a session on the radio. A subagent's thread is its
/// parent's business, and one that keeps no record is a one-off run: neither is his to talk to. The name
/// a thread has is one Codex made up from its first words, so it is not taken for a name he gave.
fn open_of(thread: &Value) -> Option<crate::adapters::Open> {
    if !thread["parentThreadId"].is_null() || thread["ephemeral"] == true {
        return None;
    }
    let id = text(thread, "id")?;
    let mut meta = serde_json::Map::new();
    if let Some(model) = text(thread, "model") {
        meta.insert("model".into(), Value::String(model));
    }
    if let Some(record) = text(thread, "path") {
        meta.insert(RECORD.into(), Value::String(record));
    }
    Some(crate::adapters::Open {
        agent: Agent { deliver: Some(Deliver::Harness { name: NAME.into(), session: id.clone() }), cwd: text(thread, "cwd"), meta, ..crate::adapters::agent_with(id, NAME) },
        idle: thread["status"]["type"] == "idle",
    })
}

/// What a thread's newest turn has come to, as the server gives the turn: it is being worked on, or it is
/// over and this is what came of it. What it said is the last thing Codex wrote in the turn, the same words
/// its hook is given, and carries the turn's id.
fn turn_event(turn: &Value) -> Option<Event> {
    let id = turn["id"].as_str()?;
    Some(match turn["status"].as_str()? {
        "inProgress" => Event::Working,
        "completed" => {
            let said = turn["items"]
                .as_array()
                .into_iter()
                .flatten()
                .rev()
                .filter(|item| item["type"] == "agentMessage" && !(item["delivery"] == "async" && item["questions"].as_array().is_some_and(|q| !q.is_empty())))
                .find_map(|item| item["text"].as_str().map(scrub_diagnostic_warning).filter(|t| !t.is_empty()));
            match said {
                Some(text) => Event::Said { text, kind: None, turn: Some(id.to_string()) },
                None => Event::Stopped { why: None, ended: None, failure: None, resets: None },
            }
        }
        "failed" => {
            // its words, with when its usage limit resets read out of them by its row (`failure_words`)
            let told = crate::adapters::Failed::read(NAME, failure(&turn["error"]), turn["error"]["message"].as_str().map(String::from));
            Event::Stopped { why: told.words, ended: Some(airband_core::agent::TurnEnded::Failed), failure: told.failure, resets: told.resets }
        }
        "interrupted" => Event::Stopped { why: None, ended: Some(airband_core::agent::TurnEnded::Interrupted), failure: None, resets: None },
        _ => return None,
    })
}

/// Strip Codex CLI's local SQLite diagnostic-log warning when injected inline into an agent's output stream
/// (for example under heavy concurrent Codex load on Windows). Preserves all surrounding agent text or errors.
fn scrub_diagnostic_warning(text: &str) -> String {
    const PREFIXES: [&str; 2] = [
        "Warning: Codex couldn't save diagnostic logs to its local database.",
        "Warning: Codex couldn\u{2019}t save diagnostic logs to its local database.",
    ];
    let mut out = text.to_string();
    loop {
        let found = PREFIXES.iter().filter_map(|p| out.find(p).map(|i| (i, p.len()))).min_by_key(|(i, _)| *i);
        let Some((start, plen)) = found else { break };
        let tail = &out[start + plen..];
        let end = if let Some(rel) = tail.find("for diagnostics.") {
            start + plen + rel + "for diagnostics.".len()
        } else if let Some(rel) = tail.find('\n') {
            start + plen + rel
        } else {
            out.len()
        };
        let mut cut_start = start;
        let mut cut_end = end;
        while cut_end < out.len() && matches!(out.as_bytes()[cut_end], b' ' | b'\t' | b'\r' | b'\n') {
            cut_end += 1;
        }
        while cut_start > 0 && matches!(out.as_bytes()[cut_start - 1], b' ' | b'\t') {
            cut_start -= 1;
        }
        out.replace_range(cut_start..cut_end, "");
    }
    out.trim().to_string()
}

/// Codex can send this notice as the entire answer instead of a typed error.
/// A discussion of limits, or a request to retry for another reason, is still an answer.
fn failure_in_text(text: &str) -> Option<airband_core::failure::Failure> {
    let cleaned = scrub_diagnostic_warning(text);
    let text = cleaned.trim();
    let rest = text.strip_prefix("You’ve hit your usage limit")
        .or_else(|| text.strip_prefix("You've hit your usage limit"))?;
    let rest = rest.strip_prefix('.').unwrap_or(rest).trim_start();
    (rest.is_empty() || rest.starts_with("Visit https://chatgpt.com/settings/usage ")
        || rest.starts_with("Try again at ") || rest.starts_with("Try again in "))
        .then_some(airband_core::failure::Failure::UsageLimit)
}

/// Why a turn failed, typed, by the code Codex gives its error (`codexErrorInfo`), read by its row's `failures`: a
/// word, or an object whose one key is the word (`{ "httpConnectionFailed": { "httpStatusCode": 502 } }`).
fn failure(error: &Value) -> Option<airband_core::failure::Failure> {
    let info = &error["codexErrorInfo"];
    let code = info.as_str().or_else(|| info.as_object().and_then(|o| o.keys().next()).map(String::as_str));
    code.and_then(|c| crate::adapters::failure(NAME, c)).or_else(|| failure_in_text(error["message"].as_str()?))
}

/// What a thread is stopped at, as the server describes it, or what of it is put to him from here: a request for
/// leave, its agent's questions to him (`request_user_input`), or both.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Waits {
    leave: bool,
    questions: bool,
}
impl Waits {
    fn any(self) -> bool {
        self.leave || self.questions
    }
}
fn waits_on(thread: &Value) -> Waits {
    let flagged = |flag: &str| thread["status"]["activeFlags"].as_array().is_some_and(|flags| flags.iter().any(|f| f == flag));
    Waits { leave: flagged("waitingOnApproval"), questions: flagged("waitingOnUserInput") }
}

/// The request Codex's server sends when its agent asks him questions (its `request_user_input` tool).
const USER_INPUT: &str = "item/tool/requestUserInput";

/// What its agent asks him in a `request_user_input` request: each question with the answers it offered. None
/// when any asks for a secret, which is never put on the phone: then all of them stay at Codex's keyboard.
fn questions_of(request: &Value) -> Vec<airband_core::agent::Asked> {
    let asked: Vec<&Value> = request["params"]["questions"].as_array().into_iter().flatten().collect();
    if asked.iter().any(|q| q["isSecret"] == true) {
        return Vec::new();
    }
    let questions: Vec<airband_core::agent::Asked> = asked
        .iter()
        .filter_map(|q| {
            let text = q["question"].as_str().map(str::trim).filter(|t| !t.is_empty())?.to_string();
            let choices = q["options"].as_array().into_iter().flatten().filter_map(|o| o["label"].as_str()).map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect();
            Some(airband_core::agent::Asked { text, choices, multiple: false })
        })
        .collect();
    // one that asks nothing he could answer leaves all of them at the keyboard
    if questions.len() == asked.len() { questions } else { Vec::new() }
}

/// The same server request represents blocking and asynchronous questions.
fn question_request(agent: airband_core::agent::Agent, request: &Value, questions: &[airband_core::agent::Asked]) -> Option<airband_core::agent::PermissionAsk> {
    use airband_core::agent::QuestionBehavior;
    let params = &request["params"];
    let mut ask = crate::adapters::leave::asking(agent, "request_user_input", params, questions, crate::adapters::leave::Rest::AtKeyboard)?;
    ask.question_behavior = params["isBlocking"].as_bool().map(|blocks| if blocks { QuestionBehavior::Blocking } else { QuestionBehavior::Nonblocking });
    Some(ask)
}

/// His answers as Codex's server takes them: by each question's id, a list of answers. One it offered is that
/// label; his own words go as Codex's own screen gives them, a note after the label (here with no label).
fn answers_reply(request: &Value, answers: &[crate::adapters::Answered]) -> Value {
    let asked = request["params"]["questions"].as_array().map(Vec::as_slice).unwrap_or_default();
    let by_id: serde_json::Map<String, Value> = asked
        .iter()
        .zip(answers)
        .filter_map(|(q, answered)| {
            // its questions take one answer each: nothing it asks takes several
            let said = &answered.said();
            let offered = q["options"].as_array().into_iter().flatten().filter_map(|o| o["label"].as_str()).any(|l| l.trim() == said.as_str());
            let answer = if offered { said.clone() } else { format!("user_note: {said}") };
            Some((q["id"].as_str()?.to_string(), serde_json::json!({ "answers": [answer] })))
        })
        .collect();
    serde_json::json!({ "answers": by_id })
}

/// What Codex calls its tool that runs a command, as its row has it.
const SHELL: &str = "shell";

/// The requests for approval Codex's server sends, by their method: to run a command (the one that can be put
/// to him from here), and to change files.
const APPROVALS: [&str; 2] = ["item/commandExecution/requestApproval", "item/fileChange/requestApproval"];

/// A request of Codex's server to run a command, as he is asked it: the command whole, where it runs, and the
/// reason Codex gave. Any other kind of request (a change to files, which the server describes only by a
/// reference) is not put to him from here: it stays at Codex's keyboard.
fn leave_of(agent: Agent, request: &Value) -> Option<PermissionAsk> {
    if request["method"] != APPROVALS[0] {
        return None;
    }
    let params = &request["params"];
    let command = params["command"].as_str().filter(|c| !c.trim().is_empty())?;
    let mut input = serde_json::Map::new();
    input.insert("command".into(), command.into());
    for key in ["cwd", "reason"] {
        if let Some(said) = params[key].as_str().filter(|s| !s.is_empty()) {
            input.insert(key.into(), said.into());
        }
    }
    // in its row's words for a command its shell runs
    let input = Value::Object(input);
    let what = crate::adapters::leave::what(NAME, SHELL, &input, None)?;
    let ask = crate::adapters::leave::ask(agent, SHELL, what, &input, crate::adapters::leave::Rest::AtKeyboard, None, None)?;
    // its own "don't ask again for this command this session", when the request offers it (`availableDecisions`)
    let for_session = params["availableDecisions"].as_array().is_some_and(|d| d.iter().any(|d| d == FOR_SESSION));
    Some(PermissionAsk { always: for_session.then(|| "this command for the rest of this session".to_string()), ..ask })
}

/// Codex's answer that allows a command for the rest of its session.
const FOR_SESSION: &str = "acceptForSession";

/// Put a session's pending request to him, of the kinds `wanted` (leave, its agent's questions), and give Codex his
/// answer. The server sends a request to every client that follows the thread and takes the first answer, so the
/// keyboard can still answer it meanwhile: then the server says it is settled and the question is taken back from
/// the phone. Nothing is answered unless he answered. Runs for as long as he takes.
fn put_to_him((agent, wanted): (Agent, Waits), asking: std::sync::Arc<std::sync::Mutex<crate::adapters::Asking>>) {
    use std::cell::{Cell, RefCell};
    let thread = agent.id.clone();
    let wants = |method: &str| (wanted.leave && APPROVALS.contains(&method)) || (wanted.questions && method == USER_INPUT);
    let mut key = thread.clone();
    let outcome = (|| {
        let mut server = Server::connect()?;
        // following the thread is what makes the server send its pending request here too
        server.socket.send(tungstenite::Message::text(serde_json::json!({ "jsonrpc": "2.0", "id": RESUME_ID, "method": "thread/resume", "params": { "threadId": thread, "excludeTurns": true } }).to_string())).ok()?;
        let mut request = None;
        for _ in 0..PENDING_LOOKED_AT_MOST {
            let tungstenite::Message::Text(text) = server.socket.read().ok()? else { continue };
            let said: Value = serde_json::from_str(text.as_str()).ok()?;
            if said["id"] == RESUME_ID && said.get("error").is_some() {
                return None;
            }
            // one of this thread's requests that was not answered or left already
            if said["params"]["threadId"] == thread.as_str() && !said["id"].is_null() && said["method"].as_str().is_some_and(wants) && !crate::lock::held(&asking).done(&request_key(&said, &thread)) {
                request = Some(said);
                break;
            }
        }
        let request = request?;
        key = request_key(&request, &thread);
        let questions = if request["method"] == USER_INPUT { questions_of(&request) } else { Vec::new() };
        let ask = match request["method"] == USER_INPUT {
            true => question_request(agent.clone(), &request, &questions),
            false => leave_of(agent.clone(), &request),
        };
        let Some(ask) = ask else { return Some(crate::adapters::Answer::Unanswered) };
        server.socket.get_ref().set_read_timeout(Some(HEARD_WITHIN)).ok();
        let (server, heard) = (RefCell::new(server), Cell::new(Still::Waiting));
        // read what the server has said since: it says so when the request was answered somewhere else
        let still = || {
            if heard.get() == Still::Waiting {
                heard.set(heard_since(|| server.borrow_mut().socket.read(), &request["id"]));
            }
            heard.get()
        };
        // its agent's questions: each put to him on its own, and his answers sent together, by question
        if !questions.is_empty() {
            let answer = match crate::adapters::ask_each_while(&ask, &questions, Some(&still)) {
                Ok(answers) if heard.get() == Still::Waiting => {
                    let mut server = server.borrow_mut();
                    let reply = serde_json::json!({ "jsonrpc": "2.0", "id": request["id"], "result": answers_reply(&request, &answers) }).to_string();
                    server.socket.send(tungstenite::Message::text(reply)).ok()?;
                    server.socket.flush().ok()?;
                    crate::adapters::Answer::Said(true, String::new())
                }
                // answered at the keyboard after his last answer here
                Ok(_) => crate::adapters::Answer::Unanswered,
                Err(not) => not,
            };
            return Some(answer);
        }
        let answer = crate::adapters::ask_him_while(&ask, Some(&still));
        let decision = match &answer {
            crate::adapters::Answer::Always => Some(FOR_SESSION),
            crate::adapters::Answer::Said(allow, _) => Some(if *allow { "accept" } else { "decline" }),
            _ => None,
        };
        if let Some(decision) = decision
            && heard.get() == Still::Waiting
        {
            // his answer counts once the server has it; one that could not be sent is put to him again
            let mut server = server.borrow_mut();
            let reply = serde_json::json!({ "jsonrpc": "2.0", "id": request["id"], "result": { "decision": decision } }).to_string();
            server.socket.send(tungstenite::Message::text(reply)).ok()?;
            server.socket.flush().ok()?;
        }
        Some(answer)
    })();
    // nobody there to ask, the server could not be followed or was lost meanwhile, or his answer could not be
    // given: tried again in a while; answered, here or at the keyboard, or left: that request is not asked again, and the next one the
    // session waits on is put to him at once
    crate::lock::held(&asking).over(&thread, &key, outcome.as_ref());
}

/// What Codex's server has said about a request since the last look, read until nothing more is there to read:
/// that it was settled (`serverRequest/resolved` for its id), that the connection ended (the request may still
/// wait: nothing is known of it), or neither.
fn heard_since(mut read: impl FnMut() -> tungstenite::Result<tungstenite::Message>, id: &Value) -> Still {
    loop {
        match read() {
            Ok(tungstenite::Message::Text(text)) => {
                let said: Value = serde_json::from_str(text.as_str()).unwrap_or_default();
                if said["method"] == "serverRequest/resolved" && said["params"]["requestId"] == *id {
                    return Still::Settled;
                }
            }
            Ok(_) => {}
            Err(tungstenite::Error::Io(e)) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => return Still::Waiting,
            Err(_) => return Still::Lost,
        }
    }
}

/// What one request of a thread's is known by from one connection to the next: the item it asks about. The
/// server's own id for it is only this connection's. A request with no item is known by its thread.
fn request_key(request: &Value, thread: &str) -> String {
    request["params"]["itemId"].as_str().unwrap_or(thread).to_string()
}

/// Watch Codex's server for as long as the tower runs: what each open session's newest turn has come to.
/// Which sessions there are is not this watcher's to say (`open`, which every tool has). A session whose
/// hooks report says the same turns by them; the tower takes each once. Blocks: run it on a thread of its
/// own.
fn watch(tower: crate::adapters::Tower) {
    // each thread seen: its newest turn as far as the tower has been told, and whether that turn was over.
    // Something the tower did not take is not marked, and is told again on the next look.
    let mut heard: std::collections::HashMap<String, Option<(String, bool)>> = Default::default();
    let asking: std::sync::Arc<std::sync::Mutex<crate::adapters::Asking>> = Default::default();
    // the first look that reached the server: what it finds was said before the tower started
    let mut questions = async_questions::Pending::default();
    crate::adapters::watching(|| control_socket().exists(), |first| {
        let looked = Server::with_experimental_api(true).and_then(|mut server| threads(&mut server).map(|threads| (server, threads)));
        *crate::lock::held(&LAST_LOOK) = looked.as_ref().map(|(_, threads)| threads.iter().filter_map(open_of).collect());
        let Some((mut server, threads)) = looked else { return false };
        // not the ones the tower runs itself: their driver reports for them
        let found: Vec<(Agent, Waits)> = threads.iter().filter_map(|t| Some((open_of(t)?.agent, waits_on(t)))).filter(|(a, _)| !(tower.holds)(&a.id)).collect();
        // A request for leave of a session whose hooks do not report (they were not trusted, or it was open
        // before they were written) is put to him from here. One whose hooks report asks by its hook, and is
        // not asked a second time this way. Its agent's questions come by no hook: they are put from here always.
        crate::lock::held(&asking).keep_only(|id| found.iter().any(|(a, waits)| a.id == id && waits.any()));
        let put = found.iter().map(|(a, waits)| (a, Waits { leave: waits.leave && !(tower.hooked)(&a.id), questions: waits.questions })).filter(|(_, put)| put.any());
        crate::adapters::put_each(&asking, put.map(|(a, put)| (a.id.clone(), (a.clone(), put))).collect::<Vec<_>>(), put_to_him);
        let here: Vec<Agent> = found.into_iter().map(|(a, _)| a).collect();
        for agent in &here {
            let Some(page) = server.ask("thread/turns/list", serde_json::json!({ "threadId": agent.id, "limit": 1, "itemsView": "full" })) else { continue };
            let turn = &page["data"][0];
            questions.observe(agent, turn);
            let now = turn["id"].as_str().zip(turn["status"].as_str()).map(|(id, status)| (id.to_string(), status != "inProgress"));
            let Some(was) = heard.get(&agent.id).cloned() else {
                // A turn that was already over when the thread was first seen has been said, or was said
                // before the tower started: nothing of it is said again. One under way is working.
                let told = match (first_seen(first, &now), turn_event(turn)) {
                    (FirstSeen::Working, _) => (tower.event)(AgentEvent::new(agent.clone(), Event::Working)).then(|| now.clone()),
                    (FirstSeen::Over, Some(event)) => (tower.event)(AgentEvent::new(agent.clone(), event)).then(|| now.clone()),
                    _ => Some(now.clone()),
                };
                if let Some(told) = told {
                    heard.insert(agent.id.clone(), told);
                }
                continue;
            };
            if was == now {
                continue;
            }
            let Some(event) = turn_event(turn) else { continue };
            if (tower.event)(AgentEvent::new(agent.clone(), event)) {
                heard.insert(agent.id.clone(), now);
            }
        }
        questions.keep_sessions(&here);
        heard.retain(|id, _| here.iter().any(|a| a.id == *id));
        true
    })
}

/// What is said of a thread the first time it is seen, from its newest turn: whether it is over.
#[derive(Debug, PartialEq, Eq)]
enum FirstSeen {
    /// Under way: it is working.
    Working,
    /// Over since the tower's first look (it began and ended between two looks): what it came to is said.
    Over,
    /// Nothing: there is no turn, or it was over on the first look, said before the tower started.
    Nothing,
}

fn first_seen(first: bool, newest: &Option<(String, bool)>) -> FirstSeen {
    match newest {
        Some((_, false)) => FirstSeen::Working,
        Some((_, true)) if !first => FirstSeen::Over,
        _ => FirstSeen::Nothing,
    }
}

/// Older holders sent both public messages and tool labels as activity. Use the
/// thread's UUIDv7 creation date to look in one day, without scanning every thread.
fn held_update(session: &str, activity: &str, previous: Option<&str>) -> Option<String> {
    let root = home().join(crate::adapters::row_says(NAME, Row::Sessions));
    let day = rollout_day(session)?;
    let ending = format!("-{session}.jsonl");
    let files = airband_io::files::entries(&root.join(day)).ok()?;
    let file = files.into_iter().find(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.ends_with(&ending)))?;
    update_at(&file, session, activity, previous)
}

fn rollout_day(session: &str) -> Option<String> {
    if session.len() != 36 || !session.bytes().enumerate().all(|(i, c)| match i {
        8 | 13 | 18 | 23 => c == b'-',
        14 => c == b'7',
        _ => c.is_ascii_hexdigit(),
    }) {
        return None;
    }
    let ms = i64::from_str_radix(&session[..13].replace('-', ""), 16).ok()?;
    let at = jiff::Timestamp::from_second(ms / 1000).ok()?.to_zoned_datetime(jiff::tz::TimeZone::system());
    Some(format!("{:04}/{:02}/{:02}", at.year(), at.month(), at.day()))
}

/// Check the thread id inside the file. Only complete public commentary from this
/// turn counts, even if the same words also appear in a command or tool output.
fn update_at(file: &std::path::Path, session: &str, activity: &str, previous: Option<&str>) -> Option<String> {
    use crate::adapters::lines::{From, whole_lines};
    let header = airband_io::files::first_lines(file, 1).ok()?.into_iter().next()?;
    let meta: Value = serde_json::from_str(&header).ok()?;
    if meta["type"] != "session_meta" || meta["payload"]["id"] != session {
        return None;
    }
    let end = airband_io::files::metadata(file).ok()?.len();
    let mut found = None;
    whole_lines(file, end.saturating_sub(RAN_TAIL), end, From::Anywhere, |line| {
        let Ok(record) = serde_json::from_slice::<Value>(line) else { return };
        let item = &record["payload"];
        if record["type"] == "turn_context" || (record["type"] == "event_msg" && item["type"] == "task_started") {
            found = None;
            return;
        }
        if record["type"] != "response_item" || item["type"] != "message" {
            return;
        }
        if item["role"] == "user" {
            found = None;
            return;
        }
        if item["role"] != "assistant" || item["phase"] != "commentary" || item["status"] != "completed" || !item["moderation"].is_null() {
            return;
        }
        let Some(parts) = item["content"].as_array() else { return };
        let words = parts.iter().filter(|p| p["type"] == "output_text").filter_map(|p| p["text"].as_str()).collect::<String>();
        let flat = words.split_whitespace().collect::<Vec<_>>().join(" ");
        // A tool call can split one public message into two successive previews.
        if !flat.is_empty() && (airband_core::prose::clip(&flat, crate::tower::DOING_LONGEST) == activity
            || previous.is_some_and(|prior| flat == format!("{prior} {activity}")))
        {
            found = Some(words.trim().to_string());
        }
    })?;
    found
}

/// The folders Codex has had sessions in: each session's file starts with a line that says where it was.
/// The newest few hundred files are asked.
fn worked_in(codex: &std::path::Path) -> Vec<crate::adapters::Worked> {
    // sessions/<year>/<month>/<day>/<one file per session>
    let inside = |dirs: Vec<PathBuf>| -> Vec<PathBuf> { dirs.iter().filter_map(|d| airband_io::files::entries(d).ok()).flatten().collect() };
    // newest first by when each was last written, read as a time, never by how its path sorts as text. A
    // session's file is known by its first line (`session_meta`), never by its name's ending
    let mut files: Vec<(u64, PathBuf)> = inside(inside(inside(inside(vec![codex.join(crate::adapters::row_says(NAME, crate::adapters::tools::codex::Row::Sessions))])))).into_iter().filter_map(|p| Some((crate::adapters::written(&p)?, p))).collect();
    files.sort_by_key(|(at, _)| std::cmp::Reverse(*at));
    let found = files.iter().take(FILES_READ).filter_map(|(at, file)| {
        let first = airband_io::files::first_lines(file, 1).ok()?.into_iter().next()?;
        let line: Value = serde_json::from_str(&first).ok()?;
        let folder = line["payload"]["cwd"].as_str().filter(|c| !c.is_empty() && line["type"] == "session_meta")?.to_string();
        Some(crate::adapters::Worked { folder, at: *at })
    });
    crate::adapters::newest(found)
}

// ---- setting Codex up to report: its hooks, in its own hooks file ----

/// How long, in seconds, the tool is let run its permission hook: as long as he is given to answer on his phone
/// when his settings do not say. The hook stops waiting a little before ([`crate::adapters::Permission::runs_for`]).
const PERMISSION_HOOK_RUNS: u64 = 900;
static HOOKS: &[(Hook, On)] = &[
    (Hook::SessionStart, on("SessionStart", 5)),
    (Hook::UserPromptSubmit, on("UserPromptSubmit", 5)),
    (Hook::Stop, on("Stop", 5)),
    (Hook::SubagentStart, on("SubagentStart", 5)),
    (Hook::SubagentStop, on("SubagentStop", 5)),
    (Hook::SessionEnd, on("SessionEnd", 2)),
    (Hook::PermissionRequest, on("PermissionRequest", PERMISSION_HOOK_RUNS as u32)),
];

/// Codex's hook events, as this adapter reads them; their names are in `HOOKS`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Hook {
    SessionStart,
    UserPromptSubmit,
    Stop,
    SubagentStart,
    SubagentStop,
    SessionEnd,
    PermissionRequest,
}

impl crate::adapters::hooks::Kind for Hook {
    fn common(self) -> Option<crate::adapters::hooks::Common> {
        use crate::adapters::hooks::Common;
        match self {
            Hook::SessionStart => Some(Common::Start),
            Hook::UserPromptSubmit => Some(Common::Prompt),
            Hook::Stop => Some(Common::Stop),
            Hook::SessionEnd => Some(Common::End),
            Hook::PermissionRequest => Some(Common::Permission),
            Hook::SubagentStart | Hook::SubagentStop => None,
        }
    }
}

/// The socket Codex's app server listens on, under its home, as its row has it.
fn control_socket() -> PathBuf {
    home().join(crate::adapters::row_says(NAME, crate::adapters::tools::codex::Row::ControlSocket))
}
fn home() -> PathBuf {
    crate::adapters::tool_home(NAME)
}

/// The question of one field of a form codex-acp asks: in its title. Its description is a short heading, and the
/// form's message says how the turn goes on while he answers, even for a single question.
fn form_question(schema: &serde_json::Value) -> Option<String> {
    schema["title"].as_str().map(str::trim).filter(|t| !t.is_empty()).map(str::to_string)
}

/// What Codex can do: report through hooks, give its agent words to read as a session starts (its SessionStart
/// hook's `additionalContext`) and put its permission prompts to him, be watched through its own
/// server, list its open threads and take his words into them.
pub(crate) mod usage;

pub(crate) static ADAPTER: crate::adapters::Harness = crate::adapters::Harness {
    usage: Some(usage::read),
    usage_in_dir: Some(|dir| usage::query_in(Some(dir))),
    passive_usage: Some(usage::read_passive),
    hooks: Some(&crate::adapters::Hooked { file: hooks_file, events, trusted: true, quiet: None, permission: Some(&crate::adapters::Permission { ask: permission, questions: None, settled: None, runs_for: PERMISSION_HOOK_RUNS }), mcp_claim: None }),
    history: Some(&history::HISTORY),
    watch: Some(watch),
    sessions: Some(&crate::adapters::Sessions { open: |_| open().map(crate::adapters::Listing::whole), worked: || worked_in(&home()) }),
    reach: Some(&crate::adapters::Reach { deliver, put_away: Some(put_away), after_held_end: None, release_session: |_| Some(release_session) }),
    glance: Some(glance),
    record: Some(&CODEX_RECORD),
    ran: Some(ran),
    access: Some(&access::ACCESS),
    commands: Some(commands::commands),
    acp: Some(&crate::adapters::Acp { prepare: Some(held_hooks::prepare), login_at_start: true, failure_in_text: Some(failure_in_text), recover: Some(held_update), leave: None, record: None, form_question: Some(form_question) }),
    mcp: Some(|| Some(home()).filter(|h| h.is_dir())),
    scrub_text: Some(scrub_diagnostic_warning),
    advice: None,
    row: <Row as airband_core::catalog::Key>::NAMES,
    ..crate::adapters::Harness::named(NAME)
};

/// Its hooks file, only when Codex is on this computer. Codex runs a hook only once he has trusted it, and asks
/// again whenever the file changes.
fn hooks_file() -> Option<crate::adapters::hooks::File> {
    home().is_dir().then(|| crate::adapters::hooks::File { name: NAME, path: home().join(crate::adapters::row_says(NAME, crate::adapters::tools::codex::Row::HooksFile)), events: crate::adapters::hooks::wanted(HOOKS), shape: crate::adapters::hooks::Shape::Common, shell: crate::adapters::hooks::Shell::Own })
}

#[cfg(test)]
mod tests {

    #[test]
    fn a_limit_as_an_answer_or_error_is_an_account_failure() {
        use airband_core::agent::TurnEnded;
        use airband_core::failure::{Failure, Resets};
        let read = |event| crate::adapters::held_failure(NAME, &event);
        let said = |text: &str| Event::Said { text: text.into(), kind: None, turn: None };
        let words = "You’ve hit your usage limit. Visit https://chatgpt.com/settings/usage to purchase more credits or try again at Dec 23rd, 2026 4:23 PM.";
        let expected = Event::Stopped { why: Some(words.into()), ended: Some(TurnEnded::Failed), failure: Some(Failure::UsageLimit), resets: Some(Resets::Said("at Dec 23rd, 2026 4:23 PM".into())) };
        assert_eq!(read(said(words)), Some(expected.clone()));
        assert_eq!(read(Event::Stopped { why: Some(words.into()), ended: Some(TurnEnded::Failed), failure: None, resets: None }), Some(expected));
        assert_eq!(failure_in_text("You've hit your usage limit. Try again in 3 hours."), Some(Failure::UsageLimit));
        assert!(read(said(&format!("The error was: {words}"))).is_none());

        // Codex's inline local-SQLite diagnostic-log warning is stripped without losing real replies or limit failures.
        let warn = "Warning: Codex couldn't save diagnostic logs to its local database. Use /feedback with logs included before closing Codex, or run `codex doctor` for diagnostics.";
        let warn_plain = "Warning: Codex couldn't save diagnostic logs to its local database. Use /feedback with logs included before closing Codex, or run codex doctor for diagnostics.";
        let mut only_activity = Event::Activity { commentary: true, text: warn_plain.into() };
        assert!(!crate::adapters::scrub_event(NAME, &mut only_activity));
        let mut clipped_activity = Event::Activity { commentary: false, text: "Warning: Codex couldn't save diagnostic logs to its local database. Use /feedba…".into() };
        assert!(!crate::adapters::scrub_event(NAME, &mut clipped_activity));
        let mut glued = Event::Activity { commentary: true, text: format!("Checking the live build.{warn}") };
        assert!(crate::adapters::scrub_event(NAME, &mut glued));
        assert_eq!(glued, Event::Activity { commentary: true, text: "Checking the live build.".into() });
        let mut only_said = said(warn);
        assert!(crate::adapters::scrub_event(NAME, &mut only_said));
        assert_eq!(only_said, Event::Stopped { why: None, ended: None, failure: None, resets: None });
        let mut warn_plus_limit = said(&format!("{warn}\n\n{words}"));
        assert!(crate::adapters::scrub_event(NAME, &mut warn_plus_limit));
        assert_eq!(read(warn_plus_limit), Some(Event::Stopped { why: Some(words.into()), ended: Some(TurnEnded::Failed), failure: Some(Failure::UsageLimit), resets: Some(Resets::Said("at Dec 23rd, 2026 4:23 PM".into())) }));
        assert!(read(said("You've hit your usage limit. This is an example.")).is_none());
        assert!(read(said("Too many requests. Try again in 3 minutes.")).is_none());
        assert!(crate::adapters::held_failure("test", &said(words)).is_none());
    }

    /// codex-acp's forms ask each question in the field's title; its description is a short heading.
    #[test]
    fn older_holders_only_recover_completed_public_updates_in_this_turn_and_thread() {
        use serde_json::json;
        let file = std::env::temp_dir().join(format!("airband-words-{}.jsonl", crate::config::random_hex(8)));
        let header = json!({"type":"session_meta","payload":{"id":"s"}});
        let row = |phase: &str, text: &str| json!({"type":"response_item","payload":{"type":"message","role":"assistant","status":"completed","phase":phase,"content":[{"type":"output_text","text":text}]}});
        let note = row("commentary", "The button hides.\nAll sizes passed.");
        let done = row("final_answer", "Published.");
        let mut blocked = row("commentary", "Withheld");
        blocked["payload"]["moderation"] = json!({"blocked":true});
        let lines = format!("{header}\n{note}\n{done}\n{blocked}\n");
        std::fs::write(&file, &lines).unwrap();
        let whole = "The button hides. All sizes passed.";
        assert_eq!(update_at(&file, "s", whole, None).as_deref(), Some("The button hides.\nAll sizes passed."));
        assert_eq!(update_at(&file, "s", "All sizes passed.", Some("The button hides.")).as_deref(), Some("The button hides.\nAll sizes passed."));
        assert_eq!(update_at(&file, "s", "All sizes passed.", None), None);
        assert_eq!(update_at(&file, "other", whole, None), None);
        for label in ["View Image", "Published.", "Withheld"] {
            assert_eq!(update_at(&file, "s", label, None), None);
        }
        std::fs::write(&file, format!("{lines}{}\n", json!({"type":"turn_context"}))).unwrap();
        assert_eq!(update_at(&file, "s", whole, None), None);
        std::fs::remove_file(&file).unwrap();
        assert!(rollout_day("../other").is_none());
        assert!(rollout_day("01900000-0000-7000-8000-000000000000").is_some());
    }

    #[test]
    fn its_forms_ask_in_the_title() {
        let field = serde_json::json!({ "type": "string", "title": " Should the release wait for CarPlay? ", "description": "Release", "_meta": { "codex": { "isOther": false } } });
        assert_eq!(form_question(&field).as_deref(), Some("Should the release wait for CarPlay?"));
        assert_eq!(form_question(&serde_json::json!({ "type": "string", "description": "Release" })), None);
    }
    use super::*;

    /// What a Codex session runs with is read from its record's newest turn, as Codex 0.171 writes it (each
    /// fixture is a real `turn_context` from a session run in a throwaway home with each approval and sandbox,
    /// its folder renamed): each approval and sandbox that is one of the held program's modes exactly is that
    /// mode, and one that is not (`never` with a workspace sandbox) is none of them, never the nearest.
    #[test]
    fn what_a_codex_session_runs_with_is_its_newest_turns_settings_and_its_approval_and_sandbox_as_one_mode_exactly() {
        use crate::adapters::{Ran, Said};
        let fixture = |name: &str| std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/adapters/tools/codex/fixtures/rollouts").join(format!("{name}.jsonl"))).unwrap();
        for mode in ["read-only", "workspace-write", "agent"] {
            assert_eq!(ran_in(&fixture(mode)), Ran { model: Said::Is("gpt-test".into()), effort: Said::Unset, mode: Said::Is(mode.into()) }, "{mode}");
        }
        assert_eq!(ran_in(&fixture("agent-full-access")), Ran { model: Said::Is("gpt-test".into()), effort: Said::Is("high".into()), mode: Said::Is("agent-full-access".into()) });
        assert_eq!(ran_in(&fixture("unlisted")).mode, Said::Unlisted);
        // the newest turn is the one read
        assert_eq!(ran_in(&format!("{}{}", fixture("read-only"), fixture("agent-full-access"))).mode, Said::Is("agent-full-access".into()));
        // a sandbox wider than the mode's (a folder added to it) is not that mode
        let wider = fixture("workspace-write").replace("\"network_access\": false", "\"network_access\": true");
        assert_eq!(ran_in(&wider).mode, Said::Unlisted);
        // a record with no turn yet says nothing
        assert_eq!(ran_in(""), Ran::default());
        // and where the record is comes with each hook
        let hook = serde_json::json!({ "session_id": "t1", "cwd": "/x/shop", "model": "gpt-test", "transcript_path": "/x/rollout.jsonl", "hook_event_name": "Stop" });
        assert_eq!(agent_of(&hook).unwrap().meta[RECORD], "/x/rollout.jsonl");
    }

    #[test]
    fn a_thread_that_began_and_ended_between_two_looks_has_what_it_came_to_said() {
        let over = Some(("t1".to_string(), true));
        assert_eq!(first_seen(true, &over), FirstSeen::Nothing, "said before the tower started");
        assert_eq!(first_seen(false, &over), FirstSeen::Over);
        assert_eq!(first_seen(false, &Some(("t1".to_string(), false))), FirstSeen::Working);
        assert_eq!(first_seen(false, &None), FirstSeen::Nothing);
    }

    #[test]
    fn a_dropped_connection_to_codex_is_not_a_request_settled_there() {
        use tungstenite::Message;
        let id = Value::from(7);
        let mut said = vec![Ok(Message::text(r#"{"method":"serverRequest/resolved","params":{"requestId":7}}"#))].into_iter();
        assert_eq!(heard_since(|| said.next().unwrap(), &id), Still::Settled);
        let mut other = vec![Ok(Message::text(r#"{"method":"serverRequest/resolved","params":{"requestId":8}}"#)), Err(tungstenite::Error::Io(std::io::ErrorKind::WouldBlock.into()))].into_iter();
        assert_eq!(heard_since(|| other.next().unwrap(), &id), Still::Waiting, "another request's settling");
        let mut closed = vec![Err(tungstenite::Error::ConnectionClosed)].into_iter();
        assert_eq!(heard_since(|| closed.next().unwrap(), &id), Still::Lost);
        let mut reset = vec![Err(tungstenite::Error::Io(std::io::ErrorKind::ConnectionReset.into()))].into_iter();
        assert_eq!(heard_since(|| reset.next().unwrap(), &id), Still::Lost);
    }

    #[test]
    fn what_he_is_told_when_the_tool_will_not_take_his_words_never_holds_what_it_wrote() {
        let said = didnt_take("the tool", "prog");
        assert!(said.contains("stopped with an error") && said.contains("terminal"));
    }
    use serde_json::json;

    #[test]
    fn a_codex_session_checks_in_speaks_and_is_reached_as_his_own_turn() {
        let hook = json!({ "session_id": "t1", "cwd": "/x/shop", "hook_event_name": "Stop", "model": "gpt-6-luna", "last_assistant_message": " Done. " });
        let e = events(&hook).remove(0);
        assert_eq!((e.agent.id.as_str(), e.agent.harness.as_str()), ("t1", "codex"));
        assert_eq!(e.event, Event::Said { text: "Done.".into(), kind: None, turn: None });
        assert_eq!(glance(&e.agent).model.as_deref(), Some("gpt-6-luna"));
        // his words go to Codex's own queue for that session, whole, as one argument
        match e.agent.deliver {
            Some(Deliver::Harness { name, session }) => assert_eq!((name.as_str(), session.as_str()), ("codex", "t1")),
            other => panic!("{other:?}"),
        }
        assert_eq!(events(&json!({ "session_id": "t1", "hook_event_name": "SessionEnd" }))[0].event, Event::Signoff);
    }

    #[test]
    fn a_thread_codex_has_open_is_a_session_he_can_reach_and_a_subagents_is_not() {
        // as Codex 0.171 describes one
        let thread = json!({ "id": "01a1", "parentThreadId": null, "ephemeral": false, "model": "gpt-6.2-sol", "status": { "type": "idle" }, "cwd": "/x/shop", "name": "Say hello", "source": "vscode" });
        let found = open_of(&thread).unwrap().agent;
        assert_eq!((found.id.as_str(), found.harness.as_str(), found.cwd.as_deref()), ("01a1", "codex", Some("/x/shop")));
        assert_eq!(found.deliver, Some(Deliver::Harness { name: "codex".into(), session: "01a1".into() }));
        // the name is one Codex made up, not one he gave
        assert_eq!(found.title, None);
        assert_eq!(glance(&found).model.as_deref(), Some("gpt-6.2-sol"));
        let mut child = thread.clone();
        child["parentThreadId"] = json!("01a0");
        assert!(open_of(&child).is_none());
        let mut once = thread.clone();
        once["ephemeral"] = json!(true);
        assert!(open_of(&once).is_none());
    }

    #[test]
    fn a_turn_as_codexs_server_gives_it_is_working_said_or_stopped_and_carries_its_id() {
        let turn = |status: &str, items: Value| json!({ "id": "turn-7", "status": status, "items": items, "error": null });
        assert_eq!(turn_event(&turn("inProgress", json!([]))), Some(Event::Working));
        // what it said is the last thing it wrote, not what it wrote on the way or the commands it ran
        let items = json!([{ "type": "agentMessage", "text": "Looking." }, { "type": "commandExecution", "command": "ls" }, { "type": "agentMessage", "text": " Two boxes. " }, { "type": "reasoning", "summary": [] }]);
        assert_eq!(turn_event(&turn("completed", items)), Some(Event::Said { text: "Two boxes.".into(), kind: None, turn: Some("turn-7".into()) }));
        // its hook says the same turn by the same id
        let hooked = events(&json!({ "session_id": "t1", "hook_event_name": "Stop", "turn_id": "turn-7", "last_assistant_message": "Two boxes." })).remove(0).event;
        assert_eq!(hooked, Event::Said { text: "Two boxes.".into(), kind: None, turn: Some("turn-7".into()) });
        assert_eq!(turn_event(&turn("completed", json!([]))), Some(Event::Stopped { why: None, ended: None, failure: None, resets: None }));
        assert_eq!(turn_event(&turn("interrupted", json!([]))), Some(Event::Stopped { why: None, ended: Some(airband_core::agent::TurnEnded::Interrupted), failure: None, resets: None }));
        let mut failed = turn("failed", json!([]));
        failed["error"] = json!({ "message": "The model could not be reached." });
        assert_eq!(turn_event(&failed), Some(Event::Stopped { why: Some("The model could not be reached.".into()), ended: Some(airband_core::agent::TurnEnded::Failed), failure: None, resets: None }));
        // its usage limit, by the code Codex gives it: the account's, in Codex's own words for when it comes back
        failed["error"] = json!({ "message": "You've hit your usage limit. Try again at 3:05 PM.", "codexErrorInfo": "usageLimitExceeded" });
        assert_eq!(turn_event(&failed), Some(Event::Stopped { why: Some("You've hit your usage limit. Try again at 3:05 PM.".into()), ended: Some(airband_core::agent::TurnEnded::Failed), failure: Some(airband_core::failure::Failure::UsageLimit), resets: Some(airband_core::failure::Resets::Said("at 3:05 PM".into())) }));
        failed["error"] = json!({ "message": "unauthorized", "codexErrorInfo": "unauthorized" });
        assert!(matches!(turn_event(&failed), Some(Event::Stopped { failure: Some(airband_core::failure::Failure::SignIn), .. })));
        failed["error"] = json!({ "message": "502", "codexErrorInfo": { "httpConnectionFailed": { "httpStatusCode": 502 } } });
        assert!(matches!(turn_event(&failed), Some(Event::Stopped { failure: None, .. })), "a code its row does not name");
        assert_eq!(turn_event(&turn("something new", json!([]))), None);
    }

    #[test]
    fn the_newest_sessions_are_the_ones_written_last_never_the_ones_whose_paths_sort_last() {
        let dir = std::env::temp_dir().join(format!("airband-codex-{}", crate::config::random_hex(6)));
        let meta = |cwd: &str| format!("{}\n", json!({ "type": "session_meta", "payload": { "id": "t", "cwd": cwd } }));
        let day = dir.join("sessions").join("2026").join("11").join("21");
        std::fs::create_dir_all(&day).unwrap();
        for i in 0..300 {
            std::fs::write(day.join(format!("rollout-{i}.jsonl")), meta("/x/new")).unwrap();
        }
        // its path sorts after every other, but it was written long ago
        let late = dir.join("sessions").join("2026").join("12").join("31");
        std::fs::create_dir_all(&late).unwrap();
        std::fs::write(late.join("rollout-z.jsonl"), meta("/x/old")).unwrap();
        let old = std::time::SystemTime::now() - std::time::Duration::from_secs(90 * 24 * 3600);
        std::fs::File::options().write(true).open(late.join("rollout-z.jsonl")).unwrap().set_modified(old).unwrap();
        let worked: Vec<String> = worked_in(&dir).into_iter().map(|w| w.folder).collect();
        assert_eq!(worked, ["/x/new"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn where_codex_has_worked_is_read_from_the_first_line_of_each_session() {
        let dir = std::env::temp_dir().join(format!("airband-codex-{}", crate::config::random_hex(6)));
        let day = dir.join("sessions").join("2026").join("11").join("21");
        std::fs::create_dir_all(&day).unwrap();
        let meta = |cwd: &str| format!("{}\n{}\n", json!({ "type": "session_meta", "payload": { "id": "t", "cwd": cwd } }), json!({ "type": "event", "payload": { "cwd": "/not/this" } }));
        std::fs::write(day.join("rollout-a.jsonl"), meta("/x/shop")).unwrap();
        std::fs::write(day.join("rollout-b.jsonl"), meta("/x/shop")).unwrap();
        std::fs::write(day.join("rollout-c.jsonl"), meta("/x/garden")).unwrap();
        // one just opened has nothing in it yet, and a file whose first line is not a session's is not one,
        // whatever its name
        std::fs::write(day.join("rollout-d.jsonl"), "").unwrap();
        std::fs::write(day.join("rollout-e.jsonl"), format!("{}\n", json!({ "type": "event", "payload": { "cwd": "/x/notes" } }))).unwrap();
        let mut worked: Vec<String> = worked_in(&dir).into_iter().inspect(|w| assert!(w.at > 0)).map(|w| w.folder).collect();
        worked.sort();
        assert_eq!(worked, ["/x/garden", "/x/shop"]);
        assert!(worked_in(&dir.join("nowhere")).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_codex_permission_request_is_put_to_him_whole() {
        let ask = permission(&json!({ "session_id": "t1", "cwd": "/x", "hook_event_name": "PermissionRequest", "tool_name": "Bash", "tool_input": { "command": "npm run deploy" } })).unwrap();
        assert_eq!(ask.what, "run `npm run deploy`");
        assert!(crate::adapters::hooks::decision(true, "", ask.question.is_some(), None).contains("\"behavior\":\"allow\""));
        assert!(crate::adapters::hooks::decision(false, "not now", ask.question.is_some(), None).contains("not now"));
        assert!(permission(&json!({ "session_id": "t1", "hook_event_name": "Stop" })).is_none());
    }

    /// Its agent's questions, as Codex's server sends them (`item/tool/requestUserInput`,
    /// app-server-protocol/src/protocol/v2/item.rs).
    fn user_input() -> Value {
        json!({ "jsonrpc": "2.0", "id": 7, "method": "item/tool/requestUserInput", "params": { "threadId": "01a1", "turnId": "t1", "itemId": "call_9", "isBlocking": true, "questions": [
            { "id": "db", "header": "Database", "question": "Which database?", "isOther": true, "isSecret": false, "options": [{ "label": "Postgres", "description": "Ã¢â‚¬Â¦" }, { "label": "SQLite", "description": "Ã¢â‚¬Â¦" }] },
            { "id": "when", "header": "Timing", "question": "Migrate now?", "isOther": true, "isSecret": false, "options": [{ "label": "Yes", "description": "" }, { "label": "Later", "description": "" }] }
        ] } })
    }

    #[test]
    fn a_question_passes_on_whether_the_turn_stops_to_wait_for_it() {
        use airband_core::agent::QuestionBehavior;
        let mut request = user_input();
        let questions = questions_of(&request);
        let behavior = |r: &Value| question_request(crate::adapters::agent_with("a", "codex"), r, &questions).unwrap().question_behavior;
        assert_eq!(behavior(&request), Some(QuestionBehavior::Blocking));
        request["params"]["isBlocking"] = json!(false);
        assert_eq!(behavior(&request), Some(QuestionBehavior::Nonblocking));
        request["params"].as_object_mut().unwrap().remove("isBlocking");
        assert_eq!(behavior(&request), None);
    }

    #[test]
    fn its_agents_questions_are_each_put_to_him_and_his_answers_go_back_by_question() {
        assert_eq!(waits_on(&json!({ "status": { "type": "active", "activeFlags": ["waitingOnUserInput"] } })), Waits { leave: false, questions: true });
        assert_eq!(questions_of(&user_input()), [
            airband_core::agent::Asked { text: "Which database?".into(), choices: vec!["Postgres".into(), "SQLite".into()], multiple: false },
            airband_core::agent::Asked { text: "Migrate now?".into(), choices: vec!["Yes".into(), "Later".into()], multiple: false },
        ]);
        // an answer it offered goes back as its label; his own words as Codex's screen gives them, a note
        assert_eq!(answers_reply(&user_input(), &["Postgres".into(), "after lunch".into()]), json!({ "answers": { "db": { "answers": ["Postgres"] }, "when": { "answers": ["user_note: after lunch"] } } }));
        // a secret is never asked on the phone: all of them stay at the keyboard
        let mut secret = user_input();
        secret["params"]["questions"][1]["isSecret"] = json!(true);
        assert!(questions_of(&secret).is_empty());
    }

    #[test]
    fn a_request_to_run_a_command_from_codexs_server_is_put_to_him_whole_and_no_other_kind_is() {
        let agent = open_of(&json!({ "id": "01a1", "parentThreadId": null, "ephemeral": false, "status": { "type": "active", "activeFlags": ["waitingOnApproval"] }, "cwd": "/x/shop" })).unwrap().agent;
        assert_eq!(waits_on(&json!({ "status": { "type": "active", "activeFlags": ["waitingOnApproval"] } })), Waits { leave: true, questions: false });
        assert!(!waits_on(&json!({ "status": { "type": "active", "activeFlags": [] } })).any() && !waits_on(&json!({ "status": { "type": "idle" } })).any());
        // as Codex 0.171 sends one
        let request = json!({ "method": "item/commandExecution/requestApproval", "id": 0, "params": { "kind": "command", "threadId": "01a1", "turnId": "t1", "itemId": "call_1", "reason": "It needs to write a file.", "command": "/bin/zsh -lc 'touch made.txt'", "cwd": "/x/shop" } });
        let ask = leave_of(agent.clone(), &request).unwrap();
        assert_eq!(ask.what, "run `/bin/zsh -lc 'touch made.txt'`");
        assert!(ask.detail.contains("/x/shop") && ask.detail.contains("It needs to write a file."));
        assert_eq!(ask.always, None, "a request that does not offer it for the session");
        // one that offers its answer for the rest of the session offers him that
        let mut offers = request.clone();
        offers["params"]["availableDecisions"] = json!(["accept", "acceptForSession", "decline", "cancel"]);
        assert_eq!(leave_of(agent.clone(), &offers).unwrap().always.as_deref(), Some("this command for the rest of this session"));
        // a change to files comes as a reference to it, not as what will change: that one stays at the keyboard
        assert!(leave_of(agent.clone(), &json!({ "method": "item/fileChange/requestApproval", "id": 1, "params": { "threadId": "01a1", "itemId": "call_2" } })).is_none());
        // and a command with nothing in it is not asked
        assert!(leave_of(agent, &json!({ "method": "item/commandExecution/requestApproval", "id": 2, "params": { "threadId": "01a1", "command": " " } })).is_none());
    }

    #[test]
    fn an_open_codex_sleep_or_wait_reports_calling_and_status_until_done_or_overdue() {
        let start = airband_core::clock::parse_rfc3339("2026-12-30T00:00:00Z").unwrap();
        let sleep_call = json!({
            "timestamp": "2026-12-30T00:00:00Z",
            "type": "response_item",
            "payload": {
                "type": "function_call",
                "namespace": "clock",
                "name": "sleep",
                "call_id": "call_sleep_1",
                "arguments": "{\"duration_ms\":31600000}"
            }
        });
        let sleep_tail = format!("{sleep_call}\n");
        let (written, calling, doing) = rollout_state(&sleep_tail, Some(start + 1_000), start + 60_000);
        assert_eq!(written, Some(start));
        assert!(calling);
        assert_eq!(doing.as_deref(), Some("Sleeping (8.8h left)"));

        // Overdue past sleep deadline + grace period: no longer counted as an active sleep so stuck alarms can fire.
        let (_, calling_late, doing_late) = rollout_state(&sleep_tail, Some(start + 1_000), start + 31_600_000 + SLEEP_OVERDUE_MS + 1);
        assert!(!calling_late);
        assert_eq!(doing_late, None);

        // Once the output arrives, the call is closed.
        let done = json!({
            "timestamp": "2026-12-30T08:46:40Z",
            "type": "response_item",
            "payload": { "type": "function_call_output", "call_id": "call_sleep_1", "output": "ok" }
        });
        let (_, calling_done, doing_done) = rollout_state(&format!("{sleep_call}\n{done}\n"), None, start + 32_000_000);
        assert!(!calling_done);
        assert_eq!(doing_done, None);

        // Long background wait in exec / write_stdin
        let wait_call = json!({
            "timestamp": "2026-12-30T00:00:00Z",
            "type": "response_item",
            "payload": {
                "type": "custom_tool_call",
                "name": "exec",
                "call_id": "call_wait_1",
                "input": "// @exec: {\"yield_time_ms\": 43000000}\nfor(let i=0;i<142;i++){await tools.write_stdin({session_id:1});}"
            }
        });
        let (_, wait_calling, wait_doing) = rollout_state(&format!("{wait_call}\n"), None, start + 3_600_000);
        assert!(wait_calling);
        assert_eq!(wait_doing.as_deref(), Some("Waiting on background job"));

        // Turn completion clears any open calls
        let ended = json!({ "timestamp": "2026-12-30T01:00:00Z", "type": "event_msg", "payload": { "type": "task_complete" } });
        let (_, ended_calling, ended_doing) = rollout_state(&format!("{wait_call}\n{ended}\n"), None, start + 3_600_000);
        assert!(!ended_calling);
        assert_eq!(ended_doing, None);
    }
}

#[cfg(test)]
mod golden;
#[cfg(test)]
mod row;
