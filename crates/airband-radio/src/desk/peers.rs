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

impl Desk {
    /// Whether agents on his computers can message each other. On by default unless turned off.
    pub(crate) fn peers_on(&self) -> bool {
        self.shared.state.lock().unwrap().intents.now.peers.as_ref().is_none_or(|i| i.wanted)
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
    /// Whether every request for leave is allowed by itself on his computers. Off until he turns it on.
    pub(crate) fn approve_all_on(&self) -> bool {
        self.shared.state.lock().unwrap().intents.now.approve_all.as_ref().is_some_and(|i| i.wanted)
    }
    /// Whether every question an agent asks him is left to that agent. Off until he turns it on.
    pub(crate) fn your_call_all_on(&self) -> bool {
        self.shared.state.lock().unwrap().intents.now.your_call_all.as_ref().is_some_and(|i| i.wanted)
    }
    /// Whether his computers switch accounts automatically and resume on a usage limit. Off until he turns it on.
    pub(crate) fn auto_switch_accounts_on(&self) -> bool {
        self.shared.state.lock().unwrap().intents.now.auto_switch_accounts.as_ref().is_some_and(|i| i.wanted)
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

    /// Allow every request for leave by itself on all his computers, or go back to being asked (experimental).
    /// Every computer is told, now and whenever one is reached: on, each answers what offers Allow with Allow
    /// as it comes, and what already waits. A computer whose airband is older than the switch goes on asking.
    pub fn set_approve_all(&self, on: bool) {
        self.want(|i| i.want_approve_all(on));
    }

    /// Leave every question an agent asks him to that agent, on all his computers, or go back to being asked
    /// (experimental). Every computer is told, now and whenever one is reached: on, each answers a question as
    /// his YOLO button does, as it comes, and those that already wait. A request for leave is not a question.
    pub fn set_your_call_all(&self, on: bool) {
        self.want(|i| i.want_your_call_all(on));
    }

    /// Switch to another saved account and resume held agents when a usage limit is hit, on all his computers,
    /// or leave account switching manual (experimental). Every computer is told, now and whenever one is
    /// reached. Each computer deduplicates switches per provider so concurrent agents switch once.
    pub fn set_auto_switch_accounts(&self, on: bool) {
        self.want(|i| i.want_auto_switch_accounts(on));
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
    if let Some((rev, on)) = owed(shared, IntentKind::ApproveAll, station, epoch, |i| &i.approve_all) {
        let reach = Reach::of(radio.peer(&Change::Approves { on }));
        settle(shared, IntentKind::ApproveAll, station, rev, |i| &mut i.approve_all, &reach);
    }
    if let Some((rev, on)) = owed(shared, IntentKind::YourCallAll, station, epoch, |i| &i.your_call_all) {
        let reach = Reach::of(radio.peer(&Change::YourCalls { on }));
        settle(shared, IntentKind::YourCallAll, station, rev, |i| &mut i.your_call_all, &reach);
    }
    if let Some((rev, on)) = owed(shared, IntentKind::AutoSwitchAccounts, station, epoch, |i| &i.auto_switch_accounts) {
        let reach = Reach::of(radio.peer(&Change::AutoSwitchAccounts { on }));
        settle(shared, IntentKind::AutoSwitchAccounts, station, rev, |i| &mut i.auto_switch_accounts, &reach);
    }
    introduce_owed(shared, station);
}

/// Introduce this computer to each other computer of his that has messages between computers on (or at default
/// on), and that this phone has not introduced it to since it opened.
fn introduce_owed(shared: &Arc<Shared>, station: &StationId) {
    let (default_on, others): (bool, Vec<(StationId, Side, Side)>) = {
        let state = shared.state.lock().unwrap();
        let default_on = state.intents.now.peers.is_none();
        if let Some(intent) = state.intents.now.peers.as_ref() && !intent.wanted {
            return;
        }
        let has = |s: &StationId| match state.intents.now.peers.as_ref() {
            None => true,
            Some(intent) => matches!(intent.per.get(s), Some(intents::Delivery::Done)),
        };
        let Some(this) = state.computers.iter().find(|c| c.id() == *station && c.online && has(station)) else { return };
        let others = state.computers.iter()
            .filter(|c| c.id() != *station && c.online && has(&c.id()))
            .filter(|c| !state.intents.now.introduced.contains(&pair_of(station, &c.id())))
            .map(|c| (c.id(), Side { radio: this.radio.clone(), name: state.computer_name(station) }, Side { radio: c.radio.clone(), name: state.computer_name(&c.id()) }))
            .collect();
        (default_on, others)
    };
    for (other, a, b) in others {
        let pair = pair_of(station, &other);
        // marked first, so two rounds never introduce the same two at once; let go again when it did not happen
        if !mark(shared, |i| i.introduced.insert(pair.clone())) {
            continue;
        }
        if default_on {
            // an older tower still defaults peers_on to false until told on
            a.radio.peer(&Change::Switch { on: true }).ok();
            b.radio.peer(&Change::Switch { on: true }).ok();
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
