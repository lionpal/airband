//! An agent here asking an agent on another of his computers: `airband send` and `airband mcp` call the routes
//! (`/v1/agent/send`, `peers`, `agents`, `task`, `cancel`); this calls the other computer over the pair's channel
//! toward it, as a radio calls its tower, follows the task there, and brings the answer back to the agent that
//! asked.
//!
//! An agent here asking another agent here goes the same way, with this tower in the other computer's place
//! ([`Toward::Here`]): the same hop, limits, one turn at a time, the same line in his chat, and the same delivery
//! his coding tool lets in or holds for him. Nothing else of the wire is involved, so no other computer sees it.
use super::*;
use airband_core::peer::Address;
use airband_core::peer::local::{Computer, Peers as PeersList, Send, Sender, TaskView};
use airband_core::radio::wire::{Endpoint, Method, Refusal};
use airband_core::relay::{Call, Keys, Route};

/// How long a call to another computer may take: longer than a held `SubscribeToTask`.
const CALL_WITHIN: Duration = Duration::from_secs(45);
/// The pause after a follow of a task that failed to reach the other computer, doubling to the longest.
const FIRST_PAUSE: Duration = Duration::from_secs(2);
const LONGEST_PAUSE: Duration = Duration::from_secs(60);

/// What the agent that asked is told when the other computer no longer has its task.
pub(super) const LOST: &str = "Its answer cannot come back: airband on {computer} no longer has this task, most likely because it restarted (for an update) while the agent there had it. That agent may have done some or all of what you asked. Ask again if you still need the answer.";

/// Why a call did not come back answered.
#[derive(Debug)]
pub(in crate::tower) enum NotCalled {
    Unreachable(String),
    OtherVersion,
}

/// Where another computer takes the pair's sealed calls straight, on his own networks, as its cards said.
#[derive(Debug, Clone, Default)]
pub(super) struct Direct {
    pub(super) addrs: Vec<String>,
    /// When none of them could be reached: the relay alone is tried for a while after.
    pub(super) failed: Option<std::time::Instant>,
    /// The address that answered last: tried first.
    pub(super) last: Option<String>,
    /// The addresses that did not answer when last tried, said in the log once until one answers again.
    pub(super) down: std::collections::HashSet<String>,
    /// When its cards were last asked for its addresses here, while it has given none.
    pub(super) asked: Option<std::time::Instant>,
}

/// How long after asking a computer for its addresses, and being given none, it is asked again.
const ASK_ADDRESSES_AGAIN: Duration = Duration::from_secs(300);

/// How quickly an address on his network that is not there is given up on: long enough for a computer under
/// heavy load to connect across his own network.
const DIRECT_CONNECT: Duration = Duration::from_millis(1500);
/// How long the relay alone is tried after none of a computer's addresses on his networks could be reached.
const DIRECT_AGAIN: Duration = Duration::from_secs(60);

/// What a computer's cards said of where it takes calls straight: kept, for the calls after.
pub(super) fn learned(app: &App, pair: &str, addrs: Vec<String>) {
    app.peers.with(|st| {
        let known = st.direct.entry(pair.to_string()).or_default();
        if known.addrs != addrs {
            let last = known.last.take().filter(|l| addrs.contains(l));
            *known = Direct { addrs, last, asked: known.asked, ..Direct::default() };
        }
    });
}

/// One request to another computer over the pair's channel toward it: its status and body. Sealed with the
/// pair's key either way: straight to the other computer when it said where it can be reached on his own
/// networks and one of those answers, otherwise through the relay, which sees sealed bytes alone.
pub(in crate::tower) async fn call(app: &App, to: &config::Peer, method: Method, path: &str, body: Value) -> Result<(u16, Value), NotCalled> {
    #[cfg(test)]
    if let Some(other) = in_process::other(&to.name) {
        let call = Call { t: now_ms(), id: airband_core::encode::random_hex(12), method, path: path.into(), body, schema: peer::SCHEMA.into(), presence: Default::default() };
        return Ok(Box::pin(inbound::answer(&other, &to.pair(), &call)).await);
    }
    learn_addresses(app, to, path).await;
    let (got, way) = call_by(app, to, method, path, body).await;
    went(app, to, &got, way);
    got
}

/// Where a computer takes calls straight is learnt from its cards, which only some calls ask for, and is kept
/// in memory alone: so before the first call to it since this tower started (and now and then while it has
/// given none), its cards are asked for, so that call and those after it can go straight.
async fn learn_addresses(app: &App, to: &config::Peer, path: &str) {
    let cards = <peer::at::Cards as Endpoint>::PATH;
    let pair = to.pair();
    let ask = path != cards
        && app.peers.with(|st| {
            let known = st.direct.entry(pair.clone()).or_default();
            let ask = known.addrs.is_empty() && known.asked.is_none_or(|at| at.elapsed() >= ASK_ADDRESSES_AGAIN);
            if ask {
                known.asked = Some(std::time::Instant::now());
            }
            ask
        });
    if !ask {
        return;
    }
    let (got, way) = call_by(app, to, <peer::at::Cards as Endpoint>::METHOD, cards, Value::Null).await;
    went(app, to, &got, way);
    if let Ok((200, body)) = got
        && let Ok(c) = serde_json::from_value::<peer::Cards>(body)
    {
        learned(app, &pair, c.direct);
    }
}

/// A link to a computer not called since this tower started.
pub(super) fn link_unknown(computer: &str) -> airband_core::radio::PeerLink {
    airband_core::radio::PeerLink { computer: computer.into(), reachable: None, way: None, ok_at: None, error: None, error_at: None }
}

/// What a call came to, kept as the link's state: an answer of any kind is a call that got through, by the way
/// it went. A change in whether it gets through is logged, once.
fn went(app: &App, to: &config::Peer, got: &Result<(u16, Value), NotCalled>, way: airband_core::radio::LinkWay) {
    let pair = to.pair();
    let now = now_ms();
    let changed = app.peers.with(|st| {
        let link = st.links.entry(pair.clone()).or_insert_with(|| link_unknown(&to.name));
        let was = (link.reachable, link.way);
        match got {
            Ok(_) | Err(NotCalled::OtherVersion) => {
                link.reachable = Some(true);
                link.way = Some(way);
                link.ok_at = Some(now);
            }
            Err(NotCalled::Unreachable(why)) => {
                link.reachable = Some(false);
                link.error = Some(airband_core::prose::clip(why, 200));
                link.error_at = Some(now);
            }
        }
        (was != (link.reachable, link.way)).then(|| link.clone())
    });
    if let Some(link) = changed {
        match (link.reachable, link.way) {
            (Some(true), Some(way)) => log(format!("{}: reached {}", tag(&pair), if way == airband_core::radio::LinkWay::Direct { "straight" } else { "through the relay" })),
            _ => log(format!("{}: not reached ({})", tag(&pair), link.error.as_deref().unwrap_or("?"))),
        }
    }
}

/// The order another computer's addresses are tried in, from this one: the one that answered last; then those on
/// a network this computer is on itself; other private ones; anything else; and an address on a private network
/// laid over the internet (100.64.0.0/10) last, and only when this computer has one there too: from one that has
/// none it never answers. Two computers on one network reach each other there, not through the overlay.
pub(super) fn ranked(addrs: &[String], own: &[(std::net::Ipv4Addr, std::net::Ipv4Addr)], last: Option<&str>) -> Vec<String> {
    let overlay = |a: std::net::Ipv4Addr| a.octets()[0] == 100 && (64..128).contains(&a.octets()[1]);
    let on_overlay = own.iter().any(|(a, _)| overlay(*a));
    let host = |url: &str| url.split("://").nth(1).and_then(|rest| rest.split([':', '/']).next()).and_then(|h| h.parse::<std::net::Ipv4Addr>().ok());
    let mut kept: Vec<(u8, String)> = addrs
        .iter()
        .filter_map(|url| {
            let rank = match host(url) {
                _ if last == Some(url.as_str()) => 0,
                Some(a) if overlay(a) => {
                    if !on_overlay {
                        return None;
                    }
                    4
                }
                Some(a) if own.iter().any(|(mine, mask)| u32::from(*mine) & u32::from(*mask) == u32::from(a) & u32::from(*mask)) => 1,
                Some(a) if a.is_private() => 2,
                _ => 3,
            };
            Some((rank, url.clone()))
        })
        .collect();
    kept.sort_by_key(|(rank, _)| *rank);
    kept.into_iter().map(|(_, url)| url).collect()
}

