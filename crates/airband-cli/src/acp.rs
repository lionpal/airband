//! The driver for a coding agent that speaks the Agent Client Protocol, inside its holder (`hold.rs`).
//!
//! The Agent Client Protocol (agentclientprotocol.com) is how an editor drives a coding agent it started:
//! JSON-RPC over the agent's standard input and output. Many agents speak it, some themselves and some
//! through an adapter. So this one driver stands for all of them, and a tool that
//! speaks it is a row: `held: { by: acp, program: […] }` (`catalog/tools/`).
//!
//! Each thing he says becomes a prompt, which the agent takes as a turn of his own; what he says while it
//! works waits here, in order. What the agent says and does goes to the tower as the same events any other
//! tool sends, under the id the tower gave it. Its requests for leave are put to him. Every turn ends with a
//! report: what it said, or that it stopped.
//!
//! A turn is over when the protocol's answer to its prompt comes, except for a tool whose protocol server can
//! end a turn before what it was given has run, and which writes down itself when each turn is over and what
//! it said (`adapters::AcpRecord`): its turns are over when that record says so. The record's files are watched,
//! and the record read again each time one changes; his next words wait until then.
//!
//! What a session can be set to is the agent's to say. It lists its settings when the session opens
//! (`configOptions`), each with the protocol's own word for what kind of setting it is (`category`): `model`
//! is what it runs on and `thought_level` how hard it thinks. Those two lists go to the tower as they are
//! (`hold::State::Ready`), and the model and effort he asked for are set from them before the agent is said
//! to be there.
//!
//! What it says can carry more than words: the protocol's content blocks (agentclientprotocol.com/protocol/content)
//! of `image` (the picture's bytes), `resource_link` (a file by its address) and `resource` (a file's contents)
//! in its `agent_message_chunk`s. Each is sent to him as `send_to_user` sends a file (`tower/sent.rs`), and goes
//! with what the turn says.
#![expect(clippy::disallowed_macros, reason = "speaks another tool's JSON-RPC protocol")]
use crate::adapters;
use crate::hold::{Held, Msg, Tell};
use airband_core::agent::{Agent, AgentEvent, Deliver, Event};
use airband_core::tools::{Choice, Offers};
use serde_json::{Value, json};
use std::collections::VecDeque;
use std::time::Duration;

/// How long the agent is given to answer one of the requests that open a session. A program fetched on first
/// use takes a while.
const OPENING: Duration = Duration::from_secs(120);

/// What he asked a new agent to be set to, in his own words for it: a name the agent lists, or its id.
#[derive(Default)]
pub(crate) struct Asked {
    pub(crate) model: Option<String>,
    pub(crate) effort: Option<String>,
}

/// The protocol's words for the two kinds of setting airband sets (a setting's `category`).
const MODEL: &str = "model";
const EFFORT: &str = "thought_level";

/// One of the settings a session lists, by the protocol's word for its kind: its id, the value it has now,
/// and the values it can be given (listed flat, or in named groups).
struct Setting {
    id: String,
    now: Option<String>,
    choices: Vec<Choice>,
}
fn setting(options: &Value, category: &str) -> Option<Setting> {
    let o = options.as_array()?.iter().find(|o| o["category"] == category && o["type"] == "select")?;
    let choice = |c: &Value| Some(Choice { id: c["value"].as_str()?.to_string(), name: c["name"].as_str().unwrap_or_default().to_string() });
    let choices = o["options"].as_array().map(|list| list.iter().flat_map(|c| match c["options"].as_array() {
        Some(group) => group.iter().filter_map(choice).collect::<Vec<_>>(),
        None => choice(c).into_iter().collect(),
    }).collect()).unwrap_or_default();
    Some(Setting { id: o["id"].as_str()?.to_string(), now: o["currentValue"].as_str().map(String::from), choices })
}

/// Every setting a session lists that is one of the protocol's kinds, by that kind (`category`), as the holder
/// tells the tower; and its mode, for an agent that lists its modes alone (`modes`) and no setting of that kind.
fn held_settings(options: &Value, modes: &Value) -> Vec<crate::hold::HeldSetting> {
    let mut all: Vec<crate::hold::HeldSetting> = options.as_array().into_iter().flatten().filter_map(|o| o["category"].as_str()).filter_map(|category| setting(options, category).map(|s| crate::hold::HeldSetting { id: category.to_string(), now: s.now, choices: s.choices })).collect();
    all.dedup_by(|a, b| a.id == b.id);
    if !all.iter().any(|s| s.id == MODE)
        && let Some(listed) = modes["availableModes"].as_array()
    {
        let choices = listed.iter().filter_map(|m| Some(Choice { id: m["id"].as_str()?.to_string(), name: m["name"].as_str().unwrap_or_default().to_string() })).collect();
        all.push(crate::hold::HeldSetting { id: MODE.into(), now: modes["currentModeId"].as_str().map(String::from), choices });
    }
    all
}
/// The protocol's word for a session's mode, which an agent may list as a setting or alone.
const MODE: &str = "mode";

/// What a session's settings say it can be set to: its models, efforts, other ACP categories (such as
/// `collaboration_mode` and `speed`), and what each opened with.
fn offers(options: &Value, modes: &Value) -> Offers {
    let mut models = Vec::new();
    let mut efforts = Vec::new();
    let mut opens_with = std::collections::BTreeMap::new();
    let mut other = std::collections::BTreeMap::new();
    for s in held_settings(options, modes) {
        match s.id.as_str() {
            MODEL => {
                models = s.choices;
                if let Some(now) = s.now {
                    opens_with.insert("model".to_string(), now);
                }
            }
            EFFORT => {
                efforts = s.choices;
                if let Some(now) = s.now {
                    opens_with.insert("effort".to_string(), now);
                }
            }
            category => {
                if let Some(now) = s.now {
                    opens_with.insert(category.to_string(), now);
                }
                if !s.choices.is_empty() {
                    other.insert(category.to_string(), s.choices);
                }
            }
        }
    }
    Offers { models, efforts, opens_with, other }
}

/// Add choices revealed after changing a session's model (such as speed tiers only offered on some models)
/// without overwriting what a fresh session opened with.
fn merge_offers(into: &mut Offers, from: Offers) {
    for (have, said) in [(&mut into.models, from.models), (&mut into.efforts, from.efforts)] {
        for choice in said {
            if !have.iter().any(|h| h.id == choice.id) {
                have.push(choice);
            }
        }
    }
    for (category, said) in from.other {
        let have = into.other.entry(category).or_default();
        for choice in said {
            if !have.iter().any(|h| h.id == choice.id) {
                have.push(choice);
            }
        }
    }
}

/// What he asked for that the agent does not have: the setting, and the agent's own ids for what it can be.
fn no_such(setting: crate::hold::SettingKind, said: &str, has: Option<&Setting>) -> crate::hold::NoSuch {
    crate::hold::NoSuch { setting, asked: said.to_string(), can_be: has.map(|s| s.choices.iter().map(|c| c.id.clone()).collect()).unwrap_or_default() }
}

/// Open a session (a new one, or `session` carried on), set it to what he asked for, say the agent is ready,
/// and drive it until it ends. An error is the agent never having started.
pub(crate) fn run(held: &Held, session: Option<String>, mode: Option<&str>, asked: Asked, _child: &std::process::Child) -> Result<(), crate::hold::NotStarted> {
    #[cfg(windows)]
    let startup = adapters::slow_opening(&held.harness).then(|| crate::win::opening_priority(_child));
    let mut opening = Opening { held, early: VecDeque::new(), commands: None };
    let (session, made) = opening.open(session, mode)?;
    // If a tool filters inherited variables, its MCP server and shell commands still
    // descend from this session's holder. The tower can resolve that process on the roster.
    let me = airband_core::agent::Agent { pid: Some(std::process::id()), cwd: Some(held.cwd.clone()), deliver: Some(Deliver::Held), ..crate::adapters::agent_with(held.id.clone(), held.harness.clone()) };
    // What it can be set to, as it opens. Then what he asked for, merging any choices revealed for that model.
    let modes = made["modes"].clone();
    let mut offered = offers(&made["configOptions"], &modes);
    let settings = opening.set_asked(&session, made["configOptions"].clone(), &asked)?;
    merge_offers(&mut offered, offers(&settings, &modes));
    #[cfg(windows)]
    drop(startup);
    held.ready(Some(session.clone()), offered);
    held.settings(held_settings(&settings, &modes));
    post(&me, Event::Checkin);
    if let Some(commands) = opening.commands.take() {
        post(&me, Event::Commands { list: listed(&commands) });
    }
    // what it runs on, where the agent says: its own id for the model in use, and for how hard it thinks
    let now = |category| setting(&settings, category).and_then(|s| s.now);
    if let Some(model) = now(MODEL) {
        post(&me, Event::Model { name: model, effort: now(EFFORT) });
    }
    drive(held, &session, &me, opening.early, Settings { options: settings, modes });
    post(&me, Event::Signoff);
    Ok(())
}

/// Open a new session only to say what it can be set to, and the values it opened with: printed as one line of
/// JSON (`crate::hold::Menu`). Nothing is said in it, and it ends when its holder does.
pub(crate) fn menu(held: &Held) -> Result<(), String> {
    use std::io::Write;
    let mut opening = Opening { held, early: VecDeque::new(), commands: None };
    let (_, made) = opening.open(None, None)?;
    let options = &made["configOptions"];
    let menu = crate::hold::Menu { offers: offers(options, &made["modes"]), settings: held_settings(options, &made["modes"]) };
    let line = serde_json::to_string(&menu).map_err(|e| e.to_string())?;
    writeln!(std::io::stdout(), "{line}").map_err(|e| e.to_string())
}

/// Tell the tower what the agent did.
fn post(me: &Agent, event: Event) {
    adapters::post(&AgentEvent::new(me.clone(), event));
}

fn send(held: &Held, message: Value) {
    held.write(&message.to_string());
}

/// The agent while it opens: the answers to this driver's own requests are waited for, and what he says
/// meanwhile is kept for when it is ready.
struct Opening<'a> {
    held: &'a Held,
    early: VecDeque<Tell>,
    /// The commands the session listed while it opened, the latest list.
    commands: Option<Value>,
}

impl Opening<'_> {
    /// The answer to one of this driver's own requests.
    fn answer_to(&mut self, wanted: u64) -> Result<Value, String> {
        // On Windows this tool runs several Git commands before it answers.
        // Give those a bounded window even on a busy computer.
        let slow_start = adapters::slow_opening(&self.held.harness);
        let within = if slow_start { Duration::from_secs(240) } else { OPENING };
        loop {
            match self.held.rx.recv_timeout(within) {
                Ok(Msg::Out(line)) => {
                    let Ok(v) = serde_json::from_str::<Value>(&line) else { continue };
                    if v["id"].as_u64() == Some(wanted) && v.get("method").is_none() {
                        return match v.get("error") {
                            Some(e) if needs_login(e) => Err(crate::hold::SIGN_IN.into()),
                            Some(e) => Err(e["message"].as_str().unwrap_or("the agent refused").to_string()),
                            None => Ok(v["result"].clone()),
                        };
                    }
                    // what it replays of an old session while loading it is not news; what it takes as a command is
                    // kept for when it is ready
                    if v["method"] == "session/update" && v["params"]["update"]["sessionUpdate"] == "available_commands_update" {
                        self.commands = Some(v["params"]["update"]["availableCommands"].clone());
                    }
                }
                // The tower has given up on this launch. Do not finish opening
                // the session and briefly put it on the roster after a retry.
                Ok(Msg::Tell(Tell::End)) => return Err("the start was cancelled".into()),
                Ok(Msg::Tell(tell)) => self.early.push_back(tell),
                // nothing is changed while it opens
                Ok(Msg::Set(_, _, reply)) => {
                    reply.send(crate::hold::Answer::NotSet { why: crate::hold::NotSet::NotNow }).ok();
                }
                // nothing is watched while it opens
                Ok(Msg::Changed) => {}
                Ok(Msg::Gone) | Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => return Err(self.held.why("it ended before it had started")),
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => return Err(self.held.why(if slow_start { "it did not answer in four minutes" } else { "it did not answer in two minutes" })),
            }
        }
    }

    /// The session opened, or carried on, and in the mode its launcher asks for: its id, and what the agent
    /// answered on opening it.
    fn open(&mut self, session: Option<String>, mode: Option<&str>) -> Result<(String, Value), String> {
        let held = self.held;
        send(held, json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": 1, "clientCapabilities": { "fs": { "readTextFile": false, "writeTextFile": false }, "terminal": false, "elicitation": { "form": {} } }, "clientInfo": { "name": "airband", "version": env!("CARGO_PKG_VERSION") } } }));
        let about = self.answer_to(1)?;
        let (session, made) = match session {
            // carried on, or not at all: a new session under an old agent's name would be a different agent
            Some(session) => {
                if about["agentCapabilities"]["loadSession"] != true {
                    return Err("this agent cannot carry a session on".into());
                }
                send(held, json!({ "jsonrpc": "2.0", "id": 2, "method": "session/load", "params": { "sessionId": session, "cwd": held.cwd, "mcpServers": [] } }));
                let loaded = self.answer_to(2).map_err(|e| if e == crate::hold::SIGN_IN { e } else { format!("its session could not be carried on: {e}") })?;
                check_loaded(&session, &loaded)?;
                (session, loaded)
            }
            None => {
                send(held, json!({ "jsonrpc": "2.0", "id": 3, "method": "session/new", "params": { "cwd": held.cwd, "mcpServers": [] } }));
                let made = self.answer_to(3)?;
                (made["sessionId"].as_str().ok_or("the agent opened no session")?.to_string(), made)
            }
        };
        // the mode its launcher asks for, when the agent does not open in it: refused, it is not an agent he asked for
        if let Some(mode) = mode.filter(|m| made["modes"]["currentModeId"] != **m) {
            send(held, json!({ "jsonrpc": "2.0", "id": 4, "method": "session/set_mode", "params": { "sessionId": session, "modeId": mode } }));
            self.answer_to(4).map_err(|e| if e == crate::hold::SIGN_IN { e } else { format!("it would not be put in its \"{mode}\" mode: {e}") })?;
        }
        Ok((session, made))
    }

    /// What he asked for, the model first: which efforts there are can depend on it, and the agent lists its
    /// settings again after each change. One it does not have is not left out and the agent started without
    /// it. Gives its settings as they now are.
    fn set_asked(&mut self, session: &str, mut settings: Value, asked: &Asked) -> Result<Value, crate::hold::NotStarted> {
        use crate::hold::SettingKind;
        for (category, kind, said, request) in [(MODEL, SettingKind::Model, &asked.model, 5), (EFFORT, SettingKind::Effort, &asked.effort, 6)] {
            let Some(said) = said else { continue };
            let has = setting(&settings, category);
            let (Some(s), Some(choice)) = (has.as_ref(), has.as_ref().and_then(|s| s.choices.iter().find(|c| c.id == *said || c.name == *said))) else {
                return Err(crate::hold::NotStarted::NoSuch(no_such(kind, said, has.as_ref())));
            };
            if s.now.as_deref() != Some(choice.id.as_str()) {
                send(self.held, json!({ "jsonrpc": "2.0", "id": request, "method": "session/set_config_option", "params": { "sessionId": session, "configId": s.id, "value": choice.id } }));
                let set = self.answer_to(request).map_err(|e| if e == crate::hold::SIGN_IN { e } else { format!("it would not be set to {}: {e}", choice.id) })?;
                if !set["configOptions"].is_array() {
                    return Err(format!("it did not say whether it was set to {}", choice.id).into());
                }
                settings = set["configOptions"].clone();
            }
        }
        Ok(settings)
    }
}

