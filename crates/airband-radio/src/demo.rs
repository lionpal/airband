//! The demo's computer: one that is not there. It answers the radio protocol from a script (`demo/script.json`)
//! inside the app, so someone with no computer paired can try the app, through the same desk, outbox and chat as
//! a real one. Nothing he says is read: each thing he can do has its line in the script, and every line that
//! answers him says that this is a demo. It reaches no network and keeps nothing.
//!
//! It is a stand-in for the tower, not a second one. The desk follows it, sends to it and shows it as it does a
//! computer of his: the one thing that sets it apart there is [`crate::desk::Origin::his`], which says it is told
//! nothing about this device. What it decides and says, it decides and says by the tower's own rules
//! ([`airband_core::radio::rules`]): to whom his words went and how that is said, whom he is asked about, whom
//! he can stop and why not, what having a line on screen does, what is read out first, a message that is gone,
//! and a request no longer waiting. The contract in [`airband_core::radio::contract`] is run against it and
//! against the tower, and both must answer it the same.
//!
//! What it does not do as the tower does, and why:
//! - it reads none of his words with a model: whom they are for is only what he picked or tagged, and each
//!   agent answers with the line the script has for it;
//! - it delivers nothing to any agent and keeps nothing: no database, no receipts, nothing after he leaves;
//! - it sends no notifications and has no pictures, attachments, accounts or readers to choose; its agents'
//!   commands are a few the script lists, so the list of them can be tried, and one sent is answered as words are;
//! - its agents never change on their own, and a stop only ends what the script has an agent doing; one he
//!   starts is there at once, waiting, and does nothing, whatever it was started with;
//! - it answers on the phone's own threads, as soon as it is asked, with no network between.
use crate::link::{Asked, LinkError, Transport, Way};
use airband_core::clock::now_ms;
use airband_core::ids::{AgentId, TeamId};
use airband_core::radio::wire::{self, Done, Endpoint, Refusal, at};
use airband_core::radio::{Act, AgentState, Feed, Form, Kind, Message, Missed, NotReachable, Outcome, Part, Reach, Reply, RosterEntry, Transmission, Undelivered, Utterance};
use airband_core::radio::rules;
use airband_core::routing::{Callsign, parse_utterance};
use serde::Deserialize;
use serde_json::Value;
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Condvar, Mutex};

/// What the demo's computer is known by on this device. A paired one is known by a hash or a relay channel.
pub(crate) const STATION: &str = "demo";

/// What the roster says these agents run in. The catalogue lists no such tool, so none is named.
const HARNESS: &str = "demo";

/// What happens in the demo, as `script.json` has it.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Script {
    pub(crate) computer: String,
    pub(crate) agents: Vec<Agent>,
    /// The commands its agents' tool lists, each with the agents that have it: agents of one team share theirs,
    /// as the agents of one folder do.
    #[serde(default)]
    pub(crate) commands: Vec<DemoCommand>,
    pub(crate) lines: Vec<Line>,
    /// What an agent answers to any words of his.
    pub(crate) reply: String,
    /// What he is told when the question he answers was answered before.
    pub(crate) over: String,
    /// What he is told when he asks for something only a real computer does.
    pub(crate) cannot: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Agent {
    pub(crate) id: AgentId,
    pub(crate) team: TeamId,
    pub(crate) project: String,
    pub(crate) number: String,
    /// What it is at work on, until he stops it. Nothing for one that is not working.
    #[serde(default)]
    pub(crate) doing: Option<String>,
}

impl Agent {
    fn callsign(&self) -> Callsign {
        Callsign { project: self.project.clone(), number: self.number.clone(), named: false, with_team: false }
    }
}

/// A command of the script's, and the agents that have it.
#[derive(Deserialize)]
pub(crate) struct DemoCommand {
    agents: Vec<AgentId>,
    #[serde(flatten)]
    command: airband_core::commands::Command,
}

/// Something an agent has said by the time the demo opens.
#[derive(Deserialize)]
pub(crate) struct Line {
    pub(crate) id: String,
    pub(crate) agent: AgentId,
    pub(crate) minutes_ago: u64,
    pub(crate) text: String,
    /// All of it, when `text` is the short of it.
    #[serde(default)]
    pub(crate) whole: Option<String>,
    #[serde(flatten)]
    pub(crate) is: Is,
}

#[derive(Deserialize)]
#[serde(tag = "is", rename_all = "snake_case")]
pub(crate) enum Is {
    Report,
    Question { options: Vec<Answer> },
    Permission { allow: String, deny: String },
}

/// An answer he can tap, and what its agent then says.
#[derive(Deserialize)]
pub(crate) struct Answer {
    pub(crate) label: String,
    pub(crate) reply: String,
}

pub(crate) fn script() -> Script {
    serde_json::from_str(include_str!("demo/script.json")).expect("the demo's script reads")
}

