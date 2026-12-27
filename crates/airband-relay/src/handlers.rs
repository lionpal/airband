//! What the relay does for each route: a tower opening, pulling from, answering on and closing its channel, and
//! a radio calling through it, leaving a message on it, and a tower waking its phone.
use super::*;

/// A channel opened with a pull token that is not the one on record.
fn another_tower() -> Response {
    say(StatusCode::FORBIDDEN, "that channel belongs to another tower")
}

pub(super) async fn open(State(relay): State<Arc<Relay>>, Path(channel): Path<String>, headers: HeaderMap) -> Response {
    let (true, Some(pull), Some(radio)) = (valid_channel(&channel), bearer(&headers), radio_hash_given(&headers)) else {
        return say(StatusCode::BAD_REQUEST, "a channel is 32 hex characters and needs a pull token and its radio's token hash");
    };
    let hash = token_hash(pull);
    // opening again is how a tower checks it is still known after a relay restart, and what it does when it
    // starts over or lost its connection. Another tower's pull held open is not kicked by it (Channel::contend),
    // and what it says it is still answering for stays in its hands (Channel::reopened)
    if let Some(ch) = held(&relay.channels).get_mut(&channel) {
        if !same(&ch.pull_hash, &hash) {
            return another_tower();
        }
        return match ch.opened_again(header(&headers, TOWER_HEADER), answering(&headers)) {
            Ok(()) => StatusCode::NO_CONTENT.into_response(),
            Err(why) => not_taken(why),
        };
    }
    if let Some(want) = &relay.admission {
        let given = header(&headers, ADMISSION_HEADER).unwrap_or("");
        if !same(given, want) {
            return say(StatusCode::UNAUTHORIZED, "this relay needs an admission key to open a channel");
        }
    }
    // a new channel, which anyone may ask for: so many from one address, and so many in all
    // both or neither: the relay-wide hour being used up never costs this address one of its day's pairings
    {
        let (mut limits, now) = (held(&relay.limits), Instant::now());
        let limits = &mut *limits;
        match limits::all_or_none(&mut [&mut (&mut limits.opened_by_address, &caller(&headers)), &mut (&mut limits.opened, &())], now) {
            Ok(()) => {}
            Err(0) => return say(StatusCode::TOO_MANY_REQUESTS, "too many new pairings from this address today; try again tomorrow"),
            Err(_) => return say(StatusCode::TOO_MANY_REQUESTS, "the relay is taking no new pairings for a while; try again in an hour"),
        }
    }
    // durable first: a channel the relay would forget on restart is worse than a slow answer. What is on record
    // decides whose it is, so two towers opening one name at once, here or on two relays, are told the same.
    // an open that opened nothing does not count against the address's new pairings: a tower that keeps
    // asking (the store is down, the channel was closed, or it is another's) must not lock its own address out
    // of pairing again
    let opened_nothing = || {
        let mut limits = held(&relay.limits);
        limits.opened_by_address.give_back(&caller(&headers));
        limits.opened.give_back(&());
    };
    let on_record = match relay.store.add(&channel, &hash, radio).await {
        Err(e) => {
            opened_nothing();
            return store_failed(&e, &channel, "save the channel");
        }
        // its tower closed it when the phone was unpaired: only a new pairing (a new channel) opens again
        Ok(store::Added::Closed) => {
            opened_nothing();
            return say(StatusCode::GONE, "that pairing was ended; pair again");
        }
        Ok(store::Added::Open(saved)) => saved,
    };
    if !same(&on_record.pull_hash, &hash) {
        opened_nothing();
        return another_tower();
    }
    held(&relay.channels).entry(channel).or_insert_with(|| Channel::from(on_record));
    StatusCode::CREATED.into_response()
}

/// The status the core agrees for one of its refusals. Each is a three-digit HTTP status, as a test here holds
/// every one of them to; one that were not would be a mistake in the core, not something a request can cause.
fn agreed(status: u16) -> StatusCode {
    StatusCode::from_u16(status).expect("the core's statuses for its refusals are HTTP statuses (refusals_have_http_statuses)")
}

/// A radio's request not passed on or not kept, saying why ([`CallRefused`]), with the status agreed for it.
pub(super) fn call_refused(why: CallRefused) -> Response {
    (agreed(why.status()), axum::Json(why)).into_response()
}

/// The kept message a tower says it is still answering for, if any.
fn answering(headers: &HeaderMap) -> Option<&str> {
    header(headers, ANSWERING_HEADER)
}

/// A pull refused, saying why ([`PullRefused`]).
fn not_taken(why: PullRefused) -> Response {
    (agreed(why.status()), axum::Json(why)).into_response()
}

/// The pull held open on a channel, as long as it is: dropped, by its answer or by its connection going, it is
/// no longer the one another tower is refused for.
struct Live {
    relay: Arc<Relay>,
    channel: String,
    pull: u64,
}

impl Drop for Live {
    fn drop(&mut self) {
        if let Some(ch) = held(&self.relay.channels).get_mut(&self.channel) {
            ch.pull_ended(self.pull);
        }
    }
}

pub(super) async fn pull(State(relay): State<Arc<Relay>>, Path(channel): Path<String>, headers: HeaderMap) -> Response {
    pull_for(relay, channel, headers, HOLD).await
}

/// A tower's pull, held open for `hold` at most ([`HOLD`] but in tests).
async fn pull_for(relay: Arc<Relay>, channel: String, headers: HeaderMap, hold: Duration) -> Response {
    let until = Instant::now() + hold;
    let me = {
        let mut channels = held(&relay.channels);
        let ch = match relay.as_tower(&mut channels, &channel, &headers) {
            Ok(ch) => ch,
            Err(r) => return *r,
        };
        // a tower that never says what it got would have everything handed to it again
        if let Err(why) = PullRefused::version(header(&headers, PULL_HEADER)) {
            return not_taken(why);
        }
        // another computer with the same pairing is pulling now: this one is refused, and takes nothing
        match ch.pull_begins(header(&headers, TOWER_HEADER).map(str::to_string), state::Said { got: header(&headers, GOT_HEADER), answering: answering(&headers) }) {
            Ok(me) => me,
            Err(why) => return not_taken(why),
        }
    };
    // declared after the channels are let go: dropped, the pull is no longer the live one
    let _live = Live { relay: relay.clone(), channel: channel.clone(), pull: me };
    loop {
        // what wakes this pull is listened for from while the channel is locked, before the store is read: a
        // request or a newer pull that comes while the store is read, or before this pull waits, still wakes it
        // (`notify_waiters` reaches only those already listening)
        let wake: Arc<Notify>;
        let mut woken;
        let due = {
            let mut channels = held(&relay.channels);
            let ch = match relay.as_tower(&mut channels, &channel, &headers) {
                Ok(ch) => ch,
                Err(r) => return *r,
            };
            let due = match ch.next_for(me) {
                state::Next::LetGo => return StatusCode::NO_CONTENT.into_response(),
                state::Next::Request(id, sealed) => return ([(REQUEST_HEADER, id), (airband_core::relay::REPLY_LIMIT_HEADER, airband_core::relay::MAX_REPLY.to_string())], sealed).into_response(),
                state::Next::LookForKept(seen) => Some(seen),
                state::Next::Wait => None,
            };
            wake = ch.wake.clone();
            woken = Box::pin(wake.notified());
            woken.as_mut().enable();
            due
        };
        if let Some(seen) = due {
            // a store slow to answer never holds the pull past its time: unanswered, it is as a store that failed
            let read = tokio::time::timeout(until.saturating_duration_since(Instant::now()), relay.store.held_next(&channel)).await;
            match read.unwrap_or(Err(store::StoreError::TimedOut)) {
                Ok(Some((id, sealed))) => {
                    // looked at again after the store was read: a newer pull may have come meanwhile, and what
                    // this one hands over would be lost with its connection. It stays kept for the newer one
                    if !held(&relay.channels).get_mut(&channel).is_some_and(|ch| ch.hand_kept(me, &id)) {
                        return StatusCode::NO_CONTENT.into_response();
                    }
                    return ([(REQUEST_HEADER, id), (airband_core::relay::KEPT_HEADER, "1".to_string())], sealed).into_response();
                }
                Ok(None) => {
                    if let Some(ch) = held(&relay.channels).get_mut(&channel) {
                        ch.found_nothing_kept(seen);
                    }
                }
                // the pull goes on without it, and the next one looks again
                Err(e) => eprintln!("airband-relay: cannot read what is kept for a channel: {}", state::masked(&e.to_string(), &channel)),
            }
        }
        let left = until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            // answered: the tower pulls again at once
            if let Some(ch) = held(&relay.channels).get_mut(&channel) {
                ch.held_out(me);
            }
            return StatusCode::NO_CONTENT.into_response();
        }
        tokio::time::timeout(left, woken).await.ok();
    }
}