/// [`call`], and the way it last tried: straight, or the relay.
async fn call_by(app: &App, to: &config::Peer, method: Method, path: &str, body: Value) -> (Result<(u16, Value), NotCalled>, airband_core::radio::LinkWay) {
    use airband_core::radio::LinkWay::{Direct, Relay};
    let keys = match Keys::derive_peer(&to.secret, to.side.other()) {
        Ok(keys) => keys,
        Err(why) => return (Err(NotCalled::Unreachable(why)), Relay),
    };
    let pair = to.pair();
    let known = app.peers.look(|st| st.direct.get(&pair).filter(|d| d.failed.is_none_or(|at| at.elapsed() >= DIRECT_AGAIN)).map(|d| (d.addrs.clone(), d.last.clone())));
    let direct = known.map(|(addrs, last)| ranked(&addrs, &config::own_nets(), last.as_deref())).unwrap_or_default();
    for base in &direct {
        let call = Call { t: now_ms(), id: airband_core::encode::random_hex(12), method, path: path.into(), body: body.clone(), schema: peer::SCHEMA.into(), presence: Default::default() };
        match straight(&keys, base, &call).await {
            Straight::Answered(answer) => {
                let again = app.peers.with(|st| {
                    st.direct.get_mut(&pair).is_some_and(|d| {
                        d.failed = None;
                        d.last = Some(base.clone());
                        d.down.remove(base)
                    })
                });
                if again {
                    log(format!("{}: {base} answers again", tag(&pair)));
                }
                return (answer, Direct);
            }
            Straight::NotTaken(why) => {
                down(app, &pair, base, &why);
                continue;
            }
            // it may have been taken, and its answer lost: not sent again another way. The way straight is let be
            // for a while, so the calls after it go through the relay
            Straight::Lost(why) => {
                down(app, &pair, base, &why);
                app.peers.with(|st| st.direct.get_mut(&pair).map(|d| d.failed = Some(std::time::Instant::now())));
                return (Err(NotCalled::Unreachable(why)), Direct);
            }
        }
    }
    if !direct.is_empty() {
        app.peers.with(|st| st.direct.get_mut(&pair).map(|d| d.failed = Some(std::time::Instant::now())));
    }
    (through_relay(&keys, to, method, path, body).await, Relay)
}

/// An address of another computer did not answer: said in the log the first time, with why, until it answers again.
fn down(app: &App, pair: &str, base: &str, why: &str) {
    let first = app.peers.with(|st| st.direct.get_mut(pair).is_some_and(|d| d.down.insert(base.to_string())));
    if first {
        log(format!("{}: {base} did not answer ({why})", tag(pair)));
    }
}

/// A call through the relay the other computer pulls at.
async fn through_relay(keys: &Keys, to: &config::Peer, method: Method, path: &str, body: Value) -> Result<(u16, Value), NotCalled> {
    // where the other computer pulls; one that said none is reached at no relay this build knows of
    let relay = to.relay.clone().ok_or_else(|| NotCalled::Unreachable("it pulls at no relay, and was not reached straight".into()))?;
    let call = Call { t: now_ms(), id: airband_core::encode::random_hex(12), method, path: path.into(), body, schema: peer::SCHEMA.into(), presence: Default::default() };
    let sealed = keys.seal_call(&call);
    let (url, auth) = (keys.to(&relay, Route::Call), keys.as_radio());
    let got = tokio::task::spawn_blocking(move || {
        let client = airband_io::http::Client::new(CALL_WITHIN);
        let ask = airband_io::http::Ask::post(url).header("authorization", auth).bytes("application/octet-stream", sealed);
        client.send(ask).map_err(|e| e.to_string()).and_then(|mut r| Ok((r.status().as_u16(), r.body_mut().read_to_vec().map_err(|e| e.to_string())?)))
    })
    .await
    .map_err(|e| NotCalled::Unreachable(e.to_string()))?
    .map_err(NotCalled::Unreachable)?;
    match got {
        (200, bytes) => {
            let answer = keys.open_answer(&bytes, &call.id).ok_or_else(|| NotCalled::Unreachable("its answer did not open".into()))?;
            if let Ok(Refusal::OtherVersion { .. }) = serde_json::from_value::<Refusal>(answer.body.clone()) {
                return Err(NotCalled::OtherVersion);
            }
            Ok((answer.status, answer.body))
        }
        (status, _) => Err(NotCalled::Unreachable(format!("the relay answered {status}"))),
    }
}

/// What came of a call sent straight to another computer on his network.
enum Straight {
    Answered(Result<(u16, Value), NotCalled>),
    /// It was not taken there (nothing answered, or it was refused before it was opened): another way may try.
    NotTaken(String),
    /// It may have been taken and its answer lost.
    Lost(String),
}

/// One call sent straight to `base`, the other computer's address on his network, as a radio sends one to its
/// tower there: sealed, to the pair's sealed route.
async fn straight(keys: &Keys, base: &str, call: &Call) -> Straight {
    let (url, sealed, id) = (keys.straight(base), keys.seal_call(call), call.id.clone());
    let got = tokio::task::spawn_blocking(move || {
        let client = airband_io::http::Client::quick(CALL_WITHIN, DIRECT_CONNECT);
        client.send(airband_io::http::Ask::post(url).bytes("application/octet-stream", sealed)).and_then(|mut r| Ok((r.status().as_u16(), r.body_mut().read_to_vec()?)))
    })
    .await;
    match got {
        Ok(Ok((200, bytes))) => match keys.open_answer(&bytes, &id) {
            Some(answer) if matches!(serde_json::from_value::<Refusal>(answer.body.clone()), Ok(Refusal::OtherVersion { .. })) => Straight::Answered(Err(NotCalled::OtherVersion)),
            Some(answer) => Straight::Answered(Ok((answer.status, answer.body))),
            None => Straight::Lost("its answer did not open".into()),
        },
        // not served there, or not opened: nothing of it was done
        Ok(Ok((status, _))) => Straight::NotTaken(format!("it answered {status}")),
        Ok(Err(e @ airband_io::http::Error::NotThere)) => Straight::NotTaken(e.to_string()),
        Ok(Err(e)) => Straight::Lost(e.to_string()),
        Err(e) => Straight::Lost(e.to_string()),
    }
}

/// What a task with an agent on this same computer is kept under, where another computer's is under its pair's
/// name (16 hex characters, so never this).
pub(super) const HERE: &str = "here";

/// Where a message goes: an agent on this computer, by this tower's own delivery, or another computer, over the
/// pair's channel toward it.
#[derive(Clone)]
pub(super) enum Toward {
    Here,
    Peer(config::Peer),
}

impl Toward {
    fn pair(&self) -> String {
        match self {
            Toward::Here => HERE.into(),
            Toward::Peer(p) => p.pair(),
        }
    }
    /// Where the tasks kept under `pair` went, while that is still linked.
    fn of(app: &App, pair: &str) -> Option<Toward> {
        if pair == HERE {
            return Some(Toward::Here);
        }
        app.cfg().peers.iter().find(|p| p.pair() == pair).cloned().map(Toward::Peer)
    }
}

/// An A2A call to another computer, or to this one's own agents, answered as its result type.
async fn rpc<T: serde::de::DeserializeOwned>(app: &Arc<App>, to: &Toward, request: a2a::Call) -> Result<T, NotCalled> {
    rpc_said(app, to, request).await?.map_err(|e| NotCalled::Unreachable(format!("error {}", e.code)))
}

/// The same, with the other computer's own error kept: it answered, and said no.
async fn rpc_said<T: serde::de::DeserializeOwned>(app: &Arc<App>, to: &Toward, request: a2a::Call) -> Result<Result<T, a2a::RpcError>, NotCalled> {
    let body = serde_json::to_value(a2a::Request::new(airband_core::encode::random_hex(8), request)).unwrap_or_default();
    let (method, path) = (<peer::at::A2a as Endpoint>::METHOD, <peer::at::A2a as Endpoint>::PATH);
    let (status, answer) = match to {
        // answered as another computer's tower would answer it, by this one, for an agent here
        Toward::Here => {
            let call = Call { t: now_ms(), id: airband_core::encode::random_hex(12), method, path: path.into(), body, schema: peer::SCHEMA.into(), presence: Default::default() };
            Box::pin(inbound::answer(app, HERE, &call)).await
        }
        Toward::Peer(p) => call(app, p, method, path, body).await?,
    };
    if status != 200 {
        return Err(NotCalled::Unreachable(format!("it answered {status}")));
    }
    let answer: a2a::Response = serde_json::from_value(answer).map_err(|e| NotCalled::Unreachable(e.to_string()))?;
    Ok(answer.read::<T>())
}