/// The demo's computer with the world of the radio contract in it, and words of the script's for the rest.
#[cfg(test)]
pub(crate) fn of_contract() -> Arc<DemoTower> {
    let world = &airband_core::radio::contract::WORLD;
    let plain = script();
    let agents = world.agents.iter().map(|a| Agent { id: AgentId::new(a.id), team: TeamId::new(world.project), project: world.project.into(), number: a.number.into(), doing: a.working.then(|| "at work".into()) }).collect();
    let lines = world
        .lines
        .iter()
        .map(|l| Line { id: l.id.into(), agent: AgentId::new(l.agent), minutes_ago: 1, text: "words".into(), whole: None, is: l.asks.map_or(Is::Report, |asks| Is::Question { options: asks.iter().map(|a| Answer { label: a.to_string(), reply: plain.reply.clone() }).collect() }) })
        .collect();
    DemoTower::of(Script { agents, lines, ..plain })
}

pub(crate) struct DemoTower {
    script: Script,
    chat: Mutex<Chat>,
    moved: Condvar,
}

#[derive(Default)]
struct Chat {
    lines: Vec<Message>,
    /// The change count: of the lines, and of the roster.
    rev: u64,
    /// The agents he stopped.
    stopped: Vec<AgentId>,
    /// What he renamed agents to, by id.
    named: HashMap<AgentId, Callsign>,
    /// What he renamed teams to, by id.
    teams: HashMap<TeamId, String>,
    /// The colours he chose for teams, by id.
    colours: HashMap<TeamId, u8>,
    /// What came of each thing he said, by its id: said again, it is answered the same.
    outcomes: HashMap<String, Outcome>,
    /// What is still to be read out to him while he has reading aloud on.
    to_read: VecDeque<Transmission>,
    /// What his radio was handed and is not yet done with.
    handed: Option<Transmission>,
    /// He has reading aloud on, as his radio last said.
    on_call: bool,
    /// He left the demo.
    left: bool,
    /// The agents he started, after the script's.
    started: Vec<Agent>,
    /// His defaults for new agents, as he set them here.
    defaults: airband_core::defaults::AgentDefaults,
    /// Per-team org policies edited during the demo.
    orgs: HashMap<String, airband_core::org::TeamOrg>,
}

impl Chat {
    fn changed(&mut self) -> u64 {
        self.rev += 1;
        self.rev
    }
    fn open(&self, id: &str) -> bool {
        self.lines.iter().any(|m| m.id == id && m.open)
    }
    /// It no longer waits on him.
    fn close(&mut self, id: &str) {
        let rev = self.changed();
        for m in self.lines.iter_mut().filter(|m| m.id == id && m.open) {
            m.open = false;
            m.rev = rev;
            if m.permission {
                m.options.clear();
            }
        }
    }
    fn add(&mut self, line: Message) {
        let rev = self.changed();
        let seq = self.lines.len() as u64 + 1;
        self.lines.push(Message { seq, rev, ..line });
    }
    /// These lines are on screen in front of him: off a call, what is read by being seen ([`rules::seen_is_read`]) is not
    /// read out to him.
    fn seen(&mut self, ids: &[String]) {
        if !rules::on_screen_counts(self.on_call) {
            return;
        }
        let read: Vec<&String> = ids.iter().filter(|id| self.lines.iter().any(|m| m.id == **id && rules::seen_is_read(m.kind))).collect();
        self.to_read.retain(|t| !read.iter().any(|r| r.as_str() == t.id.as_str()));
    }
    /// What his radio is to be handed, when it last got `have`: what it was handed and never got, or the next.
    fn to_hand(&self, have: Option<&str>) -> Option<&Transmission> {
        match &self.handed {
            Some(t) => Some(t).filter(|t| have != Some(t.id.as_str())),
            // in the order the tower reads them out ([`rules::reading_order`]); each was said after the one before
            None => self.to_read.iter().enumerate().min_by_key(|(at, t)| rules::reading_order(Some(t.kind), *at as u64)).map(|(_, t)| t),
        }
    }
}

/// A line with nothing in it but its words and whose it is.
fn line(id: String, at: u64, text: String) -> Message {
    Message { seq: 0, id: id.into(), at, from: String::new(), badge: String::new(), his: false, group: String::new(), team: None, to: Vec::new(), to_agents: Vec::new(), kind: None, text, long: false, options: Vec::new(), recommended: None, multiple: false, read: None, own_session: false, always: None, delivery: airband_core::radio::Delivery::Free, seen: None, permission: false, pictures: Vec::new(), files: Vec::new(), agent: None, rev: 0, links: Vec::new(), open: false, not_read: None, news: false, note: None, peer: None, whole: false, ended: None, transfer: None, secret_send: None, call: None, account: None }
}

