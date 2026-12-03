//! What the desk keeps in the folder the app shares with its extensions ([`crate::SharedFolder`]): each team's
//! colour, for the notification extension to show the same, and what the tile is to hold. The desk moves both
//! there itself, each time [`Desk::view`] finds either changed; the host only protects the tile's file and draws
//! the tile again, as [`DeskView::tile`] says.
use super::*;

/// The shared folder, and what was last kept there from this desk.
#[derive(Default)]
pub(crate) struct KeptShared {
    folder: Option<Arc<crate::SharedFolder>>,
    colours: Option<HashMap<String, u8>>,
    tile: Option<crate::TileFacts>,
    counts: DeskTile,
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
        *self.shared.kept_shared.lock().unwrap_or_else(|e| e.into_inner()) = KeptShared { folder: Some(folder), ..KeptShared::default() };
        self.shared.host.changed();
    }
}

impl Desk {
    /// Keep the colours and the tile in the shared folder when they have changed since they were last kept.
    pub(super) fn keep_shared(&self, colours: &HashMap<String, u8>) -> DeskTile {
        // with no folder there is nothing to keep, and the tile is not worked out
        let Some(folder) = self.shared.kept_shared.lock().unwrap_or_else(|e| e.into_inner()).folder.clone() else { return DeskTile::default() };
        let facts = self.tile();
        let mut kept = self.shared.kept_shared.lock().unwrap_or_else(|e| e.into_inner());
        if kept.colours.as_ref() != Some(colours) && folder.keep_colours(colours.clone()) {
            kept.colours = Some(colours.clone());
        }
        if kept.tile.as_ref() != Some(&facts) {
            kept.counts.written += 1;
            if folder.keep_tile(facts.clone()) {
                kept.counts.shown += 1;
            }
            kept.tile = Some(facts);
        }
        kept.counts
    }
}
