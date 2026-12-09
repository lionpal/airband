//! Memory, events, his allows and leases passed between his computers, on each pair's sealed channel (the one
//! agents ask each other on), so every computer has all of them. Each call goes both ways: the caller sends what
//! the other has not taken from its logs and the leases it holds; the answer is the same the other way. Each
//! side keeps how far it has taken the other's logs (`synced`), and says so in every call, so a call that is lost
//! is only sent again. A computer tells the others whenever something changes here, and every minute besides,
//! which is also how each knows the others are there (a lease renewed, `heard`).
use super::*;
use airband_core::engine::{Allowed, Since, Sync, peer_at};
use airband_core::radio::wire::Endpoint;
use airband_core::relay::Call;
use rusqlite::params;
use std::path::Path;

/// How often the others are told, beyond each change.
pub(in crate::tower) const EVERY: Duration = Duration::from_secs(60);
/// How many of each are sent in one call.
const BATCH: usize = 200;
/// How many calls one telling may take, to catch a computer up that was away.
const ROUNDS: usize = 10;

/// How far this computer has taken another's logs (`taken`), and how far that one has taken this one's (`told`).
#[derive(Debug, Clone, Copy, Default)]
struct Places {
    taken: Since,
    told: Since,
}

fn places(store: &Store, station: &str) -> Places {
    store
        .conn()
        .query_row("select events_taken, docs_taken, events_told, docs_told from synced where station = ?1", params![station], |r| {
            Ok(Places { taken: Since { events: r.get::<_, i64>(0)? as u64, docs: r.get::<_, i64>(1)? as u64 }, told: Since { events: r.get::<_, i64>(2)? as u64, docs: r.get::<_, i64>(3)? as u64 } })
        })
        .unwrap_or_default()
}

fn set_places(store: &Store, station: &str, p: Places) {
    drop(store.conn().execute(
        "insert or replace into synced (station, events_taken, docs_taken, events_told, docs_told) values (?1, ?2, ?3, ?4, ?5)",
        params![station, p.taken.events as i64, p.taken.docs as i64, p.told.events as i64, p.told.docs as i64],
    ));
}

/// Every allow and refusal kept here.
pub(in crate::tower) fn allowed_all(store: &Store) -> Vec<Allowed> {
    let db = store.conn();
    let Ok(mut q) = db.prepare("select path, digest, at, by from allowed where refused = 0") else { return Vec::new() };
    q.query_map([], |r| Ok(Allowed { path: r.get(0)?, digest: r.get(1)?, at: r.get::<_, i64>(2)? as u64, by: r.get(3)? })).map(|rows| rows.flatten().collect()).unwrap_or_default()
}

/// Keep an allow: his tap on one of his computers' cards, passed on.
pub(in crate::tower) fn keep_allowed(store: &Store, a: &Allowed, refused: bool) -> bool {
    store
        .conn()
        .execute("insert or ignore into allowed (path, digest, at, by, refused) values (?1, ?2, ?3, ?4, ?5)", params![a.path, a.digest, a.at as i64, a.by, i64::from(refused)])
        .is_ok_and(|n| n > 0)
}

/// What this computer sends one that has taken its logs up to `told`.
fn outgoing(store: &Store, me: &str, to: &str, p: Places) -> Sync {
    let (events, events_upto, more_events) = bus::since(store, p.told.events, to, BATCH);
    let (docs, docs_upto, more_docs) = memory::since(store, p.told.docs, to, BATCH);
    let (events, agent_events) = events.into_iter()
        .filter(|e| !e.item.from.contains('/') || bus::station_of(&e.item.from) == me)
        .partition(|e| !e.item.from.contains('/') && e.item.author.is_none());
    Sync { from: me.to_string(), since: p.taken, upto: Since { events: events_upto, docs: docs_upto }, events, agent_events, docs, allowed: allowed_all(store), leases: Vec::new(), more: more_events || more_docs, off: false }
}