impl DemoTower {
    /// The demo from its beginning.
    pub(crate) fn open() -> Arc<DemoTower> {
        DemoTower::of(script())
    }
    /// The demo's computer with no agents and nothing said ([`crate::Desk::open_empty_demo`]).
    pub(crate) fn open_empty() -> Arc<DemoTower> {
        DemoTower::of(Script { agents: Vec::new(), lines: Vec::new(), ..script() })
    }
    fn of(script: Script) -> Arc<DemoTower> {
        let mut chat = Chat::default();
        let now = now_ms();
        for l in &script.lines {
            let agent = script.agents.iter().find(|a| a.id == l.agent).expect("a line in the script is said by an agent in it");
            let said = said(agent, l.id.clone(), now.saturating_sub(l.minutes_ago * 60_000), l.text.clone());
            let long = l.whole.is_some();
            chat.add(match &l.is {
                Is::Report => Message { long, ..said },
                Is::Question { options } => Message { long, kind: Some(Kind::NeedsYou), open: true, options: options.iter().map(|o| o.label.clone()).collect(), ..said },
                Is::Permission { .. } => Message { long, kind: Some(Kind::NeedsYou), open: true, permission: true, options: vec![airband_core::radio::ALLOW.into(), airband_core::radio::DENY.into()], ..said },
            });
        }
        Arc::new(DemoTower { script, chat: Mutex::new(chat), moved: Condvar::new() })
    }
    /// What the computer is called.
    pub(crate) fn name(&self) -> &str {
        &self.script.computer
    }
    /// He left the demo: whatever waits on it ends, and it answers nothing more.
    pub(crate) fn leave(&self) {
        self.chat.lock().unwrap().left = true;
        self.moved.notify_all();
    }

    fn roster(&self, chat: &Chat) -> Vec<RosterEntry> {
        self.script
            .agents
            .iter()
            .chain(chat.started.iter())
            .map(|a| {
                let asking = chat.lines.iter().any(|m| m.open && m.agent.as_deref() == Some(a.id.as_str()));
                let doing = a.doing.clone().filter(|_| !asking && !chat.stopped.contains(&a.id));
                let state = match (asking, &doing) {
                    (true, _) => AgentState::Asking,
                    (false, Some(_)) => AgentState::Working,
                    (false, None) => AgentState::Idle,
                };
                let project = chat.teams.get(&a.team).cloned().unwrap_or_else(|| a.project.clone());
                let callsign = Callsign { project, ..chat.named.get(&a.id).cloned().unwrap_or_else(|| a.callsign()) };
                RosterEntry { id: a.id.to_string().into(), callsign, team: a.team.clone(), harness: HARNESS.into(), waiting: asking, state, subagents: 0, doing, held: true, terminal: false, ends: false, model: None, effort: None, reach: Reach::Reaches, commands: 0, tasks: Vec::new(), stops: Some(stopping(state).is_ok()), taking_over: None, gives_back: None, settings: 0, archived: false, hidden: false, renames: Some(true), takes_over: None, team_key: None, folder_key: None, team_colour: chat.colours.get(&a.team).copied(), active_at: None, numbered_at: None, reports_to: None, defined_as: None, defined_id: None, builder_for: None, unstarted: false, was_working: false }
            })
            .collect()
    }

    /// The chat, once there is something new in it, or as it is when the wait is over.
    /// The lines with his words in them, in any case, newest first.
    fn search(&self, ask: &wire::SearchQuery) -> wire::Lines {
        let words = ask.q.trim().to_lowercase();
        let chat = self.chat.lock().unwrap();
        let most = ask.limit.unwrap_or(wire::SearchQuery::MOST).min(wire::SearchQuery::MOST) as usize;
        let has = |m: &&airband_core::radio::Message| !words.is_empty() && m.text.to_lowercase().contains(&words);
        wire::Lines { messages: chat.lines.iter().rev().filter(has).take(most).cloned().collect() }
    }

    /// A line and its agent's lines on either side of it, oldest first.
    fn around(&self, ask: &wire::AroundQuery) -> Result<wire::Lines, Refusal> {
        let chat = self.chat.lock().unwrap();
        let line = chat.lines.iter().find(|m| m.id.as_str() == ask.id).ok_or_else(|| Refusal::told(rules::GONE))?;
        let its: Vec<_> = chat.lines.iter().filter(|m| m.agent == line.agent || line.agent.as_ref().is_some_and(|a| m.to_agents.iter().any(|to| to == a.as_str()))).collect();
        let at = its.iter().position(|m| m.id == line.id).unwrap_or(0);
        let each = wire::AroundQuery::EACH_SIDE as usize;
        Ok(wire::Lines { messages: its[at.saturating_sub(each)..(at + each + 1).min(its.len())].iter().map(|m| (*m).clone()).collect() })
    }

    fn feed(&self, ask: &wire::FeedQuery) -> Feed {
        let chat = self.chat.lock().unwrap();
        let nothing_new = |c: &mut Chat| !c.left && ask.since.is_some_and(|since| c.rev == since) && ask.roster == Some(c.rev);
        let (chat, _) = self.moved.wait_timeout_while(chat, ask.wait_for(), nothing_new).unwrap();
        // one agent's lines when only its are asked for: what it said, and what he said to it
        let of = |m: &&airband_core::radio::Message| ask.agent.as_ref().is_none_or(|a| m.agent.as_ref() == Some(a) || m.to_agents.iter().any(|to| to == a.as_str()));
        let messages = chat.lines.iter().filter(|m| ask.since.map_or(m.seq > ask.after, |since| m.rev > since)).filter(of).cloned().collect();
        Feed {
            schema: airband_core::schema::Schema::newest(),
            rev: chat.rev,
            roster_rev: chat.rev,
            messages,
            roster: self.roster(&chat),
            seq: chat.lines.len() as u64,
            quick: airband_core::radio::quick_defaults(),
            station: self.script.computer.clone(),
            open: chat.lines.iter().filter(|m| m.open).map(|m| m.id.to_string()).collect(),
            // nothing reads its agents' lines: each is shown as the script wrote it
            reading: Some(airband_core::radio::Reading::Nothing),
            ..Feed::default()
        }
    }

