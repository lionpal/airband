//! airband-relay: the meeting point for towers and radios that cannot reach each other directly.
//!
//! It keeps, per channel, the hash of the tower's pull token, the hash of its radio's token and the requests
//! in flight. It holds no keys and sees only sealed bytes (`airband.relay/1`, crates/airband-core/src/relay.rs).
//! Put it behind TLS, on a proxy or load balancer that adds the caller's address to `x-forwarded-for`: the
//! limits per address go by the last entry there, and without one every caller counts as the same address.
//!
//!   PORT                     port to listen on (7474 when not set)
//!   HOST                     address to listen on (0.0.0.0 when not set)
//!   AIRBAND_RELAY_DATA       folder kept in when no database is set (./relay-data when not set): channels.json,
//!                            closed.json, held/ with the messages kept for towers that are away, and the admin
//!                            page's waitlist.json and sessions.json
//!   DB_HOST and friends      keep all of it in Postgres instead (store.rs)
//!   AIRBAND_RELAY_DYNAMO     keep all of it in Amazon DynamoDB instead: the tables' prefix (store.rs), with AWS_REGION
//!   AWS_REGION               the region of everything the relay reaches in AWS: one client, made once (dynamo.rs)
//!   APNS_KEY and friends     Apple's push service (push.rs): all of them, or none
//!   AIRBAND_TESTFLIGHT_SECRET  the App Store Connect key that TestFlight invites are sent with, by its name in
//!                            AWS Secrets Manager, with AIRBAND_TESTFLIGHT_APP and AIRBAND_TESTFLIGHT_GROUP
//!                            (testflight.rs). Without it the admin page cannot send invites
//!   AIRBAND_ADMIN_SECRET     the admin page's allowlisted address and password, by its name in AWS Secrets
//!                            Manager (admin.rs). Without it nobody can sign in
//!   AIRBAND_RELAY_ADMISSION  if set, a tower must present this to open a channel; without it, anyone may,
//!                            within limits (so many new channels from one address in a day, and in all in an hour)
//!
//! Who may do what. A tower does everything with its channel's pull token, and opening a new channel also
//! takes the admission key. A radio does everything with its channel's radio token. Both tokens are made from
//! the pairing secret, and the relay holds only their hashes. A channel's name alone gets nothing.
//!
//!   PUT    /v1/channels/{c}             tower: open the channel (Bearer pull token; x-airband-radio-hash)
//!   DELETE /v1/channels/{c}             tower: close it, when its radio has been cut off. Its radio is told 410
//!                                       with CallRefused::Ended from then on
//!   GET    /v1/channels/{c}/pull        tower: the next sealed request, held up to 25 s (204 when none); one
//!                                       kept while it was away carries x-airband-kept. Each pull carries
//!                                       x-airband-pull (2 or 3) and names in x-airband-got what the one before
//!                                       got; a 3 also names its tower (x-airband-tower) and the kept message it
//!                                       is still answering for (x-airband-answering). 426 or 409 with a
//!                                       PullRefused when it is not taken
//!   POST   /v1/channels/{c}/reply/{id}  tower: the sealed answer to request id; with x-airband-kept, that it
//!                                       took the kept message id, and no body
//!   POST   /v1/channels/{c}/push        tower: a sealed notification for a push service to wake the phone with (push.rs)
//!   POST   /v1/channels/{c}/call        radio: a sealed request; the response is the sealed answer (Bearer radio token)
//!   POST   /v1/channels/{c}/queue       radio: a sealed message to keep for a tower that is away (x-airband-id names it)
//!   GET    /admin and /admin/…          the admin page, for Charles alone: who asked, and the TestFlight invites he
//!                                       chooses to send (admin.rs; with the `admin` feature, on by default)
//!   POST   /v1/waitlist                 the homepage's sign-up: an email address to tell when airband launches,
//!                                       kept and nothing sent (admin/signup.rs; with the `admin` feature)
//!   GET    /healthz
#![warn(clippy::let_underscore_must_use)]
// test code may touch files and build JSON by hand to stand in for the outside
#![cfg_attr(test, allow(clippy::disallowed_methods, clippy::disallowed_macros, clippy::let_underscore_must_use))]
use airband_core::relay::{ADMISSION_HEADER, ANSWERING_HEADER, CallRefused, GOT_HEADER, ID_HEADER, ORDERED_HEADER, PULL_HEADER, PullRefused, RADIO_HASH_HEADER, REQUEST_HEADER, Route, TOWER_HEADER};
use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post, put};
use axum::Router;
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};
use tokio::sync::{Notify, oneshot};
use airband_core::relay::{HELD_MOST, MAX_MESSAGE, NotPushed, PushAnswer, PushRequest, token_hash};
use airband_core::encode::random_hex;

#[cfg(feature = "admin")]
mod admin;
mod auth;
mod dynamo;
mod handlers;
mod limits;
mod meetings;
mod push;
#[cfg(feature = "admin")]
mod secret;
mod sign;
mod state;
mod store;
#[cfg(feature = "admin")]
mod testflight;
mod web;
use auth::*;
use handlers::*;
use limits::*;
use state::*;