/// What he is told when an agent ended with `n` of his messages still waiting for it.
fn never_reached(n: usize) -> String {
    if n == 1 { "It ended before your last message reached it.".into() } else { format!("It ended before your last {n} messages reached it.") }
}

/// The record a held agent's tool keeps of its session's turns, and the watch on its files that says when it
/// may have moved on ([`Msg::Changed`]).
struct Record {
    of: Box<dyn adapters::AcpRecord>,
    _watch: notify::RecommendedWatcher,
}

impl Record {
    /// The record of this session, for a tool that keeps one its turns are read by. Nothing for any other tool,
    /// and nothing when its files cannot be watched: then its turns are over when the protocol says.
    fn of(held: &Held, me: &Agent, session: &str) -> Option<Record> {
        use notify::Watcher;
        let of = adapters::acp_record(&me.harness, session)?;
        let tx = held.tx.clone();
        let watched = notify::recommended_watcher(move |change: notify::Result<notify::Event>| {
            if change.is_ok() {
                tx.send(Msg::Changed).ok();
            }
        })
        .and_then(|mut watch| of.files().iter().try_for_each(|file| watch.watch(file, notify::RecursiveMode::NonRecursive)).map(|()| watch));
        match watched {
            Ok(watch) => Some(Record { of, _watch: watch }),
            Err(e) => {
                eprintln!("airband: the record of {}'s turns cannot be watched ({e}); its turns end when its protocol says", me.harness);
                None
            }
        }
    }
}

/// A turn the protocol has ended that its tool's record does not yet say is over: where the record stood as it
/// began, and how the protocol ended it.
struct Ending {
    mark: u64,
    by_protocol: Event,
}

/// How a turn ended, once its tool's record says it is over: what the agent said through the protocol, or with
/// nothing said there what its record says it wrote, or how the protocol ended it.
fn ended(by_protocol: Event, recorded: String) -> Event {
    match (by_protocol, recorded.trim()) {
        (said @ Event::Said { .. }, _) => said,
        (stop @ Event::Stopped { ended: Some(_), .. }, _) => stop,
        (stopped, "") => stopped,
        (_, text) => Event::Said { text: text.to_string(), kind: None, turn: None },
    }
}

/// A session's settings as it last listed them: its settings of the protocol's kinds, and its modes.
struct Settings {
    options: Value,
    modes: Value,
}

impl Settings {
    /// What it runs on and how hard it thinks, by the agent's own ids.
    fn model(&self) -> (Option<String>, Option<String>) {
        let now = |category| setting(&self.options, category).and_then(|s| s.now);
        (now(MODEL), now(EFFORT))
    }
    /// The settings are as the agent now says: the tower is told, and the roster's model when that moved.
    fn moved(&mut self, held: &Held, me: &Agent, options: Option<&Value>, mode: Option<&str>) {
        let before = self.model();
        if let Some(options) = options.filter(|o| o.is_array()) {
            self.options = options.clone();
        }
        if let Some(mode) = mode {
            self.modes["currentModeId"] = Value::String(mode.to_string());
        }
        held.settings(held_settings(&self.options, &self.modes));
        if let (after @ (Some(_), _), true) = (self.model(), self.model() != before) {
            post(me, Event::Model { name: after.0.unwrap_or_default(), effort: after.1 });
        }
    }
}

/// Change one setting, by the protocol's word for its kind: the request it went as, or why it was not made.
fn set(held: &Held, session: &str, settings: &Settings, category: &str, value: &str, request: u64) -> Result<(), crate::hold::NotSet> {
    use crate::hold::NotSet;
    let listed = held_settings(&settings.options, &settings.modes);
    let s = listed.iter().find(|s| s.id == category).ok_or(NotSet::NoSuchSetting)?;
    if !s.choices.iter().any(|c| c.id == value) {
        return Err(NotSet::NoSuchValue);
    }
    match setting(&settings.options, category) {
        Some(option) => send(held, json!({ "jsonrpc": "2.0", "id": request, "method": "session/set_config_option", "params": { "sessionId": session, "configId": option.id, "value": value } })),
        // a mode it lists alone
        None => send(held, json!({ "jsonrpc": "2.0", "id": request, "method": "session/set_mode", "params": { "sessionId": session, "modeId": value } })),
    }
    Ok(())
}

/// Keep the original words and receipt only until the tool shows it has begun this turn.
/// A rejected prompt may be tried again. One that has started work must never be replayed.
#[derive(Debug, PartialEq, Eq)]
struct Prompt {
    text: String,
    receipt: String,
    attempt: u8,
}

impl Prompt {
    fn new(text: String, receipt: String) -> Self {
        Self { text, receipt, attempt: 1 }
    }

    fn accepted_with(pending: &mut Option<Self>, me: &Agent, emit: &mut impl FnMut(&Agent, Event)) {
        if let Some(prompt) = pending.take() {
            if prompt.attempt > 1 {
                emit(me, Event::Activity { commentary: false, text: String::new() });
            }
            emit(me, Event::Took { receipt: prompt.receipt });
        }
    }
}

/// An agent can change its title or settings without taking a prompt. Only work
/// on the open session counts, not a child's updates or an echo of the user's words.
fn began_turn(update: &Value) -> bool {
    matches!(update["sessionUpdate"].as_str(), Some("agent_message_chunk" | "agent_thought_chunk" | "tool_call" | "plan"))
}

/// How long to wait before retrying `session/cancel`, and how long before giving up on a hung cancel.
const STOP_RETRY: Duration = Duration::from_secs(8);
const STOP_TIMEOUT: Duration = Duration::from_secs(20);
/// How long an unconfirmed prompt may stay completely silent (zero updates, zero response) before the driver
/// cancels the stuck turn so the agent stops appearing to work forever.
const UNCONFIRMED_TIMEOUT: Duration = Duration::from_secs(120);

/// Notice posted when an ACP server stays completely silent after receiving a prompt.
pub(crate) const UNCONFIRMED_WHY: &str = "The agent did not start responding within two minutes, so the stuck turn was cancelled. Send your message again, or restart the chat if it keeps happening.";
/// Notice posted when an ACP server ignores `session/cancel` past [`STOP_TIMEOUT`].
pub(crate) const CANCEL_STUCK_WHY: &str = "The agent did not respond to Stop, so its turn was ended and its connection reset.";

#[derive(Clone, Copy)]
struct DriveTimeouts {
    stop_retry: Duration,
    stop_timeout: Duration,
    unconfirmed: Duration,
}

impl Default for DriveTimeouts {
    fn default() -> Self {
        Self { stop_retry: STOP_RETRY, stop_timeout: STOP_TIMEOUT, unconfirmed: UNCONFIRMED_TIMEOUT }
    }
}

#[derive(Clone, Copy)]
struct CancelWait {
    deadline: std::time::Instant,
    retried: bool,
}

/// Drive the open session until it ends: one prompt at a time, what he says while it works waiting here in the
/// order he said it.
fn drive(held: &Held, session: &str, me: &Agent, early: VecDeque<Tell>, settings: Settings) {
    drive_with(held, session, me, early, settings, DriveTimeouts::default(), post);
}

