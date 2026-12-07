//! Events: a topic and words, published on any of his computers and seen on all of them for a few days
//! ([`EVENTS_KEPT_SECS`]). Each is numbered in this computer's log as it arrives, so another computer can be
//! given what it has not taken, and taken once, by its id. An event that arrives (here or from another computer)
//! is handed to the triggers that wait on its topic ([`super::arrived`]).
use super::*;
use airband_core::engine::{EVENT_LONGEST, Event, Numbered, topic_reads};
use rusqlite::params;

fn event_of(r: &rusqlite::Row<'_>) -> rusqlite::Result<Event> {
    Ok(Event { id: r.get(0)?, topic: r.get(1)?, text: r.get(2)?, from: r.get(3)?, at: r.get::<_, i64>(4)? as u64 })
}

/// Keep it, unless it is kept already. Whether it is new.
pub(in crate::tower) fn insert(store: &Store, e: &Event) -> bool {
    store.conn().execute("insert or ignore into bus (id, topic, text, src, at) values (?1, ?2, ?3, ?4, ?5)", params![e.id, e.topic, e.text, e.from, e.at as i64]).is_ok_and(|n| n > 0)
}

/// The events in this computer's log after `n`, oldest first, leaving out those the computer being told
/// published (it has them); how far into the log they reach; and whether there are more.
pub(in crate::tower) fn since(store: &Store, n: u64, not_from: &str, most: usize) -> (Vec<Numbered<Event>>, u64, bool) {
    let db = store.conn();
    let Ok(mut q) = db.prepare("select n, id, topic, text, src, at from bus where n > ?1 order by n limit ?2") else { return (Vec::new(), n, false) };
    let rows: Vec<Numbered<Event>> = q
        .query_map(params![n as i64, (most + 1) as i64], |r| Ok(Numbered { n: r.get::<_, i64>(0)? as u64, item: Event { id: r.get(1)?, topic: r.get(2)?, text: r.get(3)?, from: r.get(4)?, at: r.get::<_, i64>(5)? as u64 } }))
        .map(|rows| rows.flatten().collect())
        .unwrap_or_default();
    let more = rows.len() > most;
    let rows: Vec<Numbered<Event>> = rows.into_iter().take(most).collect();
    let upto = rows.last().map_or(n, |r| r.n);
    (rows.into_iter().filter(|r| station_of(&r.item.from) != not_from).collect(), upto, more)
}

/// The computer an event came from: what is before the `/` of who published it.
pub(in crate::tower) fn station_of(from: &str) -> &str {
    from.split('/').next().unwrap_or(from)
}

/// The newest events, newest first.
pub(in crate::tower) fn newest(store: &Store, most: usize) -> Vec<Event> {
    let db = store.conn();
    let Ok(mut q) = db.prepare("select id, topic, text, src, at from bus order by at desc, n desc limit ?1") else { return Vec::new() };
    q.query_map(params![most as i64], event_of).map(|rows| rows.flatten().collect()).unwrap_or_default()
}

/// Events with any of these words in their topic or text, newest first.
pub(in crate::tower) fn search(store: &Store, query: &str, most: usize) -> Vec<Event> {
    let words: Vec<String> = query.split_whitespace().filter(|w| w.chars().count() > 1).map(|w| format!("%{}%", w.replace(['%', '_'], ""))).collect();
    if words.is_empty() {
        return Vec::new();
    }
    let clause = (1..=words.len()).map(|i| format!("text like ?{i} or topic like ?{i}")).collect::<Vec<_>>().join(" or ");
    let db = store.conn();
    let Ok(mut q) = db.prepare(&format!("select id, topic, text, src, at from bus where {clause} order by at desc limit {most}")) else { return Vec::new() };
    q.query_map(rusqlite::params_from_iter(words.iter()), event_of).map(|rows| rows.flatten().collect()).unwrap_or_default()
}

/// Publish one from here: kept, handed to the triggers that wait on it, and told to his other computers.
pub(in crate::tower) async fn publish(app: &Arc<App>, topic: &str, text: &str, from: String) -> Result<Event, String> {
    let topic = topic.trim();
    if !topic_reads(topic) {
        return Err("a topic is words of letters, digits, - and _, joined by dots: shops.new-list".into());
    }
    let event = Event { id: config::random_hex(12), topic: topic.to_string(), text: airband_core::prose::clip(text.trim(), EVENT_LONGEST), from, at: now_secs() };
    let e = event.clone();
    app.db(move |store| insert(store, &e)).await;
    log(format!("event {} from {}", event.topic, event.from));
    arrived(app, std::slice::from_ref(&event));
    sync::share_later(app);
    Ok(event)
}

/// Publish one from the tower itself, if the engine is on: about a run that ended, an answer he gave.
pub(in crate::tower) fn tower_says(app: &Arc<App>, topic: &str, text: String, about: Option<&str>) {
    if !app.cfg().engine_on {
        return;
    }
    let station = config::station(&app.cfg());
    let from = about.map_or_else(|| station.clone(), |name| format!("{station}/{name}"));
    let (app2, topic) = (app.clone(), topic.to_string());
    app.tasks.now("an event from the tower", async move {
        if let Err(why) = publish(&app2, &topic, &text, from).await {
            log(format!("event {topic} not published: {why}"));
        }
    });
}