/// Which agent here is asking: the id a holder gave it, the id its delivery command runs with, or a session whose
/// process it runs under. One known by none of them is not named.
pub(in crate::tower) fn sender(inner: &Inner, from: &Sender) -> Option<(String, String, TeamId)> {
    let by_id = |id: &str| inner.find(id).map(|s| (s.agent.id.clone(), s.callsign.text(), s.team.clone()));
    from.held.as_deref().and_then(by_id).or_else(|| from.agent.as_deref().and_then(by_id)).or_else(|| from.ancestors.iter().find_map(|pid| inner.sessions.iter().find(|s| s.agent.pid == Some(*pid)).map(|s| (s.agent.id.clone(), s.callsign.text(), s.team.clone()))))
}

// A running agent may have cached its tools before the user enabled Send Now.
// Tell the sender on discovery and on an ordinary send, never in the recipient's message.
const SEND_NOW_HINT: &str = "Blocked by an overdue reply? One brief same-thread follow-up with send_now=true can stop the current turn. Don't repeat the task. CLI fallback: airband send --send-now --thread.";

fn view_of(id: &str, t: &Outbound) -> TaskView {
    TaskView { send_now_hint: None, id: id.into(), to: t.to.clone(), thread: t.thread.clone(), state: t.state, reply: t.reply.clone(), note: t.note.clone(), files: t.answer_files.iter().map(|k| k.path.display().to_string()).collect() }
}

/// `POST /v1/agent/send`: answered at once with the task. A message that names a file from where his secrets
/// live is held, under a task id of its own, until he answers the card that asks him to let it go ([`files`]).
pub(in crate::tower) async fn send(app: &Arc<App>, mut ask: Send) -> TaskView {
    let cfg = app.cfg();
    let asker = sender(&app.read(), &ask.from);
    let hop = asker.as_ref().map_or(1, |(id, _, _)| app.peers.look(|st| st.hop_for(id)));
    let thread = ask.thread.clone().or_else(|| asker.as_ref().and_then(|(id, _, _)| app.peers.look(|st| st.thread_for(id)))).unwrap_or_else(airband_core::encode::uuid_v4);
    let asker_id = asker.as_ref().map(|a| a.0.clone()).unwrap_or_default();
    let refused = |refused: Refused, to: &Address, toward: Option<&Toward>| refuse(app, refused, to, toward, hop, &thread, &asker_id);
    let Some((asker_id, callsign, team)) = asker.clone() else { return refused(Refused::UnknownSender, &ask.to, None) };
    if !cfg.peers_on {
        return refused(Refused::Off, &ask.to, None);
    }
    if ask.send_now && (ask.start || !app.read().find(&asker_id).is_some_and(|s| s.can_interrupt)) {
        return refused(Refused::CannotInterrupt, &ask.to, None);
    }
    if ask.text.trim().is_empty() && ask.files.is_empty() {
        return refused(Refused::Empty, &ask.to, None);
    }
    let station = config::station(&cfg);
    // When starting a new agent on this computer without naming a team, default to the asking agent's own team.
    if ask.start && ask.to.agent.trim().is_empty() && (ask.to.anywhere_at_all() || ask.to.computer.trim().eq_ignore_ascii_case(&station))
        && let Some(own_team) = app.read().team_name(&team).map(String::from)
    {
        ask.to.agent = own_team;
    }
    let (toward, mut to_id) = match where_to(app, &cfg, &station, &asker_id, &ask).await {
        Ok((toward, to, to_id)) => {
            ask.to = to;
            (toward, to_id)
        }
        Err((no, here)) => return refused(no, &ask.to, here.then_some(&Toward::Here)),
    };
    let origin = family(&app.read(), &asker_id);
    // Validate before offering files or opening an approval card. Anywhere lookup already
    // checked the cards. A named computer ordinarily resolves the address itself.
    if let Toward::Peer(peer) = &toward && !ask.start && to_id.is_none() && (origin.worker || ask.send_now || !ask.files.is_empty()) {
        let Some(cards) = cards_of(app, peer).await else {
            return refused(Refused::Unreachable, &ask.to, Some(&toward));
        };
        let (found, _) = called(&cards, &ask.to.agent.to_lowercase());
        if let [(id, _)] = found.as_slice() {
            let card = cards.iter().find(|c| c.agent == *id);
            if ask.send_now && card.is_none_or(|c| c.can_interrupt.is_none()) {
                return refused(Refused::OtherVersion, &ask.to, Some(&toward));
            }
            let allowed = ask.send_now || card.is_some_and(|c| remote_card_allowed(app, Some(&asker_id), &origin, &peer.name, c));
            if !allowed {
                return refused(Refused::NoSuchAgent { names: Vec::new() }, &ask.to, Some(&toward));
            }
            to_id = Some(id.clone());
        } else if !found.is_empty() {
            return refused(Refused::Several { names: found.into_iter().map(|(_, name)| name).collect() }, &ask.to, Some(&toward));
        }
    }
    if (origin.worker || ask.send_now) && (ask.start || to_id.is_none()) {
        return refused(Refused::NoSuchAgent { names: Vec::new() }, &ask.to, Some(&toward));
    }
    if !peer::hop_allowed(hop) {
        return refused(Refused::HopLimit { hop }, &ask.to, Some(&toward));
    }
    if app.peers.look(|st| st.stopped.contains(&thread)) {
        return refused(Refused::Stopped, &ask.to, Some(&toward));
    }
    // the files it names, by the rule for what an agent may send him: before anything is counted or sent
    let cwd = app.read().find(&asker_id).and_then(|s| s.agent.cwd.clone());
    let named = match files::named(app, &asker_id, cwd.as_deref().map(std::path::Path::new), &ask.files, ask.secret && !ask.files.is_empty()).await {
        Ok(named) => named,
        Err(no) => return refused(no, &ask.to, Some(&toward)),
    };
    let reason = ask.reason.as_deref().map(str::trim).filter(|r| !r.is_empty()).map(String::from);
    // a secret transfer goes only with a reason he reads on the card that asks him: one that names a file from
    // where his secrets live is told which
    let secret = named.iter().any(files::Named::secret);
    if secret && reason.is_none() {
        let no = match files::first_secret(&named) {
            Some(file) => Refused::File { file: file.to_string(), why: airband_core::agent::NotShared::Private },
            None => Refused::NeedsReason,
        };
        return refused(no, &ask.to, Some(&toward));
    }
    if let Err(why) = app.peers.with(|st| st.limits_out.entry(toward.pair()).or_default().admit(&thread)) {
        return refused(Refused::Paused { why }, &ask.to, Some(&toward));
    }
    let offered = match files::offer_all(app, &toward.pair(), &named).await {
        Ok(offered) => offered,
        Err(no) => return refused(no, &ask.to, Some(&toward)),
    };
    let start_as = if ask.start {
        let mut opts = ask.start_as.unwrap_or_default();
        // Inherit commensurate bypass permissions strictly from the tower's own records of the asking agent,
        // never from raw MCP input.
        opts.bypass = parent_has_bypass(app, &asker_id).await;
        (!opts.is_empty()).then_some(opts)
    } else {
        None
    };
    let going = Going { send_now: ask.send_now, toward, to: ask.to, to_id, thread, hop, asker: asker_id, callsign, team, station, text: ask.text, start: ask.start, start_as };
    match reason.filter(|_| secret) {
        Some(reason) => hold(app, going, offered, reason, ask.secret),
        None => go(app, going, offered).await,
    }
}

