//! OpenCode, in a terminal he opened himself or its own window.
//!
//! OpenCode has no hooks. It runs one small server on the computer that every one of its sessions goes
//! through, and says where it is in a file of its own (`service.json`: an address on this computer and a
//! password). A terminal plugin identifies its open tabs for handoff. The tower looks at the server every
//! couple of seconds and tells itself what it sees, as the same events any other tool sends.
//!
//! - A session that became busy is working. One that became idle has spoken: its newest answer is what it said.
//! - His words go in through the server (`POST …/prompt`), which the session takes as a turn of his own.
//!
//! - Its requests for leave are listed by the same server (`GET …/permission`) and answered there
//!   (`POST …/permission/<id>/reply`). Each is put to him, and his answer is the one that is sent: once, or
//!   refused with his reason. One nobody answered from a phone stays where it was, on OpenCode's own screen.
//! - Its agent's questions (its `question` tool) come as forms the same server lists (`GET …/form`, since
//!   OpenCode 2.0) and takes answers to (`POST …/form/<id>/reply`). Each question is put to him on its own, and
//!   his answers are sent together. One he leaves unanswered stays on OpenCode's own screen, as do other forms.
//!
//! An agent the tower holds runs `opencode acp`. Its protocol server ends a turn that runs a command as it hands
//! the command on, before it has run, and sends nothing of it after; so a held agent's turns are over when
//! OpenCode's own record of the session says so (`record`).
#![expect(clippy::disallowed_macros, reason = "the tool's own request bodies")]
mod keys;
pub(crate) use keys::Row;
mod commands;
mod tabs;
mod record;
use crate::adapters::Tower;
use airband_io::http::Ask;
use airband_core::agent::{Agent, AgentEvent, Deliver, Event, PermissionAsk};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

const NAME: &str = "opencode";
/// What the tool is called, as its row has it.
fn tool() -> String {
    crate::adapters::called(NAME).0
}
/// How many sessions are asked for at a time, newest first. OpenCode's server keeps every session there has been.
const PAGE: usize = 40;

/// Where OpenCode's server is and the password for it, when it is running.
fn service() -> Option<(String, String)> {
    let v: Value = serde_json::from_slice(&airband_io::files::read_bytes(&crate::adapters::tool_home(NAME).join(crate::adapters::row_says(NAME, airband_core::catalog::ToolKey::State)).join(crate::adapters::row_says(NAME, crate::adapters::tools::opencode::Row::Service))).ok()??).ok()?;
    Some((v["url"].as_str()?.trim_end_matches('/').to_string(), v["password"].as_str()?.to_string()))
}

/// How long OpenCode's server on this computer has to answer.
const ANSWERS_WITHIN: Duration = Duration::from_secs(4);

fn client() -> airband_io::http::Client {
    airband_io::http::Client::new(ANSWERS_WITHIN)
}

/// The newest sessions the server lists (`PAGE` of them).
fn listed() -> Option<Value> {
    get(&format!("/api/session?limit={PAGE}"))
}
fn auth(password: &str) -> String {
    format!("Basic {}", airband_core::encode::base64(format!("{}:{password}", crate::adapters::row_says(NAME, crate::adapters::tools::opencode::Row::User)).as_bytes()))
}
fn get(path: &str) -> Option<Value> {
    let (url, password) = service()?;
    crate::adapters::taken(client().send(Ask::get(format!("{url}{path}")).header("authorization", auth(&password))))?.body_mut().read_json::<Value>().ok()
}

fn post(path: &str, body: Value) -> Option<u16> {
    let (url, password) = service()?;
    client().send(Ask::post(format!("{url}{path}")).header("authorization", auth(&password)).json(&body)).ok().map(|res| res.status().as_u16())
}

fn agent(id: &str, cwd: Option<&str>) -> Agent {
    agent_with_tab(id, cwd, tabs::owners(id).len() == 1)
}

fn agent_with_tab(id: &str, cwd: Option<&str>, has_tab: bool) -> Agent {
    let mut agent = Agent {
        cwd: cwd.map(String::from),
        // his words go to the session through the tool's own server (`deliver` below)
        deliver: Some(Deliver::Harness { name: NAME.into(), session: id.into() }),
        ..crate::adapters::agent_with(id, NAME)
    };
    agent.meta.insert(tabs::HAS_TAB.into(), Value::Bool(has_tab));
    agent
}

/// Where a session's newest answer is: the server is asked for its answers only, newest first, and one of
/// them (its API says the order is the one asked for, and does not say what it is when none is asked).
fn newest_answer_at(session: &str) -> String {
    format!("/api/session/{session}/message?limit=1&order=desc&type=assistant")
}

/// What a session's newest answer says, from what [`newest_answer_at`] gives: its text, without what it
/// thought to itself on the way.
fn newest_answer(messages: &Value) -> Option<String> {
    let said = messages["data"].as_array()?.first().filter(|m| m["type"] == "assistant")?;
    let text = words(said);
    (!text.is_empty()).then(|| text.join("\n\n"))
}

/// What one of its answers wrote, part by part, without what it thought to itself on the way: as its server
/// gives an answer, and as its record keeps one.
fn words(answer: &Value) -> Vec<&str> {
    answer["content"].as_array().into_iter().flatten().filter(|part| part["type"] == "text").filter_map(|part| part["text"].as_str()).map(str::trim).filter(|t| !t.is_empty()).collect()
}

