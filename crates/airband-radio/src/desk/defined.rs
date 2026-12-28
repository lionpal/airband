//! His Agents page: the agents defined in memory, the same on every computer, as one tree. Each is asked of every
//! computer he can reach that has agent teams (0.9.38 on); what they say is joined by name, so a lead on one and
//! a worker on another still nest. An agent's parent is the one it reports to.
use super::*;
use airband_core::engine::{AgentListed, AgentState as Engine};

/// Where an agent defined in memory stands.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum DefinedState {
    /// Its file does not read.
    Broken,
    /// This version waits on his Allow.
    Asking,
    /// He refused this version.
    Refused,
    Paused,
    /// Allowed: a computer holds it and its triggers run there.
    Running,
}

/// One agent defined in memory, as a row of the tree.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct DefinedAgent {
    pub name: String,
    /// How deep in the tree: 0 for one that reports to nobody.
    pub depth: u32,
    /// The one it reports to, by name.
    pub reports_to: Option<String>,
    /// How many report to it straight.
    pub workers: u32,
    pub manages: bool,
    pub state: DefinedState,
    /// Why, when its file does not read or it is refused.
    pub why: Option<String>,
    /// What it is for, short.
    pub purpose: Option<String>,
    /// The computer that holds it, by its name, when known.
    pub computer: Option<String>,
    /// Its chat: the agent on the radio its runs go to, when it has one.
    pub agent: Option<String>,
    /// The open line in his chat asking him to allow it: Allow and Deny answer that.
    pub card: Option<String>,
    /// Its coding tool and model, when its file names them.
    pub harness: Option<String>,
    pub model: Option<String>,
    /// The computers it may run on, its home first.
    pub computers: Vec<String>,
    /// Its picture's version, when it has one ([`Desk::defined_avatar`]); else its initials are shown.
    pub avatar: Option<String>,
    /// What it may decide alone, what it asks him first, and what it never does: a few words each.
    pub may: Vec<String>,
    pub asks: Vec<String>,
    pub never: Vec<DefinedNever>,
    /// When it runs.
    pub when: Vec<DefinedWhen>,
    /// Its last run, and when the next is due (milliseconds since 1970).
    pub last_run: Option<DefinedRun>,
    pub next_run: Option<u64>,
    /// Its card, as every host shows it ([`DeskAgentCard`]).
    pub agent_card: DeskAgentCard,
}

/// One thing an agent never does. `kept`: airband stops it; otherwise it is the agent's word.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct DefinedNever {
    pub says: String,
    pub kept: bool,
}

/// When an agent runs, for the app to say in words.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum DefinedWhen {
    Every { minutes: u32 },
    /// On a schedule written as a cron line.
    Cron { cron: String },
    /// Once, at this moment (milliseconds since 1970).
    Once { at: u64 },
    /// When he or an agent asks it.
    Asked,
    /// When something happens: an event's topic.
    On { topic: String },
}

/// An agent's last run.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct DefinedRun {
    /// When it started, in milliseconds since 1970.
    pub at: u64,
    pub state: DefinedRunState,
    /// What its agent said when it ended, short.
    pub said: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum DefinedRunState {
    Waiting,
    Running,
    Done,
    /// Nothing to do: nobody was woken.
    Quiet,
    Skipped,
    Failed,
}