/// Take what another computer sent: what is new of it kept, and where to ask from next. What arrived, to hand on.
fn incoming(store: &Store, dir: &Path, sync: &Sync, peer_station: &str, mut p: Places) -> (Places, Vec<airband_core::engine::Event>, bool) {
    let mut events = Vec::new();
    // Legacy events carry display names only. Keep them for history. A verified agent event can wake
    // a subscription only when received from the pair for its originating station.
    let legacy = sync.events.iter().filter(|e| e.item.author.is_none());
    let scoped = sync.agent_events.iter().filter(|e| e.item.from.split_once('/').is_some_and(|(station, _)| station == peer_station));
    let mut batch: Vec<_> = legacy.chain(scoped).collect();
    batch.sort_by_key(|e| e.n);
    for e in batch {
        if airband_core::engine::topic_reads(&e.item.topic) && bus::insert(store, &e.item) {
            events.push(e.item.clone());
        }
    }
    let mut changed = false;
    for d in &sync.docs {
        changed |= memory::take(store, dir, d.item.clone());
    }
    for a in &sync.allowed {
        changed |= keep_allowed(store, a, false);
    }
    p.taken = Since { events: p.taken.events.max(sync.upto.events), docs: p.taken.docs.max(sync.upto.docs) };
    // how far it has taken this one's: never back, unless this one's logs were made again
    p.told = sync.since;
    (p, events, changed)
}

/// A worker and its first report can arrive in the same sync. Install approved roles and triggers first.
async fn dispatch(app: &Arc<App>, events: &[airband_core::engine::Event], changed: bool) {
    if events.is_empty() {
        if changed { agents::changed(app); }
        return;
    }
    let new_holder = events.iter().any(|e| e.author.as_ref().and_then(|a| a.name.as_deref())
        .is_some_and(|name| !app.engine.held_elsewhere(name, bus::station_of(&e.from), None)));
    if changed || new_holder {
        agents::settle(app).await;
    }
    arrived(app, events);
}

/// The answer to a sync call another computer made, or nothing when the call is not one.
pub(in crate::tower) async fn answer(app: &Arc<App>, pair: &str, call: &Call) -> Option<Value> {
    if (call.method, call.path.as_str()) != (<peer_at::Sync as Endpoint>::METHOD, <peer_at::Sync as Endpoint>::PATH) {
        return None;
    }
    let me = config::station(&app.cfg());
    let Ok(theirs) = serde_json::from_value::<Sync>(call.body.clone()) else {
        log(format!("engine: a sync from {} did not read", peers::tag(pair)));
        return Some(serde_json::to_value(Sync { from: me, ..Sync::default() }).unwrap_or_default());
    };
    let peer_station = app.cfg().peers.iter().find(|p| p.pair() == pair).map(|p| p.name.clone())?;
    let from = theirs.from.clone();
    if from == peer_station { heard(app, &from, &theirs.leases); }
    let (dir, me2, theirs2) = (app.engine.dir(), me.clone(), theirs);
    let (mine, events, changed) = app
        .db(move |store| {
            let p = places(store, &theirs2.from);
            let (p, events, changed) = incoming(store, &dir, &theirs2, &peer_station, p);
            set_places(store, &theirs2.from, p);
            (outgoing(store, &me2, &theirs2.from, p), events, changed)
        })
        .await;
    dispatch(app, &events, changed).await;
    let mut mine = mine;
    mine.leases = agents::leases_held(app);
    Some(serde_json::to_value(mine).unwrap_or_default())
}

