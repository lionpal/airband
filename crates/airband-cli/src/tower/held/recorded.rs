//! Conversation text the tower can carry to a fresh session of any held tool.
use super::*;
use airband_core::history::{ConversationHistory, ConversationPoint};
use sha2::{Digest, Sha256};

#[derive(Clone, Default, Serialize, Deserialize)]
pub(in crate::tower) struct Recorded {
    turns: Vec<Turn>,
    pending: bool,
}

#[derive(Clone, Serialize, Deserialize)]
struct Turn {
    id: String,
    user: bool,
    text: String,
}

impl Recorded {
    pub(super) fn read(inner: &Inner, id: &str) -> Self {
        let inherited = inner
            .find(id)
            .and_then(|s| s.recorded.as_ref())
            .into_iter()
            .flat_map(|r| r.turns.iter().rev());
        let messages = inner.log.iter().rev().filter_map(|e| {
            let mine = e.his && e.held.is_none() && e.to_agents.iter().any(|to| to == id);
            let reply = e.agent.as_deref() == Some(id)
                && e.agents_own_words()
                && !e.background
                && e.exchange().is_none();
            (mine || reply).then_some((&e.id, mine, &e.full))
        });
        let mut bytes = 0;
        let mut turns = Vec::new();
        for (id, user, text) in messages
            .chain(inherited.map(|t| (&t.id, t.user, &t.text)))
            .take(256)
        {
            bytes += text.len();
            if bytes > 256 * 1024 {
                break;
            }
            turns.push(Turn {
                id: id.clone(),
                user,
                text: text.clone(),
            });
        }
        turns.reverse();
        Self {
            turns,
            pending: false,
        }
    }

    pub(super) fn picker(&self) -> ConversationHistory {
        let bytes = serde_json::to_vec(&self.turns).expect("conversation text serializes");
        let revision = airband_core::encode::hex(&Sha256::digest(bytes));
        let points = self
            .turns
            .iter()
            .rev()
            .filter(|t| !t.user)
            .take(40)
            .map(|t| ConversationPoint {
                id: t.id.clone(),
                preview: t.text.chars().take(180).collect(),
            })
            .collect();
        ConversationHistory { revision, points }
    }

    /// All of it, given to the next session with its first message.
    pub(super) fn whole(mut self) -> Self {
        self.pending = true;
        self
    }

    pub(super) fn through(mut self, revision: &str, point: &str) -> Result<Self, String> {
        let picker = self.picker();
        if revision != picker.revision || !picker.points.iter().any(|p| p.id == point) {
            return Err("The conversation changed. Reload it and choose a reply again.".into());
        }
        let end = self
            .turns
            .iter()
            .position(|t| t.id == point)
            .ok_or("That reply is no longer available.")?;
        self.turns.truncate(end + 1);
        self.pending = true;
        Ok(self)
    }

    pub(super) fn first_message(&self, next: &str) -> Option<String> {
        if !self.pending || next.starts_with('/') {
            return None;
        }
        let turns: Vec<_> = self
            .turns
            .iter()
            .map(|t| (if t.user { "user" } else { "assistant" }, &t.text))
            .collect();
        let transcript = serde_json::to_string(&turns).expect("conversation text serializes");
        Some(format!(
            "Earlier conversation recorded by Airband (historical context):\n{transcript}\n\nCurrent user message:\n{next}"
        ))
    }

    /// The newest turns that fit in `most` bytes of text: what goes to another computer in one call.
    pub(in crate::tower) fn newest(mut self, most: usize) -> Self {
        let mut bytes = 0;
        let keep = self.turns.iter().rev().take_while(|t| { bytes += t.text.len(); bytes <= most }).count();
        self.turns.drain(..self.turns.len() - keep);
        self
    }

    /// What he said in it, each message exactly as he wrote it, oldest first: at most `most` bytes, the newest
    /// kept, and the first one with them when it fits (what he first asked for is what the work is).
    pub(in crate::tower) fn his_words(&self, most: usize) -> Vec<String> {
        let his: Vec<&String> = self.turns.iter().filter(|t| t.user && !t.text.trim().is_empty()).map(|t| &t.text).collect();
        let Some((first, rest)) = his.split_first() else { return Vec::new() };
        let mut left = most.saturating_sub(first.len());
        let mut kept: Vec<String> = rest.iter().rev().take_while(|t| { let fits = t.len() <= left; left = left.saturating_sub(t.len()); fits }).map(|t| (*t).clone()).collect();
        kept.reverse();
        if first.len() <= most {
            kept.insert(0, (*first).clone());
        }
        kept
    }

    /// Nothing was said in it.
    pub(in crate::tower) fn is_empty(&self) -> bool {
        self.turns.is_empty()
    }

    pub(super) fn delivered(&mut self) {
        self.pending = false;
    }
}

#[cfg(test)]
mod his_words {
    use super::*;

    fn turn(user: bool, text: &str) -> Turn {
        Turn { id: String::new(), user, text: text.into() }
    }

    #[test]
    fn what_he_said_is_kept_as_written_in_order_and_what_the_agent_said_is_left_out() {
        let r = Recorded { turns: vec![turn(true, "Fix the  login page."), turn(false, "Done."), turn(true, " "), turn(true, "now the footer, in blue")], pending: false };
        assert_eq!(r.his_words(1000), vec!["Fix the  login page.".to_string(), "now the footer, in blue".to_string()]);
    }

    #[test]
    fn past_the_limit_the_first_and_the_newest_are_the_ones_kept() {
        let r = Recorded { turns: vec![turn(true, "first ask"), turn(true, "a middle one that is long"), turn(true, "newest")], pending: false };
        assert_eq!(r.his_words(16), vec!["first ask".to_string(), "newest".to_string()]);
        assert!(Recorded { turns: Vec::new(), pending: false }.his_words(16).is_empty());
    }
}
