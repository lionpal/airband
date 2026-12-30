//! Reading a session's transcript: what it is doing, what it touched, what he typed, the name he gave it, the pull
//! requests it made. Each reader reads only what was written since it last looked, or the end of the file.
use super::*;
use crate::adapters::lines::{whole_lines, From};
use serde::Serialize;

/// The name last given to `/remote-control` in this session, read from the whole transcript once and then
/// from what has been written since.
pub(super) fn remote_control_name(transcript: &str, session: &str) -> Option<String> {
    let kept = new_lines(transcript, session, "json", FirstLook::FromStart, |line, kept| {
        if let Some(found) = remote_control_line(line) {
            kept.name = Some(found);
        }
    })?;
    kept.name
}

/// A line of the transcript longer than this, in bytes, is not Claude Code's record of a pull request: such a
/// record is a short line, and the long ones (a request, a tool's output) are not read at all.
const RECORD_LONGEST: usize = 4096;
/// The longest name given to `/remote-control` that is taken, in characters as he typed them.
const NAME_LONGEST: usize = 60;
/// How much of the end of a transcript a glance reads, in bytes: quick however long the session.
const GLANCE_READ: u64 = 96 * 1024;
/// How much of a transcript is gone through the first time what he typed is read, from its end, in bytes: a
/// line with a pasted picture in it runs to hundreds of kilobytes.
const TOLD_FIRST_READ: u64 = 24 * 1024 * 1024;
/// How many of the pictures he pasted in with one thing he typed are taken.
const PICTURES_TOLD: usize = 4;
/// How much of the end of a transcript is read, in bytes, for what a session has lately touched and where its
/// turn stands.
const LATELY_READ: u64 = 256 * 1024;
/// How much of the end of a transcript is read, in bytes, for what it runs with and its steps, which reach
/// further back.
const LONGER_READ: u64 = 1024 * 1024;
/// How many things a session touched are given, and how long each may be in characters.
const TOUCHED_MOST: usize = 14;
const TOUCHED_LONGEST: usize = 160;
/// How many of its latest steps are given, and how long each may be in characters.
const STEPS_MOST: usize = 80;
const STEP_LONGEST: usize = 64;

/// The kind of link (`catalog/links`) a pull request is.
pub(super) const PULL_KIND: &str = "pull-request";

/// The pull requests this session has opened since the last look. Claude Code writes one line into the
/// session's transcript for each (`pr-link`: its address, its number and the repository), which is what its
/// own screen shows them from. Each is reported once. On the first look at a session nothing is reported: what
/// its transcript already holds was made before anyone was watching.
pub(super) fn pull_requests(hook: &Value) -> Vec<Event> {
    let (Some(transcript), Some(session)) = (hook["transcript_path"].as_str(), hook["session_id"].as_str()) else { return Vec::new() };
    let mut found: Vec<Event> = Vec::new();
    new_lines(transcript, session, "made.json", FirstLook::FromEnd, |line, _| {
        if let Some(made) = pull_request_line(line).filter(|made| !found.contains(made)) {
            found.push(made);
        }
    });
    found
}

/// Where a first look at a session's transcript starts.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum FirstLook {
    /// From its start: everything in it counts.
    FromStart,
    /// From where it ends now: only what is written from now on counts. A session that has written nothing
    /// yet has no transcript, and everything it comes to hold is then new.
    FromEnd,
}

/// What a reader of a session's transcript keeps (`<session>.<note>` beside the tower's files), in the kept
/// envelope (`airband.kept.claude-code.reader-note`). A note from before versions has this shape.
#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
pub(super) struct Note {
    /// How far into the transcript has been read, in bytes. Nothing before the first look.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) at: Option<u64>,
    /// The name last given to `/remote-control`, for the reader that looks for it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) name: Option<String>,
}
impl airband_core::schema::Versioned for Note {
    const SPEAKS: airband_core::schema::Speaks = airband_core::schema::Speaks { name: "airband.kept.claude-code.reader-note", oldest: 0, newest: 1 };
}
impl airband_io::kept::Keepable for Note {}

/// Hand each whole line written to a session's transcript since the last look to `each`, with the note kept
/// for this reader (`<session>.<note>` beside the tower's files) to keep what it finds in. A transcript can run
/// to tens of megabytes, so the place reached is kept in the note too and only what follows it is read. A
/// transcript that shrank was replaced, and is read again from its start. Returns the note as it now stands.
pub(super) fn new_lines(transcript: &str, session: &str, note: &str, first: FirstLook, mut each: impl FnMut(&[u8], &mut Note)) -> Option<Note> {
    // the session id names a file of ours: nothing in it may leave the folder
    if !super::file_safe(session) {
        return None;
    }
    let path = crate::config::dir().join(HARNESS).join(format!("{session}.{note}"));
    // a note that cannot be read is set aside and started again; one that cannot even be moved, or one a newer
    // build kept, is left as it is, and this transcript is not read until it can be: where the reading had got
    // to is not known
    let (mut kept, keeper, loaded) = airband_io::kept::Keeper::open::<Note>(Some(path));
    if let Some(trouble) = loaded.trouble() {
        eprintln!("airband: {trouble}");
    }
    if matches!(loaded, airband_io::kept::Loaded::LeftInPlace { .. } | airband_io::kept::Loaded::Newer { .. }) {
        return None;
    }
    let keep = |kept: &Note| {
        if let Some(why) = keeper.save(kept).news() {
            eprintln!("airband: {why}");
        }
    };
    let Ok(meta) = airband_io::files::metadata(std::path::Path::new(transcript)) else {
        if first == FirstLook::FromEnd && !std::path::Path::new(transcript).exists() && kept.at.is_none() {
            kept.at = Some(0);
            keep(&kept);
        }
        return Some(kept);
    };
    let len = meta.len();
    let at = match kept.at {
        Some(at) if at <= len => at,
        Some(_) => 0,
        None if first == FirstLook::FromEnd => len,
        None => 0,
    };
    let reached = whole_lines(std::path::Path::new(transcript), at, u64::MAX, From::LineStart, |line| each(line, &mut kept)).unwrap_or(at);
    if kept.at != Some(reached) || reached > at {
        kept.at = Some(reached);
        keep(&kept);
    }
    Some(kept)
}

