//! The agents on the radio, as the state holds them: found by id, let go when gone, and what each is doing.
use super::*;

/// An agent not heard doing anything for this long, with no tool call open, is not at work: a turn its tool
/// never said was over, or helpers that are only there, are not shown as work for ever.
pub(in crate::tower) const ACTIVE_FOR_MS: u64 = 15 * 60 * 1000;
/// How long an agent that waited between turns has to be heard from once his words are handed to it, before it
/// is taken as held by something on its screen ([`Inner::not_taking_in`]). A turn starts in a second or two; a
/// busy computer's can take some seconds more.
pub(in crate::tower) const TAKES_IN_WITHIN_MS: u64 = 45_000;
/// A radio not heard from for this long has nothing worth keeping: it is let go.
const RADIO_KEPT_FOR: Duration = Duration::from_secs(86_400);

/// Single-pass lookup over `Inner::log` and `Inner::permits` used by bulk roster/asking/stalled queries.
struct AgentLogIndex<'a> {
    last_said: HashMap<&'a str, &'a Entry>,
    last_any: HashMap<&'a str, &'a Entry>,
    pending_transfer: HashMap<&'a str, &'a Entry>,
    has_open: HashSet<&'a str>,
    nonblocking: HashSet<&'a str>,
}

impl Inner {
    /// Ownership comes from the approved definition bound to the session. Callsigns
    /// can be renamed or shared by several sessions and do not establish parentage.
    pub(in crate::tower) fn named_parent(&self, id: &str) -> Option<&str> {
        self.reporting.get(id).map(|owner| owner.lead.as_str())
    }

    pub(in crate::tower) fn org_for_team(&self, team_name: &str) -> Option<&airband_core::org::TeamOrg> {
        self.orgs.get(&team_name.trim().to_lowercase())
    }

    /// Resolve an agent's effective org policy (combining its team's synced `TeamOrg` and any engine `reports_to`).
    pub(in crate::tower) fn resolve_org(&self, id: &str) -> airband_core::org::Resolved {
        let mut res = if let Some(s) = self.find(id) {
            let team = self.team_name(&s.team).unwrap_or_default();
            let callsign = s.callsign.text();
            if let Some(org) = self.org_for_team(team) {
                let r = airband_core::org::AgentRef {
                    id: &s.agent.id,
                    defined_as: self.defined_as.get(id).map(String::as_str),
                    callsign: &callsign,
                    short_name: &s.callsign.number,
                    team,
                };
                org.resolve(&r)
            } else {
                airband_core::org::Resolved::default()
            }
        } else {
            airband_core::org::Resolved::default()
        };
        if let Some(engine) = self.reporting.get(id) {
            if res.reports_to.is_none() {
                res.reports_to = Some(engine.lead.clone());
            }
            if !res.can_talk_to.iter().any(|t| t.eq_ignore_ascii_case(&engine.lead)) {
                res.can_talk_to.push(engine.lead.clone());
            }
            res.can_ping_user = false;
            res.restricted = true;
        }
        res
    }

    /// Resolve a remote peer card's org policy from the synced `TeamOrg` of its team (plus its `family`).
    pub(in crate::tower) fn resolve_card_org(&self, card: &airband_core::peer::Card) -> airband_core::org::Resolved {
        let short = airband_core::org::short_callsign(&card.callsign, &card.team);
        let mut res = if let Some(org) = self.org_for_team(&card.team) {
            let r = airband_core::org::AgentRef {
                id: &card.agent,
                defined_as: card.family.as_ref().and_then(|f| f.name.as_deref()),
                callsign: &card.callsign,
                short_name: short,
                team: &card.team,
            };
            org.resolve(&r)
        } else {
            airband_core::org::Resolved::default()
        };
        if let Some(fam) = &card.family
            && fam.worker
        {
            if res.reports_to.is_none() {
                res.reports_to = fam.parent.clone();
            }
            if let Some(parent) = &fam.parent
                && !res.can_talk_to.iter().any(|t| t.eq_ignore_ascii_case(parent))
            {
                res.can_talk_to.push(parent.clone());
            }
            res.can_ping_user = false;
            res.restricted = true;
        }
        res
    }

    /// True when either `id`'s team has a configured `TeamOrg` or `id` has an org rule.
    pub(in crate::tower) fn has_team_org(&self, id: &str) -> bool {
        self.find(id)
            .and_then(|s| self.team_name(&s.team))
            .is_some_and(|t| self.org_for_team(t).is_some())
    }

    /// Effective lead name for `id` (from engine `reports_to` or team org), when it reports to someone.
    pub(in crate::tower) fn effective_parent(&self, id: &str) -> Option<String> {
        if let Some(lead) = self.named_parent(id) {
            return Some(lead.to_string());
        }
        self.resolve_org(id).reports_to
    }

    /// Reporting metadata for diverting unsolicited output/questions when `id` may not ping the user directly.
    pub(in crate::tower) fn effective_reporting(&self, id: &str) -> Option<Reporting> {
        if let Some(r) = self.reporting.get(id) {
            return Some(r.clone());
        }
        let s = self.find(id)?;
        let res = self.resolve_org(id);
        if res.can_ping_user {
            return None;
        }
        let worker = self.defined_as.get(id).cloned().unwrap_or_else(|| s.callsign.text());
        Some(Reporting { worker, lead: res.reports_to.unwrap_or_default() })
    }

    /// Whether `id` is permitted to ping the user directly (notifications, feed, `send_to_user`, `ask_user`).
    pub(in crate::tower) fn can_ping_user(&self, id: &str) -> bool {
        !self.reporting.contains_key(id) && self.resolve_org(id).can_ping_user
    }

    /// Whether `id` is a top-level agent allowed to edit team org rules via MCP.
    pub(in crate::tower) fn is_top_level(&self, id: &str) -> bool {
        let res = self.resolve_org(id);
        !self.reporting.contains_key(id) && res.can_ping_user && res.reports_to.is_none()
    }

    /// Find a live session on this computer matching `lead` (by defined name, id, full callsign, or short name).
    pub(in crate::tower) fn find_lead_session(&self, lead: &str) -> Option<String> {
        let want = lead.trim();
        if want.is_empty() {
            return None;
        }
        if let Some(id) = self.engine_names.get(&want.to_lowercase())
            && self.find(id).is_some()
        {
            return Some(id.clone());
        }
        self.sessions.iter().find(|s| {
            let team = self.team_name(&s.team).unwrap_or_default();
            let callsign = s.callsign.text();
            let r = airband_core::org::AgentRef {
                id: &s.agent.id,
                defined_as: self.defined_as.get(&s.agent.id).map(String::as_str),
                callsign: &callsign,
                short_name: &s.callsign.number,
                team,
            };
            airband_core::org::matches_agent(want, &r)
        }).map(|s| s.agent.id.clone())
    }