fn drive_with(
    held: &Held,
    session: &str,
    me: &Agent,
    early: VecDeque<Tell>,
    mut settings: Settings,
    timeouts: DriveTimeouts,
    mut emit: impl FnMut(&Agent, Event),
) {
    // changes asked and not yet answered: the request, the kind and value, and where the answer goes
    let mut changing: Vec<(u64, String, String, std::sync::mpsc::Sender<crate::hold::Answer>)> = Vec::new();
    let (mut waiting, mut running, mut in_flight, mut retry_at, mut said, mut subagents, mut next_id) =
        (VecDeque::<Prompt>::new(), None::<u64>, None::<Prompt>, None::<std::time::Instant>, Words::default(), Subagents::default(), 10u64);
    let mut early: VecDeque<Msg> = early.into_iter().map(Msg::Tell).collect();
    let record = Record::of(held, me, session);
    // where the record stood as the running turn began, and a turn ended by the protocol and not yet by the record
    let (mut mark, mut ending) = (None::<u64>, None::<Ending>);
    let (mut cancel_wait, mut unconfirmed_deadline, mut unconfirmed_timed_out, mut wedged) = (None::<CancelWait>, None::<std::time::Instant>, false, false);
    loop {
        let next_deadline = [
            retry_at.filter(|_| running.is_none() && ending.is_none()),
            cancel_wait.map(|c| c.deadline).filter(|_| running.is_some() || ending.is_some()),
            unconfirmed_deadline.filter(|_| running.is_some() && in_flight.is_some() && cancel_wait.is_none()),
        ]
        .into_iter()
        .flatten()
        .min();
        let msg = match early.pop_front() {
            Some(msg) => msg,
            None => match next_deadline {
                Some(when) => match held.rx.recv_timeout(when.saturating_duration_since(std::time::Instant::now())) {
                    Ok(msg) => msg,
                    Err(std::sync::mpsc::RecvTimeoutError::Timeout) => Msg::Changed,
                    Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => Msg::Gone,
                },
                // nothing more can come: as if the program had gone
                None => held.rx.recv().unwrap_or(Msg::Gone),
            },
        };
        match msg {
            Msg::Tell(Tell::Say(text, receipt)) => waiting.push_back(Prompt::new(text, receipt)),
            Msg::Tell(Tell::Set { .. }) => {}
            Msg::Set(category, value, reply) => {
                next_id += 1;
                match set(held, session, &settings, &category, &value, next_id) {
                    Ok(()) => changing.push((next_id, category, value, reply)),
                    Err(why) => {
                        reply.send(crate::hold::Answer::NotSet { why }).ok();
                    }
                }
            }
            Msg::Tell(stop @ (Tell::Stop | Tell::SendNow)) => {
                if matches!(stop, Tell::SendNow) {
                    // There is no work to interrupt during a busy retry. The tower
                    // sends the next words behind it, in the order he said them.
                    if retry_at.is_some() || in_flight.as_ref().is_some_and(|p| p.attempt > 1) {
                        continue;
                    }
                } else {
                    // A late busy response must not requeue the prompt he explicitly stopped.
                    in_flight = None;
                    unconfirmed_deadline = None;
                    unconfirmed_timed_out = false;
                }
                if cancel_retry(&mut retry_at, &mut waiting) {
                    emit(me, cut_short(&mut said));
                } else if running.is_some() || ending.is_some() {
                    send(held, json!({ "jsonrpc": "2.0", "method": "session/cancel", "params": { "sessionId": session } }));
                    if cancel_wait.is_none() {
                        cancel_wait = Some(CancelWait { deadline: std::time::Instant::now() + timeouts.stop_retry, retried: false });
                    }
                } else {
                    // Already idle when Stop/SendNow arrived: report Interrupted so the tower clears `interrupting`.
                    emit(me, interrupted());
                }
            }
            Msg::Tell(Tell::End) => {
                // ended in the middle of a turn: what it had said of it so far is what it said, and with
                // nothing said it stopped; neither is lost
                subagents.clear();
                if running.is_some() {
                    emit(me, cut_short(&mut said));
                } else if let Some(ending) = ending.take() {
                    emit(me, ending.by_protocol);
                }
                held.close_input();
                break;
            }
            Msg::Out(line) => {
                let Ok(v) = serde_json::from_str::<Value>(&line) else { continue };
                match (v["method"].as_str(), v["id"].clone()) {
                    // it lists its settings anew, or says its mode moved
                    (Some("session/update"), _) if v["params"]["update"]["sessionUpdate"] == "config_option_update" => settings.moved(held, me, Some(&v["params"]["update"]["configOptions"]), None),
                    (Some("session/update"), _) if v["params"]["update"]["sessionUpdate"] == "current_mode_update" => settings.moved(held, me, None, v["params"]["update"]["currentModeId"].as_str()),
                    (Some("session/update"), _) => {
                        let update_session = v["params"]["sessionId"].as_str();
                        let update = &v["params"]["update"];
                        for ev in subagents.apply(session, update_session, update) {
                            emit(me, ev);
                        }
                        if update_session.is_none_or(|sid| sid == session) {
                            if began_turn(update) {
                                Prompt::accepted_with(&mut in_flight, me, &mut emit);
                                unconfirmed_deadline = None;
                            } else if in_flight.is_some() && unconfirmed_deadline.is_some() {
                                // Any session update from this session shows the ACP server is still alive.
                                unconfirmed_deadline = Some(std::time::Instant::now() + timeouts.unconfirmed);
                            }
                            on_update_with(update, &mut said, me, &mut emit);
                        }
                    }
                    // the answer to a change: taken, with its settings as they now are, or refused (its own words
                    // for why are not kept)
                    (None, done) if changing.iter().any(|c| Some(c.0) == done.as_u64()) => {
                        let i = changing.iter().position(|c| Some(c.0) == done.as_u64()).expect("found above");
                        let (_, category, value, reply) = changing.remove(i);
                        let answer = if v.get("error").is_some() {
                            crate::hold::Answer::NotSet { why: crate::hold::NotSet::ToolRefused }
                        } else {
                            let listed = &v["result"]["configOptions"];
                            match (listed.is_array(), setting(&settings.options, &category).is_some()) {
                                (true, _) => settings.moved(held, me, Some(listed), None),
                                // a mode it lists alone is the one it was set to
                                (false, false) => settings.moved(held, me, None, Some(&value)),
                                // a setting it did not list again is as it was asked
                                (false, true) => {
                                    let mut options = settings.options.clone();
                                    if let Some(o) = options.as_array_mut().and_then(|all| all.iter_mut().find(|o| o["category"] == category.as_str())) {
                                        o["currentValue"] = Value::String(value);
                                    }
                                    settings.moved(held, me, Some(&options), None)
                                }
                            }
                            crate::hold::Answer::Taken
                        };
                        reply.send(answer).ok();
                    }
                    // it asks leave to do something: he is asked, and his answer picks one of the choices it gave
                    (Some("session/request_permission"), request) if !request.is_null() => {
                        Prompt::accepted_with(&mut in_flight, me, &mut emit);
                        unconfirmed_deadline = None;
                        ask_leave(held, v["params"].clone(), request, me.clone());
                    }
                    // it asks him questions (a form): each is put to him on its own, and his answers go back together
                    (Some("elicitation/create"), request) if !request.is_null() => {
                        Prompt::accepted_with(&mut in_flight, me, &mut emit);
                        unconfirmed_deadline = None;
                        ask_form(held, v["params"].clone(), request, me.clone());
                    }
                    // anything else it asks of its client is something this one said it does not do
                    (Some(_), request) if !request.is_null() => send(held, json!({ "jsonrpc": "2.0", "id": request, "error": { "code": -32601, "message": "not supported by this client" } })),
                    // the prompt has ended. What it wrote in that turn is what it said; with nothing written
                    // it stopped, and when the turn failed the agent's own words say why. A tool that keeps a
                    // record of its turns has ended this one when that record says so; one the protocol says
                    // failed never got going there, and is over now.
                    (None, done) if done.as_u64().is_some() && done.as_u64() == running => {
                        running = None;
                        cancel_wait = None;
                        unconfirmed_deadline = None;
                        let timed_out_unconfirmed = std::mem::take(&mut unconfirmed_timed_out);
                        // A quiet turn can finish without ever sending a progress update.
                        if !timed_out_unconfirmed && v.get("error").is_none() && v.get("result").is_some() && v["result"]["stopReason"] != "cancelled" {
                            Prompt::accepted_with(&mut in_flight, me, &mut emit);
                        }
                        let sent = in_flight.take();
                        subagents.clear();
                        let text = said.take();
                        // An ACP server can resolve the prior prompt or cancel slightly before its executor finishes
                        // draining the previous input. Re-queue the prompt with short backoff instead of dropping it.
                        if v.get("error").is_some_and(needs_login) {
                            // A progress message before an authentication failure
                            // is not a completed reply to the worker's owner.
                            mark = None;
                            emit(me, sign_in_required());
                        } else if timed_out_unconfirmed && text.trim().is_empty() && (v["result"]["stopReason"] == "cancelled" || v.get("error").is_some()) {
                            mark = None;
                            emit(me, Event::Stopped { why: Some(UNCONFIRMED_WHY.into()), ended: Some(airband_core::agent::TurnEnded::Failed), failure: None, resets: None });
                        } else if text.trim().is_empty()
                            && let Some(e) = v.get("error")
                            && let Some(why) = e["message"].as_str()
                            && previous_input_pending(why)
                            && let Some(mut prompt) = sent
                        {
                            mark = None;
                            if prompt.attempt == 1 {
                                emit(me, Event::Activity { commentary: false, text: "Waiting for the agent to take your message. Retrying automatically.".into() });
                            }
                            retry_at = Some(std::time::Instant::now() + busy_backoff(prompt.attempt));
                            prompt.attempt = prompt.attempt.saturating_add(1);
                            waiting.push_front(prompt);
                        } else {
                            let by_protocol = match (text.trim(), v.get("error")) {
                                ("", _) if v["result"]["stopReason"] == "cancelled" => interrupted(),
                                ("", Some(e)) => Event::Stopped { why: Some(e["message"].as_str().unwrap_or("the agent gave no reason").to_string()), ended: Some(airband_core::agent::TurnEnded::Failed), failure: None, resets: None },
                                ("", None) => Event::Stopped { why: None, ended: None, failure: None, resets: None },
                                (text, _) => Event::Said { text: text.to_string(), kind: None, turn: None },
                            };
                            match mark.take().filter(|_| v.get("error").is_none()) {
                                Some(mark) => ending = Some(Ending { mark, by_protocol }),
                                None => emit(me, by_protocol),
                            }
                        }
                    }
                    _ => {}
                }
            }
            // the program went in the middle of a turn: what it had said of it so far is what it said, as on End
            Msg::Gone => {
                subagents.clear();
                if running.is_some() {
                    emit(me, cut_short(&mut said));
                } else if let Some(ending) = ending.take() {
                    emit(me, ending.by_protocol);
                }
                break;
            }
            // read below, when a turn is waiting on the record or a timer fired
            Msg::Changed => {}
        }
        // a turn the protocol has ended is over once its tool's record says it is
        if let (Some(at), Some(record)) = (ending.as_ref().map(|e| e.mark), record.as_ref())
            && let Some(recorded) = record.of.over(at)
            && let Some(over) = ending.take()
        {
            cancel_wait = None;
            emit(me, ended(over.by_protocol, recorded));
        }
        let now = std::time::Instant::now();
        // Watchdog 1: an ACP server ignoring `session/cancel` gets one retry and then its stuck turn is ended.
        if let Some(cw) = cancel_wait
            && now >= cw.deadline
            && (running.is_some() || ending.is_some())
        {
            if !cw.retried {
                send(held, json!({ "jsonrpc": "2.0", "method": "session/cancel", "params": { "sessionId": session } }));
                cancel_wait = Some(CancelWait { deadline: now + timeouts.stop_timeout.saturating_sub(timeouts.stop_retry), retried: true });
            } else {
                cancel_wait = None;
                running = None;
                ending = None;
                in_flight = None;
                mark = None;
                unconfirmed_deadline = None;
                subagents.clear();
                wedged = true;
                if std::mem::take(&mut unconfirmed_timed_out) {
                    emit(me, Event::Stopped { why: Some(UNCONFIRMED_WHY.into()), ended: Some(airband_core::agent::TurnEnded::Failed), failure: None, resets: None });
                } else {
                    let partial = said.take();
                    if !partial.trim().is_empty() {
                        emit(me, Event::Activity { text: partial, commentary: true });
                    }
                    emit(me, Event::Stopped { why: Some(CANCEL_STUCK_WHY.into()), ended: Some(airband_core::agent::TurnEnded::Interrupted), failure: None, resets: None });
                }
            }
        }
        // Watchdog 2: an unconfirmed prompt that stays completely silent for `unconfirmed` is cancelled cleanly.
        if let Some(when) = unconfirmed_deadline
            && now >= when
            && running.is_some()
            && in_flight.is_some()
            && cancel_wait.is_none()
        {
            unconfirmed_deadline = None;
            unconfirmed_timed_out = true;
            in_flight = None;
            send(held, json!({ "jsonrpc": "2.0", "method": "session/cancel", "params": { "sessionId": session } }));
            cancel_wait = Some(CancelWait { deadline: now + timeouts.stop_retry, retried: false });
        }
        if retry_at.is_some_and(|when| now >= when) {
            retry_at = None;
        }
        if !wedged
            && running.is_none()
            && ending.is_none()
            && retry_at.is_none()
            && let Some(prompt) = waiting.pop_front() {
                next_id += 1;
                running = Some(next_id);
                said = Words::default();
                cancel_wait = None;
                unconfirmed_timed_out = false;
                unconfirmed_deadline = Some(std::time::Instant::now() + timeouts.unconfirmed);
                // where its tool's record stands as the turn begins: the turn is read from after here
                mark = record.as_ref().and_then(|r| r.of.mark());
                send(held, json!({ "jsonrpc": "2.0", "id": next_id, "method": "session/prompt", "params": { "sessionId": session, "prompt": [{ "type": "text", "text": prompt.text }] } }));
                if prompt.attempt == 1 {
                    emit(me, Event::Working);
                }
                in_flight = Some(prompt);
            }
    }
    // it ended with words of his still waiting: they never reached it, and he is told, not left thinking they did
    if !waiting.is_empty() {
        emit(me, Event::Stopped { why: Some(never_reached(waiting.len())), ended: Some(airband_core::agent::TurnEnded::Failed), failure: None, resets: None });
    }
}

/// Keep what the agent says before a tool call as an update. What it writes after
/// the last tool call is its answer. If it writes nothing more, the last update
/// doubles as its answer and the tower finishes that same line in chat.
#[derive(Default)]
struct Words {
    now: String,
    before: String,
}

impl Words {
    fn push(&mut self, text: &str) {
        self.now.push_str(text);
    }
    /// It takes a step: what it wrote so far was on the way, a note of what it is doing, given back.
    fn step(&mut self) -> Option<String> {
        if self.now.trim().is_empty() {
            return None;
        }
        self.before = std::mem::take(&mut self.now);
        Some(self.before.trim().to_string())
    }
    /// What the turn said, taken: what it wrote after its last step, or before it when nothing came after.
    fn take(&mut self) -> String {
        let (now, before) = (std::mem::take(&mut self.now), std::mem::take(&mut self.before));
        if now.trim().is_empty() { before } else { now }
    }
}

/// Only an agent message can be commentary. Tool names and private thoughts never qualify.
fn activity(said: &mut Words, title: Option<&str>) -> Option<Event> {
    if let Some(text) = said.step() {
        return Some(Event::Activity { text, commentary: true });
    }
    let title = title?.trim();
    shows_what_it_does(title).then(|| Event::Activity { text: airband_core::prose::clip(title, crate::tower::DOING_LONGEST), commentary: false })
}

/// Turn an ACP `tool_call` update into an activity event, surfacing intentional sleep durations cleanly.
fn tool_call_activity(said: &mut Words, update: &Value) -> Option<Event> {
    if let Some(text) = said.step() {
        return Some(Event::Activity { text, commentary: true });
    }
    if let Some(label) = sleep_tool_label(update) {
        return Some(Event::Activity { text: label, commentary: false });
    }
    activity(said, update["title"].as_str())
}

fn sleep_tool_label(update: &Value) -> Option<String> {
    let name = update["name"].as_str().or_else(|| update["title"].as_str()).unwrap_or("").trim();
    let lower = name.to_ascii_lowercase();
    let input = update.get("rawInput").or_else(|| update.get("input"));
    let duration_ms = input.and_then(|v| v.get("duration_ms").and_then(Value::as_u64));
    let is_sleep = lower == "clock.sleep" || lower.ends_with(".sleep") || (lower == "sleep" && duration_ms.is_some());
    if !is_sleep {
        return None;
    }
    Some(match duration_ms {
        Some(ms) => format!("Sleeping {}", format_sleep_ms(ms)),
        None => "Sleeping".into(),
    })
}