/// When it runs, from its triggers; its last run across them, and the next one due.
fn runs(triggers: &[airband_core::schedule::Listed]) -> (Vec<DefinedWhen>, Option<DefinedRun>, Option<u64>) {
    use airband_core::schedule::{RunState, When};
    let when = triggers.iter().map(|t| match &t.schedule.when {
        When::Every { minutes } => DefinedWhen::Every { minutes: *minutes },
        When::Cron { cron } => DefinedWhen::Cron { cron: cron.clone() },
        When::Once { at } => DefinedWhen::Once { at: at * 1000 },
        When::On { topic } if topic == airband_core::engine::ASKED => DefinedWhen::Asked,
        When::On { topic } => DefinedWhen::On { topic: topic.clone() },
    }).collect();
    let last = triggers.iter().flat_map(|t| t.runs.iter()).max_by_key(|r| r.at).map(|r| DefinedRun {
        at: r.at * 1000,
        state: match r.state {
            RunState::Waiting => DefinedRunState::Waiting,
            RunState::Running => DefinedRunState::Running,
            RunState::Done => DefinedRunState::Done,
            RunState::Quiet => DefinedRunState::Quiet,
            RunState::Skipped => DefinedRunState::Skipped,
            RunState::Failed => DefinedRunState::Failed,
        },
        said: r.said.clone().filter(|s| !s.trim().is_empty()),
    });
    let next = triggers.iter().filter_map(|t| t.next).min().map(|n| n * 1000);
    (when, last, next)
}

/// The Agents page.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct DefinedAgents {
    /// Agent teams run on at least one computer he reached.
    pub on: bool,
    /// Some computer he reached knows about agents defined in memory: one that does not is older than 0.9.38.
    pub known: bool,
    /// The tree, parents first, each worker under its lead.
    pub agents: Vec<DefinedAgent>,
}

/// An agent's picture.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct DefinedAvatar {
    pub version: String,
    pub jpeg: Vec<u8>,
}

/// One agent's file and notes.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct DefinedFile {
    pub name: String,
    pub path: String,
    pub file: String,
    pub notes: Vec<DefinedNote>,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct DefinedNote {
    pub path: String,
    /// When it was last written, in seconds since 1970.
    pub at: u64,
    pub size: u64,
}

/// What each computer said, joined: by name, the one that holds it (or asks about it) counting first.
pub(crate) fn joined(said: Vec<(String, AgentListed)>) -> Vec<DefinedAgent> {
    let mut by: Vec<DefinedAgent> = Vec::new();
    // the computer that holds it, or that put the card to him, says the most about it
    let rank = |a: &AgentListed| match (a.card.is_some(), a.state) {
        (true, _) => 3,
        (_, Engine::Here) => 2,
        (_, Engine::Elsewhere) => 0,
        _ => 1,
    };
    let mut said = said;
    said.sort_by_key(|(_, a)| std::cmp::Reverse(rank(a)));
    for (computer, a) in said {
        if let Some(had) = by.iter_mut().find(|d| d.name == a.name) {
            // a card on any computer is his to answer, wherever else it is known
            if had.card.is_none() {
                had.card = a.card;
            }
            continue;
        }
        let state = match a.state {
            Engine::Broken => DefinedState::Broken,
            Engine::Asking => DefinedState::Asking,
            Engine::Refused => DefinedState::Refused,
            Engine::Paused => DefinedState::Paused,
            Engine::Here | Engine::Elsewhere => DefinedState::Running,
        };
        let holder = match a.state {
            Engine::Here => Some(computer),
            _ => a.holder.filter(|h| !h.trim().is_empty()),
        };
        let agent = if a.state == Engine::Here { a.agent } else { None };
        let (when, last_run, next_run) = runs(&a.triggers);
        by.push(DefinedAgent {
            name: a.name,
            depth: 0,
            reports_to: a.reports_to.filter(|r| !r.trim().is_empty()),
            workers: 0,
            manages: a.manages,
            state,
            why: a.why,
            // Older towers sent a paragraph addressed to the agent.
            purpose: a.purpose.as_deref().and_then(|p| {
                if p.trim_start().starts_with("You ") { airband_core::engine::stated_goal(p) } else { airband_core::engine::purpose_sentence(p) }
            }),
            computer: holder,
            agent,
            card: a.card,
            harness: a.harness,
            model: a.model,
            computers: a.computers,
            avatar: a.avatar,
            may: a.may,
            asks: a.asks,
            never: a.never.into_iter().map(|n| DefinedNever { says: n.says, kept: n.kept }).collect(),
            when,
            last_run,
            next_run,
            agent_card: DeskAgentCard::default(),
        });
    }
    tree(by)
}