/// The pull request one transcript line records, when the line is Claude Code's own record of one. Such a
/// record is a short line; the long ones (a request, a tool's output) are not read at all.
pub(super) fn pull_request_line(line: &[u8]) -> Option<Event> {
    if line.len() > RECORD_LONGEST {
        return None;
    }
    let entry: Value = serde_json::from_slice(line).ok()?;
    if entry["type"].as_str() != Some("pr-link") {
        return None;
    }
    let address = entry["prUrl"].as_str().filter(|a| airband_core::links::secure(a))?;
    let title = entry["prRepository"].as_str().zip(entry["prNumber"].as_u64()).map(|(repository, number)| format!("{repository} #{number}"));
    Some(Event::Made { address: address.to_string(), title, kind: Some(PULL_KIND.to_string()) })
}

/// The name in one transcript line, if that line is Claude Code's own record of him running
/// `/remote-control <name>`: an entry of its own kind with the command and what he gave it as fields
/// (`commandRun`). Nothing is read out of a line's words, so one that only quotes such a command is not one.
pub(super) fn remote_control_line(line: &[u8]) -> Option<String> {
    // a quick look before parsing: transcripts run to tens of megabytes
    const MARK: &[u8] = b"\"commandRun\"";
    if !line.windows(MARK.len()).any(|w| w == MARK) {
        return None;
    }
    let entry: Value = serde_json::from_slice(line).ok()?;
    if entry["type"].as_str() != Some("system") || entry["subtype"].as_str() != Some("local_command") || entry["commandRun"]["command"].as_str() != Some("remote-control") {
        return None;
    }
    let args = entry["commandRun"]["args"].as_str()?.trim();
    // counted as characters, never as bytes
    (!args.is_empty() && args.chars().count() <= NAME_LONGEST).then(|| args.to_string())
}

/// A look at a session, from the end of its transcript: what it is doing right now, in its own words for its
/// latest step, and the model and effort its latest answer was made with. A command or a subagent comes with a
/// description Claude wrote for it ("Run the payments tests"); for the rest, a few plain words. Reads at most
/// the last 96 KB of the file, so it is quick however long the session.
pub(crate) fn glance(agent: &Agent) -> crate::adapters::Glance {
    let Some(tail) = tail_of(agent, GLANCE_READ) else { return crate::adapters::Glance::default() };
    let (model, effort) = engine_in(&tail).unzip();
    crate::adapters::Glance { doing: step_in(&tail), model, effort: effort.flatten() }
}

/// The end of a session's transcript: at most this many bytes of it.
pub(super) fn tail_of(agent: &Agent, most: u64) -> Option<String> {
    let path = std::path::Path::new(agent.meta.get("transcript")?.as_str()?);
    let size = airband_io::files::metadata(path).ok()?.len();
    let tail = airband_io::files::read_part(path, size.saturating_sub(most), most).ok()?;
    Some(String::from_utf8_lossy(&tail).into_owned())
}

/// What he has typed into a session since the byte `from` of its transcript, and the byte to read from next
/// time. The first time, at most the last 24 MB are gone through: a line with a pasted picture in it runs to
/// hundreds of kilobytes. The file is read a line at a time and only his own lines are kept, so this costs the
/// memory of one line however much there is to go through. Whole lines only: one still being written is left
/// for the next call.
pub(crate) fn told(agent: &Agent, from: u64) -> (Vec<crate::adapters::Told>, u64) {
    let read = || {
        let path = std::path::Path::new(agent.meta.get("transcript")?.as_str()?);
        let size = airband_io::files::metadata(path).ok()?.len();
        // the transcript was replaced by a shorter one: start over; what was already taken is known by its id
        let from = if from > size { 0 } else { from };
        let fresh = from == 0 && size > TOLD_FIRST_READ;
        let start = if fresh { size - TOLD_FIRST_READ } else { from };
        let mut told = Vec::new();
        // started in the middle of the file: what is left of the line it landed in is not a line
        let at = whole_lines(path, start, u64::MAX, if fresh { From::Anywhere } else { From::LineStart }, |line| {
            let wanted = |mark: &[u8]| line.windows(mark.len()).any(|w| w == mark);
            if wanted(b"\"human\"") || wanted(b"\"peer\"") || wanted(b"\"sdk\"") {
                told.extend(told_in(&String::from_utf8_lossy(line)));
            }
        })?;
        Some((told, at))
    };
    read().unwrap_or((Vec::new(), from))
}

/// His own prompts in a piece of a transcript, oldest first: one that started a turn, and one he sent while the
/// session was working. Claude Code marks who each prompt came from; only "human" is him at the keyboard.
pub(super) fn told_in(piece: &str) -> Vec<crate::adapters::Told> {
    let words = |content: &Value| -> Option<String> {
        let text = match content {
            Value::String(s) => s.clone(),
            Value::Array(parts) => parts.iter().filter(|p| p["type"] == "text").filter_map(|p| p["text"].as_str()).collect::<Vec<_>>().join("\n"),
            _ => return None,
        };
        let text = text.trim().to_string();
        // whose words they are is settled below, by who Claude Code says the prompt came from: a command of
        // its own and that command's output carry no such mark
        (!text.is_empty()).then_some(text)
    };
    piece
        .lines()
        .filter(|l| l.contains("\"human\"") || l.contains("\"peer\"") || l.contains("\"sdk\""))
        .filter_map(|line| {
            let entry: Value = serde_json::from_str(line).ok()?;
            // a message from outside that named an id of its own (one the tower sent asking to hear back) is
            // recorded under that id, where it came from, and written as the tool's own note (`isMeta`): it is
            // known by that id
            let sent_as = [&entry["origin"], &entry["attachment"]["origin"]].into_iter().find(|o| o["kind"] == "peer").and_then(|o| o["msg_id"].as_str()).map(String::from);
            if entry["isSidechain"] == true || (entry["isMeta"] == true && sent_as.is_none()) {
                return None;
            }
            // pictures he pasted in with it
            let images: Vec<Vec<u8>> = entry["message"]["content"]
                .as_array()
                .map(|parts| {
                    parts.iter().filter(|p| p["type"] == "image" && p["source"]["type"] == "base64").filter_map(|p| airband_core::encode::unbase64(p["source"]["data"].as_str()?)).take(PICTURES_TOLD).collect()
                })
                .unwrap_or_default();
            let (from, id, text) = match entry["type"].as_str()? {
                // a picture by itself is still something he gave it
                "user" => (&entry, entry["uuid"].as_str()?, words(&entry["message"]["content"]).or_else(|| (!images.is_empty()).then(String::new))?),
                "attachment" if entry["attachment"]["type"] == "queued_command" => (&entry["attachment"], entry["attachment"]["source_uuid"].as_str().or(entry["uuid"].as_str())?, words(&entry["attachment"]["prompt"])?),
                _ => return None,
            };
            // typed by him; or left for it from outside (a message the tower passed on arrives so), or given to
            // it as its input by whoever runs it (the tower, for one it holds): those it has now taken in
            let of = |kind: &str| from["origin"]["kind"] == kind || entry["origin"]["kind"] == kind;
            let his = of("human");
            if !his && !of("peer") && entry["promptSource"] != "sdk" {
                return None;
            }
            let at = from["timestamp"].as_str().or(entry["timestamp"].as_str()).and_then(airband_core::clock::parse_rfc3339)?;
            let id = if his { id.to_string() } else { sent_as.unwrap_or_else(|| id.to_string()) };
            Some(crate::adapters::Told { id, at, text, images: if his { images } else { Vec::new() }, his })
        })
        .collect()
}

