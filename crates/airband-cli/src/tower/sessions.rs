//! The agents on the radio: who each one is, what it is called and which team it is in, and how one joins,
//! is renamed, moves between teams and leaves.
use super::*;

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Session {
    pub(super) agent: Agent,
    pub(super) callsign: Callsign,
    /// The team it is in, by the team's id ([`Inner::teams`]). Its callsign carries what that team is called.
    pub(super) team: TeamId,
    /// It finished a turn and is waiting on him.
    pub(super) waiting: bool,
    /// A stop was requested. The holder still owes us the end of this turn.
    #[serde(default)]
    pub(super) interrupting: bool,
    /// The recorded process has gone and its holder did not answer. Rechecked after restart.
    #[serde(skip)]
    pub(super) holder_missing: bool,
    /// Its holder was gone when the tower started, and nothing has started it since: it is started when it is
    /// next spoken to, or when he asks. Found again each time the tower starts.
    #[serde(skip)]
    pub(super) unstarted: bool,
    /// It was in the middle of a turn when its process ended, as the tower found when it started: that turn
    /// was ended then. Kept, so a tower started again before he chose still says which they were.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(super) cut_short: bool,
    /// Available before the native tool's first check-in. It may be a different process.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) holder_pid: Option<u32>,
    /// When we first saw this native PID. Windows can reuse it after exit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) native_seen: Option<u64>,
    /// The next scheduled delivery should check the previous run's work.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(super) scheduled_recovery: bool,
    /// Retain ownership even if the run times out or the tower restarts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) scheduled: Option<schedules::Watch>,
    /// A delayed peer stop applies only to the turn it arrived during.
    #[serde(skip)]
    pub(super) turn_ends: u64,
    /// When the latest turn ended, in milliseconds since 1970. Progress events created earlier are stale.
    #[serde(default)]
    pub(super) turn_ended_at: u64,
    /// The user allows this agent to use Send Now on other agents.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(super) can_interrupt: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) recorded: Option<held::recorded::Recorded>,
    /// The line of the last thing he heard from it, for "say more" and "repeat".
    #[serde(default)]
    pub(super) last_heard: Option<String>,
    /// Pictures it has touched since it last spoke; they go with what it says next.
    #[serde(default)]
    pub(super) pictures: Vec<pictures::Seen>,
    /// What it sent him on purpose that waits for the next thing it says ([`sent`]).
    #[serde(default)]
    pub(super) sending: sent::Sending,
    /// Subagents it has running.
    #[serde(default)]
    pub(super) subagents: u32,
    /// What it is doing right now, while it works: its harness's words for its latest step. Never kept.
    #[serde(skip)]
    pub(super) doing: Option<String>,
    /// The latest note's id and any verified last fragment an older holder may repeat as the answer.
    #[serde(skip)]
    pub(super) commentary: Option<(String, Option<String>)>,
    /// The model it runs on and how hard it is set to think, as last told. Kept, so one that has been waiting
    /// since before the tower restarted still shows them.
    #[serde(default)]
    pub(super) model: Option<String>,
    #[serde(default)]
    pub(super) effort: Option<String>,
    /// Who put it in a team other than its folder's, if anyone did. One he placed stays where he put it.
    #[serde(default)]
    pub(super) moved: Option<Mover>,
    /// How many times it has reported. The tower looks at where it belongs on some of them.
    #[serde(default)]
    pub(super) reports: u32,
    /// How far into its harness's record the tower has read what he typed to it at its own keyboard.
    #[serde(default)]
    pub(super) told_upto: u64,
    /// What he has said to it that waits here, where he can still take it back: for one the tower runs itself,
    /// while it was in the middle of something, until it stops; for one being taken over, until that is over; for
    /// any, while it is on a choice at its keyboard ([`Session::at_keyboard`]), until it has moved on.
    #[serde(default)]
    pub(super) queue: Vec<Queued>,
    /// Its own tool has listed it among its open sessions. One of these that the tool lists no longer has
    /// gone, whether or not it said so.
    #[serde(default)]
    pub(super) listed: bool,
    /// It has reported from outside the tower, by its tool's hooks. One that has not is heard only through
    /// its tool's own server, where it has one.
    #[serde(default)]
    pub(super) hooked: bool,
    /// The last turn of its own it was heard to end, by its tool's id for the turn, when the tool gives one.
    /// The same turn told a second time, by another way the tool has of saying it, is not taken again.
    #[serde(default)]
    pub(super) turn: Option<String>,
    /// The commands and skills its tool listed for its session, as it listed them last, for a tool that lists
    /// them that way. Kept apart from the `sessions` table (`session_commands`) so changes to a session do not
    /// re-serialize every agent's command list, while still reading inline lists from older databases.
    #[serde(default, skip_serializing)]
    pub(super) tool_commands: Option<Vec<airband_core::commands::Listed>>,
    /// How many times its tool has listed them anew: told in the roster, so a radio holding the list asks again.
    #[serde(default)]
    pub(super) tool_commands_rev: Count,
    /// Its task list as its tool last told it, for a tool that keeps one: shown on his phone as how far along it
    /// is. Kept, since the tool tells only what changes.
    #[serde(default)]
    pub(super) tasks: Vec<airband_core::agent::Task>,
    /// How many helpers it set going in the background are still running, as its tool last said
    /// ([`airband_core::agent::Event::Helpers`]). Their running alone is not work: one counts only while it is
    /// heard doing something ([`Session::helper_at`]).
    #[serde(default)]
    pub(super) helpers: u32,
    /// When it was last heard doing something, in milliseconds since 1970: an event of its tool's that shows work
    /// ([`super::intake::shows_work`]), or its record written. 0 when never.
    #[serde(default)]
    pub(super) active_at: u64,
    /// When a helper of its own was last heard doing something: one starting, finishing, or its record written.
    #[serde(default)]
    pub(super) helper_at: u64,
    /// A tool call it made has no result yet, as its record said at the last look: it is at work however long
    /// the call runs. Never kept: the next look says again.
    #[serde(skip)]
    pub(super) calling: bool,
    /// How many times its settings have been changed from a radio: told in the roster, so a radio holding them
    /// asks again.
    #[serde(default)]
    pub(super) settings_rev: Count,
    /// He put it away: it is left out of the chat and its teams until he brings it back, or it asks him
    /// something.
    #[serde(default)]
    pub(super) archived: bool,
    /// It is stopped on a choice at its own keyboard: a request or question of its tool's that was on his phone,
    /// whose hook stopped waiting for his answer there while its tool still shows it. The line it was asked in.
    /// Until its tool shows it has moved on (its next step, its turn ending, or its record of the call), it is
    /// waiting on him, and what he says to it waits here ([`Session::queue`]): typed into its prompt it would be
    /// taken as the answer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) at_keyboard: Option<String>,
    /// When his words were last handed to it while it waited between turns (milliseconds since 1970): what is
    /// heard from it after shows it took them in. 0 when nothing waits on that. Never kept.
    #[serde(skip)]
    pub(super) handed_at: u64,
    /// When its screen is to be looked at for a menu its tool may have put up (milliseconds since 1970): set
    /// when a turn ends failed or with nothing said, as a tool's menu after a limit or a lost sign-in comes then.
    /// 0 when none is to be. Never kept.
    #[serde(skip)]
    pub(super) look_at_screen: u64,
    /// When it was given the number it goes by, in milliseconds since 1970: once, when it first appeared or
    /// moved to another team, never worked out again. What decides, of two agents on his computers given the
    /// same number before either knew of the other, which keeps it. Nothing while it has a name of its own; one
    /// kept from before this is given the moment the tower starts ([`Inner::numbers_from_before`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) numbered_at: Option<u64>,
}
/// An agent he put away, as it was when he did: what lists it for him once it has ended.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(super) struct Archived {
    pub(super) id: String,
    pub(super) callsign: Callsign,
    pub(super) team: TeamId,
    pub(super) harness: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) model: Option<String>,
    /// Immutable charter id when this session ran a named agent, so hidden/archived survives session restarts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) defined_id: Option<String>,
    /// When it was first seen ended and not to be brought back (ms): it is let go [`GONE_FOR`] after.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) gone_at: Option<u64>,
}