/// A request for leave of OpenCode's, as he is asked it. `action` is what it wants to do in OpenCode's word
/// ("shell", "edit") and `resources` what to: the command, the files. What he reads is those, whole.
fn leave(request: &Value, cwd: Option<&str>) -> Option<PermissionAsk> {
    let (session, action) = (request["sessionID"].as_str()?, request["action"].as_str()?);
    let on: Vec<&str> = request["resources"].as_array()?.iter().filter_map(Value::as_str).collect();
    // in its row's words for the action, filled from what it names (`resources`, all of them); else its own word
    // for what it wants to do with what it names, and nothing made up around it
    let own = match on.as_slice() {
        [] => action.to_string(),
        _ => format!("{action}: {}", on.join(", ")),
    };
    let what = crate::adapters::leave::what(NAME, action, request, Some(own))?;
    // one too long to put in front of him whole is not asked on the phone: it stays on OpenCode's own screen
    let ask = crate::adapters::leave::ask(agent(session, cwd), action, what, request, crate::adapters::leave::Rest::OnScreenOf(&tool()), None, None)?;
    // what its "always" answer would let through for the rest of the session, when the request says (`always`)
    let always: Vec<&str> = request["always"].as_array().into_iter().flatten().filter_map(Value::as_str).filter(|p| !p.trim().is_empty()).collect();
    let always = (!always.is_empty()).then(|| format!("{} for the rest of this session", always.iter().map(|p| format!("`{p}`")).collect::<Vec<_>>().join(", ")));
    Some(PermissionAsk { always, ..ask })
}

/// A request waiting for him: its session, the request, and the session's folder.
type Due = (String, Value, Option<String>);
/// Questions waiting for his answers: their session, how its OpenCode lists them and what it listed, and the
/// session's folder.
type DueQuestions = (String, (Asks, Value), Option<String>);

/// Put one of a session's requests to him and send his answer back. Runs for as long as he takes.
fn put_to_him(session: String, request: Value, cwd: Option<String>, asked: Arc<Mutex<crate::adapters::Asking>>) {
    let Some(id) = request["id"].as_str().map(String::from) else { return };
    let Some(ask) = leave(&request, cwd.as_deref()) else {
        crate::lock::held(&asked).over(&id, &id, Some(&crate::adapters::Answer::Unanswered));
        return;
    };
    // it can be answered on OpenCode's own screen meanwhile: then it is no longer in the list, and the question
    // is taken back from the phone
    let still = || {
        // OpenCode that cannot be asked leaves the question with him: it is never taken back unseen
        let waits = get(&format!("/api/session/{session}/permission")).is_none_or(|list| list["data"].as_array().is_some_and(|l| l.iter().any(|r| r["id"] == id.as_str())));
        if waits { crate::adapters::Still::Waiting } else { crate::adapters::Still::Settled }
    };
    let answer = crate::adapters::ask_him_while(&ask, Some(&still));
    // his answer counts once OpenCode has taken it; one it did not take is put to him again
    let given = match &answer {
        crate::adapters::Answer::Always => post(&format!("/api/session/{session}/permission/{id}/reply"), json!({ "decision": "always", "message": Value::Null })).is_some_and(|status| (200..300).contains(&status)),
        crate::adapters::Answer::Said(allow, reason) => {
            let message = if *allow { Value::Null } else { crate::adapters::leave::said_no(reason).into() };
            post(&format!("/api/session/{session}/permission/{id}/reply"), json!({ "decision": if *allow { "once" } else { "reject" }, "message": message })).is_some_and(|status| (200..300).contains(&status))
        }
        _ => true,
    };
    if !given {
        eprintln!("airband: {} did not take the answer to a request for leave; it is asked again", tool());
    }
    crate::lock::held(&asked).over(&id, &id, given.then_some(&answer));
}

/// What its agent asks him, from one of the forms a session waits on (`GET …/form`): its question tool's form
/// (`metadata.kind` "question") has a field for each question, the question in its `description` (its short
/// heading in `title`), and the answers it offered as `options`. None for any other form, which stays on
/// OpenCode's own screen.
fn questions_of(form: &Value) -> Vec<airband_core::agent::Asked> {
    if form["metadata"]["kind"] != "question" {
        return Vec::new();
    }
    let fields = form["fields"].as_array().map(Vec::as_slice).unwrap_or_default();
    let asked: Vec<airband_core::agent::Asked> = fields
        .iter()
        .filter_map(|f| {
            let text = [&f["description"], &f["title"]].into_iter().filter_map(Value::as_str).map(str::trim).find(|t| !t.is_empty())?.to_string();
            let choices = f["options"].as_array().into_iter().flatten().filter_map(|o| o["label"].as_str().or(o["value"].as_str())).map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect();
            Some(airband_core::agent::Asked { text, choices, multiple: f["type"] == "multiselect" })
        })
        .collect();
    // a field that asks nothing he could answer leaves the whole form on OpenCode's screen
    if asked.len() == fields.len() { asked } else { Vec::new() }
}

/// His answers as OpenCode takes a form's back (`POST …/form/<id>/reply`): by each field's key, an answer it offered
/// as that answer's value, anything else as his own words (its question fields take them); a field that takes
/// several answers as a list.
fn form_reply(form: &Value, answers: &[crate::adapters::Answered]) -> Value {
    let fields = form["fields"].as_array().map(Vec::as_slice).unwrap_or_default();
    let answer: serde_json::Map<String, Value> = fields
        .iter()
        .zip(answers)
        .filter_map(|(f, answered)| {
            let value_of = |said: &str| {
                let offered = f["options"].as_array().into_iter().flatten().find(|o| o["label"].as_str().or(o["value"].as_str()).is_some_and(|l| l.trim() == said));
                offered.and_then(|o| o["value"].as_str()).unwrap_or(said).to_string()
            };
            let values: Vec<String> = answered.each().iter().map(|said| value_of(said)).collect();
            let value = if f["type"] == "multiselect" { json!(values) } else { json!(value_of(&answered.said())) };
            Some((f["key"].as_str()?.to_string(), value))
        })
        .collect();
    json!({ "answer": answer })
}

/// What its agent asks him in one of the question requests OpenCode 1.x lists (`GET …/question`): each question
/// with the answers it offered (`label`). None when any asks nothing he could answer.
fn questions_of_request(request: &Value) -> Vec<airband_core::agent::Asked> {
    let asked = request["questions"].as_array().map(Vec::as_slice).unwrap_or_default();
    let questions: Vec<airband_core::agent::Asked> = asked
        .iter()
        .filter_map(|q| {
            let text = [&q["question"], &q["header"]].into_iter().filter_map(Value::as_str).map(str::trim).find(|t| !t.is_empty())?.to_string();
            let choices = q["options"].as_array().into_iter().flatten().filter_map(|o| o["label"].as_str()).map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect();
            Some(airband_core::agent::Asked { text, choices, multiple: q["multiple"].as_bool() == Some(true) })
        })
        .collect();
    if questions.len() == asked.len() { questions } else { Vec::new() }
}