/// The files a session has lately read or changed and the commands it has run, newest first, as its tool's row
/// says each of its tools names what it touches (`touches`).
pub(crate) fn touched(agent: &Agent) -> Vec<String> {
    tail_of(agent, LATELY_READ).map(|tail| touched_in(&tail)).unwrap_or_default()
}

/// Every tool call in a piece of a transcript, oldest first: when its line was written, the tool's name and
/// what it was given. A subagent's calls are passed over: they are its own, not the session's.
pub(super) fn tool_uses(tail: &str) -> Vec<(Option<u64>, String, Value)> {
    let mut calls = Vec::new();
    // a quick look before parsing: most lines hold no call
    for line in tail.lines().filter(|l| l.contains("\"tool_use\"")) {
        let Ok(mut entry) = serde_json::from_str::<Value>(line) else { continue };
        if entry["isSidechain"] == true {
            continue;
        }
        let at = entry["timestamp"].as_str().and_then(airband_core::clock::parse_rfc3339);
        let Some(parts) = entry["message"]["content"].as_array_mut() else { continue };
        for part in parts.iter_mut().filter(|c| c["type"] == "tool_use") {
            if let Some(name) = part["name"].as_str().map(String::from) {
                calls.push((at, name, part["input"].take()));
            }
        }
    }
    calls
}

pub(super) fn touched_in(tail: &str) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    for (_, name, input) in tool_uses(tail).iter().rev() {
        // what each of its tools touches is the row's to say: one it says nothing of touches nothing
        let what = crate::adapters::words::fill(&crate::adapters::words::tool_use(HARNESS, name)["touches"], input).map(|t| airband_core::prose::clip(t.trim(), TOUCHED_LONGEST));
        if let Some(what) = what.filter(|w| !w.is_empty() && !found.contains(w)) {
            found.push(what);
        }
        if found.len() >= TOUCHED_MOST {
            break;
        }
    }
    found
}

/// The model and effort of the latest answer in a piece of a transcript. A subagent's lines are passed over: it
/// may run on another model.
pub(super) fn engine_in(tail: &str) -> Option<(String, Option<String>)> {
    engine_ids_in(tail).and_then(|(id, effort)| Some((model_name(&id)?, effort)))
}

/// The model of the latest answer in a piece of a transcript by its id as written, and the effort the answer
/// was made at when its record says one. A subagent's lines, and lines the harness wrote itself, are passed
/// over.
pub(super) fn engine_ids_in(tail: &str) -> Option<(String, Option<String>)> {
    tail.lines().rev().filter(|l| l.contains("\"model\"") && l.contains("\"assistant\"")).find_map(|line| {
        let entry: Value = serde_json::from_str(line).ok()?;
        if entry["type"] != "assistant" || entry["isSidechain"] == true {
            return None;
        }
        let id = entry["message"]["model"].as_str().filter(|id| model_name(id).is_some())?;
        Some((id.to_string(), entry["effort"].as_str().map(str::trim).filter(|e| !e.is_empty()).map(str::to_string)))
    })
}

/// What a session runs on, from its transcript's latest answer: its model by id, and its effort, which a record
/// that says none was made with none set. Nothing said of either before its first answer.
pub(super) fn engine_written(agent: &Agent) -> (crate::adapters::Said, crate::adapters::Said) {
    use crate::adapters::Said;
    match tail_of(agent, LONGER_READ).and_then(|tail| engine_ids_in(&tail)) {
        None => (Said::Unsaid, Said::Unsaid),
        Some((model, effort)) => (Said::Is(model), effort.map_or(Said::Unset, Said::Is)),
    }
}

/// What a model is called, from its id: the name its row gives it (`model_names` in the tool's row), in the
/// copy of the catalogue in use, so a model new since this build is named once a later copy names it. An id
/// the row does not have is shown as it is written. Nothing for what the row lists as no model at all: the
/// value Claude Code writes on a line it made itself.
pub(super) fn model_name(id: &str) -> Option<String> {
    let catalog = airband_core::catalog::current();
    let row = catalog.tools.iter().find(|t| t.id == HARNESS)?;
    if row.not_models.iter().any(|n| n == id) {
        return None;
    }
    Some(row.model_names.get(id).map_or(id, String::as_str).to_string())
}

/// The latest step named in a piece of a transcript.
pub(super) fn step_in(tail: &str) -> Option<String> {
    tool_uses(tail).iter().rev().find_map(|(_, name, input)| step(name, input))
}

/// Where a session's latest turn stands, by the last records of its transcript that say: its last 256 KB.
pub(crate) fn turn(agent: &Agent) -> crate::adapters::Turn {
    tail_of(agent, LATELY_READ).map(|tail| turn_in(&tail)).unwrap_or(crate::adapters::Turn::Unsaid)
}

