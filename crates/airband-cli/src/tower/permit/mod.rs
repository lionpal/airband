//! Permission, asked from the phone. A harness that would stop and ask at the keyboard can ask the tower first:
//! the request goes into the feed as a question with Allow and Deny, and his answer goes back to the harness.
//!
//! What this must never do is decide. The tower passes on his answer and nothing else: there is no default, no
//! "whatever you think best", and nothing a model says counts as a yes. The one exception is his own: with
//! his switch for allowing everything on (`Config::approve_all`, experimental), each request that offers Allow
//! is answered with Allow as it comes (`Inner::allow_waiting`), which is his answer given ahead of time. The line he reads is built from what the
//! harness sent, word for word, not rewritten, because it is what will run on his computer. If no radio is
//! there to be asked, the harness is told so at once and asks in its own way.
//!
//! Here: a request put to him, waited on and withdrawn. `answer` is his answer to one; `records` watches the
//! tools' own records of the calls.
use super::*;
use airband_core::agent::{PermissionAsk, PermissionState};
pub(super) use airband_core::agent::QuestionBehavior;

mod answer;
mod records;
pub(super) use answer::{Leave, answer, asked_leave, client_kind};
use records::*;
pub(super) use records::{Watching, look_at_records};

/// One request for permission.
pub(super) struct Permit {
    pub(super) agent_id: String,
    /// The log line that puts it to him.
    pub(super) entry: String,
    /// His answer, once he has given it.
    pub(super) decided: Option<Decided>,
    pub(super) asked: Instant,
    /// When the harness last asked where this stands. It asks every few seconds while it waits; one that has
    /// stopped asking has stopped waiting.
    pub(super) polled: Instant,
    /// It is a question of the agent's, not a request for leave: whatever he says is the answer.
    pub(super) question: Option<QuestionBehavior>,
    /// A question of the agent's that takes several of the answers its line offers: he may pick any of them.
    pub(super) multiple: bool,
    /// When the tool stops waiting on it, in seconds since 1970, if the tool said.
    pub(super) until: Option<u64>,
    /// For a request to start an agent here that an agent on another of his computers asked for: which computer
    /// and agent asked, as the card names them. Nothing for a request of an agent's tool here.
    pub(super) asker: Option<String>,
    /// Its tool also offers to allow it from now on: what that would allow, in words ([`PermissionAsk::always`]).
    pub(super) always: Option<String>,
}
/// His answer to a request, waiting for its harness to collect it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Decided {
    pub(super) allow: bool,
    /// His reason, if he refused with one.
    pub(super) reason: String,
    /// The answers he picked of a question that takes several, in the order it offered them. Empty otherwise.
    pub(super) picked: Vec<String>,
    /// He allowed it from now on, as its tool offered.
    pub(super) always: bool,
}

/// A request nobody has settled is over this long after it was asked, however its tool still asks after it.
const ASKED_FOR_AT_MOST: Duration = Duration::from_secs(3600);
/// A request whose tool has not asked after it for this long is over: the tool has stopped waiting.
const POLLED_WITHIN: Duration = Duration::from_secs(60);
/// How many of an agent's own answers to its question are buttons, and how long each may be to fit on one.
/// With more, or a longer one, he answers in words.
const CHOICES: usize = 4;
const CHOICE_LONGEST: usize = 28;
/// A question longer than this is shown by its opening; all of it is one tap away.
const QUESTION_SHOWN: usize = 220;

impl Permit {
    /// How it ended once nobody waits on it: past the time its tool gave it, the tool settled it itself.
    /// Otherwise its hook stopped asking after it with no word: its tool ended the hook, and still shows its own
    /// prompt. (One settled there is seen in the tool's record within seconds, before this, and withdrawn as
    /// such.) It is asked at the keyboard now, as when the hook says so itself.
    pub(super) fn unwaited(&self) -> Ended {
        if self.until.is_some_and(|t| airband_core::clock::now_secs() >= t) { Ended::RanOut } else { Ended::AtKeyboard }
    }
    /// Is the harness still waiting on this? A decided one waits to be collected; an undecided one is over
    /// when the harness has stopped asking after it, the time its tool gave it is up, or an hour has gone by.
    pub(super) fn live(&self) -> bool {
        let in_time = self.until.is_none_or(|t| airband_core::clock::now_secs() < t);
        // a time the asker gave that is later than the hour holds it open until then (a question an agent put to
        // him on purpose, `schedules::ask`)
        let open = self.asked.elapsed() < ASKED_FOR_AT_MOST || self.until.is_some_and(|t| airband_core::clock::now_secs() < t);
        open && (self.decided.is_some() || (in_time && self.polled.elapsed() < POLLED_WITHIN))
    }
}

