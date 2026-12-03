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
    /// The line of the last thing he heard from it, for "say more" and "repeat".
    #[serde(default)]
    pub(super) last_heard: Option<String>,
    /// Pictures it has touched since it last spoke; they go with what it says next.
    #[serde(default)]
    pub(super) pictures: Vec<pictures::Seen>,
    /// Subagents it has running.
    #[serde(default)]
    pub(super) subagents: u32,
    /// What it is doing right now, while it works: its harness's words for its latest step. Never kept.
    #[serde(skip)]
    pub(super) doing: Option<String>,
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
    /// For one the tower runs itself: what he has said to it while it was in the middle of something. Held
    /// here, where he can still take it back, until it stops.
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
    /// them that way. Kept, since the tool lists them only when the session opens and when they change.
    #[serde(default)]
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
}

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
    /// One just met: nothing heard, nothing queued, nothing known of what it is doing.
    pub(super) fn new(agent: Agent, callsign: Callsign, team: TeamId) -> Session {
        Session { agent, callsign, team, waiting: false, last_heard: None, pictures: Vec::new(), subagents: 0, doing: None, model: None, effort: None, moved: None, reports: 0, told_upto: 0, queue: Vec::new(), listed: false, hooked: false, turn: None, tool_commands: None, tool_commands_rev: Count::default(), tasks: Vec::new(), helpers: 0, active_at: 0, helper_at: 0, calling: false, settings_rev: Count::default(), archived: false }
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
        self.folder_team(agent.cwd.as_deref()?)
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
        // it has gone: what it was waiting on him for goes with it, and what it reported is still to be heard
        self.drop_asks(agent_id, Dropped::AgentGone);
        self.sessions.retain(|s| s.agent.id != agent_id);
        for call in self.calls.values_mut() {
            if call.focus.as_deref() == Some(agent_id) {
                call.focus = None;
            }
        }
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
        // the name he gave the session, when it is new to the tower or has changed
        let wanted = agent.title.as_deref().filter(|t| self.find(&agent.id).is_none_or(|s| s.agent.title.as_deref() != Some(*t))).and_then(|t| titled(&team_name, agent, t));
        if let Some(want) = &wanted {
            self.make_room(&agent.id, want, &team_name);
        }
        if self.find(&agent.id).is_none() {
            let callsign = wanted.clone().filter(|c| self.callsign_free(c, Some(&agent.id))).unwrap_or_else(|| {
                self.next_free(&team_name, None, &[])
            });
            log(format!("{} checked in ({}, team {})", short_id(&agent.id), agent.harness, team_tag(&team)));
            self.sessions.push(Session::new(agent.clone(), callsign, team.clone()));
            // one that was moved to another team before it went away is back there, by whoever put it there
            if let Some(by) = self.placed.get(&AgentId::new(agent.id.as_str())).filter(|p| p.team == team).map(|p| p.by)
                && let Some(s) = self.session(&agent.id) {
                    s.moved = Some(by);
                }
        } else if let Some(want) = wanted.filter(|c| self.callsign_free(c, Some(&agent.id))) {
            self.rename(&agent.id, want);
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
            s.agent.pid = agent.pid;
        }
        if !agent.meta.is_empty() {
            s.agent.meta = agent.meta.clone();
        }
        Some(s.callsign.clone())
    }
    /// A session is about to take the callsign `want`. If another session holds it only because of the order it
    /// arrived in, that one moves to the next free number; one that was given the name by him keeps it.
    fn make_room(&mut self, id: &str, want: &Callsign, team_name: &str) {
        let Some(holder) = self.sessions.iter().find(|s| s.callsign == *want && s.agent.id != id).cloned() else { return };
        if holder.agent.title.as_deref().and_then(|t| titled(team_name, &holder.agent, t)).as_ref() == Some(want) {
            return;
        }
        let to = self.next_free(team_name, Some(&holder.agent.id), std::slice::from_ref(want));
        self.rename(&holder.agent.id, to);
    }
    /// The callsigns in use: by every agent here but `except` (by id), and on his other computers.
    fn taken_callsigns(&self, except: Option<&str>) -> Vec<Callsign> {
        self.sessions.iter().filter(|s| Some(s.agent.id.as_str()) != except).map(|s| s.callsign.clone()).chain(self.elsewhere.iter().cloned()).collect()
    }
    /// Can the agent `except` (by id) be called this: no other agent here or on his other computers is?
    pub(super) fn callsign_free(&self, callsign: &Callsign, except: Option<&str>) -> bool {
        !self.taken_callsigns(except).contains(callsign)
    }
    /// The next free numbered callsign in the team called `team_name`: free among the callsigns in use (but
    /// `except`'s), and none of `also`. The one rule for handing out a number.
    pub(super) fn next_free(&self, team_name: &str, except: Option<&str>, also: &[Callsign]) -> Callsign {
        let taken: Vec<Callsign> = self.taken_callsigns(except).into_iter().chain(also.iter().cloned()).collect();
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
        s.callsign = to;
    }
    /// An agent carried on in a new process keeps the name it had, when nobody has taken it meanwhile. Renamed
    /// the way every rename is.
    pub(super) fn keep_name(&mut self, id: &str, name: Callsign) -> bool {
        if !self.callsign_free(&name, Some(id)) {
            return false;
        }
        self.rename(id, name);
        true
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
}