/// A message that was not sent, as the agent that asked is told it, kept so `airband task` can read it.
fn refuse(app: &App, refused: Refused, to: &Address, toward: Option<&Toward>, hop: u8, thread: &str, asker: &str) -> TaskView {
    let id = airband_core::encode::uuid_v4();
    log(format!("a message for another agent was not sent ({}, hop {hop})", ended_why(TaskState::Rejected, Some(&refused))));
    let t = Outbound { send_now: false, pair: toward.map(Toward::pair).unwrap_or_default(), to: to.clone(), to_id: None, thread: thread.into(), asker: asker.into(), line: None, state: TaskState::Rejected, note: Note { refused: Some(refused), hop, ..Note::default() }, reply: None, reply_line: None, reply_from: None, told: true, waiters: 0, back: false, answer_files: Vec::new(), files_failed: false, rev: 0 };
    let view = view_of(&id, &t);
    app.peers.with(|st| st.outbound.insert(id, t));
    view
}

/// A message on its way, once it is known where it goes and that it may.
pub(super) struct Going {
    send_now: bool,
    toward: Toward,
    to: Address,
    to_id: Option<String>,
    thread: String,
    hop: u8,
    asker: String,
    callsign: String,
    team: TeamId,
    station: String,
    text: String,
    start: bool,
    start_as: Option<peer::StartOptions>,
}

/// Whether the asking agent currently runs in its own tool's widest (bypass / skip-permissions / full-access)
/// permission mode, checked from the tower's own live settings and held records.
async fn parent_has_bypass(app: &Arc<App>, asker_id: &str) -> bool {
    if let Ok(settings) = crate::tower::agent_settings::of(app, asker_id).await {
        return settings.settings.iter().any(|row| {
            row.role == airband_core::settings::Role::Access
                && row.now.as_deref().is_some_and(|now| row.choices.iter().any(|c| c.id == now && c.widest))
        });
    }
    // Fallback when a held agent's holder socket cannot be queried (e.g. unit tests): check its recorded mode.
    let (harness, mode) = {
        let inner = app.read();
        let harness = inner.find(asker_id).map(|s| s.agent.harness.clone()).unwrap_or_default();
        let mode = inner.kept_held(asker_id).and_then(|k| k.mode);
        (harness, mode)
    };
    let Some(mode) = mode else { return false };
    crate::tower::agent_settings::declared(&harness, None)
        .iter()
        .any(|r| r.role == airband_core::settings::Role::Access && r.widest.iter().any(|w| w == &mode))
}

impl Going {
    /// Who it is from, and who it is for, as the ends of its line.
    fn ends(&self) -> (PeerEnd, PeerEnd) {
        let reader = if matches!(self.toward, Toward::Here) { here_end(&self.station, &self.to.agent, self.to_id.as_deref()) } else { there_end(&self.to.computer, &self.to.agent, self.to_id.as_deref()) };
        (here_end(&self.station, &self.callsign, Some(&self.asker)), reader)
    }
}

/// Send it, with the files offered for it: answered with the task the other side gave it.
async fn go(app: &Arc<App>, g: Going, offered: Vec<airband_core::peer::files::PeerFile>) -> TaskView {
    let Going { send_now, toward, to, to_id, thread, hop, asker, callsign, team, station, text, start, start_as } = &g;
    let refused = |refused: Refused| {
        files::take_back(app, &offered);
        refuse(app, refused, to, Some(toward), *hop, thread, asker)
    };
    if *send_now && !app.read().find(asker).is_some_and(|s| s.can_interrupt) {
        return refused(Refused::CannotInterrupt);
    }
    let identity = family(&app.read(), asker);
    // A held transfer can outlive a change to the sender's parent. A worker's
    // destination must still be a pinned, supported session when the message goes.
    if identity.worker && (*start || to_id.is_none()) {
        return refused(Refused::NoSuchAgent { names: Vec::new() });
    }
    let teammate = Teammate { send_now: *send_now, family: Some(identity), to_id: to_id.clone(), computer: station.clone(), agent: asker.clone(), callsign: callsign.clone(), hop: *hop, to: Some(to.agent.clone()), start: *start, start_as: start_as.clone() };
    let mut message = a2a::Message { message_id: airband_core::encode::uuid_v4(), context_id: Some(thread.clone()), task_id: None, role: a2a::Role::User, parts: vec![a2a::Part::text(text.clone())], metadata: None, extensions: Vec::new(), reference_task_ids: Vec::new() }.with(peer::TEAMMATE, &teammate);
    if !offered.is_empty() {
        message = message.with(airband_core::peer::files::FILES, &airband_core::peer::files::Attached { files: offered.clone() });
    }
    let message_id = message.message_id.clone();
    let sent = rpc::<a2a::SendMessageResponse>(app, toward, a2a::Call::SendMessage(Box::new(a2a::SendMessageRequest { message, metadata: None }))).await;
    let task = match sent {
        Ok(a2a::SendMessageResponse::Task(task)) => task,
        Ok(a2a::SendMessageResponse::Message(_)) => return refused(Refused::Unreachable),
        Err(NotCalled::OtherVersion) => return refused(Refused::OtherVersion),
        Err(NotCalled::Unreachable(why)) => {
            log(format!("{}: could not be reached ({why})", tag(&toward.pair())));
            return refused(Refused::Unreachable);
        }
    };
    let mut note = task.said_by::<Note>(peer::TEAMMATE).unwrap_or(Note { hop: *hop, ..Note::default() });
    // the names a refusal offers are named as list_agents names them, on the computer that has them
    note.refused = note.refused.map(|r| at_computer(r, &to.computer));
    if task.status.state == TaskState::Rejected {
        return refused(note.refused.unwrap_or(Refused::TurnedAway));
    }
    if !matches!(toward, Toward::Here) {
        let (writer, reader) = g.ends();
        let transfer = files::transfer(&writer, &reader, &offered, false);
        let pictures = files::pictures(app, &offered).await;
        let line = PeerLine { wrote: true, ..peer_line(thread, Some(asker), false, writer, reader) };
        line_with(&mut app.change(), &message_id, Some(team.clone()), text, line, transfer, pictures);
    }
    log(format!("{}: agent {} sent task {} ({} characters, hop {hop}{}): {:?}", tag(&toward.pair()), short_id(asker), short_id(&task.id), text.chars().count(), files::count(&offered), task.status.state));
    let t = Outbound { send_now: *send_now, pair: toward.pair(), to: to.clone(), to_id: to_id.clone(), thread: thread.clone(), asker: asker.clone(), line: Some(message_id.clone()), state: task.status.state, note, reply: None, reply_line: None, reply_from: None, told: false, waiters: 0, back: false, answer_files: Vec::new(), files_failed: false, rev: 0 };
    let mut view = view_of(&task.id, &t);
    if !send_now && !start && matches!(view.state, TaskState::Submitted | TaskState::Working)
        && matches!(view.note.waiting, None | Some(Waiting::Queued))
        && app.read().find(asker).is_some_and(|s| s.can_interrupt) {
        view.send_now_hint = Some(SEND_NOW_HINT.into());
    }
    let ended = t.state.ended();
    app.peers.with(|st| st.outbound.insert(task.id.clone(), t));
    if ended {
        finish(app, &task.id).await;
    } else {
        let (app2, id) = (app.clone(), task.id.clone());
        app.tasks.now("following a task on another computer", async move { follow(&app2, &id).await });
    }
    view
}

