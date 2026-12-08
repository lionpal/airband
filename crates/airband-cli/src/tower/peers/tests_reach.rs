//! A call to another computer when its own addresses on his networks do not answer: it goes through the relay,
//! and the link says how it went. Before 0.9.41 a connection that timed out was taken as a call that might have
//! been taken, so it never went through the relay, and a computer away from the other's network could not reach it.
use super::tests::{pair, tower_linked};
use super::*;
use airband_core::radio::LinkWay;
use airband_core::radio::wire::Method;
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};

/// The pc served only through a stand-in relay, which hands each sealed call to the pc as the relay hands it to
/// the tower that pulls, and counts them. The mac is told the pc pulls there.
async fn behind_a_relay(mac: &Arc<App>, pc: &Arc<App>) -> Arc<AtomicUsize> {
    crate::tower::relay_link::serve_straight(pc, &pc.cfg().peers[0]);
    let to = mac.cfg().peers[0].clone();
    let path = airband_core::relay::Keys::derive_peer(&to.secret, to.side.other()).unwrap().straight("");
    let hits = Arc::new(AtomicUsize::new(0));
    let (pc, counted) = (pc.clone(), hits.clone());
    let relay = axum::Router::new().fallback(move |body: axum::body::Bytes| {
        let (pc, counted, path) = (pc.clone(), counted.clone(), path.clone());
        async move {
            use tower::ServiceExt;
            counted.fetch_add(1, SeqCst);
            let req = axum::http::Request::builder().method("POST").uri(path).body(axum::body::Body::from(body)).unwrap();
            crate::tower::relay_link::on_a_network(pc).oneshot(req).await.unwrap()
        }
    });
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let at = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, relay).await.ok() });
    mac.settings.change(|c| c.peers[0].relay = Some(at)).unwrap();
    hits
}

/// An address on this computer that nothing listens at: a connection to it is refused at once.
fn refusing() -> String {
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    format!("http://{}", l.local_addr().unwrap())
}

/// An address nothing routes to: a connection to it is never answered, as at an address of his home network
/// from away from it (or refused at once, on a network with no route at all).
const NEVER_ANSWERS: &str = "http://10.255.255.1:7373";

async fn cards(mac: &Arc<App>) -> Result<(u16, Value), outbound::NotCalled> {
    let to = mac.cfg().peers[0].clone();
    outbound::call(mac, &to, Method::Get, "/v1/peer/cards", Value::Null).await
}

fn failed_at(app: &App) -> Option<std::time::Instant> {
    app.peers.look(|st| st.direct.get(&pair()).and_then(|d| d.failed))
}

/// Whichever way the other computer's own address does not answer (no connection in time, a name not found, a
/// connection refused), the call goes through the relay and is answered, and the link says it got through that way.
#[tokio::test(flavor = "multi_thread")]
async fn a_computer_whose_own_addresses_do_not_answer_is_reached_through_the_relay() {
    let ways = [("never answers", NEVER_ANSWERS.to_string()), ("not found", "http://no-such-computer.invalid:7373".to_string()), ("refuses", refusing())];
    for (n, (how, addr)) in ways.into_iter().enumerate() {
        let (mac, _) = tower_linked(&format!("reach-mac-{n}"), "mac-r", "pc-r", "a");
        let (pc, _) = tower_linked(&format!("reach-pc-{n}"), "pc-r", "mac-r", "b");
        let hits = behind_a_relay(&mac, &pc).await;
        outbound::learned(&mac, &pair(), vec![addr]);
        let got = cards(&mac).await;
        assert!(matches!(got, Ok((200, _))), "{how}: {got:?}");
        assert_eq!(hits.load(SeqCst), 1, "{how}: through the relay, once");
        let link = links(&mac).remove(0);
        assert_eq!((link.computer.as_str(), link.reachable, link.way), ("pc-r", Some(true), Some(LinkWay::Relay)), "{how}");
        assert!(link.ok_at.is_some() && link.error.is_none(), "{how}: {link:?}");
    }
}

/// Once its own addresses have not answered, the calls in the next minute go straight to the relay, without
/// trying them again; after it, they are tried again.
#[tokio::test(flavor = "multi_thread")]
async fn the_minute_after_its_own_addresses_did_not_answer_calls_go_by_the_relay_alone() {
    let (mac, _) = tower_linked("reach-again-mac", "mac-r", "pc-r", "a");
    let (pc, _) = tower_linked("reach-again-pc", "pc-r", "mac-r", "b");
    let hits = behind_a_relay(&mac, &pc).await;
    outbound::learned(&mac, &pair(), vec![NEVER_ANSWERS.into()]);
    assert!(cards(&mac).await.is_ok());
    let first = failed_at(&mac).expect("its address is let be for a while");
    // within the minute: not tried again, so when it was given up on is as it was
    assert!(cards(&mac).await.is_ok());
    assert_eq!(failed_at(&mac), Some(first));
    assert_eq!(hits.load(SeqCst), 2);
    // after it: tried again, and given up on again, later
    let long_ago = std::time::Instant::now().checked_sub(Duration::from_secs(61)).unwrap();
    mac.peers.with(|st| st.direct.get_mut(&pair()).map(|d| d.failed = Some(long_ago)));
    assert!(cards(&mac).await.is_ok());
    assert!(failed_at(&mac).is_some_and(|at| at > first));
    assert_eq!(hits.load(SeqCst), 3);
}

