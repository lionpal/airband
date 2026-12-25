//! Reaching the tower: straight to it, or sealed through a relay. Everything above this module makes
//! requests of the radio protocol, each one an [`Endpoint`] of core's, and does not know which way they
//! travel. A new transport is a new [`Route`].
use super::*;

mod errors;
mod trail;
pub(crate) use errors::*;
pub(crate) use trail::*;

/// The tower holds `GET /next` open for 25 seconds; anything past this means the connection is dead.
pub(crate) const POLL_TIMEOUT: Duration = Duration::from_secs(50);

/// How long something he said is given to reach the tower straight, on his own network, before it is sent
/// through the relay as well: a tower in the room has taken it well before this.
pub(crate) const SAID_HEAD_START: Duration = Duration::from_millis(250);
/// The same, at an address of his computer's that answered the request before this one: it is there, so the
/// relay is left out unless it fails or takes this long. An address he has left behind refuses or times out
/// well before this (the connection is given 700 ms), and the relay is asked at once then.
pub(crate) const SAID_HEAD_START_KNOWN: Duration = Duration::from_secs(2);

use airband_core::radio::wire::{self, Endpoint, Nothing, Refusal, at};
use airband_core::relay::Route as RelayRoute;
use crate::net::Ask;

/// The way to the tower: straight there, or sealed through a relay. Nothing above this knows which.
pub(crate) enum Route {
    Direct { url: String, auth: String, radio: String },
    Relay { relay: String, keys: Keys },
    /// Sealed like the relay's, with no relay: only ever straight to the tower's own addresses.
    Near { keys: Keys },
    /// Through something in place of the network ([`Transport`]): the demo's own computer, or a scripted tower in
    /// tests. Nothing asked this way leaves the app.
    Through(Arc<dyn Transport>),
}

/// One request of the radio protocol as a [`Transport`] is given it: its endpoint, and each of its parts as JSON.
pub(crate) struct Asked<'a> {
    pub(crate) method: Method,
    /// The endpoint's path, with nothing filled in ([`Endpoint::PATH`]).
    pub(crate) endpoint: &'static str,
    /// The one thing it names, when the endpoint names one.
    pub(crate) id: Option<&'a str>,
    pub(crate) query: Value,
    pub(crate) body: Value,
    /// The version of the radio protocol it is asked in ([`Link::speaks`]).
    pub(crate) speaks: u32,
}

/// What carries one request of the radio protocol to a tower and its answer back, in place of the network: the
/// tower's status and what it answered.
pub(crate) trait Transport: Send + Sync {
    fn exchange(&self, asked: Asked) -> Result<(u16, Value), LinkError>;
}

/// Which way a request was tried.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, serde::Serialize, serde::Deserialize)]
pub(crate) enum Way {
    /// Through the relay.
    Relay,
    /// Straight to his computer, at its own address on the network the radio is on.
    Near,
    /// Left with the relay for a computer that is away.
    Kept,
    /// To a tower this radio is paired with directly, with no relay.
    Paired,
}

/// What he is told when what he said was left with the relay for a computer that is away.
pub(crate) const AWAY: &str = "Your computer is away. It gets this when it is back.";

/// What came of one try at sending something he said.
#[derive(Debug)]
pub(crate) enum Sent {
    /// His computer has it and is working out what to do with it. What comes of it arrives in the feed.
    Taken,
    /// His computer had it already, and this is what came of it.
    Answered(Reply),
    /// The relay is keeping it for his computer: because the computer is `away`, or because the relay is still
    /// handing it earlier words of his and these wait their turn behind them.
    Left { away: bool },
}

impl Sent {
    /// The one line a terminal is told of it: the tower's answer, or that the relay keeps it for a computer
    /// that is away. Nothing while his computer is still working on it.
    pub(crate) fn said(self) -> String {
        match self {
            Sent::Answered(reply) => reply.say,
            Sent::Left { away: true } => AWAY.into(),
            Sent::Left { away: false } | Sent::Taken => String::new(),
        }
    }
}

/// The tower's own addresses, for reaching it without the relay when the radio is on its network.
#[derive(Default)]
struct Direct {
    /// What the tower last said it can be reached at.
    addrs: Vec<String>,
    /// The one that last worked.
    good: Option<String>,
    /// None of them answered: not tried again before this.
    rest_until: Option<std::time::Instant>,
    /// They are being tried now, none having answered yet: another request goes by the relay meanwhile.
    trying: bool,
}

/// Which of the tower's own addresses to try for one request.
enum Tries {
    /// The one that last answered.
    Known(String),
    /// Each of them, in order, none having answered yet.
    Untried(Vec<String>),
}

/// What the trail calls a request to this endpoint: its method and its path, with nothing filled in.
pub(crate) fn what_of<E: Endpoint>() -> String {
    format!("{} {}", E::METHOD, E::PATH)
}

/// One request as it is sealed for the tower, whichever way it goes: each try is sealed afresh, under an id of
/// its own, saying where this radio stood when it was made.
#[derive(Clone)]
struct Sealing {
    method: Method,
    path: String,
    /// What the trail calls it: the method and the endpoint's path, with nothing filled in.
    what: String,
    body: Value,
    presence: airband_core::radio::Presence,
    /// Something he said, which keeps its place behind what the relay holds.
    ordered: bool,
    /// The version of the radio protocol it is asked in.
    speaks: u32,
}

impl Sealing {
    fn call(&self) -> Call {
        Call { t: now_ms(), id: random_hex(12), method: self.method, path: self.path.clone(), body: self.body.clone(), schema: airband_core::radio::SPEAKS.at(self.speaks), presence: self.presence }
    }
}

/// The version of the radio protocol spoken with one tower, and since when.
struct Agreed {
    version: u32,
    since: std::time::Instant,
}

/// Asking the tower straight, at its own addresses: what that takes, apart from the link, so it can be done on
/// a thread of its own.
#[derive(Clone)]
struct Straight {
    near: crate::net::Client,
    direct: Arc<Mutex<Direct>>,
    trail: Arc<Trail>,
    /// There is a relay to fall back on.
    relayed: bool,
}

impl Straight {
    /// Try these addresses in turn until one answers. The one that does is tried first from now on. When none
    /// does and there is a relay to fall back on, they are left alone for a while, so the relay is not kept
    /// waiting behind a dead address each time; with none they are the only way.
    fn attempt(&self, tries: Vec<String>, keys: &Keys, asked: &Sealing, steps: &mut Vec<Step>) -> Result<(u16, Value), LinkError> {
        let mut last = LinkError::Unreachable(Way::Near);
        for addr in tries {
            let began = std::time::Instant::now();
            let call = asked.call();
            let sealed = keys.seal_call(&call);
            let got = match self.near.send(Ask::post(keys.straight(&addr)).bytes("application/octet-stream", sealed)) {
                Err(e) => Err(unsent(&e, Way::Near)),
                // only the tower can make an answer this key opens: anything else at that address is not it
                Ok(mut res) => match (res.status().as_u16() == 200).then(|| res.body_mut().read_to_vec().ok()).flatten().and_then(|bytes| keys.open_answer(&bytes, &call.id)) {
                    Some(answer) => Ok((answer.status, answer.body)),
                    None => Err(LinkError::Unreadable(Way::Near)),
                },
            };
            self.trail.note(steps, asked.ordered, began, &asked.what, Way::Near, got.as_ref().map(|(status, _)| *status).map_err(Clone::clone));
            match got {
                Ok(answer) => {
                    let mut d = self.direct.lock().unwrap();
                    d.trying = false;
                    // the tower may have given other addresses meanwhile: an old one is not kept as good
                    if d.addrs.contains(&addr) {
                        d.good = Some(addr);
                    }
                    return Ok(answer);
                }
                Err(e) => last = e,
            }
        }
        let mut d = self.direct.lock().unwrap();
        d.good = None;
        d.trying = false;
        d.rest_until = self.relayed.then(|| std::time::Instant::now() + Duration::from_secs(40));
        Err(last)
    }
}

/// Asking the tower through the relay: what that takes, apart from the link, so it can be done on a thread of
/// its own.
#[derive(Clone)]
struct ByRelay {
    agent: crate::net::Client,
    relay: String,
    keys: Keys,
    /// The relay has passed on a request of this phone's ([`Link::relay_knew`]).
    knew: Arc<AtomicBool>,
    trail: Arc<Trail>,
}

impl ByRelay {
    fn attempt(&self, asked: &Sealing, steps: &mut Vec<Step>) -> Result<(u16, Value), LinkError> {
        let began = std::time::Instant::now();
        let call = asked.call();
        let sealed = self.keys.seal_call(&call);
        // the token shows the relay this is the channel's own radio: it takes nothing on the channel from anyone else
        let mut req = Ask::post(self.keys.to(&self.relay, RelayRoute::Call)).header("authorization", self.keys.as_radio());
        if asked.ordered {
            req = req.header(airband_core::relay::ORDERED_HEADER, "1");
        }
        let got = match self.agent.send(req.bytes("application/octet-stream", sealed)) {
            Err(e) => Err(unsent(&e, Way::Relay)),
            // anything but 200 is the relay speaking (tower offline, timed out, unknown channel), not the tower
            Ok(mut res) => {
                let bytes = res.body_mut().read_to_vec();
                match LinkError::relay_said_after(RelayRoute::Call, res.status().as_u16(), bytes.as_deref().unwrap_or_default(), self.knew.load(Ordering::SeqCst)) {
                    // an answer to some other request is not an answer to this one
                    Ok(()) => match bytes.ok().and_then(|bytes| self.keys.open_answer(&bytes, &call.id).inspect(|_| self.knew.store(true, Ordering::SeqCst))) {
                        Some(answer) => Ok((answer.status, answer.body)),
                        None => Err(LinkError::Unreadable(Way::Relay)),
                    },
                    Err(e) => Err(e),
                }
            }
        };
        self.trail.note(steps, asked.ordered, began, &asked.what, Way::Relay, got.as_ref().map(|(status, _)| *status).map_err(Clone::clone));
        got
    }
}

