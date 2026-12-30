//! Who an untagged reply is for, or that it asks for a new agent. What is certain without reading comes first (the
//! message he tapped). After that a model reads his words: against what each agent has been saying, and against the
//! projects, models and efforts a new agent could be started with.
use super::*;
use judge::{Shaped, Followup, REPLY_WITH, flag, number, numbers, object, or_null, text, words_or_null};

/// The room as the model is shown it: who has spoken since he last did, who he last spoke with, and the rest.
struct Scene {
    /// Every agent that has said something since he last spoke, newest first, with what it said.
    spoken: Vec<(Session, Entry)>,
    /// The agent he last spoke with, and the last thing he said, when he said something.
    focus: Option<(Session, Option<Spoke>)>,
    /// Every agent he could mean.
    all: Vec<Session>,
    /// The rest: agents that have not spoken since, each with the last thing it said, if any.
    quiet: Vec<(Session, Option<Entry>)>,
    /// What each is called, short, among every agent he can see.
    names: airband_core::routing::Names,
    /// When each last did anything the chat shows (said something, or was told something by him), by id.
    active: HashMap<String, u64>,
    /// The agent here whose message to him was the newest when he began these words, as his radio said
    /// (`Utterance::began_after`), with that message when this computer has it. Nothing when the radio said
    /// none, or one he cannot mean here.
    began: Option<(Session, Option<Entry>)>,
    /// The last lines in front of him when he spoke, oldest first, each with who said it: as his radio gave them
    /// (`Utterance::recent`, across every computer his screen shows), or else this computer's own.
    recent: Vec<airband_core::radio::RecentLine>,
}

/// The last thing he said: when, to whom, and its opening.
struct Spoke {
    at: u64,
    to: Vec<String>,
    said: String,
}