/// What it waits on for his answers to its agent's questions, by the way its OpenCode lists them: a 1.x question
/// request, or a 2.x form. Each is listed, answered and known to be over its own way.
#[derive(Clone, Copy)]
enum Asks {
    Request,
    Form,
}
impl Asks {
    fn listed(self, session: &str) -> String {
        match self {
            Asks::Request => format!("/api/session/{session}/question"),
            Asks::Form => format!("/api/session/{session}/form"),
        }
    }
    fn questions(self, what: &Value) -> Vec<airband_core::agent::Asked> {
        match self {
            Asks::Request => questions_of_request(what),
            Asks::Form => questions_of(what),
        }
    }
    fn reply(self, session: &str, id: &str, what: &Value, answers: &[crate::adapters::Answered]) -> (String, Value) {
        match self {
            // one list of answers for each question, in its order: his own words where he gave them
            Asks::Request => (format!("/api/session/{session}/question/{id}/reply"), json!({ "answers": answers.iter().map(crate::adapters::Answered::each).collect::<Vec<_>>() })),
            Asks::Form => (format!("/api/session/{session}/form/{id}/reply"), form_reply(what, answers)),
        }
    }
}

/// Put the questions a session waits on him for (a 1.x question request or a 2.x form, `asks`) to him, one at a
/// time, and send his answers back. One he leaves unanswered, or answers on OpenCode's own screen meanwhile, is
/// left there. Runs for as long as he takes.
fn put_questions_to_him(session: String, (asks, what): (Asks, Value), cwd: Option<String>, asked: Arc<Mutex<crate::adapters::Asking>>) {
    let Some(id) = what["id"].as_str().map(String::from) else { return };
    let questions = asks.questions(&what);
    let Some(ask) = crate::adapters::leave::asking(agent(&session, cwd.as_deref()), "question", &what, &questions, crate::adapters::leave::Rest::OnScreenOf(&tool())) else {
        crate::lock::held(&asked).over(&id, &id, Some(&crate::adapters::Answer::Unanswered));
        return;
    };
    // one answered on OpenCode's screen is no longer listed: the question is taken back from the phone
    let still = || {
        let waits = get(&asks.listed(&session)).is_none_or(|list| list["data"].as_array().is_some_and(|l| l.iter().any(|f| f["id"] == id.as_str())));
        if waits { crate::adapters::Still::Waiting } else { crate::adapters::Still::Settled }
    };
    let (answer, given) = match crate::adapters::ask_each_while(&ask, &questions, Some(&still)) {
        // his answers count once OpenCode has taken them; ones it did not take are put to him again
        Ok(answers) => {
            let (at, body) = asks.reply(&session, &id, &what, &answers);
            (crate::adapters::Answer::Said(true, String::new()), post(&at, body).is_some_and(|status| (200..300).contains(&status)))
        }
        Err(not) => (not, true),
    };
    if !given {
        eprintln!("airband: {} did not take the answers to its questions; they are asked again", tool());
    }
    crate::lock::held(&asked).over(&id, &id, given.then_some(&answer));
}

/// Whether OpenCode has put a session away (a one-off run, a summary being made, or one he put away).
fn put_away_already(s: &Value) -> bool {
    s["time"]["archived"].as_u64().is_some_and(|at| at > 0) || s["time"]["archived"] == true
}
/// The sessions the server lists that are not put away.
fn current(sessions: &[Value]) -> Vec<&Value> {
    sessions.iter().filter(|s| s["id"].is_string() && !put_away_already(s)).collect()
}

/// Sessions he ended while OpenCode was not running, and when (ms since 1970): if OpenCode starts again
/// during this tower run and still lists them unarchived with an older update time, they stay off the radio
/// until worked in again.
static ENDED_OFFLINE: std::sync::OnceLock<Mutex<HashMap<String, u64>>> = std::sync::OnceLock::new();
fn ended_offline() -> &'static Mutex<HashMap<String, u64>> {
    ENDED_OFFLINE.get_or_init(Default::default)
}

/// The sessions on the radio. OpenCode's server does not say which sessions have a window open (it runs a
/// session's turns itself, window or no window), so what is known is what goes: one is on the radio once it has
/// been worked in while airband watched (its own clock says it changed at or after `since`, when airband first
/// looked) or is on the radio already, and until it is put away or the server no longer lists it. One worked in
/// only before airband looked, and not on the radio, stays off it.
#[cfg(test)]
fn on_radio<'a>(sessions: &'a [Value], already: &[String], since: u64) -> Vec<&'a Value> {
    on_radio_excluding(sessions, already, since, &HashMap::new())
}
fn on_radio_excluding<'a>(sessions: &'a [Value], already: &[String], since: u64, ended: &HashMap<String, u64>) -> Vec<&'a Value> {
    current(sessions).into_iter().filter(|s| {
        let Some(id) = s["id"].as_str() else { return false };
        if already.iter().any(|a| a == id) { return true; }
        let floor = ended.get(id).copied().map_or(since, |at| since.max(at.saturating_add(1)));
        s["time"]["updated"].as_u64().is_some_and(|at| at >= floor)
    }).collect()
}
/// When airband first looked at OpenCode's sessions, in milliseconds since 1970.
static SINCE: std::sync::OnceLock<u64> = std::sync::OnceLock::new();

/// When a session was last busy and last idle, by OpenCode's own clock: nothing for one it does not say, which
/// counts as earlier than any time it does say (`None < Some(_)`), never as a time made up for it.
type Clocks = (Option<u64>, Option<u64>);

/// The sessions on the radio now (`on_radio`), of `already` those it is on now. Nothing when OpenCode is not
/// running. The listing is whole only when the server listed fewer than it was asked for: with a full page,
/// one on the radio that is not on it may be further back, and is not taken to have gone.
fn idle(s: &Value) -> bool {
    s["time"]["idle"].as_u64().is_some_and(|idle| s["time"]["busy"].as_u64().is_none_or(|busy| idle >= busy))
}