/// A lock of the relay's, taken: the one way every `Mutex` here is locked, under one policy. A lock whose holder
/// panicked is taken as that holder left it. What these guard is what the relay holds in memory for requests in
/// flight (channels, counts, a signed pass) and the folder store's turn at its files, and each request checks it
/// again as it comes; refusing every request from then on would end the relay for everyone over one.
pub(crate) fn held<T>(lock: &Mutex<T>) -> MutexGuard<'_, T> {
    lock.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A setting from the environment, trimmed. Nothing when it is not set or says nothing.
fn var(k: &str) -> Option<String> {
    std::env::var(k).ok().map(|v| v.trim().to_string()).filter(|v| !v.is_empty())
}

/// What the environment sets up, or the reason it cannot be: said, and the relay ends.
fn or_exit<T>(set_up: Result<T, String>) -> T {
    set_up.unwrap_or_else(|e| {
        eprintln!("airband-relay: {e}");
        std::process::exit(2);
    })
}

/// The relay, and the admin page's routes when it has them.
async fn relay_from_env() -> (Arc<Relay>, Router) {
    // one AWS client, for the region the environment names, shared by everything that reaches AWS
    let aws = dynamo::region_from_env().map(|region| Arc::new(dynamo::Dynamo::new(region)));
    let chosen = or_exit(store::from_env(aws.as_ref()));
    let store = chosen.channels;
    // the database may be waking up or briefly unreachable at start: wait for it rather than start empty
    let mut saved = store.load().await;
    /// How many times, and how far apart, the channel list is read before the relay gives up: a minute in all.
    const LOAD_TRIES: u32 = 10;
    const LOAD_APART: Duration = Duration::from_secs(6);
    for attempt in 1..=LOAD_TRIES {
        if saved.is_ok() {
            break;
        }
        eprintln!("airband-relay: cannot read the channel list from {} (try {attempt} of {LOAD_TRIES}): {}", store.describe(), saved.as_ref().unwrap_err());
        tokio::time::sleep(LOAD_APART).await;
        saved = store.load().await;
    }
    let saved = saved.unwrap_or_else(|e| {
        eprintln!("airband-relay: giving up: {e}");
        std::process::exit(2);
    });
    println!("airband-relay: channels are kept in {}", store.describe());

    let channels = saved.open.into_iter().map(|(c, saved)| (c, Channel::from(saved))).collect::<HashMap<_, _>>();
    let admission = var("AIRBAND_RELAY_ADMISSION");
    println!("airband-relay: {} channels known; opening a channel {}", channels.len(), if admission.is_some() { "needs the admission key" } else { "is open to anyone" });
    let push = or_exit(push::Push::from_env());
    println!("airband-relay: {}", push.describe());
    #[cfg(feature = "admin")]
    let office = {
        let office = or_exit(admin::Office::from_env(chosen.admin, aws.as_ref()));
        println!("airband-relay: {}", office.describe());
        admin::routes(Arc::new(office))
    };
    #[cfg(not(feature = "admin"))]
    let office = {
        let _unused = aws;
        Router::new()
    };
    let relay = Arc::new(Relay::new(push, channels, store, admission).with_ended(saved.ended));
    // what a tower never came back for is cleared at start and then every hour, not only at start
    /// How often what a tower never came back for is cleared.
    const PURGE_EVERY: Duration = Duration::from_secs(3600);
    let purging = relay.clone();
    tokio::spawn(async move {
        loop {
            if let Err(e) = purging.store.held_purge().await {
                eprintln!("airband-relay: could not clear old kept messages: {e}");
            }
            tokio::time::sleep(PURGE_EVERY).await;
        }
    });
    (relay, office)
}

fn routes(relay: Arc<Relay>) -> Router {
    Router::new()
        .route(Route::Channel.pattern(), put(open).delete(close))
        .route(Route::Pull.pattern(), get(pull))
        .route(Route::Call.pattern(), post(call))
        .route(Route::Queue.pattern(), post(hold))
        .route(Route::Push.pattern(), post(wake_phone))
        .route(airband_core::join::MEETING_ROUTE, put(meetings::open_meeting).post(meetings::speak).get(meetings::listen))
        .route("/healthz", get(|| async { "ok" }))
        .layer(DefaultBodyLimit::max(MAX_MESSAGE))
        .route(Route::Reply("").pattern(), post(reply).layer(DefaultBodyLimit::max(airband_core::relay::MAX_REPLY)))
        .with_state(relay)
}

/// The port listened on when `PORT` does not say.
const PORT: u16 = 7474;

#[tokio::main]
async fn main() {
    if let Some(other) = std::env::args().nth(1) {
        eprintln!("airband-relay: no command \"{other}\" (it takes none; its settings are in the environment)");
        std::process::exit(1);
    }
    let port: u16 = match var("PORT") {
        None => PORT,
        Some(p) => p.parse().unwrap_or_else(|_| {
            eprintln!("airband-relay: PORT \"{p}\" is not a port number");
            std::process::exit(1)
        }),
    };
    let (relay, office) = relay_from_env().await;
    let app = routes(relay.clone()).merge(office.layer(DefaultBodyLimit::max(MAX_MESSAGE)));
    let host = var("HOST").unwrap_or_else(|| "0.0.0.0".into());
    let listener = tokio::net::TcpListener::bind((host.as_str(), port)).await.expect("cannot listen");
    println!("airband-relay on port {port}");
    axum::serve(listener, app)
        .with_graceful_shutdown(async move {
            asked_to_stop().await;
            relay.close_down();
        })
        .await
        .expect("the relay stopped");
}

