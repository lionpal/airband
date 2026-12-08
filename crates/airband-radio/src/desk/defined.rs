//! His Agents page: the agents defined in memory, the same on every computer, as one tree. Each is asked of every
//! computer he can reach that has agent teams (0.9.38 on); what they say is joined by name, so a lead on one and
//! a worker on another still nest. An agent's parent is the one it reports to.
use super::*;
use airband_core::engine::{AgentListed, AgentState as Engine};

/// Where an agent defined in memory stands.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum DefinedState {
    /// Its file does not read.
    Broken,
    /// This version waits on his Allow.
    Asking,
    /// He refused this version.
    Refused,
    Paused,
    /// Allowed: a computer holds it and its triggers run there.
    Running,
}

/// One agent defined in memory, as a row of the tree.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct DefinedAgent {
    pub name: String,
    /// How deep in the tree: 0 for one that reports to nobody.
    pub depth: u32,
    /// The one it reports to, by name.
    pub reports_to: Option<String>,
    /// How many report to it straight.
    pub workers: u32,
    pub manages: bool,
    pub state: DefinedState,
    /// Why, when its file does not read or it is refused.
    pub why: Option<String>,
    /// What it is for, short.
    pub purpose: Option<String>,
    /// The computer that holds it, by its name, when known.
    pub computer: Option<String>,
    /// Its chat: the agent on the radio its runs go to, when it has one.
    pub agent: Option<String>,
    /// The open line in his chat asking him to allow it: Allow and Deny answer that.
    pub card: Option<String>,
}

/// The Agents page.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct DefinedAgents {
    /// Agent teams run on at least one computer he reached.
    pub on: bool,
    /// Some computer he reached knows about agents defined in memory: one that does not is older than 0.9.38.
    pub known: bool,
    /// The tree, parents first, each worker under its lead.
    pub agents: Vec<DefinedAgent>,
}

/// One agent's file and notes.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct DefinedFile {
    pub name: String,
    pub path: String,
    pub file: String,
    pub notes: Vec<DefinedNote>,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct DefinedNote {
    pub path: String,
    /// When it was last written, in seconds since 1970.
    pub at: u64,
    pub size: u64,
}

/// What each computer said, joined: by name, the one that holds it (or asks about it) counting first.
pub(crate) fn joined(said: Vec<(String, AgentListed)>) -> Vec<DefinedAgent> {
    let mut by: Vec<DefinedAgent> = Vec::new();
    // the computer that holds it, or that put the card to him, says the most about it
    let rank = |a: &AgentListed| match (a.card.is_some(), a.state) {
        (true, _) => 3,
        (_, Engine::Here) => 2,
        (_, Engine::Elsewhere) => 0,
        _ => 1,
    };
    let mut said = said;
    said.sort_by_key(|(_, a)| std::cmp::Reverse(rank(a)));
    for (computer, a) in said {
        if let Some(had) = by.iter_mut().find(|d| d.name == a.name) {
            // a card on any computer is his to answer, wherever else it is known
            if had.card.is_none() {
                had.card = a.card;
            }
            continue;
        }
        let state = match a.state {
            Engine::Broken => DefinedState::Broken,
            Engine::Asking => DefinedState::Asking,
            Engine::Refused => DefinedState::Refused,
            Engine::Paused => DefinedState::Paused,
            Engine::Here | Engine::Elsewhere => DefinedState::Running,
        };
        let holder = match a.state {
            Engine::Here => Some(computer),
            _ => a.holder.filter(|h| !h.trim().is_empty()),
        };
        let agent = if a.state == Engine::Here { a.agent } else { None };
        by.push(DefinedAgent { name: a.name, depth: 0, reports_to: a.reports_to.filter(|r| !r.trim().is_empty()), workers: 0, manages: a.manages, state, why: a.why, purpose: a.purpose, computer: holder, agent, card: a.card });
    }
    tree(by)
}

