//! A session moving between his computers ([`airband_core::peer::moving`]). `here` is this computer bringing one
//! here: `airband move <computer>/<agent>`, an agent's `move_session`, or his phone asking this computer. `away`
//! is this computer answering another that asks for one of its agents: only while he lets it (`peers_move`),
//! only on the pair's channel, and only for one between turns. `work` is the work in its folder, through git.
//!
//! What each tool's session is, and where it goes, is its adapter's (`adapters::Moves`): nothing here names a
//! tool. The log has ids, sizes and counts; never a file's name or a folder.
use super::*;
use airband_core::peer::moving::{self, Packed, TICKET_FOR_MS};

mod away;
mod handoff;
mod here;
mod work;
pub(in crate::tower) use away::answer;
pub(in crate::tower) use handoff::hand_off_later;
pub(in crate::tower) use here::{bring, bring_later};

/// An offer this computer made to another, by its ticket: what was read for it, as it was read. Kept in memory
/// only, for no longer than [`TICKET_FOR_MS`].
pub(super) struct Away {
    pair: String,
    agent: String,
    made: u64,
    /// Each file by its name in the move, and its bytes.
    files: Vec<(String, Vec<u8>)>,
    /// The bundle of its work, when that goes too.
    bundle: Option<Vec<u8>>,
}

/// How many offers one other computer may have standing at once.
const STANDING_MOST: usize = 2;

impl State {
    /// Let go of offers past their time.
    fn let_old_offers_go(&mut self, now: u64) {
        self.away.retain(|_, a| now.saturating_sub(a.made) < TICKET_FOR_MS);
    }
}

/// The bytes of one file of an offer, by its name.
fn file_of<'a>(a: &'a Away, name: &str) -> Option<&'a [u8]> {
    if name == work::BUNDLE {
        return a.bundle.as_deref();
    }
    a.files.iter().find(|(n, _)| n == name).map(|(_, b)| b.as_slice())
}

/// What is said of each file of an offer.
fn packed(files: &[(String, Vec<u8>)]) -> Vec<Packed> {
    files.iter().map(|(name, bytes)| Packed::of(name, bytes)).collect()
}

/// The settings a session runs with, as the wire says them and as a launcher here reads them.
fn ran_said(ran: &crate::adapters::Ran) -> moving::Ran {
    let one = |s: &crate::adapters::Said| match s {
        crate::adapters::Said::Is(v) => moving::Setting::Is(v.clone()),
        crate::adapters::Said::Unset => moving::Setting::Unset,
        crate::adapters::Said::Unsaid => moving::Setting::Unsaid,
        crate::adapters::Said::Unlisted => moving::Setting::Unlisted,
    };
    moving::Ran { model: one(&ran.model), effort: one(&ran.effort), mode: one(&ran.mode) }
}

fn ran_read(ran: &moving::Ran) -> crate::adapters::Ran {
    let one = |s: &moving::Setting| match s {
        moving::Setting::Is(v) => crate::adapters::Said::Is(v.clone()),
        moving::Setting::Unset => crate::adapters::Said::Unset,
        moving::Setting::Unsaid => crate::adapters::Said::Unsaid,
        moving::Setting::Unlisted => crate::adapters::Said::Unlisted,
    };
    crate::adapters::Ran { model: one(&ran.model), effort: one(&ran.effort), mode: one(&ran.mode) }
}

#[cfg(test)]
mod tests;
