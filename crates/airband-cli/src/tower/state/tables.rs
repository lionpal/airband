//! The tables of the tower's state that are kept from one run to the next, and the shape they were kept in.
use super::*;

/// One of his teams: what it is called, and the folder its agents work in when it has one.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(in crate::tower) struct Team {
    pub(in crate::tower) name: TeamName,
    #[serde(default)]
    pub(in crate::tower) folder: Option<String>,
    /// He chose this name (renamed it, made it from a radio, started an agent under it). It keeps it though a
    /// team on another of his computers has it. A name the tower, the configuration or a model gave is not his.
    #[serde(default)]
    pub(in crate::tower) named: bool,
    /// Which project it is, the same on every computer of his ([`TeamKey`]): what a phone puts its agents in
    /// one room by, with those of the same project on his other computers, and what his choices about it are
    /// kept by. Nothing in a team kept before keys, until the tower starts again and works it out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(in crate::tower) key: Option<TeamKey>,
    /// The colour he chose for it, from a radio (`POST team/colour`, or his choices): a place in a radio's list
    /// of team colours, said in the roster so every radio of his draws it the same. Nothing until he chooses.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(in crate::tower) colour: Option<u8>,
}
impl Team {
    /// Its folder, when it has one that was not among the `missing` when the disk was last looked at.
    pub(in crate::tower) fn live_folder(&self, missing: &BTreeSet<String>) -> Option<String> {
        self.folder.clone().filter(|f| !missing.contains(f))
    }
}
#[derive(Serialize, Deserialize, Default)]
pub(crate) struct Saved {
    pub(in crate::tower) sessions: Vec<Session>,
    #[serde(default)]
    pub(in crate::tower) mail: held::mail::Mail,
    #[serde(default)]
    pub(in crate::tower) teams: BTreeMap<TeamId, Team>,
    #[serde(default)]
    pub(in crate::tower) held: Vec<held::Kept>,
    #[serde(default)]
    pub(in crate::tower) menus: BTreeMap<String, airband_core::tools::Offers>,
    #[serde(default)]
    pub(in crate::tower) tools: Vec<String>,
    #[serde(default)]
    pub(in crate::tower) placed: BTreeMap<AgentId, sessions::Placed>,
    #[serde(default)]
    pub(in crate::tower) links: links::Book,
    #[serde(default)]
    pub(in crate::tower) archived: Vec<sessions::Archived>,
    #[serde(default)]
    pub(in crate::tower) hidden: Vec<sessions::Archived>,
    #[serde(default)]
    pub(in crate::tower) hidden_ids: BTreeMap<String, u64>,
    #[serde(default)]
    pub(in crate::tower) archived_ids: BTreeMap<String, u64>,
    #[serde(default)]
    pub(in crate::tower) given: BTreeMap<AgentId, sessions::Given>,
    #[serde(default)]
    pub(in crate::tower) team_choices: airband_core::radio::TeamChoices,
    #[serde(default)]
    pub(in crate::tower) elsewhere: airband_core::radio::Taken,
    /// Per-session tool command lists, kept apart from `sessions` so routine session updates stay small.
    #[serde(default)]
    pub(in crate::tower) session_commands: BTreeMap<String, Vec<airband_core::commands::Listed>>,
}

/// The tables kept from one run to the next, each under its own key in the database's state table, so one that
/// cannot be read is set aside alone and a change to one writes only that one.
#[cfg(test)]
pub(in crate::tower) const KEPT: [&str; 15] = ["sessions", "queued_mail", "teams", "held", "menus", "tools", "placed", "links", "archived", "hidden", "hidden_ids", "archived_ids", "given", "team_choices", "elsewhere"];

/// What is to be written after a change to the state: the kept tables whose contents changed, and the messages
/// that are new or changed. Made while the state is held, written by the saver after it is let go.
#[derive(Default)]
pub(in crate::tower) struct Batch {
    pub(in crate::tower) tables: Vec<(&'static str, String)>,
    pub(in crate::tower) messages: Vec<Entry>,
    /// Answers to what he said, by the id it came with: written after the messages, in the same go.
    pub(in crate::tower) receipts: Vec<Answered>,
}
impl Batch {
    pub(in crate::tower) fn is_empty(&self) -> bool {
        self.tables.is_empty() && self.messages.is_empty() && self.receipts.is_empty()
    }
    /// This batch with a later one on top: a table or message in both is taken from the later one.
    pub(in crate::tower) fn then(mut self, later: Batch) -> Batch {
        for (key, text) in later.tables {
            self.tables.retain(|(k, _)| *k != key);
            self.tables.push((key, text));
        }
        for e in later.messages {
            self.messages.retain(|m| m.seq != e.seq);
            self.messages.push(e);
        }
        self.receipts.extend(later.receipts);
        self
    }
}

impl Inner {
    /// Everything changed since the last time this was asked: each kept table whose contents differ from what
    /// was last written, and the messages touched since. A table counts as changed by what it holds, not by who
    /// changed it or how it was held, so no way of changing one can leave it unwritten.
    pub(in crate::tower) fn changes(&mut self) -> Batch {
        let tables = [
            ("sessions", serde_json::to_string(&self.sessions)),
            ("queued_mail", serde_json::to_string(&self.mail)),
            ("teams", serde_json::to_string(&self.teams)),
            ("held", serde_json::to_string(&self.held)),
            ("menus", serde_json::to_string(&self.menus)),
            ("tools", serde_json::to_string(&self.tools)),
            ("placed", serde_json::to_string(&self.placed)),
            ("links", serde_json::to_string(&self.links)),
            ("archived", serde_json::to_string(&self.archived)),
            ("hidden", serde_json::to_string(&self.hidden)),
            ("hidden_ids", serde_json::to_string(&self.hidden_ids)),
            ("archived_ids", serde_json::to_string(&self.archived_ids)),
            ("given", serde_json::to_string(&self.given)),
            ("team_choices", serde_json::to_string(&self.team_choices)),
            ("elsewhere", serde_json::to_string(&self.elsewhere)),
        ];
        let mut changed = Vec::new();
        for (key, text) in tables {
            match text {
                Ok(text) => {
                    let sum = sum_of(&text);
                    if self.written.insert(key, sum) != Some(sum) {
                        changed.push((key, text));
                    }
                }
                Err(e) => log(format!("database: '{key}' could not be put in writing ({e}); what was kept before stays")),
            }
        }
        if self.tool_commands_dirty {
            self.tool_commands_dirty = false;
            let commands: BTreeMap<&str, &[airband_core::commands::Listed]> = self.sessions.iter().filter_map(|s| s.tool_commands.as_deref().map(|list| (s.agent.id.as_str(), list))).collect();
            match serde_json::to_string(&commands) {
                Ok(text) => {
                    let sum = sum_of(&text);
                    if self.written.insert("session_commands", sum) != Some(sum) {
                        changed.push(("session_commands", text));
                    }
                }
                Err(e) => log(format!("database: 'session_commands' could not be put in writing ({e}); what was kept before stays")),
            }
        }
        let touched: HashSet<String> = self.unsaved.borrow_mut().drain().collect();
        // the whole log is walked only when a message was touched
        let messages = if touched.is_empty() { Vec::new() } else { self.log.iter().filter(|e| touched.contains(&e.id)).cloned().collect() };
        Batch { tables: changed, messages, receipts: std::mem::take(&mut self.answered) }
    }
}

fn sum_of(text: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    text.hash(&mut h);
    h.finish()
}