pub(crate) struct Link {
    route: Route,
    agent: crate::net::Client,
    /// For the tower's own addresses: quick to give up when it is not there.
    near: crate::net::Client,
    direct: Arc<Mutex<Direct>>,
    /// Every try that failed, every try at sending something he said, and the first that worked after one
    /// that did not: the last few hundred, for him to copy when something is wrong. Kept in a file of the
    /// app's own on this device, so it is still there after the app was closed, and sent nowhere.
    pub(crate) trail: Arc<Trail>,
    /// Where this radio stands, which every request says: on a call or not, showing the chat or not.
    presence: Mutex<airband_core::radio::Presence>,
    /// The relay still keeps something he said for his computer. While it does, what he says next goes by the
    /// relay, behind it; otherwise everything goes straight to his computer whenever it is on this network.
    kept_at_relay: std::sync::atomic::AtomicBool,
    /// What the tower was told that nobody waits to hear the answer to (he heard this, he saw that), and
    /// that did not get there: how many of each, since the app started.
    lost: Mutex<std::collections::BTreeMap<&'static str, u32>>,
    /// Things he said aloud whose outcome someone here is waiting for, by id, and the outcome once the feed
    /// has told it.
    awaited: Mutex<std::collections::HashMap<String, Option<Reply>>>,
    told: std::sync::Condvar,
    /// The relay has passed on a request of this phone's for this computer, in this launch or one before.
    relay_knew: Arc<AtomicBool>,
    /// The version of the radio protocol spoken with this tower ([`Link::speaks`]).
    agreed: Mutex<Agreed>,
}

/// What a failed send came to: nothing answered, or it took too long.
fn unsent(e: &crate::net::Error, way: Way) -> LinkError {
    match e {
        crate::net::Error::TimedOut => LinkError::TimedOut(way),
        _ => LinkError::Unreachable(way),
    }
}

pub(crate) use airband_core::clock::now_ms;

/// How a request is made of the tower.
pub(crate) use airband_core::radio::wire::Method;

impl Link {
    /// `radio` is this radio's own name for itself, the same every launch: the tower keeps each radio's place
    /// in a call by it. Through a relay the tower knows a radio by its pairing and this is not sent.
    /// `trail` is the computer's record of how requests went ([`Trail`]), the same for each of its links.
    pub(crate) fn new(pairing: Pairing, radio: &str, trail: Arc<Trail>) -> Result<Self, String> {
        let mut at = Vec::new();
        let route = match pairing {
            Pairing::Near { at: given, secret } => {
                at = given;
                Route::Near { keys: Keys::derive(&secret)? }
            }
            Pairing::Direct { url, token } => Route::Direct { url, auth: airband_core::token::as_bearer(&token), radio: radio.to_string() },
            Pairing::Relay { relay, secret } => Route::Relay { relay, keys: Keys::derive(&secret)? },
        };
        Ok(Link::over(route, at, trail))
    }

    fn over(route: Route, at: Vec<String>, trail: Arc<Trail>) -> Self {
        Link { route, agent: crate::net::Client::new(POLL_TIMEOUT), near: crate::net::Client::quick(POLL_TIMEOUT, Duration::from_millis(700)), direct: Arc::new(Mutex::new(Direct { addrs: at, ..Direct::default() })), trail, presence: Mutex::default(), kept_at_relay: Default::default(), lost: Mutex::default(), awaited: Mutex::default(), told: std::sync::Condvar::new(), relay_knew: Arc::default(), agreed: Mutex::new(Agreed { version: airband_core::radio::SPEAKS.newest, since: std::time::Instant::now() }) }
    }

    /// A link that reaches its tower through `transport` and nothing else: there is no pairing, and no network.
    pub(crate) fn through(transport: Arc<dyn Transport>, trail: Arc<Trail>) -> Self {
        Link::over(Route::Through(transport), Vec::new(), trail)
    }
    /// Nothing asked on this link goes over the network.
    #[cfg(test)]
    pub(crate) fn off_network(&self) -> bool {
        matches!(self.route, Route::Through(_))
    }

    /// The tower said where it can be reached without the relay. Anything new is tried at the next request.
    pub(crate) fn set_direct(&self, addrs: Vec<String>) {
        let mut d = self.direct.lock().unwrap();
        if d.addrs != addrs {
            *d = Direct { addrs, ..Direct::default() };
        }
    }

    /// Is the tower being reached straight, on its own network, and not through the relay?
    pub(crate) fn is_direct(&self) -> bool {
        matches!(self.route, Route::Direct { .. } | Route::Near { .. } | Route::Through(_)) || self.direct.lock().unwrap().good.is_some()
    }

    /// The tower's own addresses, as it last gave them.
    pub(crate) fn direct_addrs(&self) -> Vec<String> {
        self.direct.lock().unwrap().addrs.clone()
    }

    /// The version of the radio protocol spoken with this tower: the newest both read, as far as it has said.
    /// Every link starts at this radio's newest; a tower that refuses it ([`Refusal::OtherVersion`]) and reads an
    /// older one this radio also reads is spoken to in that one, and asked in the newest again a while later.
    pub(crate) fn speaks(&self) -> u32 {
        let mut agreed = self.agreed.lock().unwrap();
        let newest = airband_core::radio::SPEAKS.newest;
        if agreed.version != newest && agreed.since.elapsed() >= crate::retry::SPEAK_NEWEST_AGAIN {
            *agreed = Agreed { version: newest, since: std::time::Instant::now() };
        }
        agreed.version
    }
    /// From now on, speak `version` to this tower.
    fn agree(&self, version: u32) {
        *self.agreed.lock().unwrap() = Agreed { version, since: std::time::Instant::now() };
    }

    /// The tower has given addresses that have not been tried yet (or not lately), and none is being tried now:
    /// the next request finds out whether it is there.
    pub(crate) fn untried(&self) -> bool {
        let d = self.direct.lock().unwrap();
        d.good.is_none() && !d.trying && !d.addrs.is_empty() && d.rest_until.is_none_or(|t| std::time::Instant::now() >= t)
    }

    /// Which of the tower's own addresses to try now: the one that last answered, or each of them when none has
    /// yet (marked as being tried until that is known). Nothing when there are none, or for a while after none
    /// answered. While another request is trying them, nothing, unless this one goes by the relay at the same
    /// time (`alongside`): then it does not wait to hear how that went, and tries them too.
    fn tries(&self, alongside: bool) -> Option<Tries> {
        let mut d = self.direct.lock().unwrap();
        if d.addrs.is_empty() || d.rest_until.is_some_and(|t| std::time::Instant::now() < t) {
            return None;
        }
        match &d.good {
            Some(good) => Some(Tries::Known(good.clone())),
            None if d.trying && !alongside => None,
            None => {
                d.trying = true;
                Some(Tries::Untried(d.addrs.clone()))
            }
        }
    }

    /// Asking straight, apart from the link.
    fn straight_way(&self) -> Straight {
        Straight { near: self.near.clone(), direct: self.direct.clone(), trail: self.trail.clone(), relayed: matches!(self.route, Route::Relay { .. }) }
    }

    /// Write a step down ([`Trail::note`]).
    fn note(&self, steps: &mut Vec<Step>, ordered: bool, began: std::time::Instant, what: &str, way: Way, outcome: Result<u16, LinkError>) {
        self.trail.note(steps, ordered, began, what, way, outcome);
    }

    /// A request as it is sealed for the tower: made now, under an id of its own, saying where this radio
    /// stands.
    fn sealed_call(&self, method: Method, path: &str, body: Value) -> Call {
        Call { t: now_ms(), id: random_hex(12), method, path: path.into(), body, schema: airband_core::radio::SPEAKS.at(self.speaks()), presence: self.presence() }
    }

    /// Something worth a line in the trail that is not a step. Never anything he or an agent said.
    pub(crate) fn remark(&self, what: String) {
        self.trail.keep(Line::Remark { at: now_ms(), what });
    }

    /// The trail, oldest first, a line for each step.
    pub(crate) fn trail(&self) -> Vec<String> {
        self.lines().iter().map(Line::told).collect()
    }
    /// The trail as it is kept, oldest first.
    pub(crate) fn lines(&self) -> Vec<Line> {
        self.trail.lines.lock().unwrap().lines.iter().cloned().collect()
    }

    /// How the tower can be reached each way, from the last try each way since the app opened: through the relay
    /// (off when this pairing has none), and straight to it, at its own addresses or where it was paired; and
    /// the way the last request that worked went.
    pub(crate) fn reach(&self) -> (DeskPath, DeskPath, Option<DeskWay>) {
        let path = |step: Option<Step>| match step {
            Some(Step { outcome: Ok(_), .. }) => DeskPath::Working,
            Some(Step { outcome: Err(e), .. }) => DeskPath::Failed { why: e.said() },
            None => DeskPath::Untried,
        };
        let straight = match self.route {
            Route::Relay { .. } | Route::Near { .. } => Way::Near,
            Route::Direct { .. } | Route::Through(_) => Way::Paired,
        };
        let relay = if self.by_relay() { path(self.trail.latest(Way::Relay)) } else { DeskPath::Off };
        let near = if self.direct.lock().unwrap().trying { DeskPath::Trying } else { path(self.trail.latest(straight)) };
        let worked = |way: Way| self.trail.latest(way).filter(|s| s.outcome.is_ok()).map(|s| s.at);
        let now = match (worked(Way::Relay), worked(straight)) {
            (Some(relay), Some(near)) if relay > near => Some(DeskWay::Relay),
            (Some(_), None) => Some(DeskWay::Relay),
            (_, Some(_)) => Some(DeskWay::Near),
            (None, None) => None,
        };
        (relay, near, now)
    }

