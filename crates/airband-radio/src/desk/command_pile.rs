//! The commands offered when his words go to no one agent (he is looking at everyone, or at a team), one row a
//! command: agents of one team share their folder's commands, so each one's list would show the same ones over
//! and over. A row is one command of one team, with the agents of that team that have it, drawn as a pile of their
//! badges beside the team's name. Picking a row of one agent fills the box for it at once; picking a row of
//! several asks first which of them is to run it ([`Desk::command_agents`]), and the pick goes to that one
//! ([`Desk::pick_command`]). Inside one agent's chat nothing of this is used: the list is that agent's alone.
use super::slash::{AgentPick, CommandsView};
use super::*;

/// One command of one team, with the agents of it that have the command.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct DeskCommandRow {
    pub name: String,
    /// What it does, in its own words: one agent's copy stands for all of them.
    pub about: String,
    /// What it is given after its name, when it says.
    pub hint: Option<String>,
    /// What its tool calls its kind ("skill"), when that is known.
    pub kind: Option<String>,
    /// What the box holds once it is picked.
    pub insert: String,
    /// The team, by its room id, and what it is called: drawn beside the pile.
    pub room: String,
    pub team: String,
    /// The agents of the team that have it, in the list's order: a pile of their badges. One is a pile of one.
    pub agents: Vec<AgentPick>,
    /// The heading of the list of its agents, when it has several to pick from ([`Desk::command_agents`]).
    pub which: String,
}

/// The heading of the list of agents to pick one from to run a command.
fn which(name: &str) -> String {
    format!("Which agent runs /{name}?")
}

/// An agent he can pick to run a command of a row with several.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct DeskCommandAgent {
    pub agent: AgentPick,
    /// The computer it is on, by name: only when the agents of the row are on different computers.
    pub computer: Option<String>,
}

/// The rows of a list of several agents' commands; nothing for one agent's list (its own chat), or when the
/// list has nothing to pick.
pub(super) fn rows(state: &State, list: &CommandsView) -> Option<Vec<DeskCommandRow>> {
    if list.items.is_empty() || list.items.iter().any(|c| c.agent.is_none()) {
        return None;
    }
    let mut rows: Vec<DeskCommandRow> = Vec::new();
    for c in &list.items {
        let Some(a) = &c.agent else { continue };
        if let Some(row) = rows.iter_mut().find(|r| r.name == c.name && r.room == a.room) {
            if !row.agents.iter().any(|x| x.id == a.id) {
                row.agents.push(a.clone());
            }
            continue;
        }
        let team = state.everyone().into_iter().find(|x| x.id == a.id).map(|x| x.group.clone()).unwrap_or_default();
        rows.push(DeskCommandRow { name: c.name.clone(), about: c.about.clone(), hint: c.hint.clone(), kind: c.kind.clone(), insert: c.insert.clone(), room: a.room.clone(), team, agents: vec![a.clone()], which: which(&c.name) });
    }
    Some(rows)
}

/// The agents to pick from for a row: none when it has one, which runs it with no question.
fn agents(state: &State, row: &DeskCommandRow) -> Vec<DeskCommandAgent> {
    if row.agents.len() < 2 {
        return Vec::new();
    }
    let computer = |id: &str| state.with_agent(id).map(|c| c.name.clone());
    let on: HashSet<Option<String>> = row.agents.iter().map(|a| computer(&a.id)).collect();
    let apart = on.len() > 1;
    row.agents.iter().map(|a| DeskCommandAgent { agent: a.clone(), computer: if apart { computer(&a.id) } else { None } }).collect()
}

#[uniffi::export]
impl Desk {
    /// The commands the box offers as rows of one command of one team each, while it offers several agents'
    /// ([`DeskView::commands`] with each item's agent). Nothing while it offers one agent's, or nothing: draw
    /// [`CommandsView::items`] then, as ever.
    pub fn command_rows(&self) -> Option<Vec<DeskCommandRow>> {
        let state = self.shared.state.lock().unwrap();
        super::slash::view(&state).and_then(|list| rows(&state, &list))
    }

    /// Who is to run a row he picked: the agents to ask him to pick from, each with its computer when they are on
    /// different ones. Empty when the row has one agent: [`Desk::pick_command`] it at once.
    pub fn command_agents(&self, row: DeskCommandRow) -> Vec<DeskCommandAgent> {
        agents(&self.shared.state.lock().unwrap(), &row)
    }

    /// He picked a row, and the agent to run it (none: the row's only one). His words go to that agent now, and
    /// the answer is what the box is to hold.
    pub fn pick_command(&self, row: DeskCommandRow, agent: Option<String>) -> String {
        let to = match agent {
            Some(id) => row.agents.iter().find(|a| a.id == id),
            None => row.agents.first(),
        };
        if let Some(to) = to {
            self.look(Some(to.room.clone()), Some(to.id.clone()));
        }
        row.insert
    }
}