/// A tower closes its channel: the radio it was paired with has been cut off. Without this every channel ever
/// opened stayed on record.
pub(super) async fn close(State(relay): State<Arc<Relay>>, Path(channel): Path<String>, headers: HeaderMap) -> Response {
    let radio = match relay.with_tower(&channel, &headers, |ch| ch.radio_hash.clone()) {
        Ok(radio) => radio,
        Err(no) => return *no,
    };
    // closed on record first: a failure leaves the channel open and the tower is told so (503), rather than a
    // channel gone here and back after a restart. Nothing here tries again: `airband unpair` says it was not
    // closed, and the channel stays on record, though its tower no longer answers on it. Once closed, a tower still running with that pairing that
    // opens it again is refused (410): nothing reopens it but a new pairing.
    // its radio's token hash stays with it, so the radio is told the pairing was ended (410), not refused as a
    // stranger (401)
    if let Err(e) = relay.store.remove(&channel, &radio).await {
        return store_failed(&e, &channel, "forget the channel");
    }
    held(&relay.ended).insert(channel.clone(), radio);
    held(&relay.channels).remove(&channel);
    StatusCode::NO_CONTENT.into_response()
}

pub(super) async fn reply(State(relay): State<Arc<Relay>>, Path((channel, id)): Path<(String, String)>, headers: HeaderMap, sealed: Bytes) -> Response {
    // the tower took a message that was kept for it: there is no radio waiting on the answer, only the next one to send
    // said so by the tower in a header of its own, never read from how the id is written
    if headers.contains_key(airband_core::relay::KEPT_HEADER) {
        let kept = id.as_str();
        if let Err(no) = relay.with_tower(&channel, &headers, |_| ()) {
            return *no;
        }
        // gone from the store first: only then is the tower woken for the next one, so it is never handed this
        // one again. A failure leaves it exactly as it was: still kept, and handed over again by the first pull
        // that no longer names it as being answered for (ANSWERING_HEADER)
        // why stays in the relay's log: a store's words can name where it keeps things
        if let Err(e) = relay.store.held_done(&channel, kept).await {
            return store_failed(&e, &channel, "let that message go");
        }
        if let Some(ch) = held(&relay.channels).get_mut(&channel) {
            ch.kept_taken(kept);
        }
        return StatusCode::NO_CONTENT.into_response();
    }
    match relay.with_tower(&channel, &headers, |ch| ch.answer(&id, sealed)) {
        Err(no) => *no,
        Ok(true) => StatusCode::NO_CONTENT.into_response(),
        // gone, or the radio hung up between: told as for one that stopped waiting, never as delivered
        Ok(false) => say(StatusCode::GONE, "the radio stopped waiting for that answer"),
    }
}

/// Keep a sealed message for a tower that is away. The radio names it (`x-airband-id`), so sending it twice keeps
/// it once; the tower is handed what is kept in the order it came, as soon as it is back.
pub(super) async fn hold(State(relay): State<Arc<Relay>>, Path(channel): Path<String>, headers: HeaderMap, sealed: Bytes) -> Response {
    let (began, bytes) = (Instant::now(), sealed.len());
    let answer = keep(&relay, &channel, &headers, sealed).await;
    relay.note_failed("queue", &channel, answer.status(), began, bytes, StatusCode::ACCEPTED);
    answer
}

pub(super) async fn keep(relay: &Arc<Relay>, channel: &str, headers: &HeaderMap, sealed: Bytes) -> Response {
    let id = header(headers, ID_HEADER).unwrap_or("");
    if !airband_core::encode::is_hex(id, 8..=40) || sealed.is_empty() {
        return say(StatusCode::BAD_REQUEST, "a kept message needs an id and a body");
    }
    if let Err(no) = relay.admit(Asks::Queue, channel, headers) {
        return *no;
    }
    match relay.store.hold(channel, id, &sealed, HELD_MOST).await {
        Ok(store::Held::Kept) => {
            if let Some(ch) = held(&relay.channels).get_mut(channel) {
                ch.kept_one();
            }
            StatusCode::ACCEPTED.into_response()
        }
        Ok(store::Held::Full) => say(StatusCode::INSUFFICIENT_STORAGE, "too many messages are already waiting for that tower"),
        Ok(store::Held::Closed) => call_refused(CallRefused::Ended),
        Err(e) => store_failed(&e, channel, "keep it"),
    }
}

/// A store could not do what a request on `channel` needed: the one answer every store error gets. Why goes in
/// the log, with the channel's name cut short (a store's words can name where it keeps things), and the caller is
/// told the relay could not, and to try again.
fn store_failed(e: &store::StoreError, channel: &str, doing: &str) -> Response {
    eprintln!("airband-relay: could not {doing}: {}", state::masked(&e.to_string(), channel));
    say(StatusCode::SERVICE_UNAVAILABLE, &format!("the relay could not {doing}; try again"))
}

pub(super) async fn call(State(relay): State<Arc<Relay>>, Path(channel): Path<String>, headers: HeaderMap, sealed: Bytes) -> Response {
    let (began, bytes) = (Instant::now(), sealed.len());
    let answer = carry(&relay, &channel, &headers, sealed).await;
    relay.note_failed("call", &channel, answer.status(), began, bytes, StatusCode::OK);
    answer
}

pub(super) async fn carry(relay: &Arc<Relay>, channel: &str, headers: &HeaderMap, sealed: Bytes) -> Response {
    if let Err(no) = relay.admit(Asks::Call, channel, headers) {
        return *no;
    }
    let id = random_hex(12);
    let (answer, pulls_then) = {
        let mut channels = held(&relay.channels);
        // its radio was admitted a moment ago: a channel gone since was closed by its tower
        let Some(ch) = channels.get_mut(channel) else { return call_refused(CallRefused::Ended) };
        match ch.call(&id, sealed, headers.contains_key(ORDERED_HEADER)) {
            Ok(waiting) => waiting,
            Err(state::NotCarried::Refused(why)) => return call_refused(why),
            Err(state::NotCarried::TooMany) => return say(StatusCode::TOO_MANY_REQUESTS, "too many requests in flight on this channel"),
        }
    };
    // nothing of a request nobody waits for stays in memory: when the wait ends, or when the radio hangs up and
    // this is dropped, it goes, so one the tower never answers cannot fill the channel's share
    let _waiting = Waiting { relay: relay.clone(), channel: channel.to_string(), id };
    match tokio::time::timeout(ANSWER_WAIT, answer).await {
        Ok(Ok(Ok(sealed))) => sealed.into_response(),
        // the relay is closing down
        Ok(Ok(Err(why))) => call_refused(why),
        Ok(Err(_)) => call_refused(CallRefused::TowerSilent),
        // the whole wait: whether the tower was there, the channel says. The radio told it is away leaves what
        // he said with the relay
        Err(_) => call_refused(held(&relay.channels).get_mut(channel).map_or(CallRefused::TowerSilent, |ch| ch.call_unanswered(pulls_then))),
    }
}

/// A radio's request while its radio waits. Dropped, the request goes from the channel, answered or not.
struct Waiting {
    relay: Arc<Relay>,
    channel: String,
    id: String,
}

impl Drop for Waiting {
    fn drop(&mut self) {
        if let Some(ch) = held(&self.relay.channels).get_mut(&self.channel) {
            ch.forget_call(&self.id);
        }
    }
}