fn open(already: &[String]) -> Option<crate::adapters::Listing> {
    let since = *SINCE.get_or_init(airband_core::clock::now_ms);
    let list = listed()?;
    let sessions = list["data"].as_array()?;
    let mut tabs = std::collections::HashMap::new();
    for (_, sessions) in tabs::registrations() {
        for id in sessions { *tabs.entry(id).or_insert(0usize) += 1; }
    }
    let known: Vec<_> = already.iter().chain(tabs.keys()).cloned().collect();
    let ended = crate::lock::held(ended_offline()).clone();
    let open = on_radio_excluding(sessions, &known, since, &ended).into_iter().filter_map(|s| Some(crate::adapters::Open { agent: agent_with_tab(s["id"].as_str()?, s["location"]["directory"].as_str(), tabs.get(s["id"].as_str()?) == Some(&1)), // idle only when its own clocks say so: one with no idle time is not taken to be idle
        idle: idle(s) })).collect();
    Some(crate::adapters::Listing { open, whole: sessions.len() < PAGE })
}

/// The folders OpenCode has had sessions in, as its server lists them. Nothing when it is not running.
fn worked() -> Vec<crate::adapters::Worked> {
    get("/api/session?limit=200").map(|list| worked_of(&list)).unwrap_or_default()
}
fn worked_of(list: &Value) -> Vec<crate::adapters::Worked> {
    // one that does not say when it was last worked in is left out, never given a time made up for it
    let found = list["data"].as_array().into_iter().flatten().filter_map(|s| Some(crate::adapters::Worked { folder: s["location"]["directory"].as_str().filter(|d| !d.is_empty())?.to_string(), at: s["time"]["updated"].as_u64()? }));
    crate::adapters::newest(found)
}

/// What a session is marked as told when it is first seen, by its own clocks: on the first look, everything (it was
/// said before the tower started); later, its work if that was just said. One new since the first look whose turn
/// is already over (it began and ended between two looks, at or after `since`) is marked as never having been idle,
/// so the next look says what it answered; an older session whose turn ended before `since` is never replayed.
fn first_seen(first: bool, working: bool, busy: Option<u64>, idle: Option<u64>, since: u64) -> Clocks {
    if first || (busy.is_some() && idle >= busy && idle.is_some_and(|at| at < since)) {
        return (busy, idle);
    }
    let over = busy.is_some() && idle >= busy;
    (if working || over { busy } else { None }, if over { None } else { idle })
}

/// Watch OpenCode's server for as long as the tower runs: what its sessions are doing, what they say and
/// what they ask leave for. Which sessions there are is not this watcher's to say (`open`, which every
/// tool has). Blocks: run it on a thread of its own.
fn watch(tower: Tower) {
    // each session seen: when it was last busy and last idle, by OpenCode's own clock, as far as the tower has
    // been told. Something the tower did not take is not marked, and is told again on the next look.
    let since = *SINCE.get_or_init(airband_core::clock::now_ms);
    let mut seen: HashMap<String, Clocks> = HashMap::new();
    let asked: Arc<Mutex<crate::adapters::Asking>> = Default::default();
    crate::adapters::watching(|| service().is_some(), |first| {
        let Some(list) = listed() else { return false };
        let Some(sessions) = list["data"].as_array() else { return false };
        let send = |id: &str, cwd: Option<&str>, event: Event| (tower.event)(AgentEvent::new(agent(id, cwd), event));
        // not the ones the tower runs itself: their driver reports for them
        // the requests for leave still waiting on this look, each its own owner
        let mut waiting: std::collections::HashSet<String> = Default::default();
        let here: Vec<&Value> = current(sessions).into_iter().filter(|s| s["id"].as_str().is_some_and(|id| !(tower.holds)(id))).collect();
        for s in &here {
            let (Some(id), time) = (s["id"].as_str(), &s["time"]) else { continue };
            let (busy, idle): Clocks = (time["busy"].as_u64(), time["idle"].as_u64());
            let cwd = s["location"]["directory"].as_str();
            match seen.get(id).copied() {
                None => {
                    // what was already there when the tower started (or finished before airband watched / was
                    // ended offline) has been said already: nothing of it is said again
                    let floor = crate::lock::held(ended_offline()).get(id).copied().map_or(since, |at| since.max(at.saturating_add(1)));
                    let working = !first && busy > idle && send(id, cwd, Event::Working);
                    seen.insert(id.to_string(), first_seen(first, working, busy, idle, floor));
                }
                Some((was_busy, was_idle)) => {
                    let (mut told_busy, mut told_idle) = (was_busy, was_idle);
                    if busy > was_busy && busy > idle && send(id, cwd, Event::Working) {
                        told_busy = busy;
                    }
                    if idle > was_idle && idle >= busy {
                        // its turn is over: its newest answer is what it said, and with none it only stopped
                        let ended = get(&newest_answer_at(id)).map(|messages| newest_answer(&messages).map(|text| Event::Said { text, kind: None, turn: None }).unwrap_or(Event::Stopped { why: None, ended: None, failure: None, resets: None }));
                        if ended.is_some_and(|event| send(id, cwd, event)) {
                            (told_busy, told_idle) = (told_busy.max(busy), idle);
                        }
                    }
                    seen.insert(id.to_string(), (told_busy, told_idle));
                }
            }
            // while it is busy it may be waiting for leave
            if busy > idle {
                let requests: Vec<(String, Value)> = get(&format!("/api/session/{id}/permission")).and_then(|l| l["data"].as_array().cloned()).unwrap_or_default().into_iter().filter_map(|r| Some((r["id"].as_str()?.to_string(), r))).collect();
                waiting.extend(requests.iter().map(|(request_id, _)| request_id.clone()));
                let due: Vec<(String, Due)> = requests.into_iter().filter(|(request_id, _)| !crate::lock::held(&asked).done(request_id)).map(|(request_id, r)| (request_id, (id.to_string(), r, cwd.map(String::from)))).collect();
                crate::adapters::put_each(&asked, due, |(session, request, cwd), asked| put_to_him(session, request, cwd, asked));
                // or for his answers to its agent's questions, listed as its OpenCode lists them (a server lists
                // only one of the two kinds; the other answers nothing)
                for asks in [Asks::Request, Asks::Form] {
                    let listed: Vec<(String, Value)> = get(&asks.listed(id)).and_then(|l| l["data"].as_array().cloned()).unwrap_or_default().into_iter().filter(|w| !asks.questions(w).is_empty()).filter_map(|w| Some((w["id"].as_str()?.to_string(), w))).collect();
                    waiting.extend(listed.iter().map(|(asked_id, _)| asked_id.clone()));
                    let due: Vec<(String, DueQuestions)> = listed.into_iter().filter(|(asked_id, _)| !crate::lock::held(&asked).done(asked_id)).map(|(asked_id, w)| (asked_id, (id.to_string(), (asks, w), cwd.map(String::from)))).collect();
                    crate::adapters::put_each(&asked, due, |(session, what, cwd), asked| put_questions_to_him(session, what, cwd, asked));
                }
            }
        }
        // one that is no longer listed is forgotten here; that it has left is said by the look every tool has
        seen.retain(|id, _| here.iter().any(|s| s["id"].as_str() == Some(id.as_str())));
        // requests no longer waiting are forgotten: an answered one is kept only while it is still listed
        crate::lock::held(&asked).keep_only(|owner| waiting.contains(owner));
        true
    })
}