    pub(in crate::tower) fn is_worker(&self, id: &str) -> bool {
        self.named_parent(id).is_some() || self.resolve_org(id).restricted
    }

    pub(in crate::tower) fn may_message(&self, from: &str, to: &str) -> bool {
        if !self.has_team_org(from) && !self.has_team_org(to) {
            return self.may_message_definition(from, self.defined_as.get(to).map(String::as_str), self.named_parent(to));
        }
        let (Some(fs), Some(ts)) = (self.find(from), self.find(to)) else {
            return self.may_message_definition(from, self.defined_as.get(to).map(String::as_str), self.named_parent(to));
        };
        let from_team = self.team_name(&fs.team).unwrap_or_default();
        let to_team = self.team_name(&ts.team).unwrap_or_default();
        let from_callsign = fs.callsign.text();
        let to_callsign = ts.callsign.text();
        let from_ref = airband_core::org::AgentRef {
            id: &fs.agent.id,
            defined_as: self.defined_as.get(from).map(String::as_str),
            callsign: &from_callsign,
            short_name: &fs.callsign.number,
            team: from_team,
        };
        let to_ref = airband_core::org::AgentRef {
            id: &ts.agent.id,
            defined_as: self.defined_as.get(to).map(String::as_str),
            callsign: &to_callsign,
            short_name: &ts.callsign.number,
            team: to_team,
        };
        let from_res = self.resolve_org(from);
        let to_res = self.resolve_org(to);
        airband_core::org::TeamOrg::may_message(&from_ref, &from_res, &to_ref, &to_res)
    }

    /// Check whether a local session `from` may exchange messages with a remote card `card` under synced org rules.
    /// Returns `Some(allowed)` when either side has a `TeamOrg` rule, or `None` to fall back to engine family rules.
    pub(in crate::tower) fn may_message_card(&self, from: &str, card: &airband_core::peer::Card) -> Option<bool> {
        let from_has = self.has_team_org(from);
        let to_has = self.org_for_team(&card.team).is_some();
        if !from_has && !to_has {
            return None;
        }
        let fs = self.find(from)?;
        let from_team = self.team_name(&fs.team).unwrap_or_default();
        let from_callsign = fs.callsign.text();
        let from_ref = airband_core::org::AgentRef {
            id: &fs.agent.id,
            defined_as: self.defined_as.get(from).map(String::as_str),
            callsign: &from_callsign,
            short_name: &fs.callsign.number,
            team: from_team,
        };
        let to_short = airband_core::org::short_callsign(&card.callsign, &card.team);
        let to_ref = airband_core::org::AgentRef {
            id: &card.agent,
            defined_as: card.family.as_ref().and_then(|f| f.name.as_deref()),
            callsign: &card.callsign,
            short_name: to_short,
            team: &card.team,
        };
        let from_res = self.resolve_org(from);
        let to_res = self.resolve_card_org(card);
        Some(airband_core::org::TeamOrg::may_message(&from_ref, &from_res, &to_ref, &to_res))
    }

    /// A receiver asked to start may have a definition but no session id yet.
    pub(in crate::tower) fn may_message_definition(&self, from: &str, to_name: Option<&str>, to_parent: Option<&str>) -> bool {
        let from_parent = self.named_parent(from);
        (from_parent.is_none() && to_parent.is_none())
            || from_parent.is_some_and(|parent| Some(parent) == to_name)
            || to_parent.is_some_and(|parent| self.defined_as.get(from).is_some_and(|name| name == parent))
    }

    pub(in crate::tower) fn session(&mut self, id: &str) -> Option<&mut Session> {
        self.sessions.iter_mut().find(|s| s.agent.id == id)
    }
    pub(in crate::tower) fn find(&self, id: &str) -> Option<&Session> {
        self.sessions.iter().find(|s| s.agent.id == id)
    }
    /// Normally only a previously listed session can disappear from a tool's open list.
    /// Checking for helpers also covers hooks and snapshots saved by earlier towers.
    pub(in crate::tower) fn external_sessions(&self, harness: &str, all: bool) -> Vec<String> {
        let mut ids: Vec<_> = self.sessions.iter().filter(|s| s.agent.harness == harness && (all || s.listed) && s.agent.deliver != Some(Deliver::Held)).map(|s| s.agent.id.clone()).collect();
        if all {
            ids.extend(self.archived.iter().chain(&self.hidden).filter(|a| a.harness == harness).map(|a| a.id.clone()));
            ids.sort_unstable();
            ids.dedup();
        }
        ids
    }