/// Everyone he could mean, in the order the model is shown them. Each is listed under a number, and the model
/// answers with numbers: nothing it writes is matched against a name.
enum Listed<'a> {
    Here(&'a Session),
    Elsewhere(&'a airband_core::radio::Other),
}

/// What a new agent could be started with, across every tool this computer can start: which tool he means is
/// settled after.
struct Menus {
    tools: Vec<String>,
    models: Listing,
    efforts: Listing,
}

/// One menu across every launcher: each launcher's own choices, each listed apart under its own number and by
/// its name alone. Two launchers' choices are never one because their names are alike: the model answers with
/// every number that is the one he named, and which launcher starts the agent is a rule applied after
/// (`launch::starter`). No place on this list decides it.
#[derive(Default)]
struct Listing {
    /// Each choice as the routing model is shown it: its name as offered.
    names: Vec<String>,
    /// Each choice, in the same order: the launcher that offers it, with that launcher's own id for it.
    offered: Vec<launch::Offered>,
}
impl Listing {
    fn of(menus: &[(LauncherId, airband_core::tools::Offers)], of: fn(&airband_core::tools::Offers) -> &Vec<airband_core::tools::Choice>) -> Listing {
        let offered: Vec<launch::Offered> = menus.iter().flat_map(|(launcher, offers)| of(offers).iter().map(|c| launch::Offered { launcher: launcher.clone(), choice: c.clone() })).collect();
        Listing { names: offered.iter().map(|o| o.choice.name.clone()).collect(), offered }
    }
    /// A choice's name, for an example in the question.
    fn first_name(&self) -> Option<&str> {
        self.names.first().map(String::as_str)
    }
    fn last_name(&self) -> Option<&str> {
        self.names.last().map(String::as_str)
    }
    /// What the model's numbers for these come to: every launcher's offer it said is the one he named.
    fn picked(&self, numbers: &[usize]) -> Option<Pick> {
        let mut offered: Vec<launch::Offered> = Vec::new();
        for n in numbers {
            if let Some(o) = judge::listed(Some(*n), &self.offered)
                && !offered.contains(o)
            {
                offered.push(o.clone());
            }
        }
        (!offered.is_empty()).then_some(Pick::Heard(launch::Heard { offered }))
    }
}

/// A list of numbers the model answered with, where null says it named none: a model asked in words writes
/// `"model": null` for "none" as often as `[]`, and either way nothing is named. Anything else that is not a list
/// of numbers does not read.
fn numbers_or_null<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<usize>, D::Error> {
    Ok(Option::<Vec<usize>>::deserialize(d)?.unwrap_or_default())
}

#[derive(Deserialize)]
struct New {
    #[serde(default)]
    tool: Option<usize>,
    #[serde(default)]
    tool_said: Option<String>,
    #[serde(default)]
    project: Option<usize>,
    #[serde(default)]
    project_said: Option<String>,
    #[serde(default, deserialize_with = "numbers_or_null")]
    model: Vec<usize>,
    #[serde(default)]
    model_said: Option<String>,
    #[serde(default, deserialize_with = "numbers_or_null")]
    effort: Vec<usize>,
    #[serde(default)]
    effort_said: Option<String>,
    #[serde(default)]
    task: String,
    #[serde(default)]
    repo: Option<String>,
    #[serde(default)]
    name: Option<String>,
}

/// The model's answer.
#[derive(Deserialize)]
struct Out {
    #[serde(default, deserialize_with = "numbers_or_null")]
    to: Vec<usize>,
    #[serde(default)]
    all: bool,
    #[serde(default)]
    sure: bool,
    /// The user called on several agents together, in so many words: everyone, or a team by its name. Only
    /// then do his words go to more than one agent without asking him first; left out, it is false.
    #[serde(default)]
    outright: bool,
    /// An agent is marked as the last to write to him before he began, and his words name another agent or are
    /// plainly about something other than its work or what it said. Left out, it is false.
    #[serde(default)]
    not_for_marked: bool,
    #[serde(default)]
    new: Option<New>,
}

impl Shaped for Out {
    fn shape() -> Value {
        let new = object(&[
            ("tool", number()),
            ("tool_said", words_or_null()),
            ("project", number()),
            ("project_said", words_or_null()),
            ("model", numbers()),
            ("model_said", words_or_null()),
            ("effort", numbers()),
            ("effort_said", words_or_null()),
            ("task", text()),
            ("repo", words_or_null()),
            ("name", words_or_null()),
        ]);
        object(&[("to", numbers()), ("all", flag()), ("sure", flag()), ("outright", flag()), ("not_for_marked", flag()), ("new", or_null(new))])
    }
}

/// How long routing may wait for a model before falling back to asking who it is for.
const ROUTE_WITHIN: std::time::Duration = std::time::Duration::from_secs(12);

/// Ask the routing model with a strict time limit so a slow summarizer never holds a message send.
async fn ask_within<T: Shaped>(model: &dyn crate::tower::edges::models::Model, prompt: String, within: std::time::Duration) -> Result<T, String> {
    with_deadline(within, judge::ask_for::<T>(model, prompt)).await
}

async fn with_deadline<T>(within: std::time::Duration, ask: impl std::future::Future<Output = Result<T, String>>) -> Result<T, String> {
    match tokio::time::timeout(within, ask).await {
        Ok(result) => result,
        Err(_) => {
            log(format!("routing timed out after {} s; falling back", within.as_secs()));
            Err("routing timed out".into())
        }
    }
}

/// `projects` are the places a new agent can be started in, listed once for what he said. `began`: the agent
/// whose message to him was the newest when he began these words, as his radio said: they lean towards it.
/// `recent`: the last lines in front of him, as his radio said; none from a radio that does not say.
#[allow(clippy::too_many_arguments)]
pub(in crate::tower) async fn route(app: &Arc<App>, radio: &str, rest: &str, re: Option<&str>, scope: Option<&str>, others: &[airband_core::radio::Other], projects: &[Place], began: Option<&airband_core::radio::BeganAfter>, recent: &[airband_core::radio::RecentLine]) -> Routed {
    // the room he was looking at, when he was in one: only its agents can be meant
    let room = scope.map(str::to_string);
    let scene = match scene(app, radio, re, room.as_deref(), began, recent) {
        Ok(scene) => scene,
        Err(answered) => return Routed::Sure(vec![*answered]),
    };
    // what a new agent could be started in and on, if anything
    // any tool this computer can start will do for knowing that one can be: which one is settled when it starts
    let any_launcher = !app.cfg().launchers.is_empty();
    // a new agent can be started here with a launcher: in a place he has, or in a new project made or cloned
    // for it in the projects folder
    let can_start = any_launcher;
    // with agents of another computer on his screen there is always more than one it could be for
    let more_than_these = can_start || !others.is_empty();
    if let Some(settled) = settled_without_a_model(&scene.all, room.is_some(), more_than_these) {
        return settled;
    }
    // Spoken leading address ("to interactive quick start guide...", "okay to the to interactive quick start guide..."):
    // when it uniquely names one live agent here (and no agent on another computer shares that exact spoken match),
    // deliver in 0 ms without waiting on a routing model.
    let callsigns: Vec<airband_core::routing::Callsign> = scene.all.iter().map(|s| s.callsign.clone()).collect();
    if let Some(spoken) = airband_core::routing::spoken_address(rest, &callsigns)
        && spoken.to.len() == 1
        && !others.iter().any(|o| airband_core::routing::word_overlap_score(rest, &airband_core::routing::Callsign { project: o.group.clone(), number: o.callsign.clone(), named: true, with_team: false }) >= 2)
    {
        return Routed::Sure(vec![scene.all[spoken.to[0]].clone()]);
    }
    // More than one agent could be meant. His words decide, read against what each has been saying: "ship the
    // login fix" goes to whoever is working on the login fix, whoever spoke last.
    let now = now_ms();
    let (listed, lines, marked) = listing(&scene, others, began, now);
    let menus = menus(app);
    // the other thing his words can be: a request for a new agent, on a model and at an effort he may name
    let starting = if can_start { starting(app, &menus, projects, room.as_deref()) } else { String::new() };
    let latest = latest(&scene.recent, &listed, &scene.names);
    let prompt = prompt(&lines, &latest, &last_said(&scene.focus, &scene.names, now), rest, &starting, can_start, marked.is_some());
    let Ok(judged) = ask_within::<Out>(&app.settings, prompt, ROUTE_WITHIN).await else {
        return no_answer(app, rest, &scene, can_start, !others.is_empty());
    };
    answered(judged, &scene, &listed, marked, &menus, projects, can_start)
}

/// The room as it stands, or (as `Err`) the agent he is answering when he tapped one of its messages: that is
/// certain, and it goes to the agent that said it, whatever that agent is called now. When that agent has gone,
/// his words are read against the room like any others.
fn scene(app: &App, radio: &str, re: Option<&str>, room: Option<&str>, began: Option<&airband_core::radio::BeganAfter>, recent: &[airband_core::radio::RecentLine]) -> Result<Scene, Box<Session>> {
    let inner = app.read();
    // an agent he put away is meant only when he answers it, never by a guess; one he hid, not even then; nor
    // one that works for another agent
    let within = |s: &Session| !s.archived && !inner.is_hidden(Some(&s.agent.id)) && !inner.has_lead(s) && s.in_room(room);
    if let Some(target) = re.and_then(|id| inner.log.iter().find(|e| e.id == id)).and_then(|e| inner.sender(e)) {
        return Err(Box::new(target.clone()));
    }
    let since = inner.log.iter().rposition(|e| e.his).map(|i| i + 1).unwrap_or(0);
    let mut spoken: Vec<(Session, Entry)> = Vec::new();
    // what agents said to each other is never something he answers: an agent is listed by what it said to him
    for e in inner.log[since..].iter().rev().filter(|e| e.kind != Some(Kind::Fyi) && !between_agents(e)) {
        if let Some(s) = inner.sender(e).filter(|s| within(s))
            && !spoken.iter().any(|(have, _)| have.agent.id == s.agent.id) {
                spoken.push((s.clone(), e.clone()));
            }
    }
    let focus = inner.focused(radio).filter(|s| within(s)).cloned();
    // the last thing he said and who it went to, so "and keep the price next to it" can be read as carrying on
    let before = inner.log.iter().rev().find(|e| e.his && !e.to_agents.is_empty()).and_then(|e| {
        let to: Vec<String> = e.to_agents.iter().filter_map(|id| inner.find(id)).filter(|s| within(s)).map(|s| inner.called(s).said).collect();
        (!to.is_empty()).then(|| Spoke { at: e.at, to, said: opening(&e.full) })
    });
    let all: Vec<Session> = inner.sessions.iter().filter(|s| within(s)).cloned().collect();
    let quiet: Vec<(Session, Option<Entry>)> = all
        .iter()
        .filter(|s| !spoken.iter().any(|(have, _)| have.agent.id == s.agent.id))
        // each by the last thing it said to him: never its answer to another computer's agent
        .map(|s| (s.clone(), inner.log.iter().rev().find(|e| e.worth_from(&s.agent.id) && !between_agents(e)).cloned()))
        .collect();
    // when each last did anything: an agent idle for days is seldom the one his words are for
    let mut active: HashMap<String, u64> = HashMap::new();
    for e in &inner.log {
        for id in e.agent.iter().chain(e.to_agents.iter()) {
            let at = active.entry(id.clone()).or_default();
            *at = (*at).max(e.at);
        }
    }
    // the agent he began his words after, when it is one he can mean here; its message, when it is this
    // computer's and that agent's
    // A line between agents his radio took for one to him (a radio that cannot tell an agent's answer to another
    // computer's agent from a line to him) is not what he began after.
    let began = began.filter(|b| !inner.log.iter().any(|e| e.id == b.message.as_str() && between_agents(e))).and_then(|b| {
        let s = all.iter().find(|s| s.agent.id.as_str() == b.agent.as_str())?;
        let said = inner.log.iter().rev().find(|e| e.id == b.message.as_str() && !e.his && inner.sender(e).is_some_and(|by| by.agent.id == s.agent.id));
        Some((s.clone(), said.cloned()))
    });
    // the last lines in front of him: his radio's, which has every computer's, or else this computer's own
    let recent = if recent.is_empty() { own_recent(&inner, room) } else { recent.iter().rev().take(RECENT_LINES).rev().cloned().collect() };
    Ok(Scene { spoken, focus: focus.map(|f| (f, before)), all, quiet, names: inner.names(), active, began, recent })
}

/// How many of the last lines in front of him the model is shown.
const RECENT_LINES: usize = 8;

/// A line one agent wrote another, on two of his computers: the message itself, or an agent's own words that
/// answered one. Never one of his to answer, so never what his words are read against.
fn between_agents(e: &Entry) -> bool {
    e.exchange().is_some()
}

/// This computer's last lines in the room (or everyone's), oldest first, for a radio that did not send its own:
/// his and its agents' to him; not routine ones, not those between agents.
fn own_recent(inner: &Inner, room: Option<&str>) -> Vec<airband_core::radio::RecentLine> {
    let now = now_ms();
    let in_room = |id: &str| inner.find(id).is_some_and(|s| s.in_room(room));
    let mut lines: Vec<airband_core::radio::RecentLine> = inner
        .log
        .iter()
        .rev()
        .filter(|e| e.kind != Some(Kind::Fyi) && !between_agents(e))
        .filter_map(|e| {
            let agent = e.agent.as_deref().filter(|a| !e.his && in_room(a));
            let his = e.his && (room.is_none() || e.to_agents.iter().any(|a| in_room(a)));
            (his || agent.is_some()).then(|| airband_core::radio::RecentLine {
                agent: agent.map(Into::into),
                his,
                to: if his { e.to_agents.iter().map(|a| a.as_str().into()).collect() } else { Vec::new() },
                said: e.line(),
                ago: now.saturating_sub(e.at) / 1000,
            })
        })
        .take(RECENT_LINES)
        .collect();
    lines.reverse();
    lines
}

/// The last lines in front of him, for the question, oldest first: each with who said it, an agent by the
/// number it is listed under when it is listed.
fn latest(recent: &[airband_core::radio::RecentLine], listed: &[Listed], names: &airband_core::routing::Names) -> Vec<String> {
    let who = |id: &str| {
        listed.iter().enumerate().find_map(|(i, l)| match l {
            Listed::Here(s) if s.agent.id.as_str() == id => Some(format!("{}. {}", i + 1, names.called(&s.callsign).said)),
            Listed::Elsewhere(o) if o.id.as_str() == id => Some(format!("{}. {}", i + 1, o.callsign)),
            _ => None,
        })
    };
    recent
        .iter()
        .map(|r| {
            let by = if r.his {
                let to: Vec<String> = r.to.iter().filter_map(|a| who(a.as_str())).collect();
                if to.is_empty() { "the user".to_string() } else { format!("the user, to {}", list(&to)) }
            } else {
                r.agent.as_ref().and_then(|a| who(a.as_str())).unwrap_or_else(|| "an agent not listed".to_string())
            };
            format!("- {by} ({} ago): {}", ago(r.ago * 1000), r.said)
        })
        .collect()
}

/// How many of the agents that have spoken since he last did are listed with what they said, and how many are
/// in all: past these an agent is listed by its name alone, which he can still say.
const LISTED_WITH_WORDS: usize = 6;
const LISTED_WITH_WORDS_IN_ALL: usize = 12;
/// How many of the agents another of his computers has are listed.
const LISTED_ELSEWHERE: usize = 8;
/// How many of the likeliest agents he is offered when he is asked who his words are for.
pub(super) const ASKED_AMONG: usize = 3;

/// What an agent's line says of the one he began his words after.
const MARK: &str = "wrote to the user last before the user began this message";

/// Everyone he could mean, numbered, and a line for each: the one he began his words after first, marked so, then
/// the ones that have spoken since he last did, then the rest of the room, then the agents another of his
/// computers has (the one he began after marked among them, when it is one of those). With the place in the list
/// of the one marked.
fn listing<'a>(scene: &'a Scene, others: &'a [airband_core::radio::Other], began: Option<&airband_core::radio::BeganAfter>, now: u64) -> (Vec<Listed<'a>>, Vec<String>, Option<usize>) {
    // each by what it is called, with what else he may call it, and whether it is working or when it last did
    // anything
    let about = |s: &Session| format!("{}; {}", known_by(&s.callsign, &scene.names.called(&s.callsign)), activity(s, scene.active.get(&s.agent.id).copied(), now));
    let name = |s: &Session| scene.names.called(&s.callsign).said;
    let waiting = |e: &Entry| if e.kind == Some(Kind::NeedsYou) { ", waiting on the user" } else { "" };
    let line = |n: usize, s: &Session, e: &Entry, since: bool| {
        format!("{n}. {} ({}; said this {} ago{}{}): {}", name(s), about(s), ago(now.saturating_sub(e.at)), if since { "" } else { ", before the user last spoke" }, waiting(e), e.line())
    };
    // past the first dozen an agent is listed by its name alone: he can still name it
    let bare = |n: usize, s: &Session| format!("{n}. {} ({})", name(s), about(s));
    let mut listed: Vec<Listed> = Vec::new();
    let mut lines: Vec<String> = Vec::new();
    // the one he began his words after, first, with what it wrote him: or, when this computer does not have that
    // message, the last thing it has of it
    if let Some((s, said)) = &scene.began {
        let last = said.as_ref().or_else(|| scene.spoken.iter().find(|(x, _)| x.agent.id == s.agent.id).map(|(_, e)| e)).or_else(|| scene.quiet.iter().find(|(x, _)| x.agent.id == s.agent.id).and_then(|(_, e)| e.as_ref()));
        listed.push(Listed::Here(s));
        lines.push(match last {
            Some(e) => format!("1. {} ({}; {MARK}; said this {} ago{}): {}", name(s), about(s), ago(now.saturating_sub(e.at)), waiting(e), e.line()),
            None => format!("1. {} ({}; {MARK})", name(s), about(s)),
        });
    }
    let unmarked = |s: &Session| scene.began.as_ref().is_none_or(|(m, _)| m.agent.id != s.agent.id);
    let spoken: Vec<&(Session, Entry)> = scene.spoken.iter().filter(|(s, _)| unmarked(s)).collect();
    for (i, (s, e)) in spoken.iter().enumerate() {
        listed.push(Listed::Here(s));
        lines.push(if i < LISTED_WITH_WORDS { line(listed.len(), s, e, true) } else { bare(listed.len(), s) });
    }
    let room_left = LISTED_WITH_WORDS_IN_ALL.saturating_sub(spoken.len().min(LISTED_WITH_WORDS) + listed.len() - spoken.len());
    for (i, (s, e)) in scene.quiet.iter().filter(|(s, _)| unmarked(s)).enumerate() {
        listed.push(Listed::Here(s));
        lines.push(match e {
            Some(e) if i < room_left => line(listed.len(), s, e, false),
            None if i < room_left => format!("{}. {} ({}; has said nothing yet)", listed.len(), name(s), about(s)),
            _ => bare(listed.len(), s),
        });
    }
    let mut marked = scene.began.as_ref().map(|_| 1);
    // the agents he can see that another of his computers has: his words may be for one of them, and may be the
    // one he began them after. That one first, then those whose lines are in front of him, the newest first: past
    // the first few the rest are left out, and the agent he is answering never is
    let place = |o: &airband_core::radio::Other| {
        if began.is_some_and(|b| b.agent == o.id) {
            0
        } else {
            scene.recent.iter().rev().position(|r| r.agent.as_ref() == Some(&o.id)).map_or(usize::MAX, |p| p + 1)
        }
    };
    let mut others: Vec<&airband_core::radio::Other> = others.iter().collect();
    others.sort_by_key(|o| place(o));
    for o in others.into_iter().take(LISTED_ELSEWHERE) {
        listed.push(Listed::Elsewhere(o));
        let (n, letters) = (listed.len(), o.badge.clone());
        let mark = if marked.is_none() && began.is_some_and(|b| b.agent == o.id) {
            marked = Some(n);
            format!("; {MARK}")
        } else {
            String::new()
        };
        lines.push(if o.said.is_empty() { format!("{n}. {} (letters {letters}; on another of the user's computers{mark}; has said nothing yet)", o.callsign) } else { format!("{n}. {} (letters {letters}; on another of the user's computers{mark}; {} ago): {}", o.callsign, ago(o.ago * 1000), o.said) });
    }
    (listed, lines, marked)
}

