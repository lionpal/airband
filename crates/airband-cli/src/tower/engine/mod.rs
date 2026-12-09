//! The engine (docs/design/agents.md): agents that keep going, across his computers, with nothing of their
//! work modelled.
//!
//! - `memory`: the markdown in `~/.airband/memory`, the same on every computer, searched by `recall`.
//! - `bus`: events, published anywhere and seen everywhere for a few days.
//! - `agents`: the agents defined in memory (`agents/<name>.md`), allowed by him on a card, each held by one
//!   computer at a time, which runs its triggers.
//! - `sync`: all of that passed between his computers on each pair's sealed channel.
//!
//! What runs a trigger (its gate, its words to its agent, the record of the run) is `schedules`. Always on,
//! wherever the tower runs: an agent runs only once he allows it, and he pauses any on its card.
use super::*;
use airband_core::engine::{AgentListed, EngineListed, Event, Found, Lease, Ran, Recalled, RunNow};

pub(super) mod agents;
mod purpose;
pub(super) mod ownership;
pub(super) mod phone;
pub(super) mod bus;
pub(super) mod memory;
pub(super) mod reporting;
pub(super) mod sync;
pub(super) mod backup;
pub(super) mod workers;

/// What an agent is told while the engine is off here.
/// How many events the list shows, and how many things recall finds at most.
const EVENTS_LISTED: usize = 20;
const RECALL_MOST: u32 = 12;

/// What the engine keeps while the tower runs; the rest is in the database. Held only for short sections.
#[derive(Default)]
pub(super) struct Engine {
    kept: Mutex<Kept>,
    /// Two leads editing workers on this tower see each other's approved changes.
    worker_edits: tokio::sync::Mutex<()>,
    /// Serialize saving a session’s approved role and publishing it to callers.
    ownership: tokio::sync::Mutex<HashMap<String, (String, String)>>,
    /// The memory folder, worked out once: every part of the tower, on whatever thread, uses the same one.
    dir: std::sync::OnceLock<std::path::PathBuf>,
}

#[derive(Default)]
pub(super) struct Kept {
    /// When each of his other computers was last heard from (seconds since 1970), by its name.
    heard: HashMap<String, u64>,
    /// The newest lease each agent is known to be held by elsewhere.
    leases: HashMap<String, Lease>,
    /// The leases this computer holds, or gave back.
    mine: HashMap<String, Lease>,
    /// Each file put to him on a card, by path: the digest asked about, and when to ask again if unanswered.
    asking: HashMap<String, (String, Option<u64>)>,
    /// The card open now for each file, by path: the digest it asks about, and its line in his chat.
    cards: HashMap<String, (String, String)>,
    /// The agents as last read.
    listed: Vec<AgentListed>,
    /// Last attempt to summarize each charter, so overlapping ticks share the work.
    purpose_attempts: HashMap<String, (String, u64)>,
    /// The files in the memory folder not copied, as of the last look, and why.
    pub(in crate::tower) skipped: Vec<airband_core::engine::Skipped>,
    /// A telling of his other computers is on its way.
    telling: bool,
    /// When the engine first looked, this run of the tower.
    started: Option<u64>,
}

impl Engine {
    /// A named session here may exchange messages with its family on another
    /// computer only while our own engine places that agent on that computer.
    pub(in crate::tower) fn held_elsewhere(&self, name: &str, station: &str, parent: Option<&str>) -> bool {
        self.with(|k| k.listed.iter().any(|a| a.name == name && a.state == airband_core::engine::AgentState::Elsewhere && a.holder.as_deref() == Some(station) && a.computers.iter().any(|s| s == station) && parent.is_none_or(|p| a.reports_to.as_deref() == Some(p))))
    }

    /// The memory folder on this computer.
    pub(super) fn dir(&self) -> std::path::PathBuf {
        self.dir.get_or_init(memory::dir).clone()
    }
    /// Put the memory folder somewhere else, before it is first used: a test's own.
    #[cfg(test)]
    pub(super) fn set_dir(&self, dir: std::path::PathBuf) {
        drop(self.dir.set(dir));
    }
    pub(super) fn with<R>(&self, f: impl FnOnce(&mut Kept) -> R) -> R {
        f(&mut crate::lock::held(&self.kept))
    }
}

/// One look, before the triggers are run: what changed in the memory folder kept, and the agents read again.
pub(in crate::tower) async fn tick(app: &Arc<App>) {
    let me = config::station(&app.cfg());
    let dir = app.engine.dir();
    let (changed, skipped) = app.db(move |store| memory::scan(store, &dir, &me)).await;
    let told = app.engine.with(|k| {
        let new: Vec<String> = skipped.iter().filter(|s| !k.skipped.contains(s)).map(|s| format!("{}: {}", s.path, s.why)).collect();
        k.skipped = skipped;
        new
    });
    for line in told {
        log(format!("memory: not copied to his other computers: {line}"));
    }
    if !changed.is_empty() {
        log(format!("memory: {} changed here", changed.len()));
        sync::share_later(app);
    }
    agents::settle(app).await;
}

/// Events that arrived, here or from another computer: each handed to the triggers run here that wait on its
/// topic. A run's own events never wake the agent that ran.
pub(in crate::tower) fn arrived(app: &Arc<App>, events: &[Event]) {
    if events.is_empty() {
        return;
    }
    schedules::events_arrived(app, events);
}