/// Until the relay is asked to stop: SIGTERM, which systemd sends (infra/host/airband-relay.service), or Ctrl-C.
async fn asked_to_stop() {
    #[cfg(unix)]
    {
        let mut term = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()).expect("SIGTERM can be watched");
        tokio::select! {
            _ = term.recv() => {}
            _ = tokio::signal::ctrl_c() => {}
        }
    }
    #[cfg(not(unix))]
    {
        let _stopped = tokio::signal::ctrl_c().await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use airband_core::relay::{Answer, Call, Keys};

    /// A photo he attaches is made as large as 4096 pixels on its long side (3 to 4 MB, more for a detailed one),
    /// and a picture's copy on his computer as large again: each goes through the relay in parts, and the largest
    /// part, sealed, is a message the relay takes. One byte past what it passes is refused, as before.
    #[tokio::test]
    #[expect(clippy::disallowed_types, reason = "the test reaches the relay it started over HTTP, as a radio and a tower do, and not through the relay's own way out")]
    async fn the_largest_part_of_a_picture_goes_through_and_one_byte_more_than_a_message_does_not() {
        let folder = std::env::temp_dir().join(format!("airband-relay-parts-{}", random_hex(6)));
        std::fs::create_dir_all(&folder).unwrap();
        let relay = Arc::new(Relay::new(push::Push::default(), HashMap::new(), store::folder(folder.clone()), None));
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let at = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, routes(relay)).await });
        let keys = Keys::derive(&airband_core::relay::new_secret()).unwrap();
        let web = reqwest::Client::new();
        let opened = web.put(keys.to(&at, Route::Channel)).bearer_auth(&keys.pull_token).header(RADIO_HASH_HEADER, token_hash(&keys.radio_token)).send().await.unwrap();
        assert_eq!(opened.status().as_u16(), 201);

        // Only the reply route takes a full MiB. A reply with no waiting call reaches the handler.
        let reply = |n| web.post(keys.to(&at, Route::Reply("unclaimed"))).bearer_auth(&keys.pull_token).body(vec![1u8; n]).send();
        assert_eq!(reply(airband_core::relay::MAX_REPLY).await.unwrap().status().as_u16(), 410);
        assert_eq!(reply(airband_core::relay::MAX_REPLY + 1).await.unwrap().status().as_u16(), 413);

        // a part of a photo he attaches, the largest a part may be: a radio's parts are smaller than a picture's
        let data = airband_core::encode::base64(&vec![0xA5; airband_core::radio::PICTURE_PART]);
        let part = airband_core::radio::AttachmentPart { id: "ab".repeat(8), name: "photo-1.jpg".into(), from: 0, total: 4 * 1024 * 1024, data: data.clone() };
        let call: Call = serde_json::from_value(serde_json::json!({ "t": 0, "id": "c1", "method": "POST", "path": "attachment", "body": part })).unwrap();
        let sealed = keys.seal_call(&call);
        assert!(sealed.len() <= MAX_MESSAGE, "{} bytes", sealed.len());
        let leave = |body: Vec<u8>, id: &str| web.post(keys.to(&at, Route::Queue)).bearer_auth(&keys.radio_token).header(ID_HEADER, id).body(body).send();
        assert_eq!(leave(sealed, "aaaaaaaa01").await.unwrap().status().as_u16(), 202, "the relay took it");
        assert_eq!(leave(vec![1; MAX_MESSAGE + 1], "aaaaaaaa02").await.unwrap().status().as_u16(), 413);

        // the tower's answer with the largest part of a picture fits as it is, and is not turned into a refusal
        let answer = Answer { id: "c1".into(), status: 200, body: serde_json::json!({ "data": data, "next": airband_core::radio::PICTURE_PART, "done": false }) };
        let sealed = keys.seal_answer_for_relay(&answer);
        assert!(sealed.len() <= MAX_MESSAGE);
        assert_eq!(keys.open_answer(&sealed, "c1").unwrap().status, 200);
        let _ = std::fs::remove_dir_all(folder);
    }

    /// The server's setup (infra/host/setup.sh), run against a stand-in server: a deploy whose relay or Caddy
    /// does not take its new files puts back every file it changed, not only the relay's binary.
    #[cfg(unix)]
    #[test]
    fn a_deploy_that_fails_puts_back_every_file_it_changed() {
        let script = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../infra/test-host-setup.sh");
        let ran = std::process::Command::new("bash").arg(&script).output().expect("bash runs");
        assert!(ran.status.success(), "{}{}", String::from_utf8_lossy(&ran.stdout), String::from_utf8_lossy(&ran.stderr));
    }
}
