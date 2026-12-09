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
                && !e.answers_peer
                && e.peer.is_none();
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

    pub(super) fn delivered(&mut self) {
        self.pending = false;
    }
}
