//! What a copy of the catalogue that was looked at is worth saying. Keeping one and fetching a newer one are
//! `airband_io::catalog`'s: core touches neither the disk nor the network.
use super::*;

/// The name a copy of the catalogue is kept under, by the form of the document.
pub const KEPT: &str = "catalog.json";

/// Something worth a line in a log about a copy of the catalogue that was just looked at.
#[derive(Debug, Clone, PartialEq)]
pub enum News {
    /// The copy was not taken, and this is worth knowing.
    Note(Note),
    /// The copy taken (this rev) holds rows this build does not use.
    LeftOut { rev: u64, rows: Vec<LeftOut> },
    /// The copy taken holds offers this program has no code for, by provider and interface.
    ForANewerBuild { rev: u64, offers: Vec<(String, String)> },
}

impl std::fmt::Display for News {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            News::Note(n) => write!(f, "catalog: {n}"),
            News::LeftOut { rev, rows } => {
                let rows: Vec<String> = rows.iter().map(LeftOut::to_string).collect();
                write!(f, "catalog rev {rev}: left out {} rows this build cannot read ({})", rows.len(), rows.join("; "))
            }
            News::ForANewerBuild { rev, offers } => {
                let offers: Vec<String> = offers.iter().map(|(p, by)| format!("{p} by \"{by}\"")).collect();
                write!(f, "catalog rev {rev}: {} offers are for a newer build and are not offered here ({})", offers.len(), offers.join(", "))
            }
        }
    }
}

/// What to write in a log about a copy of the catalogue that was just looked at: what it holds that this
/// build cannot use, so an offer that vanished is never a mystery. `speaks` says whether this program has the
/// code for an offer.
pub fn news(taken: &Taken, speaks: &dyn Fn(&crate::providers::Offer) -> bool) -> Vec<News> {
    let mut lines: Vec<News> = taken.note.iter().copied().map(News::Note).collect();
    if taken.newer {
        let now = current();
        let unspoken: Vec<(String, String)> = now.providers.iter().flat_map(|p| p.offers.iter().filter(|o| !speaks(o)).map(move |o| (p.id.clone(), o.by.interface.clone()))).collect();
        if !taken.left_out.is_empty() {
            lines.push(News::LeftOut { rev: now.rev, rows: taken.left_out.clone() });
        }
        if !unspoken.is_empty() {
            lines.push(News::ForANewerBuild { rev: now.rev, offers: unspoken });
        }
    }
    lines
}
