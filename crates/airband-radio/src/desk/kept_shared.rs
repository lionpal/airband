//! What the desk keeps in the folder the app shares with its extensions ([`crate::SharedFolder`]): each team's
//! colour, for the notification extension to show the same, what the tile is to hold, and how many agents wait
//! on him on each computer (the icon badge, which the notification extension also keeps). The desk moves them
//! there itself, when [`Desk::view`] finds one changed; the host only protects the tile's file, draws the
//! tile again, as [`DeskView::tile`] says, and sets the icon badge to [`DeskView::badge`].
//!
//! They are written on a thread of their own, never while a view is worked out: each file is written under a
//! lock the app's extensions take too, and a folder that is slow, or a lock another process holds, held up the
//! screen for as long. The view says what was last kept; once the new is kept the host is told the view changed.
use super::*;

/// The shared folder, and what was last kept there from this desk.
#[derive(Default)]
pub(crate) struct KeptShared {
    folder: Option<Arc<crate::SharedFolder>>,
    colours: Option<HashMap<String, u8>>,
    tile: Option<crate::TileFacts>,
    counts: DeskTile,
    /// The agents waiting on him by computer, and the computers paired, as last kept; and the badge that gave.
    asking: Option<(HashMap<String, u32>, Vec<String>)>,
    badge: Option<u32>,
    /// What the newest view has that is not kept yet, for the thread that keeps it; and whether that thread runs.
    wanted: Option<Wanted>,
    keeping: bool,
}

/// What a view has to be kept in the shared folder.
struct Wanted {
    colours: HashMap<String, u8>,
    tile: crate::TileFacts,
    asking: (HashMap<String, u32>, Vec<String>),
}

/// What became of the tile's file, as counts that only go up: the host acts when one moves.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, uniffi::Record)]
pub struct DeskTile {
    /// How many times the desk has written the tile's file: the host gives it the protection it needs again
    /// ([`crate::SharedFolder::tile_path`]).
    pub written: u64,
    /// How many times what the tile shows has changed: the host has it drawn again.
    pub shown: u64,
}

#[uniffi::export]
impl Desk {
    /// The folder the app shares with its extensions: from now on the desk keeps each team's colour and what the
    /// tile holds there, whenever they change.
    pub fn use_shared(&self, folder: Arc<crate::SharedFolder>) {
        let mut kept = self.shared.kept_shared.lock().unwrap_or_else(|e| e.into_inner());
        // a thread still keeping for the folder before goes on being the one thread
        *kept = KeptShared { folder: Some(folder), keeping: kept.keeping, ..KeptShared::default() };
        drop(kept);
        self.shared.host.changed();
    }
}

impl Desk {
    /// Have the colours, the tile and the agents waiting on him (`waiting`, by computer, of the computers
    /// `paired`) kept in the shared folder when they have changed since they were last kept: by a thread of
    /// their own, begun here when none runs. What became of the tile's file, and the icon badge, as last kept:
    /// nothing while it has not been.
    pub(super) fn keep_shared(&self, colours: &HashMap<String, u8>, waiting: &HashMap<String, u32>, paired: Vec<String>) -> (DeskTile, Option<u32>) {
        // with no folder there is nothing to keep, and the tile is not worked out
        if self.shared.kept_shared.lock().unwrap_or_else(|e| e.into_inner()).folder.is_none() {
            return (DeskTile::default(), None);
        }
        let facts = self.tile();
        let asking = (waiting.clone(), paired);
        let mut kept = self.shared.kept_shared.lock().unwrap_or_else(|e| e.into_inner());
        if kept.colours.as_ref() != Some(colours) || kept.tile.as_ref() != Some(&facts) || kept.asking.as_ref() != Some(&asking) {
            kept.wanted = Some(Wanted { colours: colours.clone(), tile: facts, asking });
            if !kept.keeping {
                kept.keeping = true;
                let desk = Desk::on(self.shared.clone());
                thread::spawn(move || desk.keep_wanted());
            }
        }
        (kept.counts, kept.badge)
    }

    /// Keep what the newest view wanted kept, until nothing is wanted. The files are written with nothing of
    /// the desk held; the host is told the view changed when the tile's counts or the badge did.
    fn keep_wanted(&self) {
        loop {
            let (folder, wanted, colours, tile, asking) = {
                let mut kept = self.shared.kept_shared.lock().unwrap_or_else(|e| e.into_inner());
                let (Some(folder), Some(wanted)) = (kept.folder.clone(), kept.wanted.take()) else {
                    kept.keeping = false;
                    return;
                };
                let (colours, tile, asking) = (kept.colours.as_ref() != Some(&wanted.colours), kept.tile.as_ref() != Some(&wanted.tile), kept.asking.as_ref() != Some(&wanted.asking));
                (folder, wanted, colours, tile, asking)
            };
            let colours = colours.then(|| folder.keep_colours(wanted.colours.clone()));
            let tile = tile.then(|| folder.keep_tile(wanted.tile.clone()));
            let asking = asking.then(|| folder.keep_asking(wanted.asking.0.clone(), wanted.asking.1.clone()));
            let mut kept = self.shared.kept_shared.lock().unwrap_or_else(|e| e.into_inner());
            // another folder was given meanwhile: what was kept in the one before says nothing of it
            if !kept.folder.as_ref().is_some_and(|now| Arc::ptr_eq(now, &folder)) {
                continue;
            }
            let before = (kept.counts, kept.badge);
            if colours == Some(true) {
                kept.colours = Some(wanted.colours);
            }
            if let Some(shown) = tile {
                kept.counts.written += 1;
                if shown {
                    kept.counts.shown += 1;
                }
                kept.tile = Some(wanted.tile);
            }
            if let Some(badge) = asking {
                kept.badge = badge;
                kept.asking = badge.is_some().then_some(wanted.asking);
            }
            let changed = before != (kept.counts, kept.badge);
            drop(kept);
            if changed {
                self.shared.host.changed();
            }
        }
    }

    /// Waits until everything wanted in the shared folder is kept there.
    #[cfg(test)]
    pub(crate) fn shared_kept(&self) {
        loop {
            {
                let kept = self.shared.kept_shared.lock().unwrap_or_else(|e| e.into_inner());
                if !kept.keeping && kept.wanted.is_none() {
                    return;
                }
            }
            thread::sleep(Duration::from_millis(2));
        }
    }
}