/// Why a request was not put to him, as the log says it. The harness then asks at its own keyboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum NotAsked {
    /// His settings say requests are not put to him (`permission_wait` is 0).
    TurnedOff,
    /// No radio is following the chat or on a call, and no phone has said where it can be woken.
    NobodyToAsk,
    /// The agent it is for could not be put on the radio.
    NoAgent,
    /// The time the tool gave it was over before it came.
    PastItsTime,
    /// He hid the agent it is for: nothing of it reaches his radio.
    Hidden,
}

impl NotAsked {
    fn said(self) -> &'static str {
        match self {
            NotAsked::TurnedOff => "asking on the phone is turned off (permission_wait is 0)",
            NotAsked::NobodyToAsk => "no radio is there and no phone can be woken",
            NotAsked::NoAgent => "the agent it is for could not be put on the radio",
            NotAsked::PastItsTime => "the time its tool gave it was over before it came",
            NotAsked::Hidden => "the agent it is for is hidden",
        }
    }
}

/// A harness asks. The question goes into the feed, and the id comes back for fetching the answer.
pub(super) fn ask(app: &Arc<App>, ask: PermissionAsk) -> PermissionState {
    // A tool that settles its own prompt meanwhile writes down how: watched here, not by the hook, which the tool
    // can end with no word. Its first look is now, as the request comes: the call it is for is the one open now,
    // or the next one written.
    let watch = ask.settled_in.as_ref().and_then(|record| crate::adapters::settled(&ask.agent.harness, record)).map(|mut watch| {
        // a first look finds the call; nothing is settled before the call it is for is known
        let _first: Option<crate::adapters::Settled> = watch();
        watch
    });
    match put(app, &ask, watch) {
        Ok(state) => state,
        Err(why) => {
            log(format!("{}: asks permission; not put to him, so it is asked at the keyboard: {}", short_id(&ask.agent.id), why.said()));
            PermissionState { state: agent::Leave::Nobody, ..PermissionState::default() }
        }
    }
}