/// A tower asks for its phone to be woken: a sealed notification, handed to the push service the phone's
/// address belongs to. Only the channel's own tower may ask, each channel only so often, and nothing of what
/// is passed on can be read here. Neither the address nor the notification is logged or kept.
pub(super) async fn wake_phone(State(relay): State<Arc<Relay>>, Path(channel): Path<String>, headers: HeaderMap, body: Bytes) -> Response {
    let not = |code: StatusCode, why: NotPushed| (code, axum::Json(PushAnswer::NotSent(why))).into_response();
    if !held(&relay.limits).push_by_address.allow(&caller(&headers), Instant::now()) {
        return not(StatusCode::TOO_MANY_REQUESTS, NotPushed::TooManyFromAddress);
    }
    match relay.with_tower(&channel, &headers, |ch| push::allow(&mut ch.pushed, Instant::now())) {
        Err(no) => return *no,
        Ok(false) => return not(StatusCode::TOO_MANY_REQUESTS, NotPushed::TooManyOnChannel),
        Ok(true) => {}
    }
    let Ok(ask) = serde_json::from_slice::<PushRequest>(&body) else { return not(StatusCode::BAD_REQUEST, NotPushed::NotARequest) };
    if !ask.well_formed() {
        return not(StatusCode::BAD_REQUEST, NotPushed::WrongShape);
    }
    match relay.push.send(&ask).await {
        None => not(StatusCode::SERVICE_UNAVAILABLE, NotPushed::NoSuchService),
        Some(push::Outcome::Sent) => (StatusCode::OK, axum::Json(PushAnswer::Sent)).into_response(),
        Some(push::Outcome::Gone) => not(StatusCode::GONE, NotPushed::Gone),
        Some(push::Outcome::Refused(said)) => {
            // the service's own words are for this log only; the tower is told the status, as a fact
            eprintln!("airband-relay: a notification was refused: {said}");
            not(StatusCode::BAD_GATEWAY, NotPushed::Refused { status: said.status })
        }
        Some(push::Outcome::Failed(why)) => {
            eprintln!("airband-relay: a notification could not be sent: {why}");
            not(StatusCode::BAD_GATEWAY, why.told())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use airband_core::relay::Keys;

    #[test]
    fn refusals_have_http_statuses() {
        use airband_core::relay::Side;
        for why in [CallRefused::Behind, CallRefused::Away, CallRefused::TowerSilent, CallRefused::Ended] {
            assert_eq!(call_refused(why).status().as_u16(), why.status());
        }
        for why in [PullRefused::OtherVersion { older: Side::Tower }, PullRefused::OtherVersion { older: Side::Relay }, PullRefused::AnotherTower, PullRefused::AskAgain] {
            assert_eq!(not_taken(why).status().as_u16(), why.status());
        }
    }

    /// A relay on a folder of its own, with nothing configured, and that folder.
    fn relay_in_a_folder(admission: Option<&str>) -> (Arc<Relay>, std::path::PathBuf) {
        let folder = std::env::temp_dir().join(format!("airband-relay-test-{}", random_hex(6)));
        std::fs::create_dir_all(&folder).unwrap();
        (Arc::new(Relay::new(push::Push::default(), HashMap::new(), store::folder(folder.clone()), admission.map(str::to_string))), folder)
    }
    fn with(pairs: &[(&str, &str)]) -> HeaderMap {
        let mut headers = HeaderMap::new();
        for (name, value) in pairs {
            headers.insert(axum::http::HeaderName::from_bytes(name.as_bytes()).unwrap(), value.parse().unwrap());
        }
        headers
    }
    fn token(t: &str) -> (&'static str, String) {
        ("authorization", airband_core::token::as_bearer(t))
    }
    /// A pull's answer: its status, the id it hands over and what is sealed in it.
    async fn text_with_id(res: impl std::future::Future<Output = Response>) -> (u16, Option<String>, String) {
        let res = res.await;
        let id = res.headers().get(REQUEST_HEADER).map(|v| v.to_str().unwrap().to_string());
        if id.is_some() && !res.headers().contains_key(airband_core::relay::KEPT_HEADER) {
            assert_eq!(res.headers()[airband_core::relay::REPLY_LIMIT_HEADER], "1048576");
        }
        let (status, body) = text(res).await;
        (status, id, body)
    }
    async fn text(res: Response) -> (u16, String) {
        let status = res.status().as_u16();
        (status, String::from_utf8_lossy(&axum::body::to_bytes(res.into_body(), 1 << 16).await.unwrap()).to_string())
    }
    /// A tower opens its channel, saying who its radio is.
    async fn open_as(relay: &Arc<Relay>, keys: &Keys, admission: &str) -> u16 {
        let (auth, hash) = (token(&keys.pull_token), token_hash(&keys.radio_token));
        open(State(relay.clone()), Path(keys.channel.clone()), with(&[(auth.0, &auth.1), (RADIO_HASH_HEADER, &hash), (ADMISSION_HEADER, admission)])).await.status().as_u16()
    }
    /// A radio leaves a message, showing `shown` as its token (none when empty).
    async fn leave(relay: &Arc<Relay>, channel: &str, shown: &str, id: &str) -> (u16, String) {
        let auth = token(shown);
        let mut headers = with(&[(ID_HEADER, id)]);
        if !shown.is_empty() {
            headers.insert(auth.0, auth.1.parse().unwrap());
        }
        text(hold(State(relay.clone()), Path(channel.to_string()), headers, Bytes::from_static(b"sealed")).await).await
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_kept_message_and_a_channel_leave_memory_only_once_the_store_has_let_them_go() {
        let (relay, folder) = relay_in_a_folder(None);
        let keys = Keys::derive(&airband_core::relay::new_secret()).unwrap();
        assert_eq!(open_as(&relay, &keys, "").await, 201);
        assert_eq!(leave(&relay, &keys.channel, &keys.radio_token, "aaaaaaaa01").await.0, 202);
        let tower = pulling(&keys, None);
        let handed = pull(State(relay.clone()), Path(keys.channel.clone()), tower.clone()).await;
        assert_eq!(handed.headers().get(REQUEST_HEADER).unwrap(), "aaaaaaaa01");
        // the store cannot let it go: the answer says so, and it is still held, as it was
        // (its folder cannot be written just now)
        use std::os::unix::fs::PermissionsExt;
        let kept_dir = folder.join("held").join(&keys.channel);
        std::fs::set_permissions(&kept_dir, std::fs::Permissions::from_mode(0o500)).unwrap();
        let mut kept = tower.clone();
        kept.insert(airband_core::relay::KEPT_HEADER, "1".parse().unwrap());
        let said = reply(State(relay.clone()), Path((keys.channel.clone(), "aaaaaaaa01".into())), kept.clone(), Bytes::new()).await;
        assert_eq!(said.status().as_u16(), 503);
        assert!(held(&relay.channels)[&keys.channel].holding.is_some());
        // once it can, it is let go, and only then is the holding cleared
        std::fs::set_permissions(&kept_dir, std::fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(reply(State(relay.clone()), Path((keys.channel.clone(), "aaaaaaaa01".into())), kept, Bytes::new()).await.status().as_u16(), 204);
        assert!(held(&relay.channels)[&keys.channel].holding.is_none());
        assert_eq!(relay.store.held_next(&keys.channel).await, Ok(None));
        // closing: a store that cannot forget it leaves the channel known, so trying again finds it
        let channels = folder.join("channels.json");
        let good = std::fs::read(&channels).unwrap();
        std::fs::write(&channels, b"{broken").unwrap();
        assert_eq!(close(State(relay.clone()), Path(keys.channel.clone()), tower.clone()).await.status().as_u16(), 503);
        assert!(held(&relay.channels).contains_key(&keys.channel));
        std::fs::write(&channels, good).unwrap();
        assert_eq!(close(State(relay.clone()), Path(keys.channel.clone()), tower.clone()).await.status().as_u16(), 204);
        assert!(!held(&relay.channels).contains_key(&keys.channel));
        // a tower still running with that pairing finds it gone and opens it again: refused, and nothing kept
        assert_eq!(pull(State(relay.clone()), Path(keys.channel.clone()), tower).await.status().as_u16(), 404);
        assert_eq!(open_as(&relay, &keys, "").await, 410);
        assert!(!held(&relay.channels).contains_key(&keys.channel));
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[tokio::test]
    async fn a_lock_whose_holder_panicked_still_serves_every_request_after_it() {
        // M19: a `.lock().unwrap()` on every route, so one panic while a channel was locked refused everyone after
        let (relay, folder) = relay_in_a_folder(None);
        let keys = Keys::derive(&airband_core::relay::new_secret()).unwrap();
        assert_eq!(open_as(&relay, &keys, "").await, 201);
        let poisoning = relay.clone();
        std::thread::spawn(move || {
            let _channels = poisoning.channels.lock().unwrap();
            panic!("the work on a request panicked while it held the channels");
        })
        .join()
        .unwrap_err();
        assert!(relay.channels.is_poisoned());
        assert_eq!(leave(&relay, &keys.channel, &keys.radio_token, "aaaaaaaa01").await.0, 202);
        assert_eq!(open_as(&relay, &keys, "").await, 204);
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[tokio::test]
    async fn the_radio_of_a_closed_channel_is_told_its_pairing_ended_and_nobody_else_is() {
        // M20: after `airband unpair` the phone got the same 401 as a stranger, never the 410 `ended` promised
        let (relay, folder) = relay_in_a_folder(None);
        let keys = Keys::derive(&airband_core::relay::new_secret()).unwrap();
        assert_eq!(open_as(&relay, &keys, "").await, 201);
        assert_eq!(close(State(relay.clone()), Path(keys.channel.clone()), pulling(&keys, None)).await.status().as_u16(), 204);
        let ended = |(status, body): (u16, String), route| (status, CallRefused::of(route, status, body.as_bytes()));
        assert_eq!(ended(leave(&relay, &keys.channel, &keys.radio_token, "aaaaaaaa01").await, Route::Queue), (410, Err(Some(CallRefused::Ended))));
        let auth = token(&keys.radio_token);
        let calling = call(State(relay.clone()), Path(keys.channel.clone()), with(&[(auth.0, &auth.1)]), Bytes::from_static(b"sealed"));
        assert_eq!(ended(text(calling.await).await, Route::Call), (410, Err(Some(CallRefused::Ended))));
        // anyone else asking about it learns nothing: the same 401 as on a channel that never was
        let stranger = leave(&relay, &keys.channel, "not-the-token", "aaaaaaaa01").await;
        assert_eq!(stranger, leave(&relay, &"0".repeat(32), "not-the-token", "aaaaaaaa01").await);
        assert_eq!(stranger.0, 401);
        assert_eq!(leave(&relay, &keys.channel, "", "aaaaaaaa01").await, stranger);
        // a relay started again on the same folder still knows it ended
        let saved = store::folder(folder.clone()).load().await.unwrap();
        assert!(!saved.open.contains_key(&keys.channel));
        let again = Arc::new(Relay::new(push::Push::default(), HashMap::new(), store::folder(folder.clone()), None).with_ended(saved.ended));
        assert_eq!(ended(leave(&again, &keys.channel, &keys.radio_token, "aaaaaaaa02").await, Route::Queue), (410, Err(Some(CallRefused::Ended))));
        let _ = std::fs::remove_dir_all(&folder);
    }

    /// A store that does every job as the folder does, but whose `held_next` says when it has begun and then waits
    /// to be let go (`go`), as a slow database would.
    struct Slow {
        inner: store::Store,
        began: Arc<Notify>,
        go: Arc<Notify>,
    }
    #[async_trait::async_trait]
    impl store::ChannelStore for Slow {
        fn describe(&self) -> String {
            self.inner.describe()
        }
        async fn load(&self) -> Result<store::OnRecord, store::StoreError> {
            self.inner.load().await
        }
        async fn remove(&self, channel: &str, radio_hash: &str) -> Result<(), store::StoreError> {
            self.inner.remove(channel, radio_hash).await
        }
        async fn add(&self, channel: &str, pull_hash: &str, radio_hash: &str) -> Result<store::Added, store::StoreError> {
            self.inner.add(channel, pull_hash, radio_hash).await
        }
        async fn hold(&self, channel: &str, id: &str, sealed: &[u8], most: usize) -> Result<store::Held, store::StoreError> {
            self.inner.hold(channel, id, sealed, most).await
        }
        async fn held_next(&self, channel: &str) -> Result<Option<(String, Vec<u8>)>, store::StoreError> {
            self.began.notify_one();
            self.go.notified().await;
            self.inner.held_next(channel).await
        }
        async fn held_done(&self, channel: &str, id: &str) -> Result<(), store::StoreError> {
            self.inner.held_done(channel, id).await
        }
        async fn outlive(&self, channel: &str, id: &str) {
            self.inner.outlive(channel, id).await
        }
    }
    /// A relay on a [`Slow`] store in a folder of its own, the store's two signals, and the folder.
    fn relay_on_a_slow_store() -> (Arc<Relay>, Arc<Notify>, Arc<Notify>, std::path::PathBuf) {
        let folder = std::env::temp_dir().join(format!("airband-relay-test-{}", random_hex(6)));
        std::fs::create_dir_all(&folder).unwrap();
        let (began, go) = (Arc::new(Notify::new()), Arc::new(Notify::new()));
        let slow = Slow { inner: store::folder(folder.clone()), began: began.clone(), go: go.clone() };
        (Arc::new(Relay::new(push::Push::default(), HashMap::new(), Box::new(slow), None)), began, go, folder)
    }

    #[tokio::test]
    async fn a_pull_reading_the_store_when_it_is_let_go_still_hears_it() {
        // M20: a pull listened for its wake only once the store had answered, so a newer pull that came while it
        // read was not heard, and the pull it let go stayed held for its whole 25 s
        let (relay, began, go, folder) = relay_on_a_slow_store();
        let keys = Keys::derive(&airband_core::relay::new_secret()).unwrap();
        assert_eq!(open_as(&relay, &keys, "").await, 201);
        let as_tower = |tower: &'static str| pull(State(relay.clone()), Path(keys.channel.clone()), pulling_as(&keys, "3", Some(tower), None, None));
        // a channel just known may have messages kept for it: the first pull reads the store
        let first = tokio::spawn(as_tower("t1"));
        began.notified().await;
        // while it reads, another tower asks, and the first is let go
        assert_eq!(refused(as_tower("t2").await).await, (409, PullRefused::AskAgain));
        // the store answers only after that: the first pull still heard it, and ends at once
        go.notify_one();
        let ended = tokio::time::timeout(Duration::from_secs(5), first).await.expect("let go at once, not after its hold");
        assert_eq!(ended.unwrap().status().as_u16(), 204);
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[tokio::test]
    async fn a_store_that_does_not_answer_never_holds_a_pull_past_its_time() {
        // M20: the store's read was not bounded by the pull's hold
        let (relay, began, _go, folder) = relay_on_a_slow_store();
        let keys = Keys::derive(&airband_core::relay::new_secret()).unwrap();
        assert_eq!(open_as(&relay, &keys, "").await, 201);
        let pulling = pull_for(relay.clone(), keys.channel.clone(), pulling(&keys, None), Duration::from_millis(200));
        let answered = tokio::time::timeout(Duration::from_secs(5), pulling).await.expect("answered when its hold ran out");
        assert_eq!(answered.status().as_u16(), 204);
        // it did read the store, which never answered
        tokio::time::timeout(Duration::from_secs(1), began.notified()).await.expect("the store was asked");
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[tokio::test]
    async fn opening_a_closed_channel_again_and_again_never_uses_up_the_addresss_new_pairings() {
        // M1: each refused open counted against the ten a day, so the tower's own address could pair no more
        let (relay, folder) = relay_in_a_folder(None);
        let keys = Keys::derive(&airband_core::relay::new_secret()).unwrap();
        assert_eq!(open_as(&relay, &keys, "").await, 201);
        assert_eq!(close(State(relay.clone()), Path(keys.channel.clone()), pulling(&keys, None)).await.status().as_u16(), 204);
        for _ in 0..30 {
            assert_eq!(open_as(&relay, &keys, "").await, 410);
        }
        let fresh = Keys::derive(&airband_core::relay::new_secret()).unwrap();
        assert_eq!(open_as(&relay, &fresh, "").await, 201);
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[tokio::test]
    async fn a_store_that_cannot_save_a_new_channel_never_uses_up_the_addresss_new_pairings() {
        let (relay, folder) = relay_in_a_folder(None);
        std::fs::write(folder.join("channels.json"), b"{broken").unwrap();
        let keys = Keys::derive(&airband_core::relay::new_secret()).unwrap();
        for _ in 0..OPENED_AN_ADDRESS_A_DAY * 2 {
            assert_eq!(open_as(&relay, &keys, "").await, 503);
        }
        std::fs::remove_file(folder.join("channels.json")).unwrap();
        assert_eq!(open_as(&relay, &keys, "").await, 201);
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[tokio::test]
    async fn two_towers_opening_one_channel_are_told_whose_it_is_by_the_record() {
        let (relay, folder) = relay_in_a_folder(None);
        let keys = Keys::derive(&airband_core::relay::new_secret()).unwrap();
        // the other tower opened it first, on another relay sharing the store: this one's memory knows nothing
        relay.store.add(&keys.channel, &token_hash("another tower"), "r").await.unwrap();
        assert_eq!(open_as(&relay, &keys, "").await, 403);
        assert!(!held(&relay.channels).contains_key(&keys.channel));
        // refused as often as it asks, it never uses up its address's new pairings
        for _ in 0..OPENED_AN_ADDRESS_A_DAY * 2 {
            assert_eq!(open_as(&relay, &keys, "").await, 403);
        }
        assert_eq!(open_as(&relay, &Keys::derive(&airband_core::relay::new_secret()).unwrap(), "").await, 201);
        let _ = std::fs::remove_dir_all(&folder);
    }

    /// What a tower's pull carries: its token, the pull it speaks, and what its previous pull got.
    fn pulling(keys: &Keys, got: Option<&str>) -> HeaderMap {
        pulling_as(keys, airband_core::relay::PULL_VERSION, None, got, None)
    }
    /// The same, from a tower that speaks `version`, is `tower` and is answering for `answering`.
    fn pulling_as(keys: &Keys, version: &str, tower: Option<&str>, got: Option<&str>, answering: Option<&str>) -> HeaderMap {
        let auth = token(&keys.pull_token);
        let mut headers = with(&[(auth.0, &auth.1), (PULL_HEADER, version)]);
        for (name, value) in [(TOWER_HEADER, tower), (GOT_HEADER, got), (ANSWERING_HEADER, answering)] {
            if let Some(value) = value {
                headers.insert(name, value.parse().unwrap());
            }
        }
        headers
    }
    /// A pull's refusal, read as the tower reads it.
    async fn refused(res: Response) -> (u16, PullRefused) {
        let (status, body) = text(res).await;
        (status, serde_json::from_str(&body).unwrap())
    }
    /// A radio's request waiting for its tower, as `carry` leaves it: its radio waits as long as the receiver lives.
    fn waiting_on(relay: &Arc<Relay>, keys: &Keys, id: &str) -> tokio::sync::oneshot::Receiver<Result<Bytes, CallRefused>> {
        let (tx, rx) = tokio::sync::oneshot::channel();
        let mut channels = held(&relay.channels);
        let ch = channels.get_mut(&keys.channel).unwrap();
        ch.waiting.insert(id.into(), tx);
        ch.queue.push_back((id.into(), Bytes::from_static(b"sealed")));
        rx
    }

    #[tokio::test]
    async fn a_request_handed_to_a_pull_whose_connection_died_is_handed_to_the_next() {
        // M3: written out in full to a connection that had silently gone, it was lost while its radio waited
        let (relay, folder) = relay_in_a_folder(None);
        let keys = Keys::derive(&airband_core::relay::new_secret()).unwrap();
        assert_eq!(open_as(&relay, &keys, "").await, 201);
        let _radio = waiting_on(&relay, &keys, "r1");
        let pull_now = |got: Option<&str>| text_with_id(pull(State(relay.clone()), Path(keys.channel.clone()), pulling(&keys, got)));
        assert_eq!(pull_now(None).await, (200, Some("r1".into()), "sealed".into()));
        // the next pull does not say it got it: it never arrived, and it is handed over again
        assert_eq!(pull_now(None).await, (200, Some("r1".into()), "sealed".into()));
        // one that says it got it is not handed it again
        let _other = waiting_on(&relay, &keys, "r2");
        assert_eq!(pull_now(Some("r1")).await, (200, Some("r2".into()), "sealed".into()));
        {
            let channels = held(&relay.channels);
            assert!(channels[&keys.channel].queue.is_empty());
            assert_eq!(channels[&keys.channel].handed.iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>(), ["r2"]);
        }
        // one whose radio stopped waiting is not handed again
        held(&relay.channels).get_mut(&keys.channel).unwrap().waiting.remove("r2");
        held(&relay.channels).get_mut(&keys.channel).unwrap().pulled(state::Said::default());
        assert!(held(&relay.channels)[&keys.channel].queue.is_empty());
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[tokio::test]
    async fn an_older_pull_still_held_open_takes_nothing_once_a_newer_one_comes() {
        // a dead pull is still waiting on the channel; a request must go to the live one
        let (relay, folder) = relay_in_a_folder(None);
        let keys = Keys::derive(&airband_core::relay::new_secret()).unwrap();
        assert_eq!(open_as(&relay, &keys, "").await, 201);
        let old = tokio::spawn(pull(State(relay.clone()), Path(keys.channel.clone()), pulling(&keys, None)));
        while held(&relay.channels)[&keys.channel].pulls == 0 {
            tokio::task::yield_now().await;
        }
        let new = tokio::spawn(text_with_id(pull(State(relay.clone()), Path(keys.channel.clone()), pulling(&keys, None))));
        while held(&relay.channels)[&keys.channel].pulls == 1 {
            tokio::task::yield_now().await;
        }
        assert_eq!(old.await.unwrap().status().as_u16(), 204);
        let _radio = waiting_on(&relay, &keys, "r1");
        held(&relay.channels)[&keys.channel].wake.notify_waiters();
        assert_eq!(new.await.unwrap(), (200, Some("r1".into()), "sealed".into()));
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[tokio::test]
    async fn a_kept_message_no_pull_said_it_got_is_handed_again_and_one_got_waits_for_its_answer() {
        let (relay, folder) = relay_in_a_folder(None);
        let keys = Keys::derive(&airband_core::relay::new_secret()).unwrap();
        assert_eq!(open_as(&relay, &keys, "").await, 201);
        assert_eq!(leave(&relay, &keys.channel, &keys.radio_token, "aaaaaaaa01").await.0, 202);
        let pull_now = |got: Option<&str>| text_with_id(pull(State(relay.clone()), Path(keys.channel.clone()), pulling(&keys, got)));
        assert_eq!(pull_now(None).await.1.as_deref(), Some("aaaaaaaa01"));
        // never got: handed again at once, with no clock deciding it
        assert_eq!(pull_now(None).await.1.as_deref(), Some("aaaaaaaa01"));
        // got: the tower is answering for it, and the next pull waits rather than be handed it twice
        held(&relay.channels).get_mut(&keys.channel).unwrap().pulled(state::Said { got: Some("aaaaaaaa01"), answering: Some("aaaaaaaa01") });
        assert_eq!(held(&relay.channels)[&keys.channel].holding, Some(("aaaaaaaa01".into(), state::Got::Got)));
        assert_eq!(held(&relay.channels)[&keys.channel].kept_due(), None);
        // a tower that starts over opens its channel again: then it is handed again
        assert_eq!(open_as(&relay, &keys, "").await, 204);
        assert!(held(&relay.channels)[&keys.channel].kept_due().is_some());
        let _ = std::fs::remove_dir_all(&folder);
    }

    /// A tower that speaks version 3 opens its channel, as `tower`, still answering for `answering`.
    async fn open_saying(relay: &Arc<Relay>, keys: &Keys, tower: &str, answering: Option<&str>) -> Response {
        let mut headers = pulling_as(keys, "3", Some(tower), None, answering);
        headers.insert(RADIO_HASH_HEADER, token_hash(&keys.radio_token).parse().unwrap());
        open(State(relay.clone()), Path(keys.channel.clone()), headers).await
    }

    #[tokio::test]
    async fn a_tower_that_opens_again_while_it_still_answers_a_kept_message_is_not_handed_it_again() {
        // opening again cleared what the tower was answering for, so the relay handed it over a second time
        let (relay, folder) = relay_in_a_folder(None);
        let keys = Keys::derive(&airband_core::relay::new_secret()).unwrap();
        assert_eq!(open_as(&relay, &keys, "").await, 201);
        assert_eq!(leave(&relay, &keys.channel, &keys.radio_token, "aaaaaaaa01").await.0, 202);
        let handed = text_with_id(pull(State(relay.clone()), Path(keys.channel.clone()), pulling_as(&keys, "3", Some("t1"), None, None))).await;
        assert_eq!(handed.1.as_deref(), Some("aaaaaaaa01"));
        // its connection dropped before the next pull said it got it; it opens again, saying it still answers
        assert_eq!(open_saying(&relay, &keys, "t1", Some("aaaaaaaa01")).await.status().as_u16(), 204);
        assert_eq!(held(&relay.channels)[&keys.channel].holding, Some(("aaaaaaaa01".into(), state::Got::Got)));
        assert_eq!(held(&relay.channels)[&keys.channel].kept_due(), None);
        // opened again saying it no longer does (the work ended without the answer getting there): handed again
        assert_eq!(open_saying(&relay, &keys, "t1", None).await.status().as_u16(), 204);
        assert!(held(&relay.channels)[&keys.channel].kept_due().is_some());
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[tokio::test]
    async fn another_tower_opening_the_channel_does_not_kick_the_pull_of_one_still_there() {
        // an opening from anyone with the pull token let the pulling tower's pull go and cleared what it held
        let (relay, folder) = relay_in_a_folder(None);
        let keys = Keys::derive(&airband_core::relay::new_secret()).unwrap();
        assert_eq!(open_as(&relay, &keys, "").await, 201);
        // the first tower is answering for a kept message
        let as_tower = |tower: &'static str| pull(State(relay.clone()), Path(keys.channel.clone()), pulling_as(&keys, "3", Some(tower), None, Some("aaaaaaaa01")));
        let first = tokio::spawn(as_tower("t1"));
        pulls_reach(&relay, &keys, 1).await;
        held(&relay.channels).get_mut(&keys.channel).unwrap().holding = Some(("aaaaaaaa01".into(), state::Got::Got));
        // the other computer opens: told to ask again, and the first tower's pull is let go to see if it is there
        assert_eq!(refused(open_saying(&relay, &keys, "t2", None).await).await, (409, PullRefused::AskAgain));
        assert_eq!(first.await.unwrap().status().as_u16(), 204);
        // it is: it pulls again at once, and the other is now refused as another tower, its opening changing nothing
        let still = tokio::spawn(as_tower("t1"));
        pulls_reach(&relay, &keys, 3).await;
        assert_eq!(refused(open_saying(&relay, &keys, "t2", None).await).await, (409, PullRefused::AnotherTower));
        assert_eq!(refused(as_tower("t2").await).await, (409, PullRefused::AnotherTower));
        assert_eq!(held(&relay.channels)[&keys.channel].holding, Some(("aaaaaaaa01".into(), state::Got::Got)));
        assert_eq!(held(&relay.channels)[&keys.channel].pulls, 3, "neither refusal let the first tower's pull go");
        assert!(!still.is_finished());
        still.abort();
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[tokio::test]
    async fn a_tower_that_started_again_under_a_new_id_is_not_told_another_computer_holds_its_pairing() {
        // the pull of the tower before it, still held open (a proxy keeps its connection), had it told
        // "another computer is serving this pairing"
        let (relay, folder) = relay_in_a_folder(None);
        let keys = Keys::derive(&airband_core::relay::new_secret()).unwrap();
        assert_eq!(open_as(&relay, &keys, "").await, 201);
        let as_tower = |tower: &'static str| pull(State(relay.clone()), Path(keys.channel.clone()), pulling_as(&keys, "3", Some(tower), None, None));
        let gone = tokio::spawn(as_tower("before"));
        pulls_reach(&relay, &keys, 1).await;
        assert_eq!(refused(as_tower("after").await).await, (409, PullRefused::AskAgain));
        // the one before is gone: its held pull ends, nobody pulls in its place, and asking again is taken
        assert_eq!(gone.await.unwrap().status().as_u16(), 204);
        assert_eq!(held(&relay.channels)[&keys.channel].live, None);
        let _radio = waiting_on(&relay, &keys, "r1");
        assert_eq!(text_with_id(as_tower("after")).await, (200, Some("r1".into()), "sealed".into()));
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[tokio::test]
    async fn a_radios_request_the_relay_does_not_pass_on_says_why_in_the_body_the_radio_reads() {
        let (relay, folder) = relay_in_a_folder(None);
        let keys = Keys::derive(&airband_core::relay::new_secret()).unwrap();
        assert_eq!(open_as(&relay, &keys, "").await, 201);
        let auth = token(&keys.radio_token);
        let ask = |ordered: bool| {
            let mut headers = with(&[(auth.0, &auth.1)]);
            if ordered {
                headers.insert(ORDERED_HEADER, "1".parse().unwrap());
            }
            call(State(relay.clone()), Path(keys.channel.clone()), headers, Bytes::from_static(b"sealed"))
        };
        let read = |(status, body): (u16, String)| (status, CallRefused::of(Route::Call, status, body.as_bytes()));
        assert_eq!(read(text(ask(false).await).await), (503, Err(Some(CallRefused::Away))));
        held(&relay.channels).get_mut(&keys.channel).unwrap().pulls_again = true;
        assert_eq!(read(text(ask(true).await).await), (409, Err(Some(CallRefused::Behind))));
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[tokio::test]
    async fn a_radio_that_hangs_up_leaves_nothing_behind_and_its_answer_is_not_taken_as_delivered() {
        // only carry's own timeout cleaned up, so requests the tower never answered filled the channel
        let (relay, folder) = relay_in_a_folder(None);
        let keys = Keys::derive(&airband_core::relay::new_secret()).unwrap();
        assert_eq!(open_as(&relay, &keys, "").await, 201);
        held(&relay.channels).get_mut(&keys.channel).unwrap().pulls_again = true;
        let auth = token(&keys.radio_token);
        let radio = with(&[(auth.0, &auth.1)]);
        let calling = tokio::spawn(call(State(relay.clone()), Path(keys.channel.clone()), radio, Bytes::from_static(b"sealed")));
        while held(&relay.channels)[&keys.channel].waiting.is_empty() {
            tokio::task::yield_now().await;
        }
        let id = held(&relay.channels)[&keys.channel].queue[0].0.clone();
        // handed over, then the radio hangs up
        assert_eq!(text_with_id(pull(State(relay.clone()), Path(keys.channel.clone()), pulling(&keys, None))).await.1, Some(id.clone()));
        calling.abort();
        assert!(calling.await.is_err());
        {
            let channels = held(&relay.channels);
            let ch = &channels[&keys.channel];
            assert!(ch.waiting.is_empty() && ch.queue.is_empty() && ch.handed.is_empty());
        }
        // the tower's answer finds nobody: told so, never 204
        let tower = pulling(&keys, None);
        assert_eq!(reply(State(relay.clone()), Path((keys.channel.clone(), id)), tower, Bytes::from_static(b"answer")).await.status().as_u16(), 410);
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[tokio::test]
    async fn a_pull_in_a_version_the_relay_does_not_take_is_refused_saying_which_side_is_older() {
        let (relay, folder) = relay_in_a_folder(None);
        let keys = Keys::derive(&airband_core::relay::new_secret()).unwrap();
        assert_eq!(open_as(&relay, &keys, "").await, 201);
        let _radio = waiting_on(&relay, &keys, "r1");
        let auth = token(&keys.pull_token);
        let ask = |headers: HeaderMap| pull(State(relay.clone()), Path(keys.channel.clone()), headers);
        let older = |side| (426, PullRefused::OtherVersion { older: side });
        // one that never says what it got, and one newer than this relay
        assert_eq!(refused(ask(with(&[(auth.0, &auth.1)])).await).await, older(airband_core::relay::Side::Tower));
        assert_eq!(refused(ask(pulling_as(&keys, "4", Some("t1"), None, None)).await).await, older(airband_core::relay::Side::Relay));
        assert_eq!(held(&relay.channels)[&keys.channel].queue.len(), 1, "nothing was handed over");
        assert_eq!(held(&relay.channels)[&keys.channel].pulls, 0, "and no pull was let go for them");
        let _ = std::fs::remove_dir_all(&folder);
    }

    /// Waits until the channel has seen `n` pulls.
    async fn pulls_reach(relay: &Arc<Relay>, keys: &Keys, n: u64) {
        while held(&relay.channels)[&keys.channel].pulls < n {
            tokio::task::yield_now().await;
        }
    }

    #[tokio::test]
    async fn a_kept_message_whose_answer_did_not_get_there_is_handed_again_once_the_tower_says_it_no_longer_answers() {
        // M1: once got, a kept message was held for its answer for ever; a failed answer stalled the kept line
        // and every ordered call until the tower opened its channel again
        let (relay, folder) = relay_in_a_folder(None);
        let keys = Keys::derive(&airband_core::relay::new_secret()).unwrap();
        assert_eq!(open_as(&relay, &keys, "").await, 201);
        assert_eq!(leave(&relay, &keys.channel, &keys.radio_token, "aaaaaaaa01").await.0, 202);
        let pull_as = |got: Option<&str>, answering: Option<&str>| text_with_id(pull(State(relay.clone()), Path(keys.channel.clone()), pulling_as(&keys, "3", Some("t1"), got, answering)));
        assert_eq!(pull_as(None, None).await.1.as_deref(), Some("aaaaaaaa01"));
        // got, and being answered: the next pull waits rather than be handed it twice
        let waiting = tokio::spawn(pull_as(Some("aaaaaaaa01"), Some("aaaaaaaa01")));
        pulls_reach(&relay, &keys, 2).await;
        assert_eq!(held(&relay.channels)[&keys.channel].holding, Some(("aaaaaaaa01".into(), state::Got::Got)));
        // the answer did not reach the relay (its store could not let it go, the connection dropped, the work on
        // it died): the tower's next pull no longer names it, and it is handed over again at once
        let again = tokio::time::timeout(Duration::from_secs(5), pull_as(None, None)).await.expect("handed at once, not after a hold");
        assert_eq!(again.1.as_deref(), Some("aaaaaaaa01"));
        assert_eq!(waiting.await.unwrap().0, 204, "the older pull was let go");
        // its answer comes: it is let go, and the line is free
        let mut kept = pulling_as(&keys, "3", Some("t1"), None, None);
        kept.insert(airband_core::relay::KEPT_HEADER, "1".parse().unwrap());
        assert_eq!(reply(State(relay.clone()), Path((keys.channel.clone(), "aaaaaaaa01".into())), kept, Bytes::new()).await.status().as_u16(), 204);
        assert_eq!(held(&relay.channels)[&keys.channel].holding, None);
        assert_eq!(relay.store.held_next(&keys.channel).await, Ok(None));
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[tokio::test]
    async fn a_second_tower_with_the_same_pairing_is_refused_while_the_first_is_pulling() {
        // two computers with one pairing each took the other's pull's place, for ever, with no pause
        let (relay, folder) = relay_in_a_folder(None);
        let keys = Keys::derive(&airband_core::relay::new_secret()).unwrap();
        assert_eq!(open_as(&relay, &keys, "").await, 201);
        let as_tower = |tower: &str| pull(State(relay.clone()), Path(keys.channel.clone()), pulling_as(&keys, "3", Some(tower), None, None));
        let first = tokio::spawn(as_tower("t1"));
        pulls_reach(&relay, &keys, 1).await;
        // the first time, its pull is let go to see whether it is still there; it is, and pulls again
        assert_eq!(refused(as_tower("t2").await).await, (409, PullRefused::AskAgain));
        assert_eq!(first.await.unwrap().status().as_u16(), 204);
        let first = tokio::spawn(as_tower("t1"));
        pulls_reach(&relay, &keys, 3).await;
        assert_eq!(refused(as_tower("t2").await).await, (409, PullRefused::AnotherTower));
        assert_eq!(held(&relay.channels)[&keys.channel].pulls, 3, "the first tower's pull is not let go");
        assert!(!first.is_finished());
        // the same tower again (its connection died) takes its own place, as ever
        let again = tokio::spawn(as_tower("t1"));
        pulls_reach(&relay, &keys, 4).await;
        assert_eq!(first.await.unwrap().status().as_u16(), 204);
        // once no pull of the first is held open (it stopped), the other is taken
        again.abort();
        assert!(again.await.is_err());
        assert_eq!(held(&relay.channels)[&keys.channel].live, None);
        let _radio = waiting_on(&relay, &keys, "r1");
        assert_eq!(text_with_id(as_tower("t2")).await, (200, Some("r1".into()), "sealed".into()));
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[tokio::test]
    async fn nobody_sends_to_a_channel_that_is_not_theirs() {
        let (relay, folder) = relay_in_a_folder(None);
        let (mine, other) = (Keys::derive(&airband_core::relay::new_secret()).unwrap(), Keys::derive(&airband_core::relay::new_secret()).unwrap());
        assert_eq!(open_as(&relay, &mine, "").await, 201);
        assert_eq!(open_as(&relay, &other, "").await, 201);
        // the radio's token hash is kept with the channel from the moment it is opened
        assert_eq!(relay.store.load().await.unwrap().open[&mine.channel].radio_hash, token_hash(&mine.radio_token));

        // nothing without the token, with a wrong one, or with another channel's
        let refused = leave(&relay, &mine.channel, "", "aaaaaaaa05").await;
        assert_eq!(refused.0, 401);
        assert_eq!(leave(&relay, &mine.channel, "not-the-token", "aaaaaaaa05").await, refused);
        assert_eq!(leave(&relay, &mine.channel, &other.radio_token, "aaaaaaaa05").await, refused);
        assert_eq!(leave(&relay, &mine.channel, &mine.radio_token, "aaaaaaaa05").await.0, 202);
        // a channel that does not exist answers exactly as one that refuses
        assert_eq!(leave(&relay, &"0".repeat(32), "", "aaaaaaaa05").await, refused);
        assert_eq!(leave(&relay, &"0".repeat(32), &mine.radio_token, "aaaaaaaa05").await, refused);
        // the other channel takes its own radio's token and not this one's
        assert_eq!(leave(&relay, &other.channel, &mine.radio_token, "aaaaaaaa06").await, refused);
        assert_eq!(leave(&relay, &other.channel, &other.radio_token, "aaaaaaaa06").await.0, 202);

        // a call is under the same rule: refused without the token, let through to "no tower" with it
        let ask = |headers: HeaderMap| call(State(relay.clone()), Path(mine.channel.clone()), headers, Bytes::from_static(b"sealed"));
        let auth = token(&mine.radio_token);
        assert_eq!(text(ask(HeaderMap::new()).await).await, refused);
        assert_eq!(text(ask(with(&[("authorization", "Bearer nope")])).await).await, refused);
        assert_eq!(ask(with(&[(auth.0, &auth.1)])).await.status().as_u16(), 503);
        assert_eq!(call(State(relay.clone()), Path("0".repeat(32)), HeaderMap::new(), Bytes::from_static(b"sealed")).await.status().as_u16(), 401);

        // a relay started again on the same folder remembers all of it
        let saved = store::folder(folder.clone()).load().await.unwrap();
        let again = Arc::new(Relay::new(push::Push::default(), saved.open.into_iter().map(|(c, s)| (c, Channel::from(s))).collect(), store::folder(folder.clone()), None));
        assert_eq!(leave(&again, &mine.channel, "", "aaaaaaaa07").await, refused);
        assert_eq!(leave(&again, &mine.channel, &mine.radio_token, "aaaaaaaa07").await.0, 202);
        assert_eq!(leave(&again, &other.channel, &other.radio_token, "aaaaaaaa08").await.0, 202);
        let _ = std::fs::remove_dir_all(folder);
    }

    #[tokio::test]
    async fn an_open_relay_takes_so_many_new_channels_from_one_address() {
        let (relay, folder) = relay_in_a_folder(None);
        let new = || Keys::derive(&airband_core::relay::new_secret()).unwrap();
        let first = new();
        assert_eq!(open_as(&relay, &first, "").await, 201);
        for _ in 1..OPENED_AN_ADDRESS_A_DAY {
            assert_eq!(open_as(&relay, &new(), "").await, 201);
        }
        assert_eq!(open_as(&relay, &new(), "").await, 429);
        // a channel it already has is not a new one: its tower can still look in
        assert_eq!(open_as(&relay, &first, "").await, 204);
        let _ = std::fs::remove_dir_all(folder);
    }

    #[tokio::test]
    async fn a_tower_needs_its_channels_pull_token_for_everything_and_the_admission_key_to_open_one() {
        let (relay, folder) = relay_in_a_folder(Some("key"));
        let (mine, other) = (Keys::derive(&airband_core::relay::new_secret()).unwrap(), Keys::derive(&airband_core::relay::new_secret()).unwrap());
        // a new channel: not without the admission key
        assert_eq!(open_as(&relay, &mine, "wrong").await, 401);
        assert_eq!(open_as(&relay, &mine, "key").await, 201);
        // opening it again needs no key, only the same token; another tower's token is turned away
        assert_eq!(open_as(&relay, &mine, "").await, 204);
        let theirs = token(&other.pull_token);
        let their_radio = token_hash(&other.radio_token);
        let as_other = || with(&[(theirs.0, &theirs.1), (ADMISSION_HEADER, "key"), (RADIO_HASH_HEADER, &their_radio)]);
        let channel = || Path(mine.channel.clone());
        assert_eq!(open(State(relay.clone()), channel(), as_other()).await.status().as_u16(), 403);
        // and so is everything else a tower does, with another channel's token or with none
        for headers in [as_other(), HeaderMap::new()] {
            assert_eq!(pull(State(relay.clone()), channel(), headers.clone()).await.status().as_u16(), 403);
            assert_eq!(reply(State(relay.clone()), Path((mine.channel.clone(), "abc".into())), headers.clone(), Bytes::new()).await.status().as_u16(), 403);
            assert_eq!(reply(State(relay.clone()), Path((mine.channel.clone(), "held-abc".into())), headers.clone(), Bytes::new()).await.status().as_u16(), 403);
            assert_eq!(wake_phone(State(relay.clone()), channel(), headers.clone(), Bytes::new()).await.status().as_u16(), 403);
            assert_eq!(close(State(relay.clone()), channel(), headers).await.status().as_u16(), 403);
        }
        // who this channel's radio is was said when it was opened, and nobody changes it
        assert_eq!(held(&relay.channels)[&mine.channel].radio_hash, token_hash(&mine.radio_token));
        // a channel is not opened without saying who its radio is
        let fresh = Keys::derive(&airband_core::relay::new_secret()).unwrap();
        let own = token(&fresh.pull_token);
        assert_eq!(open(State(relay.clone()), Path(fresh.channel.clone()), with(&[(own.0, &own.1), (ADMISSION_HEADER, "key")])).await.status().as_u16(), 400);
        // its own tower closes it, and it is gone
        let own = token(&mine.pull_token);
        assert_eq!(close(State(relay.clone()), channel(), with(&[(own.0, &own.1)])).await.status().as_u16(), 204);
        assert!(relay.store.load().await.unwrap().open.is_empty());
        let _ = std::fs::remove_dir_all(folder);
    }

    #[tokio::test]
    async fn only_so_much_is_taken_from_one_channel_and_from_one_address() {
        let (relay, folder) = relay_in_a_folder(None);
        let keys = Keys::derive(&airband_core::relay::new_secret()).unwrap();
        assert_eq!(open_as(&relay, &keys, "").await, 201);
        let auth = token(&keys.radio_token);
        let from = |address: &str| with(&[(auth.0, &auth.1), (ID_HEADER, "dddddddd01"), ("x-forwarded-for", address)]);
        let leave = |address: &'static str| hold(State(relay.clone()), Path(keys.channel.clone()), from(address), Bytes::from_static(b"sealed"));
        // the channel's share for a minute, from two addresses, and then no more from anywhere
        for i in 0..KEPT_A_MINUTE {
            assert_eq!(leave(if i % 2 == 0 { "198.51.100.1" } else { "198.51.100.2" }).await.status().as_u16(), 202, "{i}");
        }
        assert_eq!(leave("198.51.100.3").await.status().as_u16(), 429);
        // one address asking about channels it has no token for uses up its own share and nobody else's
        let stranger = || hold(State(relay.clone()), Path("0".repeat(32)), with(&[(ID_HEADER, "dddddddd01"), ("x-forwarded-for", "203.0.113.9")]), Bytes::from_static(b"sealed"));
        for _ in 0..KEPT_A_MINUTE * 2 {
            assert_eq!(stranger().await.status().as_u16(), 401);
        }
        assert_eq!(stranger().await.status().as_u16(), 429);
        let _ = std::fs::remove_dir_all(folder);
    }

    /// The push route, with a stand-in for Apple's server on this machine: the tower's token is asked for, the
    /// sealed notification reaches the service untouched under a pass signed by the key, and what the service
    /// says about an address comes back as the tower needs it.
    #[tokio::test]
    async fn a_tower_wakes_its_phone_through_the_push_service() {
        use std::sync::atomic::{AtomicU32, Ordering};
        let (key, public) = crate::sign::tests::test_key();
        let seen = Arc::new(AtomicU32::new(0));
        // the stand-in: checks what a push service checks, and answers by the address
        let apple = {
            let seen = seen.clone();
            Router::new().route(
                "/3/device/{to}",
                post(move |Path(to): Path<String>, headers: HeaderMap, body: Bytes| {
                    let (public, seen) = (public.clone(), seen.clone());
                    async move {
                        let head = |name: &str| headers.get(name).and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
                        let pass = head("authorization");
                        let sent: serde_json::Value = serde_json::from_slice(&body).unwrap_or_default();
                        let shown = head("apns-push-type") == "alert" && head("apns-priority") == "10" && sent["aps"]["mutable-content"] == 1 && sent["aps"]["content-available"] == 1 && sent["aps"]["alert"]["body"] == "An agent needs you";
                        // a quiet one: to the app in the background, at the low priority Apple takes one at, with
                        // nothing in it to show and no tag to keep it under
                        let background = head("apns-push-type") == "background" && head("apns-priority") == "5" && sent["aps"] == serde_json::json!({ "content-available": 1 }) && headers.get("apns-collapse-id").is_none();
                        let good = push::tests::pass_is_good(pass.strip_prefix("bearer ").unwrap_or(""), &public, "KEY123", "TEAM456") && head("apns-topic") == "dev.example.app" && sent["sealed"] == "c2VhbGVk" && (shown || background);
                        if !good {
                            return (StatusCode::FORBIDDEN, axum::Json(serde_json::json!({ "reason": "InvalidProviderToken" })));
                        }
                        seen.fetch_add(1, Ordering::SeqCst);
                        match to.as_str() {
                            "aa11" => (StatusCode::OK, axum::Json(serde_json::json!({}))),
                            "bb22" => (StatusCode::GONE, axum::Json(serde_json::json!({ "reason": "Unregistered" }))),
                            "dd44" => (StatusCode::SERVICE_UNAVAILABLE, axum::Json(serde_json::json!({ "reason": "ServiceUnavailable" }))),
                            _ => (StatusCode::BAD_REQUEST, axum::Json(serde_json::json!({ "reason": "BadDeviceToken" }))),
                        }
                    }
                }),
            )
        };
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let at = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, apple).await });

        let keys = Keys::derive(&airband_core::relay::new_secret()).unwrap();
        let apns = push::Apns::new(&key, "KEY123", "TEAM456", "dev.example.app", &format!("http://{at}")).unwrap();
        let folder = std::env::temp_dir().join(format!("airband-relay-test-{}", random_hex(6)));
        let relay = Arc::new(Relay::new(push::Push::with_apns(apns), HashMap::from([(keys.channel.clone(), Channel::new(token_hash(&keys.pull_token), token_hash(&keys.radio_token)))]), store::folder(folder), None));
        let ask_as = |token: &str, provider: airband_core::relay::PushService, to: &str, quiet: bool| {
            let (relay, channel) = (relay.clone(), keys.channel.clone());
            let mut headers = HeaderMap::new();
            headers.insert("authorization", format!("Bearer {token}").parse().unwrap());
            let replaces = quiet.then(|| "c0ffee12".to_string());
            let body = serde_json::to_vec(&PushRequest { provider, to: to.into(), sealed: "c2VhbGVk".into(), question: !quiet, replaces, quiet, passive: false, until: None }).unwrap();
            async move {
                let res = wake_phone(State(relay), Path(channel), headers, Bytes::from(body)).await;
                let status = res.status().as_u16();
                let answer: PushAnswer = serde_json::from_slice(&axum::body::to_bytes(res.into_body(), 1 << 16).await.unwrap()).unwrap_or_default();
                (status, answer)
            }
        };
        let ask = |token: &str, provider: airband_core::relay::PushService, to: &str| ask_as(token, provider, to, false);
        // not the channel's tower: nothing is sent
        assert_eq!(ask("someone-else", airband_core::relay::PushService::Apns, "aa11").await.0, 403);
        assert_eq!(seen.load(Ordering::SeqCst), 0);
        assert_eq!(ask(&keys.pull_token, airband_core::relay::PushService::Apns, "aa11").await, (200, PushAnswer::Sent));
        assert_eq!(ask(&keys.pull_token, airband_core::relay::PushService::Apns, "bb22").await, (410, PushAnswer::NotSent(NotPushed::Gone)));
        assert_eq!(ask(&keys.pull_token, airband_core::relay::PushService::Apns, "cc33").await, (410, PushAnswer::NotSent(NotPushed::Gone)));
        // the service's own word for a refusal is never passed on: the tower is told its status
        assert_eq!(ask(&keys.pull_token, airband_core::relay::PushService::Apns, "dd44").await, (502, PushAnswer::NotSent(NotPushed::Refused { status: 503 })));
        assert_eq!(seen.load(Ordering::SeqCst), 4);
        // a quiet one goes to the app in the background
        assert_eq!(ask_as(&keys.pull_token, airband_core::relay::PushService::Apns, "aa11", true).await, (200, PushAnswer::Sent));
        assert_eq!(seen.load(Ordering::SeqCst), 5);
        // an address that is not one
        assert_eq!(ask(&keys.pull_token, airband_core::relay::PushService::Apns, "aa11/../x").await.0, 400);
        // and only so many from one channel
        held(&relay.channels).get_mut(&keys.channel).unwrap().pushed = Some((Instant::now(), push::PUSHES));
        assert_eq!(ask(&keys.pull_token, airband_core::relay::PushService::Apns, "aa11").await.0, 429);
        assert_eq!(seen.load(Ordering::SeqCst), 5);
    }
}
