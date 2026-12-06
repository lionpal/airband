//! Meetings: where a new client and one he already has meet while he adds it (`airband.join/1`,
//! docs/pairing-from-phone.md). The side that shows a code opens one; either leaves sealed messages there and
//! reads the other's. A meeting is in memory alone and forgotten when its time is up: what is said there is
//! sealed, holds no pairing the relay could use, and a meeting lost to a restart is a new code to show.
//!
//!   PUT  /v1/meetings/{m}            open it until x-airband-until (seconds since 1970; 10 minutes at most). 409
//!                                    when it is open already
//!   POST /v1/meetings/{m}            leave one message (16 KB at most; 8 in a meeting). 404 when there is none
//!   GET  /v1/meetings/{m}?after=n    the messages after the nth, held open up to 25 s. 404 when there is none
use super::*;
use airband_core::join::{CODE_LIFE, MEETING_MESSAGE, MEETING_MOST, Meeting, UNTIL_HEADER};
use axum::extract::RawQuery;

/// The most meetings open at once, across every caller.
const OPEN_MOST: usize = 10_000;

struct Room {
    until: Instant,
    said: Vec<String>,
    wake: Arc<Notify>,
}

/// Every meeting open now, and how often each caller opens and speaks.
pub(super) struct Meetings {
    rooms: Mutex<HashMap<String, Room>>,
    opened: Mutex<Limiter<Caller>>,
    spoken: Mutex<Limiter<Caller>>,
}

impl Default for Meetings {
    fn default() -> Self {
        Meetings { rooms: Mutex::new(HashMap::new()), opened: Mutex::new(Limiter::new(20, 3600)), spoken: Mutex::new(Limiter::new(60, 60)) }
    }
}

/// A meeting's name: 32 hex characters ([`airband_core::join::meeting_of`]).
fn is_meeting(m: &str) -> bool {
    airband_core::encode::is_hex(m, 32..=32)
}

fn status(code: StatusCode) -> Response {
    code.into_response()
}

impl Meetings {
    fn sweep(rooms: &mut HashMap<String, Room>, now: Instant) {
        rooms.retain(|_, r| r.until > now);
    }
}

pub(super) async fn open_meeting(State(relay): State<Arc<Relay>>, Path(m): Path<String>, headers: HeaderMap) -> Response {
    if !is_meeting(&m) {
        return status(StatusCode::NOT_FOUND);
    }
    let now = Instant::now();
    let wall = airband_core::clock::now_secs();
    let Some(until) = header(&headers, UNTIL_HEADER).and_then(|u| u.parse::<u64>().ok()).filter(|u| *u > wall) else {
        return status(StatusCode::BAD_REQUEST);
    };
    let lasts = Duration::from_secs((until - wall).min(CODE_LIFE));
    let mut rooms = held(&relay.meetings.rooms);
    Meetings::sweep(&mut rooms, now);
    if rooms.contains_key(&m) {
        return status(StatusCode::CONFLICT);
    }
    if rooms.len() >= OPEN_MOST || !held(&relay.meetings.opened).allow(&caller(&headers), now) {
        return status(StatusCode::TOO_MANY_REQUESTS);
    }
    rooms.insert(m, Room { until: now + lasts, said: Vec::new(), wake: Arc::new(Notify::new()) });
    status(StatusCode::OK)
}

pub(super) async fn speak(State(relay): State<Arc<Relay>>, Path(m): Path<String>, headers: HeaderMap, body: Bytes) -> Response {
    if body.len() > MEETING_MESSAGE {
        return status(StatusCode::PAYLOAD_TOO_LARGE);
    }
    let Ok(text) = String::from_utf8(body.to_vec()) else { return status(StatusCode::BAD_REQUEST) };
    let now = Instant::now();
    let mut rooms = held(&relay.meetings.rooms);
    Meetings::sweep(&mut rooms, now);
    let Some(room) = rooms.get_mut(&m) else { return status(StatusCode::NOT_FOUND) };
    if room.said.len() >= MEETING_MOST || !held(&relay.meetings.spoken).allow(&caller(&headers), now) {
        return status(StatusCode::TOO_MANY_REQUESTS);
    }
    room.said.push(text);
    room.wake.notify_waiters();
    status(StatusCode::OK)
}

/// `after=n` from a look's query: 0 when it says none.
fn after_of(query: Option<&str>) -> Option<usize> {
    match query.unwrap_or_default().split('&').find_map(|kv| kv.strip_prefix("after=")) {
        None => Some(0),
        Some(n) => n.parse().ok(),
    }
}

