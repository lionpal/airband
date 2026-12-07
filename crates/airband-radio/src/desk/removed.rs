//! Lines he deleted from his chat on this phone, by id: any line, his own or an agent's, from any computer. Kept
//! on the phone in `removed.json`; his computers' chats are left as they are. A way out of a line that would
//! otherwise stay, such as one a computer lost and no later line takes the place of.
use super::*;

/// The most kept: the newest ids are kept, and a line deleted that long ago has long left the chat.
const KEPT_MOST: usize = 2000;

/// What `removed.json` holds (`airband.kept.removed/1`): the lines he deleted, by id, oldest first.
#[derive(Default, Clone, serde::Serialize, serde::Deserialize)]
pub(super) struct Removed {
    lines: Vec<String>,
}
impl airband_core::schema::Versioned for Removed {
    const SPEAKS: airband_core::schema::Speaks = airband_core::schema::Speaks { name: "airband.kept.removed", oldest: 1, newest: 1 };
}
impl airband_io::kept::Keepable for Removed {}

impl crate::kept::Rejoin for Removed {
    /// Both: a line deleted on either side stays deleted.
    fn rejoin(&mut self, since: Removed) {
        for id in since.lines {
            if !self.lines.contains(&id) {
                self.lines.push(id);
            }
        }
    }
}

/// The lines he deleted, as this device keeps them.
#[derive(Default)]
pub(super) struct KeptRemoved {
    now: Removed,
    ids: HashSet<String>,
    /// `removed.json`. Its `opened` is what he is to be told about it when the desk opens: it could not be read.
    pub(super) file: crate::kept::File<Removed>,
}

impl KeptRemoved {
    pub(super) fn open(dir: &str) -> KeptRemoved {
        let (now, file): (Removed, _) = crate::kept::File::open(dir, "removed.json", "The messages you deleted", "The messages you deleted come back if the app closes.");
        let ids: HashSet<String> = now.lines.iter().cloned().collect();
        KeptRemoved { now, ids, file }
    }
    /// Whether he deleted this line.
    pub(super) fn has(&self, id: &str) -> bool {
        self.ids.contains(id)
    }
    /// Delete a line. The save, when anything changed.
    fn add(&mut self, id: &str) -> Option<crate::kept::Save> {
        self.file.again(&mut self.now);
        if self.now.lines.iter().any(|l| l == id) {
            return None;
        }
        self.now.lines.push(id.to_string());
        let extra = self.now.lines.len().saturating_sub(KEPT_MOST);
        self.now.lines.drain(..extra);
        self.ids = self.now.lines.iter().cloned().collect();
        Some(self.file.save(&self.now))
    }
}

#[uniffi::export]
impl Desk {
    /// Delete a line from his chat on this phone, by its id: it is no longer shown. His computers' chats keep it.
    pub fn delete_line(&self, id: String) {
        let save = {
            let mut state = self.shared.state.lock().unwrap();
            let save = state.removed.add(&id);
            state.changed();
            save
        };
        if let Some(lost) = save.and_then(|s| s.write(self.shared.chooser.kind())) {
            self.shared.host.note(lost, NoteLevel::Error);
        }
        self.shared.host.changed();
    }
}