/// A computer reached at its own address says so; one reached no way says why, in words, and the last time it
/// was reached is kept.
#[tokio::test(flavor = "multi_thread")]
async fn the_link_says_how_the_last_call_went_and_why_one_did_not() {
    let (mac, _) = tower_linked("reach-link-mac", "mac-r", "pc-r", "a");
    let (pc, _) = tower_linked("reach-link-pc", "pc-r", "mac-r", "b");
    // nothing called yet: not known
    assert_eq!(links(&mac), vec![outbound::link_unknown("pc-r")]);
    // straight, at an address the pc serves on
    crate::tower::relay_link::serve_straight(&pc, &pc.cfg().peers[0]);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let at = format!("http://{}", listener.local_addr().unwrap());
    let router = crate::tower::relay_link::on_a_network(pc.clone());
    tokio::spawn(async move { axum::serve(listener, router).await.ok() });
    outbound::learned(&mac, &pair(), vec![at]);
    assert!(cards(&mac).await.is_ok());
    let link = links(&mac).remove(0);
    assert_eq!((link.reachable, link.way), (Some(true), Some(LinkWay::Direct)));
    let reached = link.ok_at;
    // then no way at all: not there, and no relay
    outbound::learned(&mac, &pair(), vec![refusing()]);
    assert!(cards(&mac).await.is_err());
    let link = links(&mac).remove(0);
    assert_eq!(link.reachable, Some(false));
    assert!(link.error.as_deref().is_some_and(|w| w.contains("relay")), "{link:?}");
    assert!(link.error_at.is_some());
    assert_eq!(link.ok_at, reached, "when it was last reached is kept");
    // and the feed carries it
    let feed = serde_json::to_value(airband_core::radio::Feed { links: links(&mac), ..Default::default() }).unwrap();
    assert_eq!(feed["links"][0]["reachable"], false);
    assert_eq!(feed["links"][0]["way"], "direct");
}

/// The order another computer's addresses are tried in: its address on this computer's own network first, then
/// its other private ones, and its overlay address (Tailscale's range) last, and not at all from a computer with
/// none of its own, where it never answers. The one that answered last goes first, whatever it is.
#[test]
fn its_address_on_this_computers_network_is_tried_first_and_an_overlay_one_only_from_the_overlay() {
    use std::net::Ipv4Addr;
    let card: Vec<String> = ["http://100.80.149.74:7373", "http://10.0.0.9:7373", "http://192.168.1.193:7373"].map(String::from).to_vec();
    let home = (Ipv4Addr::new(192, 168, 1, 61), Ipv4Addr::new(255, 255, 255, 0));
    let tailnet = (Ipv4Addr::new(100, 101, 2, 3), Ipv4Addr::new(255, 192, 0, 0));
    // on his home network, with no overlay address: home first, the other private one, and no overlay
    assert_eq!(outbound::ranked(&card, &[home], None), ["http://192.168.1.193:7373", "http://10.0.0.9:7373"]);
    // on the overlay too: it comes last
    assert_eq!(outbound::ranked(&card, &[home, tailnet], None), ["http://192.168.1.193:7373", "http://10.0.0.9:7373", "http://100.80.149.74:7373"]);
    // away from home, on the overlay alone: neither private one is on its network, and the overlay is still last
    assert_eq!(outbound::ranked(&card, &[tailnet], None), ["http://10.0.0.9:7373", "http://192.168.1.193:7373", "http://100.80.149.74:7373"]);
    // the one that answered last goes first
    assert_eq!(outbound::ranked(&card, &[home, tailnet], Some("http://100.80.149.74:7373"))[0], "http://100.80.149.74:7373");
    // a name, not an address, is kept, after the private ones
    let named = vec!["http://pc.local:7373".to_string(), "http://192.168.1.193:7373".to_string()];
    assert_eq!(outbound::ranked(&named, &[home], None), ["http://192.168.1.193:7373", "http://pc.local:7373"]);
}

/// A tower that has not yet learnt where another computer takes calls straight (it has just started, and only
/// some calls ask for its cards) asks for them before its first call, so that call already goes straight: the
/// relay is not where a computer on his own network is reached after a restart.
#[tokio::test(flavor = "multi_thread")]
async fn the_first_call_after_starting_learns_its_addresses_and_goes_straight() {
    let (mac, _) = tower_linked("reach-first-mac", "mac-r", "pc-r", "a");
    let (pc, _) = tower_linked("reach-first-pc", "pc-r", "mac-r", "b");
    let hits = behind_a_relay(&mac, &pc).await;
    // the pc serves straight too, and its cards say where
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let router = crate::tower::relay_link::on_a_network(pc.clone());
    tokio::spawn(async move { axum::serve(listener, router).await.ok() });
    pc.settings.change(|c| c.port = port).unwrap();
    crate::lock::held(&pc.listening).push(std::net::Ipv4Addr::LOCALHOST);
    // nothing known of its addresses here: an ordinary call, not one for its cards
    assert!(mac.peers.look(|st| st.direct.get(&pair()).is_none()));
    let to = mac.cfg().peers[0].clone();
    let got = outbound::call(&mac, &to, Method::Get, "/v1/peer/defaults", Value::Null).await;
    assert!(got.is_ok(), "{got:?}");
    // its cards came through the relay, once; the call itself went straight
    assert_eq!(hits.load(SeqCst), 1);
    assert_eq!(links(&mac).remove(0).way, Some(LinkWay::Direct));
    // and the next does too, without asking again
    assert!(outbound::call(&mac, &to, Method::Get, "/v1/peer/defaults", Value::Null).await.is_ok());
    assert_eq!(hits.load(SeqCst), 1);
}