    /// Where this radio stands now. True when that is news.
    pub(crate) fn set_presence(&self, change: impl FnOnce(&mut airband_core::radio::Presence)) -> bool {
        let mut presence = self.presence.lock().unwrap();
        let was = *presence;
        change(&mut presence);
        *presence != was
    }
    pub(crate) fn presence(&self) -> airband_core::radio::Presence {
        *self.presence.lock().unwrap()
    }
    /// Say where this radio stands, with nothing else to ask.
    pub(crate) fn say_presence(&self) {
        self.tell::<at::Presence>(&self.presence());
    }

    /// Tell the tower something nobody here waits to hear the answer to. It is designed to be harmless when
    /// lost; one that did not get there is counted by its route, so the diagnostics say how often that happens.
    pub(crate) fn tell<E: Endpoint<Query = Nothing>>(&self, body: &E::Body) {
        if self.call::<E>(None, &Nothing {}, body).is_err() {
            *self.lost.lock().unwrap().entry(E::PATH).or_default() += 1;
        }
    }
    /// How many of each kind of thing told that way did not get there, since the app started, by its route.
    pub(crate) fn lost(&self) -> Vec<(&'static str, u32)> {
        self.lost.lock().unwrap().iter().map(|(what, n)| (*what, *n)).collect()
    }

    /// The feed told what came of something he said. Whoever is waiting for it here is given it.
    pub(crate) fn answered(&self, id: &str, reply: &Reply) {
        if let Some(slot) = self.awaited.lock().unwrap().get_mut(id) {
            *slot = Some(reply.clone());
            self.told.notify_all();
        }
    }
    /// Wait up to `at_most` for the feed to tell what came of an utterance someone here expects.
    fn await_answer(&self, id: &str, at_most: Duration) -> Option<Reply> {
        let awaited = self.awaited.lock().unwrap();
        let (mut awaited, _) = self.told.wait_timeout_while(awaited, at_most, |a| a.get(id).is_some_and(Option::is_none)).unwrap();
        awaited.get_mut(id).and_then(Option::take)
    }
    /// The relay this computer is reached through, when it is one: where it pulls, for another computer of his
    /// to reach it there too.
    pub(crate) fn relay(&self) -> Option<String> {
        match &self.route {
            Route::Relay { relay, .. } => Some(relay.clone()),
            _ => None,
        }
    }

    pub(crate) fn by_relay(&self) -> bool {
        matches!(self.route, Route::Relay { .. })
    }
    /// The way the last step of a request went; with none taken, the way this pairing reaches the tower.
    fn went(&self, steps: &[Step]) -> Way {
        steps.last().map_or(if self.by_relay() { Way::Relay } else { Way::Paired }, |s| s.way)
    }

    /// Make a request straight to the tower, sealed exactly as it would be for the relay. `None` when there is
    /// nothing to try ([`Link::tries`]).
    fn straight(&self, keys: &Keys, asked: &Sealing, steps: &mut Vec<Step>) -> Option<Result<(u16, Value), LinkError>> {
        let tries = match self.tries(false)? {
            Tries::Known(good) => vec![good],
            Tries::Untried(all) => all,
        };
        Some(self.straight_way().attempt(tries, keys, asked, steps))
    }

    /// A request sent both ways, straight at the tower's own addresses and through the relay, while whether it is
    /// on this network is not known, or when what is known may have changed (he may have left home): the first
    /// answer is taken, so he waits neither on an address nothing answers at nor on the relay when the tower is
    /// in the room. The relay is asked `head_start` after the tower's own addresses, or at once when none of
    /// them answers before that; with an answer straight in that time it is not asked at all. The way that loses
    /// still finishes, on its own, and what it found decides how the next request goes. When neither answers,
    /// what the relay said is why. Only for a request the tower can be handed twice: a question, or something he
    /// said, which the tower takes once by its id.
    fn race(&self, addrs: Vec<String>, keys: &Keys, relay: ByRelay, asked: &Sealing, head_start: Duration, steps: &mut Vec<Step>) -> Result<(u16, Value), LinkError> {
        let (tx, rx) = std::sync::mpsc::channel::<(Way, Result<(u16, Value), LinkError>, Vec<Step>)>();
        {
            let (tx, straight, keys, asked) = (tx.clone(), self.straight_way(), keys.clone(), asked.clone());
            thread::spawn(move || {
                let mut steps = Vec::new();
                let got = straight.attempt(addrs, &keys, &asked, &mut steps);
                tx.send((Way::Near, got, steps)).ok();
            });
        }
        let mut straight_failed = false;
        if !head_start.is_zero() {
            match rx.recv_timeout(head_start) {
                Ok((_, Ok(answer), tried)) => {
                    steps.extend(tried);
                    return Ok(answer);
                }
                Ok((_, Err(_), tried)) => {
                    steps.extend(tried);
                    straight_failed = true;
                }
                Err(_) => {}
            }
        }
        {
            let asked = asked.clone();
            thread::spawn(move || {
                let mut steps = Vec::new();
                let got = relay.attempt(&asked, &mut steps);
                tx.send((Way::Relay, got, steps)).ok();
            });
        }
        let mut failed = LinkError::Unreachable(Way::Relay);
        let mut waiting = if straight_failed { 1 } else { 2 };
        while waiting > 0 {
            let Ok((way, got, tried)) = rx.recv() else { break };
            waiting -= 1;
            steps.extend(tried);
            match got {
                Ok(answer) => return Ok(answer),
                Err(e) if way == Way::Relay => failed = e,
                Err(_) => {}
            }
        }
        Err(failed)
    }

    /// One request of the radio protocol ([`airband_core::radio::SCHEMA`]), by its endpoint: `id` fills the one
    /// part of the path that names something, when the endpoint has one. A 200 is read as the endpoint's
    /// answer; anything else the tower answers is its refusal ([`LinkError::Refused`]) or its own trouble.
    pub(crate) fn call<E: Endpoint>(&self, id: Option<&str>, query: &E::Query, body: &E::Body) -> Result<E::Answer, LinkError> {
        self.request_as::<E>(id, query, body, false, &mut Vec::new())
    }

    /// An answer from the tower, read: the endpoint's own on a 200, the refusal it carries otherwise.
    fn answer<A: serde::de::DeserializeOwned>(&self, (status, v): (u16, Value), steps: &[Step]) -> Result<A, LinkError> {
        match status {
            200 => serde_json::from_value(v).map_err(|_| LinkError::Unreadable(self.went(steps))),
            _ => Err(LinkError::refusal(status, v)),
        }
    }

    /// One request of the radio protocol, by its endpoint, whichever way it travels. `ordered`: this is
    /// something he said, which must reach the tower after anything of his the relay is still holding for it.
    /// The relay turns it back (`Behind`) while there is, and it is left with the relay too. `steps` is given
    /// each way it was tried and how that went.
    ///
    /// It is asked in the version spoken with this tower ([`Link::speaks`]). A tower that refuses that version and
    /// reads another this radio reads is spoken to in that one from now on, and asked again in it, once; one with
    /// no version in common is [`LinkError::NoCommonVersion`], which says which side is to be updated.
    fn request_as<E: Endpoint>(&self, id: Option<&str>, query: &E::Query, body: &E::Body, ordered: bool, steps: &mut Vec<Step>) -> Result<E::Answer, LinkError> {
        let used = self.speaks();
        let other = |e: &LinkError| match e {
            LinkError::Refused(Refusal::OtherVersion { speaks, reads, older }) => Some(wire::OtherVersion::agree(used, speaks, *reads, *older)),
            _ => None,
        };
        let got = self.request_in::<E>(used, id, query, body, ordered, steps);
        let again = match got.as_ref().err().and_then(other) {
            None => return got,
            Some(wire::OtherVersion::Update(older)) => return Err(LinkError::NoCommonVersion(older)),
            Some(wire::OtherVersion::Speak(version)) => version,
        };
        self.agree(again);
        self.remark(format!("this computer speaks version {again} of the radio protocol, and is asked in it"));
        match self.request_in::<E>(again, id, query, body, ordered, steps) {
            // it refused the version it said it reads: no third try
            Err(LinkError::Refused(Refusal::OtherVersion { older, .. })) => Err(LinkError::NoCommonVersion(older)),
            got => got,
        }
    }

    /// The same, in one version of the radio protocol.
    fn request_in<E: Endpoint>(&self, speaks: u32, id: Option<&str>, query: &E::Query, body: &E::Body, ordered: bool, steps: &mut Vec<Step>) -> Result<E::Answer, LinkError> {
        // a tower paired directly is asked the way every typed route of airband's is asked
        if let Route::Direct { url, auth, radio } = &self.route {
            return self.direct::<E>(speaks, url, auth, radio, id, query, body, ordered, steps);
        }
        if let Route::Through(transport) = &self.route {
            let began = std::time::Instant::now();
            let json = |v: serde_json::Result<Value>| v.expect("a request type writes as JSON");
            let got = transport.exchange(Asked { method: E::METHOD, endpoint: E::PATH, id, query: json(serde_json::to_value(query)), body: json(serde_json::to_value(body)), speaks });
            self.note(steps, ordered, began, &what_of::<E>(), Way::Paired, got.as_ref().map(|(status, _)| *status).map_err(Clone::clone));
            return self.answer(got?, steps);
        }
        let path = wire::address::<E>(id, query);
        let body = E::METHOD.sends_body().then(|| serde_json::to_value(body).expect("a request type writes as JSON"));
        // the trail names the endpoint, never the ids in its path: a message's or a picture's id is his
        let got = self.sealed(speaks, E::METHOD, &path, &what_of::<E>(), body, ordered, steps)?;
        self.answer(got, steps)
    }