    /// The next thing to read out to him, or nothing when the wait is over.
    fn next(&self, ask: &wire::NextQuery) -> Option<Transmission> {
        let mut chat = self.chat.lock().unwrap();
        // what was said before he turned reading aloud on is in the chat
        if ask.joined {
            chat.to_read.clear();
            chat.handed = None;
        }
        let have = ask.have.as_deref();
        let (mut chat, _) = self.moved.wait_timeout_while(chat, airband_core::HOLD, |c| !c.left && c.to_hand(have).is_none()).unwrap();
        let t = chat.to_hand(have)?.clone();
        chat.to_read.retain(|r| r.id != t.id);
        chat.handed = Some(t.clone());
        Some(t)
    }

    /// Something he said or tapped.
    fn utterance(&self, u: &Utterance) -> Outcome {
        let mut chat = self.chat.lock().unwrap();
        if let Some(before) = chat.outcomes.get(u.id.as_str()) {
            return before.clone();
        }
        let outcome = Outcome::Answered { reply: self.did(&mut chat, u) };
        chat.outcomes.insert(u.id.to_string(), outcome.clone());
        outcome
    }

    fn did(&self, chat: &mut Chat, u: &Utterance) -> Reply {
        // the scripted line he acts on, while it still waits on him
        let re = u.re.as_deref();
        let waiting = self.script.lines.iter().find(|l| Some(l.id.as_str()) == re && chat.open(&l.id));
        match &u.act {
            Some(Act::Verdict { allow, .. }) => match waiting.map(|l| (l, &l.is)) {
                Some((l, Is::Permission { allow: allowed, deny })) => {
                    self.answered(chat, l, u, if *allow { allowed } else { deny });
                    Reply { say: rules::answered(*allow).into(), came: airband_core::radio::Came::Done, ..Reply::default() }
                }
                _ => Reply { say: rules::REQUEST_OVER.into(), came: airband_core::radio::Came::RequestOver, ..Reply::default() },
            },
            Some(Act::Option { index }) => match waiting.map(|l| (l, &l.is)) {
                Some((l, Is::Question { options })) if (*index as usize) < options.len() => self.answered(chat, l, u, &options[*index as usize].reply),
                _ => told(&self.script.over),
            },
            // handed back to the agent: it goes as his words, to the one that asked; leave is never handed back
            Some(Act::YourCall) => match waiting.map(|l| &l.is) {
                Some(Is::Permission { .. }) => told(&self.script.cannot),
                _ => self.words(chat, u, waiting),
            },
            Some(Act::Launch(l)) => match self.start(chat, &l.team, None) {
                Ok(project) => told(&format!("A new chat is ready in {project}.")),
                Err(_) => told(rules::GONE),
            },
            Some(Act::Control { .. }) => told(&self.script.cannot),
            None => self.words(chat, u, waiting),
        }
    }

    /// He answered a scripted line with a button: it waits on him no more, and its agent says this.
    fn answered(&self, chat: &mut Chat, l: &Line, u: &Utterance, reply: &str) -> Reply {
        chat.close(&l.id);
        let to: Vec<&Agent> = self.script.agents.iter().filter(|a| a.id == l.agent).collect();
        self.went(chat, u, &to, reply)
    }

    /// Words of his, to whoever his own picks say they are for. Nothing is read in them: when no pick says, and
    /// it could be more than one agent, he is asked.
    fn words(&self, chat: &mut Chat, u: &Utterance, waiting: Option<&Line>) -> Reply {
        let agents = &self.script.agents;
        let calls: Vec<Callsign> = agents.iter().map(Agent::callsign).collect();
        let tagged = parse_utterance(&u.text, &calls).to;
        let answering = u.re.as_ref().and_then(|re| chat.lines.iter().find(|m| m.id == *re)).and_then(|m| m.agent.clone());
        let to: Vec<&Agent> = if !u.to.is_empty() {
            let missed: Vec<Missed> = u.to.iter().filter(|id| !agents.iter().any(|a| a.id.as_str() == id.as_str())).map(|id| Missed { agent: id.clone(), why: NotReachable::Gone }).collect();
            if !missed.is_empty() {
                return Reply { undelivered: Some(Box::new(Undelivered::Missed { missed })), ..Reply::default() };
            }
            agents.iter().filter(|a| u.to.iter().any(|id| id == a.id.as_str())).collect()
        } else if !tagged.is_empty() {
            tagged.into_iter().map(|i| &agents[i]).collect()
        } else if let Some(one) = answering {
            agents.iter().filter(|a| a.id.as_str() == one).collect()
        } else {
            let could: Vec<&Agent> = agents.iter().filter(|a| u.scope.as_ref().is_none_or(|team| a.team.as_str() == team)).collect();
            match could.as_slice() {
                [_] => could,
                _ => return Reply { say: rules::who_for_about(&u.text, &could.iter().map(|a| a.callsign().text()).collect::<Vec<_>>(), false), listen: true, ask: could.iter().map(|a| a.id.to_string().into()).collect(), ..Reply::default() },
            }
        };
        // his own words answer what he picked to answer, and any question of the agents they are for
        if let Some(l) = waiting {
            chat.close(&l.id);
        }
        let asked: Vec<String> = chat.lines.iter().filter(|m| m.open && !m.permission && to.iter().any(|a| m.agent.as_deref() == Some(a.id.as_str()))).map(|m| m.id.to_string()).collect();
        asked.iter().for_each(|id| chat.close(id));
        self.went(chat, u, &to, &self.script.reply)
    }