/// How long one he put away or hid stays listed once it has ended and cannot be brought back: long enough for
/// a tool that signs off and comes back under the same id, and no longer, as there is nothing left of it to use.
pub(super) const GONE_FOR: u64 = 10 * 60 * 1000;
/// How many hidden or archived session/charter ids are remembered so returning sessions stay hidden or archived.
pub(super) const PUT_AWAY_KEEP: usize = 500;

/// Words of his held for an agent the tower runs until it stops: the chat line they are, by its id, and the
/// words. Kept as the pair `[line, words]`, the shape it has always been kept in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "(String, String)", into = "(String, String)")]
pub(super) struct Queued {
    pub(super) line: String,
    pub(super) words: String,
}
impl From<(String, String)> for Queued {
    fn from((line, words): (String, String)) -> Queued {
        Queued { line, words }
    }
}
impl From<Queued> for (String, String) {
    fn from(q: Queued) -> (String, String) {
        (q.line, q.words)
    }
}

impl Session {
    pub(super) fn observed_pid(&self) -> u64 {
        if self.agent.pid.is_none() { return 0 }
        // Older saved sessions have no timestamp for the PID itself.
        self.native_seen.unwrap_or(if self.hooked { self.active_at } else { 0 })
    }

    /// Missing identity is inconclusive. The caller also checks the holder socket.
    pub(super) fn processes_gone(&self, app: &App) -> bool {
        self.agent.pid.or(self.holder_pid).is_some()
            && !self.agent.pid.is_some_and(|pid| app.procs.alive_since(pid, self.observed_pid()))
            && !self.holder_pid.is_some_and(|pid| app.procs.alive(pid))
    }

    /// One just met: nothing heard, nothing queued, nothing known of what it is doing.
    pub(super) fn new(agent: Agent, callsign: Callsign, team: TeamId) -> Session {
        let numbered_at = callsign.numbered().then(now_ms);
        Session { numbered_at, native_seen: agent.pid.map(|_| now_ms()), agent, callsign, team, waiting: false, interrupting: false, holder_missing: false, unstarted: false, cut_short: false, holder_pid: None, scheduled_recovery: false, scheduled: None, turn_ends: 0, turn_ended_at: 0, can_interrupt: false, recorded: None, last_heard: None, pictures: Vec::new(), sending: Default::default(), subagents: 0, doing: None, commentary: None, model: None, effort: None, moved: None, reports: 0, told_upto: 0, queue: Vec::new(), listed: false, hooked: false, turn: None, tool_commands: None, tool_commands_rev: Count::default(), tasks: Vec::new(), helpers: 0, active_at: 0, helper_at: 0, calling: false, settings_rev: Count::default(), archived: false, at_keyboard: None, handed_at: 0, look_at_screen: 0 }
    }
    /// It is in the room he was looking at, or he was in none.
    pub(super) fn in_room(&self, room: Option<&str>) -> bool {
        room.is_none_or(|g| self.team.as_str() == g)
    }
}

/// How many placements are remembered.
const PLACED_KEEP: usize = 400;
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub(super) enum Mover {
    Him,
    Tower,
}
/// Which team an agent was put in, by whom, and when (in milliseconds): the oldest are let go first.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub(super) struct Placed {
    pub(super) team: TeamId,
    pub(super) by: Mover,
    pub(super) at: u64,
}
/// How many numbers of agents that have gone are remembered.
const LEFT_KEEP: usize = 400;
/// How many names he gave agents from a radio are remembered.
const GIVEN_KEEP: usize = 400;
/// A name he gave an agent from a radio (`POST agent/rename`): what follows its team's name, the title its tool
/// gave its session then, and when (in milliseconds; the oldest are let go first). An agent that goes away and
/// comes back (the computer restarted, he resumed it) is called it again, in whichever team it is in, unless its
/// tool's title for it changed since: he renamed it there after.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub(super) struct Given {
    pub(super) name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) title: Option<String>,
    pub(super) at: u64,
    /// No longer set or read ([`Callsign::with_team`]): it said he typed the name with its team's name in
    /// front. Left out while false; a record that has it is still read.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(super) with_team: bool,
}

/// The callsign the name he gave an agent's session makes, in this team.
fn titled(team_name: &str, agent: &Agent, title: &str) -> Option<Callsign> {
    Callsign::titled(team_name, agent.cwd.as_deref().unwrap_or_default(), title)
}