/// When a session's transcript and its subagents' transcripts were last written, and whether a call of its own
/// in the end of its transcript has no result yet.
pub(crate) fn heard(agent: &Agent) -> crate::adapters::Heard {
    let Some(main) = agent.meta.get("transcript").and_then(Value::as_str).map(std::path::PathBuf::from) else { return crate::adapters::Heard::default() };
    // its subagents' transcripts are in a folder of the session's own, as the catalogue row names them
    let row = crate::adapters::row_says(HARNESS, Row::SubagentTranscript);
    let helpers = std::path::Path::new(&row).parent().map(|folder| main.with_extension("").join(folder));
    let helpers = helpers.and_then(|folder| airband_io::files::entries(&folder).ok()).unwrap_or_default().iter().filter_map(|p| crate::adapters::written(p)).max();
    let written = crate::adapters::written(&main);
    let tail = tail_of(agent, LATELY_READ);
    let (written, calling) = tail.as_deref().map_or((written, false), |tail| activity_in(tail, written));
    crate::adapters::Heard { written, helpers, calling, doing: None }
}

/// An older tower used the file time as evidence of work. Claude rewrites
/// its last prompt and costs on startup even when given no new prompt.
/// Require an exact match, and a dated prompt from before this holder.
pub(crate) fn startup_write(agent: &Agent, active: u64, started: u64) -> bool {
    let Some(path) = agent.meta.get("transcript").and_then(Value::as_str).map(std::path::Path::new) else { return false };
    let Some(tail) = tail_of(agent, LATELY_READ) else { return false };
    let record = heard(agent);
    !record.calling && record.helpers.is_none_or(|at| at < started)
        && record.written.is_none_or(|at| at < started)
        && startup_tail(&tail, &agent.id, started)
        && crate::adapters::written(path) == Some(active)
}

fn startup_tail(tail: &str, id: &str, started: u64) -> bool {
    let mut cost = false;
    let mut prompt = false;
    for line in tail.lines().rev() {
        let Ok(e) = serde_json::from_str::<Value>(line) else { return false };
        if e["sessionId"] != id || e["isSidechain"] == true { return false }
        match e["type"].as_str() {
            Some("cost-state") => cost = true,
            Some("last-prompt") => prompt = true,
            Some("mode" | "api-request-route" | "data-flow-records") => {}
            Some("user") => return cost && prompt && e["message"]["content"].is_string()
                && e["timestamp"].as_str().and_then(airband_core::clock::parse_rfc3339)
                    .is_some_and(|at| at.saturating_add(2_000) < started),
            _ => return false,
        }
        if !e["timestamp"].is_null() { return false }
    }
    false
}

#[test]
fn startup_metadata_after_an_old_prompt_is_not_a_new_turn() {
    let before = r#"{"sessionId":"a","type":"user","timestamp":"2026-01-01T00:00:00Z","message":{"content":"hello"}}"#;
    let meta = r#"{"sessionId":"a","type":"last-prompt"}
{"sessionId":"a","type":"mode"}
{"sessionId":"a","type":"api-request-route"}
{"sessionId":"a","type":"cost-state"}"#;
    let started = airband_core::clock::parse_rfc3339("2026-01-01T00:01:00Z").unwrap();
    let tail = format!("{before}\n{meta}");
    assert!(startup_tail(&tail, "a", started));
    assert!(!startup_tail(&tail, "a", started - 60_000));
    assert!(!startup_tail(&tail, "b", started));
    assert!(!startup_tail(meta, "a", started));
    assert!(!startup_tail(before, "a", started));
    for kind in ["assistant", "queue-operation", "user", "system", "other"] {
        let extra = serde_json::json!({"sessionId":"a","type":kind});
        assert!(!startup_tail(&format!("{before}\n{extra}\n{meta}"), "a", started));
    }
}

/// Whether a call the session made in `tail` has no result yet: one it made since its turn last ended whose
/// result is not written. Its subagents' records are left out (a subagent run in the foreground is the session's
/// own call, open until the subagent is done).
pub(super) fn calling_in(tail: &str) -> bool {
    activity_in(tail, None).1
}

/// A queued prompt can be written long after an error, without a turn ever starting.
/// Keep the time of the last actual turn record until the tool takes up work again.
fn activity_in(tail: &str, written: Option<u64>) -> (Option<u64>, bool) {
    // Only fall back to the file time for an actual, undated response.
    let mut queued = true;
    let mut last = None;
    let mut open: Vec<String> = Vec::new();
    for line in tail.lines() {
        let Ok(entry) = serde_json::from_str::<Value>(line) else { continue };
        if entry["isSidechain"] == true {
            continue;
        }
        let parts = entry["message"]["content"].as_array().map(Vec::as_slice).unwrap_or_default();
        // User input, a synthetic acknowledgement or a metadata rewrite
        // cannot advance the time of the last model or tool activity.
        let response = entry["type"] == "assistant" && entry["message"]["model"] != "<synthetic>";
        let result = entry["type"] == "user" && parts.iter().any(|p| p["type"] == "tool_result");
        if response || result {
            queued = false;
            last = entry["timestamp"].as_str().and_then(airband_core::clock::parse_rfc3339);
        } else if entry["type"] == "user" || entry["type"] == "assistant" {
            queued = true;
        }
        match entry["type"].as_str() {
            Some("queue-operation") => queued = true,
            // the turn is over: nothing it made is still open
            Some("system") if entry["subtype"] == "turn_duration" => open.clear(),
            Some("history-suppression") if taken(&entry) => open.clear(),
            Some("assistant") if entry["isApiErrorMessage"] == true => open.clear(),
            Some("assistant") => open.extend(parts.iter().filter(|p| p["type"] == "tool_use").filter_map(|p| p["id"].as_str()).map(str::to_string)),
            Some("user") => {
                for done in parts.iter().filter(|p| p["type"] == "tool_result").filter_map(|p| p["tool_use_id"].as_str()) {
                    open.retain(|id| id != done);
                }
            }
            _ => {}
        }
    }
    // A clock ahead of this machine must not keep a turn active indefinitely.
    // A later file write still cannot move a dated model event forward.
    let activity = match (last, written) {
        (Some(at), Some(file)) => Some(at.min(file)),
        (None, file) if !queued => file,
        _ => last,
    };
    (activity, !open.is_empty())
}