pub(super) async fn listen(State(relay): State<Arc<Relay>>, Path(m): Path<String>, RawQuery(query): RawQuery) -> Response {
    let Some(after) = after_of(query.as_deref()) else { return status(StatusCode::BAD_REQUEST) };
    let until = Instant::now() + HOLD;
    loop {
        let wake = {
            let mut rooms = held(&relay.meetings.rooms);
            Meetings::sweep(&mut rooms, Instant::now());
            let Some(room) = rooms.get(&m) else { return status(StatusCode::NOT_FOUND) };
            if room.said.len() > after || Instant::now() >= until {
                return axum::Json(Meeting { said: room.said.iter().skip(after).cloned().collect() }).into_response();
            }
            room.wake.clone()
        };
        let notified = wake.notified();
        // a message left between the look and here is seen on the next look, a moment later at most
        let _woken = tokio::time::timeout(until.saturating_duration_since(Instant::now()).min(Duration::from_secs(1)), notified).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn relay() -> Arc<Relay> {
        let folder = std::env::temp_dir().join(format!("airband-relay-meet-{}", random_hex(6)));
        std::fs::create_dir_all(&folder).unwrap();
        Arc::new(Relay::new(push::Push::default(), HashMap::new(), store::folder(folder), None))
    }
    fn until(secs: u64) -> HeaderMap {
        let mut h = HeaderMap::new();
        h.insert(UNTIL_HEADER, (airband_core::clock::now_secs() + secs).to_string().parse().unwrap());
        h
    }
    async fn said(relay: &Arc<Relay>, m: &str, after: u32) -> (u16, Vec<String>) {
        let res = listen(State(relay.clone()), Path(m.into()), RawQuery(Some(format!("after={after}")))).await;
        let code = res.status().as_u16();
        let body = axum::body::to_bytes(res.into_body(), 1 << 20).await.unwrap();
        (code, serde_json::from_slice::<Meeting>(&body).map(|m| m.said).unwrap_or_default())
    }

    #[tokio::test]
    async fn a_meeting_is_opened_once_holds_what_is_said_and_no_more_than_it_may() {
        let relay = relay();
        let m = "ab".repeat(16);
        assert_eq!(open_meeting(State(relay.clone()), Path(m.clone()), until(300)).await.status(), 200);
        assert_eq!(open_meeting(State(relay.clone()), Path(m.clone()), until(300)).await.status(), 409, "one code, one meeting");
        assert_eq!(open_meeting(State(relay.clone()), Path("nothex".into()), until(300)).await.status(), 404);
        assert_eq!(speak(State(relay.clone()), Path("cd".repeat(16)), HeaderMap::new(), Bytes::from("{}")).await.status(), 404, "nobody opened it");
        assert_eq!(speak(State(relay.clone()), Path(m.clone()), HeaderMap::new(), Bytes::from("hello")).await.status(), 200);
        assert_eq!(said(&relay, &m, 0).await, (200, vec!["hello".to_string()]));
        // a look that is waiting is answered as soon as something is said
        let waiting = tokio::spawn({
            let relay = relay.clone();
            let m = m.clone();
            async move { said(&relay, &m, 1).await }
        });
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert_eq!(speak(State(relay.clone()), Path(m.clone()), HeaderMap::new(), Bytes::from("yes")).await.status(), 200);
        assert_eq!(waiting.await.unwrap(), (200, vec!["yes".to_string()]));
        for _ in 2..MEETING_MOST {
            assert_eq!(speak(State(relay.clone()), Path(m.clone()), HeaderMap::new(), Bytes::from("x")).await.status(), 200);
        }
        assert_eq!(speak(State(relay.clone()), Path(m.clone()), HeaderMap::new(), Bytes::from("x")).await.status(), 429);
        assert_eq!(speak(State(relay.clone()), Path(m.clone()), HeaderMap::new(), Bytes::from(vec![b'a'; MEETING_MESSAGE + 1])).await.status(), 413);
    }

    #[tokio::test]
    async fn a_meeting_ends_when_its_time_is_up() {
        let relay = relay();
        let m = "ef".repeat(16);
        assert_eq!(open_meeting(State(relay.clone()), Path(m.clone()), until(0)).await.status(), 400, "already over");
        assert_eq!(open_meeting(State(relay.clone()), Path(m.clone()), until(2)).await.status(), 200);
        held(&relay.meetings.rooms).get_mut(&m).unwrap().until = Instant::now();
        assert_eq!(said(&relay, &m, 0).await.0, 404);
    }
}