/// What else an agent here is known by, for its line: its whole callsign when it goes by a shorter name, the
/// letters the app shows for it, and the name he gave it when it has one ("airband" of "companies airband
/// airband"), which he may say alone.
fn known_by(callsign: &Callsign, called: &airband_core::routing::Called) -> String {
    let whole = if called.said == callsign.text() { String::new() } else { format!("whole callsign {}; ", callsign.text()) };
    let own = if callsign.named { format!("; its own name {}", callsign.number) } else { String::new() };
    format!("{whole}letters {}{own}", called.badge)
}

/// Whether an agent is working now, or when it last did anything the chat shows (`active`, in milliseconds since
/// 1970), for its line.
fn activity(s: &Session, active: Option<u64>, now: u64) -> String {
    match active {
        _ if !s.waiting => "working now".into(),
        Some(at) => format!("last active {} ago", ago(now.saturating_sub(at))),
        None => "not active since the tower started".into(),
    }
}

/// What he last said and to whom, or who he last spoke with, for reading his words as carrying on.
fn last_said(focus: &Option<(Session, Option<Spoke>)>, names: &airband_core::routing::Names, now: u64) -> String {
    match focus {
        Some((_, Some(Spoke { at, to, said }))) => format!("The last thing the user said, {} ago, was to {}: \"{said}\"\n", ago(now.saturating_sub(*at)), list(to)),
        Some((s, None)) => format!("The agent the user last spoke with is {}.\n", names.called(&s.callsign).said),
        None => String::new(),
    }
}