/// A secret transfer, held under a task id of its own while the card on his phone asks him to let its files go.
/// Allowed, it goes as any message does, and the id the agent was given finds the task it became; refused, run
/// out or taken back, nothing goes and the agent is told.
fn hold(app: &Arc<App>, g: Going, offered: Vec<airband_core::peer::files::PeerFile>, reason: String, marked: bool) -> TaskView {
    let id = airband_core::encode::uuid_v4();
    let (writer, reader) = g.ends();
    let party = |e: &PeerEnd| airband_core::radio::PeerParty { computer: e.computer.clone(), agent: e.agent.clone() };
    let destination = airband_core::peer::files::Destination { pair: g.toward.pair(), to: g.to.clone() };
    let t = Outbound { send_now: g.send_now, pair: g.toward.pair(), to: g.to.clone(), to_id: g.to_id.clone(), thread: g.thread.clone(), asker: g.asker.clone(), line: None, state: TaskState::Submitted, note: Note { hop: g.hop, waiting: Some(Waiting::Approval), ..Note::default() }, reply: None, reply_line: None, reply_from: None, told: false, waiters: 0, back: false, answer_files: Vec::new(), files_failed: false, rev: 0 };
    let view = view_of(&id, &t);
    app.peers.with(|st| st.outbound.insert(id.clone(), t));
    let fingerprint = airband_core::peer::files::fingerprint(offered.iter().map(|f| f.sha256.as_str()));
    let (approval, expires) = files::ask_him(app, files::Asking { task: &id, agent: &g.asker, files: &offered, marked, reason: &reason, from: party(&writer), to: party(&reader), team: g.team.clone(), destination: destination.clone() });
    let app2 = app.clone();
    app.tasks.now("a message waiting for the user to approve a secret file", async move {
        let app = app2;
        let allowed = files::approved(&app, &id, &approval, &fingerprint, &destination, expires).await;
        // taken back meanwhile: nothing goes, and it has said so
        if app.peers.look(|st| st.outbound.get(&id).is_none_or(|t| t.state.ended())) {
            files::take_back(&app, &offered);
            return;
        }
        if !allowed {
            files::take_back(&app, &offered);
            app.peers.with(|st| {
                let rev = st.next_rev();
                if let Some(t) = st.outbound.get_mut(&id) {
                    (t.state, t.note.refused, t.note.waiting, t.rev) = (TaskState::Rejected, Some(Refused::NotApproved), None, rev);
                }
            });
            finish(&app, &id).await;
            return;
        }
        // the transfer goes under the approval it was given
        let offered: Vec<airband_core::peer::files::PeerFile> = offered.into_iter().map(|f| airband_core::peer::files::PeerFile { approval: Some(approval.clone()), ..f }).collect();
        let sent = go(&app, g, offered).await;
        app.peers.with(|st| {
            let rev = st.next_rev();
            match sent.note.refused.clone() {
                // it could not go after all: the id it was given says why
                Some(refused) => {
                    if let Some(t) = st.outbound.get_mut(&id) {
                        (t.state, t.note.refused, t.note.waiting, t.rev) = (TaskState::Rejected, Some(refused), None, rev);
                    }
                }
                None => {
                    st.outbound.remove(&id);
                    st.aliases.insert(id.clone(), sent.id.clone());
                    if let Some(t) = st.outbound.get_mut(&sent.id) {
                        t.rev = rev;
                    }
                }
            }
        });
        if sent.note.refused.is_some() {
            finish(&app, &id).await;
        }
    });
    view
}

/// The task an id the agent was given stands for: itself, or the task a message held for his approval became.
fn task_of_id(app: &App, id: &str) -> String {
    app.peers.look(|st| st.aliases.get(id).cloned()).unwrap_or_else(|| id.to_string())
}

/// The names a refusal from `computer` offers, as `<computer>/<agent>`.
fn at_computer(refused: Refused, computer: &str) -> Refused {
    let at = |names: Vec<String>| names.into_iter().map(|agent| Address { computer: computer.into(), agent }.to_string()).collect();
    match refused {
        Refused::Several { names } => Refused::Several { names: at(names) },
        Refused::NoSuchAgent { names } => Refused::NoSuchAgent { names: at(names) },
        other => other,
    }
}

/// Where a message goes, and the agent it is for there: by the computer it names, and with none named, the one
/// agent of that name on any of his computers. A name that finds no one, or more than one, goes nowhere: the
/// refusal names who it could be, as `<computer>/<agent>`, and the agent asks him which. By the tower's typed
/// lookup of callsigns and team names (as [`inbound::find`] does it), never guessed. A refusal says whether it
/// was this computer's.
/// Where a message goes, the agent it is for as `<computer>/<agent>`, and that agent's id on its computer when it
/// was found by it (an agent here, or one another computer's cards list).
async fn where_to(app: &Arc<App>, cfg: &config::Config, station: &str, asker: &str, ask: &Send) -> Result<(Toward, Address, Option<String>), (Refused, bool)> {
    let anywhere = ask.to.anywhere_at_all();
    let named = |name: &str| anywhere || name.eq_ignore_ascii_case(ask.to.computer.trim());
    let here = named(station);
    let peers: Vec<&config::Peer> = cfg.peers.iter().filter(|p| named(&p.name)).collect();
    let agent = ask.to.agent.trim().to_lowercase();
    let address = |computer: &str, agent: String| Address { computer: computer.into(), agent };
    match (here, peers.as_slice()) {
        (false, []) => Err((Refused::NoSuchComputer { names: std::iter::once(station.to_string()).chain(cfg.peers.iter().map(|p| p.name.clone())).collect() }, false)),
        // another computer, named: it finds the agent itself, or the team to start one in
        (false, [one]) if !anywhere => Ok((Toward::Peer((*one).clone()), ask.to.clone(), None)),
        // starting a new agent here: either this computer was named or computer was left blank
        (true, _) if ask.start => Ok((Toward::Here, address(station, ask.to.agent.trim().to_string()), None)),
        // agents here are reached here
        (true, []) if !anywhere => {
            let inner = app.read();
            let (found, others) = here_called(&inner, &agent, asker, ask.send_now);
            match found.as_slice() {
                [(id, one)] => Ok((Toward::Here, address(station, one.clone()), Some(id.clone()))),
                [] if matches_self(&inner, &agent, asker) => Err((Refused::SelfAddress, true)),
                [] => Err((Refused::NoSuchAgent { names: others.into_iter().map(|a| address(station, a).to_string()).collect() }, true)),
                several => Err((Refused::Several { names: several.iter().map(|(_, a)| address(station, a.clone()).to_string()).collect() }, true)),
            }
        }
        // no computer named, or more than one of that name: each one's agents of that name
        _ => {
            let mut found: Vec<(Toward, Address, Option<String>)> = Vec::new();
            let mut everyone: Vec<String> = Vec::new();
            if here {
                let (here_found, others) = here_called(&app.read(), &agent, asker, ask.send_now);
                found.extend(here_found.into_iter().map(|(id, a)| (Toward::Here, address(station, a), Some(id))));
                everyone.extend(others.into_iter().map(|a| address(station, a).to_string()));
            }
            for pair in peers.chunks(2) {
                for (&p, doc) in pair.iter().zip(card_pair(app, pair).await) {
                    let Some(doc) = doc else { continue };
                    let origin = family(&app.read(), asker);
                    let cards: Vec<_> = doc.agents.iter().filter_map(peer::Card::of)
                        .filter(|c| ask.send_now || remote_card_allowed(app, Some(asker), &origin, &p.name, c)).collect();
                    let (there, all) = called(&cards, &agent);
                    if ask.send_now && there.iter().any(|(id, _)| cards.iter().any(|c| c.agent == *id && c.can_interrupt.is_none())) {
                        return Err((Refused::OtherVersion, false));
                    }
                    found.extend(there.into_iter().map(|(id, a)| (Toward::Peer(p.clone()), address(&p.name, a), Some(id))));
                    everyone.extend(all.into_iter().map(|a| address(&p.name, a).to_string()));
                }
            }
            match found.len() {
                1 => Ok(found.remove(0)),
                0 if here && matches_self(&app.read(), &agent, asker) => Err((Refused::SelfAddress, true)),
                0 => Err((Refused::NoSuchAgent { names: everyone }, false)),
                _ => Err((Refused::Several { names: found.iter().map(|(_, a, _)| a.to_string()).collect() }, false)),
            }
        }
    }
}

/// The agents here that `named` (lowercase) finds, but the one asking: the agent defined in memory of that name,
/// else by callsign: those it names, or else those of the team it names (by their callsigns or the team's name). Only a miss needs the other names.
fn here_called(inner: &Inner, named: &str, asker: &str, send_now: bool) -> (Vec<(String, String)>, Vec<String>) {
    // Compute the short names once for this roster, including the caller.
    // Filtering before pairing them would give a session its neighbor's name.
    let roster = inner.names();
    let others = inner.sessions.iter().zip(roster.in_order())
        .filter(|(s, _)| s.agent.id != asker && (send_now || inner.may_message(asker, &s.agent.id)));
    let mut by_name = Vec::new();
    let mut by_team = Vec::new();
    let defined = inner.engine_names.get(named);
    for (s, name) in others.clone() {
        let found = || (s.agent.id.clone(), s.callsign.text());
        if defined == Some(&s.agent.id) || inner.defined_as.get(&s.agent.id).is_some_and(|n| n.eq_ignore_ascii_case(named)) {
            return (vec![found()], Vec::new());
        }
        if name.shown == named || s.callsign.text() == named {
            by_name.push(found());
        } else if by_name.is_empty() && (s.callsign.project == named || inner.team_name(&s.team).is_some_and(|t| t.to_lowercase() == named)) {
            by_team.push(found());
        }
    }
    let matches = if by_name.is_empty() { by_team } else { by_name };
    let suggestions = if matches.is_empty() { others.map(|(s, _)| s.callsign.text()).collect() } else { Vec::new() };
    (matches, suggestions)
}

