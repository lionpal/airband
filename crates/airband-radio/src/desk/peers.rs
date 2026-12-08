//! His computers introduced to each other, so an agent on one can ask an agent on another (`airband.peer/1`):
//! an experimental feature, off until he turns it on in Settings, under Experimental. Turning it on is told to
//! every computer like his other settings ([`intents`]), and it is also what lets the phone introduce them. The
//! phone is where every computer is paired, so it is what vouches for each to the other: for two that have it on,
//! it makes a secret for those two alone and gives it to each over the sealed channel it already has with that
//! computer. The secret is never shown, logged or kept on the phone. The threads between them are shown in a
//! later version.
use super::fanout::Reach;
use super::intents::Intents;
use super::tell::{owed, settle};
use super::*;
use airband_core::peer::Change;

/// How a tower (0.9.40 on) begins its refusal to turn agent teams off while agents are on.
const ENGINE_STAYS_ON: &str = "Agent teams stay on";

impl Desk {
    /// Whether agents on his computers can message each other. Off until he turns it on.
    pub(crate) fn peers_on(&self) -> bool {
        self.shared.state.lock().unwrap().intents.now.peers.as_ref().is_some_and(|i| i.wanted)
    }
    /// Whether an agent can have one started on another of his computers without asking him. Off until he turns
    /// it on.
    pub(crate) fn peers_start_on(&self) -> bool {
        self.shared.state.lock().unwrap().intents.now.peers_start.as_ref().is_some_and(|i| i.wanted)
    }
    /// Whether his computers can take sessions from each other. Off until he turns it on.
    pub(crate) fn peers_move_on(&self) -> bool {
        self.shared.state.lock().unwrap().intents.now.peers_move.as_ref().is_some_and(|i| i.wanted)
    }
    /// Whether agent teams run: as he last set it here, or on, when any computer he can reach says they run
    /// there (turned on there, with `airband engine on`).
    pub(crate) fn engine_on(&self) -> bool {
        let state = self.shared.state.lock().unwrap();
        state.intents.now.engine.as_ref().is_some_and(|i| i.wanted) || state.computers.iter().any(|c| c.online && c.engine_on)
    }
}

#[uniffi::export]
impl Desk {
    /// Let agents on his computers message each other, or stop them (experimental). Every computer is told, now
    /// and whenever one is reached; on, each two that have it on are introduced. Off, the computers close what
    /// is open between them.
    pub fn set_peers(&self, on: bool) {
        // off, the computers let go of each other: turned on again, each two are introduced afresh
        self.want(|i| {
            let changed = i.want_peers(on);
            if !on {
                i.introduced.clear();
            }
            changed
        });
    }

    /// Let an agent on one of his computers have one started on another without asking him first, or ask him
    /// again each time (experimental). Every computer is told, now and whenever one is reached; a line in his chat
    /// still says each time one is started, and the hop and rate limits still hold.
    pub fn set_peers_start(&self, on: bool) {
        self.want(|i| i.want_peers_start(on));
    }

    /// Let his computers take sessions from each other, or stop them (experimental): one asked for on another
    /// (`airband move`) carries on there and ends where it was. Every computer is told, now and whenever one is
    /// reached; a computer that is off gives none away.
    pub fn set_peers_move(&self, on: bool) {
        self.want(|i| i.want_peers_move(on));
    }

    /// Run agent teams on his computers, or stop them (experimental): the engine that runs the agents defined in
    /// memory. Every computer is told, now and whenever one is reached; on turns on messages between computers
    /// there too, which they stand on, and so here as well. Off is asked of each computer he reaches first: one
    /// with agents still on refuses (0.9.40 on), naming them, and then nothing is changed and he is told why.
    /// Blocks when turning off: call it off the main thread.
    pub fn set_engine(&self, on: bool) -> Result<(), RadioError> {
        if !on {
            let radios: Vec<Arc<Radio>> = self.shared.state.lock().unwrap().computers.iter().filter(|c| c.online).map(|c| c.radio.clone()).collect();
            for radio in radios {
                if let Err(RadioError::Told { reason }) = radio.peer(&Change::Engine { on: false })
                    && reason.starts_with(ENGINE_STAYS_ON)
                {
                    return Err(RadioError::Told { reason });
                }
            }
        }
        self.want(|i| {
            let changed = i.want_engine(on);
            if on { i.want_peers(true) || changed } else { changed }
        });
        Ok(())
    }
}