    /// It went to these agents: his line is in the chat, under the id he said it with, and each of them says this.
    fn went(&self, chat: &mut Chat, u: &Utterance, to: &[&Agent], reply: &str) -> Reply {
        let now = now_ms();
        let team = match to {
            [one] => Some(*one),
            [first, rest @ ..] if rest.iter().all(|a| a.team == first.team) => Some(*first),
            _ => None,
        };
        chat.add(Message {
            his: true,
            from: "you".into(),
            badge: if let [one] = to { one.callsign().badge() } else { String::new() },
            group: team.map(|a| a.project.clone()).unwrap_or_default(),
            team: team.map(|a| a.team.clone()),
            to: to.iter().map(|a| a.callsign().shown()).collect(),
            to_agents: to.iter().map(|a| a.id.to_string()).collect(),
            seen: Some(now),
            ..line(u.id.to_string(), now, u.label.clone().unwrap_or_else(|| u.text.clone()))
        });
        for a in to {
            let id = format!("demo-{}", chat.lines.len() + 1);
            chat.to_read.push_back(Transmission { id: id.as_str().into(), agent: a.id.to_string().into(), callsign: a.callsign().shown(), kind: Kind::Report, say: aloud(a, reply), words: reply.to_string(), waiting: 0 });
            chat.add(said(a, id, now, reply.to_string()));
        }
        self.moved.notify_all();
        Reply { say: rules::sent_to(&to.iter().map(|a| a.callsign().shown()).collect::<Vec<_>>(), &[] as &[String]), came: airband_core::radio::Came::Done, ..Reply::default() }
    }

    /// A line whole, as it is shown or as it is read out.
    fn message(&self, id: &str, ask: &wire::MessageQuery) -> Result<wire::MessageText, Refusal> {
        let chat = self.chat.lock().unwrap();
        let m = chat.lines.iter().find(|m| m.id == id).ok_or(Refusal::Gone)?;
        let whole = self.script.lines.iter().find(|l| l.id == id).and_then(|l| l.whole.clone()).unwrap_or_else(|| m.text.clone());
        let by = self.script.agents.iter().find(|a| m.agent.as_deref() == Some(a.id.as_str()));
        let text = match (ask.form, ask.part, by) {
            (Some(Form::Spoken), Some(Part::Asked), Some(agent)) => aloud(agent, &m.text),
            (Some(Form::Spoken), _, _) => airband_core::prose::plain(&whole),
            _ => whole,
        };
        Ok(wire::MessageText { text, asked: None })
    }

    /// He let a line go without answering it. One that is not there is gone, as the tower says.
    fn dismiss(&self, id: &str) -> Result<Done, Refusal> {
        if !self.chat.lock().unwrap().lines.iter().any(|m| m.id == id) {
            return Err(Refusal::told(rules::GONE));
        }
        self.change(|c| c.close(id))
    }

    /// He stopped what an agent was doing, when the rule says he can; otherwise he is told why not.
    fn stop(&self, agent: &str) -> Result<Done, Refusal> {
        let state = {
            let chat = self.chat.lock().unwrap();
            self.roster(&chat).into_iter().find(|r| r.id == agent).map(|r| r.state).ok_or(Refusal::told(rules::CannotStop::NotRunHere.said()))?
        };
        stopping(state).map_err(|why| Refusal::told(why.said()))?;
        self.change(|c| {
            c.stopped.push(AgentId::new(agent));
            c.changed();
        })
    }

    /// He handed an agent's work off: the demo computer says so in the agent's chat, as a computer does first,
    /// and starts nothing.
    fn hand_off(&self, ask: &airband_core::radio::Handoff) -> Result<Done, Refusal> {
        let a = self.script.agents.iter().find(|a| a.id.as_str() == ask.agent).ok_or(Refusal::told(rules::GONE))?;
        let to = ask.tool.clone().unwrap_or_else(|| HARNESS.into());
        let text = if ask.note { format!("Handing off to {to}: asked for a note first.") } else { format!("Handing off to {to}.") };
        self.change(|c| {
            let n = c.lines.len();
            c.add(said(a, format!("handoff-{n}"), now_ms(), text));
        })
    }