/// Who an agent here is, as an event says: `<computer>/<its name>`, by the name of the agent in memory it is
/// the session of, if it is one.
pub(in crate::tower) async fn from_of(app: &Arc<App>, from: Option<&airband_core::peer::local::Sender>) -> Result<String, String> {
    let station = config::station(&app.cfg());
    let Some(from) = from else { return Ok(station) };
    let (id, callsign) = {
        let inner = app.read();
        peers::sender(&inner, from).map(|(id, callsign, _)| (id, callsign)).ok_or("airband does not know this session as one of its agents")?
    };
    if let Some(name) = app.read().defined_as.get(&id) {
        return Ok(format!("{station}/{name}"));
    }
    // the agent defined in memory that runs in this session now, by its file's name as it is now: a file renamed
    // since this session was first bound to it is known by its new name
    let listed: Vec<(String, Option<String>)> = app.engine.with(|k| k.listed.iter().map(|a| (a.name.clone(), a.agent.clone())).collect());
    if let Some((name, _)) = listed.iter().find(|(_, agent)| agent.as_deref() == Some(id.as_str())) {
        return Ok(format!("{station}/{name}"));
    }
    // else as it was bound, under its name and the session its file names after " @ " (`agents::bound_key`): of
    // the names it was ever bound under, one still listed
    let id2 = id.clone();
    let names: Vec<String> = app
        .db(move |store| {
            let db = store.conn();
            db.prepare("select name from bound where agent = ?1").ok().map(|mut q| q.query_map(rusqlite::params![id2], |r| r.get::<_, String>(0)).map(|rows| rows.flatten().collect()).unwrap_or_default()).unwrap_or_default()
        })
        .await;
    let names: Vec<String> = names.iter().map(|n| n.split(" @ ").next().unwrap_or(n).to_string()).collect();
    let named = names.iter().find(|n| listed.iter().any(|(name, _)| name == *n)).or(names.first()).cloned();
    Ok(format!("{station}/{}", named.unwrap_or(callsign)))
}

/// Everything: the agents with their triggers and runs, and the newest events.
pub(in crate::tower) async fn list(app: &Arc<App>) -> EngineListed {
    tick(app).await;
    let mut agents = app.engine.with(|k| k.listed.clone());
    let triggers = schedules::list(app).await;
    for a in &mut agents {
        a.triggers = triggers.iter().filter(|t| t.schedule.agent_file.as_deref() == Some(a.path.as_str())).cloned().collect();
    }
    let events = app.db(|store| bus::newest(store, EVENTS_LISTED)).await;
    let skipped = app.engine.with(|k| k.skipped.clone());
    let reach = tokio::task::spawn_blocking(crate::adapters::mcp_servers::reach).await.unwrap_or_default().into_iter().map(|(harness, servers)| airband_core::engine::Reach { harness: harness.to_string(), servers }).collect();
    // always on now: `on` stays for an older client, which reads it
    EngineListed { on: true, memory: app.engine.dir().to_string_lossy().into_owned(), agents, events, skipped, reach }
}


/// Run an agent held here now, by name.
pub(in crate::tower) async fn run_now(app: &Arc<App>, ask: RunNow) -> Ran {
    tick(app).await;
    let listed = app.engine.with(|k| k.listed.iter().find(|a| a.name == ask.name.trim()).cloned());
    let Some(agent) = listed else { return Ran::Refused { why: format!("no agent in memory is called {}", ask.name.trim()) } };
    if agent.state != airband_core::engine::AgentState::Here {
        let why = match (&agent.state, &agent.holder) {
            (airband_core::engine::AgentState::Elsewhere, Some(holder)) => format!("{} runs on {holder}; ask an agent there", agent.name),
            _ => format!("{} cannot run here: {}", agent.name, agent.why.clone().unwrap_or_else(|| format!("{:?}", agent.state).to_lowercase())),
        };
        return Ran::Refused { why };
    }
    if let Some(from) = &ask.from {
        let inner = app.read();
        let Some((id, _, _)) = peers::sender(&inner, from) else {
            return Ran::Refused { why: "airband does not know this session as one of its agents".into() };
        };
        if !inner.may_message_definition(&id, Some(&agent.name), agent.reports_to.as_deref()) {
            return Ran::Refused { why: "Only a worker and its direct parent can exchange requests.".into() };
        }
    }
    match schedules::run_agent(app, &agent.path, ask.prompt.unwrap_or_default()).await {
        Ok(run) => Ran::Started { run },
        Err(why) => Ran::Refused { why },
    }
}

/// Search memory and the newest events.
pub(in crate::tower) async fn recall(app: &Arc<App>, query: &str, most: Option<u32>) -> Recalled {
    let most = most.unwrap_or(RECALL_MOST).clamp(1, 50) as usize;
    let query = query.to_string();
    let found = app
        .db(move |store| {
            let mut found = memory::search(store, &query, most);
            let events = bus::search(store, &query, most.div_ceil(3));
            found.extend(events.into_iter().map(|e| Found { path: format!("event:{}", e.topic), text: format!("{}: {}", e.from, e.text), at: e.at }));
            found
        })
        .await;
    Recalled { found, memory: app.engine.dir().to_string_lossy().into_owned() }
}

#[cfg(test)]
mod tests;
