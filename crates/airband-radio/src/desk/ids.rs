//! What a computer and a room are known by on this device.
use super::*;

/// What names a computer to this device, from its pairing link: nothing secret, the same every time. One
/// computer paired by two links (through the relay, and straight on its network, made at once with one
/// secret) is two entries in his list, each reconnected and sent to on its own: the two never share a name.
fn station_key(link: &str) -> Option<String> {
    match Pairing::parse(link).ok()? {
        Pairing::Relay { secret, .. } => Keys::derive(&secret).ok().map(|k| k.channel),
        Pairing::Near { secret, .. } => Keys::derive(&secret).ok().map(|k| format!("near-{}", k.channel)),
        Pairing::Direct { .. } => None,
    }
}
/// What a computer is known by in the rooms of his screen: its relay channel (what a notification from it
/// names), the same marked as reached on its network for a link straight to it, or for a plain direct
/// pairing, a hash of its link (the link holds a token, and a room's id is kept on disk).
///
/// Worked out once for each link and kept: it is asked for with every line of the chat each time the screens
/// are drawn, and working it out derives keys from the link's secret. Worked out each time, a chat of a few
/// hundred lines on several computers took the better part of a second, with the desk's state held throughout.
pub(crate) fn station_id(link: &str) -> StationId {
    static KNOWN: std::sync::OnceLock<Mutex<HashMap<String, StationId>>> = std::sync::OnceLock::new();
    let known = KNOWN.get_or_init(Default::default);
    if let Some(id) = known.lock().unwrap_or_else(|e| e.into_inner()).get(link) {
        return id.clone();
    }
    let id = StationId::new(station_key(link).unwrap_or_else(|| airband_core::relay::token_hash(link)));
    known.lock().unwrap_or_else(|e| e.into_inner()).insert(link.to_string(), id.clone());
    id
}
/// How a computer came to be in his list.
#[derive(Clone)]
pub(crate) enum Origin {
    /// He paired it, with this link.
    Paired(String),
    /// It is the pretend one he is trying the app with.
    Demo(Arc<crate::demo::DemoTower>),
}
impl Origin {
    pub(crate) fn id(&self) -> StationId {
        match self {
            Origin::Paired(link) => station_id(link),
            Origin::Demo(_) => StationId::new(crate::demo::STATION),
        }
    }
    /// It is a computer of his: what he chooses on this device (what reads, his ears and voice, writing for his
    /// phone) is told to it and taken from it, and it counts among his computers. The demo's is no computer of
    /// his: it is told nothing about this device, and otherwise answered and followed as any other.
    pub(crate) fn his(&self) -> bool {
        match self {
            Origin::Paired(_) => true,
            Origin::Demo(_) => false,
        }
    }
    /// The link it is paired by. The demo has none.
    pub(crate) fn link(&self) -> Option<&str> {
        match self {
            Origin::Paired(link) => Some(link),
            Origin::Demo(_) => None,
        }
    }
}
/// A room on his screen: one team on one computer, as one id. Only ever compared whole.
pub(crate) fn room_id(station: &StationId, team: &str) -> String {
    if team.is_empty() { String::new() } else { format!("{station}/{team}") }
}
/// The room of a team of one computer: its project's when the computer said which that is (`keys`, by team id),
/// the same on every computer, else [`room_id`]. A project's room id has a character no station id has, so the
/// two are never one.
pub(crate) fn room_of(station: &StationId, team: &str, keys: &std::collections::HashMap<String, airband_core::routing::TeamKey>) -> String {
    match keys.get(team) {
        Some(key) if !team.is_empty() => format!("team:{}", key.line()),
        _ => room_id(station, team),
    }
}
/// A short name that is the same every launch for the same bytes: not a secret and not a check, only a name.
/// `from` is where it starts; each use keeps its own, so the names already on his phone stay the same.
pub(crate) fn same_name(from: u64, bytes: &[u8]) -> String {
    let h = bytes.iter().fold(from, |h, b| (h ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3));
    format!("{h:x}")
}
/// A folder name that is the same every launch for the same link.
pub(super) fn folder(link: &str) -> String {
    same_name(1469598103934665603, link.as_bytes())
}
