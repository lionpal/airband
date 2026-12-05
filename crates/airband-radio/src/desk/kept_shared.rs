//! What the desk keeps in the folder the app shares with its extensions ([`crate::SharedFolder`]): each team's
//! colour, for the notification extension to show the same, what the tile is to hold, and how many agents wait
//! on him on each computer (the icon badge, which the notification extension also keeps). The desk moves them
//! there itself, each time [`Desk::view`] finds one changed; the host only protects the tile's file, draws the
//! tile again, as [`DeskView::tile`] says, and sets the icon badge to [`DeskView::badge`].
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
    /// Keep the colours, the tile and the agents waiting on him (`waiting`, by computer, of the computers
    /// `paired`) in the shared folder when they have changed since they were last kept. What became of the
    /// tile's file, and the icon badge: nothing while it has not been kept.
    pub(super) fn keep_shared(&self, colours: &HashMap<String, u8>, waiting: &HashMap<String, u32>, paired: Vec<String>) -> (DeskTile, Option<u32>) {
        // with no folder there is nothing to keep, and the tile is not worked out
        let Some(folder) = self.shared.kept_shared.lock().unwrap_or_else(|e| e.into_inner()).folder.clone() else { return (DeskTile::default(), None) };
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
        let asking = (waiting.clone(), paired);
        if kept.asking.as_ref() != Some(&asking) {
            kept.badge = folder.keep_asking(asking.0.clone(), asking.1.clone());
            kept.asking = kept.badge.is_some().then_some(asking);
        }
        (kept.counts, kept.badge)
    }
}
