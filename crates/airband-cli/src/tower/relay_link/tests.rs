use super::*;
use super::links::Links;
use super::pull::{Answering, refused_pull};
use std::sync::atomic::Ordering;

#[tokio::test(flavor = "multi_thread")]
async fn a_pairing_undone_is_never_opened_on_the_relay_again() {
    let app = crate::tower::http::tests::app("unpaired-link");
    let phone = crate::config::PairedRadio { name: "phone".into(), secret: "11".repeat(32).into() };
    app.settings.change(|c| c.pairings.push(phone.clone())).unwrap();
    // a relay nothing listens on: were it asked, the link would wait on it, not end
    let serve = Serve::new(&app, Some("http://127.0.0.1:9".into()), &super::Wanted::Radio(phone.clone()), crate::tower::http::router(app.clone()), tokio::runtime::Handle::current()).unwrap();
    assert!(serve.still_paired());
    app.settings.change(|c| c.pairings.clear()).unwrap();
    assert!(!serve.still_paired());
    let ended = tokio::task::spawn_blocking(move || serve.run());
    let ended = tokio::time::timeout(Duration::from_secs(5), ended).await.expect("it ends without opening the channel").unwrap();
    assert_eq!(ended, Ended::Unpaired);
}

/// A relay that keeps the channel closed answers every open with 410: the link ends for good, and the
/// watcher never opens it again for the same pairing (the relay would count each open against the address).
#[tokio::test(flavor = "multi_thread")]
async fn a_channel_the_relay_keeps_closed_is_opened_once_and_never_again() {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let relay = format!("http://{}", listener.local_addr().unwrap());
    let opens = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let counted = opens.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let mut buf = [0u8; 4096];
            let _read = stream.read(&mut buf);
            counted.fetch_add(1, Ordering::SeqCst);
            stream.write_all(b"HTTP/1.1 410 Gone\r\ncontent-length: 0\r\nconnection: close\r\n\r\n").ok();
        }
    });
    let app = crate::tower::http::tests::app("closed-link");
    let phone = crate::config::PairedRadio { name: "phone".into(), secret: "22".repeat(32).into() };
    app.settings.change(|c| {
        c.pairings.push(phone.clone());
        c.relay = Some(relay.clone());
    })
    .unwrap();
    let serve = Serve::new(&app, Some(relay), &super::Wanted::Radio(phone.clone()), crate::tower::http::router(app.clone()), tokio::runtime::Handle::current()).unwrap();
    let ended = tokio::time::timeout(Duration::from_secs(5), tokio::task::spawn_blocking(move || serve.run())).await.unwrap().unwrap();
    assert_eq!(ended, Ended::Closed);
    assert_eq!(opens.load(Ordering::SeqCst), 1);
    // the watcher, with the same pairing wanted, opens it once of its own and never again
    let (router, handle) = (crate::tower::http::router(app.clone()), tokio::runtime::Handle::current());
    let mut links = Links::default();
    links.watch(&app, &router, &handle);
    while links.running.values().any(|(_, t)| !t.is_finished()) {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    links.watch(&app, &router, &handle);
    links.watch(&app, &router, &handle);
    assert!(links.running.is_empty());
    assert_eq!(opens.load(Ordering::SeqCst), 2, "opened once by the watcher, and never again while the same pairing stands");
    // and its straight route is gone with it: a phone the relay keeps closed is not answered on the network
    assert!(app.served.is_empty());
}

/// A relay that answers each request with what `answer` says for it (its request line and headers, and how
/// many came before it), and keeps every request it was sent.
/// Each request is answered on a thread of its own, so one held open (a pull the relay holds) never holds up
/// the next.
fn fake_relay(answer: impl Fn(&str, usize) -> Vec<u8> + Send + Sync + 'static) -> (String, Arc<Mutex<Vec<String>>>) {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let relay = format!("http://{}", listener.local_addr().unwrap());
    let asked: Arc<Mutex<Vec<String>>> = Default::default();
    let kept = asked.clone();
    let answer = Arc::new(answer);
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let (kept, answer) = (kept.clone(), answer.clone());
            std::thread::spawn(move || {
                let mut buf = vec![0u8; 65536];
                let n = stream.read(&mut buf).unwrap_or(0);
                let head = String::from_utf8_lossy(&buf[..n]).to_lowercase();
                let before = { let mut k = crate::lock::held(&kept); k.push(head.clone()); k.len() - 1 };
                stream.write_all(&answer(&head, before)).ok();
            });
        }
    });
    (relay, asked)
}