/// Tell every linked computer what it has not taken, and take what each answers.
pub(in crate::tower) async fn share(app: &Arc<App>) {
    let cfg = app.cfg();
    if !cfg.peers_on || cfg.peers.is_empty() {
        return;
    }
    let me = config::station(&cfg);
    for peer in &cfg.peers {
        for _ in 0..ROUNDS {
            let (me2, name) = (me.clone(), peer.name.clone());
            let mut body = app.db(move |store| outgoing(store, &me2, &name, places(store, &name))).await;
            body.leases = agents::leases_held(app);
            let sent_more = body.more;
            let value = serde_json::to_value(&body).unwrap_or_default();
            let answer = match peers::outbound::call(app, peer, peer_at::Sync::METHOD, peer_at::Sync::PATH, value).await {
                Ok((200, answer)) => answer,
                // an older airband there has no such route
                Ok(_) | Err(peers::outbound::NotCalled::OtherVersion) => break,
                Err(peers::outbound::NotCalled::Unreachable(why)) => {
                    log(format!("engine: {} not told ({why})", peer.name));
                    break;
                }
            };
            let Ok(theirs) = serde_json::from_value::<Sync>(answer) else { break };
            // the engine off there (a tower from before it always ran): it answers with nothing, and has taken nothing
            if theirs.off || theirs.from.is_empty() {
                break;
            }
            if theirs.from == peer.name { heard(app, &theirs.from, &theirs.leases); }
            let dir = app.engine.dir();
            let name = peer.name.clone();
            let got_more = theirs.more;
            let (events, changed) = app
                .db(move |store| {
                    let p = places(store, &name);
                    let (p, events, changed) = incoming(store, &dir, &theirs, &name, p);
                    set_places(store, &name, p);
                    (events, changed)
                })
                .await;
            dispatch(app, &events, changed).await;
            if !sent_more && !got_more {
                break;
            }
        }
    }
}

/// Another computer was heard from: it is there, and the leases it holds are known.
fn heard(app: &Arc<App>, station: &str, leases: &[airband_core::engine::Lease]) {
    if station.is_empty() {
        return;
    }
    app.engine.with(|k| {
        k.heard.insert(station.to_string(), now_secs());
        for lease in leases.iter().filter(|l| l.station == station) {
            k.leases.insert(lease.agent.clone(), lease.clone());
        }
    });
}

/// Tell them soon, without waiting: called when something changed here. Several changes close together are told
/// in one go.
pub(in crate::tower) fn share_later(app: &Arc<App>) {
    let cfg = app.cfg();
    if !cfg.peers_on || cfg.peers.is_empty() {
        return;
    }
    if app.engine.with(|k| std::mem::replace(&mut k.telling, true)) {
        return;
    }
    let app2 = app.clone();
    app.tasks.now("telling the other computers", async move {
        tokio::time::sleep(Duration::from_secs(2)).await;
        app2.engine.with(|k| k.telling = false);
        Box::pin(share(&app2)).await;
    });
}

/// Every [`EVERY`], from soon after the tower starts.
pub(in crate::tower) async fn share_loop(app: Arc<App>) {
    tokio::time::sleep(Duration::from_secs(15)).await;
    loop {
        share(&app).await;
        tokio::time::sleep(EVERY).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use airband_core::{engine::Event, peer::Family};

    #[tokio::test]
    async fn old_peers_see_system_events_and_only_the_originating_pair_can_supply_an_agent_event() {
        let origin = crate::tower::http::tests::app_with("event-origin", serde_json::json!({}));
        let other = crate::tower::http::tests::app_with("event-destination", serde_json::json!({}));
        let batch = origin.db(|s| {
            for (id, from, author) in [("1", "station", None), ("2", "station/worker", Some(Family {
                name: Some("worker".into()), parent: Some("lead".into()), worker: true
            })), ("3", "station", None)] {
                assert!(bus::insert(s, &Event { id: id.into(), topic: "test.event".into(), text: id.into(), from: from.into(), author, at: 1 }));
            }
            outgoing(s, "station", "other", Places::default())
        }).await;
        let wire = serde_json::to_value(&batch).unwrap();
        assert_eq!(wire["events"].as_array().unwrap().iter().map(|e| e["id"].as_str().unwrap()).collect::<Vec<_>>(), ["1", "3"]);
        assert_eq!(wire["agent_events"][0]["id"], "2");
        other.db(move |s| {
            let events = |from, sync: &Sync| incoming(s, &std::env::temp_dir(), sync, from, Places::default()).1;
            let unconfirmed = events("another-station", &batch);
            assert_eq!(unconfirmed.iter().map(|e| e.id.as_str()).collect::<Vec<_>>(), ["1", "3"]);
            let direct = events("station", &batch);
            assert_eq!(direct.len(), 1);
            assert_eq!(direct[0].author, batch.agent_events[0].item.author);
            assert!(events("station", &batch).is_empty());
        }).await;
    }
}