/// Every tool, model and effort a new agent could be started with.
fn menus(app: &App) -> Menus {
    let inner = app.read();
    // in the settings' own order, which decides nothing: the model names what he heard, and which launcher
    // starts it is `launch::starter`'s rule
    let menus: Vec<(LauncherId, airband_core::tools::Offers)> = app.cfg().launchers.iter().map(|(name, l)| (LauncherId::new(name.as_str()), held::offers(&inner, name, l))).collect();
    Menus { tools: app.cfg().tools(), models: Listing::of(&menus, |m| &m.models), efforts: Listing::of(&menus, |m| &m.efforts) }
}

/// A numbered list on one line, for the model to answer with a number from.
fn numbered(names: &[String]) -> String {
    judge::numbered(names).join(", ")
}

/// The part of the question about starting a new agent: when his words ask for one, and what it is started with.
/// Each list is numbered, and the model answers with a number from it, or with his own word for something he
/// named that is on none of them.
fn starting(app: &App, menus: &Menus, projects: &[Place], room: Option<&str>) -> String {
    let lately: Vec<String> = {
        let inner = app.read();
        judge::numbered(projects.iter().map(|p| {
            let said: Vec<String> = inner.lately(&p.folder);
            format!("{}{}", p.name, if said.is_empty() { String::new() } else { format!(": lately, {}", said.join(" / ")) })
        }))
    };
    let (tools, models, efforts) = (&menus.tools, &menus.models.names, &menus.efforts.names);
    // the example is written with a tool he has, by the name its row gives it
    let tool = match tools.last().filter(|_| tools.len() > 1) {
        Some(eg) => format!("\"tool\" is the number of the coding tool the user asked for by name (\"start a {eg} agent\", \"have {eg} look into…\"), of {}; else null. \"tool_said\" is the user's own word for a coding tool the user named that is not listed, else null; a model's name is never a tool, even one not listed. ", numbered(tools)),
        None => "\"tool\" is null and so is \"tool_said\". ".to_string(),
    };
    // what he named is passed on as he named it: one that cannot be had is refused in words, never quietly
    // swapped for another
    let offered = |what: &str, names: &[String]| {
        if names.is_empty() {
            format!("\"{what}\" is empty; \"{what}_said\" is the user's own word for the {what} when the user named one, else null. ")
        } else {
            format!("\"{what}\" lists the number of the {what} the user named, of {}; several are listed with one name or alike, one for each way of starting an agent: give the number of every one that is the {what} the user named; empty when the user named none or one that is not listed. \"{what}_said\" is the user's own word for it when the user named one that is not listed, else null. ", numbered(names))
        }
    };
    // the examples are written with a model and an effort he can ask for, by the names their rows give
    let by_model = match (menus.models.first_name(), menus.efforts.last_name()) {
        (Some(m), Some(e)) => format!(
            ", or the user asks for work to be done by a model the user names (\"with {m}, look into…\", \"with {m} {e}, investigate…\", \"have {m} investigate…\", \"get {m} on {e} to review…\"). \
             A remark about a model (\"with {m} it was too slow\") is not a request for one"
        ),
        (Some(m), None) => format!(", or the user asks for work to be done by a model the user names (\"with {m}, look into…\", \"have {m} investigate…\"). A remark about a model (\"with {m} it was too slow\") is not a request for one"),
        (None, _) => String::new(),
    };
    format!(
        "\n\nOr the user is not talking to any of them: the user wants airband to start a NEW agent. Decide this first. The user says so \
         outright (\"new idea: …\", \"start an agent to…\", \"launch…\", \"spin up an agent to…\": direct launch requests like these \
         mean a new agent, whatever the work is and whoever is already working on something like it; so does asking for a repo to be cloned and worked on, \
         \"clone github.com/you/app and fix the sign-in\"){by_model}. \
         However, if the user is talking to an existing agent about its current work and asking IT to hand off, delegate, or spin up another agent \
         (\"we need another agent for art, please hand off to a new one so we can keep talking about…\", \"hand this off to another agent\", \
         \"have a new agent take over the UI while we stay on…\"), that is FOR that existing agent, NOT a new agent for airband to start (\"new\" is null). \
         Work the user simply asks \
         for, with no such sign, is for an agent already running. When the user wants a new agent, \"to\" is empty and \"new\" says \
         what to start: \"project\" is the number of the one the user named, else of the one the work would be done in{room}, going by \
         who the work is for and what it changes more than by what data it happens to read (a fair \
         choice beats asking the user: the user is told where it started), else null when nothing points to \
         any of them or the user named one that is not listed (then \"project_said\" is the user's own word for it, else null); {tool}{models}{efforts}\"task\" is the work in the user's own words, without the words \
         about starting an agent, the tool, the model or the effort, or the repo. \"repo\" is the address of a git repo the user asks to have cloned or worked on, \
         as a URL or as owner/name, with spoken words for its marks written as the marks (\"slash\" as /, \"dot\" as .) and no spaces: \
         for \"clone github.com/you/app and fix the sign-in\", \"repo\" is \"github.com/you/app\" and \"task\" is \"fix the sign-in\"; else null. \
         \"name\" is the name the user gives a NEW project to be made for it (\"start a new project called garden and…\"), written as a folder's \
         name, else null. When \"repo\" or \"name\" is given, \"project\" is null. Otherwise \"new\" is null. The projects:\n{projects}",
        room = room.and_then(|r| app.read().team_name(&TeamId::new(r)).map(|n| format!(" (the user is looking at {n})"))).unwrap_or_default(),
        tool = tool,
        by_model = by_model,
        models = offered("model", models),
        efforts = offered("effort", efforts),
        projects = if lately.is_empty() { "(none yet)".to_string() } else { lately.join("\n") }
    )
}