impl Inner {
    /// The team an agent goes in, by id: the one it is in; where it was put before it went away; the team of the
    /// name it was started under; or its folder's team. A team found by the name is written down as where it
    /// was put, so the team keeps it when he renames the team.
    fn team_of(&mut self, agent: &Agent) -> Option<TeamId> {
        if let Some(s) = self.find(&agent.id) {
            return Some(s.team.clone());
        }
        if let Some(Placed { team, .. }) = self.placed.get(&AgentId::new(agent.id.as_str())).filter(|p| self.teams.contains_key(&p.team)) {
            return Some(team.clone());
        }
        if let Some(name) = &agent.name {
            match self.team_he_named(name) {
                Ok(team) => {
                    self.put(&agent.id, &team, Mover::Tower);
                    return Some(team);
                }
                // a name no team can have does not turn it away: it goes in its folder's team, as one started with no name does
                Err(_) => log(format!("{} of {} was started under a team name that cannot be used", short_id(&agent.id), agent.harness)),
            }
        }
        // where he put the agents opened in its folder, on any of his computers
        let folder = agent.cwd.as_deref()?;
        if let Some(team) = self.chosen_for_folder(folder) {
            self.put(&agent.id, &team, Mover::Him);
            return Some(team);
        }
        self.folder_team(folder)
    }
    /// Write down which team an agent was put in, by whom. Only the latest few hundred are remembered: the one
    /// placed longest ago is let go first.
    pub(super) fn put(&mut self, id: &str, team: &TeamId, by: Mover) {
        // later than any before it, though the clock was set back
        let at = self.placed.values().map(|p| p.at + 1).max().unwrap_or(0).max(now_ms());
        self.placed.insert(AgentId::new(id), Placed { team: team.clone(), by, at });
        while self.placed.len() > PLACED_KEEP {
            let Some(oldest) = self.placed.iter().min_by_key(|(_, p)| p.at).map(|(id, _)| id.clone()) else { break };
            self.placed.remove(&oldest);
        }
    }
    pub(super) fn remove(&mut self, agent_id: &str) {
        // it has gone: what it was waiting on him for goes with it, and what it reported is still to be heard. A
        // request for leave it made is over, and its line says the agent ended
        self.close_permits_of(agent_id);
        self.drop_asks(agent_id, Dropped::AgentGone);
        if let Some((callsign, at)) = self.find(agent_id).and_then(|s| Some((s.callsign.clone(), s.numbered_at.filter(|_| s.callsign.numbered())?))) {
            self.numbers_left.insert(AgentId::new(agent_id), (callsign, at));
            while self.numbers_left.len() > LEFT_KEEP {
                let Some(oldest) = self.numbers_left.iter().min_by_key(|(_, (_, at))| *at).map(|(id, _)| id.clone()) else { break };
                self.numbers_left.remove(&oldest);
            }
        }
        self.park_queue(agent_id);
        self.sessions.retain(|s| s.agent.id != agent_id);
        for call in self.calls.values_mut() {
            if call.focus.as_deref() == Some(agent_id) {
                call.focus = None;
            }
        }
    }
    /// The title its tool made for an agent by itself: it is called by it, when it is free, if it is called by a
    /// number or by the title its tool made before; never in place of a name he gave it, in its tool or from his
    /// phone. Kept as the agent's latest made title either way. True when it was renamed.
    pub(super) fn take_made_title(&mut self, id: &str, title: &str) -> bool {
        let Some(s) = self.find(id) else { return false };
        if s.agent.title.is_some() || self.given.contains_key(&AgentId::new(id)) {
            return false;
        }
        let Some(team_name) = self.team_name(&s.team).map(String::from) else { return false };
        let Some(want) = titled(&team_name, &s.agent, title) else { return false };
        let same = |a: &Callsign, b: &Callsign| a.project == b.project && a.number == b.number;
        let before = s.agent.meta.get(airband_core::agent::MADE_TITLE).and_then(serde_json::Value::as_str).and_then(|t| titled(&team_name, &s.agent, t));
        let renamable = !same(&s.callsign, &want) && (!s.callsign.named || before.is_some_and(|b| same(&b, &s.callsign)));
        if let Some(s) = self.session(id) {
            s.agent.meta.insert(airband_core::agent::MADE_TITLE.into(), title.into());
        }
        if renamable && self.callsign_free(&want, Some(id)) {
            self.rename(id, want);
            return true;
        }
        false
    }