/// Parents first, each one's workers under it in name order; one that reports to an agent not listed, or to
/// one of its own workers, is at the top.
fn tree(mut all: Vec<DefinedAgent>) -> Vec<DefinedAgent> {
    all.sort_by_key(|a| a.name.to_lowercase());
    let names: std::collections::HashSet<String> = all.iter().map(|a| a.name.clone()).collect();
    for a in all.iter_mut() {
        if a.reports_to.as_ref().is_some_and(|r| !names.contains(r) || *r == a.name) {
            a.reports_to = None;
        }
    }
    let mut out: Vec<DefinedAgent> = Vec::new();
    let mut placed: std::collections::HashSet<String> = std::collections::HashSet::new();
    fn place(name: &str, depth: u32, all: &[DefinedAgent], out: &mut Vec<DefinedAgent>, placed: &mut std::collections::HashSet<String>) {
        if !placed.insert(name.to_string()) {
            return;
        }
        let Some(a) = all.iter().find(|a| a.name == name) else { return };
        let under: Vec<String> = all.iter().filter(|w| w.reports_to.as_deref() == Some(name)).map(|w| w.name.clone()).collect();
        out.push(DefinedAgent { depth, workers: under.len() as u32, ..a.clone() });
        for w in under {
            place(&w, depth + 1, all, out, placed);
        }
    }
    for a in all.iter().filter(|a| a.reports_to.is_none()) {
        place(&a.name, 0, &all, &mut out, &mut placed);
    }
    // a ring of agents reporting to each other, with none at its top: each is put at the top
    for a in &all {
        if !placed.contains(&a.name) {
            let name = a.name.clone();
            let ring = all.iter().map(|x| if x.name == name { DefinedAgent { reports_to: None, ..x.clone() } } else { x.clone() }).collect::<Vec<_>>();
            place(&name, 0, &ring, &mut out, &mut placed);
        }
    }
    let cards: Vec<DeskAgentCard> = out.iter().map(|a| super::agent_card::of_defined(a, &out)).collect();
    out.iter_mut().zip(cards).for_each(|(a, c)| a.agent_card = c);
    out
}

/// What the chat that helps him set up an agent is called.
const BUILDER: &str = "Agent Builder";
/// How long to wait for a newly started Agent Builder to appear on the roster (just past the tower's
/// 120-second ACP startup timeout so a slow Antigravity cold start can finish before we clear the spinner).
const BUILDER_WAIT: std::time::Duration = std::time::Duration::from_secs(130);

impl Desk {
    /// Ask a computer for Agent Builder, wait for its chat, and name it if its computer hasn't already.
    fn builder_chat(&self, radio: std::sync::Arc<crate::Radio>, station: StationId, ask: airband_core::engine::NewAgent, source: Option<&str>) -> Result<Option<String>, RadioError> {
        self.builder_chat_within(radio, station, ask, source, BUILDER_WAIT)
    }