fn put(app: &Arc<App>, ask: &PermissionAsk, watch: Option<crate::adapters::Watch>) -> Result<PermissionState, NotAsked> {
    if app.cfg().permission_wait == 0 {
        return Err(NotAsked::TurnedOff);
    }
    if wait_for(app.cfg().permission_wait, ask.until) == 0 {
        return Err(NotAsked::PastItsTime);
    }
    let mut inner = app.change();
    if inner.is_hidden(Some(ask.agent.id.as_str())) {
        return Err(NotAsked::Hidden);
    }
    // every request for leave is allowed by itself: his answer is already given, whether or not a radio is there
    let allowed = app.cfg().approve_all && ask.question.is_none();
    // a worker with a designated manager (reports_to) routes its questions and approvals to that manager
    // even when no phone/radio is connected
    let delegated = (!allowed)
        .then(|| inner.effective_reporting(&ask.agent.id).filter(|r| !r.lead.is_empty()))
        .flatten();
    // no radio is following the chat or on a call, and no phone can be woken to be told: there is nobody to ask
    if !allowed && delegated.is_none() && !inner.following() && !inner.connected() && !app.push.can_wake(&app.cfg()) {
        return Err(NotAsked::NobodyToAsk);
    }
    if inner.check_in(&ask.agent).is_none() {
        return Err(NotAsked::NoAgent);
    }
    let agent_id = ask.agent.id.clone();
    let question = ask.question.as_ref().map(|_| ask.question_behavior.unwrap_or(QuestionBehavior::Blocking));
    let nonblocking = question == Some(QuestionBehavior::Nonblocking);
    // what it sent him to look at goes with what it asks, as with anything it says: "which of these?"
    let (session, pictures, files) = {
        let Some(s) = inner.session(&agent_id) else { return Err(NotAsked::NoAgent) };
        if !nonblocking {
            s.waiting = true;
        }
        let seen = std::mem::take(&mut s.pictures);
        // and so does what it sent him by name, first
        let sent = crate::tower::sent::take_waiting(&mut inner, &agent_id);
        let pictures = crate::tower::pictures::for_message(seen, sent.pictures, Vec::new());
        let Some(s) = inner.session(&agent_id) else { return Err(NotAsked::NoAgent) };
        (s.clone(), pictures, sent.files)
    };
    if !nonblocking {
        // A blocking request replaces the previous blocking request. Independent questions can still be answered.
        let earlier: Vec<String> = inner.permits.iter().filter(|(_, p)| p.agent_id == agent_id && p.question != Some(QuestionBehavior::Nonblocking) && p.decided.is_none()).map(|(id, _)| id.clone()).collect();
        for id in earlier {
            inner.close_permit(&id, Ended::Replaced);
        }
        inner.no_longer_waiting(&agent_id);
        if let Some(s) = inner.session(&agent_id) {
            s.at_keyboard = None;
        }
    }
    // The tool's nudge that it asks leave at its keyboard can come before its request does (they come by two
    // hooks, in no set order). When the agent's latest line is that nudge, the card takes its place: one line,
    // the request itself. A question of the agent's is asked in the same prompt and nudged for the same way.
    let nudge = inner.log.iter().rev().find(|e| e.agent.as_deref() == Some(agent_id.as_str())).filter(|e| !nonblocking && e.note == Some(airband_core::radio::Note::LeaveAtKeyboard)).map(|e| e.id.clone());
    if let Some(line) = &nudge {
        log(format!("{}: its request takes the place of its tool's nudge that it asks at the keyboard", short_id(&agent_id)));
        inner.log.retain(|e| &e.id != line);
        // the card is a notification of its own, not the nudge's
        inner.pushed.remove(line);
    }
    let (id, entry_id) = (config::random_hex(8), nudge.unwrap_or_else(|| config::random_hex(8)));
    let what = ask.what.trim();
    // a question of the agent's is put as the question it is, with its own answers; anything else as "may I"
    // several of its answers can be picked only where he has them to tap
    let mut multiple = false;
    let (line, options, detail, more) = match &ask.question {
        Some(q) => {
            log(format!("{}: asks him a question", short_id(&session.agent.id)));
            let choices: Vec<String> = q.choices.iter().filter(|c| c.chars().count() <= CHOICE_LONGEST).take(CHOICES).cloned().collect();
            let all = if q.choices.is_empty() { q.text.clone() } else { format!("{}\n\n{}", q.text, q.choices.iter().map(|c| format!("- {c}")).collect::<Vec<_>>().join("\n")) };
            // a long question is shown by its opening; all of it is one tap away, as for any message
            let line = airband_core::prose::clip(&q.text, QUESTION_SHOWN);
            let more = !q.choices.is_empty() || q.text.chars().count() > QUESTION_SHOWN;
            let options = if choices.len() == q.choices.len() { choices } else { Vec::new() };
            multiple = q.multiple && !options.is_empty();
            (line, options, all, more)
        }
        None => {
            log(format!("{}: asks permission ({} characters)", short_id(&session.agent.id), what.chars().count()));
            let line = Request::waiting(what).line().unwrap_or_default();
            let more = !ask.detail.trim().is_empty();
            let detail = if more { ask.detail.clone() } else { line.clone() };
            (line, vec![ALLOW.into(), DENY.into()], detail, more)
        }
    };
    // on a call it is read out like any other question
    if !pictures.is_empty() {
        log(format!("{}: {} with what it asks", short_id(&agent_id), if pictures.len() == 1 { "1 picture".to_string() } else { format!("{} pictures", pictures.len()) }));
    }
    let delegated = delegated.or_else(|| {
        (!allowed)
            .then(|| inner.effective_reporting(&agent_id).filter(|r| !r.lead.is_empty()))
            .flatten()
    });
    let aloud = if delegated.is_some() { Aloud::No } else { Aloud::Waiting };
    inner.record(Entry { pictures, files, short: Some(line.clone()), more, options: options.clone(), permit: Some(id.clone()), leave: ask.question.is_none().then(|| Request { harness: ask.agent.harness.clone(), call: ask.call.clone().map(airband_core::tool_call::ToolCall::bounded), ..Request::waiting(what) }), aloud, ..Entry::said(entry_id.clone(), &session, Some(Kind::NeedsYou), detail.clone()) });
    inner.permits.insert(id.clone(), Permit { agent_id: agent_id.clone(), entry: entry_id.clone(), decided: None, asked: Instant::now(), polled: Instant::now(), question, multiple, until: ask.until, asker: None, always: ask.always.clone().filter(|a| ask.question.is_none() && !a.trim().is_empty()) });
    let mut deferred_delivery: Option<(String, String, String, airband_core::peer::Family)> = None;
    if allowed {
        // allowed as it comes: its line says so, nobody is woken, and the harness collects the yes as any other
        inner.allow_waiting();
    } else if let Some(r) = delegated {
        // route the worker's decision directly to its designated manager so it doesn't wake or block on the user's phone
        inner.pushed.insert(&entry_id);
        let prompt = if ask.question.is_some() {
            format!(
                "{} has a blocking question (decision id: {id}):\n{detail}\n\nSettle this for it using Airband MCP tool `decide_worker` with id=\"{id}\" and answer (or picks for multiple-choice).",
                r.worker
            )
        } else {
            format!(
                "{} requests approval (decision id: {id}):\n{line}\n{}\n\nApprove or deny this using Airband MCP tool `decide_worker` with id=\"{id}\" and allow=true or allow=false (plus optional answer/reason).",
                r.worker,
                if detail != line { detail.as_str() } else { "" }
            )
        };
        log(format!("{}: decision {id} routed to manager {}", short_id(&agent_id), r.lead));
        deferred_delivery = Some((r.lead.clone(), r.worker.clone(), prompt, r.family()));
    } else {
        // he had the chat open a moment ago and may have put the phone down since: it is woken if so
        push::consider(app, &mut inner, &entry_id);
    }
    inner.tell();
    drop(inner);
    if let Some((lead, worker, prompt, family)) = deferred_delivery {
        crate::tower::org::deliver_diverted(app, &lead, &worker, true, prompt, family);
    }
    if let Some(watch) = watch.filter(|_| !allowed) {
        watch_settled(app.clone(), id.clone(), entry_id.clone(), watch);
    }
    Ok(PermissionState { id, state: agent::Leave::Pending, wait_seconds: wait_for(app.cfg().permission_wait, ask.until), ..PermissionState::default() })
}