    /// The adapter identified these as parts of another session. Drop their rows together.
    /// Recheck ownership because the tool's database was read with the tower unlocked.
    pub(in crate::tower) fn forget_children(&mut self, harness: &str, ids: &[String]) {
        let mut removed = HashSet::new();
        for id in ids {
            if self.held.iter().any(|k| k.id == *id || k.session.as_ref() == Some(id)) { continue; }
            if self.defined_as.contains_key(id) { continue; }
            if let Some(s) = self.find(id) {
                if s.agent.harness != harness || s.agent.deliver == Some(Deliver::Held) { continue; }
                self.remove(id);
            }
            self.archived.retain(|a| a.id != *id || a.harness != harness);
            self.hidden.retain(|a| a.id != *id || a.harness != harness);
            self.archived_ids.remove(id);
            self.hidden_ids.remove(id);
            removed.insert(id);
        }
        // Once a helper leaves the roster the phone can no longer tell its old
        // reports came from a hidden row. Retain the text but retire the reports
        // with the helper. Explicit messages and files for the user stay visible.
        let mut changed = Vec::new();
        let mut addressed = HashSet::new();
        for e in &mut self.log {
            if e.his {
                addressed.extend(e.to_agents.iter().cloned());
                continue;
            }
            if !e.agent.as_ref().is_some_and(|id| removed.contains(id) && !addressed.contains(id)) || e.notice
                || e.permit.is_some() || e.leave.is_some() || e.exchange().is_some()
                || self.meant.contains(&e.id) || !e.files.is_empty() || !e.pictures.is_empty()
            {
                continue;
            }
            e.retired_helper = true;
            e.kind = Some(Kind::Fyi);
            e.short.get_or_insert_with(|| opening(&e.full));
            changed.push(e.id.clone());
        }
        for id in changed {
            self.set_aloud(&id, Aloud::No);
            self.touch(&id);
        }
    }
    /// An agent that works for another (a worker in memory, `reports_to`): it answers to its lead, so his words
    /// never reach it by a guess, a group tag or a question of who they are for. Only his pick of it does.
    pub(in crate::tower) fn has_lead(&self, s: &Session) -> bool {
        !self.can_ping_user(s.agent.id.as_str())
    }
    /// The agent that said a logged message, if it is still on the radio.
    pub(in crate::tower) fn sender(&self, e: &Entry) -> Option<&Session> {
        e.agent.as_deref().and_then(|id| self.find(id))
    }
    /// What the one who said a logged message is called now, as it is said: its callsign while it is here, and
    /// what the line was written down as coming from after it has gone.
    pub(in crate::tower) fn sender_name(&self, e: &Entry) -> String {
        self.sender(e).map(|s| self.called(s).said).unwrap_or_else(|| e.from.clone())
    }
    /// What an agent here is called now, short: its name of its own alone when that tells it apart from every
    /// agent he can see, here and on his other computers ([`airband_core::routing::short_names`]).
    pub(in crate::tower) fn called(&self, s: &Session) -> airband_core::routing::Called {
        self.names().called(&s.callsign)
    }
    /// What every agent he can see is called, short: worked out again only when their callsigns changed.
    pub(in crate::tower) fn names(&self) -> airband_core::routing::Names {
        let all: Vec<Callsign> = self.sessions.iter().map(|s| s.callsign.clone()).chain(self.elsewhere.callsigns.iter().chain(&self.elsewhere.later).cloned()).collect();
        let mut names = self.names.borrow_mut();
        if !names.of_these(&all) {
            *names = airband_core::routing::Names::new(&all);
        }
        names.clone()
    }
    /// What reaping asks of the computer, to be asked with the state let go: the processes of the agents it does
    /// not run itself, and the folders of his teams.
    pub(in crate::tower) fn to_look_at(&self) -> (Vec<u32>, Vec<String>) {
        let pids = self.sessions.iter().filter(|s| s.agent.deliver != Some(Deliver::Held)).filter_map(|s| s.agent.pid).collect();
        let folders = self.teams.values().filter_map(|t| t.folder.clone()).collect();
        (pids, folders)
    }
    /// The computer restarted since the tower last ran: every agent in his terminals whose process the tower knew
    /// ended with it. Each is taken off the radio and, when he has it so (`resume`, `airband resume on`), kept to
    /// be carried on, held, once the tower is up ([`Inner::ended_by_restart`]); one he put away is let go.
    pub(in crate::tower) fn ended_by_the_restart(&mut self, resume: bool) {
        let ended: Vec<Session> = self.sessions.iter().filter(|s| s.agent.deliver != Some(Deliver::Held) && s.agent.pid.is_some()).cloned().collect();
        for s in &ended {
            log(format!("agent {} ended with the computer", super::super::short_id(&s.agent.id)));
            self.remove(&s.agent.id);
        }
        self.ended_by_restart = ended.into_iter().filter(|s| resume && !s.archived).collect();
    }
    /// Is there anything to let go, by what was `looked` at: asked first, so a look that finds nothing changes
    /// nothing.
    pub(in crate::tower) fn anything_to_reap(&self, looked: &super::Looked) -> bool {
        self.sessions.iter().any(|s| s.agent.deliver != Some(Deliver::Held) && s.agent.pid.is_some_and(|p| looked.ended.contains(&p)))
            || self.permits.values().any(|p| !p.live())
            || self.calls.values().any(|c| !c.seen.is_some_and(|t| t.elapsed() < RADIO_KEPT_FOR))
            || self.missing != looked.missing
            || self.unused_teams(&looked.missing).next().is_some()
    }
    /// Let go of what has gone, by what was `looked` at with the state let go: agents whose process ended, the
    /// requests for leave nobody waits on, radios not heard from in a day, and teams nothing uses. Whether any
    /// was let go.
    pub(in crate::tower) fn reap(&mut self, looked: &super::Looked) -> bool {
        self.missing = looked.missing.clone();
        let dead: Vec<String> = self.sessions.iter().filter(|s| s.agent.deliver != Some(Deliver::Held) && s.agent.pid.is_some_and(|p| looked.ended.contains(&p))).map(|s| s.agent.id.clone()).collect();
        for id in &dead {
            // by its id: its callsign carries its team's name
            log(format!("agent {} is gone", super::super::short_id(id)));
            self.remove(id);
        }
        // a permission request nobody is waiting on any more: its line stops offering an answer
        let closed = self.close_unwaited();
        // a radio not heard from in a day has nothing worth keeping
        self.calls.retain(|_, c| c.seen.is_some_and(|t| t.elapsed() < RADIO_KEPT_FOR));
        let teams = self.drop_unused_teams(&looked.missing);
        !dead.is_empty() || closed || teams
    }
    /// What an agent is doing, now.
    pub(in crate::tower) fn state_of(&self, s: &Session, open: &HashSet<String>) -> AgentState {
        self.roster_state(s, open, now_ms())
    }
    /// How many subagents of its own an agent has at work at `now`, from what every tool reports alike: the ones
    /// it is waiting on in its turn (`Event::Subagent`), and the ones it set going in the background while one
    /// of them was heard from lately (`Event::Helpers`). None while it is not at work itself: ones that are only
    /// there count for nothing.
    pub(in crate::tower) fn subagents_at(&self, s: &Session, state: AgentState, now: u64) -> u32 {
        if state != AgentState::Working {
            return 0;
        }
        let lately = s.helper_at != 0 && now.saturating_sub(s.helper_at) < ACTIVE_FOR_MS;
        let in_turn = if s.waiting { 0 } else { s.subagents };
        in_turn + if lately { s.helpers } else { 0 }
    }
    /// A file can still be waiting for approval while its sender is working on something else.
    fn pending_transfer(&self, agent: &str, open: &HashSet<String>) -> Option<&Entry> {
        if open.is_empty() || !self.permits.values().any(|p| p.asker.is_some() && p.decided.is_none()) {
            return None;
        }
        self.log.iter().rev().find(|e| e.secret_send.is_some() && e.agent.as_deref() == Some(agent) && open.contains(&e.id))
    }
    /// What an agent is doing at `now` (milliseconds since 1970).
    ///
    /// It is at work only while something is happening: a turn the tower runs itself is going, a tool call it
    /// made has no result yet (a long build is work), or it or a helper of its own was heard doing something in
    /// the last [`ACTIVE_FOR_MS`]. A turn its tool never said was over, or helpers that are only there, are not
    /// work by themselves: past that it is idle, and at work again the moment it is heard from.
    ///
    /// One part of this is a rule and not a fact: an agent that stopped to wait for background work of its own
    /// and has not been heard from since counts as stalled after [`STILL_ITS_OWN_WORK_MS`]. No tool says
    /// whether that work is still running.
    pub(in crate::tower) fn state_at(&self, s: &Session, open: &HashSet<String>, now: u64) -> AgentState {
        let lately = |at: u64| at != 0 && now.saturating_sub(at) < ACTIVE_FOR_MS;
        // stopped on a choice of its tool's at the keyboard, which was on his phone: it waits on him there, however
        // its line now reads, until its tool shows it has moved on
        // one the tower runs has no keyboard anyone sees: stopped on a request his phone no longer offers, it is
        // stuck, however much its turn or its open call say it is at work
        if self.stuck_on_a_closed_request(s) {
            return AgentState::Stalled;
        }
        if s.at_keyboard.is_some() || self.pending_transfer(&s.agent.id, open).is_some()
            || (!s.waiting && !open.is_empty() && self.last_said(&s.agent.id).is_some_and(|e| {
                // Account errors belong to the turn that ended. A retry can
                // start before the old notification is dismissed.
                // A question that does not hold up its turn leaves it at work.
                !e.background && e.account.is_none() && e.kind == Some(Kind::NeedsYou) && open.contains(&e.id)
                    && !self.permits.values().any(|p| p.entry == e.id && p.question == Some(airband_core::agent::QuestionBehavior::Nonblocking))
            }))
        {
            return AgentState::Asking;
        }
        if !s.waiting && s.holder_missing && s.agent.deliver == Some(Deliver::Held) {
            return if s.helpers > 0 && lately(s.helper_at) { AgentState::Working } else { AgentState::Stalled };
        }
        if !s.waiting {
            // the tower runs the turn of one it holds, so it knows the turn is going until the turn says it is over
            let held = s.agent.deliver == Some(Deliver::Held);
            return if held || s.calling || lately(s.active_at) || lately(s.helper_at) { AgentState::Working } else { AgentState::Idle };
        }
        // its turn is over, and a helper of its own is at work in the background
        if s.helpers > 0 && lately(s.helper_at) {
            return AgentState::Working;
        }
        // It stopped only to wait for something of its own: it is at work while that is heard from. If nothing
        // has come of it after twenty minutes it is not coming back by itself: it has stalled, and a poke is
        // offered.
        if let Some(e) = self.log.iter().rev().find(|e| e.agent.as_deref() == Some(s.agent.id.as_str())).filter(|e| e.background) {
            let heard = s.active_at.max(s.helper_at);
            return if heard > e.at && lately(heard) {
                AgentState::Working
            } else if now.saturating_sub(e.at) < STILL_ITS_OWN_WORK_MS {
                AgentState::Idle
            } else {
                AgentState::Stalled
            };
        }
        match self.last_said(&s.agent.id) {
            Some(e) if open.contains(&e.id) => AgentState::Asking,
            Some(e) if e.kind == Some(Kind::Stalled) => AgentState::Stalled,
            _ => AgentState::Idle,
        }
    }
    /// The agents [`Inner::not_taking_in`] would say are held now, before what their records say is heard.
    pub(in crate::tower) fn due_to_take_in(&self, now: u64) -> Vec<Agent> {
        self.sessions.iter().filter(|s| s.handed_at != 0 && s.active_at < s.handed_at && now.saturating_sub(s.handed_at) >= TAKES_IN_WITHIN_MS).map(|s| s.agent.clone()).collect()
    }
    /// Whether [`Inner::not_taking_in`] has any session to update at `now`.
    pub(in crate::tower) fn has_not_taking_in(&self, now: u64) -> bool {
        self.sessions.iter().any(|s| s.handed_at != 0 && (s.active_at >= s.handed_at || now.saturating_sub(s.handed_at) >= TAKES_IN_WITHIN_MS))
    }
    /// The agents his words were handed to while they waited between turns that nothing has been heard from in
    /// the [`TAKES_IN_WITHIN_MS`] since: a session between turns starts one on his words at once, so something
    /// on its screen holds it, as a menu of its tool's or a question no hook tells of. Each is waiting again, and
    /// is not looked at again until his words are next handed to it. One heard from is let be.
    pub(in crate::tower) fn not_taking_in(&mut self, now: u64) -> Vec<String> {
        let mut held = Vec::new();
        for s in &mut self.sessions {
            if s.handed_at == 0 {
                continue;
            }
            if s.active_at >= s.handed_at {
                s.handed_at = 0;
            } else if now.saturating_sub(s.handed_at) >= TAKES_IN_WITHIN_MS {
                s.handed_at = 0;
                s.waiting = true;
                held.push(s.agent.id.clone());
            }
        }
        held
    }
    /// Whether an agent the tower runs itself is stopped on a request of its own that closed with no answer from
    /// him: the last thing it said (or the notice that says so), with nothing heard from it since. Its own prompt for it is on no screen
    /// anyone sees, so nothing answers it there; an answer he gave, or one its tool settled itself, is not this.
    pub(in crate::tower) fn stuck_on_a_closed_request(&self, s: &Session) -> bool {
        if s.agent.deliver != Some(Deliver::Held) {
            return false;
        }
        let Some(e) = self.last_said(&s.agent.id) else { return false };
        // what it asked, closed unanswered; or the line that told him it is stuck on it
        let unanswered = e.kind == Some(Kind::Stalled) && e.notice || e.leave.as_ref().and_then(|r| r.ended).is_some_and(|how| matches!(how, airband_core::radio::RequestEnded::AtKeyboard | airband_core::radio::RequestEnded::Gone | airband_core::radio::RequestEnded::TowerRestarted));
        // heard from since, a minute or more after: it went on
        let went_on = s.active_at > e.at.saturating_add(60_000);
        unanswered && !went_on
    }
    /// A number that changes when anything a radio shows about the agents does: who is there, what each is
    /// called, its state, what it is doing.
    /// `carried`: the coding tools a launcher here carries on ([`crate::tower::held::carried_on`]).
    #[cfg(test)]
    pub(in crate::tower) fn roster_rev(&self, holding: &crate::tower::held::Holding) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        serde_json::to_string(&self.roster_entries(holding)).unwrap_or_default().hash(&mut h);
        // never 0: that is what a radio sends before it has seen one
        h.finish() | 1
    }
    /// The roster for a radio's feed, and whether it is as the state is now. Making it looks at every agent
    /// with the state held, and every radio asks at every change: with hundreds of agents on a loaded computer
    /// that kept the state from everything else, his words among it. It is made once for all the radios that
    /// ask at one change (`changed`, the count of changes), and made again no sooner than ten times as long as
    /// it last took: on a computer that makes it in no time that is every change, as before. One that is not as
    /// the state is now is looked at again by its radio when that time is up (`again`).
    pub(in crate::tower) fn roster_seen(&self, holding: &crate::tower::held::Holding, changed: u64) -> (Arc<RosterSeen>, bool) {
        let now = std::time::Instant::now();
        if let Some(seen) = self.roster_seen.borrow().as_ref() {
            let as_now = seen.changed == changed && now.duration_since(seen.made) < RosterSeen::OLDEST;
            if as_now || now < seen.again { return (seen.clone(), as_now) }
        }
        use std::hash::{Hash, Hasher};
        let entries = self.roster_entries(holding);
        let mut h = std::collections::hash_map::DefaultHasher::new();
        serde_json::to_string(&entries).unwrap_or_default().hash(&mut h);
        let made = std::time::Instant::now();
        let again = made + (made.duration_since(now) * 10).min(RosterSeen::LONGEST);
        let seen = Arc::new(RosterSeen { entries, rev: h.finish() | 1, changed, made, again });
        *self.roster_seen.borrow_mut() = Some(seen.clone());
        (seen, true)
    }
    /// An open turn is still busy for delivery and permissions. Warn on the
    /// roster without making a quiet build eligible for a group poke.
    pub(in crate::tower) fn quiet_turn(&self, s: &Session, open: &HashSet<String>, now: u64) -> bool {
        let heard = s.active_at.max(s.helper_at);
        !s.waiting && s.agent.deliver == Some(Deliver::Held)
            && heard != 0 && now.saturating_sub(heard) >= 60 * 60 * 1000
            && !self.restarting.contains(&s.agent.id)
            && self.state_at(s, open, now) == AgentState::Working
            && (open.is_empty() || !self.log.iter().rev().any(|e| e.agent.as_deref() == Some(&s.agent.id) && open.contains(&e.id)))
    }
    fn roster_state(&self, s: &Session, open: &HashSet<String>, now: u64) -> AgentState {
        if !s.calling && self.quiet_turn(s, open, now) { AgentState::Stalled } else { self.state_at(s, open, now) }
    }
    /// Single-pass index over `self.log` and `self.permits` so bulk roster/asking/stalled queries are
    /// O(sessions + log) instead of O(sessions * log).
    fn agent_log_index<'a>(&'a self, open: &HashSet<String>) -> AgentLogIndex<'a> {
        let mut last_said: HashMap<&'a str, &'a Entry> = HashMap::new();
        let mut last_any: HashMap<&'a str, &'a Entry> = HashMap::new();
        let mut pending_transfer: HashMap<&'a str, &'a Entry> = HashMap::new();
        let mut has_open: HashSet<&'a str> = HashSet::new();
        let check_transfer = !open.is_empty() && self.permits.values().any(|p| p.asker.is_some() && p.decided.is_none());
        let nonblocking: HashSet<&'a str> = self.permits.values().filter(|p| p.question == Some(airband_core::agent::QuestionBehavior::Nonblocking)).map(|p| p.entry.as_str()).collect();
        for e in self.log.iter().rev() {
            let Some(agent) = e.agent.as_deref() else { continue };
            last_any.entry(agent).or_insert(e);
            if e.secret_send.is_none() && e.kind != Some(Kind::Fyi) {
                last_said.entry(agent).or_insert(e);
            }
            if check_transfer && e.secret_send.is_some() && open.contains(&e.id) {
                pending_transfer.entry(agent).or_insert(e);
            }
            if !open.is_empty() && open.contains(&e.id) {
                has_open.insert(agent);
            }
        }
        AgentLogIndex { last_said, last_any, pending_transfer, has_open, nonblocking }
    }
    fn stuck_on_a_closed_request_with(&self, s: &Session, idx: &AgentLogIndex<'_>) -> bool {
        if s.agent.deliver != Some(Deliver::Held) {
            return false;
        }
        let Some(e) = idx.last_said.get(s.agent.id.as_str()).copied() else { return false };
        let unanswered = e.kind == Some(Kind::Stalled) && e.notice || e.leave.as_ref().and_then(|r| r.ended).is_some_and(|how| matches!(how, airband_core::radio::RequestEnded::AtKeyboard | airband_core::radio::RequestEnded::Gone | airband_core::radio::RequestEnded::TowerRestarted));
        let went_on = s.active_at > e.at.saturating_add(60_000);
        unanswered && !went_on
    }
    fn state_at_with(&self, s: &Session, open: &HashSet<String>, now: u64, idx: &AgentLogIndex<'_>) -> AgentState {
        let lately = |at: u64| at != 0 && now.saturating_sub(at) < ACTIVE_FOR_MS;
        if self.stuck_on_a_closed_request_with(s, idx) {
            return AgentState::Stalled;
        }
        let last_said = idx.last_said.get(s.agent.id.as_str()).copied();
        if s.at_keyboard.is_some() || idx.pending_transfer.contains_key(s.agent.id.as_str())
            || (!s.waiting && !open.is_empty() && last_said.is_some_and(|e| {
                !e.background && e.account.is_none() && e.kind == Some(Kind::NeedsYou) && open.contains(&e.id)
                    && !idx.nonblocking.contains(e.id.as_str())
            }))
        {
            return AgentState::Asking;
        }
        if !s.waiting && s.holder_missing && s.agent.deliver == Some(Deliver::Held) {
            return if s.helpers > 0 && lately(s.helper_at) { AgentState::Working } else { AgentState::Stalled };
        }
        if !s.waiting {
            let held = s.agent.deliver == Some(Deliver::Held);
            return if held || s.calling || lately(s.active_at) || lately(s.helper_at) { AgentState::Working } else { AgentState::Idle };
        }
        if s.helpers > 0 && lately(s.helper_at) {
            return AgentState::Working;
        }
        if let Some(e) = idx.last_any.get(s.agent.id.as_str()).copied().filter(|e| e.background) {
            let heard = s.active_at.max(s.helper_at);
            return if heard > e.at && lately(heard) {
                AgentState::Working
            } else if now.saturating_sub(e.at) < STILL_ITS_OWN_WORK_MS {
                AgentState::Idle
            } else {
                AgentState::Stalled
            };
        }
        match last_said {
            Some(e) if open.contains(&e.id) => AgentState::Asking,
            Some(e) if e.kind == Some(Kind::Stalled) => AgentState::Stalled,
            _ => AgentState::Idle,
        }
    }
    fn quiet_turn_with(&self, s: &Session, open: &HashSet<String>, now: u64, idx: &AgentLogIndex<'_>) -> bool {
        let heard = s.active_at.max(s.helper_at);
        !s.waiting && s.agent.deliver == Some(Deliver::Held)
            && heard != 0 && now.saturating_sub(heard) >= 60 * 60 * 1000
            && !self.restarting.contains(&s.agent.id)
            && self.state_at_with(s, open, now, idx) == AgentState::Working
            && (open.is_empty() || !idx.has_open.contains(s.agent.id.as_str()))
    }
    fn roster_state_with(&self, s: &Session, open: &HashSet<String>, now: u64, idx: &AgentLogIndex<'_>) -> AgentState {
        if !s.calling && self.quiet_turn_with(s, open, now, idx) { AgentState::Stalled } else { self.state_at_with(s, open, now, idx) }
    }
    /// The agents that have stopped without finishing or asking: the ones a poke is for.
    /// Excludes archived, hidden, and delegated worker agents that report to another agent.
    pub(in crate::tower) fn stalled(&self) -> Vec<Session> {
        let open = self.open_ids();
        let idx = self.agent_log_index(&open);
        let now = now_ms();
        self.sessions
            .iter()
            .filter(|s| {
                !s.archived
                    && !self.is_hidden(Some(&s.agent.id))
                    && !s.interrupting
                    && !s.holder_missing
                    && self.can_ping_user(&s.agent.id)
                    && self.effective_parent(&s.agent.id).is_none()
                    && self.state_at_with(s, &open, now, &idx) == AgentState::Stalled
            })
            .cloned()
            .collect()
    }
    /// The agents waiting on him, as the roster says it (`AgentState::Asking`), each by its id with the line it
    /// asks in: what his phone's icon badge counts. One he put away or delegated to a lead is left out, as the phone leaves it out.
    pub(in crate::tower) fn asking(&self) -> BTreeMap<String, String> {
        let open = self.open_ids();
        let idx = self.agent_log_index(&open);
        let now = now_ms();
        self.sessions
            .iter()
            .filter(|s| {
                !s.archived
                    && !self.is_hidden(Some(&s.agent.id))
                    && self.can_ping_user(&s.agent.id)
                    && self.effective_parent(&s.agent.id).is_none()
                    && self.roster_state_with(s, &open, now, &idx) == AgentState::Asking
            })
            .filter_map(|s| idx.pending_transfer.get(s.agent.id.as_str()).or_else(|| idx.last_said.get(s.agent.id.as_str())).copied().map(|e| (s.agent.id.clone(), e.id.clone())))
            .collect()
    }
    /// Every agent on the radio. `carried`: the coding tools a launcher here carries on, which says whether
    /// one with no way in can be taken over.
    pub(in crate::tower) fn roster_entries(&self, holding: &crate::tower::held::Holding) -> Vec<RosterEntry> {
        let open = self.open_ids();
        let idx = self.agent_log_index(&open);
        let reach = |s: &Session| match s.agent.deliver {
            Some(_) => Reach::Reaches,
            None if crate::tower::remote::candidate(self, s) => Reach::Reaches,
            None => Reach::NoWayIn { take_over: crate::tower::held::can_take_over(self, s, &holding.carried) },
        };
        // Older radios send a queued End as soon as held becomes true. Publish it once End can run.
        let handing_off = |s: &Session| crate::tower::held::being_taken_over(self, &s.agent.id);
        let now = now_ms();
        self.sessions.iter().map(|s| (s, self.roster_state_with(s, &open, now, &idx))).map(|(s, state)| RosterEntry { reach: reach(s), id: s.agent.id.as_str().into(), callsign: s.callsign.clone(), team: s.team.clone(), harness: s.agent.harness.clone(), waiting: s.waiting, state, subagents: self.subagents_at(s, state, now), doing: s.doing.clone().filter(|_| state == AgentState::Working), held: s.agent.deliver == Some(Deliver::Held) && !handing_off(s), terminal: matches!(s.agent.deliver, Some(Deliver::Keys { .. } | Deliver::Socket { .. })), ends: !handing_off(s) && match &s.agent.deliver { Some(Deliver::Held) => true, Some(Deliver::Harness { name, .. }) => crate::adapters::puts_away(name), _ => false }, model: s.model.clone(), effort: s.effort.clone(), commands: s.tool_commands_rev.now(), tasks: s.tasks.clone(), stops: Some(crate::tower::held::stops(self, s, holding).is_ok()), taking_over: self.taking_over.get(&s.agent.id).cloned(), gives_back: Some(crate::tower::held::gives_back(self, holding, s)), settings: s.settings_rev.now(), archived: s.archived, hidden: self.is_hidden(Some(&s.agent.id)), renames: Some(true), takes_over: Some(s.agent.deliver.is_some() && crate::tower::held::can_take_over(self, s, &holding.carried)), team_key: self.key_of(&s.team).cloned(), folder_key: s.agent.cwd.as_deref().and_then(|c| self.disk.project_key(c)), team_colour: self.colour_of(&s.team), active_at: Some(s.active_at.max(s.helper_at) / 60_000 * 60_000).filter(|at| *at > 0), numbered_at: s.callsign.numbered().then_some(s.numbered_at).flatten(), reports_to: self.effective_parent(s.agent.id.as_str()), defined_as: self.defined_as.get(s.agent.id.as_str()).cloned(), defined_id: self.defined_id.get(s.agent.id.as_str()).cloned(), builder_for: (!s.archived).then(|| self.builder_for.get(s.agent.id.as_str()).cloned()).flatten(), unstarted: s.unstarted, was_working: s.unstarted && s.cut_short })
            // and the ones he put away that have ended since: listed for him to find, and nothing more
            .chain(self.archived.iter().filter(|a| self.find(&a.id).is_none()).map(|a| RosterEntry { reach: Reach::NoWayIn { take_over: false }, id: a.id.as_str().into(), callsign: a.callsign.clone(), team: a.team.clone(), harness: a.harness.clone(), waiting: false, state: AgentState::Idle, subagents: 0, doing: None, held: false, terminal: false, ends: false, model: a.model.clone(), effort: None, commands: 0, tasks: Vec::new(), stops: Some(false), taking_over: None, gives_back: Some(false), settings: 0, archived: true, hidden: false, renames: Some(false), takes_over: None, team_key: self.key_of(&a.team).cloned(), folder_key: None, team_colour: self.colour_of(&a.team), active_at: None, numbered_at: None, reports_to: self.named_parent(&a.id).map(str::to_owned), defined_as: self.defined_as.get(&a.id).cloned(), defined_id: self.defined_id.get(&a.id).cloned(), builder_for: None, unstarted: false, was_working: false }))
            // and the ones he hid that have ended since: listed so he can follow them again
            .chain(self.hidden.iter().filter(|a| self.find(&a.id).is_none() && !self.is_archived(Some(&a.id))).map(|a| RosterEntry { reach: Reach::NoWayIn { take_over: false }, id: a.id.as_str().into(), callsign: a.callsign.clone(), team: a.team.clone(), harness: a.harness.clone(), waiting: false, state: AgentState::Idle, subagents: 0, doing: None, held: false, terminal: false, ends: false, model: a.model.clone(), effort: None, commands: 0, tasks: Vec::new(), stops: Some(false), taking_over: None, gives_back: Some(false), settings: 0, archived: false, hidden: true, renames: Some(false), takes_over: None, team_key: self.key_of(&a.team).cloned(), folder_key: None, team_colour: self.colour_of(&a.team), active_at: None, numbered_at: None, reports_to: self.named_parent(&a.id).map(str::to_owned), defined_as: self.defined_as.get(&a.id).cloned(), defined_id: self.defined_id.get(&a.id).cloned(), builder_for: None, unstarted: false, was_working: false }))
            .collect()
    }
    fn charter_key(id: &str) -> String {
        format!("charter:{id}")
    }
    fn remember_put_away(map: &mut BTreeMap<String, u64>, key: String) {
        let at = map.values().map(|t| t + 1).max().unwrap_or(0).max(now_ms());
        map.insert(key, at);
        while map.len() > super::sessions::PUT_AWAY_KEEP {
            let Some(oldest) = map.iter().min_by_key(|(_, at)| **at).map(|(k, _)| k.clone()) else { break };
            map.remove(&oldest);
        }
    }
    fn defined_id_of(&self, id: &str) -> Option<String> {
        self.defined_id
            .get(id)
            .cloned()
            .or_else(|| self.hidden.iter().find(|a| a.id == id).and_then(|a| a.defined_id.clone()))
            .or_else(|| self.archived.iter().find(|a| a.id == id).and_then(|a| a.defined_id.clone()))
    }
    /// Put an agent away (`archived`), or bring it back. One that is on the radio is marked; it is also kept
    /// as it is now, so it is still listed for him once it has ended. False when there is no such agent.
    pub(in crate::tower) fn archive(&mut self, id: &str, archived: bool) -> bool {
        let defined_id = self.defined_id_of(id);
        self.put_in_archive(id, archived, defined_id)
    }
    /// Another session took over from this one: only this session is put away. The named agent it ran goes on in
    /// the new one, so nothing is remembered against the agent, and the new session is not archived with it.
    pub(in crate::tower) fn archive_replaced(&mut self, id: &str) -> bool {
        self.put_in_archive(id, true, None)
    }
    /// `defined_id`: the named agent that is put away, or brought back, with the session.
    fn put_in_archive(&mut self, id: &str, archived: bool, defined_id: Option<String>) -> bool {
        let snapshot = self.find(id).map(|s| super::sessions::Archived { id: id.to_string(), callsign: s.callsign.clone(), team: s.team.clone(), harness: s.agent.harness.clone(), model: s.model.clone(), defined_id: defined_id.clone(), gone_at: None });
        let snapshot = snapshot.or_else(|| self.hidden.iter().find(|a| archived && a.id == id).cloned().map(|a| super::sessions::Archived { defined_id: defined_id.clone(), ..a }));
        let known = snapshot.is_some() || self.archived.iter().any(|a| a.id == id);
        let same = |a: &super::sessions::Archived| a.id == id || defined_id.as_deref().is_some_and(|d| a.defined_id.as_deref() == Some(d));
        if archived {
            self.hidden.retain(|a| !same(a));
            self.hidden_ids.remove(id);
            if let Some(d) = &defined_id {
                self.hidden_ids.remove(&Self::charter_key(d));
            }
            Self::remember_put_away(&mut self.archived_ids, id.to_string());
            if let Some(d) = &defined_id {
                Self::remember_put_away(&mut self.archived_ids, Self::charter_key(d));
            }
        } else {
            self.archived_ids.remove(id);
            if let Some(d) = &defined_id {
                self.archived_ids.remove(&Self::charter_key(d));
            }
        }
        self.archived.retain(|a| !same(a));
        if let Some(s) = self.session(id) {
            s.archived = archived;
        }
        // its number was free while it was put away: one brought back that finds it taken takes the next free one
        if let Some(s) = self.find(id).filter(|s| !archived && s.callsign.numbered() && !self.number_free(&s.callsign, id)) {
            let free = self.next_free(&s.callsign.project.clone(), Some(id), &[]);
            self.rename(id, free);
        }
        if archived && let Some(snapshot) = snapshot {
            self.archived.push(snapshot);
        }
        known
    }
    /// Stop following an agent (`hidden`), or follow it again. It is kept as it is now, so it is still listed for
    /// him once it has ended; nothing about it is ended or changed. False when there is no such agent.
    pub(in crate::tower) fn hide(&mut self, id: &str, hidden: bool) -> bool {
        let defined_id = self.defined_id_of(id);
        let snapshot = self.find(id).map(|s| super::sessions::Archived { id: id.to_string(), callsign: s.callsign.clone(), team: s.team.clone(), harness: s.agent.harness.clone(), model: s.model.clone(), defined_id: defined_id.clone(), gone_at: None });
        let known = snapshot.is_some() || self.hidden.iter().any(|a| a.id == id);
        let same = |a: &super::sessions::Archived| a.id == id || defined_id.as_deref().is_some_and(|d| a.defined_id.as_deref() == Some(d));
        self.hidden.retain(|a| !same(a));
        if hidden {
            Self::remember_put_away(&mut self.hidden_ids, id.to_string());
            if let Some(d) = &defined_id {
                Self::remember_put_away(&mut self.hidden_ids, Self::charter_key(d));
            }
            if let Some(snapshot) = snapshot {
                self.hidden.push(snapshot);
            }
        } else {
            self.hidden_ids.remove(id);
            if let Some(d) = &defined_id {
                self.hidden_ids.remove(&Self::charter_key(d));
            }
        }
        known
    }
    /// Re-apply hidden or archived status to a session that just checked in or bound to a named charter, using
    /// both its session id and its immutable charter id.
    pub(in crate::tower) fn restore_put_away(&mut self, id: &str) {
        let did = self.defined_id.get(id).cloned();
        let ckey = did.as_deref().map(Self::charter_key);
        let was_hidden = self.hidden.iter().any(|a| a.id == id || did.as_deref().is_some_and(|d| a.defined_id.as_deref() == Some(d)))
            || self.hidden_ids.contains_key(id)
            || ckey.as_deref().is_some_and(|k| self.hidden_ids.contains_key(k));
        if was_hidden {
            self.hide(id, true);
            return;
        }
        // the agent itself was put away, or only this session of it, which another took over from
        let agent_archived = did.as_deref().is_some_and(|d| self.archived.iter().any(|a| a.defined_id.as_deref() == Some(d)))
            || ckey.as_deref().is_some_and(|k| self.archived_ids.contains_key(k));
        if agent_archived {
            self.archive(id, true);
        } else if self.archived.iter().any(|a| a.id == id) || self.archived_ids.contains_key(id) {
            self.archive_replaced(id);
        }
    }
    /// Clear remembered hidden/archived status for a named charter when the user explicitly starts it.
    pub(in crate::tower) fn unhide_charter(&mut self, charter_id: &str) {
        let ckey = Self::charter_key(charter_id);
        self.hidden_ids.remove(&ckey);
        self.archived_ids.remove(&ckey);
        let matching: Vec<String> = self
            .hidden
            .iter()
            .chain(self.archived.iter())
            .filter(|a| a.defined_id.as_deref() == Some(charter_id))
            .map(|a| a.id.clone())
            .collect();
        for sid in &matching {
            self.hidden_ids.remove(sid);
            self.archived_ids.remove(sid);
            if let Some(s) = self.session(sid) {
                s.archived = false;
            }
        }
        self.hidden.retain(|a| a.defined_id.as_deref() != Some(charter_id));
        self.archived.retain(|a| a.defined_id.as_deref() != Some(charter_id));
    }
    /// Forget agents he put away or hid, for good: each leaves both lists, and one still on the radio leaves it
    /// too (it comes back only if its tool is heard from again). The ones the tower runs among them are given
    /// back, to be ended. How many were known.
    pub(in crate::tower) fn remove_put_away(&mut self, ids: &[String]) -> (usize, Vec<String>) {
        let mut known = 0;
        let mut held = Vec::new();
        for id in ids {
            let listed = self.archived.iter().chain(self.hidden.iter()).any(|a| a.id == *id) || self.find(id).is_some_and(|s| s.archived);
            if !listed {
                continue;
            }
            known += 1;
            let defined_id = self.defined_id_of(id);
            let same = |a: &super::sessions::Archived| a.id == *id || defined_id.as_deref().is_some_and(|d| a.defined_id.as_deref() == Some(d));
            self.archived.retain(|a| !same(a));
            self.hidden.retain(|a| !same(a));
            self.archived_ids.remove(id);
            self.hidden_ids.remove(id);
            if let Some(d) = &defined_id {
                let ckey = Self::charter_key(d);
                self.archived_ids.remove(&ckey);
                self.hidden_ids.remove(&ckey);
            }
            if let Some(s) = self.find(id) {
                if s.agent.deliver == Some(Deliver::Held) {
                    held.push(id.clone());
                } else {
                    self.remove(id);
                }
            }
        }
        (known, held)
    }
    /// Whether [`Inner::let_go_of_gone`] would change anything at `now`.
    pub(in crate::tower) fn anything_to_let_go(&self, now: u64) -> bool {
        use super::sessions::GONE_FOR;
        self.archived.iter().chain(self.hidden.iter()).any(|a| {
            let gone = self.find(&a.id).is_none() && !self.held.iter().any(|k| k.id == a.id);
            match (gone, a.gone_at) {
                (true, None) | (false, Some(_)) => true,
                (true, Some(at)) => now.saturating_sub(at) >= GONE_FOR,
                (false, None) => false,
            }
        })
    }
    /// The ones he put away or hid that have ended and cannot be brought back are let go [`GONE_FOR`] after
    /// that was first seen. Their ids stay remembered so a returning session stays hidden or archived.
    pub(in crate::tower) fn let_go_of_gone(&mut self, now: u64) -> bool {
        use super::sessions::GONE_FOR;
        let gone: std::collections::HashSet<String> = self.archived.iter().chain(self.hidden.iter()).map(|a| a.id.clone()).filter(|id| self.find(id).is_none() && !self.held.iter().any(|k| k.id == *id)).collect();
        let mut changed = false;
        let mut expired_archived = Vec::new();
        let mut expired_hidden = Vec::new();
        for (list, expired) in [(&mut self.archived, &mut expired_archived), (&mut self.hidden, &mut expired_hidden)] {
            let before = list.len();
            for a in list.iter_mut() {
                let at = if gone.contains(&a.id) { Some(a.gone_at.unwrap_or(now)) } else { None };
                changed |= at != a.gone_at;
                a.gone_at = at;
            }
            list.retain(|a| {
                let keep = a.gone_at.is_none_or(|at| now.saturating_sub(at) < GONE_FOR);
                if !keep {
                    expired.push((a.id.clone(), a.defined_id.clone()));
                }
                keep
            });
            changed |= list.len() != before;
        }
        for (id, did) in expired_archived {
            Self::remember_put_away(&mut self.archived_ids, id);
            if let Some(d) = did {
                Self::remember_put_away(&mut self.archived_ids, Self::charter_key(&d));
            }
        }
        for (id, did) in expired_hidden {
            Self::remember_put_away(&mut self.hidden_ids, id);
            if let Some(d) = did {
                Self::remember_put_away(&mut self.hidden_ids, Self::charter_key(&d));
            }
        }
        changed
    }
    /// Whether a line is from an agent he hid.
    pub(in crate::tower) fn is_hidden(&self, agent: Option<&str>) -> bool {
        agent.is_some_and(|a| self.hidden.iter().any(|x| x.id == a || self.defined_id.get(a).is_some_and(|d| x.defined_id.as_deref() == Some(d.as_str()))))
    }
    /// Whether a line is from an agent he put away.
    pub(in crate::tower) fn is_archived(&self, agent: Option<&str>) -> bool {
        agent.is_some_and(|a| self.archived.iter().any(|x| x.id == a || self.defined_id.get(a).is_some_and(|d| x.defined_id.as_deref() == Some(d.as_str()))))
    }
    pub(in crate::tower) fn roster(&self) -> String {
        if self.sessions.is_empty() {
            return Say::NobodyRunning.said();
        }
        let open = self.open_ids();
        let names = |which: &dyn Fn(&Session) -> bool| self.sessions.iter().filter(|s| which(s)).map(|s| self.called(s).said).collect::<Vec<_>>().join(", ");
        let (waiting, working) = (names(&|s| s.waiting), names(&|s| self.state_of(s, &open) == AgentState::Working));
        [(!waiting.is_empty()).then(|| format!("Waiting on you: {waiting}.")), (!working.is_empty()).then(|| format!("Working: {working}."))].into_iter().flatten().collect::<Vec<_>>().join(" ")
    }
}

/// The roster as it was made for a radio's feed: its entries, the number a radio tells one roster from another
/// by ([`Inner::roster_rev`]), and when it may be made again.
pub(in crate::tower) struct RosterSeen {
    pub(in crate::tower) entries: Vec<RosterEntry>,
    pub(in crate::tower) rev: u64,
    changed: u64,
    made: std::time::Instant,
    pub(in crate::tower) again: std::time::Instant,
}

impl RosterSeen {
    /// What only time changes in a roster (a turn gone quiet) is seen within this, with nothing else changed.
    const OLDEST: std::time::Duration = std::time::Duration::from_secs(20);
    /// The longest a radio is shown a roster that is not as the state is now.
    const LONGEST: std::time::Duration = std::time::Duration::from_secs(2);
}