/// His words into that session as a turn of his own.
fn deliver(session: &str, words: &str) -> Result<(), String> {
    service().ok_or_else(|| format!("{} is not running on this computer.", tool()))?;
    match post(&format!("/api/session/{session}/prompt"), json!({ "text": words })) {
        Some(200..=299) => Ok(()),
        Some(code) => Err(format!("{} did not take it ({code}).", tool())),
        None => Err(format!("{} could not be reached.", tool())),
    }
}

/// What OpenCode's server says about one session when asked for it.
#[derive(Debug, PartialEq)]
enum SessionLookup {
    /// OpenCode is not running (no `service.json`, or a stale `service.json` whose port refuses connections).
    NotRunning,
    /// OpenCode is running and says this session does not exist anymore (404/410 or mismatched id).
    Gone,
    /// OpenCode is running and returned the session record.
    Found(Value),
    /// OpenCode answered with an unexpected error or unreadable body, or timed out.
    Unreadable,
}

fn fetch_session(svc: Option<(String, String)>, session: &str) -> SessionLookup {
    let Some((url, password)) = svc else { return SessionLookup::NotRunning };
    match client().send(Ask::get(format!("{url}/api/session/{session}")).header("authorization", auth(&password))) {
        Err(airband_io::http::Error::NotThere) => SessionLookup::NotRunning,
        Err(_) => SessionLookup::Unreadable,
        Ok(mut res) => match res.status().as_u16() {
            404 | 410 => SessionLookup::Gone,
            200..=299 => match res.body_mut().read_json::<Value>() {
                Ok(data) if data["data"]["id"] == session => SessionLookup::Found(data["data"].clone()),
                Ok(_) => SessionLookup::Gone,
                Err(_) => SessionLookup::Unreadable,
            },
            _ => SessionLookup::Unreadable,
        },
    }
}

/// Put a session away in OpenCode (its own "archive"): it keeps what was done and stops listing it as current.
/// When OpenCode is not running (including a stale `service.json`) or the session is already gone from it, and
/// no terminal tab holds it, ending succeeds so the tower drops the dead entry from his phone.
fn put_away(session: &str) -> Result<(), String> {
    put_away_at(service(), session)
}

fn put_away_at(svc: Option<(String, String)>, session: &str) -> Result<(), String> {
    match fetch_session(svc, session) {
        SessionLookup::NotRunning => {
            if !tabs::owners(session).is_empty() {
                return Err(format!("{} is not running on this computer, but the session is still open in a terminal.", tool()));
            }
            crate::lock::held(ended_offline()).insert(session.to_string(), airband_core::clock::now_ms());
            Ok(())
        }
        SessionLookup::Gone => Ok(()),
        SessionLookup::Unreadable => Err("The session could not be read.".into()),
        SessionLookup::Found(s) => {
            if put_away_already(&s) { return Ok(()); }
            if s["time"]["busy"].as_u64().is_some() && !idle(&s) {
                return Err("It is working. End it once its turn has finished.".into());
            }
            let restore = match tabs::owners(session).as_slice() {
                [] => None,
                [owner] => tabs::close(session, owner)?,
                _ => return Err("This session is open in more than one terminal.".into()),
            };
            let result = archive(session);
            if result.is_err() && let Some(restore) = restore { restore()?; }
            result
        }
    }
}

fn after_held_end(session: &str) -> Result<(), String> {
    // A separately opened terminal may have taken this chat back while its holder was ending.
    if get(&format!("/api/session/{session}")).is_some_and(|v| v["data"]["id"] == session && !put_away_already(&v["data"]) && idle(&v["data"])) && tabs::owners(session).is_empty() {
        return archive(session);
    }
    Ok(())
}

fn archive(session: &str) -> Result<(), String> {
    let (url, password) = service().ok_or_else(|| format!("{} is not running on this computer.", tool()))?;
    match client().send(Ask::patch(format!("{url}/api/session/{session}")).header("authorization", auth(&password)).json(&json!({ "archived": true }))) {
        Ok(res) if (200..300).contains(&res.status().as_u16()) => Ok(()),
        Ok(res) => Err(format!("{} did not put it away ({}).", tool(), res.status().as_u16())),
        Err(_) => Err(format!("{} could not be reached.", tool())),
    }
}

/// What a session runs with, as OpenCode's server keeps it with the session (`GET /api/session/<id>`): its
/// model as `<provider>/<model>`, the variant of it it runs (its effort; none set for the model's own, which
/// OpenCode calls [`NO_VARIANT`]), and its agent (Build, Plan, or one of his own), which is what its permissions
/// go by. Nothing said when the server cannot be asked.
fn ran(agent: &Agent) -> crate::adapters::Ran {
    get(&format!("/api/session/{}", agent.id)).map(|v| ran_of(&v["data"])).unwrap_or_default()
}

