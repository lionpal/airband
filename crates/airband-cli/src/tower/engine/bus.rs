//! Events: a topic and words, published on any of his computers and seen on all of them for a few days
//! ([`EVENTS_KEPT_SECS`]). Each is numbered in this computer's log as it arrives, so another computer can be
//! given what it has not taken, and taken once, by its id. An event that arrives (here or from another computer)
//! is handed to the triggers that wait on its topic ([`super::arrived`]).
use super::*;
use airband_core::engine::{EVENT_LONGEST, Event, Numbered, topic_reads};
use airband_core::peer::{Family, local::Sender};
use airband_core::schedule::Schedule;
use rusqlite::params;

fn event_of(r: &rusqlite::Row<'_>) -> rusqlite::Result<Event> {
    let author: Option<String> = r.get("author")?;
    let author = author.map(|s| serde_json::from_str(&s)).transpose().map_err(|e| rusqlite::Error::FromSqlConversionFailure(5, rusqlite::types::Type::Text, Box::new(e)))?;
    Ok(Event { id: r.get("id")?, topic: r.get("topic")?, text: r.get("text")?, from: r.get("src")?, at: r.get::<_, i64>("at")? as u64, author })
}

/// Keep it, unless it is kept already. Whether it is new.
pub(in crate::tower) fn insert(store: &Store, e: &Event) -> bool {
    store.conn().execute("insert or ignore into bus (id, topic, text, src, at, author) values (?1, ?2, ?3, ?4, ?5, ?6)", params![e.id, e.topic, e.text, e.from, e.at as i64, e.author.as_ref().map(serde_json::to_string).transpose().expect("family is serializable")]).is_ok_and(|n| n > 0)
}

/// Byte cap for one sync batch of events so events + docs always stay well under `airband_core::relay::MAX_MESSAGE`.
const SYNC_EVENT_BYTES: usize = 48 * 1024;

/// The events in this computer's log after `n`, oldest first, leaving out those the computer being told
/// published (it has them); how far into the log they reach; and whether there are more.
pub(in crate::tower) fn since(store: &Store, n: u64, not_from: &str, most: usize) -> (Vec<Numbered<Event>>, u64, bool) {
    let db = store.conn();
    let Ok(mut q) = db.prepare("select n, id, topic, text, src, at, author from bus where n > ?1 order by n limit ?2") else { return (Vec::new(), n, false) };
    let rows: Vec<Numbered<Event>> = q
        .query_map(params![n as i64, (most + 1) as i64], |r| Ok(Numbered { n: r.get::<_, i64>(0)? as u64, item: event_of(r)? }))
        .map(|rows| rows.flatten().collect())
        .unwrap_or_default();
    let mut more = rows.len() > most;
    let mut out = Vec::new();
    let mut upto = n;
    let mut used = 0usize;
    for row in rows.into_iter().take(most) {
        if station_of(&row.item.from) == not_from || local_failure(&row.item) {
            upto = row.n;
            continue;
        }
        let est = row.item.text.len() + row.item.topic.len() + row.item.from.len() + 128;
        if !out.is_empty() && used + est > SYNC_EVENT_BYTES {
            more = true;
            break;
        }
        used += est;
        upto = row.n;
        out.push(row);
    }
    (out, upto, more)
}

/// The failure belongs in local history. Its agent's lead gets a separate
/// addressed request for help. Older towers would broadcast the generic
/// event to everyone watching the topic, so skip it on the way out too.
fn local_failure(e: &Event) -> bool {
    e.topic == airband_core::engine::RUN_FAILED && e.author.is_some()
}

/// The computer an event came from: what is before the `/` of who published it.
pub(in crate::tower) fn station_of(from: &str) -> &str {
    from.split('/').next().unwrap_or(from)
}

/// The newest events, newest first.
pub(in crate::tower) fn newest(store: &Store, most: usize) -> Vec<Event> {
    let db = store.conn();
    let Ok(mut q) = db.prepare("select id, topic, text, src, at, author from bus order by at desc, n desc limit ?1") else { return Vec::new() };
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
    let Ok(mut q) = db.prepare(&format!("select id, topic, text, src, at, author from bus where {clause} order by at desc limit {most}")) else { return Vec::new() };
    q.query_map(rusqlite::params_from_iter(words.iter()), event_of).map(|rows| rows.flatten().collect()).unwrap_or_default()
}