    /// He gave an agent a name of its own: refused when another agent here has it, as a computer refuses it.
    fn rename(&self, agent: &str, to: &str) -> Result<airband_core::radio::AgentRenamed, Refusal> {
        let a = self.script.agents.iter().find(|a| a.id.as_str() == agent).ok_or(Refusal::told(rules::GONE))?;
        let callsign = Callsign::given(&a.project, to).map_err(Refusal::told)?;
        let mut chat = self.chat.lock().unwrap();
        if self.roster(&chat).iter().any(|r| r.id.as_str() != agent && r.callsign == callsign) {
            return Err(Refusal::told(rules::agent_name_taken(&callsign.shown())));
        }
        chat.named.insert(a.id.clone(), callsign.clone());
        chat.changed();
        self.moved.notify_all();
        Ok(airband_core::radio::AgentRenamed { callsign })
    }

    /// He renamed a team, by the rule a computer names one by; words that make no name are refused, as a
    /// computer refuses them.
    fn rename_team(&self, team: &TeamId, to: &str) -> Result<airband_core::radio::TeamRenamed, Refusal> {
        if !self.script.agents.iter().any(|a| a.team == *team) {
            return Err(Refusal::told(rules::GONE));
        }
        let name = airband_core::routing::TeamName::new(to).map(airband_core::routing::TeamName::into_string).map_err(Refusal::told)?;
        let mut chat = self.chat.lock().unwrap();
        chat.teams.insert(team.clone(), name.clone());
        chat.changed();
        self.moved.notify_all();
        Ok(airband_core::radio::TeamRenamed { team: name })
    }

    /// He started a new agent in a team (`team`), or in a folder (`folder`, a new team there when no agent of
    /// the demo is in it): it shows up at once, with nothing to do, as one a computer runs does. What it is called.
    fn start(&self, chat: &mut Chat, team: &TeamId, name: Option<&str>) -> Result<String, Refusal> {
        let project = match self.script.agents.iter().chain(chat.started.iter()).find(|a| a.team == *team) {
            Some(a) => chat.teams.get(&a.team).cloned().unwrap_or_else(|| a.project.clone()),
            None => name.map(String::from).ok_or_else(|| Refusal::told(rules::GONE))?,
        };
        let live: Vec<Callsign> = self.script.agents.iter().chain(chat.started.iter()).filter(|a| a.team == *team).map(Agent::callsign).collect();
        let callsign = Callsign::next_in(&project, &live);
        let id = AgentId::new(format!("demo-new-{}", chat.started.len() + 1));
        chat.started.push(Agent { id, team: team.clone(), project: project.clone(), number: callsign.number, doing: None });
        chat.changed();
        self.moved.notify_all();
        Ok(project)
    }

    /// A new agent in a folder: in the team of the demo that works there, by its id or its name, else a new one.
    fn new_in(&self, ask: &airband_core::radio::NewProject) -> Result<airband_core::radio::ProjectMade, Refusal> {
        let mut chat = self.chat.lock().unwrap();
        let named = airband_core::routing::TeamName::new(&ask.name).map(airband_core::routing::TeamName::into_string).map_err(Refusal::told)?;
        let team = self.script.agents.iter().chain(chat.started.iter()).find(|a| a.team.as_str() == ask.folder || a.project == named).map_or_else(|| TeamId::new(ask.folder.clone()), |a| a.team.clone());
        let project = self.start(&mut chat, &team, Some(&named))?;
        Ok(airband_core::radio::ProjectMade { say: format!("A new chat is ready in {project}."), team: project, id: team, effect: None })
    }

    /// His defaults for new agents, kept, and what its agents can be started with: one setting, for the card to
    /// show.
    fn defaults(&self, ask: airband_core::defaults::DefaultsAsk) -> airband_core::defaults::DefaultsHere {
        use airband_core::defaults::{DefaultRow, DefaultsHere, FolderGuess, ToolDefaults};
        let mut chat = self.chat.lock().unwrap();
        chat.defaults.take(ask.defaults);
        let folder = ask.team.filter(|t| self.script.agents.iter().chain(chat.started.iter()).any(|a| a.team == *t)).map(|t| FolderGuess { shown: format!("~/{t}"), path: t.into_string(), make: false, name: String::new() });
        let choice = |id: &str, name: &str| airband_core::settings::SettingChoice { id: id.into(), name: name.into(), widest: false };
        let model = DefaultRow { opens_with: None, id: "model".into(), role: airband_core::settings::Role::Model, name: "Model".into(), choices: vec![choice("quick", "Quick"), choice("careful", "Careful")] };
        // the demo's own tool, and the catalogue's first three, so the new chat's list shows what a real
        // computer's does: each tool's mark and maker, and the account it uses now
        let tool = |harness: &str, name: &str| ToolDefaults { harness: harness.into(), name: name.into(), settings: vec![model.clone()], found: true };
        let mut tools: Vec<ToolDefaults> = catalogued().iter().map(|(id, name)| tool(id, name)).collect();
        tools.push(tool(HARNESS, "Demo agent"));
        let usual = tools.first().map(|t| t.harness.clone());
        DefaultsHere { defaults: chat.defaults.clone(), tools, folder, usual }
    }

    /// What is asked is done by `f`, under the lock, and whoever waits looks again.
    fn change(&self, f: impl FnOnce(&mut Chat)) -> Result<Done, Refusal> {
        f(&mut self.chat.lock().unwrap());
        self.moved.notify_all();
        Ok(Done {})
    }
}