/// Settle a worker's pending question or approval request on behalf of its designated manager (or a top-level
/// lead). Never allows an agent to approve its own request, an agent definition card, or a secret file transfer.
pub(in crate::tower) fn decide_by_agent(app: &Arc<App>, ask: airband_core::org::DecideRequest) -> airband_core::org::DecideAnswer {
    use airband_core::org::DecideAnswer;
    let id = ask.id.trim().to_string();
    if id.is_empty() {
        return DecideAnswer::Refused { why: "missing decision id".into() };
    }
    let mut inner = app.change();
    let Some((caller_id, caller_name, _)) = ask.from.as_ref().and_then(|from| peers::sender(&inner, from)) else {
        return DecideAnswer::Refused { why: "airband does not know this session as one of its agents".into() };
    };
    let Some((worker_id, is_question, has_asker)) = inner.permits.get(&id).filter(|p| p.decided.is_none()).map(|p| (p.agent_id.clone(), p.question.is_some(), p.asker.is_some())) else {
        return DecideAnswer::Refused { why: "that decision is no longer waiting".into() };
    };
    if has_asker || worker_id.is_empty() {
        return DecideAnswer::Refused { why: "only the user can approve agent definitions or secret transfers".into() };
    }
    if worker_id == caller_id {
        return DecideAnswer::Refused { why: "an agent cannot decide its own request".into() };
    }
    if inner.can_ping_user(&worker_id) {
        return DecideAnswer::Refused { why: "that agent is not managed under a lead; only the user can answer it".into() };
    }
    let is_manager = inner.effective_parent(&worker_id).is_some_and(|lead| {
        inner.find(&caller_id).is_some_and(|s| {
            let team = inner.team_name(&s.team).unwrap_or_default();
            let callsign = s.callsign.text();
            let r = airband_core::org::AgentRef {
                id: &s.agent.id,
                defined_as: inner.defined_as.get(&caller_id).map(String::as_str),
                callsign: &callsign,
                short_name: &s.callsign.number,
                team,
            };
            airband_core::org::matches_agent(&lead, &r)
        })
    });
    if !is_manager && !inner.is_top_level(&caller_id) {
        return DecideAnswer::Refused { why: "only the worker's designated manager or a top-level lead can settle its decisions".into() };
    }
    let (allow, reason, picked) = if is_question {
        (false, ask.answer.trim().to_string(), ask.picks)
    } else {
        (ask.allow, ask.answer.trim().to_string(), Vec::new())
    };
    let worker_name = inner.find(&worker_id).map(|s| s.callsign.text()).unwrap_or_else(|| worker_id.clone());
    inner.close_permit(&id, Ended::Answered { allow, reason: reason.clone(), picked: picked.clone(), on: None });
    let summary = if is_question {
        if !picked.is_empty() {
            format!("{caller_name} answered {worker_name}: {}", picked.join(", "))
        } else {
            format!("{caller_name} answered {worker_name}: {}", airband_core::prose::clip(&reason, 80))
        }
    } else if allow {
        format!("{caller_name} approved {worker_name}'s request")
    } else if reason.is_empty() {
        format!("{caller_name} denied {worker_name}'s request")
    } else {
        format!("{caller_name} denied {worker_name}'s request: {}", airband_core::prose::clip(&reason, 80))
    };
    let team = inner.find(&worker_id).map(|s| s.team.clone());
    inner.record(Entry {
        id: config::random_hex(8),
        from: caller_name,
        team,
        to: vec![worker_name.clone()],
        to_agents: vec![worker_id],
        kind: Some(Kind::Fyi),
        short: Some(summary.clone()),
        full: summary.clone(),
        ..Entry::default()
    });
    inner.tell();
    DecideAnswer::Done { worker: worker_name, summary }
}