/// Whether `named` (lowercase) resolves to the asking session itself — by its named-agent definition or callsign.
fn matches_self(inner: &Inner, named: &str, asker: &str) -> bool {
    if inner.engine_names.get(named).is_some_and(|id| id == asker)
        || inner.defined_as.get(asker).is_some_and(|n| n.eq_ignore_ascii_case(named))
    {
        return true;
    }
    let roster = inner.names();
    inner.sessions.iter().zip(roster.in_order()).any(|(s, name)| {
        s.agent.id == asker && (name.shown == named || s.callsign.text().eq_ignore_ascii_case(named))
    })
}

/// The agents on another computer that `named` (lowercase) finds, as its cards say, by callsign: those it names,
/// or else those of the team it names. Only a miss needs the other names.
fn called(cards: &[peer::Card], named: &str) -> (Vec<(String, String)>, Vec<String>) {
    let found = |c: &peer::Card| (c.agent.clone(), c.callsign.clone());
    let by_definition: Vec<_> = cards.iter().filter(|c| c.family.as_ref().and_then(|f| f.name.as_deref()).is_some_and(|n| n.eq_ignore_ascii_case(named))).map(found).collect();
    if !by_definition.is_empty() {
        return (by_definition, Vec::new());
    }
    let by_name: Vec<(String, String)> = cards.iter().filter(|c| c.callsign.to_lowercase() == named).map(found).collect();
    if !by_name.is_empty() {
        return (by_name, Vec::new());
    }
    let by_team: Vec<_> = cards.iter().filter(|c| c.team.to_lowercase() == named).map(found).collect();
    let suggestions = if by_team.is_empty() { cards.iter().map(|c| c.callsign.clone()).collect() } else { Vec::new() };
    (by_team, suggestions)
}

/// Another computer's cards document (agents, tools, teams, direct addresses), or nothing when it does not answer.
async fn cards_doc_of(app: &App, p: &config::Peer) -> Option<peer::Cards> {
    match call(app, p, <peer::at::Cards as Endpoint>::METHOD, <peer::at::Cards as Endpoint>::PATH, Value::Null).await {
        Ok((200, body)) => serde_json::from_value::<peer::Cards>(body).ok().inspect(|c| {
            learned(app, &p.pair(), c.direct.clone());
        }),
        _ => None,
    }
}

/// Ask at most two computers at once. Keep configured order even if the
/// second answers first. A fast match must still wait for possible ambiguity.
async fn card_pair(app: &App, pair: &[&config::Peer]) -> [Option<peer::Cards>; 2] {
    let (first, second) = tokio::join!(cards_doc_of(app, pair[0]), async {
        cards_doc_of(app, pair.get(1)?).await
    });
    [first, second]
}

/// Another computer's agents, as its cards say, or nothing when it does not answer.
pub(super) async fn cards_of(app: &App, p: &config::Peer) -> Option<Vec<peer::Card>> {
    cards_doc_of(app, p).await.map(|c| c.agents.iter().filter_map(peer::Card::of).collect())
}

/// Follow a task on the other computer until it ends, then bring its end back.
pub(super) async fn follow(app: &Arc<App>, id: &str) {
    let mut pause = FIRST_PAUSE;
    loop {
        let Some(pair) = app.peers.look(|st| st.outbound.get(id).filter(|t| !t.state.ended()).map(|t| t.pair.clone())) else { return };
        let Some(to) = Toward::of(app, &pair) else { return };
        if !app.cfg().peers_on {
            tokio::time::sleep(LONGEST_PAUSE).await;
            continue;
        }
        // Through the relay, follow only a few at a time so open long-polls stay under the relay channel cap.
        // Local tasks on this computer are watched in-process and do not hold a relay connection.
        let _one = if matches!(to, Toward::Peer(_)) {
            let room = app.peers.with(|st| st.following(&pair));
            let Ok(permit) = room.acquire_owned().await else { return };
            Some(permit)
        } else {
            None
        };
        let followed = rpc_said::<a2a::StreamResponse>(app, &to, a2a::Call::SubscribeToTask(a2a::TaskIdRequest { id: id.into() })).await;
        drop(_one);
        let followed = match followed {
            Ok(Err(e)) if e.kind() == Some(a2a::ErrorCode::TaskNotFound) => {
                // its tower no longer has it: it restarted with the task open, before it kept open tasks
                app.peers.with(|st| {
                    let rev = st.next_rev();
                    if let Some(t) = st.outbound.get_mut(id) {
                        let why = airband_core::template::filled(LOST, &[("computer", &t.to.computer)]);
                        (t.state, t.reply, t.note.waiting, t.rev) = (TaskState::Failed, Some(why), None, rev);
                    }
                });
                log(format!("{}: task {} is gone there", tag(&pair), short_id(id)));
                finish(app, id).await;
                return;
            }
            Ok(said) => said.map_err(|e| NotCalled::Unreachable(format!("error {}", e.code))),
            Err(e) => Err(e),
        };
        match followed {
            Ok(a2a::StreamResponse::Task(task)) => {
                pause = FIRST_PAUSE;
                if let Some(reply) = &task.status.message {
                    let recipient = app.peers.look(|st| st.outbound.get(id).map(|t| (t.asker.clone(), t.to_id.clone(), t.send_now)));
                    let Some((asker, expected, send_now)) = recipient else { return };
                    if !may_receive_reply(app, &pair, &asker, expected.as_deref(), send_now, reply).await {
                        app.peers.with(|st| {
                            let rev = st.next_rev();
                            if let Some(t) = st.outbound.get_mut(id) {
                                t.state = TaskState::Rejected;
                                t.note.refused = Some(Refused::NoSuchAgent { names: Vec::new() });
                                t.rev = rev;
                            }
                        });
                        return;
                    }
                }
                // the files its answer names are fetched before the agent that asked can read that it ended
                let came = files::answer_came(app, id, &pair, &task).await;
                app.peers.with(|st| {
                    if let Some(t) = st.outbound.get_mut(id) {
                        (t.answer_files, t.files_failed) = match came {
                            Ok(kept) => (kept, false),
                            Err(()) => (Vec::new(), true),
                        };
                    }
                });
                if taken(app, id, task) {
                    finish(app, id).await;
                    return;
                }
            }
            Err(_) => {
                tokio::time::sleep(pause).await;
                pause = (pause * 2).min(LONGEST_PAUSE);
            }
        }
    }
}

/// An older responder supplied no session identity. Only ordinary sessions can
/// receive such replies. New replies identify both endpoints of the original task.
pub(super) async fn may_receive_reply(app: &App, pair: &str, asker: &str, expected: Option<&str>, send_now: bool, reply: &a2a::Message) -> bool {
    let Some(from) = reply.said_by::<Teammate>(peer::TEAMMATE) else { return !app.read().is_worker(asker) };
    if from.send_now || from.to_id.as_deref() != Some(asker) || expected.is_some_and(|e| e != from.agent) { return false }
    // An answer to a pinned request may come from outside the usual reporting tree.
    (send_now && expected.is_some() && app.read().find(asker).is_some_and(|s| s.can_interrupt)) || inbound::allowed(app, pair, &from, Some(asker)).await
}

/// The task as the other computer now has it. Whether it has ended.
fn taken(app: &App, id: &str, task: a2a::Task) -> bool {
    app.peers.with(|st| {
        let rev = st.next_rev();
        let Some(t) = st.outbound.get_mut(id) else { return true };
        let note = task.said_by::<Note>(peer::TEAMMATE).unwrap_or_default();
        if (t.state, &t.note) != (task.status.state, &note) {
            t.rev = rev;
        }
        t.state = task.status.state;
        t.note = note;
        if let Some(reply) = &task.status.message {
            t.reply_from = reply.said_by::<Teammate>(peer::TEAMMATE);
            t.reply = Some(reply.words());
            t.reply_line = Some(reply.message_id.clone());
        }
        t.state.ended()
    })
}