fn serving(app: &Arc<App>, relay: &str, secret: &str) -> Serve {
    let phone = crate::config::PairedRadio { name: "phone".into(), secret: secret.into() };
    app.settings.change(|c| {
        c.pairings.push(phone.clone());
        c.relay = Some(relay.to_string());
    })
    .unwrap();
    Serve::new(app, Some(relay.into()), &super::Wanted::Radio(phone.clone()), crate::tower::http::router(app.clone()), tokio::runtime::Handle::current()).unwrap()
}

const CLOSE: &str = "content-length: 0\r\nconnection: close\r\n\r\n";

/// What a pull the fake relay was sent said in `header`.
fn said(asked: &str, header: &str) -> Option<String> {
    asked.lines().find_map(|l| l.strip_prefix(&format!("{header}: ")).map(|v| v.trim().to_string()))
}

#[tokio::test(flavor = "multi_thread")]
async fn an_answer_to_a_kept_message_that_does_not_reach_the_relay_is_handed_over_again_by_the_relay() {
    use airband_core::relay::{ANSWERING_HEADER, GOT_HEADER, KEPT_HEADER, PULL_HEADER, PULL_VERSION, TOWER_HEADER};
    // open; a kept one handed over; every reply refused (the relay's store is down); then pulls with nothing
    let (relay, asked) = fake_relay(|head, n| match n {
        _ if head.starts_with("put") => format!("HTTP/1.1 200 OK\r\n{CLOSE}").into_bytes(),
        _ if head.starts_with("post") => format!("HTTP/1.1 503 Busy\r\n{CLOSE}").into_bytes(),
        1 => b"HTTP/1.1 200 OK\r\nx-airband-request: k1\r\nx-airband-kept: 1\r\ncontent-length: 5\r\nconnection: close\r\n\r\nwhole".to_vec(),
        _ => format!("HTTP/1.1 204 No Content\r\n{CLOSE}").into_bytes(),
    });
    let app = crate::tower::http::tests::app("kept-answer-lost");
    let serve = serving(&app, &relay, &"33".repeat(32));
    let stop = serve.stop.clone();
    let running = tokio::task::spawn_blocking(move || serve.run());
    // until the answer was tried, and a pull after it no longer named it (one sent while the answer was on
    // its way still does)
    let tried = |asked: &[String]| asked.iter().position(|r| r.starts_with("post") && r.contains("/reply/k1"));
    let let_go = |asked: &[String]| tried(asked).and_then(|at| asked[at + 1..].iter().position(|r| r.starts_with("get") && said(r, ANSWERING_HEADER).is_none()).map(|n| at + 1 + n));
    let waited = tokio::time::timeout(Duration::from_secs(10), async {
        while let_go(&crate::lock::held(&asked)).is_none() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await;
    assert!(waited.is_ok(), "the pulls went on naming a kept message whose answer was refused");
    stop.store(true, Ordering::SeqCst);
    running.await.unwrap();
    let asked = crate::lock::held(&asked);
    let pulls: Vec<&String> = asked.iter().filter(|r| r.starts_with("get")).collect();
    // every pull says its version and the one tower it is from
    assert!(pulls.iter().all(|p| said(p, PULL_HEADER).as_deref() == Some(PULL_VERSION)));
    assert_eq!(pulls.iter().filter_map(|p| said(p, TOWER_HEADER)).collect::<std::collections::HashSet<_>>().len(), 1);
    // the pull after it says it got it; the answer went back marked kept, and was refused
    assert_eq!(said(pulls[1], GOT_HEADER).as_deref(), Some("k1"));
    let at = tried(&asked).unwrap();
    assert!(asked[at].contains(KEPT_HEADER));
    // while it was being answered the pulls named it, so the relay handed nothing kept meanwhile (on a busy
    // computer the answer can be tried before any other pull goes, so there may be none)
    let handed = asked.iter().position(|r| r.starts_with("get") && said(r, GOT_HEADER).as_deref() == Some("k1")).unwrap();
    assert!(asked.get(handed..at).unwrap_or_default().iter().filter(|r| r.starts_with("get")).all(|p| said(p, ANSWERING_HEADER).as_deref() == Some("k1")), "{asked:?}");
    // the work on it ended without the relay having its answer: the pulls stop naming it, and the relay, which
    // still keeps it, hands it over again. The tower sends nothing again of its own
    assert!(let_go(&asked).is_some());
    assert_eq!(asked.iter().filter(|r| r.contains("/reply/k1")).count(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_work_on_a_kept_message_that_panics_still_ends_its_answering() {
    let pulling = Arc::new(Mutex::new(Pulling::of_tower("t")));
    let handing = crate::lock::held(&pulling).handed("k1", true);
    assert_eq!(answering(&pulling).as_deref(), Some("k1"));
    let (turns, _inbox) = mpsc::channel();
    let guard = Answering { pulling: pulling.clone(), handing, delivered: false, turns };
    let died = tokio::spawn(async move {
        let _answering = guard;
        panic!("the work on it died");
    });
    assert!(died.await.is_err());
    assert_eq!(answering(&pulling), None);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_refused_pull_says_why_and_told_the_relay_nothing_so_what_was_got_is_said_again() {
    use airband_core::relay::GOT_HEADER;
    let (relay, asked) = fake_relay(|head, n| match n {
        _ if head.starts_with("put") => format!("HTTP/1.1 200 OK\r\n{CLOSE}").into_bytes(),
        _ if head.starts_with("post") => format!("HTTP/1.1 204 No Content\r\n{CLOSE}").into_bytes(),
        1 => b"HTTP/1.1 200 OK\r\nx-airband-request: r1\r\ncontent-length: 5\r\nconnection: close\r\n\r\nwhole".to_vec(),
        2 => b"HTTP/1.1 409 Conflict\r\ncontent-type: application/json\r\ncontent-length: 27\r\nconnection: close\r\n\r\n{\"refused\":\"another_tower\"}".to_vec(),
        _ => format!("HTTP/1.1 204 No Content\r\n{CLOSE}").into_bytes(),
    });
    let app = crate::tower::http::tests::app("pull-refused");
    let serve = serving(&app, &relay, &"55".repeat(32));
    let stop = serve.stop.clone();
    let running = tokio::task::spawn_blocking(move || serve.run());
    while crate::lock::held(&asked).iter().filter(|r| r.starts_with("get")).count() < 4 {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    stop.store(true, Ordering::SeqCst);
    running.await.unwrap();
    let asked = crate::lock::held(&asked);
    let pulls: Vec<&String> = asked.iter().filter(|r| r.starts_with("get")).collect();
    assert_eq!(said(pulls[1], GOT_HEADER).as_deref(), Some("r1"));
    assert_eq!(said(pulls[2], GOT_HEADER).as_deref(), Some("r1"), "the refused pull was not taken: it is said again");
    assert_eq!(said(pulls[3], GOT_HEADER), None, "and once taken, not again");
}

#[test]
fn he_is_told_which_side_to_update_or_that_another_computer_pulls() {
    use airband_core::relay::{PullRefused, Side};
    let read = |body: &str| serde_json::from_str::<PullRefused>(body).unwrap();
    assert_eq!(read(r#"{"refused":"other_version","older":"tower"}"#), PullRefused::OtherVersion { older: Side::Tower });
    assert!(refused_pull("r", Ok(read(r#"{"refused":"other_version","older":"tower"}"#))).contains("update airband here"));
    assert!(refused_pull("r", Ok(read(r#"{"refused":"other_version","older":"relay"}"#))).contains("update the relay"));
    assert!(refused_pull("r", Ok(read(r#"{"refused":"another_tower"}"#))).contains("another computer"));
    assert!(serde_json::from_str::<PullRefused>(r#"{"refused":"tomorrow"}"#).is_err());
    // an answer whose reason cannot be read is said as that, never as a reason guessed for it
    let unread = refused_pull("r", Err("expected value"));
    assert!(unread.contains("could not be read") && !unread.contains("update"), "{unread}");
}

/// What the pulls name as being answered for.
fn answering(p: &Arc<Mutex<Pulling>>) -> Option<String> {
    crate::lock::held(p).headers().into_iter().find(|(k, _)| *k == airband_core::relay::ANSWERING_HEADER).map(|(_, v)| v)
}

#[test]
fn the_work_on_an_earlier_handing_of_a_kept_message_never_lets_go_of_the_one_after_it() {
    let pulling = Arc::new(Mutex::new(Pulling::of_tower("t")));
    let (turns, inbox) = mpsc::channel();
    let first = crate::lock::held(&pulling).handed("k1", true);
    // the channel opened again while k1 was being answered: the relay hands it over a second time
    crate::lock::held(&pulling).reopened();
    let second = crate::lock::held(&pulling).handed("k1", true);
    drop(Answering { pulling: pulling.clone(), handing: first, delivered: false, turns: turns.clone() });
    assert_eq!(answering(&pulling).as_deref(), Some("k1"), "the first handing's work ending does not let go of the second");
    assert!(inbox.try_recv().is_err(), "and does not cut the pull in flight short");
    drop(Answering { pulling: pulling.clone(), handing: second, delivered: true, turns });
    assert_eq!(answering(&pulling), None);
    assert!(inbox.try_recv().is_err(), "its answer reached the relay: the pull in flight is left alone");
}

/// A kept message whose answer did not reach the relay is let go at once: the pull in flight, which still names it
/// and which the relay holds, is replaced by one that does not, without waiting out the hold.
#[tokio::test(flavor = "multi_thread")]
async fn a_kept_message_whose_answer_failed_is_let_go_without_waiting_out_the_pull_in_flight() {
    use airband_core::relay::ANSWERING_HEADER;
    let (relay, asked) = fake_relay(|head, n| match n {
        _ if head.starts_with("put") => format!("HTTP/1.1 200 OK\r\n{CLOSE}").into_bytes(),
        _ if head.starts_with("post") => format!("HTTP/1.1 503 Busy\r\n{CLOSE}").into_bytes(),
        1 => b"HTTP/1.1 200 OK\r\nx-airband-request: k1\r\nx-airband-kept: 1\r\ncontent-length: 5\r\nconnection: close\r\n\r\nwhole".to_vec(),
        // a pull that still names k1 is held as the relay holds it, far longer than this test waits
        _ if said(head, ANSWERING_HEADER).is_some() => {
            std::thread::sleep(Duration::from_secs(30));
            format!("HTTP/1.1 204 No Content\r\n{CLOSE}").into_bytes()
        }
        _ => format!("HTTP/1.1 204 No Content\r\n{CLOSE}").into_bytes(),
    });
    let app = crate::tower::http::tests::app("kept-let-go");
    let serve = serving(&app, &relay, &"66".repeat(32));
    let stop = serve.stop.clone();
    let running = tokio::task::spawn_blocking(move || serve.run());
    let freed = tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            let seen = crate::lock::held(&asked).clone();
            let tried = seen.iter().position(|r| r.starts_with("post") && r.contains("/reply/k1"));
            if tried.is_some_and(|at| seen[at + 1..].iter().any(|r| r.starts_with("get") && said(r, ANSWERING_HEADER).is_none())) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await;
    assert!(freed.is_ok(), "the kept line was held until the pull in flight ended");
    stop.store(true, Ordering::SeqCst);
    drop(running);
}

/// The tower pulls under one id it keeps, so a link started again (after a restart, or under another spelling of
/// the relay's address) is never taken by the relay for another computer.
#[tokio::test(flavor = "multi_thread")]
async fn a_link_started_again_pulls_under_the_same_tower_id() {
    use airband_core::relay::TOWER_HEADER;
    let app = crate::tower::http::tests::app("tower-id");
    let phone = crate::config::PairedRadio { name: "phone".into(), secret: "77".repeat(32).into() };
    let tower = |relay: &str| {
        let serve = Serve::new(&app, Some(relay.into()), &super::Wanted::Radio(phone.clone()), crate::tower::http::router(app.clone()), tokio::runtime::Handle::current()).unwrap();
        let said = crate::lock::held(&serve.pulling).headers();
        said.into_iter().find(|(k, _)| *k == TOWER_HEADER).map(|(_, v)| v)
    };
    assert_eq!(tower("https://relay.example"), tower("https://RELAY.example/"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_request_cut_off_on_the_way_is_never_said_to_be_got_and_one_read_whole_is() {
    // open; a pull cut off mid-body; a pull read whole; then pulls with nothing
    let (relay, asked) = fake_relay(|head, n| match n {
        _ if head.starts_with("put") => format!("HTTP/1.1 200 OK\r\n{CLOSE}").into_bytes(),
        1 => b"HTTP/1.1 200 OK\r\nx-airband-request: cut\r\ncontent-length: 400\r\nconnection: close\r\n\r\nshort".to_vec(),
        2 => b"HTTP/1.1 200 OK\r\nx-airband-request: whole\r\ncontent-length: 5\r\nconnection: close\r\n\r\nwhole".to_vec(),
        _ => format!("HTTP/1.1 204 No Content\r\n{CLOSE}").into_bytes(),
    });
    let app = crate::tower::http::tests::app("got-after-read");
    let serve = serving(&app, &relay, &"44".repeat(32));
    let stop = serve.stop.clone();
    let running = tokio::task::spawn_blocking(move || serve.run());
    while crate::lock::held(&asked).len() < 5 {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    stop.store(true, Ordering::SeqCst);
    running.await.unwrap();
    let asked = crate::lock::held(&asked);
    let got = |n: usize| asked[n].lines().find_map(|l| l.strip_prefix(&format!("{}: ", airband_core::relay::GOT_HEADER)).map(str::to_string));
    assert_eq!(got(2), None, "the cut-off one is handed over again, not said to be got");
    assert_eq!(got(3).as_deref(), Some("whole"));
    assert_eq!(got(4), None, "said once, to the pull after it");
}

#[test]
fn the_relays_statuses_are_read_in_one_place() {
    assert_eq!(RelaySaid::of(201), RelaySaid::Done);
    assert_eq!(RelaySaid::of(204), RelaySaid::Nothing);
    assert_eq!(RelaySaid::of(409), RelaySaid::Refused);
    assert_eq!(RelaySaid::of(410), RelaySaid::Closed);
    assert_eq!(RelaySaid::of(426), RelaySaid::OtherVersion);
    assert_eq!(RelaySaid::of(418), RelaySaid::Other(418));
}

/// What each address serves. This computer's own serves every route opened by a token, and the sealed one; an
/// address on a network, his private network's (Tailscale) as his local network's, serves only a paired radio's
/// sealed requests, and refuses one with a token, the tower's own included, as not allowed there.
#[tokio::test(flavor = "multi_thread")]
async fn an_address_on_a_network_serves_only_sealed_requests_and_this_computers_own_every_route() {
    use airband_core::radio::wire::{Endpoint, Method, Refusal};
    use crate::tower::now_ms;
    use tower::ServiceExt;
    let app = crate::tower::http::tests::app("what-each-address-serves");
    let phone = crate::config::PairedRadio { name: "phone".into(), secret: "33".repeat(32).into() };
    app.settings.change(|c| c.pairings.push(phone.clone())).unwrap();
    let serve = Serve::new(&app, None, &super::Wanted::Radio(phone.clone()), crate::tower::http::router(app.clone()), tokio::runtime::Handle::current()).unwrap();
    app.served.insert(serve.keys.channel.clone(), serve.clone());
    let with_token = |path: &str, token: &str| {
        let req = axum::http::Request::builder().method("POST").uri(path).header("authorization", format!("Bearer {token}")).header(airband_core::radio::RADIO_HEADER, "phone").header(airband_core::radio::SCHEMA_HEADER, airband_core::radio::SCHEMA).header("content-type", "application/json");
        req.body(axum::body::Body::from("{}")).unwrap()
    };
    let sealed = |id: &str| {
        let call = airband_core::relay::Call { t: now_ms(), id: id.into(), method: Method::Post, path: "/v1/radio/ready".into(), body: serde_json::json!({}), schema: airband_core::radio::SCHEMA.into(), presence: Default::default() };
        let path = serve.keys.straight("");
        axum::http::Request::builder().method("POST").uri(path).body(axum::body::Body::from(serve.keys.seal_call(&call))).unwrap()
    };
    let body = |res: axum::response::Response| async { axum::body::to_bytes(res.into_body(), usize::MAX).await.unwrap() };
    let answered = |bytes: &[u8], id: &str| serve.keys.open_answer(bytes, id).map(|a| a.status);

    // on a network: a token opens nothing, whichever route it names, and the refusal says why
    for (path, token) in [("/v1/radio/ready", "radio"), ("/v1/radio/ready", "own"), (airband_core::agent::at::Events::PATH, "own"), (crate::tower::STATUS_PATH, "own")] {
        let res = on_a_network(app.clone()).oneshot(with_token(path, token)).await.unwrap();
        assert_eq!(res.status().as_u16(), 403, "{path}");
        let refusal: Refusal = serde_json::from_slice(&body(res).await).unwrap();
        assert_eq!(refusal, crate::tower::Shut::SealedOnlyHere.refusal(), "{path}");
    }
    // and a paired radio's sealed request is served
    let res = on_a_network(app.clone()).oneshot(sealed("on-a-network")).await.unwrap();
    assert_eq!(res.status().as_u16(), 200);
    assert_eq!(answered(&body(res).await, "on-a-network"), Some(200));

    // this computer's own address: the token routes as before, and the sealed one
    let here = || at_this_computer(app.clone(), crate::tower::http::router(app.clone()));
    let res = here().oneshot(with_token("/v1/radio/ready", "radio")).await.unwrap();
    assert_eq!(res.status().as_u16(), 200);
    let res = here().oneshot(sealed("on-this-computer")).await.unwrap();
    assert_eq!(answered(&body(res).await, "on-this-computer"), Some(200));
}

/// A paired radio's request, sealed, sent both ways a radio sends one: straight over his network (the sealed
/// route at an address on a network) and through the relay (as `answer` runs one the relay handed over). Each way's
/// status and body. Every request goes under an id of its own: each is taken once.
struct BothWays {
    app: Arc<App>,
    serve: Serve,
    sent: std::sync::atomic::AtomicUsize,
}

impl BothWays {
    fn new(app: &Arc<App>, secret: &str, router: axum::Router) -> BothWays {
        let phone = crate::config::PairedRadio { name: "phone".into(), secret: secret.into() };
        app.settings.change(|c| c.pairings.push(phone.clone())).unwrap();
        let serve = Serve::new(app, None, &super::Wanted::Radio(phone), router, tokio::runtime::Handle::current()).unwrap();
        app.served.insert(serve.keys.channel.clone(), serve.clone());
        BothWays { app: app.clone(), serve, sent: Default::default() }
    }

    fn call(&self, method: airband_core::radio::wire::Method, path: &str, body: serde_json::Value) -> airband_core::relay::Call {
        let id = format!("both-ways-{}", self.sent.fetch_add(1, Ordering::SeqCst));
        airband_core::relay::Call { t: crate::tower::now_ms(), id, method, path: path.into(), body, schema: airband_core::radio::SCHEMA.into(), presence: Default::default() }
    }

    /// Over his network, as the phone sends it to a computer it can reach.
    async fn straight(&self, method: airband_core::radio::wire::Method, path: &str, body: serde_json::Value) -> (u16, serde_json::Value) {
        use tower::ServiceExt;
        let call = self.call(method, path, body);
        let req = axum::http::Request::builder().method("POST").uri(self.serve.keys.straight("")).body(axum::body::Body::from(self.serve.keys.seal_call(&call))).unwrap();
        let res = on_a_network(self.app.clone()).oneshot(req).await.unwrap();
        assert_eq!(res.status().as_u16(), 200, "a sealed request is answered sealed");
        let bytes = axum::body::to_bytes(res.into_body(), usize::MAX).await.unwrap();
        let answer = self.serve.keys.open_answer(&bytes, &call.id).expect("an answer this pairing's key opens");
        (answer.status, answer.body)
    }

    /// Through the relay: run as one the relay handed over is, just now.
    async fn relayed(&self, method: airband_core::radio::wire::Method, path: &str, body: serde_json::Value) -> (u16, serde_json::Value) {
        let call = self.call(method, path, body);
        self.serve.dispatch(&call, crate::tower::status::Via::Relay, true, Some(airband_core::relay::ReplyLimit::from_header(None))).await
    }
}

/// What reached the routes: who each request was from, and whether it was sealed. Kept by a layer around the
/// router, so it is what every route is given.
#[derive(Clone, Default)]
struct Given(Arc<Mutex<Vec<Reached>>>);

/// One request as the routes got it: its path, which radio it was from, and whether it was sealed.
type Reached = (String, Option<String>, bool);

impl Given {
    fn around(&self, router: axum::Router) -> axum::Router {
        let kept = self.0.clone();
        router.layer(axum::middleware::from_fn(move |req: axum::extract::Request, next: axum::middleware::Next| {
            let kept = kept.clone();
            async move {
                let radio = req.extensions().get::<crate::tower::http::RadioId>().map(|r| r.0.clone());
                let sealed = req.extensions().get::<crate::tower::http::Sealed>().is_some();
                crate::lock::held(&kept).push((req.uri().path().to_string(), radio, sealed));
                next.run(req).await
            }
        }))
    }
    fn take(&self) -> Vec<Reached> {
        std::mem::take(&mut *crate::lock::held(&self.0))
    }
}

/// Every radio route, asked by a paired radio straight over his network and through the relay: each reaches the
/// route with the same identity (which radio, sealed) and is answered the same either way. None is turned away
/// at the door as not allowed: a route takes or refuses what it is asked, whichever way it came, whatever its
/// method. (`PUT settings` was refused straight and through the relay alike, with no reason, as no route's own.)
#[tokio::test]
async fn every_radio_route_is_reached_the_same_way_straight_over_his_network_and_through_the_relay() {
    use airband_core::radio::wire::{Method, Refusal};
    let app = crate::tower::http::tests::app("both-ways-every-route");
    let given = Given::default();
    let both = BothWays::new(&app, &"44".repeat(32), given.around(crate::tower::http::router(app.clone())));
    let channel = both.serve.keys.channel.clone();
    // the routes that wait for something new wait with time paused
    tokio::time::pause();
    for (name, method, path) in airband_core::radio::wire::at::ALL {
        let path = path.replace("{id}", "x");
        let body = if *method == Method::Get { serde_json::Value::Null } else { serde_json::json!({}) };
        let (straight, relayed) = (both.straight(*method, &path, body.clone()).await, both.relayed(*method, &path, body).await);
        for (way, (status, body)) in [("straight", &straight), ("through the relay", &relayed)] {
            let refusal = serde_json::from_value::<Refusal>(body.clone()).ok();
            assert!(!matches!(refusal, Some(Refusal::NotAllowed { .. })), "{name} ({method} {path}) {way}: {status} {body}");
        }
        assert_eq!(straight.0, relayed.0, "{name} ({method} {path}): answered {} straight and {} through the relay", straight.1, relayed.1);
        let reached = given.take();
        assert_eq!(reached.len(), 2, "{name} ({method} {path}) reached the routes both ways");
        for (at, radio, sealed) in reached {
            assert_eq!((at.as_str(), radio.as_deref(), sealed), (path.as_str(), Some(channel.as_str()), true), "{name} ({method} {path})");
        }
    }
    // and one that is not a radio's route is refused both ways, saying why
    for (status, body) in [both.straight(Method::Get, crate::tower::STATUS_PATH, serde_json::Value::Null).await, both.relayed(Method::Get, crate::tower::STATUS_PATH, serde_json::Value::Null).await] {
        assert_eq!((status, serde_json::from_value::<Refusal>(body).unwrap()), (403, crate::tower::Shut::NotARadioRoute.refusal()));
    }
}

/// A stand-in for a held agent's holder, at the place the tower reaches it: it says the agent's permission mode
/// is `default`, and takes every change.
fn stand_in_holder(id: &str) {
    use crate::hold::{HeldSetting, Line, State};
    use std::io::{BufRead, Write};
    let at = crate::tower::edges::holder::socket(id).display().to_string();
    let ready = Line::written_in(2, State::Ready { session: None, login: None, launch: None, offers: Default::default(), settings: vec![HeldSetting { id: "mode".into(), now: Some("default".into()), choices: Vec::new() }] });
    let taken = Line::written_in(2, crate::hold::Answer::Taken);
    #[cfg(unix)]
    let listener = {
        std::fs::create_dir_all(std::path::Path::new(&at).parent().unwrap()).unwrap();
        let _ = std::fs::remove_file(&at);
        std::os::unix::net::UnixListener::bind(&at).unwrap()
    };
    #[cfg(windows)]
    let mut listener = crate::win::PipeListener::open(&at).unwrap();
    std::thread::spawn(move || {
        loop {
            #[cfg(unix)]
            let conn = listener.accept().map(|(c, _)| c);
            #[cfg(windows)]
            let conn = listener.accept();
            let Ok(mut conn) = conn else { return };
            let mut line = String::new();
            let _read = std::io::BufReader::new(&mut conn).read_line(&mut line);
            let answer = if line.contains("\"set\"") { &taken } else { &ready };
            conn.write_all(format!("{answer}\n").as_bytes()).ok();
        }
    });
}

/// An agent of Claude Code's that airband runs, started from his phone, with its permission mode changed by
/// line while it runs (as its launcher that comes with airband does).
fn held_claude(app: &Arc<App>, id: &str) {
    let settings = airband_core::tools::LinesSettings { set: [("mode".to_string(), "{value}".to_string())].into(), ..Default::default() };
    let launcher = crate::config::Launcher { name: "held claude".into(), harness: "claude-code".into(), held: Some(crate::config::Held::Lines { fresh: Vec::new(), resume: Vec::new(), line: "{text}".into(), stop: None, settings }), ..Default::default() };
    app.settings.change(|c| _ = c.launchers.insert("held claude".into(), launcher)).unwrap();
    let agent = airband_core::agent::Agent { cwd: Some("/w/shop".into()), deliver: Some(airband_core::agent::Deliver::Held), ..crate::adapters::agent_with(id, "claude-code") };
    let mut inner = app.change();
    inner.check_in(&agent).expect("taken in");
    inner.held.push(crate::tower::held::Kept { id: id.into(), cwd: "/w/shop".into(), launcher: "held claude".into(), ..crate::tower::held::Kept::default() });
}

/// He changes a setting of an agent he started from his phone, from his phone on the same network as the
/// computer: it is changed, as it is through the relay. And Bypass, which Claude Code takes only at the start,
/// is refused both ways in words that say what to do, never a bare "not allowed".
#[tokio::test(flavor = "current_thread")]
async fn a_setting_is_changed_straight_over_his_network_as_through_the_relay_and_bypass_is_told_why_not() {
    use airband_core::radio::wire::{Endpoint, Refusal, at};
    let app = crate::tower::http::tests::app("both-ways-settings");
    let id = format!("settings-{}", crate::config::random_hex(4));
    stand_in_holder(&id);
    held_claude(&app, &id);
    let both = BothWays::new(&app, &"55".repeat(32), crate::tower::http::router(app.clone()));
    let set = |value: &str, confirmed: bool| serde_json::to_value(airband_core::settings::SetSetting { agent: id.as_str().into(), setting: "mode".into(), value: value.into(), confirmed }).unwrap();
    let (method, path) = (<at::SetSetting as Endpoint>::METHOD, <at::SetSetting as Endpoint>::PATH);
    for (way, (status, body)) in [("straight", both.straight(method, path, set("acceptEdits", false)).await), ("through the relay", both.relayed(method, path, set("plan", false)).await)] {
        assert_eq!(status, 200, "{way}: {body}");
        let now: airband_core::settings::AgentSettings = serde_json::from_value(body).unwrap();
        assert!(now.settings.iter().any(|s| s.id == "mode"), "{way}: answered with its settings as they now are");
    }
    let told = Refusal::told("It was started without Bypass. End it and start it again with Bypass to use it.");
    for (way, (status, body)) in [("straight", both.straight(method, path, set("bypassPermissions", true)).await), ("through the relay", both.relayed(method, path, set("bypassPermissions", true)).await)] {
        assert_eq!((status, serde_json::from_value::<Refusal>(body).unwrap()), (409, told.clone()), "{way}");
    }
}

#[tokio::test]
async fn a_large_feed_fits_each_relays_replies_and_resumes_without_skipping_changes() {
    use airband_core::radio::wire::{Endpoint, Method, at};
    use airband_core::relay::{Answer, MAX_MESSAGE, MAX_REPLY, ReplyLimit};
    use crate::tower::Entry;

    let app = crate::tower::http::tests::app("relay-feed-pages");
    let both = BothWays::new(&app, &"55".repeat(32), crate::tower::http::router(app.clone()));
    let path = <at::Feed as Endpoint>::PATH;
    let (start, end) = {
        let mut inner = app.change();
        inner.record(Entry::his("first".into(), &[], "one".into()));
        let start = inner.rev();
        for n in 0..16 {
            inner.record(Entry::his(format!("line-{n}"), &[], "a \n".repeat(20_000)));
        }
        (start, inner.rev())
    };
    let (_, direct) = both.straight(Method::Get, &format!("{path}?since=0"), serde_json::Value::Null).await;
    assert_eq!(direct["messages"].as_array().unwrap().len(), 17);
    assert!(serde_json::to_vec(&direct).unwrap().len() > MAX_REPLY);

    for (header, max) in [(None, MAX_MESSAGE), (Some("1048576"), MAX_REPLY)] {
        let limit = ReplyLimit::from_header(header);
        let page = async |since| {
            let call = both.call(Method::Get, &format!("{path}?since={since}"), serde_json::Value::Null);
            let (status, body) = both.serve.dispatch(&call, crate::tower::status::Via::Relay, true, Some(limit)).await;
            let sealed = both.serve.keys.seal_reply(&Answer { id: call.id.clone(), status, body }, limit);
            assert!(sealed.len() <= max);
            let reply = both.serve.keys.open_answer(&sealed, &call.id).unwrap();
            assert_eq!(reply.status, 200);
            serde_json::from_value::<airband_core::radio::Feed>(reply.body).unwrap()
        };
        let newest = page(0u64).await;
        assert_eq!(newest.messages.last().unwrap().id.as_str(), "line-15");
        assert_eq!(newest.rev, end);
        assert!(newest.messages.len() < 16);
        if max == MAX_REPLY {
            assert!(serde_json::to_vec(&newest).unwrap().len() > MAX_MESSAGE);
        }
        let mut since = start;
        let mut ids = Vec::new();
        while since < end {
            let next = page(since).await;
            assert!(next.rev > since && next.rev <= end);
            since = next.rev;
            ids.extend(next.messages.into_iter().map(|m| m.id.to_string()));
        }
        assert_eq!(ids, (0..16).map(|n| format!("line-{n}")).collect::<Vec<_>>());
    }
}