/// How long the harness is to wait on him now: his setting, and never past the tool's own time for it.
fn wait_for(setting: u64, until: Option<u64>) -> u64 {
    until.map_or(setting, |t| setting.min(t.saturating_sub(airband_core::clock::now_secs())))
}

/// Where a request stands. Held open for up to `wait` seconds while there is no answer.
pub(super) async fn state(app: &Arc<App>, id: &str, wait: u64) -> PermissionState {
    let until = tokio::time::Instant::now() + Duration::from_secs(wait.min(airband_core::radio::wire::FeedQuery::WAIT_MOST as u64));
    // the harness is asking now, and again when this answers: that is what says it still waits on him
    let polled = |app: &App| {
        if let Some(permit) = app.change().permits.get_mut(id) {
            permit.polled = Instant::now();
        }
    };
    polled(app);
    let mut changes = app.watch_changes();
    loop {
        let (decided, tool_until) = match app.read().permits.get(id) {
            None => return PermissionState { id: id.into(), state: agent::Leave::Gone, ..PermissionState::default() },
            Some(permit) => (permit.decided.clone(), permit.until),
        };
        if let Some(Decided { allow, reason, picked, always }) = decided {
            // handed over: the harness has its answer
            app.change().permits.remove(id);
            return PermissionState { id: id.into(), state: if allow { agent::Leave::Allow } else { agent::Leave::Deny }, message: reason, wait_seconds: 0, picked, always: allow && always };
        }
        // woken when the state changes, and only then looked at again
        if tokio::time::timeout_at(until, changes.changed()).await.is_err() {
            polled(app);
            return PermissionState { id: id.into(), state: agent::Leave::Pending, wait_seconds: wait_for(app.cfg().permission_wait, tool_until), ..PermissionState::default() };
        }
    }
}

/// The harness has stopped waiting: it asks in its own way, or the request was settled there. The question in
/// the feed is no longer one he can answer from here, and says which.
pub(super) fn withdraw(app: &App, id: &str, why: airband_core::agent::LeaveWithdrawn) {
    use airband_core::agent::LeaveWithdrawn as Withdrawn;
    let mut inner = app.change();
    if let Some(p) = inner.permits.get(id) {
        let agent = p.agent_id.clone();
        log(format!("{}: its request for leave is taken back: {}", short_id(&agent), match why {
            Withdrawn::Unanswered => "no answer from the phone in time; it asks at the keyboard",
            Withdrawn::SettledThere => "it was settled at the keyboard",
            Withdrawn::RanOut => "the time its tool gave it ran out",
            Withdrawn::RefusedByTool => "its tool refused it itself",
            Withdrawn::ToolLost => "its tool could no longer be heard; it is asked on the phone again once it can be",
        }));
    }
    inner.close_permit(id, match why {
        Withdrawn::Unanswered => Ended::AtKeyboard,
        Withdrawn::SettledThere => Ended::SettledThere,
        Withdrawn::RanOut => Ended::RanOut,
        Withdrawn::RefusedByTool => Ended::RefusedByTool,
        Withdrawn::ToolLost => Ended::ToolLost,
    });
    inner.tell();
}