/// Parents first, each one's workers under it in name order; one that reports to an agent not listed, or to
/// one of its own workers, is at the top.
fn tree(mut all: Vec<DefinedAgent>) -> Vec<DefinedAgent> {
    all.sort_by_key(|a| a.name.to_lowercase());
    let names: std::collections::HashSet<String> = all.iter().map(|a| a.name.clone()).collect();
    for a in all.iter_mut() {
        if a.reports_to.as_ref().is_some_and(|r| !names.contains(r) || *r == a.name) {
            a.reports_to = None;
        }
    }
    let mut out: Vec<DefinedAgent> = Vec::new();
    let mut placed: std::collections::HashSet<String> = std::collections::HashSet::new();
    fn place(name: &str, depth: u32, all: &[DefinedAgent], out: &mut Vec<DefinedAgent>, placed: &mut std::collections::HashSet<String>) {
        if !placed.insert(name.to_string()) {
            return;
        }
        let Some(a) = all.iter().find(|a| a.name == name) else { return };
        let under: Vec<String> = all.iter().filter(|w| w.reports_to.as_deref() == Some(name)).map(|w| w.name.clone()).collect();
        out.push(DefinedAgent { depth, workers: under.len() as u32, ..a.clone() });
        for w in under {
            place(&w, depth + 1, all, out, placed);
        }
    }
    for a in all.iter().filter(|a| a.reports_to.is_none()) {
        place(&a.name, 0, &all, &mut out, &mut placed);
    }
    // a ring of agents reporting to each other, with none at its top: each is put at the top
    for a in &all {
        if !placed.contains(&a.name) {
            let name = a.name.clone();
            let ring = all.iter().map(|x| if x.name == name { DefinedAgent { reports_to: None, ..x.clone() } } else { x.clone() }).collect::<Vec<_>>();
            place(&name, 0, &ring, &mut out, &mut placed);
        }
    }
    out
}

#[uniffi::export]
impl Desk {
    /// The agents defined in memory, from every computer he can reach, as one tree. Blocks: call it off the main
    /// thread. A computer that does not know them (older than 0.9.38) or cannot be reached adds nothing.
    pub fn defined_agents(&self) -> DefinedAgents {
        let radios: Vec<(String, Arc<Radio>)> = {
            let state = self.shared.state.lock().unwrap();
            state.computers.iter().filter(|c| c.online).map(|c| (state.computer_name(&c.id()), c.radio.clone())).collect()
        };
        let answers: Vec<(String, Result<airband_core::engine::EngineListed, RadioError>)> = std::thread::scope(|s| {
            let asked: Vec<_> = radios.iter().map(|(name, radio)| (name.clone(), s.spawn(|| radio.engine_agents()))).collect();
            asked.into_iter().map(|(name, h)| (name, h.join().unwrap_or_else(|_| Err(RadioError::gone("computer"))))).collect()
        });
        let mut on = false;
        let mut known = false;
        let mut said = Vec::new();
        for (computer, got) in answers {
            let Ok(listed) = got else { continue };
            known = true;
            on |= listed.on;
            said.extend(listed.agents.into_iter().map(|a| (computer.clone(), a)));
        }
        let agents = joined(said);
        {
            // each lead's session, for the agents list: kept while a computer that holds it is out of reach
            let mut state = self.shared.state.lock().unwrap();
            for a in &agents {
                if let Some(id) = &a.agent {
                    state.leads.insert(a.name.to_lowercase(), id.clone());
                }
            }
        }
        self.shared.host.changed();
        DefinedAgents { on, known, agents }
    }

    /// One agent's file, whole, and its notes, from the first computer that has it. Blocks.
    pub fn defined_file(&self, name: String) -> Result<DefinedFile, RadioError> {
        let mut last = RadioError::gone("agent");
        for radio in self.online_radios() {
            match radio.engine_agent_file(name.clone()) {
                Ok(f) => return Ok(DefinedFile { name: f.name, path: f.path, file: f.file, notes: f.notes.into_iter().map(|n| DefinedNote { path: n.path, at: n.at, size: n.size }).collect() }),
                Err(e) => last = e,
            }
        }
        Err(last)
    }

