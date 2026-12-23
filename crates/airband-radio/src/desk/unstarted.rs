//! The agents a computer runs that it has not started since it restarted: a computer starts none by itself,
//! so he is shown which they are and chooses the ones to start. Each also starts when he messages it.
use super::*;

/// An agent that worked this long before the latest of them did is taken as one he is using.
const RECENT_MS: u64 = 2 * 60 * 60 * 1000;

/// An agent he was shown as not started and put away: by its id and when it last worked. Once it has worked
/// again the moment is another, so a later restart shows it again.
fn put_away(a: &crate::chat::ChatAgent) -> String {
    format!("{}@{}", a.id, a.active_at.unwrap_or(0))
}

/// What is shown of them, for each computer that has any he has not put away: closing the card, or choosing
/// which to start, puts the rest away, and neither the card nor the row in his agents shows them again.
pub(super) fn view(state: &mut State, rooms: &[DeskRoom]) -> Vec<DeskUnstarted> {
    let shown: Vec<DeskUnstarted> = state.computers.iter().filter_map(|c| {
        let id = c.id();
        let mut agents: Vec<DeskUnstartedAgent> = c.agents.iter().filter(|a| a.unstarted && !a.archived && !a.hidden && !state.unstarted_closed.contains(&put_away(a))).map(|a| {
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
            card: true,
            agents,
        })
    }).collect();
    shown
}

#[uniffi::export]
impl Desk {
    /// He closed the card for a computer's agents not started, or chose the ones to start: the ones still not
    /// started are put away, and are shown again only after they have worked and the computer restarts again.
    /// Answers with everything put away, for the app to keep between launches.
    pub fn close_unstarted(&self, computer: String) -> Vec<String> {
        let kept = {
            let mut state = self.shared.state.lock().unwrap();
            let keys: Vec<String> = state.computers.iter().filter(|c| c.id().as_str() == computer)
                .flat_map(|c| c.agents.iter().filter(|a| a.unstarted).map(put_away)).collect();
            state.unstarted_closed.extend(keys);
            // what has since worked again, or gone, need not be kept
            let now: HashSet<String> = state.computers.iter().flat_map(|c| c.agents.iter().filter(|a| a.unstarted).map(put_away)).collect();
            state.unstarted_closed.retain(|k| now.contains(k));
            state.unstarted_closed.iter().cloned().collect()
        };
        self.shared.host.changed();
        kept
    }

    /// What he put away before the app was closed, as [`Desk::close_unstarted`] gave it.
    pub fn restore_unstarted_closed(&self, kept: Vec<String>) {
        self.shared.state.lock().unwrap().unstarted_closed.extend(kept);
    }
}