/// A task ended: its answer is a line in the chat here too, and, unless the agent that asked read it already,
/// it is delivered to that agent, as from another agent. That delivery sends nothing by itself.
pub(super) async fn finish(app: &Arc<App>, id: &str) {
    let Some((t_state, reply, reply_line, asker, (to, to_id), turn, told, pair, refused, (kept, failed))) = app.peers.look(|st| st.outbound.get(id).map(|t| (t.state, t.reply.clone(), t.reply_line.clone(), t.asker.clone(), (t.to.clone(), t.to_id.clone()), Turn::back(t.note.hop, &t.thread), t.told || t.waiters > 0, t.pair.clone(), t.note.refused.clone(), (t.answer_files.clone(), t.files_failed)))) else { return };
    log(format!("{}: task {} ended {t_state:?}", tag(&pair), short_id(id)));
    let station = config::station(&app.cfg());
    if let (Some(reply), Some(reply_line)) = (&reply, &reply_line) {
        let mut inner = app.change();
        let (name, team) = (here_name(&inner, &asker).unwrap_or_default(), inner.find(&asker).map(|s| s.team.clone()));
        let writer = if pair == HERE { here_end(&station, &to.agent, to_id.as_deref()) } else { there_end(&to.computer, &to.agent, to_id.as_deref()) };
        let reader = here_end(&station, &name, Some(&asker));
        let came: Vec<airband_core::peer::files::PeerFile> = kept.iter().map(|k| k.file.clone()).collect();
        let transfer = files::transfer(&writer, &reader, &came, true);
        line_with(&mut inner, reply_line, team, reply, peer_line(&turn.thread, Some(&asker), false, writer, reader), transfer, Vec::new());
    }
    if told {
        return;
    }
    // A delivery failure isn't a message from the recipient. Feeding it back
    // as another turn can interrupt the sender and start a chain of resends.
    if reply_line.is_none() && (t_state == TaskState::Failed
        || (t_state == TaskState::Rejected && matches!(refused, Some(Refused::NoSuchAgent { .. })))) {
        let first = app.peers.with(|st| {
            let Some(t) = st.outbound.get_mut(id).filter(|t| !t.told && t.waiters == 0) else { return false };
            t.told = true;
            true
        });
        if first {
            let mut inner = app.change();
            if inner.find(&asker).is_some() {
                let reason = if t_state == TaskState::Failed { "did not confirm completion" } else { "is no longer available" };
                let notice = format!("{} {reason} (task {}). Check its history before sending more work.", to.agent, short_id(id));
                intake::enqueue(&mut inner, &asker, true, notice, Some(Kind::Fyi), Vec::new(), None);
                inner.tell();
            }
        }
        return;
    }
    let head = airband_core::template::filled(deliver::REPLY_FROM_TEAMMATE, &[("callsign", &to.agent), ("computer", &to.computer), ("task", id)]);
    let with_files = format!("{}{}", files::told(&kept, true), if failed { "\n\nIts answer came with files that could not be fetched." } else { "" });
    let head = format!("{head}\n\n");
    let words = match reply {
        Some(body) if reply_line.is_some() => Framed::new(head, body, with_files),
        // With no chat line only the tower's own status is sent.
        status => {
            let tail = match status {
                Some(reason) => reason,
                None if t_state == TaskState::Completed => with_files,
                None if refused == Some(Refused::Off) => crate::teammates::OFF.to_string(),
                None => format!("It did not get to it ({}).", ended_why(t_state, refused.as_ref())),
            };
            Framed::new(head, String::new(), tail)
        }
    };
    let line = reply_line.unwrap_or_else(|| format!("peer-{id}"));
    let (reply_from, reply_to_interrupt) = app.peers.look(|st| st.outbound.get(id).map(|t| (t.reply_from.clone().map(|from| (pair, from)), t.send_now))).unwrap_or_default();
    hand(app, Pending { sent_at: None, agent: asker, words, line, turn, task: None, reply_from, reply_to_interrupt });
}

/// Why a task ended without an answer, for the agent that asked: the state and the typed reason, as data
/// written out.
fn ended_why(state: TaskState, refused: Option<&Refused>) -> String {
    let state = serde_json::to_value(state).ok().and_then(|v| v.as_str().map(String::from)).unwrap_or_default();
    match refused.and_then(|r| serde_json::to_value(r).ok()).and_then(|v| v.get("refused").and_then(Value::as_str).map(String::from)) {
        Some(why) => format!("{state}, {why}"),
        None => state,
    }
}

/// `GET /v1/agent/task/{id}`: held open up to `wait` seconds until it changes. Its end read here is not also
/// delivered.
pub(in crate::tower) async fn view(app: &App, asked: &str, wait: u64) -> Option<TaskView> {
    let id = &task_of_id(app, asked);
    let rev = |app: &App| app.peers.look(|st| st.outbound.get(id).map(|t| (t.rev, t.state.ended())));
    let (was, ended) = rev(app)?;
    if wait > 0 && !ended {
        app.peers.with(|st| st.outbound.get_mut(id).map(|t| t.waiters += 1));
        let until = tokio::time::Instant::now() + Duration::from_secs(wait.min(airband_core::radio::wire::FeedQuery::WAIT_MOST as u64));
        let mut changes = app.peers.watch();
        while rev(app).is_some_and(|(r, _)| r == was) {
            if tokio::time::timeout_at(until, changes.changed()).await.is_err() {
                break;
            }
        }
        // No longer waiting, and told if it ended, in one step: between two, its answer would be found neither
        // waited on nor read, and be delivered as well.
        app.peers.with(|st| {
            if let Some(t) = st.outbound.get_mut(id) {
                t.waiters = t.waiters.saturating_sub(1);
                t.told |= t.state.ended();
            }
        });
    }
    // a message held for his approval may have gone meanwhile, as a task of its own
    let id = &task_of_id(app, asked);
    app.peers.with(|st| {
        let t = st.outbound.get_mut(id)?;
        if t.state.ended() {
            t.told = true;
        }
        Some(view_of(id, t))
    })
}

/// `DELETE /v1/agent/task/{id}`: `CancelTask` on the other computer (or here, for an agent here).
pub(in crate::tower) async fn cancel(app: &Arc<App>, asked: &str) -> Option<TaskView> {
    let id = &task_of_id(app, asked);
    // held for his approval: nothing went, so nothing is asked of the other side; the card is over
    let held = app.peers.with(|st| {
        let rev = st.next_rev();
        let t = st.outbound.get_mut(id).filter(|t| t.note.waiting == Some(Waiting::Approval) && !t.state.ended())?;
        (t.state, t.note.waiting, t.told, t.rev) = (TaskState::Canceled, None, true, rev);
        Some(view_of(id, t))
    });
    if let Some(view) = held {
        files::let_go(app, id);
        return Some(view);
    }
    let pair = app.peers.look(|st| st.outbound.get(id).map(|t| t.pair.clone()))?;
    if let Some(to) = Toward::of(app, &pair)
        && let Ok(task) = rpc::<a2a::Task>(app, &to, a2a::Call::CancelTask(a2a::TaskIdRequest { id: id.into() })).await
    {
        taken(app, id, task);
    }
    app.peers.look(|st| st.outbound.get(id).map(|t| view_of(id, t)))
}

/// `GET /v1/agent/peers` and `POST /v1/agent/agents`: this computer and its agents but the one asking (any it
/// does not know asks as nobody of these), then each linked computer and its agents, as its cards say. Off, none
/// are listed: messages between agents through airband are off, here as between computers.
pub(in crate::tower) async fn list(app: &App, asking: Option<&Sender>) -> PeersList {
    list_on(app, asking, None, true).await
}