/// The variant OpenCode gives a session that has chosen none: the model's own.
const NO_VARIANT: &str = "default";

fn ran_of(session: &Value) -> crate::adapters::Ran {
    use crate::adapters::Said;
    let said = |v: &Value| v.as_str().filter(|t| !t.is_empty()).map(String::from);
    let model = &session["model"];
    crate::adapters::Ran {
        model: match (said(&model["providerID"]), said(&model["id"])) {
            (Some(provider), Some(id)) => Said::Is(format!("{provider}/{id}")),
            _ => Said::Unsaid,
        },
        effort: match said(&model["variant"]) {
            _ if model.is_null() => Said::Unsaid,
            Some(variant) if variant != NO_VARIANT => Said::Is(variant),
            _ => Said::Unset,
        },
        mode: said(&session["agent"]).map_or(Said::Unsaid, Said::Is),
    }
}

/// What OpenCode can do: be watched through its own server, list its open sessions, take his words into one and
/// put one away, and say in its own record when a turn of one held through the Agent Client Protocol is over.
/// What he is told by `airband install` when the OpenCode here is older than 2.0: its 1.x (what npm's
/// `opencode-ai` installs) writes no `service.json` for a session in its own window, so the tower never sees one,
/// and gives an agent it starts over the Agent Client Protocol no question tool. Nothing when its version cannot
/// be read, or when OpenCode is not here.
fn advice() -> Option<String> {
    let found = crate::programs::found(NAME, &crate::programs::own_path())?;
    let out = airband_io::child::command(&found).arg("--version").env(crate::vars::INTERNAL, "1").stdin(std::process::Stdio::null()).stderr(std::process::Stdio::null()).output().ok().filter(|o| o.status.success())?;
    too_old(&String::from_utf8_lossy(&out.stdout))
}

/// The same, from what `opencode --version` printed ("1.19.6", "opencode v2.4.4").
fn too_old(said: &str) -> Option<String> {
    let major: u32 = said.split_whitespace().filter_map(|w| w.trim_start_matches('v').split('.').next()?.parse().ok()).next()?;
    (major < 2).then(|| format!(
        "  OpenCode {} is too old for airband to see its sessions in their own windows, or for an agent airband starts with it to ask you questions. Install OpenCode 2 or later from https://github.com/anomalyco/opencode/releases or its own installer (npm's opencode-ai is 1.x). More: https://airband.dev/setup",
        said.split_whitespace().last().unwrap_or_default().trim_start_matches('v')
    ))
}

mod usage;