    /// An agent reported in. A new one is given a callsign; a known one has what it reported about itself
    /// brought up to date, and takes the name he gave its session if that is new. Returns its callsign, or
    /// nothing for one no team can be found or made for: a team is called by the name the agent was started
    /// under, or by its folder's own name, and no name is made up for one with neither. It is not taken in.
    pub(super) fn check_in(&mut self, agent: &Agent) -> Option<Callsign> {
        // the team it is in, or the one it joins
        let Some(team) = self.team_of(agent) else {
            log(format!("an agent of {} was not taken in: no team can be found or made for it", agent.harness));
            return None;
        };
        let Some(team_name) = self.team_name(&team).map(String::from) else {
            log(format!("an agent of {} was not taken in: its team was not there", agent.harness));
            return None;
        };
        // the name he gave it from a radio, unless its tool's title for it changed since: the later name is his
        let key = AgentId::new(agent.id.as_str());
        if let (Some(t), Some(g)) = (agent.title.as_deref(), self.given.get(&key))
            && g.title.as_deref() != Some(t)
        {
            self.given.remove(&key);
        }
        let given = self.given.get(&key).map(|g| Callsign { project: team_name.clone(), number: g.name.clone(), named: true, with_team: g.with_team });
        // the name he gave the session, when it is new to the tower or has changed, and free: an agent called that
        // already keeps it, however it came by it. One coming back to the name he gave it from a radio takes that
        let wanted = agent.title.as_deref().filter(|t| self.find(&agent.id).is_none_or(|s| s.agent.title.as_deref() != Some(*t))).filter(|_| given.is_none()).and_then(|t| titled(&team_name, agent, t));
        // with no name of his, the title its tool made for it by itself, in place of a number: taken when it is new
        // and free, and again when the tool makes another, unless he has named it since
        let made_of = |a: &Agent| a.meta.get(airband_core::agent::MADE_TITLE).and_then(serde_json::Value::as_str).map(str::to_string);
        let made = made_of(agent).filter(|_| agent.title.is_none() && given.is_none()).and_then(|t| titled(&team_name, agent, &t));
        if self.find(&agent.id).is_none() {
            // one that had a number before it went has it again, and from when it was first given, while nobody
            // has taken it; else the lowest number nobody has
            let back = self.numbers_left.get(&key).cloned().filter(|(c, _)| c.project == team_name && self.number_free(c, &agent.id));
            let named = given.filter(|c| self.callsign_free(c, Some(&agent.id))).or_else(|| wanted.clone().filter(|c| self.callsign_free(c, Some(&agent.id)))).or_else(|| made.clone().filter(|c| self.callsign_free(c, Some(&agent.id))));
            let (callsign, since) = match (named, back) {
                (Some(c), _) => (c, None),
                (None, Some((c, at))) => {
                    self.numbers_left.remove(&key);
                    (c, Some(at))
                }
                (None, None) => (self.next_free(&team_name, None, &[]), None),
            };
            log(format!("{} checked in ({}, team {})", short_id(&agent.id), agent.harness, team_tag(&team)));
            let mut session = Session::new(agent.clone(), callsign, team.clone());
            session.numbered_at = since.or(session.numbered_at);
            self.mail.restore(&mut session);
            self.sessions.push(session);
            // one that was moved to another team before it went away is back there, by whoever put it there
            if let Some(by) = self.placed.get(&AgentId::new(agent.id.as_str())).filter(|p| p.team == team).map(|p| p.by)
                && let Some(s) = self.session(&agent.id) {
                    s.moved = Some(by);
                }
            // one he hid or put away before stays hidden or archived when its session checks back in
            self.restore_put_away(&agent.id);
        } else if let Some(want) = wanted.filter(|c| self.callsign_free(c, Some(&agent.id))) {
            self.rename(&agent.id, want);
        } else if let Some(title) = made_of(agent).filter(|_| made.is_some()) {
            self.take_made_title(&agent.id, &title);
        }
        // one first heard of from its tool's list of open sessions comes without the name it was started
        // under; its own first report has it, and it goes to the team of that name
        if let Some(name) = agent.name.clone().filter(|_| self.find(&agent.id).is_some_and(|s| s.agent.name.is_none() && s.moved != Some(Mover::Him))) {
            if let Some(s) = self.session(&agent.id) {
                s.agent.name = Some(name.clone());
            }
            if let Ok(team) = self.team_he_named(&name) {
                self.move_to(&agent.id, &team, Mover::Tower);
            }
        }
        let Some(s) = self.session(&agent.id) else {
            log(format!("an agent of {} was not taken in: it was let go while it was being taken in", agent.harness));
            return None;
        };
        // an adapter that cannot see something on this event must not erase what an earlier one reported
        if agent.title.is_some() {
            s.agent.title = agent.title.clone();
        }
        if agent.deliver.is_some() {
            s.agent.deliver = agent.deliver.clone();
        }
        if agent.pid.is_some() {
            if s.agent.pid != agent.pid {
                s.native_seen = Some(now_ms());
                s.holder_missing = false;
                s.interrupting = false;
            }
            s.agent.pid = agent.pid;
        }
        if !agent.meta.is_empty() {
            s.agent.meta = agent.meta.clone();
        }
        Some(s.callsign.clone())
    }
    /// The callsigns in use: by every agent here but `except` (by id), and on his other computers.
    fn taken_callsigns(&self, except: Option<&str>) -> Vec<Callsign> {
        self.sessions.iter().filter(|s| Some(s.agent.id.as_str()) != except).map(|s| s.callsign.clone()).chain(self.elsewhere.callsigns.iter().chain(&self.elsewhere.later).cloned()).collect()
    }
    /// The callsigns a new number keeps off: those in use but by agents he put away here, whose numbers are free
    /// for a new one (one he brings back that finds its number taken takes the next free one).
    fn numbers_taken(&self, except: Option<&str>) -> Vec<Callsign> {
        self.sessions.iter().filter(|s| Some(s.agent.id.as_str()) != except && !(s.archived && s.callsign.numbered())).map(|s| s.callsign.clone()).chain(self.elsewhere.callsigns.iter().chain(&self.elsewhere.later).cloned()).collect()
    }
    /// Can the agent `id` have this number again: nobody here or on his other computers is called it, but agents
    /// he put away here?
    pub(super) fn number_free(&self, callsign: &Callsign, id: &str) -> bool {
        !self.numbers_taken(Some(id)).contains(callsign)
    }
    /// Does this agent, numbered the same as one on another of his computers, give way to it? A name of its own
    /// there wins over a number. Of two numbers, the one given first stays, by when each computer said it gave
    /// it, and by the agents' ids when that is the same millisecond. A number there whose computer does not say
    /// when it gave it is from a tower from before that was said: the later of the two computers in his list
    /// gives way, as it always has.
    pub(super) fn gives_way(&self, s: &Session) -> bool {
        if !s.callsign.numbered() {
            return false;
        }
        let mine = (s.numbered_at.unwrap_or(0), s.agent.id.as_str());
        let earlier = self.elsewhere.callsigns.iter().filter(|c| **c == s.callsign).map(|c| (c, true));
        let later = self.elsewhere.later.iter().filter(|c| **c == s.callsign).map(|c| (c, false));
        earlier.chain(later).any(|(theirs, before)| {
            if theirs.named {
                return true;
            }
            match self.elsewhere.since.iter().find(|n| n.callsign == s.callsign) {
                Some(n) => (n.at, n.agent.as_str()) < mine,
                None => before,
            }
        })
    }
    /// Sessions kept by a tower from before numbers were kept with them are given theirs now, as they are, so
    /// nobody's name changes on the way.
    pub(super) fn numbers_from_before(&mut self) {
        let now = now_ms();
        for s in self.sessions.iter_mut().filter(|s| s.callsign.numbered() && s.numbered_at.is_none()) {
            s.numbered_at = Some(now);
        }
    }
    /// Can the agent `except` (by id) be called this: no other agent here or on his other computers is?
    pub(super) fn callsign_free(&self, callsign: &Callsign, except: Option<&str>) -> bool {
        !self.taken_callsigns(except).contains(callsign)
    }
    /// The next free numbered callsign in the team called `team_name`: free among the callsigns in use (but
    /// `except`'s), and none of `also`. The one rule for handing out a number.
    pub(super) fn next_free(&self, team_name: &str, except: Option<&str>, also: &[Callsign]) -> Callsign {
        let taken: Vec<Callsign> = self.numbers_taken(except).into_iter().chain(also.iter().cloned()).collect();
        Callsign::next_in(team_name, &taken)
    }
    /// Put a session in another of his teams, by the team's id. Returns what it was called and what it is
    /// called now, or nothing when it is already there or there is no such team.
    pub(super) fn move_to(&mut self, id: &str, team: &TeamId, by: Mover) -> Option<(Callsign, Callsign)> {
        let was = self.find(id)?.callsign.clone();
        let name = self.teams.get(team)?.name.clone();
        let to = was.moved_to(name.as_str(), &self.taken_callsigns(Some(id)))?;
        if self.find(id)?.team == *team {
            // already there: if it was he who said so, it now stays
            if by == Mover::Him {
                self.session(id)?.moved = Some(Mover::Him);
            }
            return None;
        }
        self.rename(id, to.clone());
        let s = self.session(id)?;
        s.team = team.clone();
        s.moved = Some(by);
        self.put(id, team, by);
        Some((was, to))
    }
    /// Call a session something else. Its messages are found by its id, and a radio shows each by what its agent
    /// is called in the roster now, so nothing is carried over and no message is sent again: the roster's change
    /// carries the new name.
    pub(super) fn rename(&mut self, id: &str, to: Callsign) {
        let Some(s) = self.session(id) else { return };
        if s.callsign == to {
            return;
        }
        log(format!("{} has a new name", short_id(id)));
        // a new number is given now; a name of its own has none
        s.numbered_at = to.numbered().then(now_ms);
        s.callsign = to;
    }
    /// A new session takes over the name (and team, if moved) of the one whose work it carries on, and that one is
    /// called what the new one was: he goes on speaking to the agent by the name he knows, and it keeps its place
    /// in the team's org. A name he gave it goes with it.
    pub(super) fn takes_name(&mut self, new: &str, old: &str) {
        let (Some(was_new), Some(was_old)) = (self.find(new).map(|s| s.callsign.clone()), self.find(old).map(|s| s.callsign.clone())) else { return };
        let (old_team, old_moved, when) = match self.find(old) {
            Some(s) => (s.team.clone(), s.moved, s.numbered_at),
            None => return,
        };
        if let Some(s) = self.session(new)
            && s.team != old_team
        {
            s.team = old_team.clone();
            s.moved = old_moved;
            if let Some(by) = old_moved {
                self.put(new, &old_team, by);
            }
        }
        self.rename(old, was_new);
        self.rename(new, was_old);
        // its number is from when the old one was first given it
        if let (Some(at), Some(s)) = (when, self.session(new)) {
            s.numbered_at = Some(at);
        }
        if let Some(given) = self.given.remove(&AgentId::new(old)) {
            self.given.insert(AgentId::new(new), given);
        }
    }
    /// An agent carried on in a new process keeps the name it had, when nobody has taken it meanwhile. Renamed
    /// the way every rename is.
    pub(super) fn keep_name(&mut self, id: &str, name: Callsign) -> bool {
        if !self.callsign_free(&name, Some(id)) {
            return false;
        }
        // its number, from when it was first given
        let since = self.numbers_left.remove(&AgentId::new(id)).filter(|(c, _)| *c == name).map(|(_, at)| at);
        self.rename(id, name);
        if let (Some(at), Some(s)) = (since, self.session(id)) {
            s.numbered_at = Some(at);
        }
        true
    }
    /// He gave an agent a name of its own from a radio, by its id: what follows its team's name, as he typed it
    /// ([`Callsign::given`]). Refused, and said, when another agent of his here or on another computer is called
    /// that. Remembered, so it is called that again when it comes back. Returns what it is called now.
    pub(super) fn rename_agent(&mut self, id: &str, typed: &str) -> Result<Callsign, String> {
        let Some(team) = self.find(id).map(|s| s.team.clone()) else { return Err(Say::NotRunning.said()) };
        let team_name = self.team_name(&team).map(String::from).ok_or_else(|| Say::TeamGone.said())?;
        let to = Callsign::given(&team_name, typed)?;
        if !self.callsign_free(&to, Some(id)) {
            return Err(Say::AgentNameTaken(&to.shown()).said());
        }
        let title = self.find(id).and_then(|s| s.agent.title.clone());
        self.rename(id, to.clone());
        // and named so, or numbered again, as he wrote it
        if let Some(s) = self.session(id) {
            (s.callsign.named, s.callsign.with_team) = (to.named, to.with_team);
            // a number he typed is given now, though the name it had read the same
            if to.numbered() && s.numbered_at.is_none() {
                s.numbered_at = Some(now_ms());
            } else if to.named {
                s.numbered_at = None;
            }
        }
        let key = AgentId::new(id);
        if to.named {
            let at = self.given.values().map(|g| g.at + 1).max().unwrap_or(0).max(now_ms());
            self.given.insert(key, Given { name: to.number.clone(), title, at, with_team: to.with_team });
            while self.given.len() > GIVEN_KEEP {
                let Some(oldest) = self.given.iter().min_by_key(|(_, g)| g.at).map(|(id, _)| id.clone()) else { break };
                self.given.remove(&oldest);
            }
        } else {
            self.given.remove(&key);
        }
        Ok(to)
    }
    /// Name an Agent Builder chat "Agent Builder" (or "Agent Builder 2", ...), either right away if it has
    /// already checked in or in `given` so it takes that name when it checks in (and never gets overwritten by
    /// its tool's auto-title).
    pub(super) fn pre_name_builder(&mut self, id: &str, team_name: &str) -> String {
        let team = self.find(id).and_then(|s| self.team_name(&s.team).map(String::from)).unwrap_or_else(|| team_name.to_string());
        let (candidate, to) = (1u32..)
            .map(|n| if n == 1 { "Agent Builder".to_string() } else { format!("Agent Builder {n}") })
            .find_map(|label| {
                let to = Callsign::given(&team, &label).ok()?;
                self.callsign_free(&to, Some(id)).then_some((label, to))
            })
            .expect("an Agent Builder name is free");
        if self.find(id).is_some() {
            drop(self.rename_agent(id, &candidate));
        } else {
            let at = self.given.values().map(|g| g.at + 1).max().unwrap_or(0).max(now_ms());
            self.given.insert(AgentId::new(id), Given { name: to.number, title: None, at, with_team: to.with_team });
        }
        candidate
    }
    pub(super) fn callsigns(&self) -> Vec<Callsign> {
        self.sessions.iter().map(|s| s.callsign.clone()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_placement_let_go_is_the_oldest_whatever_its_id() {
        let mut inner = Inner::default();
        let team = TeamId::new("t1");
        // ids that sort the other way from the order they were placed in
        for n in (0..PLACED_KEEP + 1).rev() {
            inner.put(&format!("agent-{n:04}"), &team, Mover::Tower);
        }
        assert_eq!(inner.placed.len(), PLACED_KEEP);
        assert!(!inner.placed.contains_key(&AgentId::new(format!("agent-{PLACED_KEEP:04}"))), "the first one placed is let go");
        assert!(inner.placed.contains_key(&AgentId::new("agent-0000")), "the last one placed is kept, though its id sorts first");
    }

    #[test]
    fn a_rename_changes_the_roster_and_sends_no_message_again() {
        let mut inner = Inner::default();
        let a = Agent { cwd: Some("/x/shop".into()), ..crate::adapters::agent_with("a", "test") };
        inner.check_in(&a).unwrap();
        let s = inner.find("a").unwrap().clone();
        inner.record(Entry::said("line".into(), &s, None, "done".into()));
        inner.record(Entry::his("his".into(), std::slice::from_ref(&s), "thanks".into()));
        let revs = |inner: &Inner| inner.log.iter().map(|e| e.rev).collect::<Vec<_>>();
        let (lines, roster) = (revs(&inner), inner.roster_rev(&Default::default()));
        inner.rename("a", Callsign::titled("shop", "/x/shop", "refunds").unwrap());
        assert_ne!(inner.roster_rev(&Default::default()), roster, "the roster carries the new name");
        assert_eq!(revs(&inner), lines, "no line of it is sent again");
    }

    fn shop(id: &str, title: Option<&str>) -> Agent {
        Agent { cwd: Some("/x/shop".into()), title: title.map(String::from), ..crate::adapters::agent_with(id, "test") }
    }

    #[test]
    fn an_agent_he_renames_answers_to_the_new_name_and_not_the_old() {
        let mut inner = Inner::default();
        inner.check_in(&shop("a", None)).unwrap();
        inner.check_in(&shop("b", None)).unwrap();
        let roster = inner.roster_rev(&Default::default());
        let now = inner.rename_agent("a", "  Shop Refunds ").unwrap();
        assert_eq!((now.text(), now.named), ("shop refunds".to_string(), true));
        assert_eq!(inner.find("a").unwrap().callsign, now);
        assert_ne!(inner.roster_rev(&Default::default()), roster, "every radio is sent the new name");
        // typed with the team's name in front: shown and said by its own name all the same
        assert_eq!(inner.called(inner.find("a").unwrap()).said, "refunds");
        // what he says reaches it by the new name; the old one is free, and nobody answers to it
        let live = inner.callsigns();
        let to = |said: &str| airband_core::routing::parse_utterance(said, &live).to.into_iter().map(|i| live[i].text()).collect::<Vec<_>>();
        assert_eq!(to("@refunds check the totals"), ["shop refunds"]);
        assert_eq!(to("@shoprefunds check the totals"), ["shop refunds"]);
        assert!(to("@shop1 check the totals").is_empty(), "nobody is shop one now");
        // a number he types is a number again
        assert_eq!(inner.rename_agent("a", "1").unwrap().text(), "shop one");
        assert!(inner.find("a").unwrap().callsign.numbered() && !inner.given.contains_key(&AgentId::new("a")));
    }

    /// A name he gives is shown by its own part, typed with its team's name in front or without, and again when
    /// the agent comes back.
    #[test]
    fn a_name_he_gives_is_shown_by_its_own_part_and_again_when_it_comes_back() {
        let mut inner = Inner::default();
        let ff = |id: &str| Agent { cwd: Some("/x/ff".into()), ..crate::adapters::agent_with(id, "test") };
        inner.check_in(&ff("a")).unwrap();
        inner.check_in(&ff("b")).unwrap();
        let now = inner.rename_agent("a", "FF PC").unwrap();
        let called = |inner: &Inner, id: &str| inner.called(inner.find(id).unwrap());
        assert_eq!((now.text(), called(&inner, "a").shown, called(&inner, "a").badge), ("ff pc".to_string(), "pc".to_string(), "P".to_string()));
        let live = inner.callsigns();
        let to = |said: &str| airband_core::routing::parse_utterance(said, &live).to.into_iter().map(|i| live[i].text()).collect::<Vec<_>>();
        assert_eq!((to("@ffpc go"), to("@pc go")), (vec!["ff pc".to_string()], vec!["ff pc".to_string()]));
        inner.rename_agent("b", "ff removals").unwrap();
        assert_eq!((called(&inner, "b").shown, called(&inner, "b").badge), ("removals".to_string(), "R".to_string()));
        // it comes back called the same
        inner.remove("a");
        inner.check_in(&ff("a")).unwrap();
        assert_eq!(called(&inner, "a").shown, "pc");
        // a record kept from before reads as it did
        let old: Given = serde_json::from_str(r#"{"name":"pc","at":1}"#).unwrap();
        assert!(!old.with_team);
        assert!(!serde_json::to_string(&Given { with_team: false, ..old }).unwrap().contains("with_team"));
    }

    #[test]
    fn a_name_another_agent_has_here_or_on_another_computer_is_refused_and_said() {
        let mut inner = Inner::default();
        inner.check_in(&shop("a", None)).unwrap();
        inner.check_in(&shop("b", Some("refunds"))).unwrap();
        inner.check_in(&shop("c", None)).unwrap();
        let was = inner.find("a").unwrap().callsign.clone();
        assert_eq!(inner.rename_agent("a", "refunds"), Err("You already have an agent called shop refunds.".to_string()));
        assert_eq!(inner.rename_agent("a", "shop 2"), Err("You already have an agent called shop 2.".to_string()));
        // a team he named himself keeps its name though another computer has a team of it
        let team = inner.team_at("/x/shop").unwrap();
        inner.rename_team(&team, "shop").unwrap();
        inner.taken_elsewhere(airband_core::radio::Taken { callsigns: vec![Callsign { project: "shop".into(), number: "orders".into(), named: true, with_team: false }], teams: vec![], ..Default::default() });
        assert!(inner.rename_agent("a", "orders").is_err(), "a name on another of his computers is taken too");
        assert_eq!(inner.rename_agent("a", "!!"), Err("An agent\u{2019}s name is letters and numbers, 32 at most.".to_string()));
        assert_eq!(inner.rename_agent("gone", "x"), Err(Say::NotRunning.said()));
        assert_eq!(inner.find("a").unwrap().callsign, was, "nothing changed");
        // its own name again is no clash
        assert!(inner.rename_agent("b", "shop refunds").is_ok());
    }

    #[test]
    fn an_agent_he_renamed_is_called_it_again_when_it_comes_back_until_its_tool_names_it_anew() {
        let mut inner = Inner::default();
        inner.check_in(&shop("a", Some("fixes"))).unwrap();
        inner.rename_agent("a", "invoices").unwrap();
        // the same title on its next report keeps his name
        assert_eq!(inner.check_in(&shop("a", Some("fixes"))).unwrap().text(), "shop invoices");
        // it ended (or the tower restarted and it was let go), and he resumed it: it comes back as he named it
        inner.remove("a");
        assert_eq!(inner.check_in(&shop("a", Some("fixes"))).unwrap().text(), "shop invoices");
        // one new whose tool's title asks for that name takes a number: the name is his
        assert!(inner.check_in(&shop("b", Some("invoices"))).unwrap().numbered());
        assert_eq!(inner.find("a").unwrap().callsign.text(), "shop invoices");
        // he named it again in its tool, later: that name wins, and his radio name is let go
        assert_eq!(inner.check_in(&shop("a", Some("billing"))).unwrap().text(), "shop billing");
        inner.remove("a");
        assert_eq!(inner.check_in(&shop("a", Some("billing"))).unwrap().text(), "shop billing");
    }

    #[test]
    fn the_name_he_gave_goes_with_it_to_another_team_and_through_a_team_rename() {
        let mut inner = Inner::default();
        inner.check_in(&shop("a", None)).unwrap();
        inner.check_in(&Agent { cwd: Some("/x/garden".into()), ..crate::adapters::agent_with("g", "test") }).unwrap();
        inner.rename_agent("a", "invoices").unwrap();
        let (shop_team, garden) = (inner.team_at("/x/shop").unwrap(), inner.team_at("/x/garden").unwrap());
        inner.rename_team(&shop_team, "store").unwrap();
        assert_eq!(inner.find("a").unwrap().callsign.text(), "store invoices");
        inner.move_to("a", &garden, Mover::Him).unwrap();
        assert_eq!(inner.find("a").unwrap().callsign.text(), "garden invoices");
        inner.remove("a");
        assert_eq!(inner.check_in(&shop("a", None)).unwrap().text(), "garden invoices", "back in the team he put it in, by the name he gave it");
    }

    #[test]
    fn two_sessions_named_alike_settle_once_and_check_in_by_turns_without_a_rename() {
        let mut inner = Inner::default();
        let agent = |id: &str, title: &str| Agent { cwd: Some("/x/shop".into()), title: Some(title.into()), ..crate::adapters::agent_with(id, "test") };
        let (a, b) = (agent("a", "shop removals"), agent("b", "removals"));
        let first = (inner.check_in(&a).unwrap(), inner.check_in(&b).unwrap());
        // the one that had the name first keeps it; the other takes a number
        assert!(first.0.named && !first.1.named, "{first:?}");
        for _ in 0..5 {
            assert_eq!((inner.check_in(&a).unwrap(), inner.check_in(&b).unwrap()), first);
            assert_eq!((inner.check_in(&b).unwrap(), inner.check_in(&a).unwrap()), (first.1.clone(), first.0.clone()));
        }
    }

    /// What each agent here is called, by id, in the order they came.
    fn called(inner: &Inner) -> Vec<(String, String)> {
        inner.sessions.iter().map(|s| (s.agent.id.clone(), s.callsign.text())).collect()
    }
    fn numbered(number: &str) -> Callsign {
        Callsign { project: "shop".into(), number: number.into(), named: false, with_team: false }
    }
    /// Another computer has an agent called `number`, numbered at `at`, after this one in his list.
    fn later(number: &str, agent: &str, at: Option<u64>) -> airband_core::radio::Taken {
        let since = at.map(|at| airband_core::radio::NumberedSince { callsign: numbered(number), agent: agent.into(), at }).into_iter().collect();
        airband_core::radio::Taken { later: vec![numbered(number)], since, ..Default::default() }
    }

    /// "I used to have this chat be called Airband One, but then when I added a new one, that one became Airband
    /// One, this one became three."
    #[test]
    fn three_agents_keep_their_numbers_when_a_fourth_joins() {
        let mut inner = Inner::default();
        for id in ["a", "b", "c"] {
            inner.check_in(&shop(id, None)).unwrap();
        }
        let three = called(&inner);
        assert_eq!(three.iter().map(|(_, c)| c.as_str()).collect::<Vec<_>>(), ["shop one", "shop two", "shop three"]);
        let given: Vec<Option<u64>> = inner.sessions.iter().map(|s| s.numbered_at).collect();
        assert!(given.iter().all(Option::is_some), "each is given its number when it appears");
        // a fourth, even one its tool calls "shop 1", takes the lowest number nobody has
        inner.check_in(&shop("d", Some("shop 1"))).unwrap();
        assert_eq!(called(&inner)[..3], three[..]);
        assert_eq!(inner.find("d").unwrap().callsign.text(), "shop four");
        // the first three report again, in another order: nothing is worked out again
        for id in ["c", "a", "b"] {
            inner.check_in(&shop(id, None)).unwrap();
        }
        assert_eq!(called(&inner)[..3], three[..]);
        assert_eq!(inner.sessions.iter().take(3).map(|s| s.numbered_at).collect::<Vec<_>>(), given);
    }

    /// Two computers gave "shop one" before either knew of the other: the agent that had it first keeps it,
    /// whichever computer it is on, and the newer one takes the next free number.
    #[test]
    fn of_two_agents_on_two_computers_given_one_number_the_older_keeps_it() {
        let mut inner = Inner::default();
        for id in ["a", "b"] {
            inner.check_in(&shop(id, None)).unwrap();
        }
        // a team he named keeps its name though a computer before this one has a team of it
        inner.rename_team(&inner.team_at("/x/shop").unwrap(), "shop").unwrap();
        let a_at = inner.find("a").unwrap().numbered_at.unwrap();
        // a later computer's newer "shop one": a keeps its number, and the new one is kept off it
        assert!(!inner.taken_elsewhere(later("one", "far", Some(a_at + 1))));
        assert_eq!(inner.find("a").unwrap().callsign.text(), "shop one");
        // an older one there: a gives way, to the lowest number nobody has, and is numbered now
        assert!(inner.taken_elsewhere(later("one", "far", Some(a_at - 1))));
        assert_eq!(inner.find("a").unwrap().callsign.text(), "shop three");
        assert!(inner.find("a").unwrap().numbered_at.unwrap() >= a_at);
        // given in the same millisecond: the lower id keeps it, on both computers alike
        let b_at = inner.find("b").unwrap().numbered_at.unwrap();
        assert!(!inner.taken_elsewhere(later("two", "c", Some(b_at))), "b is before c");
        assert!(inner.taken_elsewhere(later("two", "a0", Some(b_at))), "a0 is before b");
        // a computer that does not say when it numbered its agents is from before: the later of the two gives
        // way, as it always has, so this one keeps its own against a later one and gives way to an earlier one
        let one = inner.find("b").unwrap().callsign.number.clone();
        assert!(!inner.taken_elsewhere(later(&one, "old", None)));
        assert!(inner.taken_elsewhere(airband_core::radio::Taken { callsigns: vec![numbered(&one)], ..Default::default() }));
        assert_ne!(inner.find("b").unwrap().callsign.number, one);
        // a name of its own there wins over a number
        let mine = inner.find("a").unwrap().callsign.clone();
        let theirs = Callsign { named: true, ..mine.clone() };
        assert!(inner.taken_elsewhere(airband_core::radio::Taken { later: vec![theirs], ..Default::default() }));
        assert_ne!(inner.find("a").unwrap().callsign, mine);
    }

    #[test]
    fn the_lowest_free_number_is_given_again_only_once_its_agent_ended_or_was_put_away() {
        let mut inner = Inner::default();
        for id in ["a", "b", "c", "d"] {
            inner.check_in(&shop(id, None)).unwrap();
        }
        // b ended for good: its number is the lowest free one
        inner.remove("b");
        inner.check_in(&shop("e", None)).unwrap();
        assert_eq!(inner.find("e").unwrap().callsign.text(), "shop two");
        // c put away: still called it while it is away, and its number free for a new one
        assert!(inner.archive("c", true));
        assert_eq!(inner.find("c").unwrap().callsign.text(), "shop three");
        inner.check_in(&shop("f", None)).unwrap();
        assert_eq!(inner.find("f").unwrap().callsign.text(), "shop three");
        // brought back with its number taken: the next free one
        assert!(inner.archive("c", false));
        assert_eq!(inner.find("c").unwrap().callsign.text(), "shop five");
        // one put away and brought back while its number is free keeps it
        assert!(inner.archive("d", true));
        assert!(inner.archive("d", false));
        assert_eq!(inner.find("d").unwrap().callsign.text(), "shop four");
        // one carried on in a new process has its own number again, from when it was first given
        let a_at = inner.find("a").unwrap().numbered_at;
        inner.remove("a");
        inner.check_in(&shop("a", None)).unwrap();
        assert_eq!((inner.find("a").unwrap().callsign.text(), inner.find("a").unwrap().numbered_at), ("shop one".to_string(), a_at));
    }

    #[test]
    fn a_name_he_typed_is_never_renumbered() {
        let mut inner = Inner::default();
        for id in ["a", "b"] {
            inner.check_in(&shop(id, None)).unwrap();
        }
        let typed = inner.rename_agent("a", "refunds").unwrap();
        assert_eq!(inner.find("a").unwrap().numbered_at, None, "a name of its own has no number");
        // new agents, one whose tool asks for the name, agents ending, and another computer's numbers: it keeps it
        inner.check_in(&shop("c", Some("refunds"))).unwrap();
        assert!(inner.find("c").unwrap().callsign.numbered());
        inner.remove("b");
        inner.check_in(&shop("d", None)).unwrap();
        inner.taken_elsewhere(later("one", "far", Some(0)));
        assert!(inner.archive("a", true) && inner.archive("a", false));
        let now = inner.find("a").unwrap().callsign.clone();
        assert_eq!((now.text(), now.named), (typed.text(), true));
        // a number he types is a number, given now
        assert!(inner.rename_agent("a", "9").unwrap().numbered());
        assert!(inner.find("a").unwrap().numbered_at.is_some());
    }

    #[test]
    fn a_session_kept_from_before_numbers_were_kept_is_given_its_own_now() {
        let mut inner = Inner::default();
        for id in ["a", "b", "c"] {
            inner.check_in(&shop(id, None)).unwrap();
        }
        inner.rename_agent("b", "refunds").unwrap();
        let before = called(&inner);
        // as an older tower kept them: no time given
        let kept: Vec<serde_json::Value> = inner.sessions.iter().map(|s| serde_json::to_value(s).unwrap()).map(|mut v| { v.as_object_mut().unwrap().remove("numbered_at"); v }).collect();
        inner.sessions = serde_json::from_value(serde_json::Value::Array(kept)).unwrap();
        assert!(inner.sessions.iter().all(|s| s.numbered_at.is_none()));
        inner.numbers_from_before();
        assert_eq!(called(&inner), before, "nobody's name changes");
        assert!(inner.find("a").unwrap().numbered_at.is_some() && inner.find("c").unwrap().numbered_at.is_some());
        assert_eq!(inner.find("b").unwrap().numbered_at, None);
    }
}