pub(in crate::tower) async fn list_on(app: &App, asking: Option<&Sender>, computer: Option<&str>, details: bool) -> PeersList {
    let cfg = app.cfg();
    let wanted = |name: &str| computer.is_none_or(|c| name.eq_ignore_ascii_case(c));
    let mut computers = Vec::new();
    let station = config::station(&cfg);
    let (asker_id, can_interrupt, origin) = {
        let inner = app.read();
        let asker = asking.and_then(|s| sender(&inner, s)).map(|(id, _, _)| id);
        let can_interrupt = asker.as_ref().is_some_and(|a| inner.find(a).is_some_and(|s| s.can_interrupt));
        let origin = asker.as_ref().filter(|_| !can_interrupt).map(|id| family(&inner, id));
        if cfg.peers_on && wanted(&station) {
            let open = inner.open_ids();
            let agents = inner.sessions.iter()
                .filter(|s| asker.as_deref().is_none_or(|a| a != s.agent.id && (can_interrupt || inner.may_message(a, &s.agent.id))))
                .map(|s| {
                    let org = inner.resolve_org(&s.agent.id);
                    peer::Card {
                        agent: s.agent.id.clone(),
                        callsign: s.callsign.text(),
                        team: inner.team_name(&s.team).unwrap_or_default().to_string(),
                        working: inner.state_of(s, &open) == airband_core::radio::AgentState::Working,
                        can_interrupt: details.then_some(s.can_interrupt),
                        family: details.then(|| family(&inner, &s.agent.id)),
                        harness: (details && !s.agent.harness.is_empty()).then(|| s.agent.harness.clone()),
                        model: if details { s.model.clone().or_else(|| inner.kept_held(&s.agent.id).and_then(|k| k.model)) } else { None },
                        role: (!org.role.is_empty()).then_some(org.role),
                        group: org.group,
                        reports_to: org.reports_to,
                    }
                }).collect();
            let mut teams = Vec::new();
            let mut tools = Vec::new();
            if details {
                tools = held::carried_on(&cfg);
                teams.extend(inner.teams.keys().filter_map(|id| inner.team_place(id)).map(|p| p.name));
                teams.sort();
                teams.dedup();
            }
            computers.push(Computer { name: station, here: true, agents: Some(agents), tools, teams });
        }
        (asker, can_interrupt, origin)
    };
    let peers: Vec<_> = cfg.peers.iter().filter(|p| wanted(&p.name)).collect();
    for pair in peers.chunks(2) {
        let docs = if cfg.peers_on { card_pair(app, pair).await } else { [None, None] };
        for (&p, doc) in pair.iter().zip(docs) {
            let (agents, tools, teams) = match doc {
                Some(doc) => {
                    let agents = doc.agents.iter().filter_map(peer::Card::of).filter(|c| origin.as_ref().is_none_or(|local| remote_card_allowed(app, asker_id.as_deref(), local, &p.name, c))).collect();
                    (Some(agents), doc.tools, doc.teams)
                }
                None => (None, Vec::new(), Vec::new()),
            };
            computers.push(Computer { name: p.name.clone(), here: false, agents, tools, teams });
        }
    }
    let send_now_hint = (cfg.peers_on && can_interrupt).then(|| SEND_NOW_HINT.into());
    PeersList { send_now_hint, off: !cfg.peers_on, computers }
}

/// `POST /v1/agent/manage`: an agent here asks to stop, end, archive, hide, remove, rename, or restart another agent
/// on this computer or a linked computer.
pub(in crate::tower) async fn manage(app: &Arc<App>, ask: peer::local::Manage) -> peer::Managed {
    use peer::{ManageAction, Managed};
    let cfg = app.cfg();
    let Some((asker_id, callsign, _)) = sender(&app.read(), &ask.from) else {
        return Managed::Refused { why: "airband here does not know which of its agents is asking".into() };
    };
    if !cfg.peers_on {
        return Managed::Refused { why: crate::teammates::OFF.into() };
    }
    let target = ask.to.agent.trim();
    if target.is_empty() {
        return Managed::Refused { why: "name the agent to manage".into() };
    }
    let station = config::station(&cfg);
    let origin = family(&app.read(), &asker_id);
    let from = Teammate { send_now: false, family: Some(origin.clone()), to_id: None, computer: station.clone(), agent: asker_id.clone(), callsign, hop: 1, to: Some(target.to_string()), start: false, start_as: None };
    let (toward, agent_ref) = if !ask.to.anywhere_at_all() {
        let computer = ask.to.computer.trim();
        if computer.eq_ignore_ascii_case(&station) {
            (Toward::Here, target.to_string())
        } else if let Some(peer) = cfg.peers.iter().find(|p| p.name.eq_ignore_ascii_case(computer)).cloned() {
            (Toward::Peer(peer), target.to_string())
        } else {
            let mut names = vec![station];
            names.extend(cfg.peers.iter().map(|p| p.name.clone()));
            return Managed::Refused { why: format!("no computer of that name is linked (linked: {})", names.join(", ")) };
        }
    } else {
        // Bare agent name or id: check this computer first, then linked computers.
        let lower = target.to_lowercase();
        let search_put_away = matches!(ask.action, ManageAction::Unarchive | ManageAction::Unhide | ManageAction::Remove);
        let mut found: Vec<(Toward, String, String)> = Vec::new();
        {
            let inner = app.read();
            if let Some(s) = inner.find(target) {
                if s.agent.id != asker_id || ask.action == ManageAction::Rename {
                    found.push((Toward::Here, s.agent.id.clone(), format!("{station}/{}", s.callsign.text())));
                }
            } else {
                let (here, _) = here_called(&inner, &lower, &asker_id, false);
                for (id, name) in here {
                    found.push((Toward::Here, id, format!("{station}/{name}")));
                }
                if found.is_empty() && search_put_away {
                    for a in inner.archived.iter().chain(inner.hidden.iter()) {
                        if a.id == target || a.callsign.text().to_lowercase() == lower {
                            found.push((Toward::Here, a.id.clone(), format!("{station}/{}", a.callsign.text())));
                        }
                    }
                }
            }
        }
        if found.is_empty() {
            for p in &cfg.peers {
                let Some(cards) = cards_of(app, p).await else { continue };
                if let Some(c) = cards.iter().find(|c| c.agent == target && remote_allowed(app, &origin, &p.name, c.family.as_ref())) {
                    found.push((Toward::Peer(p.clone()), c.agent.clone(), format!("{}/{}", p.name, c.callsign)));
                    continue;
                }
                let (matches, _) = called(&cards, &lower);
                for (id, name) in matches {
                    if cards.iter().find(|c| c.agent == id).is_some_and(|c| remote_allowed(app, &origin, &p.name, c.family.as_ref())) {
                        found.push((Toward::Peer(p.clone()), id, format!("{}/{}", p.name, name)));
                    }
                }
            }
        }
        match found.len() {
            1 => {
                let (toward, id, _) = found.remove(0);
                (toward, id)
            }
            0 => return Managed::Refused { why: format!("no agent has that name: {target}") },
            _ => return Managed::Refused { why: format!("several agents have that name: {}", found.iter().map(|(_, _, n)| n.as_str()).collect::<Vec<_>>().join(", ")) },
        }
    };
    let req = peer::PeerManage { from, agent: agent_ref, action: ask.action, name: ask.name };
    match toward {
        Toward::Here => inbound::manage(app, HERE, req).await,
        Toward::Peer(peer) => {
            let (method, path) = (<peer::at::Manage as Endpoint>::METHOD, <peer::at::Manage as Endpoint>::PATH);
            let body = serde_json::to_value(&req).unwrap_or_default();
            match call(app, &peer, method, path, body).await {
                Ok((200, answer)) => serde_json::from_value(answer).unwrap_or_else(|e| Managed::Refused { why: format!("could not read {}'s answer: {e}", peer.name) }),
                Ok((403 | 404, _)) => Managed::Refused { why: format!("{}'s airband is older and cannot manage agents remotely yet — update it.", peer.name) },
                Ok((status, _)) => Managed::Refused { why: format!("{} answered {status}", peer.name) },
                Err(NotCalled::OtherVersion) => Managed::Refused { why: format!("{}'s airband does not speak this protocol version", peer.name) },
                Err(NotCalled::Unreachable(why)) => Managed::Refused { why: format!("{} could not be reached ({why})", peer.name) },
            }
        }
    }
}

/// Another tower in the same test, reached by its name in place of through a relay.
#[cfg(test)]
pub(in crate::tower) mod in_process {
    use super::*;
    static OTHERS: std::sync::Mutex<Vec<(String, Arc<App>)>> = std::sync::Mutex::new(Vec::new());
    /// Calls to a computer of this name reach this tower.
    /// A tower started again under the same name takes the place of the one before.
    pub(in crate::tower) fn link(name: &str, app: &Arc<App>) {
        let mut others = crate::lock::held(&OTHERS);
        others.retain(|(n, _)| n != name);
        others.push((name.to_string(), app.clone()));
    }
    pub(super) fn other(name: &str) -> Option<Arc<App>> {
        crate::lock::held(&OTHERS).iter().find(|(n, _)| n == name).map(|(_, a)| a.clone())
    }
}