/// Where the latest turn stands, by the newest record in `tail` that says, its helpers' records left out:
/// - Claude Code's own mark of a turn's end (`system`, `turn_duration`): it ended.
/// - an answer that is an error the API gave (`isApiErrorMessage`): it failed.
/// - the session's history taken from it (`history-suppression` whose `cause` says another account or device
///   owns it now): it was taken away. Claude Code writes the same record with other causes as a matter of
///   course in a turn that is going (`migration`, at each step): those say nothing.
/// - an answer with a tool call in it, or one that stopped for a call: going, since the call's result is not there yet, however long it runs.
/// - a tool's result, or his words: going, as the model has yet to answer.
/// - an answer that is finished (`stop_reason`) with no call in it: it ended.
///
/// A part of an answer still being written has no `stop_reason`: that says nothing.
/// Why Claude Code took a session's history from it, as its `history-suppression` record says (`cause`). Only
/// those listed are known; any other says nothing.
#[derive(serde::Deserialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum Suppressed {
    /// Its owner, as kept with the session, is not who is signed in now.
    RestoredOwnerMismatch,
    /// The owner the environment names is not the session's.
    EnvOwnerMismatch,
}

/// Whether a `history-suppression` record says the session was taken from under it: owned now by another
/// account or device. A routine one (`migration`, written as a turn goes on) or a cause not known says nothing.
fn taken(entry: &Value) -> bool {
    serde_json::from_value::<Suppressed>(entry["cause"].clone()).is_ok()
}

/// Claude may still send the prompt after cancelling a hook. Only the
/// main turn can establish the outcome, including a later provider error.
fn submission_cancelled(tail: &str) -> bool {
    if !tail.contains("\"hook_cancelled\"") {
        return false;
    }
    let mut cancelled = false;
    for line in tail.lines().rev() {
        let Ok(entry) = serde_json::from_str::<Value>(line) else { continue };
        if entry["isSidechain"] == true {
            continue;
        }
        match entry["type"].as_str() {
            Some("attachment") => {
                let hook = &entry["attachment"];
                if hook["type"] == "hook_cancelled" && hook["hookEvent"].as_str().or_else(|| hook["hookName"].as_str()) == Some("UserPromptSubmit") {
                    cancelled = true;
                }
            }
            Some("user") => {
                let content = &entry["message"]["content"];
                let prompt = content.is_string() || content.as_array().is_some_and(|parts| parts.iter().any(|p| p["type"] == "text" || p["type"] == "image"));
                return cancelled && prompt && entry["isMeta"] != true && !calling_in(tail);
            }
            Some("assistant" | "api-request") => return false,
            Some("system") if entry["subtype"] == "turn_duration" => return false,
            Some("history-suppression") if taken(&entry) => return false,
            _ => {}
        }
    }
    false
}

pub(super) fn turn_in(tail: &str) -> crate::adapters::Turn {
    use crate::adapters::Turn;
    use airband_core::agent::TurnEnded;
    if submission_cancelled(tail) {
        return Turn::Unsaid;
    }
    if placeholder_in(tail) {
        return Turn::Unsaid;
    }
    for line in tail.lines().rev() {
        let Ok(entry) = serde_json::from_str::<Value>(line) else { continue };
        if entry["isSidechain"] == true {
            continue;
        }
        let said = match entry["type"].as_str() {
            Some("system") if entry["subtype"] == "turn_duration" => Turn::Ended(TurnEnded::Unsaid),
            Some("history-suppression") if taken(&entry) => Turn::Ended(TurnEnded::Disconnected),
            Some("assistant") if entry["isApiErrorMessage"] == true => Turn::Ended(TurnEnded::Failed),
            Some("assistant") => {
                let calls = entry["message"]["content"].as_array().is_some_and(|parts| parts.iter().any(|p| p["type"] == "tool_use"));
                match (calls, entry["message"]["stop_reason"].as_str()) {
                    (true, _) | (false, Some("tool_use")) => Turn::Going,
                    (false, Some(_)) => Turn::Ended(TurnEnded::Unsaid),
                    (false, None) => Turn::Unsaid,
                }
            }
            Some("user") => Turn::Going,
            _ => continue,
        };
        return said;
    }
    Turn::Unsaid
}

/// A stop can write a synthetic assistant row even while a new input is
/// waiting. A duration or queued line does not turn it into a model answer.
fn placeholder_in(tail: &str) -> bool {
    if !tail.contains("<synthetic>") { return false; }
    for line in tail.lines().rev() {
        let Ok(row) = serde_json::from_str::<Value>(line) else { continue };
        if row["isSidechain"] == true { continue; }
        match row["type"].as_str() {
            Some("assistant") => return row["message"]["model"] == "<synthetic>"
                && row["message"]["stop_reason"] == "stop_sequence" && row["isApiErrorMessage"] != true,
            Some("user") => return false,
            Some("history-suppression") if taken(&row) => return false,
            _ => {}
        }
    }
    false
}

pub(super) fn placeholder(agent: &Agent) -> bool {
    tail_of(agent, LATELY_READ).is_some_and(|tail| placeholder_in(&tail))
}

/// One answer of the model's as the transcript keeps it. Claude Code writes an answer a part at a time, each
/// part a record of its own under the answer's one id.
#[derive(serde::Deserialize)]
struct Answer {
    #[serde(default)]
    id: Option<String>,
    #[serde(default)]
    content: Vec<Part>,
}

/// A part of an answer: what it wrote for him, or anything else (its thinking, a tool call).
#[derive(serde::Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum Part {
    Text { text: String },
    #[serde(other)]
    Other,
}

/// Why a session's latest turn failed, by the end of its transcript ([`failed_in`]).
pub(crate) fn failed(agent: &Agent) -> crate::adapters::Failed {
    tail_of(agent, LATELY_READ).map(|tail| failed_in(&tail)).unwrap_or_default()
}