    /// The same, to a tower paired directly, with no sealing: through [`airband_io::http::call`].
    #[expect(clippy::too_many_arguments, reason = "one endpoint's request, its version and the pairing's three parts, passed on")]
    fn direct<E: Endpoint>(&self, speaks: u32, url: &str, auth: &str, radio: &str, id: Option<&str>, query: &E::Query, body: &E::Body, ordered: bool, steps: &mut Vec<Step>) -> Result<E::Answer, LinkError> {
        use crate::net::Said;
        let began = std::time::Instant::now();
        let presence = serde_json::to_string(&self.presence()).unwrap();
        let schema = airband_core::radio::SPEAKS.at(speaks);
        let headers = [("authorization", auth), (airband_core::radio::RADIO_HEADER, radio), (airband_core::radio::PRESENCE_HEADER, &presence), (airband_core::radio::SCHEMA_HEADER, &schema)];
        let (noted, got) = match crate::net::call::<E>(&self.agent, url, &headers, id, query, Some(body)) {
            Err(e) => (Err(unsent(&e, Way::Paired)), Err(unsent(&e, Way::Paired))),
            Ok(Said::Took(answer)) => (Ok(200), Ok(answer)),
            Ok(Said::No(refusal)) => (Ok(refusal.status()), Err(LinkError::Refused(refusal))),
            // an answer must be readable
            Ok(Said::Trouble(200)) => (Err(LinkError::Unreadable(Way::Paired)), Err(LinkError::Unreadable(Way::Paired))),
            Ok(Said::Trouble(status)) => (Ok(status), Err(LinkError::Trouble(status))),
        };
        self.note(steps, ordered, began, &what_of::<E>(), Way::Paired, noted);
        got
    }

    /// A request sealed for the tower: straight to it on this network, or through the relay. `path` is the
    /// whole path, as the tower serves it.
    /// `what` is what the trail calls it: the method and the endpoint's path, with nothing filled in.
    #[expect(clippy::too_many_arguments, reason = "one request's parts, its version and how it was tried, passed on")]
    fn sealed(&self, speaks: u32, method: Method, path: &str, what: &str, body: Option<Value>, ordered: bool, steps: &mut Vec<Step>) -> Result<(u16, Value), LinkError> {
        let asked = Sealing { method, path: path.into(), what: what.into(), body: body.unwrap_or(Value::Null), presence: self.presence(), ordered, speaks };
        match &self.route {
            // asked through `direct` and through its transport, never sealed
            Route::Direct { .. } | Route::Through(_) => Err(LinkError::Unreachable(Way::Paired)),
            Route::Near { keys } => self.straight(keys, &asked, steps).unwrap_or(Err(LinkError::Unreachable(Way::Near))),
            Route::Relay { relay, keys } => {
                let by_relay = ByRelay { agent: self.agent.clone(), relay: relay.clone(), keys: keys.clone(), knew: self.relay_knew.clone(), trail: self.trail.clone() };
                // Straight to the tower whenever it is on this network: no trip to the relay and back, and it
                // works when the relay does not. Only while the relay still keeps earlier words of his does
                // something he says go by the relay first, so it keeps its place behind them. A question asked
                // while it is not known whether the tower is on this network is asked both ways at once.
                // Something he says goes straight with the relay behind it: a moment behind while it is not
                // known whether the tower is there, and only when that fails or is slow once it has answered
                // there, so at home his words do not go by the relay as well. He never waits long on an address
                // nothing answers at, and the tower takes his words once by their id however many ways they
                // come. Any other request that
                // changes something goes one way at a time, as the tower could be handed it twice.
                let question = !ordered && method == Method::Get;
                if !(ordered && self.kept_at_relay.load(std::sync::atomic::Ordering::SeqCst)) {
                    match self.tries(question || ordered) {
                        Some(Tries::Untried(addrs)) if question => return self.race(addrs, keys, by_relay, &asked, Duration::ZERO, steps),
                        Some(Tries::Untried(addrs)) if ordered => return self.race(addrs, keys, by_relay, &asked, SAID_HEAD_START, steps),
                        Some(Tries::Known(good)) if ordered => return self.race(vec![good], keys, by_relay, &asked, SAID_HEAD_START_KNOWN, steps),
                        Some(tries) => {
                            let tries = match tries {
                                Tries::Known(good) => vec![good],
                                Tries::Untried(all) => all,
                            };
                            if let Ok(answer) = self.straight_way().attempt(tries, keys, &asked, steps) {
                                return Ok(answer);
                            }
                        }
                        None => {}
                    }
                }
                let failed = match by_relay.attempt(&asked, steps) {
                    Ok(answer) => return Ok(answer),
                    Err(e) => e,
                };
                // Whatever the relay made of it, a tower on this network can be handed what he said straight:
                // the relay taking his computer for away, or not taking the request at all, must not keep his
                // words on the phone while the computer is in the same room. Two exceptions. While the relay
                // is still handing over earlier words of his, or says the computer is away while it keeps some
                // (they are left behind those), these wait their turn behind them. And when the
                // tower already has the request and is slow to answer, asking it again another way only makes
                // two of them wait.
                if ordered && self.kept_at_relay.load(std::sync::atomic::Ordering::SeqCst) && !matches!(failed, LinkError::Behind | LinkError::TowerSilent | LinkError::Away)
                    && let Some(Ok(answer)) = self.straight(keys, &asked, steps) {
                        return Ok(answer);
                    }
                Err(failed)
            }
        }
    }

    /// The next transmission, or None when the tower had nothing for 25 seconds. `have` is the id of the last
    /// one this radio got, so a tower that gave it another since, in an answer that never arrived, gives it
    /// that one again. What comes back is words: this radio makes the sound.
    pub(crate) fn next(&self, joined: bool, have: &str) -> Result<Option<Transmission>, LinkError> {
        self.call::<at::Next>(None, &wire::NextQuery { joined, have: (!have.is_empty()).then(|| have.to_string()) }, &Nothing {})
    }
    /// Leave something he said with the relay, for a tower that is away: sealed like any request, under the
    /// utterance's own id so leaving it twice keeps it once. The tower takes it, in order, when it is back.
    /// Only through a relay; a tower reached directly is simply tried again.
    fn hold(&self, u: &Utterance, steps: &mut Vec<Step>) -> Result<(), LinkError> {
        let Route::Relay { relay, keys } = &self.route else { return Err(LinkError::Unreachable(Way::Paired)) };
        let id = u.id.as_str();
        let began = std::time::Instant::now();
        let path = at::Utterance::PATH;
        let sealed = keys.seal_call(&self.sealed_call(Method::Post, path, serde_json::to_value(u).unwrap()));
        let kept = match self.agent.send(Ask::post(keys.to(relay, RelayRoute::Queue)).header("authorization", keys.as_radio()).header(airband_core::relay::ID_HEADER, id).bytes("application/octet-stream", sealed)) {
            Err(e) => Err(unsent(&e, Way::Kept)),
            Ok(mut res) => {
                let body = res.body_mut().read_to_vec().unwrap_or_default();
                LinkError::relay_said_after(RelayRoute::Queue, res.status().as_u16(), &body, self.relay_knew.load(Ordering::SeqCst)).map(|()| res.status().as_u16())
            }
        };
        self.note(steps, true, began, &format!("{} {path}", Method::Post), Way::Kept, kept.clone());
        kept.map(|_| ())
    }

    /// Has the relay passed on a request of this phone's for this computer? `knew` is what was kept from
    /// before this launch.
    pub(crate) fn relay_knew(&self, knew: bool) -> bool {
        knew || self.relay_knew.load(Ordering::SeqCst)
    }
    /// What was kept from before this launch: the relay knew this phone then.
    pub(crate) fn relay_knew_before(&self) {
        self.relay_knew.store(true, Ordering::SeqCst);
    }

    /// The outbox says whether the relay still keeps something he said.
    pub(crate) fn keeps_at_relay(&self, kept: bool) {
        self.kept_at_relay.store(kept, std::sync::atomic::Ordering::SeqCst);
    }

    fn say_ordered(&self, u: &Utterance, steps: &mut Vec<Step>) -> Result<airband_core::radio::Outcome, LinkError> {
        self.request_as::<at::Utterance>(None, &Nothing {}, u, true, steps)
    }
    /// The same, and when his computer is away or still catching up, the relay keeps it for it. If the relay
    /// cannot, the caller is told why that failed, and tries again later.
    fn say_or_leave(&self, u: &Utterance, steps: &mut Vec<Step>) -> Result<Sent, LinkError> {
        use airband_core::radio::Outcome;
        match self.say_ordered(u, steps) {
            Ok(Outcome::Taken) => Ok(Sent::Taken),
            Ok(Outcome::Answered { reply }) => Ok(Sent::Answered(reply)),
            // the tower would not act on it, and said why
            Ok(Outcome::Rejected { why }) => Err(LinkError::Rejected(why)),
            Err(away @ (LinkError::Away | LinkError::Behind)) => {
                self.hold(u, steps)?;
                Ok(Sent::Left { away: away == LinkError::Away })
            }
            Err(e) => Err(e),
        }
    }