/// How a request ended (`Inner::close_permit`).
pub(super) enum Ended {
    /// He answered: yes or no, his reason with a no, the several he picked of a question that takes several,
    /// and the kind of client he answered on, when it said.
    Answered { allow: bool, reason: String, picked: Vec<String>, on: Option<airband_core::join::ClientKind> },
    /// The harness stopped waiting for the phone and is asking at its keyboard.
    AtKeyboard,
    /// The tool says it was settled at its keyboard: answered there, or refused by the tool itself.
    SettledThere,
    /// The time the tool gave it ran out: the tool settled it itself.
    RanOut,
    /// The tool refused it itself, by its own rules, with nobody's answer.
    RefusedByTool,
    /// The tool could no longer be heard while it was on his phone: it is put to him again once it can be.
    ToolLost,
    /// The same agent asked something newer.
    Replaced,
    /// Nobody asks after it any more: the task from another of his computers it was for ended or was canceled.
    Gone,
    /// The agent that asked has ended.
    AgentGone,
}

impl Ended {
    /// How its line says it ended, when it was not by his answer from here.
    fn unanswered(&self) -> Option<RequestEnded> {
        match self {
            Ended::Answered { .. } => None,
            Ended::AtKeyboard => Some(RequestEnded::AtKeyboard),
            Ended::SettledThere => Some(RequestEnded::SettledThere),
            Ended::RanOut => Some(RequestEnded::RanOut),
            Ended::RefusedByTool => Some(RequestEnded::RefusedByTool),
            Ended::ToolLost => Some(RequestEnded::ToolLost),
            Ended::Replaced => Some(RequestEnded::Replaced),
            Ended::Gone => Some(RequestEnded::Gone),
            Ended::AgentGone => Some(RequestEnded::AgentGone),
        }
    }
    /// Whether the agent is waiting on him once it ended this way: it asks at its own keyboard now, or may (its
    /// tool could not be heard), or it asked something newer.
    fn still_waits(&self) -> bool {
        matches!(self, Ended::AtKeyboard | Ended::ToolLost | Ended::Replaced)
    }
}

/// What he is told when a question of the agent's moved from his phone to its keyboard: the words after the
/// note's own ("Needs you at the keyboard: ").
const AT_KEYBOARD_NOW: &str = "its question is open on the computer, not here. Your messages wait until you answer it there.";

/// What he is told when an agent the tower runs is left on a request his phone no longer offers: it waits for an
/// answer on this computer, on no screen anyone sees.
const STUCK_HELD: &str = "Stuck: waiting on a question no screen shows. Open its chat and tap Stop.";

/// What the Allow and Deny buttons send: the two answers that need no reading.
pub(super) use airband_core::radio::{ALLOW, DENY};

/// A line that is, or was, a request for leave: what it asked to do, and how it ended once it is over. The
/// line's words are made from this, so its ending is never read back out of its text.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Request {
    /// What it asked leave to do. Nothing for a line kept before this was written down.
    pub(super) what: Option<String>,
    /// How the request ended; nothing while it waits.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) ended: Option<RequestEnded>,
    /// The kind of client he answered it on, when he answered it from one that said.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) on: Option<airband_core::join::ClientKind>,
    /// The coding tool of the agent that asked, by its id. Empty for a line kept before this was written down.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub(super) harness: String,
    /// The call it asked leave to make, typed, when its tool's row has no words for it: radios draw it as itself.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) call: Option<airband_core::tool_call::ToolCall>,
}

/// How a request for leave ended: typed in one place, the same on the wire (`Message::ended`) and in the log.
pub(crate) use airband_core::radio::RequestEnded;