/// A cancelled submission has its own explanation and no provider code or reset time.
/// Why the turn `tail` ends with failed, when it ends with an error the API gave (`isApiErrorMessage`): the words
/// Claude Code showed him for it ("You've hit your limit Â· resets 3pm", "Claude AI usage limit reached|<moment>"),
/// with when it resets read out of them, and the code it wrote with them (`error`), both read by its row. Nothing for a turn that ended any other way, or is
/// going. Its helpers' records are left out.
pub(super) fn failed_in(tail: &str) -> crate::adapters::Failed {
    if submission_cancelled(tail) {
        return crate::adapters::Failed { words: Some("Claude Code cancelled the UserPromptSubmit hook.".into()), ..Default::default() };
    }
    for line in tail.lines().rev() {
        let Ok(entry) = serde_json::from_str::<Value>(line) else { continue };
        if entry["isSidechain"] == true {
            continue;
        }
        match entry["type"].as_str() {
            Some("assistant") if entry["isApiErrorMessage"] == true => {
                let parts = entry["message"]["content"].as_array().map(Vec::as_slice).unwrap_or_default();
                let words = parts.iter().filter_map(|p| p["text"].as_str()).collect::<Vec<_>>().join("
");
                let failure = entry["error"].as_str().and_then(|code| crate::adapters::failure(super::HARNESS, code));
                return crate::adapters::Failed::read(super::HARNESS, failure, Some(words));
            }
            Some("assistant" | "user") => break,
            _ => {}
        }
    }
    crate::adapters::Failed::default()
}

/// What a session's latest turn said as it ended, by the end of its transcript: for a turn Claude Code sent no
/// Stop for.
pub(crate) fn closing(agent: &Agent) -> Option<crate::adapters::Closing> {
    tail_of(agent, LATELY_READ).and_then(|tail| closing_in(&tail))
}

/// What the turn that `tail` ends with said as it ended: the text of its last answer, every part the transcript
/// has under that answer's id, in the order written. Nothing unless the turn ended as a turn does that has said
/// all it will ([`turn_in`]): not one still going, failed, or taken from under it. Its helpers' records are left out.
pub(super) fn closing_in(tail: &str) -> Option<crate::adapters::Closing> {
    if turn_in(tail) != crate::adapters::Turn::Ended(airband_core::agent::TurnEnded::Unsaid) {
        return None;
    }
    let mut last: Option<Option<String>> = None;
    let mut parts: Vec<String> = Vec::new();
    for line in tail.lines().rev() {
        let Ok(entry) = serde_json::from_str::<Value>(line) else { continue };
        if entry["isSidechain"] == true {
            continue;
        }
        match entry["type"].as_str() {
            Some("assistant") => {
                let Ok(answer) = serde_json::from_value::<Answer>(entry["message"].clone()) else { break };
                match &last {
                    None => last = Some(answer.id.clone()),
                    // an earlier answer of the turn, or a part with no id to say it is the same answer
                    Some(id) if id.is_none() || *id != answer.id => break,
                    Some(_) => {}
                }
                parts.extend(answer.content.into_iter().rev().filter_map(|part| match part {
                    Part::Text { text } => Some(text),
                    Part::Other => None,
                }));
            }
            // what the answer answered: nothing before it is the answer's
            Some("user") => break,
            _ => {}
        }
    }
    parts.reverse();
    let text = parts.join("\n\n").trim().to_string();
    (!text.is_empty()).then(|| crate::adapters::Closing { text, turn: last.flatten() })
}

/// The permission mode a session's transcript last wrote down (`permission-mode`), from its last 1 MB.
pub(super) fn mode_written(agent: &Agent) -> Option<String> {
    tail_of(agent, LONGER_READ).and_then(|tail| mode_in(&tail))
}

pub(super) fn mode_in(tail: &str) -> Option<String> {
    tail.lines().rev().filter_map(|line| serde_json::from_str::<Value>(line).ok()).find(|entry| entry["type"] == "permission-mode").and_then(|entry| entry["permissionMode"].as_str().map(str::to_string))
}

/// Every step a session has taken since `since`, oldest first. From the end of its transcript only: a turn
/// longer than that reaches back is told by its later steps.
pub(crate) fn steps(agent: &Agent, since: u64) -> Vec<String> {
    tail_of(agent, LONGER_READ).map(|tail| steps_in(&tail, since)).unwrap_or_default()
}

pub(super) fn steps_in(tail: &str, since: u64) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    for (_, name, input) in tool_uses(tail).iter().filter(|(at, _, _)| at.is_some_and(|at| at >= since)) {
        if let Some(label) = step(name, input) {
            // the same label twice running is one step said twice
            if found.last() != Some(&label) {
                found.push(label);
            }
        }
    }
    if found.len() > STEPS_MOST { found.split_off(found.len() - STEPS_MOST) } else { found }
}