    pub(super) fn builder_chat_within(&self, radio: std::sync::Arc<crate::Radio>, station: StationId, ask: airband_core::engine::NewAgent, source: Option<&str>, wait: std::time::Duration) -> Result<Option<String>, RadioError> {
        let asked = radio.new_agent_chat(ask);
        let agent = match asked {
            Ok(Some(id)) => {
                if let Some(src) = source {
                    let mut state = self.shared.state.lock().unwrap();
                    if let Some(entry) = state.builders_from.get_mut(src) {
                        entry.agent = Some(id.clone());
                    }
                    drop(state);
                    self.shared.host.changed();
                }
                id
            }
            Ok(None) => {
                if let Some(src) = source {
                    self.shared.state.lock().unwrap().builders_from.remove(src);
                    self.shared.host.changed();
                }
                return Ok(None);
            }
            Err(e) => {
                if let Some(src) = source {
                    self.shared.state.lock().unwrap().builders_from.remove(src);
                    self.shared.host.changed();
                }
                return Err(e);
            }
        };
        // A launch reply can beat the feed. Opening an absent session would clear the chat selection.
        let roster = &self.shared.state;
        let state = roster.wait_for(&self.shared.moved, wait, |s| {
            s.computer(&station).is_some_and(|c| c.online && !c.agents.iter().any(|a| a.id == agent))
        });
        let Some(computer) = state.computer(&station).filter(|c| c.agents.iter().any(|a| a.id == agent)) else {
            drop(state);
            if let Some(src) = source {
                self.shared.state.lock().unwrap().builders_from.remove(src);
                self.shared.host.changed();
            }
            self.shared.host.note(format!("{BUILDER} did not start in time. Try again."), NoteLevel::Warning);
            return Ok(None);
        };
        let entry = computer.agents.iter().find(|a| a.id == agent);
        let already_named = entry.is_some_and(|a| a.callsign.to_ascii_lowercase().contains("agent builder"));
        let tower_tracked = entry.is_some_and(|a| a.builder_for.is_some());
        let name = (1..).map(|n| if n == 1 { BUILDER.into() } else { format!("{BUILDER} {n}") })
            .find(|name| computer.agents.iter().all(|a| !a.callsign.eq_ignore_ascii_case(name))).unwrap();
        drop(state);
        if tower_tracked
            && let Some(src) = source
        {
            self.shared.state.lock().unwrap().builders_from.remove(src);
            self.shared.host.changed();
        }
        if !already_named && self.rename_agent(agent.clone(), name).is_err() {
            self.shared.host.note(format!("{BUILDER} started. Its chat still has the name its coding tool gave it."), NoteLevel::Warning);
        }
        Ok(Some(agent))
    }
}

#[uniffi::export]
impl Desk {
    /// The agents defined in memory, from every computer he can reach, as one tree. Blocks: call it off the main
    /// thread. A computer that does not know them (older than 0.9.38) or cannot be reached adds nothing.
    pub fn defined_agents(&self) -> DefinedAgents {
        defined_from(&self.shared)
    }

    /// The agents defined in memory already cached locally from the last background sync (or demo agents in demo
    /// mode). Returns immediately with zero network requests so Edit agent and the Agents page open without
    /// waiting on every computer.
    pub fn cached_defined_agents(&self) -> Option<DefinedAgents> {
        let state = self.shared.state.lock().unwrap();
        if state.demo.on() {
            return Some(demo_agents());
        }
        (!state.defined.is_empty()).then(|| DefinedAgents { on: true, known: true, agents: state.defined.clone() })
    }

    /// New agent on his Agents page: a new session of the coding tool shown (his usual, unless he changed it, with
    /// the settings he changed), in the folder he picked (or the memory folder when he picked none), called Agent
    /// Builder, that helps him set up an agent. Its session, to open, once the computer has it on its roster; nothing
    /// from a computer that does not say which it is. Blocks.
    pub fn start_named_agent_chat(&self, computer: Option<String>, tool: String, folder: Option<String>, settings: HashMap<String, String>) -> Result<Option<String>, RadioError> {
        let (radio, station) = self.station_of(computer.map(StationId::new).as_ref())?;
        let settings = settings.into_iter().map(|(id, value)| (id, Some(value).filter(|v| !v.is_empty()))).collect();
        let folder = folder.map(|f| f.trim().to_string()).filter(|f| !f.is_empty());
        let ask = airband_core::engine::NewAgent { tool: Some(tool).filter(|t| !t.is_empty()), folder, settings, ..Default::default() };
        self.builder_chat(radio, station, ask, None)
    }