impl Request {
    /// A request still waiting on him.
    pub(super) fn waiting(what: &str) -> Request {
        Request { what: Some(what.to_string()), ..Request::default() }
    }
    /// The line he sees for it, when what it asked is known.
    pub(super) fn line(&self) -> Option<String> {
        self.what.as_deref().map(|what| Say::Leave { what, ended: self.ended }.said())
    }
    /// How it ended, as a radio is told it: nothing while it waits, or for a line kept before what it asked was
    /// written down.
    pub(super) fn over(&self) -> Option<airband_core::radio::LeaveEnded> {
        let (how, what) = (self.ended?, self.what.as_deref()?);
        Some(airband_core::radio::LeaveEnded { how, asked: Say::Asked { what }.said(), on: self.on, harness: self.harness.clone() })
    }
}

impl Inner {
    /// Every request that waits and offers Allow is allowed, as his switch for allowing everything says
    /// (`Config::approve_all`): a tool's request for leave, a secret file transfer, an agent's card. A question
    /// of an agent's, which has its own answers, is left for him. How many were allowed.
    pub(in crate::tower) fn allow_waiting(&mut self) -> usize {
        let waiting: Vec<String> = self
            .permits
            .iter()
            .filter(|(_, p)| p.decided.is_none() && p.question.is_none())
            .filter(|(_, p)| self.log.iter().any(|e| e.id == p.entry && e.options.iter().any(|o| o == ALLOW)))
            .map(|(id, _)| id.clone())
            .collect();
        for id in &waiting {
            log(format!("request {}: allowed by itself, as his switch for allowing everything says", short_id(id)));
            self.close_permit(id, Ended::Answered { allow: true, reason: String::new(), picked: Vec::new(), on: None });
        }
        waiting.len()
    }
    /// A request ends: he answered it, the harness stopped waiting and asks at its keyboard, it asked
    /// something newer, or it is gone. This is the one way any of those happens. The line stops offering an
    /// answer (and, unanswered, says where the question went), it leaves the call queue, and the agent is
    /// waiting on him from now only if it is asking at its keyboard.
    pub(super) fn close_permit(&mut self, id: &str, ended: permit::Ended) {
        let (agent_id, entry, question) = match &ended {
            // his answer waits here for the harness to collect it
            permit::Ended::Answered { allow, reason, picked, .. } => {
                let Some(permit) = self.permits.get_mut(id) else { return };
                permit.decided = Some(permit::Decided { allow: *allow, reason: reason.clone(), picked: picked.clone(), always: false });
                (permit.agent_id.clone(), permit.entry.clone(), permit.question)
            }
            _ => {
                let Some(permit) = self.permits.remove(id) else { return };
                (permit.agent_id, permit.entry, permit.question)
            }
        };
        match ended {
            // answered: a request for leave offers nothing more, and says what he said
            permit::Ended::Answered { allow, on, .. } => self.end_line(&entry, Dropped::Answered, |e| {
                if let Some(request) = e.leave.as_mut() {
                    e.options.clear();
                    request.ended = Some(if allow { permit::RequestEnded::Allowed } else { permit::RequestEnded::Refused });
                    request.on = on;
                    if let Some(line) = request.line() {
                        e.short = Some(line);
                    }
                }
            }),
            _ => {
                if let Some(how) = ended.unanswered() {
                    self.close_line(&entry, how);
                }
            }
        }
        // Its answer or expiry closes only the question card. The turn may still be working or have finished.
        if question == Some(QuestionBehavior::Nonblocking) {
            // Without a live permit, the feed also recognizes informal questions from their kind.
            // Keep this question closed when that feed is read back after a restart.
            if let Some(e) = self.log.iter_mut().find(|e| e.id == entry) {
                e.held = Some(Held::Dismissed);
            }
            return;
        }
        let at_keyboard = matches!(ended, permit::Ended::AtKeyboard);
        // one the tower runs has no keyboard anyone sees: what it asked is stuck there, and he is told so, once
        let held = self.find(&agent_id).is_some_and(|s| s.agent.deliver == Some(airband_core::agent::Deliver::Held) && !s.waiting);
        if held && ended.unanswered().is_some_and(|how| matches!(how, RequestEnded::AtKeyboard | RequestEnded::Gone)) {
            log(format!("{}: stuck on what it asked, with no keyboard to answer it at", short_id(&agent_id)));
            crate::tower::intake::enqueue(self, &agent_id, true, STUCK_HELD.into(), Some(Kind::Stalled), Vec::new(), None);
            return;
        }
        if let Some(s) = self.session(&agent_id) {
            s.waiting = ended.still_waits();
            // asked at its keyboard now: it waits on him there until its tool shows it has moved on
            s.at_keyboard = at_keyboard.then(|| entry.clone());
        }
        // A request for leave says in its own line that it is asked at the keyboard now. A question of the
        // agent's has no words of airband's in its line: he is told in a line of its own, as when its tool asks
        // at the keyboard first, or its card would only lose its answers and leave him thinking it waits on him.
        if at_keyboard && question.is_some() {
            crate::tower::intake::enqueue(self, &agent_id, true, AT_KEYBOARD_NOW.into(), Some(Kind::NeedsYou), Vec::new(), Some(airband_core::radio::Note::AtKeyboard));
        }
    }
    /// The agent `agent_id` has moved on from the choice it was on at its keyboard: its next step, or its tool's
    /// record of the call, shows it. Whether it was on one.
    pub(super) fn off_keyboard(&mut self, agent_id: &str) -> bool {
        let was = self.session(agent_id).and_then(|s| s.at_keyboard.take()).is_some();
        if was {
            log(format!("{}: its choice at the keyboard is over", short_id(agent_id)));
        }
        was
    }
    /// Every request nobody waits on any more is over, at once: its tool's time for it ran out, its harness
    /// stopped asking after it, or it has waited an hour. Its line stops offering an answer on every radio and
    /// says how it ended. Whether any was.
    pub(super) fn close_unwaited(&mut self) -> bool {
        let over: Vec<(String, Option<permit::Ended>)> = self.permits.iter().filter(|(_, p)| !p.live()).map(|(id, p)| (id.clone(), p.decided.is_none().then(|| p.unwaited()))).collect();
        let closed = !over.is_empty();
        for (id, ended) in over {
            match ended {
                Some(ended) => self.close_permit(&id, ended),
                // his answer, never collected: its line already says what he answered, and keeps saying it
                None => {
                    self.permits.remove(&id);
                }
            }
        }
        closed
    }
    /// The agent `agent_id` has ended: every request of its still open is over, and says so.
    pub(super) fn close_permits_of(&mut self, agent_id: &str) {
        let theirs: Vec<String> = self.permits.iter().filter(|(_, p)| p.agent_id == agent_id && p.decided.is_none()).map(|(id, _)| id.clone()).collect();
        for id in theirs {
            self.close_permit(&id, permit::Ended::AgentGone);
        }
    }
    /// At start: no harness is waiting on anything asked before the tower stopped, so every request for leave
    /// still offering an answer is over.
    pub(super) fn close_requests_from_before(&mut self) {
        let open: Vec<String> = self.log.iter().filter(|e| e.leave.is_some() && !e.options.is_empty()).map(|e| e.id.clone()).collect();
        for id in open {
            self.close_line(&id, permit::RequestEnded::TowerRestarted);
        }
    }
    /// The line of a request that is over.
    pub(super) fn close_line(&mut self, entry: &str, how: permit::RequestEnded) {
        self.end_line(entry, Dropped::PermissionEnded, |e| {
            e.options.clear();
            if let Some(request) = e.leave.as_mut() {
                request.ended = Some(how);
                if let Some(line) = request.line() {
                    e.short = Some(line);
                }
            }
        });
    }
    /// A line that was waiting on a request stops waiting: it is changed as `change` says, it leaves the
    /// call queue for the reason given if he had not heard it yet, and every radio sees it again.
    fn end_line(&mut self, entry: &str, why: Dropped, change: impl FnOnce(&mut Entry)) {
        if let Some(e) = self.log.iter_mut().find(|e| e.id == entry) {
            e.permit = None;
            change(e);
        }
        if self.log.iter().any(|e| e.id == entry && e.aloud.unheard()) {
            self.set_aloud(entry, Aloud::dropped(why));
        }
        self.touch(entry);
    }
}

/// Close at once every request nobody waits on any more ([`Inner::close_unwaited`]), so no radio shows one as
/// waiting after its tool stopped. Looked at first with the state only read: a hold to change it wakes every
/// radio, so one is taken only when there is something to close. Run with the look at the tools' records.
pub(in crate::tower) fn close_unwaited(app: &App) {
    if app.read().permits.values().all(Permit::live) {
        return;
    }
    let mut inner = app.change();
    if inner.close_unwaited() {
        log("a request for leave nobody waits on any more is closed; one its tool still shows is asked at the keyboard");
        inner.tell();
    }
}

#[cfg(test)]
mod tests;
