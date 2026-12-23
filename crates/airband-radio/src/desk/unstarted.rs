//! The agents a computer runs that it has not started since it restarted: a computer starts none by itself,
//! so he is shown which they are and chooses the ones to start. Each also starts when he messages it.
use super::*;

/// An agent that worked this long before the latest of them did is taken as one he is using.
const RECENT_MS: u64 = 2 * 60 * 60 * 1000;

/// What is shown of them, for each computer that has any. A card he closed stays closed until its computer
/// has none left.
pub(super) fn view(state: &mut State, rooms: &[DeskRoom]) -> Vec<DeskUnstarted> {
    let shown: Vec<DeskUnstarted> = state.computers.iter().filter_map(|c| {
        let id = c.id();
        let mut agents: Vec<DeskUnstartedAgent> = c.agents.iter().filter(|a| a.unstarted && !a.archived && !a.hidden).map(|a| {
            let listed = rooms.iter().find_map(|r| r.members.iter().find(|m| m.id == a.id).map(|m| (r, m)));
            DeskUnstartedAgent {
                id: a.id.clone(),
                name: listed.map(|(_, m)| if m.number.is_empty() { m.callsign.clone() } else { m.number.clone() }).unwrap_or_else(|| a.callsign.clone()),
                team: listed.map(|(r, _)| r.name.clone()).unwrap_or_else(|| a.group.clone()),
                badge: a.badge.clone(),
                harness: a.harness.clone(),
                tool: crate::services::tool_name(&a.harness).unwrap_or_default(),
                active_at: a.active_at,
                working: a.was_working,
                active: a.was_working,
            }
        }).collect();
        if agents.is_empty() {
            return None;
        }
        // the latest any of them worked is about when the computer went down
        if let Some(latest) = agents.iter().filter_map(|a| a.active_at).max() {
            for a in &mut agents {
                a.active |= a.active_at.is_some_and(|at| latest - at < RECENT_MS);
            }
        }
        agents.sort_by(|a, b| b.active.cmp(&a.active).then_with(|| b.active_at.cmp(&a.active_at)).then_with(|| a.name.cmp(&b.name)));
        let n = agents.len();
        Some(DeskUnstarted {
            computer: id.to_string(),
            title: format!("{} restarted", state.computer_name(&id)),
            line: match (n, agents.iter().filter(|a| a.working).count()) {
                (1, 0) => "1 chat is not running. It starts when you message it.".into(),
                (1, _) => "1 chat is not running. It was working.".into(),
                (_, 0) => format!("{n} chats are not running. Each starts when you message it."),
                (_, 1) => format!("{n} chats are not running. 1 was working."),
                (_, w) => format!("{n} chats are not running. {w} were working."),
            },
            card: !state.unstarted_closed.contains(id.as_str()),
            agents,
        })
    }).collect();
    state.unstarted_closed.retain(|c| shown.iter().any(|u| u.computer == *c));
    shown
}

#[uniffi::export]
impl Desk {
    /// He closed the card for a computer's agents not started. The list of agents still offers them.
    pub fn close_unstarted(&self, computer: String) {
        self.shared.state.lock().unwrap().unstarted_closed.insert(computer);
        self.shared.host.changed();
    }
}