    /// Start Agent Builder from one agent's chat, on that agent's computer, matching that agent's tool, folder and
    /// settings: it is given the conversation and suggests agents that would keep doing what the user does there.
    /// Idempotent: if an open or starting Agent Builder already exists for this chat, returns it (or waits on it)
    /// without starting a second one. Blocks.
    pub fn create_agent_from(&self, agent: String) -> Result<Option<String>, RadioError> {
        let station = {
            let mut state = self.shared.state.lock().unwrap();
            // Already open on any computer's roster? Jump straight to it.
            if let Some(existing) = state.computers.iter().flat_map(|c| c.agents.iter())
                .find(|a| !a.archived && (a.builder_for.as_deref() == Some(agent.as_str()) || state.builders_from.get(&agent).and_then(|b| b.agent.as_deref()) == Some(a.id.as_str())))
                .map(|a| a.id.clone())
            {
                return Ok(Some(existing));
            }
            // Already starting from this chat? Don't launch a duplicate.
            if state.builders_from.contains_key(&agent) {
                return Ok(None);
            }
            let station = state.computers.iter().find(|c| c.agents.iter().any(|a| a.id == agent)).map(|c| c.id());
            if station.is_some() {
                state.builders_from.insert(agent.clone(), StartingBuilder { agent: None });
            }
            station
        };
        let Some(station) = station else { return Err(RadioError::gone("agent")) };
        self.shared.host.changed();
        let (radio, station) = match self.station_of(Some(&station)) {
            Ok(pair) => pair,
            Err(e) => {
                self.shared.state.lock().unwrap().builders_from.remove(&agent);
                self.shared.host.changed();
                return Err(e);
            }
        };
        self.builder_chat(radio, station, airband_core::engine::NewAgent { from: Some(agent.clone()), ..Default::default() }, Some(&agent))
    }

    /// One agent's file, whole, and its notes, from the first computer that has it. Blocks.
    pub fn defined_file(&self, name: String) -> Result<DefinedFile, RadioError> {
        let mut last = RadioError::gone("agent");
        for radio in self.online_radios() {
            match radio.engine_agent_file(name.clone()) {
                Ok(f) => return Ok(DefinedFile { name: f.name, path: f.path, file: f.file, notes: f.notes.into_iter().map(|n| DefinedNote { path: n.path, at: n.at, size: n.size }).collect() }),
                Err(e) => last = e,
            }
        }
        Err(last)
    }

    /// An agent's picture, as JPEG or PNG, with its version: what [`DefinedAgent::avatar`] names, to keep it by. Asked of
    /// each computer he reaches until one has it. Blocks.
    pub fn defined_avatar(&self, name: String, version: String) -> Result<DefinedAvatar, RadioError> {
        let mut last = RadioError::gone("picture");
        for radio in self.online_radios() {
            match radio.engine_avatar(name.clone()) {
                Ok(a) if a.version != version || airband_core::engine::avatar_version(&a.jpeg) != version => continue,
                Ok(a) => match airband_core::encode::unbase64(&a.jpeg) {
                    Some(jpeg) => return Ok(DefinedAvatar { version: a.version, jpeg }),
                    None => last = RadioError::gone("picture"),
                },
                Err(e) => last = e,
            }
        }
        Err(last)
    }

    /// Give an agent a picture: a square JPEG or PNG of up to 256 pixels, 256 KB at most, made on the phone. Nothing takes
    /// its picture away. Kept in memory, so every computer has it. Blocks.
    pub fn set_defined_avatar(&self, name: String, jpeg: Option<Vec<u8>>) -> Result<Option<String>, RadioError> {
        if jpeg.as_ref().is_some_and(|j| j.len() > 256 * 1024) {
            return Err(RadioError::Told { reason: "That picture is too big.".into() });
        }
        let jpeg = jpeg.map(|j| airband_core::encode::base64(&j));
        let mut last = RadioError::gone("agent");
        for radio in self.online_radios() {
            match radio.set_engine_avatar(name.clone(), jpeg.clone()) {
                Ok(()) => {
                    let version = jpeg.as_deref().map(airband_core::engine::avatar_version);
                    let mut state = self.shared.state.lock().unwrap();
                    if let Some(v) = &version {
                        state.avatars.insert(name.to_lowercase(), v.clone());
                    } else {
                        state.avatars.remove(&name.to_lowercase());
                    }
                    drop(state);
                    self.shared.host.changed();
                    return Ok(version);
                }
                Err(e) => last = e,
            }
        }
        Err(last)
    }