/// The whole question put to the model. `latest`: the last lines in front of him, oldest first. `marked`: an agent
/// is listed as the last to write to him before he began.
fn prompt(lines: &[String], latest: &[String], last: &str, rest: &str, starting: &str, can_start: bool, marked: bool) -> String {
    format!(
        "The user runs several coding agents. Each is listed under a number, by its callsign, with the last thing it said, the ones that have spoken since the user last did first, newest first:\n{lines}\n{latest}{last}\n\
         The user now says: \"{rest}\"\n\n\
         {first}Who is it for? Each agent's letters are the label the user's phone shows for it. If the user names one by its \
         letters (\"to SR\", \"tell M3\", \"S R, go ahead\"; speech may write them apart, or as words that sound \
         like them) it is for that agent and you can be sure of it. A team's name by itself (\"to catalog\", \"catalog, how is…\": the \
         first word or words of its agents' callsigns) names the team, not one of its agents, even when a number \
         stands near it: among that team's agents it is for the one whose work the user's words are about, and you ask \
         if that is not plain. If the user's words are plainly about one agent's work or answer one agent's question, it is that agent, \
         and you can be sure of it however recently another one spoke: \"refund them all\" is for whoever is working on refunds. \
         {otherwise} \
         {reading}\
         An agent with \"its own name\" is that agent when the user says the name alone (\"airband, …\", \"to removals\"), and \
         you can be sure of it, even when the same word is part of a team's name; ask only when two agents have that \
         name, or it is a team's whole name too. \
         Each agent's line says whether it is working now or when it was last active. When the user's words could be for \
         several agents and one of them is working or was active lately while the others have been idle for hours \
         or days, they are for the active one, and you can be sure of it. \
         A callsign the user says in full (\"catalog two, leave it\"; speech may write its number as a figure, or as a word \
         that sounds like it) is that agent, and you can be sure of it. \
         Name more than one only if the user's words plainly address several: every agent of one team (\"all of catalog, \
         pull main\") is each of that team's agents, and every agent there is (\"everyone, stop\", \"all of you, \
         commit what you have\") is \"all\":true. A sentence that only mentions them all (\"everyone is waiting on \
         the deploy\") addresses whoever its words are for, not all of them.{starting}\n\
         {REPLY_WITH} {{\"to\":[the number each agent it is for is listed under, at the start of its line],\"all\":true or false,\"sure\":true or false,\"outright\":true or false,\"not_for_marked\":true or false{shape}}}\n\
         \"sure\": false if a careful assistant would check with the user before passing this on. \
         \"outright\": true only when the user's words themselves call on several agents together: everyone (\"everyone, stop\", \"all of you…\") \
         or a team by its name (\"all of catalog…\"). It is false when the words are for one agent, and false when several only seem \
         to be meant because their work is alike or they mentioned the same thing. \
         \"not_for_marked\": {not_for_marked}",
        lines = if lines.is_empty() { "(none are running)".to_string() } else { lines.join("\n") },
        latest = if latest.is_empty() { String::new() } else { format!("The last lines on the user's screen before the user said this, oldest first, each with who said it:\n{}\n", latest.join("\n")) },
        // what he was reading is what his words are about: "why does 142 still…" is for the agent that just said 142
        reading = if latest.is_empty() {
            ""
        } else {
            "The last lines on the user's screen are what the user was reading. Words that point back at something in them (a number,              name or thing an agent said there; \"that\", \"it\", \"why…\", \"still…\", \"how come…\") are for the agent that said it, \
             and when that agent wrote the newest of those lines you can be sure of it. "
        },
        starting = starting,
        // the agent whose message he began his words after is the one he is most likely answering: what came
        // while he wrote is not what he was answering
        otherwise = if marked {
            "Otherwise they are for the agent marked as the one that \"wrote to the user last before the user began this message\": the user \
             started writing after reading what it said, and what other agents said while the user was writing does not change that. \
             Read the user's words as for it unless they name another agent or are plainly about something other than its work or \
             what it said; when they fit what it said or its work, you can be sure of it. Words that only make sense as more of what the \
             user was just saying to another agent (\"and make it blue\", \"also the footer\") are for that agent."
        } else {
            "Otherwise a reply right after an agent speaks is to that agent, and with nobody having spoken since the user last did \
             it carries on with the agent the user last spoke with: words that only make sense as more of what the user was just saying \
             (\"and make it blue\", \"also the footer\") are for the same agent, and you can be sure of that too."
        },
        not_for_marked = if marked {
            "true when the user's words name an agent other than the marked one, or are plainly about something other than the marked \
             agent's work or what it said; false otherwise."
        } else {
            "false: no agent is marked."
        },
        // asking for a model or a tool by name starts a new agent even when the work is one already running's:
        // that is read first, before the rules for who it is for pull towards an agent
        first = if can_start { "First, does the user want airband to start a NEW agent (see the end)? If the user does, that settles it — unless the user is asking an existing agent to hand off or delegate part of its own work. Otherwise: " } else { "" },
        shape = if can_start { ",\"new\":null or {\"tool\":…,\"tool_said\":…,\"project\":…,\"project_said\":…,\"model\":…,\"model_said\":…,\"effort\":…,\"effort_said\":…,\"task\":\"…\",\"repo\":…,\"name\":…}" } else { "" }
    )
}

/// What his words are for when no model is needed to read them: none here and nothing else they could mean, or
/// one agent they can only be for. `in_group`: he is in a group, where what he says is for its agents.
fn settled_without_a_model(all: &[Session], in_group: bool, more_than_these: bool) -> Option<Routed> {
    match all {
        [] if !more_than_these => Some(Routed::Ask(Vec::new())),
        // only one agent it could be, and nothing else it could mean
        [only] if !more_than_these => Some(Routed::Sure(vec![only.clone()])),
        // in a group with one agent, what he says there is for it: a new agent is started from New agent, or
        // from the chat of everyone
        [only] if in_group => Some(Routed::Sure(vec![only.clone()])),
        _ => None,
    }
}

/// No model answered. Nothing is read into his words. With one agent here there is only one thing they can be
/// for, unless they could also be for an agent on another of his computers (`elsewhere`), or could have started
/// a new one: that takes a model to read them, so it is so only where one is set up to read and did not answer.
/// Then he is asked, ranked by word match to what he said, then the agent he began his words after, then the
/// most recently active agents (never stale roster order).
fn no_answer(app: &App, rest: &str, scene: &Scene, can_start: bool, elsewhere: bool) -> Routed {
    let could_be_new = can_start && !app.settings.reader().is_none();
    match scene.all.as_slice() {
        [] => Routed::Ask(Vec::new()),
        [only] if !could_be_new && !elsewhere => Routed::Sure(vec![only.clone()]),
        several => {
            let began_id = scene.began.as_ref().map(|(s, _)| s.agent.id.as_str());
            let mut ranked: Vec<Session> = several.to_vec();
            ranked.sort_by_key(|s| {
                let overlap = airband_core::routing::word_overlap_score(rest, &s.callsign);
                let is_began = began_id == Some(s.agent.id.as_str());
                let recent = scene.active.get(&s.agent.id).copied().unwrap_or(0).max(s.active_at);
                (std::cmp::Reverse(overlap), std::cmp::Reverse(is_began), std::cmp::Reverse(recent))
            });
            ranked.truncate(ASKED_AMONG);
            Routed::Ask(ranked)
        }
    }
}