/// Something this agent said.
/// The catalogue's first three coding tools, by id and name: the demo computer has them beside its own.
fn catalogued() -> Vec<(String, String)> {
    airband_core::catalog::current().tools.iter().take(3).map(|t| (t.id.clone(), t.name.clone())).collect()
}

/// The demo computer's accounts: two of the first catalogued tool's, the first in use, one of the second's, and
/// one of its own pretend tool. The third has none.
fn demo_accounts() -> airband_core::radio::Accounts {
    let account = |id: &str, harness: &str, label: &str, live: bool| airband_core::radio::Account { id: id.into(), harness: harness.into(), label: label.into(), identity: Default::default(), live, limits: Vec::new(), problem: None };
    let tools = catalogued();
    let mut accounts = Vec::new();
    if let Some((first, _)) = tools.first() {
        accounts.push(account("personal", first, "you@example.com", true));
        accounts.push(account("work", first, "you@work.example", false));
    }
    if let Some((second, _)) = tools.get(1) {
        accounts.push(account("second", second, "you@example.com", true));
    }
    accounts.push(account("demo", HARNESS, "you@example.com", true));
    // The demo already knows the login in use. It has no pending usage check.
    airband_core::radio::Accounts { accounts, checked_at: now_ms(), ..Default::default() }
}

fn said(agent: &Agent, id: String, at: u64, text: String) -> Message {
    let callsign = agent.callsign();
    Message { from: callsign.shown(), badge: callsign.badge(), group: agent.project.clone(), team: Some(agent.team.clone()), kind: Some(Kind::Report), agent: Some(agent.id.to_string().into()), ..line(id, at, text) }
}
/// A line as it is read out, as the tower reads it ([`rules::aloud`]).
pub(crate) fn aloud(agent: &Agent, text: &str) -> String {
    rules::aloud(&agent.callsign().spoken(), text)
}
/// Whether what an agent in this state is doing can be stopped: every agent here is run by the demo's computer,
/// and each can be stopped while it works ([`rules::stops`]).
fn stopping(state: AgentState) -> Result<(), rules::CannotStop> {
    rules::stops(true, true, state == AgentState::Working)
}
/// Words for him, and nothing done.
fn told(say: &str) -> Reply {
    Reply { say: say.to_string(), ..Reply::default() }
}

/// The answer to what was asked, when it was asked of `E`.
fn on<E: Endpoint>(asked: &Asked, answer: impl FnOnce(E::Query, E::Body) -> Result<E::Answer, Refusal>) -> Option<(u16, Value)> {
    if (asked.method, asked.endpoint) != (E::METHOD, E::PATH) {
        return None;
    }
    let read = |e: serde_json::Error| Refusal::BadAsk { reason: e.to_string() };
    let got = serde_json::from_value(asked.query.clone()).map_err(read).and_then(|q| Ok((q, serde_json::from_value(asked.body.clone()).map_err(read)?))).and_then(|(q, b)| answer(q, b));
    Some(match got {
        Ok(answer) => (200, serde_json::to_value(answer).expect("an answer writes as JSON")),
        Err(refusal) => refused(&refusal),
    })
}
fn refused(refusal: &Refusal) -> (u16, Value) {
    (refusal.status(), serde_json::to_value(refusal).expect("a refusal writes as JSON"))
}

