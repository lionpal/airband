//! The tower's side of `airband.relay/1`: for each paired radio, hold a channel open on the relay, pull that
//! radio's sealed requests, run them exactly as if they had arrived on the local port, and seal the answers.
//!
//! The tower only ever calls out, so it works behind any router with no port opened. The relay sees sealed
//! bytes; a request that does not open with a paired radio's key, is not fresh, or was already answered is
//! dropped here.
//!
//! Another of his computers that his phone introduced is served the same way, on the channel toward this one
//! ([`Wanted::Peer`]): its requests are opened with the pair's key and go to the peer routes alone
//! (`tower::peers::inbound`), never to this router.
//!
//! - `said`: what the relay's statuses say, and closing a channel (`airband unpair`)
//! - `sealed`: the route a radio on his own network reaches the tower by, sealed as through the relay
//! - `links`: the watcher that starts and stops a link for each pairing
//! - `pull`: one link's pull loop
//! - `answer`: running a request and sealing its answer
mod answer;
mod links;
mod pull;
mod said;
mod sealed;
pub(super) use links::Links;
pub(crate) use said::{RelaySaid, close_channel};
pub(crate) use sealed::{at_this_computer, on_a_network};

use super::App;
use crate::config::PairedRadio;
use airband_core::relay::Keys;
use axum::Router;
use airband_core::relay::Pulling;
use pull::Turn;
use std::collections::HashMap;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;
use tokio::runtime::Handle;

/// How long a pull has to be answered: longer than the relay holds one open ([`airband_core::HOLD`]), so one
/// held to the end is never given up on.
const PULL_WITHIN: Duration = Duration::from_secs(40);
/// How long the relay has to take an answer.
const REPLY_WITHIN: Duration = Duration::from_secs(15);

/// Why a link's serving thread ended. One the relay keeps closed, or a pairing undone, is not started again
/// while the same pairing is wanted: only a new pairing (a new secret, so a new channel) opens one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Ended {
    /// Told to stop: the pairing or the relay address changed.
    Stopped,
    /// The relay keeps this channel closed for good.
    Closed,
    /// The settings no longer hold this pairing.
    Unpaired,
}

/// What a link serves: a paired radio, or the channel toward this computer of another of his.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub(in crate::tower) enum Wanted {
    Radio(PairedRadio),
    Peer(crate::config::Peer),
}

impl Wanted {
    /// Its channel's keys: a radio's pairing, or the pair's channel toward this computer.
    fn keys(&self) -> Result<Keys, String> {
        match self {
            Wanted::Radio(p) => Keys::derive(&p.secret),
            Wanted::Peer(p) => Keys::derive_peer(&p.secret, p.side),
        }
    }
    pub(in crate::tower) fn channel(&self) -> Option<String> {
        self.keys().ok().map(|k| k.channel)
    }
}

/// Who a link's requests come from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::tower) enum Who {
    Radio,
    /// Another of his computers, by the pair's name.
    Peer(String),
}

/// Every pairing being served, by its channel: a request that comes straight to the tower is answered by the
/// same code, with the same key, as one pulled from the relay. One for each tower, on its [`App`]. Each use is
/// one change to the map, so a holder that panicked left nothing half done in it.
#[derive(Default)]
pub(crate) struct Served(Mutex<HashMap<String, Serve>>);

impl Served {
    fn map(&self) -> std::sync::MutexGuard<'_, HashMap<String, Serve>> {
        crate::lock::held(&self.0)
    }
    fn get(&self, channel: &str) -> Option<Serve> {
        self.map().get(channel).cloned()
    }
    fn insert(&self, channel: String, serve: Serve) {
        self.map().insert(channel, serve);
    }
    /// A pairing no longer served: its straight route goes with it.
    fn forget(&self, wanted: &Wanted) {
        if let Some(channel) = wanted.channel() {
            self.map().remove(&channel);
        }
    }
    #[cfg(test)]
    fn is_empty(&self) -> bool {
        self.map().is_empty()
    }
}

/// A linked computer's channel toward this one served on this tower's addresses on his networks, as it is once
/// the tower serves it: for a test that reaches it straight, with no relay.
#[cfg(test)]
pub(in crate::tower) fn serve_straight(app: &Arc<App>, peer: &crate::config::Peer) {
    let serve = Serve::new(app, None, &Wanted::Peer(peer.clone()), crate::tower::http::router(app.clone()), Handle::current()).unwrap();
    app.served.insert(serve.keys.channel.clone(), serve);
}

#[derive(Clone)]
struct Serve {
    app: Arc<App>,
    /// The relay this pairing is also reached through, when there is one.
    relay: Option<String>,
    /// What the log calls its radio ([`radio_tag`](super::radio_tag)).
    tag: String,
    keys: Keys,
    who: Who,
    router: Router,
    handle: Handle,
    stop: Arc<AtomicBool>,
    /// The HTTP client pulls and openings go through: a pull is held up to 25 s.
    pulls: airband_io::http::Client,
    /// The HTTP client answers go back through.
    replies: airband_io::http::Client,
    /// The last answer sent did not reach the relay: said in the log once, until one does.
    replies_failing: Arc<AtomicBool>,
    /// What the next pull says ([`Pulling`]): what the last one got, and the kept message being answered for. An
    /// answer to a kept message that does not reach the relay is not sent again from here: the work on it ends,
    /// the next pull stops naming it, and the relay, which still keeps it, hands it over again.
    pulling: Arc<Mutex<Pulling>>,
    /// Where pulls' outcomes, and word that a kept message was let go, reach the pull loop.
    turns: mpsc::Sender<Turn>,
    inbox: Arc<Mutex<mpsc::Receiver<Turn>>>,
}

impl Serve {
    /// The link for one pairing, pulling under this computer's kept id. Why it cannot be served, when it cannot.
    fn new(app: &Arc<App>, relay: Option<String>, wanted: &Wanted, router: Router, handle: Handle) -> Result<Serve, String> {
        let keys = wanted.keys().map_err(|e| format!("its key is unusable ({e})"))?;
        let (who, tag) = match wanted {
            Wanted::Radio(_) => (Who::Radio, super::radio_tag(&keys.channel)),
            Wanted::Peer(p) => (Who::Peer(p.pair()), super::peers::tag(&p.pair())),
        };
        let tower = app.store.tower_id(&crate::vault::machine_digest()).map_err(|e| format!("the id this computer pulls under could not be read ({e})"))?;
        let (turns, inbox) = mpsc::channel();
        Ok(Serve {
            app: app.clone(),
            relay,
            tag,
            keys,
            who,
            router,
            handle,
            stop: Arc::new(AtomicBool::new(false)),
            pulls: airband_io::http::Client::new(PULL_WITHIN),
            replies: airband_io::http::Client::new(REPLY_WITHIN),
            replies_failing: Arc::new(AtomicBool::new(false)),
            pulling: Arc::new(Mutex::new(Pulling::of_tower(tower))),
            turns,
            inbox: Arc::new(Mutex::new(inbox)),
        })
    }

    /// Whether the settings now still hold this pairing, read again from the file when it has changed. A peer's
    /// channel is held while the pair is and messages between his computers are on here.
    fn still_paired(&self) -> bool {
        let cfg = self.app.cfg();
        match &self.who {
            Who::Radio => cfg.pairings.iter().any(|p| super::push::channel_of(p).as_ref() == Some(&self.keys.channel)),
            Who::Peer(pair) => cfg.peers_on && cfg.peers.iter().any(|p| &p.pair() == pair),
        }
    }
}

#[cfg(test)]
mod tests;