    /// Pause an agent defined in memory, or let it run again. Told to one computer that takes it; his others take
    /// the change as they take any change to memory. Blocks.
    pub fn pause_defined(&self, name: String, paused: bool) -> Result<(), RadioError> {
        let mut last = RadioError::gone("agent");
        for radio in self.online_radios() {
            match radio.pause_engine_agent(name.clone(), paused) {
                Ok(()) => return Ok(()),
                Err(e) => last = e,
            }
        }
        Err(last)
    }
}

impl Desk {
    fn online_radios(&self) -> Vec<Arc<Radio>> {
        self.shared.state.lock().unwrap().computers.iter().filter(|c| c.online).map(|c| c.radio.clone()).collect()
    }
}

/// The agents defined in memory, from every computer he can reach, as one tree ([`Desk::defined_agents`]). Each
/// one's session and picture are kept for the chat, and its name as asked about. Blocks.
pub(super) fn defined_from(shared: &Arc<Shared>) -> DefinedAgents {
    if shared.state.lock().unwrap().demo.on() {
        return demo_agents();
    }
    let radios: Vec<(String, Arc<Radio>)> = {
        let state = shared.state.lock().unwrap();
        state.computers.iter().filter(|c| c.online).map(|c| (state.computer_name(&c.id()), c.radio.clone())).collect()
    };
    let answers: Vec<(String, Result<airband_core::engine::EngineListed, RadioError>)> = std::thread::scope(|s| {
        let asked: Vec<_> = radios.iter().map(|(name, radio)| (name.clone(), s.spawn(|| radio.engine_agents()))).collect();
        asked.into_iter().map(|(name, h)| (name, h.join().unwrap_or_else(|_| Err(RadioError::gone("computer"))))).collect()
    });
    let mut on = false;
    let mut known = false;
    let mut said = Vec::new();
    for (computer, got) in answers {
        let Ok(listed) = got else { continue };
        known = true;
        on |= listed.on;
        said.extend(listed.agents.into_iter().map(|a| (computer.clone(), a)));
    }
    let agents = joined(said);
    if known {
        // each lead's session, for the agents list: kept while a computer that holds it is out of reach
        let mut state = shared.state.lock().unwrap();
        state.defined = agents.clone();
        for a in &agents {
            state.avatars_asked.0.insert(a.name.to_lowercase());
            if let Some(id) = &a.agent {
                state.leads.insert(a.name.to_lowercase(), id.clone());
            }
            match &a.avatar {
                Some(v) => state.avatars.insert(a.name.to_lowercase(), v.clone()),
                None => state.avatars.remove(&a.name.to_lowercase()),
            };
        }
    }
    shared.host.changed();
    DefinedAgents { on, known, agents }
}

/// Members of his chats that say they are agents defined in memory whose pictures have not been asked about:
/// the agents defined in memory are fetched once, in the background, so their pictures show wherever they are,
/// as the Agents page would have them. A name asked about is not asked about again, with a picture or none.
pub(super) fn avatars_due(shared: &Arc<Shared>) {
    let names: Vec<String> = {
        let mut state = shared.state.lock().unwrap();
        if state.avatars_asked.1 || state.demo.on() {
            return;
        }
        let names: std::collections::BTreeSet<String> = state.computers.iter().filter(|c| c.online).flat_map(|c| c.agents.iter().filter_map(|a| a.defined_as.as_ref().map(|d| d.to_lowercase()))).filter(|d| !state.avatars_asked.0.contains(d)).collect();
        if names.is_empty() {
            return;
        }
        state.avatars_asked.1 = true;
        names.into_iter().collect()
    };
    let shared = shared.clone();
    std::thread::spawn(move || {
        defined_from(&shared);
        let mut state = shared.state.lock().unwrap();
        state.avatars_asked.0.extend(names);
        state.avatars_asked.1 = false;
    });
}