/// Tell one computer whether his computers can message each other, if it has not taken it yet; on, introduce
/// it to each other computer that has.
pub(super) fn tell_peers(shared: &Arc<Shared>, radio: &Arc<Radio>, station: &StationId, epoch: u64) {
    if let Some((rev, on)) = owed(shared, IntentKind::Peers, station, epoch, |i| &i.peers) {
        let reach = Reach::of(radio.peer(&Change::Switch { on }));
        settle(shared, IntentKind::Peers, station, rev, |i| &mut i.peers, &reach);
    }
    if let Some((rev, on)) = owed(shared, IntentKind::PeersStart, station, epoch, |i| &i.peers_start) {
        let reach = Reach::of(radio.peer(&Change::Starts { on }));
        settle(shared, IntentKind::PeersStart, station, rev, |i| &mut i.peers_start, &reach);
    }
    if let Some((rev, on)) = owed(shared, IntentKind::PeersMove, station, epoch, |i| &i.peers_move) {
        let reach = Reach::of(radio.peer(&Change::Moves { on }));
        settle(shared, IntentKind::PeersMove, station, rev, |i| &mut i.peers_move, &reach);
    }
    if let Some((rev, on)) = owed(shared, IntentKind::Engine, station, epoch, |i| &i.engine) {
        let reach = Reach::of(radio.peer(&Change::Engine { on }));
        settle(shared, IntentKind::Engine, station, rev, |i| &mut i.engine, &reach);
    }
    introduce_owed(shared, station);
}

/// Introduce this computer to each other computer of his that has messages between computers on, as this one
/// does, and that this phone has not introduced it to since it opened.
fn introduce_owed(shared: &Arc<Shared>, station: &StationId) {
    let others: Vec<(StationId, Side, Side)> = {
        let state = shared.state.lock().unwrap();
        let Some(intent) = state.intents.now.peers.as_ref().filter(|i| i.wanted) else { return };
        let has = |s: &StationId| matches!(intent.per.get(s), Some(intents::Delivery::Done));
        let Some(this) = state.computers.iter().find(|c| c.id() == *station && c.online && has(station)) else { return };
        state.computers.iter()
            .filter(|c| c.id() != *station && c.online && has(&c.id()))
            .filter(|c| !state.intents.now.introduced.contains(&pair_of(station, &c.id())))
            .map(|c| (c.id(), Side { radio: this.radio.clone(), name: state.computer_name(station) }, Side { radio: c.radio.clone(), name: state.computer_name(&c.id()) }))
            .collect()
    };
    for (other, a, b) in others {
        let pair = pair_of(station, &other);
        // marked first, so two rounds never introduce the same two at once; let go again when it did not happen
        if !mark(shared, |i| i.introduced.insert(pair.clone())) {
            continue;
        }
        if introduce(&a, &b).is_err() {
            mark(shared, |i| i.introduced.remove(&pair));
        }
    }
}

/// Change which computers were introduced, kept as the intents are. Whether it changed.
fn mark(shared: &Shared, change: impl FnOnce(&mut Intents) -> bool) -> bool {
    let (changed, save) = shared.state.lock().unwrap().intents.change(change);
    if let Some(lost) = save.write(shared.chooser.kind()) {
        shared.host.note(lost, NoteLevel::Error);
    }
    changed
}

/// One of two computers being introduced: the connection to it, and what it is called.
struct Side {
    radio: Arc<Radio>,
    name: String,
}

/// Two computers, the lower id first.
fn pair_of(a: &StationId, b: &StationId) -> (StationId, StationId) {
    if a <= b { (a.clone(), b.clone()) } else { (b.clone(), a.clone()) }
}

/// Introduce two computers: one secret for the two alone, a side each. When the second does not take it, the
/// first is told to forget it, so neither keeps half a pair.
fn introduce(a: &Side, b: &Side) -> Result<(), RadioError> {
    let secret = airband_core::encode::random_hex(32);
    let (to_a, to_b) = airband_core::peer::introductions(&secret, (&a.name, a.radio.link.relay()), (&b.name, b.radio.link.relay()));
    a.radio.peer(&to_a)?;
    if let Err(e) = b.radio.peer(&to_b) {
        if let Some(pair) = airband_core::peer::pair_of(&secret) {
            a.radio.peer(&Change::Stop { pair }).ok();
        }
        return Err(e);
    }
    Ok(())
}