/// The agent behind a publication comes from its session, independently of the displayed callsign.
pub(in crate::tower) fn publisher(app: &App, sender: Option<&Sender>) -> Result<(String, Option<Family>), String> {
    let station = config::station(&app.cfg());
    let Some(sender) = sender else { return Ok((station, None)) };
    let inner = app.read();
    let (id, callsign, _) = peers::sender(&inner, sender).ok_or("airband does not know this session as one of its agents")?;
    let family = peers::family(&inner, &id);
    Ok((format!("{station}/{}", family.name.as_ref().unwrap_or(&callsign)), Some(family)))
}

/// A trigger can start a named agent before it has a session. Its approved file identifies the recipient.
pub(in crate::tower) fn schedule_family(app: &App, s: &Schedule) -> Option<Family> {
    if let Some(path) = &s.agent_file {
        return app.engine.with(|k| {
            let a = k.listed.iter().find(|a| a.state == airband_core::engine::AgentState::Here && &a.path == path && a.name == s.callsign)?;
            Some(Family { name: Some(a.name.clone()), parent: a.reports_to.clone(), worker: a.reports_to.is_some() })
        });
    }
    Some(s.agent.as_deref().map(|id| peers::family(&app.read(), id)).unwrap_or_default())
}

/// A display name grants no access. Reports and requests for help address the worker's actual lead.
pub(in crate::tower) fn may_deliver(app: &App, e: &Event, to: Option<&Family>) -> bool {
    if local_failure(e) { return false }
    let Some((station, label)) = e.from.split_once('/') else { return e.author.is_none() };
    let (Some(author), Some(to)) = (&e.author, to) else { return false };
    if author.name.as_deref().is_some_and(|name| name != label || (e.topic != airband_core::engine::ASKED && Some(name) == to.name.as_deref())) || (author.parent.is_some() && !author.worker) {
        return false;
    }
    if e.topic.starts_with(airband_core::engine::NEEDS) || e.topic.starts_with(airband_core::engine::REPORTS) {
        let Some(lead) = author.parent.as_deref() else { return false };
        if to.name.as_deref() != Some(lead) || (e.topic != airband_core::engine::needs_topic(lead) && e.topic != airband_core::engine::reports_topic(lead)) {
            return false;
        }
    }
    if station != config::station(&app.cfg()) {
        return peers::remote_allowed(app, to, station, Some(author));
    }
    (!author.worker && !to.worker)
        || author.parent.as_ref().is_some_and(|p| to.name.as_ref() == Some(p))
        || to.parent.as_ref().is_some_and(|p| author.name.as_ref() == Some(p))
}

/// Publish one from here: kept, handed to the triggers that wait on it, and told to his other computers.
pub(in crate::tower) async fn publish(app: &Arc<App>, topic: &str, text: &str, from: String, author: Option<Family>) -> Result<Event, String> {
    let topic = topic.trim();
    if !topic_reads(topic) {
        return Err("a topic is words of letters, digits, - and _, joined by dots: shops.new-list".into());
    }
    let event = Event { id: config::random_hex(12), topic: topic.to_string(), text: airband_core::prose::clip(text.trim(), EVENT_LONGEST), from, author, at: now_secs() };
    let e = event.clone();
    app.db(move |store| insert(store, &e)).await;
    log(format!("event {} from {}", event.topic, event.from));
    arrived(app, std::slice::from_ref(&event));
    sync::share_later(app);
    Ok(event)
}

/// Publish one from the tower itself, if the engine is on: about a run that ended, an answer he gave.
pub(in crate::tower) fn tower_says(app: &Arc<App>, topic: &str, text: String, about: Option<(&str, Family)>) {
    let station = config::station(&app.cfg());
    let (from, author) = match about {
        Some((name, family)) => (format!("{station}/{name}"), Some(family)),
        None => (station, None),
    };
    let (app2, topic) = (app.clone(), topic.to_string());
    app.tasks.now("an event from the tower", async move {
        if let Err(why) = publish(&app2, &topic, &text, from, author).await {
            log(format!("event {topic} not published: {why}"));
        }
    });
}