impl Transport for DemoTower {
    fn exchange(&self, asked: Asked) -> Result<(u16, Value), LinkError> {
        // it is a computer of this build's, and reads what a tower of this build reads
        if !airband_core::radio::SPEAKS.reads(asked.speaks) {
            return Ok(refused(&Refusal::other_version(&airband_core::radio::SPEAKS.at(asked.speaks))));
        }
        let id = asked.id.unwrap_or_default();
        let answer = on::<at::Feed>(&asked, |ask, _| Ok(self.feed(&ask)))
            .or_else(|| on::<at::Utterance>(&asked, |_, u| Ok(self.utterance(&u))))
            .or_else(|| on::<at::Search>(&asked, |ask, _| Ok(self.search(&ask))))
            .or_else(|| on::<at::Around>(&asked, |ask, _| self.around(&ask)))
            .or_else(|| on::<at::Message>(&asked, |ask, _| self.message(id, &ask)))
            .or_else(|| on::<at::Next>(&asked, |ask, _| Ok(self.next(&ask))))
            .or_else(|| on::<at::Heard>(&asked, |_, heard| self.change(|c| c.to_read.retain(|t| t.id != heard.id))))
            // it made no sound: it is in the chat
            .or_else(|| on::<at::Unheard>(&asked, |_, unheard| self.change(|c| c.to_read.retain(|t| t.id != unheard.id))))
            .or_else(|| on::<at::Ready>(&asked, |_, _| {
                let mut chat = self.chat.lock().unwrap();
                chat.handed = None;
                self.moved.notify_all();
                Ok(wire::ReadyAnswer { waiting: u32::try_from(chat.to_read.len()).unwrap_or(u32::MAX) })
            }))
            .or_else(|| on::<at::Presence>(&asked, |_, presence| self.change(|c| c.on_call = presence.on_call)))
            .or_else(|| on::<at::Seen>(&asked, |_, seen| self.change(|c| c.seen(&seen.ids.iter().map(|i| i.to_string()).collect::<Vec<_>>()))))
            .or_else(|| on::<at::Dismiss>(&asked, |_, gone| self.dismiss(&gone.message)))
            .or_else(|| on::<at::Stop>(&asked, |_, stop| self.stop(&stop.agent)))
            .or_else(|| on::<at::Handoff>(&asked, |_, ask| self.hand_off(&ask)))
            .or_else(|| on::<at::RenameAgent>(&asked, |_, to| self.rename(to.agent.as_str(), &to.to)))
            .or_else(|| on::<at::RenameTeam>(&asked, |_, to| self.rename_team(&to.team, &to.to)))
            .or_else(|| on::<at::RecolourTeam>(&asked, |_, to| {
                if !self.script.agents.iter().any(|a| a.team == to.team) {
                    return Err(Refusal::told(rules::GONE));
                }
                self.change(|c| {
                    c.colours.insert(to.team.clone(), to.colour);
                    c.changed();
                })
            }))
            .or_else(|| on::<at::TeamOrg>(&asked, |q, _| {
                let team = q.team.trim().to_string();
                let org = self.chat.lock().unwrap().orgs.get(&team.to_lowercase()).cloned().unwrap_or_else(|| airband_core::org::TeamOrg { team, ..Default::default() });
                Ok(org)
            }))
            .or_else(|| on::<at::SetTeamOrg>(&asked, |_, org| {
                let org = org.normalized();
                org.validate().map_err(Refusal::told)?;
                self.change(|c| {
                    if org.is_empty() {
                        c.orgs.remove(&org.team.to_lowercase());
                    } else {
                        c.orgs.insert(org.team.to_lowercase(), org);
                    }
                    c.changed();
                })
            }))
            .or_else(|| on::<at::Commands>(&asked, |ask, _| Ok(airband_core::commands::Commands { items: self.script.commands.iter().filter(|c| c.agents.contains(&ask.agent)).map(|c| c.command.clone()).collect() })))
            .or_else(|| on::<at::Project>(&asked, |_, ask| self.new_in(&ask)))
            .or_else(|| on::<at::Defaults>(&asked, |_, ask| Ok(self.defaults(ask))))
            // two pretend accounts for its pretend tool, one in use: what the New chat card picks from
            .or_else(|| on::<at::Accounts>(&asked, |_, _| Ok(demo_accounts())))
            // its terminal chats do not come back after a restart unless he says so, as a new computer's
            .or_else(|| on::<at::Resume>(&asked, |_, ask| Ok(airband_core::radio::ResumeHere { on: ask.on.unwrap_or(false) })))
            // its agents have no settings of their own tool's to change
            .or_else(|| on::<at::Settings>(&asked, |ask, _| Ok(airband_core::settings::AgentSettings { restarts: false, history: false, agent: ask.agent, settings: Vec::new() })))
            // everything else is something only a real computer does
            .unwrap_or_else(|| refused(&Refusal::told(self.script.cannot.as_str())));
        // he left while it was being answered, or before
        if self.chat.lock().unwrap().left {
            return Err(LinkError::Unreachable(Way::Paired));
        }
        Ok(answer)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The demo's computer answers the radio contract as the tower does (the tower runs the same script in
    /// `airband-cli`).
    #[test]
    fn the_demo_answers_the_radio_contract_as_the_tower_does() {
        struct Demo(Arc<DemoTower>);
        impl airband_core::radio::contract::Answers for Demo {
            fn answer(&mut self, method: wire::Method, path: &'static str, id: Option<&str>, query: Value, body: Value) -> (u16, Value) {
                self.0.exchange(Asked { method, endpoint: path, id, query, body, speaks: airband_core::radio::SPEAKS.newest }).expect("the demo answers while he is in it")
            }
        }
        airband_core::radio::contract::run(&mut Demo(of_contract()));
    }

    /// What is on screen in front of him is not read out to him, but a question, which a call still puts to him.
    #[test]
    fn a_line_on_screen_is_not_read_out_unless_it_asks_him() {
        let mut chat = Chat::default();
        let t = |id: &str, kind: Kind| Transmission { id: id.into(), agent: "a".into(), callsign: "shop one".into(), kind, say: String::new(), words: String::new(), waiting: 0 };
        for (id, kind) in [("r", Kind::Report), ("q", Kind::NeedsYou)] {
            chat.add(Message { kind: Some(kind), ..line(id.into(), 0, String::new()) });
            chat.to_read.push_back(t(id, kind));
        }
        // the question goes first, as the tower reads it out
        assert_eq!(chat.to_hand(None).map(|t| t.id.as_str()), Some("q"));
        // on a call, what he sees is still read out to him, as the tower does
        chat.on_call = true;
        chat.seen(&["r".into(), "q".into()]);
        assert_eq!(chat.to_read.len(), 2);
        chat.on_call = false;
        chat.seen(&["r".into(), "q".into()]);
        assert_eq!(chat.to_read.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), ["q"]);
    }
}