pub(crate) static ADAPTER: crate::adapters::Harness = crate::adapters::Harness {
    usage: Some(usage::read),
    watch: Some(watch),
    sessions: Some(&crate::adapters::Sessions { open, worked }),
    reach: Some(&crate::adapters::Reach { deliver, put_away: Some(put_away), after_held_end: Some(after_held_end), release_session: |a| (a.meta.get(tabs::HAS_TAB) == Some(&Value::Bool(true))).then_some(tabs::handoff) }),
    acp: Some(&crate::adapters::Acp { prepare: None, login_at_start: false, failure_in_text: None, recover: None, leave: None, record: Some(|session| Box::new(record::Record::of(session))), form_question: None }),
    ran: Some(ran),
    commands: Some(commands::commands),
    mcp: Some(commands::mcp_folder),
    advice: Some(advice),
    terminal_plugin: Some(tabs::install),
    row: <Row as airband_core::catalog::Key>::NAMES,
    ..crate::adapters::Harness::named(NAME)
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn he_is_told_to_install_opencode_2_when_the_one_here_is_1x() {
        // as `opencode --version` prints it: 1.19.6 from npm, 2.4.4 from its releases
        assert!(too_old("1.19.6\n").is_some_and(|said| said.contains("OpenCode 1.19.6 ")));
        assert_eq!(too_old("opencode v2.4.4\n"), None);
        assert_eq!(too_old("2.0.0"), None);
        assert_eq!(too_old("not a version"), None);
    }

    /// A form its question tool waits on, in the shape OpenCode 2.x's server lists it (`packages/core/src/tool/plugin/question.ts`).
    fn question_form() -> Value {
        json!({ "id": "frm_1", "sessionID": "ses_1", "title": "Questions", "metadata": { "kind": "question", "tool": { "messageID": "msg_1", "id": "call_1" } }, "fields": [
            { "key": "q0", "title": "Database", "description": "Which database?", "type": "string", "custom": true, "options": [{ "value": "pg", "label": "Postgres", "description": "…" }, { "value": "SQLite", "label": "SQLite" }] },
            { "key": "q1", "title": "Extras", "description": "Which extras?", "type": "multiselect", "custom": true, "options": [{ "value": "Redis", "label": "Redis" }] }
        ] })
    }

    fn words(said: &str) -> crate::adapters::Answered {
        crate::adapters::Answered::Words(said.into())
    }

    #[test]
    fn its_agents_questions_come_from_its_question_forms_each_with_its_answers() {
        let asked = questions_of(&question_form());
        assert_eq!(asked, [
            airband_core::agent::Asked { text: "Which database?".into(), choices: vec!["Postgres".into(), "SQLite".into()], multiple: false },
            airband_core::agent::Asked { text: "Which extras?".into(), choices: vec!["Redis".into()], multiple: true },
        ]);
        // any other form stays on OpenCode's screen
        let mut other = question_form();
        other["metadata"]["kind"] = json!("mcp");
        assert!(questions_of(&other).is_empty());
        // as does one with a field that asks nothing
        let mut blank = question_form();
        blank["fields"][1]["description"] = json!("");
        blank["fields"][1]["title"] = json!(" ");
        assert!(questions_of(&blank).is_empty());
    }

    #[test]
    fn its_1x_question_requests_are_asked_too_and_answered_a_list_for_each_question() {
        // as OpenCode 1.19 lists one (`GET /api/session/<id>/question`)
        let request = json!({ "id": "que_1", "sessionID": "ses_1", "questions": [
            { "question": "Which database?", "header": "Database", "options": [{ "label": "Postgres", "description": "…" }, { "label": "SQLite" }], "multiple": false, "custom": true },
            { "question": "", "header": "Extras", "options": [{ "label": "Redis" }], "multiple": true }
        ], "tool": { "messageID": "msg_1", "id": "call_1" } });
        assert_eq!(Asks::Request.questions(&request), [
            airband_core::agent::Asked { text: "Which database?".into(), choices: vec!["Postgres".into(), "SQLite".into()], multiple: false },
            airband_core::agent::Asked { text: "Extras".into(), choices: vec!["Redis".into()], multiple: true },
        ]);
        let (at, body) = Asks::Request.reply("ses_1", "que_1", &request, &[words("Postgres"), words("Memcached")]);
        assert_eq!((at.as_str(), body), ("/api/session/ses_1/question/que_1/reply", json!({ "answers": [["Postgres"], ["Memcached"]] })));
        // several he picked of the question that takes several go back as its list
        let (_, body) = Asks::Request.reply("ses_1", "que_1", &request, &[words("SQLite"), crate::adapters::Answered::Picked(vec!["Redis".into(), "Kafka".into()])]);
        assert_eq!(body, json!({ "answers": [["SQLite"], ["Redis", "Kafka"]] }));
        assert_eq!(Asks::Request.listed("ses_1"), "/api/session/ses_1/question");
    }

    #[test]
    fn his_answers_go_back_by_field_as_the_value_offered_or_his_own_words() {
        // an answer it offered goes back as its value; his own words as they are; a multiselect field takes a list
        assert_eq!(form_reply(&question_form(), &[words("Postgres"), words("Memcached please")]), json!({ "answer": { "q0": "pg", "q1": ["Memcached please"] } }));
        assert_eq!(form_reply(&question_form(), &[words("SQLite"), words("Redis")]), json!({ "answer": { "q0": "SQLite", "q1": ["Redis"] } }));
        // all he picked of a multiselect field, each as its value
        let mut two = question_form();
        two["fields"][1]["options"] = json!([{ "value": "redis", "label": "Redis" }, { "value": "kafka", "label": "Kafka" }]);
        assert_eq!(form_reply(&two, &[words("SQLite"), crate::adapters::Answered::Picked(vec!["Redis".into(), "Kafka".into()])]), json!({ "answer": { "q0": "SQLite", "q1": ["redis", "kafka"] } }));
    }

    /// What an OpenCode session runs with is what its server keeps with it (a real answer of `GET
    /// /api/session/<id>` from OpenCode 2.3.2 in a throwaway home): its model, its variant (none set when it
    /// runs the model's own), and its agent.
    #[test]
    fn what_an_opencode_session_runs_with_is_what_its_server_keeps_with_it() {
        use crate::adapters::{Ran, Said};
        let session: Value = serde_json::from_str(include_str!("fixtures/session.json")).unwrap();
        assert_eq!(ran_of(&session["data"]), Ran { model: Said::Is("opencode/big-pickle".into()), effort: Said::Unset, mode: Said::Is("plan".into()) });
        let mut high = session["data"].clone();
        high["model"]["variant"] = "high".into();
        assert_eq!(ran_of(&high).effort, Said::Is("high".into()));
        // a session that has not been given a model or an agent yet says neither
        assert_eq!(ran_of(&json!({ "id": "ses_1" })), Ran::default());
    }

    #[test]
    fn a_session_that_began_and_ended_between_two_looks_has_its_answer_said() {
        // on the first look, nothing already there is said again
        assert_eq!(first_seen(true, false, Some(5), Some(9), 1), (Some(5), Some(9)));
        // later, one already over at or after `since` is marked so the next look finds its turn newly ended
        let (told_busy, told_idle) = first_seen(false, false, Some(5), Some(9), 8);
        assert!(Some(9) > told_idle && told_busy == Some(5));
        // an older historical session whose turn ended before `since` is never replayed when OpenCode restarts
        assert_eq!(first_seen(false, false, Some(5), Some(9), 10), (Some(5), Some(9)));
        // one that is working was just said to be
        assert_eq!(first_seen(false, true, Some(9), Some(5), 1), (Some(9), Some(5)));
        // one that has never worked (its clock does not say) is not said to have answered
        assert_eq!(first_seen(false, false, None, Some(3), 1), (None, Some(3)));
        // a session that does not say when it was last worked in is not taken to have been worked in lately
        let listed = [json!({"id":"a","time":{}}), json!({"id":"b","time":{"updated":10}})];
        assert_eq!(on_radio(&listed, &[], 10).iter().map(|s| s["id"].as_str()).collect::<Vec<_>>(), [Some("b")]);
        // one ended while OpenCode was not running stays off the radio if OpenCode restarts with the same old timestamp,
        // and returns only if worked in again strictly after it was ended
        let ended = HashMap::from([("b".into(), 10)]);
        assert!(on_radio_excluding(&listed, &[], 5, &ended).is_empty());
        let newer = [json!({"id":"b","time":{"updated":11}})];
        assert_eq!(on_radio_excluding(&newer, &[], 5, &ended).iter().map(|s| s["id"].as_str()).collect::<Vec<_>>(), [Some("b")]);
    }

    #[test]
    fn ending_a_stale_or_missing_opencode_session_succeeds_without_locking_it_on_the_phone() {
        use std::io::{Read, Write};
        use std::net::TcpListener;

        let serve_once = |status: &str, body: &str| {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let port = listener.local_addr().unwrap().port();
            let resp = format!("HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
            std::thread::spawn(move || {
                if let Ok((mut stream, _)) = listener.accept() {
                    let mut buf = [0u8; 1024];
                    let _ = stream.read(&mut buf);
                    let _ = stream.write_all(resp.as_bytes());
                }
            });
            (format!("http://127.0.0.1:{port}"), "pw".to_string())
        };

        // 1. OpenCode not running at all (no service.json) -> drops cleanly
        assert_eq!(put_away_at(None, "ses_offline_1"), Ok(()));
        assert!(crate::lock::held(ended_offline()).remove("ses_offline_1").is_some());

        // 2. Stale service.json pointing at a dead localhost port (connection refused) -> drops cleanly
        let dead = TcpListener::bind("127.0.0.1:0").unwrap();
        let dead_port = dead.local_addr().unwrap().port();
        drop(dead);
        assert_eq!(put_away_at(Some((format!("http://127.0.0.1:{dead_port}"), "pw".into())), "ses_stale_1"), Ok(()));
        assert!(crate::lock::held(ended_offline()).remove("ses_stale_1").is_some());

        // 3. OpenCode running, session deleted (404) -> drops cleanly
        assert_eq!(put_away_at(Some(serve_once("404 Not Found", r#"{"error":"not found"}"#)), "ses_gone_1"), Ok(()));

        // 4. OpenCode running, server returns 500 -> stays honest error
        assert_eq!(put_away_at(Some(serve_once("500 Internal Server Error", "{}")), "ses_err_1"), Err("The session could not be read.".into()));

        // 5. OpenCode running, session is busy -> still refuses to end while working
        let busy = r#"{"data":{"id":"ses_busy_1","time":{"busy":20,"idle":10}}}"#;
        assert_eq!(put_away_at(Some(serve_once("200 OK", busy)), "ses_busy_1"), Err("It is working. End it once its turn has finished.".into()));
    }

    #[test]
    fn a_folder_that_does_not_say_when_it_was_worked_in_is_left_out() {
        let list: Value = serde_json::from_str(r#"{"data":[{"location":{"directory":"/w/a"},"time":{}},{"location":{"directory":"/w/b"},"time":{"updated":7}}]}"#).unwrap();
        let worked = worked_of(&list);
        assert_eq!(worked.iter().map(|w| (w.folder.as_str(), w.at)).collect::<Vec<_>>(), [("/w/b", 7)]);
    }
    use serde_json::json;

    #[test]
    fn an_answer_is_its_words_without_its_thinking() {
        // as OpenCode 2.3.2's server answers newest_answer_at (checked against a real one)
        let messages = json!({ "data": [
            { "type": "assistant", "content": [{ "type": "reasoning", "text": "He wants one word." }, { "type": "text", "text": " queued " }] },
        ], "cursor": { "previous": "p", "next": "n" } });
        assert_eq!(newest_answer(&messages).as_deref(), Some("queued"));
        assert_eq!(newest_answer_at("ses_1"), "/api/session/ses_1/message?limit=1&order=desc&type=assistant");
        assert_eq!(newest_answer(&json!({ "data": [{ "type": "user", "text": "hello" }] })), None);
        // his words go to the session through OpenCode's server
        assert_eq!(agent("ses_1", Some("/x/shop")).deliver, Some(Deliver::Harness { name: "opencode".into(), session: "ses_1".into() }));
    }

    #[test]
    fn the_sessions_on_the_radio_are_the_ones_worked_in_while_airband_watched_or_on_it_already_and_not_put_away_and_each_folder_is_listed_once() {
        let hour = 3600 * 1000;
        let sessions = json!({ "data": [
            { "id": "ses_new", "time": { "updated": 10 * hour }, "location": { "directory": "/x/shop" } },
            { "id": "ses_older", "time": { "updated": 9 * hour }, "location": { "directory": "/x/shop" } },
            { "id": "ses_quiet", "time": { "updated": 7 * hour }, "location": { "directory": "/x/garden" } },
            { "id": "ses_away", "time": { "updated": 10 * hour, "archived": 10 * hour }, "location": { "directory": "/x/once" } },
        ] });
        // airband first looked at 9 o'clock: what changed since is on the radio, and what was there already stays
        // however long ago it was worked in; one put away is not, whatever else is said of it
        let ids: Vec<&str> = on_radio(sessions["data"].as_array().unwrap(), &["ses_quiet".into(), "ses_away".into()], 9 * hour).iter().filter_map(|s| s["id"].as_str()).collect();
        assert_eq!(ids, ["ses_new", "ses_older", "ses_quiet"]);
        let ids: Vec<&str> = on_radio(sessions["data"].as_array().unwrap(), &[], 10 * hour + 1).iter().filter_map(|s| s["id"].as_str()).collect();
        assert!(ids.is_empty(), "nothing worked in before airband looked is put on the radio: {ids:?}");
        // where it has worked: every folder, by its latest session, whether or not that one is still on the radio
        let mut worked = worked_of(&sessions);
        worked.sort_by(|a, b| a.folder.cmp(&b.folder));
        assert_eq!(worked, [crate::adapters::Worked { folder: "/x/garden".into(), at: 7 * hour }, crate::adapters::Worked { folder: "/x/once".into(), at: 10 * hour }, crate::adapters::Worked { folder: "/x/shop".into(), at: 10 * hour }]);
    }

    #[test]
    fn a_request_for_leave_is_put_as_what_will_run() {
        // as OpenCode 2.3.2 lists one
        let request = json!({ "id": "per_1", "sessionID": "ses_1", "action": "shell", "resources": ["echo airband-probe"], "save": ["echo *"], "source": { "type": "tool", "messageID": "msg_1", "id": "call_1" } });
        let ask = leave(&request, Some("/x/shop")).unwrap();
        assert_eq!((ask.what.as_str(), ask.agent.id.as_str()), ("run `echo airband-probe`", "ses_1"));
        assert!(ask.detail.starts_with("shell\n") && ask.detail.contains("echo airband-probe"));
        assert_eq!(leave(&json!({ "id": "per_2", "sessionID": "ses_1", "action": "edit", "resources": ["src/a.rs", "src/b.rs"] }), None).unwrap().what, "edit: src/a.rs, src/b.rs");
        // naming nothing, it is put in its own word, with nothing made up around it
        assert_eq!(leave(&json!({ "id": "per_3", "sessionID": "ses_1", "action": "webfetch", "resources": [] }), None).unwrap().what, "webfetch");
    }
}

#[cfg(test)]
mod golden;
#[cfg(test)]
mod row;