pub(super) fn step(tool: &str, input: &Value) -> Option<String> {
    let text = |k: &str| input[k].as_str().map(str::trim).filter(|t| !t.is_empty());
    // what the row says of this tool of Claude Code's own
    let row = crate::adapters::words::tool_use(HARNESS, tool);
    let said = if row["bookkeeping"].as_bool() == Some(true) {
        // bookkeeping of its own, not a step in the work: keep looking further back
        return None;
    } else if let Some(said) = text("description") {
        said.to_string()
    } else if !row.is_null() {
        crate::adapters::words::fill(&row["doing"], input)?
    } else {
        // a tool from a server, named by Claude Code as server and tool with its row's mark between: the
        // tool's own name, as words ("take screenshot")
        let mark = crate::adapters::row_says(HARNESS, crate::adapters::tools::claude_code::Row::ServerTool);
        let own = if mark.is_empty() { tool } else { tool.rsplit(mark.as_str()).next().unwrap_or(tool) };
        own.replace(['_', '-'], " ")
    };
    let said: String = said.split_whitespace().collect::<Vec<_>>().join(" ");
    Some(airband_core::prose::clip(&said, STEP_LONGEST)).filter(|s| !s.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Where a turn stands, by the records at the end of transcripts shaped as Claude Code 2.1 writes them.
    /// A turn Claude Code sent no Stop for: what it said as it ended is its last answer's text, every part the
    /// transcript has under that answer's id (its thinking and its helpers' records left out), with that id.
    /// Nothing for a turn that is still going, failed, was stopped or taken away, and no id from a record with none.
    #[test]
    fn what_a_turn_said_as_it_ended_is_read_from_its_transcript_with_the_id_of_that_answer() {
        use crate::adapters::Closing;
        let said = closing_in(include_str!("fixtures/turns/said.jsonl")).unwrap();
        assert_eq!(said, Closing { text: "The cart is tidy.\n\nAll 31 tests pass.".into(), turn: Some("msg_01last".into()) });
        assert_eq!(closing_in(include_str!("fixtures/turns/ended.jsonl")), Some(Closing { text: "Tidied.".into(), turn: None }));
        for other in [include_str!("fixtures/turns/long-tool.jsonl"), include_str!("fixtures/turns/api-error.jsonl"), include_str!("fixtures/turns/disconnected.jsonl"), include_str!("fixtures/turns/interrupted.jsonl"), ""] {
            assert_eq!(closing_in(other), None);
        }
    }

    #[test]
    fn a_turn_reads_ended_by_its_records_and_never_while_a_tool_call_runs() {
        use crate::adapters::Turn;
        use airband_core::agent::TurnEnded;
        // signed in to another account and let go by Remote Control: Claude Code sent no Stop
        assert_eq!(turn_in(include_str!("fixtures/turns/disconnected.jsonl")), Turn::Ended(TurnEnded::Disconnected));
        assert_eq!(turn_in(include_str!("fixtures/turns/api-error.jsonl")), Turn::Ended(TurnEnded::Failed));
        assert_eq!(turn_in(include_str!("fixtures/turns/ended.jsonl")), Turn::Ended(TurnEnded::Unsaid));
        // a command with no result yet runs however long it takes; a helper's records after it change nothing
        assert_eq!(turn_in(include_str!("fixtures/turns/long-tool.jsonl")), Turn::Going);
        // the record Claude Code writes at each step of a turn that is going (cause `migration`) is no ending
        assert_eq!(turn_in(include_str!("fixtures/turns/going-past-migration.jsonl")), Turn::Going);
        assert!(!calling_in(include_str!("fixtures/turns/going-past-migration.jsonl")));
        // stopped with Esc: the record reads as his line, so the Interrupt hook is what ends it
        assert_eq!(turn_in(include_str!("fixtures/turns/interrupted.jsonl")), Turn::Going);
        // an answer still being written, a line cut off part way, and nothing at all say nothing
        let writing = r#"{"type":"assistant","isSidechain":false,"message":{"stop_reason":null,"content":[{"type":"text","text":"x"}]}}"#;
        assert_eq!(turn_in(writing), Turn::Unsaid);
        assert_eq!(turn_in(r#"{"type":"system","subtype":"turn_dur"#), Turn::Unsaid);
        assert_eq!(turn_in(""), Turn::Unsaid);
    }

    /// A call is open from the record of it until its result is written, however long it runs; a turn that ended,
    /// failed or was taken away leaves nothing open, and a subagent's records are its own.
    #[test]
    fn a_call_is_open_until_its_result_is_written() {
        assert!(calling_in(include_str!("fixtures/turns/long-tool.jsonl")));
        for done in [include_str!("fixtures/turns/ended.jsonl"), include_str!("fixtures/turns/interrupted.jsonl"), include_str!("fixtures/turns/disconnected.jsonl"), include_str!("fixtures/turns/api-error.jsonl"), ""] {
            assert!(!calling_in(done));
        }
        // two calls at once: open until the second result too
        let used = |id: &str| format!(r#"{{"type":"assistant","isSidechain":false,"message":{{"stop_reason":"tool_use","content":[{{"type":"tool_use","id":"{id}","name":"Bash","input":{{}}}}]}}}}"#);
        let result = |id: &str| format!(r#"{{"type":"user","message":{{"content":[{{"type":"tool_result","tool_use_id":"{id}","content":"ok"}}]}}}}"#);
        assert!(calling_in(&[used("a"), used("b"), result("a")].join("\n")));
        assert!(!calling_in(&[used("a"), used("b"), result("a"), result("b")].join("\n")));
        // the subagent's own call is not the session's
        let side = used("s").replace(r#""isSidechain":false"#, r#""isSidechain":true"#);
        assert!(!calling_in(&side));
    }

    /// When a session's transcript and its subagents' were last written, as the files say.
    #[test]
    fn heard_reads_when_its_transcript_and_its_subagents_were_written() {
        let dir = std::env::temp_dir().join(format!("airband-heard-{}", crate::config::random_hex(4)));
        std::fs::create_dir_all(dir.join("s1/subagents")).unwrap();
        let main = dir.join("s1.jsonl");
        std::fs::copy(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/adapters/tools/claude_code/fixtures/turns/long-tool.jsonl"), &main).unwrap();
        let at = |path: &std::path::Path, secs: u64| std::fs::File::options().write(true).open(path).unwrap().set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(secs)).unwrap();
        at(&main, 1_000);
        let meta = serde_json::Map::from_iter([("transcript".to_string(), Value::String(main.display().to_string()))]);
        let agent = Agent { meta, ..crate::adapters::agent_with("s1", HARNESS) };
        assert_eq!(heard(&agent), crate::adapters::Heard { written: Some(1_000_000), helpers: None, calling: true, doing: None });
        for (name, secs) in [("agent-a1.jsonl", 2_000), ("agent-a2.jsonl", 3_000)] {
            let sub = dir.join("s1/subagents").join(name);
            std::fs::write(&sub, "").unwrap();
            at(&sub, secs);
        }
        assert_eq!(heard(&agent).helpers, Some(3_000_000));
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn a_note_from_before_versions_reads_and_one_a_newer_build_kept_is_left_and_nothing_is_read() {
        let home = std::env::temp_dir().join(format!("airband-note-{}", crate::config::random_hex(4)));
        crate::config::tests_home::set(home.clone());
        airband_io::files::make_folder(&crate::config::dir().join(super::super::HARNESS)).unwrap();
        let transcript = home.join("s1.jsonl");
        std::fs::write(&transcript, "one\ntwo\n").unwrap();
        let note = crate::config::dir().join(super::super::HARNESS).join("s1.json");
        // from before versions: read where it had got to, and nothing before it again
        std::fs::write(&note, r#"{"at":4,"name":"shop"}"#).unwrap();
        let mut seen = Vec::new();
        let kept = new_lines(transcript.to_str().unwrap(), "s1", "json", FirstLook::FromStart, |line, _| seen.push(line.to_vec())).unwrap();
        assert_eq!((seen, kept), (vec![b"two\n".to_vec()], Note { at: Some(8), name: Some("shop".into()) }));
        let written: Value = serde_json::from_str(&std::fs::read_to_string(&note).unwrap()).unwrap();
        assert_eq!(written["schema"], "airband.kept.claude-code.reader-note/1");
        // a newer build's: left exactly as it is, and the transcript not read
        let newer = r#"{"schema":"airband.kept.claude-code.reader-note/2","at":{"moved":true}}"#;
        std::fs::write(&note, newer).unwrap();
        let mut seen = 0;
        assert_eq!(new_lines(transcript.to_str().unwrap(), "s1", "json", FirstLook::FromStart, |_, _| seen += 1), None);
        assert_eq!((seen, std::fs::read_to_string(&note).unwrap().as_str()), (0, newer));
        let _ = std::fs::remove_dir_all(&home);
    }
}

#[cfg(test)]
mod synthetic_stop_tests {
    use super::*;

    #[test]
    fn a_placeholder_after_stop_is_not_a_completed_reply_or_fresh_activity() {
        assert_eq!(activity_in(r#"{"type":"system","subtype":"turn_duration"}"#, Some(42)), (None, false));
        let first = r#"{"type":"assistant","timestamp":"2026-01-01T00:00:00Z","message":{"model":"opus","stop_reason":"end_turn"}}"#;
        let placeholder = r#"{"type":"assistant","timestamp":"2026-01-01T00:30:00Z","message":{"model":"<synthetic>","stop_reason":"stop_sequence","content":[{"type":"text","text":"No response requested."}]}}"#;
        let tail = format!("{first}\n{placeholder}\n{{\"type\":\"queue-operation\"}}");
        assert_eq!(activity_in(&tail, Some(u64::MAX)).0, airband_core::clock::parse_rfc3339("2026-01-01T00:00:00Z"));
        assert_eq!(turn_in(&tail), crate::adapters::Turn::Unsaid);
        assert!(closing_in(&tail).is_none());
        let answered = r#"{"type":"assistant","message":{"model":"opus","stop_reason":"end_turn","content":[{"type":"text","text":"Task complete."}]}}"#;
        let next = format!("{tail}\n{{\"type\":\"user\"}}\n{answered}");
        assert!(!placeholder_in(&next));
        assert_eq!(closing_in(&next).unwrap().text, "Task complete.");
    }
}

#[cfg(test)]
mod cancelled_submit {
    use super::*;
    use crate::adapters::Turn;
    use airband_core::agent::TurnEnded;

    const LIMIT: &str = r#"{"type":"assistant","isApiErrorMessage":true,"error":"rate_limit","message":{"model":"<synthetic>","content":[{"type":"text","text":"You've hit your limit"}]}}"#;
    const INPUT: &str = r#"{"type":"user","message":{"content":"Next request"}}"#;
    const CANCEL: &str = r#"{"type":"attachment","attachment":{"type":"hook_cancelled","hookEvent":"UserPromptSubmit"}}"#;
    const CALL: &str = r#"{"type":"assistant","message":{"content":[{"type":"tool_use","id":"job"}]}}"#;

    #[test]
    fn cancelled_input_does_not_replay_the_previous_limit() {
        let tail = format!("{LIMIT}\n{INPUT}\n{CANCEL}");
        for suffix in ["", r#"{"type":"queue-operation","operation":"enqueue"}"#, r#"{"type":"assistant","isSidechain":true,"message":{"stop_reason":"end_turn"}}"#] {
            let piece = format!("{tail}\n{suffix}");
            assert_eq!(turn_in(&piece), Turn::Unsaid);
            let failed = failed_in(&piece);
            assert!(failed.failure.is_none() && failed.resets.is_none());
            assert_eq!(failed.words.as_deref(), Some("Claude Code cancelled the UserPromptSubmit hook."));
            assert!(closing_in(&piece).is_none());
        }
    }

    #[test]
    fn a_hook_timeout_does_not_end_a_slow_request() {
        let tail = format!("{INPUT}\n{CANCEL}\n{{\"type\":\"api-request-route\"}}");
        assert_eq!(turn_in(&tail), Turn::Unsaid);
        let sent = format!("{tail}\n{{\"type\":\"api-request\"}}");
        assert_eq!(turn_in(&sent), Turn::Going);
        assert_eq!(turn_in(&format!("{sent}\n{CALL}")), Turn::Going);
        assert_eq!(turn_in(&format!("{sent}\n{LIMIT}")), Turn::Ended(TurnEnded::Failed));
    }

    #[test]
    fn only_the_main_prompt_can_be_cancelled() {
        for other in [CANCEL.replace("UserPromptSubmit", "PreToolUse"), CANCEL.replacen('{', r#"{"isSidechain":true,"#, 1)] {
            assert_eq!(turn_in(&format!("{INPUT}\n{other}")), Turn::Going);
        }
        let tail = format!("{INPUT}\n{CANCEL}");
        assert_eq!(turn_in(&format!("{CALL}\n{tail}")), Turn::Going);
        assert_eq!(turn_in(&format!("{tail}\n{CALL}")), Turn::Going);
        assert_eq!(turn_in(&format!("{tail}\n{INPUT}")), Turn::Going);
        let answer = r#"{"type":"assistant","message":{"stop_reason":"end_turn","content":[{"type":"text","text":"Done"}]}}"#;
        let done = format!("{tail}\n{answer}");
        assert_eq!(turn_in(&done), Turn::Ended(TurnEnded::Unsaid));
        assert_eq!(closing_in(&done).unwrap().text, "Done");
        let stopped = format!("{tail}\n{{\"type\":\"system\",\"subtype\":\"turn_duration\"}}");
        assert_eq!(turn_in(&stopped), Turn::Ended(TurnEnded::Unsaid));
    }
}
