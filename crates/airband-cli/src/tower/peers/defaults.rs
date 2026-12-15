//! His defaults for new agents passed between his computers (`airband_core::defaults`): each tells the others
//! it is linked to what it holds, and each answers with its own, so both come to the newest of every value. A
//! computer tells them when its defaults change, as it starts, and every little while after: one that was away
//! catches up from the first that reaches it, or that it reaches. Only on the pair's channel, sealed; only while
//! messages between computers are on; and only defaults, never anything else of his.
use super::*;
use airband_core::defaults::{AgentDefaults, peer_at};
use airband_core::radio::wire::Endpoint;
use airband_core::relay::Call;

/// How often each linked computer is told, beyond each change: a computer back from sleep is caught up by then
/// at the latest, if it has not reached this one first.
pub(in crate::tower) const EVERY: Duration = Duration::from_secs(10 * 60);

/// The answer to a call on the defaults route, or nothing when it is not on it: what the other computer holds
/// taken, and this one's answered.
pub(in crate::tower) fn answer(app: &Arc<App>, pair: &str, call: &Call) -> Option<Value> {
    if (call.method, call.path.as_str()) != (<peer_at::Defaults as Endpoint>::METHOD, <peer_at::Defaults as Endpoint>::PATH) {
        return None;
    }
    if let Ok(told) = serde_json::from_value::<AgentDefaults>(call.body.clone())
        && let Err(why) = crate::tower::defaults::take(app, told, &tag(pair))
    {
        log(format!("defaults for new agents from {} not kept: {why}", tag(pair)));
    }
    Some(serde_json::to_value(&app.cfg().agent_defaults).unwrap_or_default())
}

/// Tell every linked computer what this one holds, and take what each answers. One that cannot be reached is
/// told the next time.
pub(in crate::tower) async fn share(app: &Arc<App>) {
    let cfg = app.cfg();
    if !cfg.peers_on || cfg.peers.is_empty() {
        return;
    }
    for peer in &cfg.peers {
        let body = serde_json::to_value(&app.cfg().agent_defaults).unwrap_or_default();
        match outbound::call(app, peer, peer_at::Defaults::METHOD, peer_at::Defaults::PATH, body).await {
            Ok((200, answer)) => {
                if let Ok(theirs) = serde_json::from_value::<AgentDefaults>(answer)
                    && let Err(why) = crate::tower::defaults::take(app, theirs, &tag(&peer.pair()))
                {
                    log(format!("defaults for new agents from {} not kept: {why}", tag(&peer.pair())));
                }
            }
            // an older airband there has no such route, and refuses it as it refuses every route it does not answer
            Ok(_) | Err(outbound::NotCalled::OtherVersion) => {}
            Err(outbound::NotCalled::Unreachable(why)) => log(format!("{}: defaults not told ({why})", tag(&peer.pair()))),
        }
    }
}

/// Tell them soon, without waiting on it: called when the defaults here changed.
pub(in crate::tower) fn share_later(app: &Arc<App>) {
    if !app.cfg().peers_on {
        return;
    }
    let app = app.clone();
    if let Ok(handle) = tokio::runtime::Handle::try_current() {
        handle.spawn(async move { Box::pin(share(&app)).await });
    }
}

/// Soon after the tower starts (once its links have had a moment to open), and every [`EVERY`] after.
pub(in crate::tower) async fn share_loop(app: Arc<App>) {
    tokio::time::sleep(FIRST_AFTER).await;
    loop {
        share(&app).await;
        tokio::time::sleep(EVERY).await;
    }
}

/// How long after the tower starts its linked computers are first told.
const FIRST_AFTER: Duration = Duration::from_secs(20);

#[cfg(test)]
mod tests {
    use super::*;
    use airband_core::defaults::DefaultsAsk;

    const SECRET: &str = "5ec0000000000000000000000000000000000000000000000000000000000006";

    fn tower(name: &str, station: &str, other: &str, side: &str) -> Arc<App> {
        let settings = serde_json::json!({ "station": station, "peers_on": true, "peers": [{ "name": other, "side": side, "secret": SECRET }] });
        crate::tower::http::tests::app_with(name, settings)
    }

    fn chose(value: Option<&str>, at: u64, by: &str) -> AgentDefaults {
        let mut d = AgentDefaults::default();
        d.set("claude-code", "mode", value.map(String::from), by, at);
        d
    }

    fn radio_tells(app: &Arc<App>, defaults: AgentDefaults) -> AgentDefaults {
        crate::tower::defaults::asked(app, DefaultsAsk { defaults, ..DefaultsAsk::default() }).unwrap().defaults
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_computer_away_during_a_change_catches_up_from_a_peer() {
        let mac = tower("defaults-peer-mac", "mac-de", "pc-de", "a");
        let pc = tower("defaults-peer-pc", "pc-de", "mac-de", "b");
        outbound::in_process::link("mac-de", &mac);
        // the pc is away (nothing reaches it): his phone tells only the mac, which tells the pc and does not reach it
        radio_tells(&mac, chose(Some("plan"), 100, "phone"));
        assert_eq!(pc.cfg().agent_defaults.value("claude-code", "mode"), None);
        // the pc back, it reaches the mac (as it starts)
        outbound::in_process::link("pc-de", &pc);
        share(&pc).await;
        assert_eq!(pc.cfg().agent_defaults.value("claude-code", "mode"), Some("plan"));
        // and a change on the pc reaches the mac the other way
        radio_tells(&pc, chose(None, 200, "laptop"));
        share(&pc).await;
        assert_eq!(mac.cfg().agent_defaults.value("claude-code", "mode"), None);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_peer_with_messages_off_is_told_nothing_and_answers_nothing() {
        let mac = tower("defaults-off-mac", "mac-off", "pc-off", "a");
        let pc = crate::tower::http::tests::app_with("defaults-off-pc", serde_json::json!({ "station": "pc-off", "peers_on": false, "peers": [{ "name": "mac-off", "side": "b", "secret": SECRET }] }));
        outbound::in_process::link("pc-off", &pc);
        radio_tells(&mac, chose(Some("plan"), 100, "phone"));
        share(&mac).await;
        assert_eq!(pc.cfg().agent_defaults.value("claude-code", "mode"), None);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn two_changes_from_two_devices_come_to_the_newest_on_every_computer_whatever_order() {
        let mac = tower("defaults-order-mac", "mac-or", "pc-or", "a");
        let pc = tower("defaults-order-pc", "pc-or", "mac-or", "b");
        outbound::in_process::link("pc-or", &pc);
        let (older, newer) = (chose(Some("plan"), 100, "phone"), chose(Some("acceptEdits"), 200, "laptop"));
        radio_tells(&mac, newer.clone());
        radio_tells(&pc, older.clone());
        // the older arriving late, from his phone, changes nothing where the newer is
        radio_tells(&mac, older);
        assert_eq!(mac.cfg().agent_defaults.value("claude-code", "mode"), Some("acceptEdits"));
        share(&mac).await;
        assert_eq!(pc.cfg().agent_defaults, mac.cfg().agent_defaults);
        assert_eq!(pc.cfg().agent_defaults.value("claude-code", "mode"), Some("acceptEdits"));
    }
}