    /// One part of a file he is attaching. Returns how far the tower has the file whole from its start.
    pub(crate) fn attachment_part(&self, part: &airband_core::radio::AttachmentPart) -> Result<u64, LinkError> {
        Ok(self.call::<at::Attachment>(None, &Nothing {}, part)?.next)
    }

    /// One try at sending something he typed, with each way it was tried and how that went.
    pub(crate) fn utterance_once(&self, u: &Utterance) -> (Result<Sent, LinkError>, Vec<Step>) {
        let mut steps = Vec::new();
        (self.say_or_leave(u, &mut steps), steps)
    }

    /// Something he said aloud, tried a few times over a few seconds while he waits for the answer. The tower
    /// takes it at once; its answer comes by the feed, or to this asking again, and is waited for as long as a
    /// person on a call would. `Taken`, when the tower has it and has not said what came of it in that time: it
    /// is in the chat when it does. `Left`, when the relay keeps it for his computer: it is not there yet.
    pub(crate) fn say_and_wait(&self, u: &Utterance) -> Result<Sent, LinkError> {
        self.awaited.lock().unwrap().insert(u.id.to_string(), None);
        let got = self.keep_trying(u);
        self.awaited.lock().unwrap().remove(u.id.as_str());
        got
    }
    fn keep_trying(&self, u: &Utterance) -> Result<Sent, LinkError> {
        use crate::retry::{CALL_ASK, CALL_UNANSWERED, CALL_WAIT, NOW_APART, NOW_TRIES};
        let began = std::time::Instant::now();
        let (mut tries, mut taken, mut ask) = (1, false, CALL_ASK);
        while began.elapsed() < CALL_WAIT {
            match self.say_or_leave(u, &mut Vec::new()) {
                Ok(Sent::Answered(reply)) => return Ok(Sent::Answered(reply)),
                Ok(left @ Sent::Left { .. }) => return Ok(left),
                Ok(Sent::Taken) => {
                    taken = true;
                    if let Some(reply) = self.await_answer(&u.id, ask.failed()) {
                        return Ok(Sent::Answered(reply));
                    }
                }
                // a refusal for good ends it, whether or not the tower had it: asking again gets the same no
                Err(e) if e.retry() == Retry::Never => return Err(e),
                // once the tower has it, a request that fails is only a question that went unanswered
                Err(_) if taken => thread::sleep(CALL_UNANSWERED),
                Err(e) if tries == NOW_TRIES => return Err(e),
                Err(_) => {
                    tries += 1;
                    thread::sleep(NOW_APART);
                }
            }
        }
        Ok(Sent::Taken)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_cause_says_what_to_do_next_and_what_to_tell_him() {
        use LinkError::*;
        let soon = [Unreachable(Way::Relay), Unreachable(Way::Near), TimedOut(Way::Relay), Away, Behind, TowerSilent, Relay(502), HoldRefused(503), Relay(401), HoldRefused(403)];
        let later = [Relay(429), HoldRefused(507), HoldRefused(429), Unreadable(Way::Relay), Trouble(500)];
        let never = [Relay(413), HoldRefused(400), Refused(Refusal::told("the clocks of your phone and your computer are more than two minutes apart")), Trouble(400), Refused(Refusal::other_version("airband.radio/99")), Refused(Refusal::Gone), NoCommonVersion(Some(airband_core::schema::Older::Asker)), NoCommonVersion(Some(airband_core::schema::Older::Answerer))];
        for (wanted, causes) in [(Retry::Soon, &soon[..]), (Retry::Later, &later[..]), (Retry::Never, &never[..])] {
            for cause in causes {
                assert_eq!(cause.retry(), wanted, "{cause:?}");
            }
        }
        // each is told in its own words, and none as another is
        let all: Vec<&LinkError> = soon.iter().chain(&later).chain(&never).collect();
        let told: std::collections::HashSet<String> = all.iter().map(|c| c.told()).collect();
        assert!(told.len() >= all.len() - 3, "{told:?}");
        // which side to update is told from its type
        assert_eq!((never[6].told(), never[7].told()), (UPDATE_APP.to_string(), UPDATE_COMPUTER.to_string()));
        assert!(all.iter().all(|c| !c.told().is_empty() && !c.told().ends_with('.')));
        // the tower's own explanation reaches him
        assert!(never[2].told().contains("more than two minutes apart"));
        // a no is never tried again; his computer's trouble and a lost connection are
        assert!([Trouble(400), Refused(Refusal::Gone)].iter().all(|e| e.retry() == Retry::Never) && [Trouble(503), Away].iter().all(|e| e.retry() != Retry::Never));
    }

    fn said(id: &str, text: &str) -> Utterance {
        Utterance { text: text.into(), id: id.into(), ..Default::default() }
    }

    /// A link to a relay nobody is at, with a tower address nobody is at either.
    fn nowhere() -> Link {
        let secret: String = "ab".repeat(32);
        let link = Link::new(Pairing::Relay { relay: "http://127.0.0.1:9".into(), secret }, "test", Trail::open(None, crate::engines::DeviceKind::Phone)).unwrap();
        link.set_direct(vec!["http://127.0.0.1:9".into()]);
        link
    }

    #[test]
    fn something_he_said_is_tried_straight_then_by_the_relay_and_each_try_is_written_down() {
        let link = nowhere();
        let (got, steps) = link.utterance_once(&said("0123456789ab", "ship it"));
        assert_eq!(got.err(), Some(LinkError::Unreachable(Way::Relay)));
        assert_eq!(steps.iter().map(|s| s.way).collect::<Vec<_>>(), [Way::Near, Way::Relay]);
        assert!(steps.iter().all(|s| s.outcome.is_err() && s.what == what_of::<at::Utterance>()));
        // the link's own trail has them too, a line each, with nothing of what he said
        // (a port nobody listens on refuses at once on some systems and is silent on others: either is his
        // computer not answering). Windows tries a refused connection again for about two seconds, so there the
        // address is given up on as too slow rather than refused
        let ways: Vec<(Way, Option<LinkError>)> = link.lines().into_iter().filter_map(|l| if let Line::Step(s) = l { Some((s.way, s.outcome.err())) } else { None }).collect();
        assert!(matches!(ways[0], (Way::Near, Some(LinkError::Unreachable(Way::Near) | LinkError::TimedOut(Way::Near)))), "{ways:?}");
        assert_eq!(ways[1..], [(Way::Relay, Some(LinkError::Unreachable(Way::Relay)))]);
        assert!(!link.trail().iter().any(|l| l.contains("ship it")));
        // the address that did not answer is left alone for a while: the next try goes by the relay only
        let (_, again) = link.utterance_once(&said("0123456789ab", "ship it"));
        assert_eq!(again.iter().map(|s| s.way).collect::<Vec<_>>(), [Way::Relay]);
        assert_eq!(link.trail.last_by(Way::Near).map(|s| s.outcome.is_err()), Some(true));
    }

    #[cfg(unix)]
    #[test]
    fn a_trail_that_could_not_be_read_or_kept_says_so_in_itself_once() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("airband-trail-bad-{}", airband_core::encode::random_hex(4)));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("trail.json");
        std::fs::write(&file, b"[ half").unwrap();
        // the folder cannot be written: the old file cannot be moved aside, and nothing can be kept
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o555)).unwrap();
        let link = Link::new(Pairing::Relay { relay: "http://127.0.0.1:9".into(), secret: "cd".repeat(32) }, "test", Trail::open(Some(file.clone()), crate::engines::DeviceKind::Phone)).unwrap();
        link.remark("one".into());
        link.remark("two".into());
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).unwrap();
        let lines = link.lines();
        let _ = std::fs::remove_dir_all(&dir);
        let remarks: Vec<String> = lines.into_iter().filter_map(|l| if let Line::Remark { what, .. } = l { Some(what) } else { None }).collect();
        // what it was told when it opened, and the first save that failed, beside the two lines
        let opened = crate::kept::damaged(&airband_io::kept::Loaded::LeftInPlace { why: String::new() }, TRAIL_WHAT).map(|d| d.told(crate::engines::DeviceKind::Phone));
        let lost = format!("{} {TRAIL_LOST}", crate::kept::Unkept::InTheWay.said(crate::engines::DeviceKind::Phone));
        assert_eq!(remarks, [opened.unwrap(), "one".into(), lost, "two".into()], "{remarks:?}");
    }

    #[test]
    fn the_trail_is_still_there_after_the_app_was_closed() {
        let file = std::env::temp_dir().join(format!("airband-trail-{}.json", std::process::id()));
        let _ = std::fs::remove_file(&file);
        let secret: String = "cd".repeat(32);
        let open = || Link::new(Pairing::Relay { relay: "http://127.0.0.1:9".into(), secret: secret.clone() }, "test", Trail::open(Some(file.clone()), crate::engines::DeviceKind::Phone)).unwrap();
        let link = open();
        let _ = link.utterance_once(&said("0123456789ab", "ship it"));
        link.remark("something worth a line".into());
        link.tell::<at::Heard>(&Heard { id: "m1".into() });
        assert_eq!(link.lost(), [(<at::Heard as Endpoint>::PATH, 1)]);
        let had = link.trail();
        assert!(had.len() == 3 && had[1].ends_with("something worth a line"), "{had:?}");
        drop(link);
        // opened again: the same lines, and the file holds nothing he said and nothing of the pairing
        assert_eq!(open().trail(), had);
        let kept = std::fs::read_to_string(&file).unwrap();
        let keys = Keys::derive(&secret).unwrap();
        assert!(!kept.contains("ship it") && !kept.contains(&secret) && !kept.contains(&keys.channel) && !kept.contains(&keys.radio_token) && !kept.contains("127.0.0.1"), "{kept}");
        // and it never grows past its bound
        let link = open();
        (0..TRAIL + 20).for_each(|n| link.remark(format!("line {n}")));
        assert_eq!(open().trail().len(), TRAIL);
        let _ = std::fs::remove_file(&file);
    }

    #[test]
    fn a_question_is_asked_both_ways_and_only_its_failures_are_kept() {
        let link = nowhere();
        assert!(link.call::<at::Feed>(None, &wire::FeedQuery { since: Some(0), ..Default::default() }, &Nothing {}).is_err());
        // each way's failure, in whichever order they came; what follows a `?` is not kept
        let trail = link.trail();
        assert_eq!(trail.len(), 2, "{trail:?}");
        let mut ways: Vec<Way> = link.lines().into_iter().filter_map(|l| if let Line::Step(s) = l { (s.what == what_of::<at::Feed>()).then_some(s.way) } else { None }).collect();
        ways.sort_by_key(|w| *w as u8);
        assert_eq!(ways, [Way::Relay, Way::Near], "{trail:?}");
    }

    /// The requests a stand-in tower was handed, each one's path and body.
    type Handed = Arc<Mutex<Vec<(String, Value)>>>;

    /// A tower on this machine that answers every sealed request it is handed, at its own address or as a relay
    /// would pass it on, after `after`: with a feed from `station`, or to something he said, that it has it.
    /// `None` for `after` holds each connection open and answers nothing, as an address on a network the phone
    /// has left can. With it, the requests it was handed: each one's path and body.
    fn sealed_tower(keys: Keys, station: &'static str, after: Option<Duration>) -> (String, Handed) {
        let at = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = format!("http://{}", at.local_addr().unwrap());
        let handed = Arc::new(Mutex::new(Vec::new()));
        let counted = handed.clone();
        std::thread::spawn(move || {
            for conn in at.incoming().flatten() {
                let (keys, counted) = (keys.clone(), counted.clone());
                std::thread::spawn(move || {
                    use std::io::{Read, Write};
                    let mut conn = conn;
                    let Some(after) = after else {
                        std::thread::sleep(Duration::from_secs(60));
                        return;
                    };
                    let mut asked = Vec::new();
                    let mut buf = [0u8; 4096];
                    let body = loop {
                        let Ok(n @ 1..) = conn.read(&mut buf) else { return };
                        asked.extend_from_slice(&buf[..n]);
                        let Some(end) = asked.windows(4).position(|w| w == b"\r\n\r\n") else { continue };
                        let head = String::from_utf8_lossy(&asked[..end]).to_ascii_lowercase();
                        let length: usize = head.lines().find_map(|l| l.strip_prefix("content-length:")).and_then(|v| v.trim().parse().ok()).unwrap_or(0);
                        if asked.len() >= end + 4 + length {
                            break asked[end + 4..end + 4 + length].to_vec();
                        }
                    };
                    let Some(call) = keys.open_call(&body) else { return };
                    counted.lock().unwrap().push((call.path.clone(), call.body.clone()));
                    std::thread::sleep(after);
                    let answer = if call.path == at::Utterance::PATH {
                        serde_json::to_value(airband_core::radio::Outcome::Taken)
                    } else if call.path.starts_with("/v1/radio/message/") {
                        // one message whole: which form, and how it came, in its words
                        serde_json::to_value(wire::MessageText { text: format!("{station}: {}", call.path), asked: None })
                    } else {
                        serde_json::to_value(airband_core::radio::Feed { station: station.into(), ..Default::default() })
                    };
                    let sealed = keys.seal_answer(&airband_core::relay::Answer { id: call.id, status: 200, body: answer.unwrap() });
                    let _ = conn.write_all(format!("HTTP/1.1 200 OK\r\ncontent-type: application/octet-stream\r\ncontent-length: {}\r\nconnection: close\r\n\r\n", sealed.len()).as_bytes());
                    let _ = conn.write_all(&sealed);
                });
            }
        });
        (addr, handed)
    }

    #[test]
    fn a_put_carries_its_body_sealed_both_straight_and_through_the_relay() {
        // `PUT settings` is the radio's one route that is not a GET or a POST: its body was left off when sealed,
        // and the tower refused it as no JSON at all
        let ask = airband_core::settings::SetSetting { agent: "a1".into(), setting: "mode".into(), value: "bypass".into(), confirmed: true };
        let secret = "cd".repeat(32);
        let keys = Keys::derive(&secret).unwrap();
        let (relay, by_relay) = sealed_tower(keys.clone(), "by relay", Some(Duration::ZERO));
        let (near, straight) = sealed_tower(keys, "straight", Some(Duration::ZERO));
        for (pairing, handed) in [(Pairing::Relay { relay, secret: secret.clone() }, by_relay), (Pairing::Near { at: vec![near], secret }, straight)] {
            let link = Link::new(pairing, "test", Trail::open(None, crate::engines::DeviceKind::Phone)).unwrap();
            // the stand-in answers with a feed, which is not settings: only what it was handed matters here
            let _ = link.call::<at::SetSetting>(None, &Nothing {}, &ask);
            let handed = handed.lock().unwrap().clone();
            assert_eq!(handed.len(), 1, "{handed:?}");
            assert_eq!(handed[0].0, at::SetSetting::PATH);
            assert_eq!(serde_json::from_value::<airband_core::settings::SetSetting>(handed[0].1.clone()).ok(), Some(ask.clone()), "{handed:?}");
        }
    }

    /// A tower on this machine, at its own address, that reads only the versions of the radio protocol in `reads`
    /// and answers any other as a tower of its version does: one older than 9 says only the version it speaks.
    /// With every version it was asked in, in order.
    fn versioned_tower(keys: Keys, reads: airband_core::schema::Range) -> (String, Arc<Mutex<Vec<String>>>) {
        let at = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = format!("http://{}", at.local_addr().unwrap());
        let asked = Arc::new(Mutex::new(Vec::new()));
        let noted = asked.clone();
        std::thread::spawn(move || {
            for conn in at.incoming().flatten() {
                let (keys, noted) = (keys.clone(), noted.clone());
                std::thread::spawn(move || {
                    use std::io::{Read, Write};
                    let mut conn = conn;
                    let mut got = Vec::new();
                    let mut buf = [0u8; 4096];
                    let body = loop {
                        let Ok(n @ 1..) = conn.read(&mut buf) else { return };
                        got.extend_from_slice(&buf[..n]);
                        let Some(end) = got.windows(4).position(|w| w == b"\r\n\r\n") else { continue };
                        let head = String::from_utf8_lossy(&got[..end]).to_ascii_lowercase();
                        let length: usize = head.lines().find_map(|l| l.strip_prefix("content-length:")).and_then(|v| v.trim().parse().ok()).unwrap_or(0);
                        if got.len() >= end + 4 + length {
                            break got[end + 4..end + 4 + length].to_vec();
                        }
                    };
                    let Some(call) = keys.open_call(&body) else { return };
                    noted.lock().unwrap().push(call.schema.clone());
                    let speaks = |v: u32| format!("airband.radio/{v}");
                    let (status, answer) = match (reads.oldest..=reads.newest).find(|v| speaks(*v) == call.schema) {
                        Some(v) => (200, serde_json::to_value(airband_core::radio::Feed { station: format!("speaking {v}"), ..Default::default() }).unwrap()),
                        None if reads.newest < 9 => (426, serde_json::json!({ "refusal": "other_version", "speaks": speaks(reads.newest) })),
                        None => (426, serde_json::json!({ "refusal": "other_version", "speaks": speaks(reads.newest), "reads": reads })),
                    };
                    let sealed = keys.seal_answer(&airband_core::relay::Answer { id: call.id, status, body: answer });
                    let _ = conn.write_all(format!("HTTP/1.1 200 OK\r\ncontent-type: application/octet-stream\r\ncontent-length: {}\r\nconnection: close\r\n\r\n", sealed.len()).as_bytes());
                    let _ = conn.write_all(&sealed);
                });
            }
        });
        (addr, asked)
    }

    #[test]
    fn a_tower_that_reads_only_an_older_version_is_spoken_to_in_it_and_asked_again() {
        use airband_core::schema::Range;
        let secret = "cd".repeat(32);
        let (at, asked) = versioned_tower(Keys::derive(&secret).unwrap(), Range { oldest: 8, newest: 8 });
        let link = Link::new(Pairing::Near { at: vec![at], secret }, "test", Trail::open(None, crate::engines::DeviceKind::Phone)).unwrap();
        assert_eq!(link.speaks(), airband_core::radio::SPEAKS.newest);
        // the first request is refused in the newest and answered in 8, which this phone reads
        assert_eq!(opening_feed(&link).0, Ok("speaking 8".into()));
        assert_eq!(link.speaks(), 8);
        // and from then on it is asked in 8 at once
        assert_eq!(opening_feed(&link).0, Ok("speaking 8".into()));
        assert_eq!(*asked.lock().unwrap(), ["airband.radio/9", "airband.radio/8", "airband.radio/8"]);
        // a while later the newest is tried again, so a tower updated meanwhile is spoken to in it
        link.agreed.lock().unwrap().since -= crate::retry::SPEAK_NEWEST_AGAIN;
        assert_eq!(link.speaks(), airband_core::radio::SPEAKS.newest);
    }

    #[test]
    fn a_tower_updated_since_is_spoken_to_in_the_newest_again() {
        use airband_core::schema::Range;
        let secret = "cd".repeat(32);
        let (at, asked) = versioned_tower(Keys::derive(&secret).unwrap(), Range { oldest: 8, newest: 9 });
        let link = Link::new(Pairing::Near { at: vec![at], secret }, "test", Trail::open(None, crate::engines::DeviceKind::Phone)).unwrap();
        // agreed down to 8 a while ago, with a tower that has been updated since
        *link.agreed.lock().unwrap() = Agreed { version: 8, since: std::time::Instant::now() - crate::retry::SPEAK_NEWEST_AGAIN };
        assert_eq!(opening_feed(&link).0, Ok("speaking 9".into()));
        assert_eq!(*asked.lock().unwrap(), ["airband.radio/9"]);
    }

    #[test]
    fn with_no_version_in_common_he_is_told_which_side_to_update() {
        use airband_core::schema::{Older, Range};
        for (reads, older) in [(Range { oldest: 7, newest: 7 }, Older::Answerer), (Range { oldest: 10, newest: 11 }, Older::Asker)] {
            let secret = "cd".repeat(32);
            let (at, asked) = versioned_tower(Keys::derive(&secret).unwrap(), reads);
            let link = Link::new(Pairing::Near { at: vec![at], secret }, "test", Trail::open(None, crate::engines::DeviceKind::Phone)).unwrap();
            let (got, _) = opening_feed(&link);
            assert_eq!(got, Err(LinkError::NoCommonVersion(Some(older))), "{reads:?}");
            assert_eq!(got.unwrap_err().retry(), Retry::Never);
            // asked once: nothing it reads was this phone's to try
            assert_eq!(asked.lock().unwrap().len(), 1, "{reads:?}");
            assert_eq!(link.speaks(), airband_core::radio::SPEAKS.newest);
        }
    }

    /// The feed, asked as the phone asks for it on opening; who answered, and how long it took.
    fn opening_feed(link: &Link) -> (Result<String, LinkError>, Duration) {
        let began = std::time::Instant::now();
        let got = link.call::<at::Feed>(None, &wire::FeedQuery { since: Some(0), ..Default::default() }, &Nothing {}).map(|f| f.station);
        (got, began.elapsed())
    }

    #[test]
    fn away_from_his_network_a_question_waits_on_the_relay_and_never_on_an_address_that_does_not_answer() {
        let secret = "ef".repeat(32);
        let keys = Keys::derive(&secret).unwrap();
        let relay = sealed_tower(keys.clone(), "by relay", Some(Duration::ZERO)).0;
        let link = Link::new(Pairing::Relay { relay, secret }, "test", Trail::open(None, crate::engines::DeviceKind::Phone)).unwrap();
        // the computer's own address, kept from before: on a network the phone has left, nothing answers there
        link.set_direct(vec![sealed_tower(keys, "straight", None).0]);
        let (got, took) = opening_feed(&link);
        assert_eq!(got.ok().as_deref(), Some("by relay"));
        assert!(took < Duration::from_secs(2), "it waited {took:?} on an address that does not answer");
        // and while that address is still being tried, the next goes by the relay at once
        assert!(!link.untried());
        let (got, took) = opening_feed(&link);
        assert_eq!(got.ok().as_deref(), Some("by relay"));
        assert!(took < Duration::from_secs(2), "{took:?}");
    }

    #[test]
    fn the_connection_screen_is_told_each_way_as_it_stands_and_the_way_in_use() {
        let secret = "ed".repeat(32);
        let keys = Keys::derive(&secret).unwrap();
        // nothing tried yet since the app opened
        let relay = sealed_tower(keys.clone(), "by relay", Some(Duration::ZERO)).0;
        let link = Link::new(Pairing::Relay { relay, secret: secret.clone() }, "test", Trail::open(None, crate::engines::DeviceKind::Phone)).unwrap();
        assert_eq!(link.reach(), (DeskPath::Untried, DeskPath::Untried, None));
        // away from his network: the relay answers, and his computer's own address is still being tried
        link.set_direct(vec![sealed_tower(keys.clone(), "straight", None).0]);
        assert_eq!(opening_feed(&link).0.ok().as_deref(), Some("by relay"));
        assert_eq!(link.reach(), (DeskPath::Working, DeskPath::Trying, Some(DeskWay::Relay)));
        // an address nothing answers at: it failed, and says why
        let dead = Link::new(Pairing::Relay { relay: sealed_tower(keys.clone(), "by relay", Some(Duration::ZERO)).0, secret: secret.clone() }, "test", Trail::open(None, crate::engines::DeviceKind::Phone)).unwrap();
        dead.set_direct(vec!["http://127.0.0.1:9".into()]);
        assert_eq!(opening_feed(&dead).0.ok().as_deref(), Some("by relay"));
        // the relay answers first; the address is still being tried until it fails, which on Windows, where a
        // refused connection is tried again for about two seconds, comes after
        let tried = (0..100).any(|_| dead.reach().1 != DeskPath::Trying || { std::thread::sleep(Duration::from_millis(100)); false });
        assert!(tried, "the address nothing answers at was still being tried after ten seconds");
        let (relay, near, now) = dead.reach();
        assert_eq!((relay, now), (DeskPath::Working, Some(DeskWay::Relay)));
        let why = LinkError::Unreachable(Way::Near).said();
        assert!(matches!(&near, DeskPath::Failed { why: w } if *w == why || *w == LinkError::TimedOut(Way::Near).said()), "{near:?}");
        // a relay nobody is at fails too, and nothing is in use
        let nowhere = nowhere();
        let _ = nowhere.utterance_once(&said("0123456789ab", "ship it"));
        let (relay, _, now) = nowhere.reach();
        assert_eq!((relay, now), (DeskPath::Failed { why: LinkError::Unreachable(Way::Relay).said() }, None));
        // paired without the relay: there is no such way, and his own network is the one in use
        let near = Link::new(Pairing::Near { at: vec![sealed_tower(keys, "straight", Some(Duration::ZERO)).0], secret }, "test", Trail::open(None, crate::engines::DeviceKind::Phone)).unwrap();
        assert_eq!(opening_feed(&near).0.ok().as_deref(), Some("straight"));
        assert_eq!(near.reach(), (DeskPath::Off, DeskPath::Working, Some(DeskWay::Near)));
    }

    #[test]
    fn a_long_message_is_had_whole_by_the_relay_and_straight() {
        let secret = "cb".repeat(32);
        let keys = Keys::derive(&secret).unwrap();
        let whole = |link: &Link| link.call::<at::Message>(Some("r1"), &wire::MessageQuery { form: Some(airband_core::radio::Form::Full), part: None }, &Nothing {}).map(|m| m.text);
        // away from his network: by the relay
        let relay = sealed_tower(keys.clone(), "by relay", Some(Duration::ZERO)).0;
        let away = Link::new(Pairing::Relay { relay, secret: secret.clone() }, "test", Trail::open(None, crate::engines::DeviceKind::Phone)).unwrap();
        away.set_direct(vec!["http://127.0.0.1:9".into()]);
        assert_eq!(whole(&away), Ok("by relay: /v1/radio/message/r1?form=full".to_string()));
        // at home: straight to it
        let near = Link::new(Pairing::Near { at: vec![sealed_tower(keys, "straight", Some(Duration::ZERO)).0], secret }, "test", Trail::open(None, crate::engines::DeviceKind::Phone)).unwrap();
        assert_eq!(whole(&near), Ok("straight: /v1/radio/message/r1?form=full".to_string()));
    }

    #[test]
    fn at_home_a_question_is_answered_straight_without_waiting_on_the_relay_and_goes_straight_from_then_on() {
        let secret = "ab".repeat(32);
        let keys = Keys::derive(&secret).unwrap();
        // a relay far away
        let relay = sealed_tower(keys.clone(), "by relay", Some(Duration::from_secs(3))).0;
        let link = Link::new(Pairing::Relay { relay, secret }, "test", Trail::open(None, crate::engines::DeviceKind::Phone)).unwrap();
        link.set_direct(vec![sealed_tower(keys, "straight", Some(Duration::ZERO)).0]);
        let (got, took) = opening_feed(&link);
        assert_eq!(got.ok().as_deref(), Some("straight"));
        assert!(took < Duration::from_secs(2), "it waited {took:?} on the relay");
        assert!(link.is_direct(), "shown as reached on his own network");
        let mut steps = Vec::new();
        let again = link.request_as::<at::Feed>(None, &wire::FeedQuery { since: Some(0), ..Default::default() }, &Nothing {}, false, &mut steps);
        assert_eq!(again.ok().map(|f| f.station).as_deref(), Some("straight"));
        assert_eq!(steps.iter().map(|s| s.way).collect::<Vec<_>>(), [Way::Near], "straight alone");
    }

    #[test]
    fn a_request_that_changes_something_is_never_handed_to_the_computer_both_ways() {
        let secret = "cd".repeat(32);
        let keys = Keys::derive(&secret).unwrap();
        let (relay, by_relay) = sealed_tower(keys.clone(), "by relay", Some(Duration::ZERO));
        let link = Link::new(Pairing::Relay { relay, secret }, "test", Trail::open(None, crate::engines::DeviceKind::Phone)).unwrap();
        let (home, straight) = sealed_tower(keys, "straight", Some(Duration::ZERO));
        link.set_direct(vec![home]);
        let mut steps = Vec::new();
        let _ = link.request_as::<at::Reads>(None, &Nothing {}, &airband_core::radio::SetReads::default(), false, &mut steps);
        // the relay would have had it by now, had it been sent both ways
        std::thread::sleep(Duration::from_millis(300));
        assert_eq!((straight.lock().unwrap().len(), by_relay.lock().unwrap().len()), (1, 0), "{steps:?}");
    }

    #[test]
    fn at_home_a_question_asked_while_another_request_tries_the_addresses_is_still_answered_straight() {
        let secret = "ab".repeat(32);
        let keys = Keys::derive(&secret).unwrap();
        // a relay far away, and the computer in the room, a little slow to answer the first request
        let relay = sealed_tower(keys.clone(), "by relay", Some(Duration::from_secs(3))).0;
        let link = Arc::new(Link::new(Pairing::Relay { relay, secret }, "test", Trail::open(None, crate::engines::DeviceKind::Phone)).unwrap());
        link.set_direct(vec![sealed_tower(keys, "straight", Some(Duration::from_millis(300))).0]);
        // something that changes nothing he sees, sent first: it is the one trying the computer's addresses
        let told = link.clone();
        let telling = thread::spawn(move || told.call::<at::Reads>(None, &Nothing {}, &airband_core::radio::SetReads::default()));
        thread::sleep(Duration::from_millis(50));
        assert!(!link.untried(), "being tried by the first request");
        let (got, took) = opening_feed(&link);
        let _ = telling.join();
        assert_eq!(got.ok().as_deref(), Some("straight"));
        assert!(took < Duration::from_secs(2), "it waited {took:?} on the relay");
    }

    /// Something he said, sent as the phone sends it: what came of it, the ways it went, and how long it took.
    fn saying(link: &Link, id: &str) -> (Result<Sent, LinkError>, Vec<Way>, Duration) {
        let began = std::time::Instant::now();
        let (got, steps) = link.utterance_once(&said(id, "ship it"));
        (got, steps.iter().map(|s| s.way).collect(), began.elapsed())
    }

    #[test]
    fn something_he_says_waits_only_a_moment_on_his_own_network_before_the_relay_and_goes_once_by_its_id() {
        let secret = "ef".repeat(32);
        let keys = Keys::derive(&secret).unwrap();
        let (relay, by_relay) = sealed_tower(keys.clone(), "by relay", Some(Duration::ZERO));
        // an address of the computer's that takes the connection and is slow to answer, as a network the phone
        // is leaving can be
        let (home, straight) = sealed_tower(keys, "straight", Some(Duration::from_millis(1500)));
        let link = Link::new(Pairing::Relay { relay, secret }, "test", Trail::open(None, crate::engines::DeviceKind::Phone)).unwrap();
        link.set_direct(vec![home]);
        let (got, ways, took) = saying(&link, "0123456789ab");
        assert!(matches!(got, Ok(Sent::Taken)), "{got:?}");
        assert!(took < SAID_HEAD_START + Duration::from_millis(600), "it waited {took:?} on his own network");
        assert_eq!(ways, [Way::Relay], "answered by the relay; the straight try still going");
        // both ways had it, as the same words under the same id: the tower takes them once by it
        thread::sleep(Duration::from_millis(1600));
        let ids = |handed: &Handed| handed.lock().unwrap().iter().map(|(path, body)| (path.clone(), body["id"].clone())).collect::<Vec<_>>();
        let one = vec![(at::Utterance::PATH.to_string(), serde_json::json!("0123456789ab"))];
        assert_eq!((ids(&straight), ids(&by_relay)), (one.clone(), one));
    }

    #[test]
    fn something_he_says_at_home_goes_straight_and_never_by_the_relay_too() {
        let secret = "cd".repeat(32);
        let keys = Keys::derive(&secret).unwrap();
        let (relay, by_relay) = sealed_tower(keys.clone(), "by relay", Some(Duration::ZERO));
        let (home, straight) = sealed_tower(keys, "straight", Some(Duration::ZERO));
        let link = Link::new(Pairing::Relay { relay, secret }, "test", Trail::open(None, crate::engines::DeviceKind::Phone)).unwrap();
        link.set_direct(vec![home]);
        for id in ["0123456789ab", "0123456789ac"] {
            let (got, ways, _) = saying(&link, id);
            assert!(matches!(got, Ok(Sent::Taken)), "{got:?}");
            assert_eq!(ways, [Way::Near]);
        }
        thread::sleep(Duration::from_millis(SAID_HEAD_START.as_millis() as u64 + 200));
        assert_eq!((straight.lock().unwrap().len(), by_relay.lock().unwrap().len()), (2, 0));
    }

    #[test]
    fn at_an_address_that_has_answered_what_he_says_is_not_sent_by_the_relay_as_well_while_it_is_only_slow() {
        let secret = "ab".repeat(32);
        let keys = Keys::derive(&secret).unwrap();
        let (relay, by_relay) = sealed_tower(keys.clone(), "by relay", Some(Duration::ZERO));
        // his computer at home, busy: a second to answer, so the relay asked a moment behind still answers
        // first when the computer running this is loaded
        let (home, straight) = sealed_tower(keys, "straight", Some(Duration::from_millis(1000)));
        let link = Link::new(Pairing::Relay { relay, secret }, "test", Trail::open(None, crate::engines::DeviceKind::Phone)).unwrap();
        link.set_direct(vec![home]);
        // not known to be there yet: the relay is asked a moment behind, and answers first
        let (got, ways, _) = saying(&link, "0123456789ab");
        assert!(matches!(got, Ok(Sent::Taken)), "{got:?}");
        assert_eq!(ways, [Way::Relay]);
        // the straight try ends, and the address is known
        thread::sleep(Duration::from_millis(1300));
        let (got, ways, took) = saying(&link, "0123456789ac");
        assert!(matches!(got, Ok(Sent::Taken)), "{got:?}");
        assert_eq!(ways, [Way::Near]);
        assert!(took < SAID_HEAD_START_KNOWN, "{took:?}");
        thread::sleep(Duration::from_millis(300));
        assert_eq!((straight.lock().unwrap().len(), by_relay.lock().unwrap().len()), (2, 1), "the second went straight alone");
    }

    #[test]
    fn what_he_says_goes_straight_first_unless_the_relay_still_keeps_earlier_words() {
        let ways = |link: &Link| -> Vec<Way> {
            let mut steps = Vec::new();
            let _ = link.request_as::<at::Utterance>(None, &Nothing {}, &Utterance::default(), true, &mut steps);
            steps.iter().map(|s| s.way).collect()
        };
        // nothing kept: his own network first, the relay when the computer is not on it
        let link = nowhere();
        assert_eq!(ways(&link), [Way::Near, Way::Relay]);
        // the relay keeps earlier words of his: by the relay first, so these stay behind them
        link.keeps_at_relay(true);
        assert_eq!(ways(&link)[0], Way::Relay);
        // the relay says the computer is away while it keeps earlier words: these are left behind those, never
        // sent straight ahead of them
        let relay = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let at = format!("http://{}", relay.local_addr().unwrap());
        std::thread::spawn(move || {
            for conn in relay.incoming().flatten() {
                use std::io::{Read, Write};
                let mut conn = conn;
                // the whole request is read before the answer: a connection closed with some of it unread is
                // reset, and the reset can take the answer's body with it
                let mut asked = Vec::new();
                let mut buf = [0u8; 4096];
                while let Ok(n @ 1..) = conn.read(&mut buf) {
                    asked.extend_from_slice(&buf[..n]);
                    let Some(end) = asked.windows(4).position(|w| w == b"\r\n\r\n") else { continue };
                    let head = String::from_utf8_lossy(&asked[..end]).to_ascii_lowercase();
                    let length: usize = head.lines().find_map(|l| l.strip_prefix("content-length:")).and_then(|v| v.trim().parse().ok()).unwrap_or(0);
                    if asked.len() >= end + 4 + length {
                        break;
                    }
                }
                let body = serde_json::to_vec(&airband_core::relay::CallRefused::Away).unwrap();
                let _ = conn.write_all(format!("HTTP/1.1 503 Service Unavailable\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n", body.len()).as_bytes());
                let _ = conn.write_all(&body);
            }
        });
        let away = Link::new(Pairing::Relay { relay: at, secret: "ab".repeat(32) }, "test", Trail::open(None, crate::engines::DeviceKind::Phone)).unwrap();
        away.set_direct(vec!["http://127.0.0.1:9".into()]);
        away.keeps_at_relay(true);
        let mut steps = Vec::new();
        let got = away.request_as::<at::Utterance>(None, &Nothing {}, &Utterance::default(), true, &mut steps);
        assert_eq!(got.err(), Some(LinkError::Away));
        assert_eq!(steps.iter().map(|s| s.way).collect::<Vec<_>>(), [Way::Relay]);
        // a pairing with no relay never goes near one
        let near = Link::new(Pairing::Near { at: vec!["http://127.0.0.1:9".into()], secret: "ab".repeat(32) }, "test", Trail::open(None, crate::engines::DeviceKind::Phone)).unwrap();
        assert_eq!(ways(&near), [Way::Near]);
    }
}

#[cfg(test)]
mod probe {
    use super::*;

    /// Against a real pairing, the way a phone asks: `AIRBAND_LINK=… cargo test -p airband-radio -- --ignored
    /// --nocapture asks_a_real_tower`. Says how each kind of request went, and nothing of the pairing.
    #[test]
    #[ignore]
    fn asks_a_real_tower() {
        let link = Link::new(Pairing::parse(std::env::var("AIRBAND_LINK").unwrap().trim()).unwrap(), "probe", Trail::open(None, crate::engines::DeviceKind::Phone)).unwrap();
        for (what, ordered) in [("as a question (by the relay or straight)", false), ("as something he said (by the relay first)", true)] {
            let began = std::time::Instant::now();
            let mut steps = Vec::new();
            let got = link.request_as::<at::Feed>(None, &wire::FeedQuery { since: Some(0), ..Default::default() }, &Nothing {}, ordered, &mut steps);
            println!("{what}: {} in {:.1} s", match &got { Ok(feed) => format!("{} answered", feed.station), Err(e) => e.told() }, began.elapsed().as_secs_f32());
            steps.iter().for_each(|s| println!("    {}", s.line()));
        }
    }
}
