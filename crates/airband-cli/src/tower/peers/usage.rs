//! Per-account rate limits passed between linked computers (`airband_core::usage`): each tells the others
//! what it observed, and each answers with its own, so every computer converges on the freshest limits per
//! account without redundant provider probes. Only on the pair's sealed channel, and only rate limits (never
//! tokens or credentials).
use super::*;
use airband_core::radio::wire::Endpoint;
use airband_core::relay::Call;
use airband_core::usage::{UsageBook, peer_at};

/// How often each linked computer is told even without a local change, and how often we check passive local
/// observations (Claude `rate_limit_event` writes and Codex session tails) to push updates promptly.
pub(in crate::tower) const EVERY: Duration = Duration::from_secs(5 * 60);
const PASSIVE_CHECK_EVERY: Duration = Duration::from_secs(30);
const FIRST_AFTER: Duration = Duration::from_secs(20);

/// Answer a `/v1/peer/usage` call from a linked peer: merge what they observed and return ours.
pub(in crate::tower) fn answer(app: &Arc<App>, _pair: &str, call: &Call) -> Option<Value> {
    if (call.method, call.path.as_str()) != (<peer_at::Usage as Endpoint>::METHOD, <peer_at::Usage as Endpoint>::PATH) {
        return None;
    }
    let mine = if let Ok(told) = serde_json::from_value::<UsageBook>(call.body.clone()) {
        crate::tower::accounts::take_peer_usage(app, told)
    } else {
        crate::tower::accounts::usage_book(app)
    };
    Some(serde_json::to_value(&mine).unwrap_or_default())
}

/// Tell every linked computer what this one has observed, and merge what each answers.
pub(in crate::tower) async fn share(app: &Arc<App>) {
    let cfg = app.cfg();
    if !cfg.peers_on || cfg.peers.is_empty() {
        return;
    }
    for peer in &cfg.peers {
        let body = serde_json::to_value(crate::tower::accounts::usage_book(app)).unwrap_or_default();
        match outbound::call(app, peer, peer_at::Usage::METHOD, peer_at::Usage::PATH, body).await {
            Ok((200, answer)) => {
                if let Ok(theirs) = serde_json::from_value::<UsageBook>(answer) {
                    crate::tower::accounts::take_peer_usage(app, theirs);
                }
            }
            Ok(_) | Err(outbound::NotCalled::OtherVersion) => {}
            Err(outbound::NotCalled::Unreachable(why)) => log(format!("{}: usage not told ({why})", tag(&peer.pair()))),
        }
    }
}

/// Tell peers soon without blocking the caller: called when local rate limits update.
pub(in crate::tower) fn share_later(app: &Arc<App>) {
    if !app.cfg().peers_on || app.cfg().peers.is_empty() {
        return;
    }
    let app = app.clone();
    if let Ok(handle) = tokio::runtime::Handle::try_current() {
        handle.spawn(async move { Box::pin(share(&app)).await });
    }
}

/// Soon after startup, then check passive observations every 30 s (pushing immediately on change) and full
/// sync every [`EVERY`].
pub(in crate::tower) async fn share_loop(app: Arc<App>) {
    tokio::time::sleep(FIRST_AFTER).await;
    let mut last_full = Instant::now() - EVERY;
    loop {
        let passive_changed = crate::tower::accounts::sync_passive(&app).await;
        if passive_changed || last_full.elapsed() >= EVERY {
            share(&app).await;
            last_full = Instant::now();
        }
        tokio::time::sleep(PASSIVE_CHECK_EVERY).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use airband_core::radio::Limit;

    const SECRET: &str = "5ec0000000000000000000000000000000000000000000000000000000000009";

    fn tower(name: &str, station: &str, other: &str, side: &str) -> Arc<App> {
        let settings = serde_json::json!({ "station": station, "peers_on": true, "peers": [{ "name": other, "side": side, "secret": SECRET }] });
        crate::tower::http::tests::app_with(name, settings)
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn account_rate_limits_sync_both_ways_and_newest_wins() {
        let mac = tower("usage-peer-mac", "mac-us", "pc-us", "a");
        let pc = tower("usage-peer-pc", "pc-us", "mac-us", "b");
        outbound::in_process::link("mac-us", &mac);
        outbound::in_process::link("pc-us", &pc);

        let mut mac_book = UsageBook::default();
        mac_book.record("claude-code:id:a1".into(), vec![Limit { name: "week".into(), used: 0.30, resets_at: Some(9_000) }], 100, "mac-us");
        crate::tower::accounts::take_peer_usage(&mac, mac_book);

        let mut pc_book = UsageBook::default();
        pc_book.record("claude-code:id:a1".into(), vec![Limit { name: "week".into(), used: 0.75, resets_at: Some(9_000) }], 200, "pc-us");
        pc_book.record("codex:id:c1".into(), vec![Limit { name: "week".into(), used: 0.58, resets_at: Some(8_000) }], 150, "pc-us");
        crate::tower::accounts::take_peer_usage(&pc, pc_book);

        share(&mac).await;
        let mac_now = crate::tower::accounts::usage_book(&mac);
        let pc_now = crate::tower::accounts::usage_book(&pc);
        assert_eq!(mac_now.get("claude-code:id:a1").unwrap().limits[0].used, 0.75);
        assert_eq!(mac_now.get("codex:id:c1").unwrap().limits[0].used, 0.58);
        assert_eq!(mac_now, pc_now);
    }
}