fn format_sleep_ms(ms: u64) -> String {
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

/// Whether a step's title says what the agent is doing in words he could follow: not empty, not a command line
/// as its shell runs it (a program's path, or the line quoted whole), and not its tool's own reviewer of its
/// commands at work (Codex's "Guardian Review").
fn shows_what_it_does(title: &str) -> bool {
    let lower = title.to_lowercase();
    !title.is_empty() && !title.starts_with(['"', '\'']) && !lower.contains(".exe") && !lower.contains("guardian")
}

/// While waiting to retry, the front item is the current turn. Stop leaves later messages alone.
fn cancel_retry(at: &mut Option<std::time::Instant>, waiting: &mut VecDeque<Prompt>) -> bool {
    if at.take().is_none() {
        return false;
    }
    waiting.pop_front();
    true
}

/// A load normally returns just settings. If it does name a session, it
/// must be the one requested. Never silently create a replacement.
fn check_loaded(session: &str, loaded: &Value) -> Result<(), String> {
    if loaded.get("sessionId").is_some_and(|id| id.as_str() != Some(session)) {
        return Err(crate::hold::WRONG_SESSION.into());
    }
    Ok(())
}

fn needs_login(error: &Value) -> bool {
    error["code"].as_i64() == Some(-32000) || error["code"] == "auth_required"
}

fn sign_in_required() -> Event {
    Event::Stopped { why: Some(crate::hold::SIGN_IN.into()), ended: Some(airband_core::agent::TurnEnded::Failed), failure: Some(airband_core::failure::Failure::SignIn), resets: None }
}

/// Whether an ACP `session/prompt` error indicates the previous input has not been processed yet.
fn previous_input_pending(message: &str) -> bool {
    message.to_ascii_lowercase().contains("executor has not processed the previous input yet")
}

/// Delay before retrying a prompt after [`previous_input_pending`], indexed by the failed 1-based attempt count.
fn busy_backoff(attempt: u8) -> std::time::Duration {
    let ms = match attempt {
        0 | 1 => 300,
        2 => 600,
        3 => 1_200,
        4..=9 => 2_000,
        10..=12 => 5_000,
        _ => 15_000,
    };
    std::time::Duration::from_millis(ms)
}

fn interrupted() -> Event {
    Event::Stopped { why: None, ended: Some(airband_core::agent::TurnEnded::Interrupted), failure: None, resets: None }
}

/// A turn ended before the agent said it was done: its words so far, or a stop.
fn cut_short(said: &mut Words) -> Event {
    match said.take().trim() {
        "" => interrupted(),
        text => Event::Said { text: text.to_string(), kind: None, turn: None },
    }
}

/// Subagents currently running under this ACP session (tracked by child session/thread id or tool-call id)
/// so the tower can include Codex, Antigravity, and other ACP subagents in its working counts.
#[derive(Default)]
struct Subagents {
    active: std::collections::BTreeSet<String>,
}

impl Subagents {
    fn clear(&mut self) {
        self.active.clear();
    }
    fn start(&mut self, id: &str, what: &str, out: &mut Vec<Event>) {
        if !id.is_empty() && self.active.insert(id.to_string()) {
            out.push(Event::Subagent { done: false, what: airband_core::prose::clip(what.trim(), crate::tower::DOING_LONGEST) });
        }
    }
    fn finish(&mut self, id: &str, out: &mut Vec<Event>) {
        if self.active.remove(id) {
            out.push(Event::Subagent { done: true, what: String::new() });
        }
    }
    fn state_running(state: &str) -> Option<bool> {
        match state.to_ascii_lowercase().as_str() {
            "running" | "working" | "pending" | "in_progress" | "active" | "pendinginit" | "starting" => Some(true),
            "completed" | "idle" | "failed" | "errored" | "stopped" | "shutdown" | "cancelled" | "canceled" | "interrupted" | "closed" | "notfound" | "unknown" => Some(false),
            _ => None,
        }
    }
    fn is_subagent_tool(update: &Value) -> bool {
        if update["subagent"].as_bool() == Some(true) {
            return true;
        }
        let name = update["name"].as_str().or_else(|| update["title"].as_str()).unwrap_or("").trim();
        let low = name.to_ascii_lowercase();
        if matches!(name, "invoke_subagent" | "spawnAgent" | "spawn_agent" | "Agent" | "Task")
            || low.contains("invoke_subagent")
            || low.contains("spawn_agent")
            || low.contains("spawnagent")
        {
            return true;
        }
        let input = update.get("rawInput").filter(|v| v.is_object()).or_else(|| update.get("input").filter(|v| v.is_object()));
        input.is_some_and(|i| i.get("TypeName").is_some() && i.get("Role").is_some())
    }
    fn output_child_ids(update: &Value) -> Vec<String> {
        let mut ids = Vec::new();
        let mut collect = |obj: &Value| {
            for key in ["conversationId", "agent_id", "agentId", "threadId", "sessionId"] {
                if let Some(id) = obj.get(key).and_then(Value::as_str).filter(|s| !s.is_empty()) {
                    ids.push(id.to_string());
                }
            }
            if let Some(arr) = obj.get("receiverThreadIds").and_then(Value::as_array) {
                ids.extend(arr.iter().filter_map(Value::as_str).filter(|s| !s.is_empty()).map(str::to_string));
            }
            if let Some(arr) = obj.get("ConversationIds").and_then(Value::as_array) {
                ids.extend(arr.iter().filter_map(Value::as_str).filter(|s| !s.is_empty()).map(str::to_string));
            }
        };
        for raw in [update.get("rawOutput"), update.get("output"), update.get("rawInput"), update.get("input")].into_iter().flatten() {
            if raw.is_object() {
                collect(raw);
            } else if let Some(s) = raw.as_str()
                && let Ok(parsed) = serde_json::from_str::<Value>(s)
                && parsed.is_object()
            {
                collect(&parsed);
            }
        }
        ids
    }
    /// Parse Codex ACP's human-readable subagent tool titles (`Start subagent <name>`,
    /// `Interact with subagent <name>`, `Complete subagent <name>`, etc.) into `(running, key)`.
    fn named_subagent(title: &str) -> Option<(bool, String)> {
        let trimmed = title.trim();
        if let Some(name) = trimmed
            .strip_prefix("Start subagent ")
            .or_else(|| trimmed.strip_prefix("Interact with subagent "))
        {
            let name = name.trim();
            if !name.is_empty() {
                return Some((true, format!("name:{}", name.to_ascii_lowercase())));
            }
        }
        if let Some(name) = trimmed
            .strip_prefix("Complete subagent ")
            .or_else(|| trimmed.strip_prefix("Close subagent "))
            .or_else(|| trimmed.strip_prefix("Stop subagent "))
            .or_else(|| trimmed.strip_prefix("Cancel subagent "))
        {
            let name = name.trim();
            if !name.is_empty() {
                return Some((false, format!("name:{}", name.to_ascii_lowercase())));
            }
        }
        None
    }
    /// Extract subagent start/finish transitions from an ACP `session/update` payload.
    fn apply(&mut self, session: &str, update_session: Option<&str>, update: &Value) -> Vec<Event> {
        let mut out = Vec::new();
        let kind = update["sessionUpdate"].as_str().unwrap_or("");
        match kind {
            "subagent_update" => {
                if let Some(child_id) = update["sessionId"].as_str()
                    && let Some(state) = update["state"]["state"].as_str().or_else(|| update["state"]["status"].as_str())
                    && let Some(running) = Self::state_running(state)
                {
                    if running { self.start(child_id, "", &mut out); } else { self.finish(child_id, &mut out); }
                }
            }
            "state_update" => {
                if let Some(child_id) = update_session.filter(|sid| *sid != session)
                    && let Some(state) = update["state"].as_str().or_else(|| update["status"].as_str())
                    && let Some(running) = Self::state_running(state)
                {
                    if running { self.start(child_id, "", &mut out); } else { self.finish(child_id, &mut out); }
                }
            }
            "tool_call" | "tool_call_update" => {
                let input = update.get("rawInput").filter(|v| v.is_object()).or_else(|| update.get("input").filter(|v| v.is_object()));
                let output = update.get("rawOutput").filter(|v| v.is_object()).or_else(|| update.get("output").filter(|v| v.is_object()));
                let mut structured = false;
                for src in [input, output].into_iter().flatten() {
                    if let Some(states) = src["agentsStates"].as_object() {
                        structured = true;
                        let prompt = input.and_then(|i| i["prompt"].as_str()).unwrap_or("");
                        for (child_id, st) in states {
                            if let Some(status) = st["status"].as_str()
                                && let Some(running) = Self::state_running(status)
                            {
                                if running { self.start(child_id, prompt, &mut out); } else { self.finish(child_id, &mut out); }
                            }
                        }
                    }
                }
                let title = update["title"].as_str().or_else(|| update["name"].as_str()).unwrap_or("");
                let low_title = title.to_ascii_lowercase();
                let status = update["status"].as_str().unwrap_or("");
                if low_title.contains("spawnagent") || low_title.contains("spawn_agent") {
                    let ids = Self::output_child_ids(update);
                    if !ids.is_empty() {
                        structured = true;
                        let prompt = input.and_then(|i| i["prompt"].as_str()).unwrap_or("");
                        for child_id in ids {
                            if matches!(status, "failed" | "cancelled" | "canceled") {
                                self.finish(&child_id, &mut out);
                            } else {
                                // `spawnAgent` completing returns the newly launched child thread id(s): they are now running.
                                self.start(&child_id, prompt, &mut out);
                            }
                        }
                    }
                }
                if (low_title.contains("closeagent") || low_title.contains("close_agent")) && status == "completed" {
                    for child_id in Self::output_child_ids(update) {
                        structured = true;
                        self.finish(&child_id, &mut out);
                    }
                    if let Some(id) = input.and_then(|i| i["id"].as_str().or_else(|| i["target"].as_str())) {
                        structured = true;
                        self.finish(id, &mut out);
                    }
                }
                if low_title.contains("manage_subagents") && status == "completed" {
                    let action = input.and_then(|i| i["Action"].as_str()).unwrap_or("");
                    if action == "kill_all" {
                        structured = true;
                        let all: Vec<String> = self.active.iter().cloned().collect();
                        for id in all {
                            self.finish(&id, &mut out);
                        }
                    } else if action == "kill" {
                        for id in Self::output_child_ids(update) {
                            structured = true;
                            self.finish(&id, &mut out);
                        }
                    }
                }
                if let Some(child_id) = input.and_then(|i| i["agentThreadId"].as_str())
                    && let Some(act) = input.and_then(|i| i["activityKind"].as_str())
                {
                    structured = true;
                    match act {
                        "started" => self.start(child_id, update["title"].as_str().unwrap_or(""), &mut out),
                        "completed" | "interrupted" => self.finish(child_id, &mut out),
                        _ => {}
                    }
                }
                if !structured && let Some((running, key)) = Self::named_subagent(title) {
                    structured = true;
                    if running && !matches!(status, "failed" | "cancelled" | "canceled") {
                        self.start(&key, title, &mut out);
                    } else {
                        self.finish(&key, &mut out);
                    }
                }
                if !structured && let Some(call_id) = update["toolCallId"].as_str() {
                    let key = format!("call:{call_id}");
                    if matches!(status, "failed" | "cancelled" | "canceled") {
                        self.finish(&key, &mut out);
                    } else if status == "completed" {
                        // Async subagent launchers (like Antigravity `invoke_subagent`) return a `conversationId`
                        // while the child keeps running in the background: promote tracking to that child id instead
                        // of decrementing immediately.
                        let is_sub = self.active.contains(&key) || Self::is_subagent_tool(update);
                        let spawned = is_sub.then(|| Self::output_child_ids(update).into_iter().next()).flatten();
                        if let Some(child_id) = spawned {
                            if self.active.remove(&key) {
                                self.active.insert(child_id);
                            } else {
                                let what = input.and_then(|i| i["Role"].as_str().or_else(|| i["role"].as_str())).unwrap_or("");
                                self.start(&child_id, what, &mut out);
                            }
                        } else {
                            self.finish(&key, &mut out);
                        }
                    } else if kind == "tool_call" && Self::is_subagent_tool(update) {
                        let what = input.and_then(|i| i["Role"].as_str().or_else(|| i["role"].as_str()).or_else(|| i["description"].as_str())).or_else(|| update["title"].as_str()).unwrap_or("");
                        self.start(&key, what, &mut out);
                    }
                }
            }
            _ => {}
        }
        out
    }
}

#[cfg(test)]
fn on_update(update: &Value, said: &mut Words, me: &Agent) {
    on_update_with(update, said, me, &mut post);
}

/// Part of a turn as it goes: words of what it says, or a step it is taking.
fn on_update_with(update: &Value, said: &mut Words, me: &Agent, emit: &mut impl FnMut(&Agent, Event)) {
    match update["sessionUpdate"].as_str() {
        Some("agent_message_chunk") => match serde_json::from_value::<Block>(update["content"].clone()) {
            Ok(Block::Text { text }) => said.push(&text),
            Ok(block) => {
                if let Some(sent) = sent_of(block) {
                    send_to_him(me, sent);
                }
            }
            Err(_) => {}
        },
        Some("tool_call") => {
            if let Some(step) = tool_call_activity(said, update) {
                emit(me, step);
            }
        }
        // the title the tool made for the session by itself: the chat is called by it until he names it
        Some("session_info_update") => {
            if let Some(title) = update["title"].as_str().map(str::trim).filter(|t| !t.is_empty()) {
                let mut titled = me.clone();
                titled.meta.insert(airband_core::agent::MADE_TITLE.into(), title.into());
                emit(&titled, Event::Checkin);
            }
        }
        // what the session takes as a command, in the tool's own words: it lists them as the session opens and
        // again when they change
        Some("available_commands_update") => emit(me, Event::Commands { list: listed(&update["availableCommands"]) }),
        _ => {}
    }
}

/// A piece of what the agent says, as the protocol has it (`ContentBlock`): words, or something to show him.
/// `audio`, and any kind the protocol gains, is passed over.
#[derive(Debug, serde::Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum Block {
    Text {
        text: String,
    },
    Image {
        data: String,
        #[serde(rename = "mimeType")]
        mime_type: String,
    },
    ResourceLink {
        uri: String,
    },
    Resource {
        resource: Embedded,
    },
    #[serde(other)]
    Other,
}

/// A file's contents, as a `resource` block carries them: its bytes, or its text.
#[derive(Debug, serde::Deserialize)]
#[serde(untagged)]
enum Embedded {
    Blob { uri: String, blob: String },
    Text { uri: String, text: String },
}

/// What a block sends him: a file on this computer, or the contents of one, with the name to give it.
#[derive(Debug, PartialEq, Eq)]
enum ToSend {
    File(String),
    Contents { name: String, bytes: Vec<u8> },
}

/// What a block that is not words sends him, if anything: a link to a file on this computer, a picture's bytes,
/// or a file's contents. A link to anything else (a web address) is not a file of this computer's.
fn sent_of(block: Block) -> Option<ToSend> {
    match block {
        Block::Image { data, mime_type } => {
            let kind = mime_type.strip_prefix("image/").map(|k| if k == "jpeg" { "jpg" } else { k }).filter(|k| !k.is_empty() && k.chars().all(|c| c.is_ascii_alphanumeric())).unwrap_or("img");
            Some(ToSend::Contents { name: format!("picture.{kind}"), bytes: airband_core::encode::unbase64(&data)? })
        }
        Block::ResourceLink { uri } => adapters::file_path(&uri).map(ToSend::File),
        Block::Resource { resource: Embedded::Blob { uri, blob } } => Some(ToSend::Contents { name: name_in(&uri), bytes: airband_core::encode::unbase64(&blob)? }),
        Block::Resource { resource: Embedded::Text { uri, text } } => Some(ToSend::Contents { name: name_in(&uri), bytes: text.into_bytes() }),
        Block::Text { .. } | Block::Other => None,
    }
}