/// What the model's numbers come to. `marked`: the number the agent he began his words after is listed under.
fn answered(mut judged: Out, scene: &Scene, listed: &[Listed], marked: Option<usize>, menus: &Menus, projects: &[Place], can_start: bool) -> Routed {
    if let Some(new) = judged.new.take().filter(|_| can_start) {
        // The model answers with the number a thing is listed under, and that is the thing. Something he named
        // that is on no list comes as his own word, kept as he said it so that starting it is refused in words
        // (`launch`): nothing is started on a guess at what he meant.
        let at = |n: Option<usize>, names: &[String]| judge::listed(n, names).cloned();
        let own = |said: Option<String>| said.map(|x| x.trim().to_string()).filter(|x| !x.is_empty());
        // a repo to clone, or a new project to make: the agent starts there, never in a place it was listed with
        let (repo, name) = (own(new.repo), own(new.name));
        let elsewhere = repo.is_some() || name.is_some();
        return Routed::New(Idea {
            tool: at(new.tool, &menus.tools).or(own(new.tool_said)),
            // one he named that the tower does not know is not swapped for another: he is asked which. He named
            // none, and there is one place it could be: that one.
            project: judge::listed(new.project, projects).cloned().filter(|_| !elsewhere).or_else(|| (!elsewhere && own(new.project_said).is_none() && projects.len() == 1).then(|| projects[0].clone())),
            model: menus.models.picked(&new.model).or(own(new.model_said).map(Pick::Said)),
            effort: menus.efforts.picked(&new.effort).or(own(new.effort_said).map(Pick::Said)),
            // with no work named it is started with nothing to do yet, or he is asked what it should do
            task: new.task.trim().to_string(),
            repo,
            name,
            ..Idea::default()
        });
    }
    if scene.all.is_empty() {
        return Routed::Ask(Vec::new());
    }
    // who the numbers are, each once: a number given twice is still one agent, and its words go to it once
    let mut meant: Vec<&Listed> = Vec::new();
    for l in judged.to.iter().filter_map(|n| judge::listed(Some(*n), listed)) {
        if !meant.iter().any(|m| same(m, l)) {
            meant.push(l);
        }
    }
    let here: Vec<Session> = meant.iter().filter_map(|l| if let Listed::Here(s) = l { Some((*s).clone()) } else { None }).collect();
    // a number on no list: the model did not read the list it was given, so nothing is sent on what it said, and
    // he is asked
    let misread = judged.to.iter().any(|n| judge::listed(Some(*n), listed).is_none());
    // one of the agents on another computer, and none here: the radio takes it there
    if let Some(o) = meant.iter().find_map(|l| if let Listed::Elsewhere(o) = l { Some(*o) } else { None }).filter(|_| judged.sure && here.is_empty() && !misread) {
        return Routed::Elsewhere(o.clone());
    }
    // Several agents go to only when he called on them together outright: otherwise he is asked first
    let several = |to: Vec<Session>| if to.len() > 1 && !judged.outright { Routed::Group(likeliest_first(to, scene)) } else { Routed::Sure(to) };
    if judged.sure && judged.all && !misread {
        return several(scene.all.clone());
    }
    if judged.sure && !here.is_empty() && !misread {
        return several(here);
    }
    // Not sure, and nothing points away from the agent he began his words after: it is the one, rather than
    // asking him. Read as for anyone else, or as for several, he is asked as before.
    let leaning = marked.filter(|_| !judged.not_for_marked && !judged.all && !misread).and_then(|n| judge::listed(Some(n), listed));
    if let Some(m) = leaning
        && meant.iter().all(|l| same(l, m))
    {
        return match m {
            Listed::Here(s) => Routed::Sure(vec![(*s).clone()]),
            Listed::Elsewhere(o) => Routed::Elsewhere((*o).clone()),
        };
    }
    // the likeliest first, so "the first one" or a bare callsign settles it: what he began after, unless his words
    // are plainly not for it
    let first = scene.began.as_ref().map(|(s, _)| s).filter(|_| !judged.not_for_marked);
    let everyone = first.into_iter().chain(scene.spoken.iter().map(|(s, _)| s)).chain(scene.quiet.iter().map(|(s, _)| s));
    let mut likely: Vec<Session> = here;
    everyone.take(ASKED_AMONG).for_each(|s| if !likely.iter().any(|l| l.agent.id == s.agent.id) { likely.push(s.clone()) });
    Routed::Ask(likely)
}

/// Two places on the list are the same agent.
fn same(a: &Listed, b: &Listed) -> bool {
    match (a, b) {
        (Listed::Here(a), Listed::Here(b)) => a.agent.id == b.agent.id,
        (Listed::Elsewhere(a), Listed::Elsewhere(b)) => a.id == b.id,
        _ => false,
    }
}

/// These agents in the order the room lists them: the one he began his words after, then those that spoke since he
/// last did, newest first, then the rest.
fn likeliest_first(mut to: Vec<Session>, scene: &Scene) -> Vec<Session> {
    let order: Vec<&str> = scene.began.iter().map(|(s, _)| s).chain(scene.spoken.iter().map(|(s, _)| s)).chain(scene.quiet.iter().map(|(s, _)| s)).map(|s| s.agent.id.as_str()).collect();
    to.sort_by_key(|s| order.iter().position(|id| *id == s.agent.id.as_str()).unwrap_or(usize::MAX));
    to.dedup_by(|a, b| a.agent.id == b.agent.id);
    to
}

