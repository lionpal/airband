//! The engine (docs/design/agents.md): agents that keep going, across his computers, with nothing of their
//! work modelled.
//!
//! - `memory`: the markdown in `~/.airband/memory`, the same on every computer, searched by `recall`.
//! - `bus`: events, published anywhere and seen everywhere for a few days.
//! - `agents`: the agents defined in memory (`agents/<name>.md`), allowed by him on a card, each held by one
//!   computer at a time, which runs its triggers.
//! - `sync`: all of that passed between his computers on each pair's sealed channel.
//!
//! What runs a trigger (its gate, its words to its agent, the record of the run) is `schedules`. Off until he
//! turns it on (`airband engine on`); off, nothing runs, nothing is passed on, and the tools are not listed.
use super::*;
use airband_core::engine::{AgentListed, AgentState, EngineListed, Event, Found, Lease, Ran, Recalled, RunNow};

pub(super) mod agents;
pub(super) mod phone;
pub(super) mod bus;
pub(super) mod memory;
pub(super) mod reporting;
pub(super) mod sync;
pub(super) mod backup;
pub(super) mod workers;

/// What an agent is told while the engine is off here.
pub(crate) const OFF: &str = "The engine is off on this computer. The user turns it on with: airband engine on";
/// How many events the list shows, and how many things recall finds at most.
const EVENTS_LISTED: usize = 20;
const RECALL_MOST: u32 = 12;

/// What the engine keeps while the tower runs; the rest is in the database. Held only for short sections.
#[derive(Default)]
pub(super) struct Engine {
    kept: Mutex<Kept>,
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
    /// The files in the memory folder not copied, as of the last look, and why.
    pub(in crate::tower) skipped: Vec<airband_core::engine::Skipped>,
    /// A telling of his other computers is on its way.
    telling: bool,
    /// When the engine first looked, this run of the tower.
    started: Option<u64>,
}

impl Engine {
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
    if !app.cfg().engine_on {
        return;
    }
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
    if events.is_empty() || !app.cfg().engine_on {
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
    let id2 = id.clone();
    let named: Option<String> = app.db(move |store| store.conn().query_row("select name from bound where agent = ?1", rusqlite::params![id2], |r| r.get(0)).ok()).await;
    // kept under its name, and the session its file names after " @ " (`agents::bound_key`)
    let named = named.map(|n| n.split(" @ ").next().unwrap_or(&n).to_string());
    Ok(format!("{station}/{}", named.unwrap_or(callsign)))
}

/// Everything: whether it is on, the agents with their triggers and runs, and the newest events.
pub(in crate::tower) async fn list(app: &Arc<App>) -> EngineListed {
    let on = app.cfg().engine_on;
    if on {
        tick(app).await;
    }
    let mut agents = app.engine.with(|k| k.listed.clone());
    let triggers = schedules::list(app).await;
    for a in &mut agents {
        a.triggers = triggers.iter().filter(|t| t.schedule.agent_file.as_deref() == Some(a.path.as_str())).cloned().collect();
    }
    let events = app.db(|store| bus::newest(store, EVENTS_LISTED)).await;
    let skipped = app.engine.with(|k| k.skipped.clone());
    let reach = tokio::task::spawn_blocking(crate::adapters::mcp_servers::reach).await.unwrap_or_default().into_iter().map(|(harness, servers)| airband_core::engine::Reach { harness: harness.to_string(), servers }).collect();
    EngineListed { on, memory: app.engine.dir().to_string_lossy().into_owned(), agents, events, skipped, reach }
}

/// The agents defined in memory that are on: allowed and not paused, wherever they run (one waiting on his Allow
/// does not run yet). Agent teams are not
/// turned off from his phone under them.
pub(in crate::tower) async fn active(app: &Arc<App>) -> Vec<String> {
    tick(app).await;
    app.engine.with(|k| k.listed.iter().filter(|a| matches!(a.state, AgentState::Here | AgentState::Elsewhere)).map(|a| a.name.clone()).collect())
}

/// Run an agent held here now, by name.
pub(in crate::tower) async fn run_now(app: &Arc<App>, ask: RunNow) -> Ran {
    if !app.cfg().engine_on {
        return Ran::Refused { why: OFF.into() };
    }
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