/// The name a resource's address gives its file: its last part, made plain (letters, digits, dot, dash and
/// underscore, never a leading dot), or `file`.
fn name_in(uri: &str) -> String {
    let last = uri.split(['?', '#']).next().unwrap_or_default().rsplit(['/', '\\']).next().unwrap_or_default();
    let plain: String = last.chars().map(|c| if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') { c } else { '-' }).collect();
    let plain = plain.trim_start_matches(['.', '-']).to_string();
    if plain.is_empty() { "file".into() } else { plain }
}

/// How long the tower has to keep what is sent.
const SHARE_WITHIN: Duration = Duration::from_secs(120);

/// Send him what a block carries, as `send_to_user` does: a file by its path, or contents written to a folder of
/// their own in the system's temporary folder first, cleared away once the tower has kept its copy. It goes with
/// what this turn says.
fn send_to_him(me: &Agent, sent: ToSend) {
    let (path, written) = match sent {
        ToSend::File(path) => (path, None),
        ToSend::Contents { name, bytes } => {
            let dir = std::env::temp_dir().join(format!("airband-sent-{}", crate::config::random_hex(6)));
            let path = dir.join(name);
            if airband_io::files::make_folder(&dir).and_then(|()| airband_io::files::write_atomic(&path, &bytes)).is_err() {
                airband_io::files::remove_folder(&dir).ok();
                return;
            }
            (path.display().to_string(), Some(dir))
        }
    };
    if let Ok(Some(reach)) = crate::config::reach() {
        let ask = airband_core::agent::Share { from: airband_core::peer::local::Sender { agent: Some(me.id.clone()), ..Default::default() }, files: vec![path], caption: None };
        // what became of it is the tower's to say in its log; the turn goes on either way
        adapters::TowerHere::reached(&reach, SHARE_WITHIN).call::<airband_core::agent::at::Share>(None, &Default::default(), Some(&ask)).ok();
    }
    if let Some(dir) = written {
        airband_io::files::remove_folder(&dir).ok();
    }
}

/// The commands a session lists, as the protocol has them: a name, what it does, and what it is given (`input.hint`).
fn listed(commands: &Value) -> Vec<airband_core::commands::Listed> {
    #[derive(serde::Deserialize)]
    struct Said {
        name: String,
        #[serde(default)]
        description: String,
        #[serde(default)]
        input: Option<Input>,
    }
    #[derive(serde::Deserialize)]
    struct Input {
        #[serde(default)]
        hint: Option<String>,
    }
    commands.as_array().into_iter().flatten().filter_map(|c| serde_json::from_value::<Said>(c.clone()).ok()).map(|s| airband_core::commands::Listed { name: s.name, about: s.description, hint: s.input.and_then(|i| i.hint).filter(|h| !h.trim().is_empty()) }).collect()
}

/// He is asked for leave, off this thread, and his answer goes back as one of the choices the agent gave.
fn ask_leave(held: &Held, params: Value, request: Value, me: Agent) {
    let to_program = held.to_program.clone();
    std::thread::spawn(move || {
        let answer = permission_reply(params, request, me);
        if let Some(to) = crate::lock::held(&to_program).as_mut() {
            use std::io::Write;
            writeln!(to, "{answer}").and_then(|()| to.flush()).ok();
        }
    });
}

/// Held sessions and a single turn in an existing conversation ask in exactly the same way.
pub(crate) fn permission_reply(params: Value, request: Value, me: Agent) -> Value {
    // read by its tool's own code where it has its own way of saying what it wants to do, else by the protocol's
    let ask = match adapters::acp_leave(&params, &me) {
        adapters::AcpLeave::Protocol => leave(&params, me),
        adapters::AcpLeave::Own(ask) => ask.map(|ask| *ask),
    };
    // its own answer for from now on, when it gives one, is offered him too
    let ask = ask.map(|ask| airband_core::agent::PermissionAsk { always: always(&params), ..ask });
    let outcome = ask.and_then(|ask| match adapters::ask_him_while(&ask, None) {
        adapters::Answer::Always => option_of(&params, "allow_always"),
        adapters::Answer::Said(allow, _) => option(&params, allow),
        _ => None,
    });
    json!({ "jsonrpc": "2.0", "id": request, "result": { "outcome": match outcome {
        Some(option) => json!({ "outcome": "selected", "optionId": option }),
        // No answer chooses nothing: waiting never becomes a yes.
        None => json!({ "outcome": "cancelled" }),
    } } })
}

/// A request for leave of the agent's, as he is asked it: in its tool's row's words for the protocol's kind of
/// call (`execute`, `edit`, …), filled from what the call was given (`rawInput`), when the row has words for
/// it; else the agent's own title for the call with exactly what the call was given, so what he reads is what
/// will run, not only a title. With it goes everything the agent said about the request. Nothing when it says
/// nothing he could answer, or is too long to put in front of him whole: it is then not asked, and so not
/// allowed.
fn leave(params: &Value, agent: Agent) -> Option<airband_core::agent::PermissionAsk> {
    let call = &params["toolCall"];
    let (input, kind) = (&call["rawInput"], call["kind"].as_str().filter(|k| !k.is_empty()));
    let title = call["title"].as_str().map(str::trim).filter(|t| !t.is_empty());
    // the title as it finishes "wants to …", with what the call was given said shortly as its rows, and never as
    // JSON; all of it goes with it typed, for a radio to draw as the call's rows
    let given = airband_core::tool_call::ToolCall::new(None, "", input.clone()).given();
    let own = title.and_then(|t| t.chars().next().map(|c| c.to_lowercase().collect::<String>() + &t[c.len_utf8()..])).map(|title| match &given {
        Some(given) => format!("{title} with {given}"),
        None => title,
    });
    let what = match kind {
        Some(kind) => adapters::leave::what(&agent.harness, kind, input, own)?,
        None => own?,
    };
    // what the request is called: its title, or with none the protocol's own kind for the call
    let tool = title.or(kind)?;
    let worded = kind.is_some_and(|kind| !adapters::words::tool_use(&agent.harness, kind)["asks"].is_null());
    let call = (!worded && !input.is_null()).then(|| airband_core::tool_call::ToolCall::new(None, tool, input.clone()).bounded());
    adapters::leave::ask(agent, tool, what, input, adapters::leave::Rest::Unsaid, None, call)
}

/// One field of a form the agent asks him to fill (`elicitation/create`, form mode): its key, what kind of value
/// it takes, and the question he is asked for it.
struct Field {
    key: String,
    takes: Takes,
    asked: airband_core::agent::Asked,
    /// The key of the optional field for words that comes right after a field of choices (the usual "other: say
    /// which" of a form): where his own words go when he gives them in place of a choice. It is not asked on its
    /// own.
    note: Option<String>,
}

/// What kind of value a field takes, as the protocol's schema for it says.
enum Takes {
    /// Words: his own.
    Words,
    /// One of these, each as he reads it and as it is sent back.
    One(Vec<(String, String)>),
    /// Some of these: he picks any of them from the phone.
    Several(Vec<(String, String)>),
    /// Yes or no.
    YesNo,
    /// A number; a whole one when `whole`.
    Number { whole: bool },
}

/// The answers a schema of choices offers, each as he reads it and as it is sent back: `enum` (each as itself) or
/// `oneOf`/`anyOf` (each `const`, read by its `title`).
fn offered(schema: &Value) -> Option<Vec<(String, String)>> {
    if let Some(each) = schema["enum"].as_array() {
        return Some(each.iter().filter_map(Value::as_str).map(|v| (v.to_string(), v.to_string())).collect());
    }
    let each = schema["oneOf"].as_array().or(schema["anyOf"].as_array())?;
    Some(each.iter().filter_map(|c| { let value = c["const"].as_str()?; Some((c["title"].as_str().unwrap_or(value).to_string(), value.to_string())) }).collect())
}

/// The fields of a form the agent asks him to fill, in its order: each property of its flat schema, asked by its
/// description or title (the form's own message, when it has one field). Nothing for a form this client does not
/// fill: another mode than `form`, or a field of a kind the protocol does not have. `own_question` is the tool's own way
/// of asking a field's question, when it has one ([`adapters::acp_form_question`]).
fn form_fields(params: &Value, own_question: Option<fn(&Value) -> Option<String>>) -> Option<Vec<Field>> {
    if params["mode"] != "form" {
        return None;
    }
    let message = params["message"].as_str().map(str::trim).filter(|m| !m.is_empty());
    let properties = params["requestedSchema"]["properties"].as_object()?;
    let needed: Option<Vec<&str>> = params["requestedSchema"]["required"].as_array().map(|r| r.iter().filter_map(Value::as_str).collect());
    let one = properties.len() == 1;
    let fields: Vec<Field> = properties
        .iter()
        .map(|(key, schema)| {
            let own = [&schema["description"], &schema["title"]].into_iter().filter_map(Value::as_str).map(str::trim).find(|t| !t.is_empty());
            let text = match own_question.and_then(|q| q(schema)) {
                Some(asked) => asked,
                None => (if one { message.or(own) } else { own.or(message) }).unwrap_or(key).to_string(),
            };
            let takes = match schema["type"].as_str()? {
                "string" => offered(schema).map_or(Takes::Words, Takes::One),
                "array" => Takes::Several(offered(&schema["items"])?),
                "boolean" => Takes::YesNo,
                "number" => Takes::Number { whole: false },
                "integer" => Takes::Number { whole: true },
                _ => return None,
            };
            let choices = match &takes {
                Takes::One(each) | Takes::Several(each) => each.iter().map(|(label, _)| label.clone()).collect(),
                Takes::YesNo => vec!["Yes".to_string(), "No".to_string()],
                Takes::Words | Takes::Number { .. } => Vec::new(),
            };
            let multiple = matches!(takes, Takes::Several(_));
            Some(Field { key: key.clone(), takes, asked: airband_core::agent::Asked { text, choices, multiple }, note: None })
        })
        .collect::<Option<_>>()?;
    // an optional field for words right after a field of choices is that choice's note: where his own words go
    let needed = needed.unwrap_or_default();
    let mut folded: Vec<Field> = Vec::with_capacity(fields.len());
    for f in fields {
        let is_note = matches!(f.takes, Takes::Words) && !needed.contains(&f.key.as_str());
        match folded.last_mut() {
            Some(choice) if is_note && choice.note.is_none() && matches!(choice.takes, Takes::One(_) | Takes::Several(_)) => choice.note = Some(f.key),
            _ => folded.push(f),
        }
    }
    Some(folded)
}

/// His answers as the form's content: each by its field's key, of the kind the field takes. A choice he made is
/// its value; his own words go as they are where the field takes words, and, in place of a choice, into that
/// choice's note (the choice itself then left unsaid). Nothing when an answer is not of the kind its field takes
/// (words for a number, a yes or no, or a choice that has no note): the form is then not filled.
fn form_content(fields: &[Field], answers: &[adapters::Answered]) -> Option<serde_json::Map<String, Value>> {
    let chosen = |each: &[(String, String)], said: &str| each.iter().find(|(label, value)| label == said || value == said).map(|(_, value)| value.clone());
    fields
        .iter()
        .zip(answers)
        .map(|(f, answered)| {
            let said = match answered {
                // the several he picked of a field that takes several: each as its value
                adapters::Answered::Picked(picked) => match &f.takes {
                    Takes::Several(each) => return Some((f.key.clone(), json!(picked.iter().map(|p| chosen(each, p)).collect::<Option<Vec<_>>>()?))),
                    _ => return None,
                },
                adapters::Answered::Words(said) => said,
            };
            let value = match &f.takes {
                Takes::Words => json!(said),
                Takes::One(each) | Takes::Several(each) if chosen(each, said).is_none() => return Some((f.note.clone()?, json!(said))),
                Takes::One(each) => json!(chosen(each, said)?),
                Takes::Several(each) => json!([chosen(each, said)?]),
                Takes::YesNo => match said.to_lowercase().as_str() {
                    "yes" | "true" => json!(true),
                    "no" | "false" => json!(false),
                    _ => return None,
                },
                Takes::Number { whole: true } => json!(said.parse::<i64>().ok()?),
                Takes::Number { whole: false } => json!(said.parse::<f64>().ok()?),
            };
            Some((f.key.clone(), value))
        })
        .collect()
}

/// Put a form the agent asks him to fill to him, a question for each field, and give it his answers. No answer
/// fills nothing: the form is cancelled, never filled with answers made up for him. A form this client does not
/// fill is refused as the protocol says (`-32602`).
fn ask_form(held: &Held, params: Value, request: Value, me: Agent) {
    let to_program = held.to_program.clone();
    std::thread::spawn(move || {
        let answer = match form_fields(&params, adapters::acp_form_question(&me.harness)) {
            None => json!({ "jsonrpc": "2.0", "id": request, "error": { "code": -32602, "message": "only forms of the protocol's own kinds are filled by this client" } }),
            Some(fields) => {
                let questions: Vec<airband_core::agent::Asked> = fields.iter().map(|f| f.asked.clone()).collect();
                let content = adapters::leave::asking(me, "elicitation", &params, &questions, adapters::leave::Rest::Unsaid).and_then(|ask| adapters::ask_form_fields(&ask, &questions)).and_then(|answers| form_content(&fields, &answers));
                let result = match content {
                    Some(content) => json!({ "action": "accept", "content": content }),
                    None => json!({ "action": "cancel" }),
                };
                json!({ "jsonrpc": "2.0", "id": request, "result": result })
            }
        };
        if let Some(to) = crate::lock::held(&to_program).as_mut() {
            use std::io::Write;
            writeln!(to, "{answer}").and_then(|()| to.flush()).ok();
        }
    });
}

/// The one of the agent's own choices that is his answer: this once. From now on only when he said so
/// ([`always`]).
fn option(params: &Value, allow: bool) -> Option<String> {
    option_of(params, if allow { "allow_once" } else { "reject_once" })
}

fn option_of(params: &Value, kind: &str) -> Option<String> {
    params["options"].as_array().and_then(|o| o.iter().find(|o| o["kind"] == kind)).and_then(|o| o["optionId"].as_str()).map(String::from)
}

/// What its choice to allow from now on (`allow_always`) would allow, in words that finish "Always allow …": what
/// its own name for it says after its opening ("Always allow …", codex-acp's "Yes, and don't ask again for
/// commands that start with `git`"), or this from now on. The same choice [`option_of`] picks: the first. Nothing
/// when it gives no such choice.
fn always(params: &Value) -> Option<String> {
    let offered = params["options"].as_array()?.iter().find(|o| o["kind"] == "allow_always")?;
    let name = offered["name"].as_str().unwrap_or_default().trim();
    const OPENINGS: [&str; 5] = ["always allow", "yes, and don't ask again for", "yes, and allow", "yes, and grant", "yes, grant"];
    let rest = OPENINGS.iter().find_map(|o| name.get(..o.len()).filter(|start| start.eq_ignore_ascii_case(o)).map(|_| name[o.len()..].trim().trim_start_matches(':').trim()));
    Some(rest.filter(|r| !r.is_empty()).map_or_else(|| "this from now on".to_string(), String::from))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A form as the protocol's elicitation page has one (agentclientprotocol.com/protocol/v1/elicitation).
    fn form() -> Value {
        json!({ "sessionId": "sess_1", "mode": "form", "message": "A few things before I start", "requestedSchema": { "type": "object", "properties": {
            "db": { "type": "string", "title": "Database", "description": "Which database?", "oneOf": [{ "const": "pg", "title": "Postgres" }, { "const": "sqlite", "title": "SQLite" }] },
            "extras": { "type": "array", "description": "Any extras?", "items": { "anyOf": [{ "const": "redis", "title": "Redis" }] } },
            "migrate": { "type": "boolean", "title": "Migrate now?" },
            "workers": { "type": "integer", "title": "How many workers?" },
            "name": { "type": "string", "title": "Its name" }
        }, "required": ["db"] } })
    }

    #[test]
    fn a_form_is_a_question_for_each_field_with_the_answers_it_offers() {
        let fields = form_fields(&form(), None).unwrap();
        let asked: Vec<(&str, &str, Vec<&str>)> = fields.iter().map(|f| (f.key.as_str(), f.asked.text.as_str(), f.asked.choices.iter().map(String::as_str).collect())).collect();
        assert_eq!(asked, [
            ("db", "Which database?", vec!["Postgres", "SQLite"]),
            ("extras", "Any extras?", vec!["Redis"]),
            ("migrate", "Migrate now?", vec!["Yes", "No"]),
            ("workers", "How many workers?", vec![]),
            ("name", "Its name", vec![]),
        ]);
        // its answers go back as the form takes them: a choice as its value, a yes as true, a number as one
        let content = form_content(&fields, &["Postgres".into(), "Redis".into(), "Yes".into(), "4".into(), "shop".into()]).unwrap();
        assert_eq!(Value::Object(content), json!({ "db": "pg", "extras": ["redis"], "migrate": true, "workers": 4, "name": "shop" }));
        // words where it takes a choice or a number fill nothing
        assert!(form_content(&fields, &["MySQL".into(), "Redis".into(), "Yes".into(), "4".into(), "shop".into()]).is_none());
        assert!(form_content(&fields, &["Postgres".into(), "Redis".into(), "Yes".into(), "four".into(), "shop".into()]).is_none());
    }

    #[test]
    fn a_field_that_takes_several_is_a_question_that_takes_several_and_gets_all_he_picked() {
        // an array of choices, as the protocol's elicitation schema has a multi-select (`items` with `enum` or `anyOf`)
        let form = json!({ "mode": "form", "message": "Pick extras", "requestedSchema": { "type": "object", "properties": {
            "extras": { "type": "array", "title": "Which extras?", "items": { "anyOf": [{ "const": "redis", "title": "Redis" }, { "const": "kafka", "title": "Kafka" }, { "const": "s3", "title": "S3" }] } },
            "tags": { "type": "array", "title": "Which tags?", "items": { "type": "string", "enum": ["a", "b"] } },
            "db": { "type": "string", "title": "Which database?", "enum": ["pg", "sqlite"] }
        } } });
        let fields = form_fields(&form, None).unwrap();
        assert_eq!(fields.iter().map(|f| f.asked.multiple).collect::<Vec<_>>(), [true, true, false]);
        let picked = |p: &[&str]| adapters::Answered::Picked(p.iter().map(|s| s.to_string()).collect());
        let content = form_content(&fields, &[picked(&["Redis", "S3"]), picked(&["a", "b"]), "pg".into()]).unwrap();
        assert_eq!(Value::Object(content), json!({ "extras": ["redis", "s3"], "tags": ["a", "b"], "db": "pg" }));
        // one he tapped alone is still a list of one
        let content = form_content(&fields, &["Kafka".into(), "a".into(), "sqlite".into()]).unwrap();
        assert_eq!(Value::Object(content), json!({ "extras": ["kafka"], "tags": ["a"], "db": "sqlite" }));
        // several for a field that takes one, or one it did not offer, fill nothing
        assert!(form_content(&fields, &[picked(&["Redis"]), picked(&["a"]), picked(&["pg", "sqlite"])]).is_none());
        assert!(form_content(&fields, &[picked(&["Redis", "Memcached"]), picked(&["a"]), "pg".into()]).is_none());
    }

    #[test]
    fn an_optional_field_for_words_after_a_choice_is_its_note_not_a_question_of_its_own() {
        // as codex-acp 2.8.0 builds one for two questions that take an answer of his own
        let form = json!({ "mode": "form", "message": "Codex needs your input to continue.", "requestedSchema": { "type": "object", "properties": {
            "color": { "type": "string", "title": "Which color?", "oneOf": [{ "const": "Red", "title": "Red" }, { "const": "Blue", "title": "Blue" }] },
            "color_note": { "type": "string", "title": "Additional answer or note" },
            "size": { "type": "string", "title": "Which size?", "oneOf": [{ "const": "Small", "title": "Small" }, { "const": "Large", "title": "Large" }] },
            "size_note": { "type": "string", "title": "Additional answer or note" }
        }, "required": ["color", "size"] } });
        let fields = form_fields(&form, None).unwrap();
        let asked: Vec<&str> = fields.iter().map(|f| f.asked.text.as_str()).collect();
        assert_eq!(asked, ["Which color?", "Which size?"]);
        // a choice goes as itself; his own words go into that choice's note
        let content = form_content(&fields, &["Red".into(), "Extra large".into()]).unwrap();
        assert_eq!(Value::Object(content), json!({ "color": "Red", "size_note": "Extra large" }));
        // the same in a form that needs none of its fields (codex-acp's questions it keeps working through)
        let mut loose = form.clone();
        loose["requestedSchema"].as_object_mut().unwrap().remove("required");
        assert_eq!(form_fields(&loose, None).unwrap().len(), 2);
        // a field for words the form needs is a question of its own
        let mut needs_note = form.clone();
        needs_note["requestedSchema"]["required"] = json!(["color", "color_note", "size"]);
        assert_eq!(form_fields(&needs_note, None).unwrap().len(), 3);
    }

    #[test]
    fn a_tools_own_way_of_asking_shows_its_question_rather_than_turn_timing_or_a_short_heading() {
        let in_title: fn(&Value) -> Option<String> = |schema| schema["title"].as_str().map(str::to_string);
        let field = json!({ "type": "string", "title": "Should the release wait for CarPlay?", "description": "Release" });
        let mut form = json!({ "mode": "form",
            "message": "It keeps working while you answer. An answer sent after it finishes is not delivered.",
            "requestedSchema": { "type": "object", "properties": { "release": field } } });
        assert_eq!(form_fields(&form, Some(in_title)).unwrap()[0].asked.text, "Should the release wait for CarPlay?");
        form["message"] = json!("It needs your input to continue.");
        form["requestedSchema"]["required"] = json!(["release"]);
        assert_eq!(form_fields(&form, Some(in_title)).unwrap()[0].asked.text, "Should the release wait for CarPlay?");
    }

    #[test]
    fn a_form_of_one_field_is_asked_in_its_own_message_and_one_it_does_not_fill_is_refused() {
        let one = json!({ "mode": "form", "message": "Which database?", "requestedSchema": { "type": "object", "properties": { "db": { "type": "string", "title": "Database", "enum": ["Postgres", "SQLite"] } } } });
        let fields = form_fields(&one, None).unwrap();
        assert_eq!((fields[0].asked.text.as_str(), fields[0].asked.choices.len()), ("Which database?", 2));
        // a link to open is not a form it fills, nor a field of a kind the protocol does not have
        assert!(form_fields(&json!({ "mode": "url", "message": "Sign in", "url": "https://example.com" }), None).is_none());
        assert!(form_fields(&json!({ "mode": "form", "message": "x", "requestedSchema": { "type": "object", "properties": { "f": { "type": "object" } } } }), None).is_none());
    }

    /// The content blocks of an `agent_message_chunk`, in the protocol's own shapes: words are words, and a
    /// picture, a link to a file here and a file's contents are each something to send him.
    #[test]
    fn the_blocks_an_agent_says_are_read_as_the_protocol_has_them() {
        let block = |v: Value| sent_of(serde_json::from_value::<Block>(v).unwrap());
        let png = airband_core::encode::base64(b"\x89PNG\r\n\x1a\n");
        assert_eq!(block(json!({ "type": "image", "mimeType": "image/png", "data": png, "uri": "file:///x/shot.png" })), Some(ToSend::Contents { name: "picture.png".into(), bytes: b"\x89PNG\r\n\x1a\n".to_vec() }));
        assert!(matches!(block(json!({ "type": "image", "mimeType": "image/jpeg", "data": png })), Some(ToSend::Contents { name, .. }) if name == "picture.jpg"));
        assert_eq!(block(json!({ "type": "image", "mimeType": "image/png", "data": "not base64!" })), None);
        assert_eq!(block(json!({ "type": "resource_link", "uri": "file:///home/ada/shop/out/Q3%20report.pdf", "name": "Q3 report.pdf", "mimeType": "application/pdf", "size": 1024 })), Some(ToSend::File("/home/ada/shop/out/Q3 report.pdf".into())));
        assert_eq!(block(json!({ "type": "resource_link", "uri": "https://example.com/report.pdf", "name": "report.pdf" })), None, "not a file of this computer's");
        assert_eq!(block(json!({ "type": "resource", "resource": { "uri": "file:///x/data.zip", "blob": airband_core::encode::base64(b"PK"), "mimeType": "application/zip" } })), Some(ToSend::Contents { name: "data.zip".into(), bytes: b"PK".to_vec() }));
        assert_eq!(block(json!({ "type": "resource", "resource": { "uri": "file:///x/.env", "text": "notes" } })), Some(ToSend::Contents { name: "env".into(), bytes: b"notes".to_vec() }), "never named as a dotfile");
        assert_eq!(block(json!({ "type": "audio", "mimeType": "audio/wav", "data": "AAAA" })), None);
        assert!(matches!(serde_json::from_value::<Block>(json!({ "type": "text", "text": "hi" })), Ok(Block::Text { text }) if text == "hi"));
        assert_eq!(name_in("file:///x/y/chart%201.png?v=2"), "chart-201.png");
        assert_eq!(name_in("urn:"), "urn-");
        assert_eq!(name_in("file:///"), "file");
    }

    #[test]
    fn the_commands_a_session_lists_are_read_as_the_protocol_has_them() {
        let got = listed(&json!([
            { "name": "review-branch", "description": "Review changes relative to a base branch.", "input": { "hint": "branch name" } },
            { "name": "compact", "description": "Compact the session", "input": null },
            { "name": "init" },
            { "description": "no name: left out" }
        ]));
        assert_eq!(got.iter().map(|l| (l.name.as_str(), l.hint.as_deref())).collect::<Vec<_>>(), [("review-branch", Some("branch name")), ("compact", None), ("init", None)]);
    }

    #[test]
    fn a_turn_its_record_says_is_over_says_what_the_agent_said_through_the_protocol_or_else_what_it_wrote_there() {
        let said = |t: &str| Event::Said { text: t.into(), kind: None, turn: None };
        // a command handed on: nothing came through the protocol, and the record has its answer
        assert_eq!(ended(Event::Stopped { why: None, ended: None, failure: None, resets: None }, " HELLO Ada ".into()), said("HELLO Ada"));
        // a turn that said its words through the protocol says those
        assert_eq!(ended(said("blue"), "blue".into()), said("blue"));
        // one that wrote nothing anywhere stopped, as the protocol said
        assert_eq!(ended(Event::Stopped { why: None, ended: None, failure: None, resets: None }, String::new()), Event::Stopped { why: None, ended: None, failure: None, resets: None });
    }

    #[test]
    fn a_turn_ended_part_way_keeps_its_words_or_says_it_stopped() {
        let mut said = Words::default();
        said.push(" Half the refunds are sent ");
        assert_eq!(cut_short(&mut said), Event::Said { text: "Half the refunds are sent".into(), kind: None, turn: None });
        assert_eq!(cut_short(&mut said), interrupted());
        assert_eq!(ended(interrupted(), "partial".into()), interrupted());
    }

    /// pc astra, a Codex agent airband holds, wrote six notes on the way and then its answer: his summary was
    /// made from all seven, and took a note on the way ("the installed tower is still on the earlier
    /// behavior") for where it ended. What the turn says is what it wrote after its last step.
    #[test]
    fn a_turn_says_what_it_wrote_after_its_last_step_and_not_its_notes_on_the_way() {
        let me = crate::adapters::agent_with("a", "codex");
        let mut said = Words::default();
        let text = |t: &str| json!({ "sessionUpdate": "agent_message_chunk", "content": { "type": "text", "text": t } });
        let step = json!({ "sessionUpdate": "tool_call", "title": "" });
        for u in [text("I'll read the logs."), step.clone(), text("The test build is still running."), step.clone(), text("The fix is on main. "), text("The Mac tower needs a build; I sent that to MBP Astra.")] {
            on_update(&u, &mut said, &me);
        }
        assert_eq!(said.take(), "The fix is on main. The Mac tower needs a build; I sent that to MBP Astra.");
        // a turn that ended on a step says what it wrote before that step
        for u in [text("Checking."), step.clone(), text("Found it: the cache was stale."), step.clone()] {
            on_update(&u, &mut said, &me);
        }
        assert_eq!(said.take(), "Found it: the cache was stale.");
        // and a turn that only took steps said nothing
        on_update(&step, &mut said, &me);
        assert_eq!(said.take(), "");
    }

    /// What Codex was doing showed as `"C:\windows\System32\WindowsPowerShell\v1.0\powershell.exe" -Command
    /// "Get-…` and "Guardian Review", 2807 times on the PC in a day, and never as the notes it wrote.
    #[test]
    fn a_note_before_a_step_is_distinct_from_a_tool_label_and_does_not_end_the_turn() {
        let mut said = Words::default();
        said.push("I found both routes.\nI’ll use the shorter one.");
        let Some(Event::Activity { text, commentary: true }) = activity(&mut said, Some("Read")) else { panic!("lost the agent's words") };
        assert_eq!(text, "I found both routes.\nI’ll use the shorter one.");
        let label = activity(&mut said, Some("Read")).unwrap();
        assert_eq!(serde_json::to_value(&label).unwrap(), json!({"type":"activity","text":"Read","commentary":false}));
        assert_eq!(serde_json::from_value::<Event>(json!({"type":"activity","text":"Read"})).unwrap(), label);
        assert_eq!(said.take(), text);
    }

    #[test]
    fn a_step_shows_as_words_he_could_follow_or_not_at_all() {
        assert!(shows_what_it_does("Read src/main.rs") && shows_what_it_does("Run the tests"));
        for title in ["", r#""C:\windows\System32\WindowsPowerShell\v1.0\powershell.exe" -Command "Get-Content x""#, "Guardian Review", "'bash' -lc 'ls'", "git.exe status"] {
            assert!(!shows_what_it_does(title), "{title}");
        }
        let mut said = Words::default();
        said.push("I found the cause.\n\n Fixing the parser now. ");
        assert_eq!(said.step().as_deref(), Some("I found the cause.\n\n Fixing the parser now."));
        assert_eq!(said.step(), None, "nothing new written: no note");
    }

    #[test]
    fn a_sleep_tool_call_reports_its_duration() {
        let mut said = Words::default();
        let update = json!({ "sessionUpdate": "tool_call", "title": "clock.sleep", "rawInput": { "duration_ms": 31_600_000 } });
        assert_eq!(tool_call_activity(&mut said, &update), Some(Event::Activity { text: "Sleeping 8.8h".into(), commentary: false }));
        let short = json!({ "sessionUpdate": "tool_call", "name": "sleep", "rawInput": { "duration_ms": 14_400_000 } });
        assert_eq!(tool_call_activity(&mut said, &short), Some(Event::Activity { text: "Sleeping 4h".into(), commentary: false }));
    }

    #[test]
    fn his_answer_picks_one_of_the_agents_own_choices_and_only_for_this_once() {
        let params = json!({ "toolCall": { "title": "Run echo hi", "rawInput": { "command": "echo hi" } }, "options": [
            { "optionId": "always", "kind": "allow_always" }, { "optionId": "yes", "kind": "allow_once" }, { "optionId": "no", "kind": "reject_once" }] });
        assert_eq!(option(&params, true).as_deref(), Some("yes"));
        assert_eq!(option(&params, false).as_deref(), Some("no"));
        // an agent that offers no "this once" is not allowed for always in its place
        assert_eq!(option(&json!({ "options": [{ "optionId": "always", "kind": "allow_always" }] }), true), None);
        let me = airband_core::agent::Agent { deliver: Some(Deliver::Held), ..crate::adapters::agent_with("a", "some-tool") };
        let ask = leave(&params, me.clone()).unwrap();
        assert_eq!(ask.what, "run echo hi with command: echo hi");
        assert_eq!(ask.call.as_ref().map(|c| c.tool.as_str()), Some("Run echo hi"));
        assert!(ask.detail.contains("echo hi"));
        // a command is put as the command itself only where its tool's row says which field holds it: nothing
        // is guessed of a tool that says nothing
        let command = json!({ "toolCall": { "title": "echo hi", "kind": "execute", "rawInput": { "command": ["bash", "-lc", "echo hi"] } } });
        assert_eq!(leave(&command, me.clone()).unwrap().what, "echo hi with command: bash, -lc, echo hi");
        let with_row = |harness: &str| airband_core::agent::Agent { deliver: Some(Deliver::Held), ..crate::adapters::agent_with("a", harness) };
        let tool = airband_core::catalog::built().tools.iter().find(|t| t.said(airband_core::catalog::ToolKey::Tools).is_some_and(|all| all["execute"]["asks"].is_string())).expect("a row with words for a command it runs");
        assert_eq!(leave(&command, with_row(&tool.id)).unwrap().what, "run `bash -lc echo hi`");
        // and one that does not give what its row's words need is not asked
        assert!(leave(&json!({ "toolCall": { "title": "echo hi", "kind": "execute", "rawInput": { "cmd": "echo hi" } } }), with_row(&tool.id)).is_none());
        assert!(leave(&json!({ "toolCall": { "title": "x".repeat(5000) } }), me).is_none());
    }

    #[test]
    fn what_a_session_can_be_set_to_is_what_the_agent_lists_under_the_protocols_own_words() {
        let options = json!([
            { "id": "m", "category": "model", "type": "select", "currentValue": "one", "options": [{ "value": "one", "name": "One" }, { "group": "g", "name": "More", "options": [{ "value": "two", "name": "Two" }] }] },
            { "id": "reasoning", "category": "thought_level", "type": "select", "currentValue": "low", "options": [{ "value": "low", "name": "Low" }, { "value": "high", "name": "High" }, { "value": "persistent", "name": "Persistent" }] },
            { "id": "fast-mode", "category": "speed", "type": "select", "currentValue": "off", "options": [{ "value": "off", "name": "Standard" }, { "value": "fast", "name": "Fast" }] },
            { "id": "collaboration_mode", "category": "collaboration_mode", "type": "select", "currentValue": "default", "options": [{ "value": "default", "name": "Default" }, { "value": "plan", "name": "Plan" }] },
            { "id": "mode", "category": "mode", "type": "select", "currentValue": "plan", "options": [{ "value": "plan", "name": "Plan" }] },
            { "id": "model-ish", "name": "Model", "type": "select", "currentValue": "x", "options": [{ "value": "x", "name": "X" }] }
        ]);
        let o = offers(&options, &Value::Null);
        assert_eq!(o.models.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), ["one", "two"]);
        assert_eq!(o.efforts.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["Low", "High", "Persistent"]);
        assert_eq!(o.other.get("speed").unwrap().iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), ["off", "fast"]);
        assert_eq!(o.other.get("collaboration_mode").unwrap().iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), ["default", "plan"]);
        let s = setting(&options, EFFORT).unwrap();
        assert_eq!((s.id.as_str(), s.now.as_deref()), ("reasoning", Some("low")));
        // what it opens with when nothing is asked for: the tool's own default, said as such
        assert_eq!(o.opens_with, [("collaboration_mode".to_string(), "default".to_string()), ("effort".to_string(), "low".to_string()), ("mode".to_string(), "plan".to_string()), ("model".to_string(), "one".to_string()), ("speed".to_string(), "off".to_string())].into());
        // switching to a model that reveals an extra speed tier merges the new choice without losing existing ones or opens_with
        let after_model = json!([
            { "id": "m", "category": "model", "type": "select", "currentValue": "two", "options": [{ "value": "one", "name": "One" }, { "value": "two", "name": "Two" }] },
            { "id": "reasoning", "category": "thought_level", "type": "select", "currentValue": "high", "options": [{ "value": "low", "name": "Low" }, { "value": "high", "name": "High" }] },
            { "id": "fast-mode", "category": "speed", "type": "select", "currentValue": "off", "options": [{ "value": "off", "name": "Standard" }, { "value": "fast", "name": "Fast" }, { "value": "ultrafast", "name": "Ultrafast" }] }
        ]);
        let mut merged = o.clone();
        merge_offers(&mut merged, offers(&after_model, &Value::Null));
        assert_eq!(merged.efforts.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), ["low", "high", "persistent"]);
        assert_eq!(merged.other.get("speed").unwrap().iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), ["off", "fast", "ultrafast"]);
        assert_eq!(merged.opens_with.get("model").map(String::as_str), Some("one"));
        // an agent that lists nothing offers nothing
        assert_eq!(offers(&Value::Null, &Value::Null), Offers::default());
        use crate::hold::SettingKind;
        assert_eq!(no_such(SettingKind::Effort, "huge", Some(&s)).said(), "it has no effort called huge. It can be low, high, persistent");
        assert_eq!(no_such(SettingKind::Model, "x", None).said(), "it cannot be given a model");
        // said to the tower as what it is, and worded there: never as words read back
        let no = no_such(SettingKind::Effort, "huge", Some(&s));
        let state = crate::hold::State::NoSuch(no.clone());
        assert_eq!(serde_json::from_str::<crate::hold::State>(&serde_json::to_string(&state).unwrap()).unwrap(), state);
    }

    #[test]
    fn a_sessions_settings_are_told_by_the_protocols_kinds_and_a_mode_listed_alone_is_one() {
        let options = json!([
            { "id": "which", "category": "model", "type": "select", "currentValue": "one", "options": [{ "value": "one", "name": "One" }, { "value": "two", "name": "Two" }] },
            { "id": "how", "category": "thought_level", "type": "select", "currentValue": "low", "options": [{ "value": "low", "name": "Low" }] },
            { "id": "no-kind", "type": "select", "currentValue": "x", "options": [{ "value": "x", "name": "X" }] }
        ]);
        let modes = json!({ "currentModeId": "ask", "availableModes": [{ "id": "ask", "name": "Ask" }, { "id": "yolo", "name": "Yolo" }] });
        let got = held_settings(&options, &modes);
        assert_eq!(got.iter().map(|s| (s.id.as_str(), s.now.as_deref())).collect::<Vec<_>>(), [("model", Some("one")), ("thought_level", Some("low")), ("mode", Some("ask"))]);
        // a mode it lists as a setting is that one, and its modes alone are not listed again
        let with_mode = json!([{ "id": "m", "category": "mode", "type": "select", "currentValue": "plan", "options": [{ "value": "plan", "name": "Plan" }] }]);
        assert_eq!(held_settings(&with_mode, &modes).iter().map(|s| s.now.as_deref()).collect::<Vec<_>>(), [Some("plan")]);
        // what it does not have, or a value it does not list, is not asked of it at all
        let (tx, rx) = std::sync::mpsc::channel();
        let held = Held { id: "a".into(), login: None, harness: "t".into(), cwd: "/x".into(), rx, tx, to_program: std::sync::Arc::new(std::sync::Mutex::new(None)), state: std::sync::Arc::new(std::sync::Mutex::new(crate::hold::State::Starting)), errors: Default::default() };
        let settings = Settings { options, modes };
        assert_eq!(set(&held, "s", &settings, "speed", "fast", 1), Err(crate::hold::NotSet::NoSuchSetting));
        assert_eq!(set(&held, "s", &settings, "model", "three", 1), Err(crate::hold::NotSet::NoSuchValue));
        assert_eq!(set(&held, "s", &settings, "model", "two", 1), Ok(()));
        assert_eq!(set(&held, "s", &settings, "mode", "yolo", 1), Ok(()));
        assert_eq!(settings.model(), (Some("one".into()), Some("low".into())));
    }

    #[test]
    fn a_request_with_neither_a_command_nor_a_title_is_not_put_to_him_under_made_up_words() {
        let me = airband_core::agent::Agent { deliver: Some(Deliver::Held), ..crate::adapters::agent_with("a", "some-tool") };
        assert!(leave(&json!({ "toolCall": { "rawInput": {} } }), me).is_none());
    }

    #[test]
    fn its_choice_for_from_now_on_is_offered_in_its_own_words_and_picked_only_for_that() {
        let params = json!({ "options": [{ "optionId": "a", "kind": "allow_always", "name": "Always Allow" }, { "optionId": "y", "kind": "allow_once", "name": "Allow" }, { "optionId": "n", "kind": "reject_once", "name": "Reject" }] });
        assert_eq!(always(&params).as_deref(), Some("this from now on"));
        assert_eq!(option_of(&params, "allow_always").as_deref(), Some("a"));
        assert_eq!(option(&params, true).as_deref(), Some("y"), "a plain yes is this once");
        let named = json!({ "options": [{ "optionId": "a", "kind": "allow_always", "name": "Always allow: git commands" }] });
        assert_eq!(always(&named).as_deref(), Some("git commands"));
        assert_eq!(always(&json!({ "options": [{ "optionId": "y", "kind": "allow_once" }] })), None);
        // codex-acp's names say what each covers: the first is the one picked, and the one said
        let codex = json!({ "options": [{ "optionId": "approved", "kind": "allow_once", "name": "Yes, proceed" }, { "optionId": "approved-execpolicy-amendment", "kind": "allow_always", "name": "Yes, and don't ask again for commands that start with `touch /x/made`" }, { "optionId": "approved-for-session", "kind": "allow_always", "name": "Yes, and don't ask again for this command in this session" }, { "optionId": "abort", "kind": "reject_once", "name": "No, and tell Codex what to do differently" }] });
        assert_eq!(always(&codex).as_deref(), Some("commands that start with `touch /x/made`"));
        assert_eq!(option_of(&codex, "allow_always").as_deref(), Some("approved-execpolicy-amendment"));
        assert_eq!(always(&json!({ "options": [{ "optionId": "s", "kind": "allow_always", "name": "Yes, and allow this host for this conversation" }] })).as_deref(), Some("this host for this conversation"));
    }

    #[test]
    fn acp_subagents_are_tracked_across_codex_and_generic_updates() {
        let mut sub = Subagents::default();
        // Codex CollabAgentReporter agentsStates: spawn two, finish one
        let start = json!({
            "sessionUpdate": "tool_call",
            "toolCallId": "tc1",
            "title": "spawnAgent",
            "status": "in_progress",
            "rawInput": {
                "prompt": "Check build logs",
                "receiverThreadIds": ["th1", "th2"],
                "agentsStates": { "th1": { "status": "running" }, "th2": { "status": "pendingInit" } }
            }
        });
        let evs = sub.apply("root", Some("root"), &start);
        assert_eq!(evs.len(), 2);
        assert!(evs.iter().all(|e| matches!(e, Event::Subagent { done: false, .. })));
        // Duplicate running state does not double-count
        assert!(sub.apply("root", Some("root"), &start).is_empty());
        // Codex subagent_update completes th1
        let done_th1 = json!({ "sessionUpdate": "subagent_update", "sessionId": "th1", "state": { "state": "completed" } });
        assert_eq!(sub.apply("root", Some("root"), &done_th1), vec![Event::Subagent { done: true, what: String::new() }]);
        // Codex SubagentActivityReporter finishes th2
        let done_th2 = json!({ "sessionUpdate": "tool_call_update", "toolCallId": "tc2", "rawInput": { "agentThreadId": "th2", "activityKind": "completed" } });
        assert_eq!(sub.apply("root", Some("root"), &done_th2), vec![Event::Subagent { done: true, what: String::new() }]);
        // Antigravity / generic invoke_subagent tool_call + async completion returning conversationId
        let agy_start = json!({ "sessionUpdate": "tool_call", "toolCallId": "call-9", "name": "invoke_subagent", "status": "in_progress", "rawInput": { "TypeName": "research", "Role": "Code Reviewer" } });
        assert_eq!(sub.apply("root", Some("root"), &agy_start), vec![Event::Subagent { done: false, what: "Code Reviewer".into() }]);
        let agy_spawned = json!({ "sessionUpdate": "tool_call_update", "toolCallId": "call-9", "status": "completed", "rawOutput": { "conversationId": "conv-child-9" } });
        assert!(sub.apply("root", Some("root"), &agy_spawned).is_empty(), "async invoke_subagent stays counted after returning conversationId");
        let agy_kill = json!({ "sessionUpdate": "tool_call_update", "toolCallId": "call-10", "title": "manage_subagents", "status": "completed", "rawInput": { "Action": "kill", "ConversationIds": ["conv-child-9"] } });
        assert_eq!(sub.apply("root", Some("root"), &agy_kill), vec![Event::Subagent { done: true, what: String::new() }]);
        // Codex completed spawnAgent returns receiverThreadIds -> starts counting, closeAgent finishes it
        let codex_spawn = json!({ "sessionUpdate": "tool_call_update", "toolCallId": "call-11", "title": "spawnAgent", "status": "completed", "rawOutput": { "receiverThreadIds": ["th-99"] } });
        assert_eq!(sub.apply("root", Some("root"), &codex_spawn), vec![Event::Subagent { done: false, what: String::new() }]);
        let codex_close = json!({ "sessionUpdate": "tool_call_update", "toolCallId": "call-12", "title": "closeAgent", "status": "completed", "rawInput": { "id": "th-99" } });
        assert_eq!(sub.apply("root", Some("root"), &codex_close), vec![Event::Subagent { done: true, what: String::new() }]);
        // Real Codex ACP titles: Start/Interact/Complete subagent <name> (stays active across Start's completed tool_call_update)
        assert_eq!(sub.apply("root", Some("root"), &json!({ "sessionUpdate": "tool_call", "toolCallId": "c1", "title": "Start subagent helper_a", "status": "in_progress" })), vec![Event::Subagent { done: false, what: "Start subagent helper_a".into() }]);
        assert!(sub.apply("root", Some("root"), &json!({ "sessionUpdate": "tool_call_update", "toolCallId": "c1", "title": "Start subagent helper_a", "status": "completed" })).is_empty());
        assert_eq!(sub.active.len(), 1);
        assert!(sub.apply("root", Some("root"), &json!({ "sessionUpdate": "tool_call", "toolCallId": "c2", "title": "Interact with subagent helper_a", "status": "completed" })).is_empty());
        assert_eq!(sub.apply("root", Some("root"), &json!({ "sessionUpdate": "tool_call", "toolCallId": "c3", "title": "Complete subagent helper_a", "status": "completed" })), vec![Event::Subagent { done: true, what: String::new() }]);
        assert!(sub.active.is_empty());
        // Real Antigravity ACP titles with "Run " prefix and JSON-string rawOutput
        assert_eq!(sub.apply("root", Some("root"), &json!({ "sessionUpdate": "tool_call", "toolCallId": "a1", "title": "Run invoke_subagent", "status": "in_progress", "rawInput": { "TypeName": "research", "Role": "Scout" } })), vec![Event::Subagent { done: false, what: "Scout".into() }]);
        assert!(sub.apply("root", Some("root"), &json!({ "sessionUpdate": "tool_call_update", "toolCallId": "a1", "title": "Run invoke_subagent", "status": "completed", "rawOutput": "{\"conversationId\":\"conv-scout\"}" })).is_empty());
        assert_eq!(sub.apply("root", Some("root"), &json!({ "sessionUpdate": "tool_call_update", "toolCallId": "a2", "title": "Run manage_subagents", "status": "completed", "rawInput": { "Action": "kill", "ConversationIds": ["conv-scout"] } })), vec![Event::Subagent { done: true, what: String::new() }]);
        assert!(sub.active.is_empty());
    }

    #[test]
    fn stop_during_backoff_drops_only_the_retry() {
        let mut at = Some(std::time::Instant::now() + busy_backoff(1));
        let mut queue = VecDeque::from([Prompt::new("retry".into(), "first".into()), Prompt::new("next".into(), "second".into())]);
        assert!(cancel_retry(&mut at, &mut queue));
        assert!(at.is_none());
        assert!(!cancel_retry(&mut at, &mut queue));
        assert_eq!(queue, [Prompt::new("next".into(), "second".into())]);
    }

    #[test]
    fn an_account_block_is_a_failed_turn_and_load_cannot_change_session() {
        assert!(needs_login(&json!({"code": -32000, "message": "private account details"})));
        assert!(!needs_login(&json!({"code": -32601})));
        assert!(matches!(sign_in_required(), Event::Stopped { why: Some(reason), ended: Some(airband_core::agent::TurnEnded::Failed), failure: Some(airband_core::failure::Failure::SignIn), .. } if reason == crate::hold::SIGN_IN));
        assert!(check_loaded("old", &json!({})).is_ok());
        assert!(check_loaded("old", &json!({"sessionId":"old"})).is_ok());
        assert_eq!(check_loaded("old", &json!({"sessionId":"new"})).unwrap_err(), crate::hold::WRONG_SESSION);
    }

    #[test]
    fn previous_input_pending_matches_busy_executor_and_backs_off() {
        assert!(previous_input_pending("Failed to send user message: executor has not processed the previous input yet"));
        assert!(previous_input_pending("EXECUTOR HAS NOT PROCESSED THE PREVIOUS INPUT YET"));
        assert!(!previous_input_pending("rate limit exceeded"));
        assert_eq!(busy_backoff(1), std::time::Duration::from_millis(300));
        assert_eq!(busy_backoff(2), std::time::Duration::from_millis(600));
        assert_eq!(busy_backoff(3), std::time::Duration::from_millis(1_200));
        assert_eq!(busy_backoff(4), std::time::Duration::from_millis(2_000));
        assert_eq!(busy_backoff(9), std::time::Duration::from_millis(2_000));
        assert_eq!(busy_backoff(10), Duration::from_secs(5));
        assert_eq!(busy_backoff(u8::MAX), Duration::from_secs(15));
    }

    #[test]
    fn a_tools_settings_and_an_echo_of_the_prompt_are_not_work_on_it() {
        for kind in ["user_message_chunk", "session_info_update", "available_commands_update", "config_option_update", "current_mode_update"] {
            assert!(!began_turn(&json!({ "sessionUpdate": kind })));
        }
        for kind in ["agent_message_chunk", "agent_thought_chunk", "tool_call", "plan"] {
            assert!(began_turn(&json!({ "sessionUpdate": kind })));
        }
    }

    fn fake_held() -> (Held, std::sync::mpsc::Sender<Msg>, Agent) {
        let (tx, rx) = std::sync::mpsc::channel();
        let held = Held {
            id: "a1".into(),
            harness: "test-acp".into(),
            login: None,
            cwd: "/tmp".into(),
            rx,
            tx: tx.clone(),
            to_program: std::sync::Arc::new(std::sync::Mutex::new(None)),
            state: std::sync::Arc::new(std::sync::Mutex::new(crate::hold::State::Starting)),
            errors: std::sync::Arc::new(std::sync::Mutex::new(String::new())),
        };
        let me = Agent { cwd: Some("/tmp".into()), deliver: Some(Deliver::Held), ..crate::adapters::agent_with("a1", "test-acp") };
        (held, tx, me)
    }

    #[test]
    fn stop_while_idle_posts_interrupted_immediately() {
        let (held, tx, me) = fake_held();
        tx.send(Msg::Tell(Tell::Stop)).unwrap();
        tx.send(Msg::Tell(Tell::End)).unwrap();
        let mut events = Vec::new();
        let fast = DriveTimeouts { stop_retry: Duration::from_millis(40), stop_timeout: Duration::from_millis(90), unconfirmed: Duration::from_millis(120) };
        drive_with(&held, "s1", &me, VecDeque::new(), Settings { options: json!([]), modes: json!({}) }, fast, |_, ev| events.push(ev));
        assert!(events.iter().any(|e| matches!(e, Event::Stopped { ended: Some(airband_core::agent::TurnEnded::Interrupted), .. })), "got {events:?}");
    }

    #[test]
    fn cancel_timeout_ends_stuck_turn_without_hanging_forever() {
        let (held, tx, me) = fake_held();
        let (ev_tx, ev_rx) = std::sync::mpsc::channel();
        let tx_bg = tx.clone();
        std::thread::spawn(move || {
            tx_bg.send(Msg::Tell(Tell::Say("hello".into(), "r1".into()))).unwrap();
            while let Ok(ev) = ev_rx.recv() {
                if matches!(ev, Event::Working) { break; }
            }
            tx_bg.send(Msg::Tell(Tell::SendNow)).unwrap();
            // ACP server ignores session/cancel completely; wait for stop_timeout to end the turn
            while let Ok(ev) = ev_rx.recv() {
                if matches!(ev, Event::Stopped { .. }) { break; }
            }
            tx_bg.send(Msg::Tell(Tell::End)).unwrap();
        });
        let mut events = Vec::new();
        let fast = DriveTimeouts { stop_retry: Duration::from_millis(40), stop_timeout: Duration::from_millis(120), unconfirmed: Duration::from_secs(5) };
        drive_with(&held, "s1", &me, VecDeque::new(), Settings { options: json!([]), modes: json!({}) }, fast, |_, ev| {
            let _ = ev_tx.send(ev.clone());
            events.push(ev);
        });
        assert!(
            events.iter().any(|e| matches!(e, Event::Stopped { why: Some(w), ended: Some(airband_core::agent::TurnEnded::Interrupted), .. } if w == CANCEL_STUCK_WHY)),
            "expected CANCEL_STUCK_WHY, got {events:?}"
        );
    }

    #[test]
    fn silent_unconfirmed_prompt_is_cancelled_and_reported_as_failed() {
        let (held, tx, me) = fake_held();
        let (ev_tx, ev_rx) = std::sync::mpsc::channel();
        let tx_bg = tx.clone();
        std::thread::spawn(move || {
            tx_bg.send(Msg::Tell(Tell::Say("hello".into(), "r1".into()))).unwrap();
            while let Ok(ev) = ev_rx.recv() {
                if matches!(ev, Event::Working) { break; }
            }
            // Wait past unconfirmed timeout (100ms) and simulate ACP answering cancelled to the auto-cancel
            std::thread::sleep(Duration::from_millis(160));
            tx_bg.send(Msg::Out(json!({ "jsonrpc": "2.0", "id": 11, "result": { "stopReason": "cancelled" } }).to_string())).unwrap();
            while let Ok(ev) = ev_rx.recv() {
                if matches!(ev, Event::Stopped { .. }) { break; }
            }
            tx_bg.send(Msg::Tell(Tell::End)).unwrap();
        });
        let mut events = Vec::new();
        let fast = DriveTimeouts { stop_retry: Duration::from_millis(80), stop_timeout: Duration::from_millis(400), unconfirmed: Duration::from_millis(100) };
        drive_with(&held, "s1", &me, VecDeque::new(), Settings { options: json!([]), modes: json!({}) }, fast, |_, ev| {
            let _ = ev_tx.send(ev.clone());
            events.push(ev);
        });
        assert!(
            events.iter().any(|e| matches!(e, Event::Stopped { why: Some(w), ended: Some(airband_core::agent::TurnEnded::Failed), .. } if w == UNCONFIRMED_WHY)),
            "expected UNCONFIRMED_WHY, got {events:?}"
        );
    }

    #[test]
    fn confirmed_prompt_is_not_timed_out_by_unconfirmed_watchdog() {
        let (held, tx, me) = fake_held();
        let (ev_tx, ev_rx) = std::sync::mpsc::channel();
        let tx_bg = tx.clone();
        std::thread::spawn(move || {
            tx_bg.send(Msg::Tell(Tell::Say("hello".into(), "r1".into()))).unwrap();
            while let Ok(ev) = ev_rx.recv() {
                if matches!(ev, Event::Working) { break; }
            }
            // Confirm prompt immediately with agent_thought_chunk well before the unconfirmed deadline
            tx_bg.send(Msg::Out(json!({ "jsonrpc": "2.0", "method": "session/update", "params": { "sessionId": "s1", "update": { "sessionUpdate": "agent_thought_chunk", "content": { "type": "text", "text": "thinking" } } } }).to_string())).unwrap();
            while let Ok(ev) = ev_rx.recv() {
                if matches!(ev, Event::Took { .. } | Event::Stopped { .. }) { break; }
            }
            // Sleep past the unconfirmed deadline to prove the watchdog stays disarmed once confirmed
            std::thread::sleep(Duration::from_millis(320));
            tx_bg.send(Msg::Out(json!({ "jsonrpc": "2.0", "method": "session/update", "params": { "sessionId": "s1", "update": { "sessionUpdate": "agent_message_chunk", "content": { "type": "text", "text": "done!" } } } }).to_string())).unwrap();
            tx_bg.send(Msg::Out(json!({ "jsonrpc": "2.0", "id": 11, "result": { "stopReason": "end_turn" } }).to_string())).unwrap();
            while let Ok(ev) = ev_rx.recv() {
                if matches!(ev, Event::Said { .. } | Event::Stopped { .. }) { break; }
            }
            tx_bg.send(Msg::Tell(Tell::End)).unwrap();
        });
        let mut events = Vec::new();
        let fast = DriveTimeouts { stop_retry: Duration::from_millis(100), stop_timeout: Duration::from_millis(400), unconfirmed: Duration::from_millis(250) };
        drive_with(&held, "s1", &me, VecDeque::new(), Settings { options: json!([]), modes: json!({}) }, fast, |_, ev| {
            let _ = ev_tx.send(ev.clone());
            events.push(ev);
        });
        assert!(events.iter().any(|e| matches!(e, Event::Took { receipt } if receipt == "r1")), "expected Took, got {events:?}");
        assert!(events.iter().any(|e| matches!(e, Event::Said { text, .. } if text == "done!")), "expected Said, got {events:?}");
        assert!(!events.iter().any(|e| matches!(e, Event::Stopped { why: Some(w), .. } if w == UNCONFIRMED_WHY)), "must not time out confirmed turn: {events:?}");
    }

    #[test]
    fn cancel_timeout_with_partial_text_keeps_words_and_resets_stuck_process() {
        let (held, tx, me) = fake_held();
        let (ev_tx, ev_rx) = std::sync::mpsc::channel();
        let tx_bg = tx.clone();
        std::thread::spawn(move || {
            tx_bg.send(Msg::Tell(Tell::Say("hello".into(), "r1".into()))).unwrap();
            while let Ok(ev) = ev_rx.recv() {
                if matches!(ev, Event::Working) { break; }
            }
            // Agent streams partial text, then ignores session/cancel after Stop; a follow-up message is queued.
            tx_bg.send(Msg::Out(json!({ "jsonrpc": "2.0", "method": "session/update", "params": { "sessionId": "s1", "update": { "sessionUpdate": "agent_message_chunk", "content": { "type": "text", "text": "Partial work before hanging." } } } }).to_string())).unwrap();
            while let Ok(ev) = ev_rx.recv() {
                if matches!(ev, Event::Took { .. }) { break; }
            }
            tx_bg.send(Msg::Tell(Tell::SendNow)).unwrap();
            tx_bg.send(Msg::Tell(Tell::Say("next message".into(), "r2".into()))).unwrap();
            while let Ok(ev) = ev_rx.recv() {
                if matches!(ev, Event::Stopped { why: Some(ref w), .. } if w == CANCEL_STUCK_WHY) { break; }
            }
            // Give the loop a moment to ensure the queued follow-up is NOT sent into the stuck process.
            std::thread::sleep(Duration::from_millis(40));
            tx_bg.send(Msg::Tell(Tell::End)).unwrap();
        });
        let mut events = Vec::new();
        let fast = DriveTimeouts { stop_retry: Duration::from_millis(40), stop_timeout: Duration::from_millis(120), unconfirmed: Duration::from_secs(5) };
        drive_with(&held, "s1", &me, VecDeque::new(), Settings { options: json!([]), modes: json!({}) }, fast, |_, ev| {
            let _ = ev_tx.send(ev.clone());
            events.push(ev);
        });
        assert!(
            events.iter().any(|e| matches!(e, Event::Activity { text, commentary: true } if text == "Partial work before hanging.")),
            "expected partial text preserved as commentary Activity, got {events:?}"
        );
        assert!(
            events.iter().any(|e| matches!(e, Event::Stopped { why: Some(w), ended: Some(airband_core::agent::TurnEnded::Interrupted), .. } if w == CANCEL_STUCK_WHY)),
            "expected CANCEL_STUCK_WHY so tower retires wedged holder, got {events:?}"
        );
        assert_eq!(
            events.iter().filter(|e| matches!(e, Event::Working)).count(),
            1,
            "queued next message must not be sent into the wedged process: {events:?}"
        );
    }
}