    /// Pause an agent defined in memory, or let it run again. Told to one computer that takes it; his others take
    /// the change as they take any change to memory. Blocks.
    pub fn pause_defined(&self, name: String, paused: bool) -> Result<(), RadioError> {
        let mut last = RadioError::gone("agent");
        for radio in self.online_radios() {
            match radio.pause_engine_agent(name.clone(), paused) {
                Ok(()) => return Ok(()),
                Err(e) => last = e,
            }
        }
        Err(last)
    }
}

impl Desk {
    fn online_radios(&self) -> Vec<Arc<Radio>> {
        self.shared.state.lock().unwrap().computers.iter().filter(|c| c.online).map(|c| c.radio.clone()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn listed(name: &str, state: Engine, reports_to: Option<&str>) -> AgentListed {
        AgentListed { name: name.into(), path: format!("agents/{name}.md"), state, why: None, holder: None, agent: None, reports_to: reports_to.map(Into::into), manages: false, purpose: None, card: None, triggers: Vec::new(), harness: None, model: None, computers: Vec::new(), avatar: None, may: Vec::new(), asks: Vec::new(), never: Vec::new() }
    }

    /// watchdog on the mini, its three workers on the MacBook: one tree, each worker under it, the computer that
    /// holds each named.
    #[test]
    fn workers_nest_under_their_lead_across_computers() {
        let said = vec![
            ("mini".to_string(), listed("watchdog", Engine::Here, None)),
            ("mini".to_string(), listed("swd research", Engine::Elsewhere, Some("watchdog"))),
            ("mbp".to_string(), listed("swd research", Engine::Here, Some("watchdog"))),
            ("mbp".to_string(), listed("watchdog", Engine::Elsewhere, None)),
            ("mbp".to_string(), listed("swd outreach", Engine::Here, Some("watchdog"))),
            ("mbp".to_string(), listed("removals", Engine::Paused, Some("swd outreach"))),
            ("mbp".to_string(), listed("other", Engine::Here, None)),
        ];
        let tree: Vec<(String, u32, Option<String>)> = joined(said).into_iter().map(|a| (a.name, a.depth, a.computer)).collect();
        assert_eq!(tree, vec![
            ("other".into(), 0, Some("mbp".into())),
            ("watchdog".into(), 0, Some("mini".into())),
            ("swd outreach".into(), 1, Some("mbp".into())),
            ("removals".into(), 2, None),
            ("swd research".into(), 1, Some("mbp".into())),
        ]);
    }

    /// One reporting to an agent that is not there, or two reporting to each other, still show, at the top.
    #[test]
    fn an_agent_whose_lead_is_missing_or_in_a_ring_is_still_shown() {
        let said = vec![
            ("mbp".to_string(), listed("a", Engine::Here, Some("b"))),
            ("mbp".to_string(), listed("b", Engine::Here, Some("a"))),
            ("mbp".to_string(), listed("c", Engine::Here, Some("gone"))),
        ];
        let names: Vec<String> = joined(said).into_iter().map(|a| a.name).collect();
        assert_eq!(names.len(), 3);
        assert!(names.contains(&"c".to_string()));
    }

    /// The card is on the computer that put it to him: it is kept, whichever computer said the most.
    #[test]
    fn the_card_to_allow_one_is_kept_from_the_computer_that_asks() {
        let asking = AgentListed { card: Some("line-7".into()), ..listed("new one", Engine::Asking, None) };
        let said = vec![("mbp".to_string(), listed("new one", Engine::Asking, None)), ("mini".to_string(), asking)];
        let one = joined(said);
        assert_eq!((one.len(), one[0].card.as_deref(), &one[0].state), (1, Some("line-7"), &DefinedState::Asking));
    }
}