/// The demo's agents defined in memory: a lead watching shops and two workers under it, one paused.
fn demo_agents() -> DefinedAgents {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
    let agent = |name: &str, reports_to: Option<&str>, purpose: &str, state: DefinedState, every: u32| DefinedAgent {
        name: name.into(),
        depth: 0,
        reports_to: reports_to.map(Into::into),
        workers: 0,
        manages: reports_to.is_none(),
        state,
        why: None,
        purpose: Some(purpose.into()),
        computer: Some("demo mini".into()),
        agent: None,
        card: None,
        harness: airband_core::catalog::built().tools.first().map(|t| t.id.clone()),
        model: None,
        computers: vec!["demo mini".into()],
        avatar: None,
        may: vec!["Reorder its checks".into(), "Start a worker for a new shop".into()],
        asks: vec!["Before contacting a store".into()],
        never: vec![DefinedNever { says: "Push to main".into(), kept: true }, DefinedNever { says: "Spend money".into(), kept: false }],
        when: vec![DefinedWhen::Every { minutes: every }, DefinedWhen::Asked],
        last_run: Some(DefinedRun { at: now - 20 * 60_000, state: DefinedRunState::Done, said: Some("All 12 shops are up; one is slow.".into()) }),
        next_run: Some(now + 100 * 60_000),
        agent_card: DeskAgentCard::default(),
    };
    let agents = tree(vec![
        agent("watchdog", None, "Keeps your shops up and tells you when one is down.", DefinedState::Running, 120),
        agent("shop research", Some("watchdog"), "Finds why a slow shop is slow.", DefinedState::Running, 360),
        agent("shop outreach", Some("watchdog"), "Drafts notes to store owners.", DefinedState::Paused, 1440),
    ]);
    let cards: Vec<DeskAgentCard> = agents.iter().map(|a| super::agent_card::of_defined(a, &agents)).collect();
    let agents = agents.into_iter().zip(cards).map(|(a, agent_card)| DefinedAgent { agent_card, ..a }).collect();
    DefinedAgents { on: true, known: true, agents }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn listed(name: &str, state: Engine, reports_to: Option<&str>) -> AgentListed {
        AgentListed { name: name.into(), path: format!("agents/{name}.md"), state, why: None, holder: None, agent: None, reports_to: reports_to.map(Into::into), manages: false, purpose: None, card: None, triggers: Vec::new(), harness: None, model: None, computers: Vec::new(), avatar: None, may: Vec::new(), asks: Vec::new(), never: Vec::new() }
    }

    /// watchdog on the mini, its three workers on the MacBook: one tree, each worker under it, the computer that
    /// holds each named.
    #[test]
    fn workers_nest_under_their_lead_across_computers() {
        let said = vec![
            ("mini".to_string(), listed("watchdog", Engine::Here, None)),
            ("mini".to_string(), listed("swd research", Engine::Elsewhere, Some("watchdog"))),
            ("mbp".to_string(), listed("swd research", Engine::Here, Some("watchdog"))),
            ("mbp".to_string(), listed("watchdog", Engine::Elsewhere, None)),
            ("mbp".to_string(), listed("swd outreach", Engine::Here, Some("watchdog"))),
            ("mbp".to_string(), listed("removals", Engine::Paused, Some("swd outreach"))),
            ("mbp".to_string(), listed("other", Engine::Here, None)),
        ];
        let tree: Vec<(String, u32, Option<String>)> = joined(said).into_iter().map(|a| (a.name, a.depth, a.computer)).collect();
        assert_eq!(tree, vec![
            ("other".into(), 0, Some("mbp".into())),
            ("watchdog".into(), 0, Some("mini".into())),
            ("swd outreach".into(), 1, Some("mbp".into())),
            ("removals".into(), 2, None),
            ("swd research".into(), 1, Some("mbp".into())),
        ]);
    }

    /// One reporting to an agent that is not there, or two reporting to each other, still show, at the top.
    #[test]
    fn an_agent_whose_lead_is_missing_or_in_a_ring_is_still_shown() {
        let said = vec![
            ("mbp".to_string(), listed("a", Engine::Here, Some("b"))),
            ("mbp".to_string(), listed("b", Engine::Here, Some("a"))),
            ("mbp".to_string(), listed("c", Engine::Here, Some("gone"))),
        ];
        let names: Vec<String> = joined(said).into_iter().map(|a| a.name).collect();
        assert_eq!(names.len(), 3);
        assert!(names.contains(&"c".to_string()));
    }

    /// Its triggers in the card's terms: every two hours and when asked; its newest run of any, and the soonest due.
    #[test]
    fn when_it_runs_and_its_last_and_next_run() {
        let trigger = |when: serde_json::Value, next: Option<u64>, runs: serde_json::Value| -> airband_core::schedule::Listed {
            serde_json::from_value(serde_json::json!({
                "id": "s", "name": "n", "when": when, "prompt": "", "agent": null, "callsign": "", "harness": "h", "cwd": "/",
                "fresh": false, "within_minutes": 30, "state": "on", "made_by": "", "made_at": 0, "next": next, "runs": runs,
            })).unwrap()
        };
        let run = |at: u64, state: &str| serde_json::json!({ "id": "r", "schedule": "s", "at": at, "state": state, "said": "All quiet." });
        let triggers = vec![
            trigger(serde_json::json!({ "kind": "every", "minutes": 120 }), Some(500), serde_json::json!([run(100, "done")])),
            trigger(serde_json::json!({ "kind": "on", "topic": airband_core::engine::ASKED }), Some(300), serde_json::json!([run(200, "failed")])),
        ];
        let (when, last, next) = runs(&triggers);
        assert_eq!(when, vec![DefinedWhen::Every { minutes: 120 }, DefinedWhen::Asked]);
        let last = last.unwrap();
        assert_eq!((last.at, last.state, last.said.as_deref()), (200_000, DefinedRunState::Failed, Some("All quiet.")));
        assert_eq!(next, Some(300_000));
    }

    /// The card is on the computer that put it to him: it is kept, whichever computer said the most.
    #[test]
    fn the_card_to_allow_one_is_kept_from_the_computer_that_asks() {
        let asking = AgentListed { card: Some("line-7".into()), ..listed("new one", Engine::Asking, None) };
        let said = vec![("mbp".to_string(), listed("new one", Engine::Asking, None)), ("mini".to_string(), asking)];
        let one = joined(said);
        assert_eq!((one.len(), one[0].card.as_deref(), &one[0].state), (1, Some("line-7"), &DefinedState::Asking));
    }

    struct SilentDeskHost;
    impl DeskHost for SilentDeskHost {
        fn vault(&self) -> Arc<dyn crate::Vault> { Arc::new(crate::vault::Memory::default()) }
        fn play(&self, _: u32, _: Vec<u8>, _: bool) -> Option<String> { None }
        fn record_start(&self, _: u32) -> bool { false }
        fn record_read(&self) -> Vec<u8> { Vec::new() }
        fn record_stop(&self) {}
        fn changed(&self) {}
        fn status(&self, _: RadioStatus) {}
        fn note(&self, _: String, _: NoteLevel) {}
        fn hearing(&self, _: String) {}
        fn words(&self, _: String, _: Vec<u32>, _: Vec<u32>) {}
        fn watching(&self) -> bool { false }
        fn device(&self) -> HostDevice { HostDevice::default() }
        fn run_model(&self, _: String, _: String, _: ChoiceJob, _: Vec<u8>) -> Option<Vec<u8>> { None }
    }

    #[test]
    fn cached_defined_agents_returns_local_snapshot_immediately() {
        let host: Arc<dyn DeskHost> = Arc::new(SilentDeskHost);
        let desk = Desk::open(String::new(), host);
        assert!(desk.cached_defined_agents().is_none());
        let sample = joined(vec![("mini".into(), listed("lead", Engine::Here, None))]);
        desk.shared.state.lock().unwrap().defined = sample.clone();
        let cached = desk.cached_defined_agents().expect("cached snapshot should be returned without network");
        assert!(cached.known && cached.on);
        assert_eq!(cached.agents, sample);
    }
}