/// He was asked who something he said was for, and has said something more. The agents his words name, or
/// nothing when they are not an answer to that: then they are a message of their own. `Err` when no model
/// could say.
/// `group`: the agents his first words were read as for, when he was asked whether they go to all of them: "all
/// of them" then means these, not everyone in the room.
pub(super) async fn named_agents(app: &Arc<App>, first: &str, said: &str, scope: Option<&str>, group: &[airband_core::ids::AgentId], offered_ids: &[airband_core::ids::AgentId]) -> Result<Option<Vec<Session>>, String> {
    let (all, names) = {
        let inner = app.read();
        (inner.sessions.iter().filter(|s| s.in_room(scope)).cloned().collect::<Vec<Session>>(), inner.names())
    };
    // Try deterministic spoken name / ordinal matching first (0 ms, no model call needed).
    let callsigns: Vec<airband_core::routing::Callsign> = all.iter().map(|s| s.callsign.clone()).collect();
    let offered: Vec<usize> = if !offered_ids.is_empty() {
        offered_ids.iter().filter_map(|id| all.iter().position(|s| s.agent.id.as_str() == id.as_str())).collect()
    } else if !group.is_empty() {
        group.iter().filter_map(|id| all.iter().position(|s| s.agent.id.as_str() == id.as_str())).collect()
    } else {
        (0..all.len()).collect()
    };
    if let Some(picks) = airband_core::routing::spoken_pick(said, &callsigns, &offered) {
        let meant: Vec<Session> = picks.into_iter().filter_map(|i| all.get(i).cloned()).collect();
        if !meant.is_empty() {
            return Ok(Some(meant));
        }
    }
    let prompt = Followup {
        before: format!("The user said this to the coding agents: \"{first}\"\nIt was not clear who it was for, and the user was asked. The agents:"),
        choices: all.iter().map(|s| { let called = names.called(&s.callsign); format!("{} ({})", called.said, known_by(&s.callsign, &called)) }).collect(),
        said,
        which: "whom the user means",
        names: "who: a callsign, an agent's letters, a number (speech may write these apart or as words that sound like them), \
                \"the first one\", \"both\", all of them, perhaps with a word or two around it",
        new_message: "asks for work, gives an instruction or says something of its own",
        even: ", even when it is about what one of the agents is working on",
        form: "{\"to\":[the number each agent the user means is listed under],\"all\":true or false}",
        fields: "\"all\" is true when the user means all of them. \"to\" is empty if the user names nobody listed, or has gone on to say something else.",
    }
    .question();
    #[derive(Deserialize)]
    struct Out {
        #[serde(default, deserialize_with = "numbers_or_null")]
        to: Vec<usize>,
        #[serde(default)]
        all: bool,
    }
    impl Shaped for Out {
        fn shape() -> Value {
            object(&[("to", numbers()), ("all", flag())])
        }
    }
    let judged: Out = ask_within(&app.settings, prompt, ROUTE_WITHIN).await?;
    let meant: Vec<Session> = if judged.all && !group.is_empty() {
        group.iter().filter_map(|id| all.iter().find(|s| s.agent.id.as_str() == id.as_str()).cloned()).collect()
    } else if judged.all { all } else { judged.to.iter().filter_map(|n| judge::listed(Some(*n), &all).cloned()).collect() };
    Ok((!meant.is_empty()).then_some(meant))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A model asked in words that writes null for "none named" in a list has still answered: the new agent it
    /// asks for is read, not dropped with the whole answer. A list that is not numbers still does not read.
    #[test]
    fn a_list_the_model_leaves_null_names_nothing_and_the_answer_still_reads() {
        let said = r#"{"to":null,"all":false,"sure":true,"new":{"tool":null,"tool_said":null,"project":4,"project_said":null,"model":null,"model_said":"gemini","effort":null,"effort_said":null,"task":"tidy the docs"}}"#;
        let out: Out = serde_json::from_str(said).expect("an answer with null lists reads");
        let new = out.new.expect("the new agent it asks for");
        assert!(out.to.is_empty() && new.model.is_empty() && new.effort.is_empty());
        assert_eq!((new.project, new.model_said.as_deref()), (Some(4), Some("gemini")));
        assert!(serde_json::from_str::<Out>(r#"{"to":"catalog","all":false,"sure":true,"new":null}"#).is_err());
    }
    use airband_core::tools::{Choice, Offers};

    #[test]
    fn in_a_group_with_one_agent_what_he_says_goes_to_it_without_asking_a_model() {
        let one = vec![Session::new(airband_core::agent::Agent { id: "a".into(), ..crate::adapters::agent_with("", "t") }, Callsign { project: "shop".into(), number: "one".into(), named: false, with_team: false }, TeamId::new("/x/shop"))];
        let sure = |r: Option<Routed>| matches!(r, Some(Routed::Sure(to)) if to.len() == 1 && to[0].agent.id.as_str() == "a");
        // a computer that can start agents: in the group his words are for its one agent
        assert!(sure(settled_without_a_model(&one, true, true)));
        // in the chat of everyone they could be for a new agent: a model reads them
        assert!(settled_without_a_model(&one, false, true).is_none());
        // with nothing else they could mean, the one agent anywhere
        assert!(sure(settled_without_a_model(&one, false, false)));
    }

    /// An agent he archived is never one his words are guessed to be for: in its group the one left gets them.
    #[tokio::test]
    async fn an_archived_agent_is_never_guessed() {
        use airband_core::agent::Event;
        let app = crate::tower::http::tests::app("route-archived");
        for id in ["a", "b"] {
            let agent = airband_core::agent::Agent { cwd: Some("/x/shop".into()), ..crate::adapters::agent_with(id, "claude-code") };
            crate::tower::intake::take(&app, airband_core::agent::AgentEvent::new(agent, Event::Checkin)).unwrap();
        }
        app.change().session("b").unwrap().archived = true;
        let team = app.read().find("a").unwrap().team.to_string();
        let Ok(scene) = scene(&app, "r", None, Some(&team), None, &[]) else { panic!("no reply was tapped") };
        assert_eq!(scene.all.iter().map(|s| s.agent.id.as_str()).collect::<Vec<_>>(), ["a"]);
        assert!(matches!(settled_without_a_model(&scene.all, true, true), Some(Routed::Sure(to)) if to[0].agent.id.as_str() == "a"));
    }

    #[tokio::test]
    async fn the_menus_are_read_without_holding_the_state_twice() {
        // reading the menus takes the state once: taken twice while held, it never returned
        let app = crate::tower::http::tests::app("menus-once");
        let done = std::thread::spawn(move || drop(menus(&app)));
        for _ in 0..100 {
            if done.is_finished() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        panic!("reading the menus did not finish");
    }

    #[test]
    fn an_agent_he_named_is_listed_by_its_own_name_with_its_whole_callsign_and_one_numbered_by_its_callsign() {
        let named = Callsign { project: "companies airband".into(), number: "airband".into(), named: true, with_team: false };
        let numbered = Callsign { project: "companies airband".into(), number: "two".into(), named: false, with_team: false };
        let names = airband_core::routing::Names::new(&[named.clone(), numbered.clone()]);
        assert_eq!(known_by(&named, &names.called(&named)), "whole callsign companies airband airband; letters A; its own name airband");
        assert_eq!(known_by(&numbered, &names.called(&numbered)), "letters C2");
    }

    #[test]
    fn the_model_is_told_which_agent_is_working_and_how_long_the_others_have_been_idle() {
        let session = |id: &str, number: &str, waiting: bool| Session { waiting, ..Session::new(airband_core::agent::Agent { id: id.into(), ..crate::adapters::agent_with("", "t") }, Callsign { project: "companies airband".into(), number: number.into(), named: number == "airband", with_team: false }, TeamId::new("/a")) };
        let (busy, idle, new) = (session("a", "airband", false), session("b", "two", true), session("c", "three", true));
        let now = 10 * 86_400_000;
        let callsigns = [busy.callsign.clone(), idle.callsign.clone(), new.callsign.clone()];
        let scene = Scene {
            spoken: Vec::new(),
            focus: None,
            all: vec![busy.clone(), idle.clone(), new.clone()],
            quiet: vec![(busy, None), (idle, None), (new, None)],
            names: airband_core::routing::Names::new(&callsigns),
            active: [("b".to_string(), now - 3 * 86_400_000)].into(),
            began: None,
            recent: Vec::new(),
        };
        let (_, lines, _) = listing(&scene, &[], None, now);
        assert_eq!(lines, [
            "1. airband (whole callsign companies airband airband; letters A; its own name airband; working now; has said nothing yet)",
            "2. companies airband two (letters C2; last active 72 hours ago; has said nothing yet)",
            "3. companies airband three (letters C3; not active since the tower started; has said nothing yet)",
        ]);
    }

    #[test]
    fn each_launchers_choices_are_listed_apart_and_never_merged_by_a_name_alike() {
        let offers = |models: &[(&str, &str)]| Offers { opens_with: Default::default(), models: models.iter().map(|(id, name)| Choice { id: id.to_string(), name: name.to_string() }).collect(), ..Offers::default() };
        let (a, b) = (LauncherId::new("some-tool"), LauncherId::new("held-some-tool"));
        let menus = vec![(a.clone(), offers(&[("gpt-6.2-sol", "6.2 Sol"), ("gpt-6-luna", "6 Luna")])), (b.clone(), offers(&[("sol-2", "6.2 Sol")]))];
        let listing = Listing::of(&menus, |m| &m.models);
        // each launcher's own, under a number of its own, and no launcher named to the model
        assert_eq!(listing.names, ["6.2 Sol", "6 Luna", "6.2 Sol"]);
        let offer = |l: &LauncherId, id: &str, name: &str| launch::Offered { launcher: l.clone(), choice: Choice { id: id.into(), name: name.into() } };
        let heard = |offered: Vec<launch::Offered>| Some(Pick::Heard(launch::Heard { offered }));
        // one number is one launcher's offer, with that launcher's id alone
        assert_eq!(listing.picked(&[1]), heard(vec![offer(&a, "gpt-6.2-sol", "6.2 Sol")]));
        assert_eq!(listing.picked(&[3]), heard(vec![offer(&b, "sol-2", "6.2 Sol")]));
        // every number the model gave for what he said, each once
        assert_eq!(listing.picked(&[3, 1, 3]), heard(vec![offer(&b, "sol-2", "6.2 Sol"), offer(&a, "gpt-6.2-sol", "6.2 Sol")]));
        assert_eq!(listing.picked(&[4]), None);
        assert_eq!(listing.picked(&[]), None);
    }

    /// What the model's numbers come to when they are odd: a number given twice is one agent, told once; a
    /// number on no list, alone or beside one that is, sends nothing and he is asked; numbers that say two things
    /// at once are not taken outright; and not sure, with nothing named and nothing against it, the agent he
    /// began his words after is the one.
    #[test]
    fn odd_numbers_from_the_model_never_send_twice_or_on_a_misread_list() {
        let session = |id: &str, number: &str| Session::new(airband_core::agent::Agent { id: id.into(), ..crate::adapters::agent_with("", "t") }, Callsign { project: "shop".into(), number: number.into(), named: false, with_team: false }, TeamId::new("/a"));
        let (a, b) = (session("a", "one"), session("b", "two"));
        let callsigns = [a.callsign.clone(), b.callsign.clone()];
        let scene = Scene { spoken: Vec::new(), focus: None, all: vec![a.clone(), b.clone()], quiet: vec![(a.clone(), None), (b.clone(), None)], names: airband_core::routing::Names::new(&callsigns), active: HashMap::new(), began: None, recent: Vec::new() };
        let listed = [Listed::Here(&a), Listed::Here(&b)];
        let menus = Menus { tools: Vec::new(), models: Listing::of(&[], |m| &m.models), efforts: Listing::of(&[], |m| &m.efforts) };
        let routed = |said: &str, marked: Option<usize>| answered(serde_json::from_str(said).unwrap(), &scene, &listed, marked, &menus, &[], false);
        let ids = |r: &Routed| match r {
            Routed::Sure(to) => ("sure", to.iter().map(|s| s.agent.id.clone()).collect::<Vec<_>>()),
            Routed::Group(to) => ("group", to.iter().map(|s| s.agent.id.clone()).collect()),
            Routed::Ask(among) => ("ask", among.iter().map(|s| s.agent.id.clone()).collect()),
            _ => ("other", Vec::new()),
        };
        // the same number twice, outright: told once
        assert_eq!(ids(&routed(r#"{"to":[2,2],"sure":true,"outright":true}"#, None)), ("sure", vec!["b".to_string()]));
        // a number on no list: asked, even with one he began after, and even sure
        assert_eq!(ids(&routed(r#"{"to":[7],"sure":false}"#, Some(1))).0, "ask");
        assert_eq!(ids(&routed(r#"{"to":[7],"sure":true}"#, None)).0, "ask");
        assert_eq!(ids(&routed(r#"{"to":[2,9],"sure":true}"#, None)).0, "ask");
        // two agents named, not outright: he is asked which, never both told
        assert_eq!(ids(&routed(r#"{"to":[1,2],"sure":true,"outright":false}"#, None)).0, "group");
        // not sure, nothing named, nothing against the one he began after: it is the one
        assert_eq!(ids(&routed(r#"{"to":[],"sure":false}"#, Some(1))), ("sure", vec!["a".to_string()]));
        // not sure and plainly not for it: asked
        assert_eq!(ids(&routed(r#"{"to":[],"sure":false,"not_for_marked":true}"#, Some(1))).0, "ask");
    }

    #[test]
    fn clone_a_repo_and_fix_something_is_a_new_agent_for_a_clone_with_the_work_after_and_as_its_task() {
        // the routing model's typed answer for "clone github.com/you/app and fix the sign-in"
        let said = r#"{"to":[],"all":false,"sure":true,"new":{"tool":null,"tool_said":null,"project":1,"project_said":null,"model":[],"model_said":null,"effort":[],"effort_said":null,"task":"fix the sign-in","repo":"github.com/you/app","name":null}}"#;
        let scene = Scene { spoken: Vec::new(), focus: None, all: Vec::new(), quiet: Vec::new(), names: Default::default(), active: HashMap::new(), began: None, recent: Vec::new() };
        let menus = Menus { tools: Vec::new(), models: Listing::of(&[], |m| &m.models), efforts: Listing::of(&[], |m| &m.efforts) };
        let one = [Place { name: "shop".into(), folder: "/w/shop".into() }];
        // with no folder known, and with one: the clone is where it starts, never a place it was listed with
        for projects in [&[][..], &one[..]] {
            let Routed::New(idea) = answered(serde_json::from_str(said).unwrap(), &scene, &[], None, &menus, projects, true) else { panic!("a new agent") };
            assert_eq!((idea.repo.as_deref(), idea.name, idea.project, idea.task.as_str()), (Some("github.com/you/app"), None, None, "fix the sign-in"));
            let repo = crate::tower::new_project::repo(idea.repo.as_deref().unwrap()).unwrap();
            assert_eq!((repo.url.as_str(), repo.name.as_str()), ("https://github.com/you/app", "app"));
        }
        // a new project by name: the same, with its name
        let named = said.replace(r#""repo":"github.com/you/app","name":null"#, r#""repo":null,"name":"garden""#);
        let Routed::New(idea) = answered(serde_json::from_str(&named).unwrap(), &scene, &[], None, &menus, &one, true) else { panic!("a new agent") };
        assert_eq!((idea.repo, idea.name.as_deref(), idea.project), (None, Some("garden"), None));
        // an answer from before repos and names reads, with neither
        let older = r#"{"to":[],"all":false,"sure":true,"new":{"tool":null,"tool_said":null,"project":null,"project_said":null,"model":[],"model_said":null,"effort":[],"effort_said":null,"task":"tidy"}}"#;
        let Routed::New(idea) = answered(serde_json::from_str(older).unwrap(), &scene, &[], None, &menus, &one, true) else { panic!("a new agent") };
        assert_eq!((idea.repo, idea.name, idea.project), (None, None, Some(one[0].clone())));
    }

    #[tokio::test(start_paused = true)]
    async fn slow_routing_times_out_at_deadline_instead_of_hanging() {
        let began = tokio::time::Instant::now();
        let res: Result<Out, String> = with_deadline(ROUTE_WITHIN, std::future::pending()).await;
        assert!(res.is_err());
        assert_eq!(began.elapsed(), ROUTE_WITHIN);
    }

    #[test]
    fn routing_prompt_keeps_existing_agent_handoffs_on_the_agent_and_direct_launches_as_new() {
        let app = crate::tower::http::tests::app("handoff-prompt");
        let places = [Place { name: "arcady".into(), folder: "/w/arcady".into() }];
        let menus = Menus { tools: Vec::new(), models: Listing::of(&[], |m| &m.models), efforts: Listing::of(&[], |m| &m.efforts) };
        let start_part = starting(&app, &menus, &places, None);
        let full_prompt = prompt(
            &["1. creature tamer (letters CT; working now; last said: Ready to iterate on Dawn Harbor.)".into()],
            &[],
            "",
            "i think we need another agent for art and initial town iteration. please hand off to a new astra agent so we can keep talking about strategy and gameplay and story",
            &start_part,
            true,
            false,
        );
        assert!(full_prompt.contains("spin up an agent to"), "direct launch rule preserved: {full_prompt}");
        assert!(full_prompt.contains("hand off") && full_prompt.contains("delegate"), "handoff carve-out present: {full_prompt}");

        let existing = Session::new(
            airband_core::agent::Agent { id: "ct".into(), ..crate::adapters::agent_with("", "t") },
            Callsign { project: "arcady".into(), number: "creature tamer".into(), named: true, with_team: false },
            TeamId::new("/w/arcady"),
        );
        let scene = Scene {
            spoken: Vec::new(),
            focus: None,
            all: vec![existing.clone()],
            quiet: vec![(existing.clone(), None)],
            names: airband_core::routing::Names::new(std::slice::from_ref(&existing.callsign)),
            active: HashMap::new(),
            began: None,
            recent: Vec::new(),
        };
        let listed = [Listed::Here(&existing)];

        // Existing agent handoff -> routed to that agent, not a new launch.
        let handoff_out: Out = serde_json::from_str(r#"{"to":[1],"all":false,"sure":true,"outright":false,"not_for_marked":false,"new":null}"#).unwrap();
        let Routed::Sure(targets) = answered(handoff_out, &scene, &listed, None, &menus, &places, true) else { panic!("handoff must route to existing agent") };
        assert_eq!(targets.iter().map(|s| s.agent.id.as_str()).collect::<Vec<_>>(), vec!["ct"]);

        // Direct launch ("spin up an agent to...") -> still starts a new agent.
        let launch_out: Out = serde_json::from_str(r#"{"to":[],"all":false,"sure":true,"outright":false,"not_for_marked":false,"new":{"tool":null,"tool_said":null,"project":1,"project_said":null,"model":[],"model_said":null,"effort":[],"effort_said":null,"task":"fix the tests","repo":null,"name":null}}"#).unwrap();
        let Routed::New(idea) = answered(launch_out, &scene, &listed, None, &menus, &places, true) else { panic!("direct launch must still start a new agent") };
        assert_eq!((idea.project.as_ref().map(|p| p.name.as_str()), idea.task.as_str()), (Some("arcady"), "fix the tests"));
    }
}
