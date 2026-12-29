//! His Agents page: the agents defined in memory, the same on every computer, as one tree. Each is asked of every
//! computer he can reach that has agent teams (0.9.38 on); what they say is joined by name, so a lead on one and
//! a worker on another still nest. An agent's parent is the one it reports to.
use super::*;
use airband_core::engine::{AgentListed, AgentState as Engine};

/// Where an agent defined in memory stands.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, uniffi::Enum)]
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
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, uniffi::Record)]
pub struct DefinedAgent {
    /// Immutable charter id, stable across renames, restarts, and handoffs.
    #[serde(default)]
    pub id: String,
    pub name: String,
    /// The team or folder name it belongs to (from `AgentListed::team`), so dormant agents group under their
    /// folder/team in the sidebar and Agents page.
    #[serde(default)]
    pub team: Option<String>,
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
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, uniffi::Record)]
pub struct DefinedNever {
    pub says: String,
    pub kept: bool,
}

/// When an agent runs, for the app to say in words.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, uniffi::Enum)]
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
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, uniffi::Record)]
pub struct DefinedRun {
    /// When it started, in milliseconds since 1970.
    pub at: u64,
    pub state: DefinedRunState,
    /// What its agent said when it ended, short.
    pub said: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, uniffi::Enum)]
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
        let cid = a
            .id
            .clone()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| airband_core::engine::path_charter_id(&a.path));
        if let Some(had) = by.iter_mut().find(|d| (!d.id.is_empty() && d.id == cid) || d.name.eq_ignore_ascii_case(&a.name)) {
            // a card on any computer is his to answer, wherever else it is known
            if had.card.is_none() {
                had.card = a.card;
            }
            // keep the picture version from whichever computer has the avatar file synced
            if had.avatar.is_none() && a.avatar.is_some() {
                had.avatar = a.avatar;
            }
            if had.team.is_none() && a.team.is_some() {
                had.team = a.team;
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
            id: cid,
            name: a.name,
            team: a.team.filter(|t| !t.trim().is_empty()),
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
        let id = self.charter_id_of(&name);
        let mut last = RadioError::gone("agent");
        for radio in self.online_radios() {
            match radio.engine_agent_file(id.clone(), name.clone()) {
                Ok(f) => return Ok(DefinedFile { name: f.name, path: f.path, file: f.file, notes: f.notes.into_iter().map(|n| DefinedNote { path: n.path, at: n.at, size: n.size }).collect() }),
                Err(e) => last = e,
            }
        }
        Err(last)
    }

    /// An agent's picture, as JPEG or PNG, with its version: what [`DefinedAgent::avatar`] names, to keep it by. Asked of
    /// every reachable computer in parallel so a computer without the file (or a slow peer) never stalls or fails
    /// the lookup. Blocks.
    pub fn defined_avatar(&self, name: String, version: String) -> Result<DefinedAvatar, RadioError> {
        let radios = self.online_radios();
        if radios.is_empty() {
            return Err(RadioError::gone("picture"));
        }
        let id = self.charter_id_of(&name);
        let answers: Vec<_> = std::thread::scope(|s| {
            let asked: Vec<_> = radios.iter().map(|radio| {
                let id = id.clone();
                let name = name.clone();
                s.spawn(move || radio.engine_avatar(id, name))
            }).collect();
            asked.into_iter().map(|h| h.join().unwrap_or_else(|_| Err(RadioError::gone("picture")))).collect()
        });
        let mut fallback: Option<DefinedAvatar> = None;
        let mut last = RadioError::gone("picture");
        for answer in answers {
            match answer {
                Ok(a) => {
                    if airband_core::engine::avatar_version(&a.jpeg) != a.version {
                        continue;
                    }
                    let Some(jpeg) = airband_core::encode::unbase64(&a.jpeg) else {
                        last = RadioError::gone("picture");
                        continue;
                    };
                    if a.version == version {
                        return Ok(DefinedAvatar { version: a.version, jpeg });
                    }
                    if fallback.is_none() {
                        fallback = Some(DefinedAvatar { version: a.version, jpeg });
                    }
                }
                Err(e) => last = e,
            }
        }
        fallback.ok_or(last)
    }

    /// Give an agent a picture: a square JPEG or PNG of up to 256 pixels, 256 KB at most, made on the phone. Nothing takes
    /// its picture away. Kept in memory, so every computer has it. Blocks.
    pub fn set_defined_avatar(&self, name: String, jpeg: Option<Vec<u8>>) -> Result<Option<String>, RadioError> {
        if jpeg.as_ref().is_some_and(|j| j.len() > 256 * 1024) {
            return Err(RadioError::Told { reason: "That picture is too big.".into() });
        }
        let id = self.charter_id_of(&name);
        let jpeg = jpeg.map(|j| airband_core::encode::base64(&j));
        let mut last = RadioError::gone("agent");
        for radio in self.online_radios() {
            match radio.set_engine_avatar(id.clone(), name.clone(), jpeg.clone()) {
                Ok(()) => {
                    let version = jpeg.as_deref().map(airband_core::engine::avatar_version);
                    let to_save = {
                        let mut state = self.shared.state.lock().unwrap();
                        let key = name.to_lowercase();
                        let id_key = id.as_deref().map(|i| format!("id:{i}"));
                        if let Some(v) = &version {
                            state.avatars.insert(key.clone(), v.clone());
                            if let Some(ik) = &id_key { state.avatars.insert(ik.clone(), v.clone()); }
                        } else {
                            state.avatars.remove(&key);
                            if let Some(ik) = &id_key { state.avatars.remove(ik); }
                        }
                        for agent in &mut state.defined {
                            if id.as_deref().is_some_and(|i| !agent.id.is_empty() && agent.id == i) || agent.name.eq_ignore_ascii_case(&name) {
                                agent.avatar = version.clone();
                                agent.agent_card.avatar = version.clone();
                            }
                        }
                        state.defined_path.clone().map(|p| (p, state.defined.clone()))
                    };
                    if let Some((path, agents)) = to_save {
                        save_cached(&path, &agents);
                    }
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
        let id = self.charter_id_of(&name);
        let mut last = RadioError::gone("agent");
        for radio in self.online_radios() {
            match radio.pause_engine_agent(id.clone(), name.clone(), paused) {
                Ok(()) => return Ok(()),
                Err(e) => last = e,
            }
        }
        Err(last)
    }

    /// Open or wake a named agent defined in memory so he can talk to it right away: if it already has a live
    /// session, returns it (unarchiving or unhiding it if needed); otherwise asks the computer holding it to run
    /// it now and waits briefly for its session to appear on the roster. Blocks: call off the main thread.
    pub fn start_defined_agent(&self, name: String, prompt: Option<String>) -> Result<Option<String>, RadioError> {
        let trimmed = name.trim().to_string();
        if trimmed.is_empty() {
            return Err(RadioError::gone("agent"));
        }
        // If a live/reachable session already exists on any computer for this defined agent, reuse/unarchive it
        // directly; never try to reopen a dead ended session from the archived/hidden list.
        let existing = {
            let state = self.shared.state.lock().unwrap();
            let defined = state
                .defined
                .iter()
                .find(|d| (!d.id.is_empty() && d.id.eq_ignore_ascii_case(&trimmed)) || d.name.eq_ignore_ascii_case(&trimmed))
                .cloned();
            let cid = defined.as_ref().map(|d| d.id.as_str()).filter(|s| !s.is_empty());
            let dname = defined.as_ref().map(|d| d.name.as_str()).unwrap_or(trimmed.as_str());
            let matched = state.everyone().into_iter().find(|a| {
                (a.reaches || a.take_over)
                    && (cid.is_some_and(|i| a.defined_id.as_deref() == Some(i))
                        || a.defined_as.as_deref().is_some_and(|n| n.eq_ignore_ascii_case(dname))
                        || defined.as_ref().and_then(|d| d.agent.as_deref()) == Some(a.id.as_str()))
            });
            (matched.map(|a| (a.id.clone(), a.archived, a.hidden)), defined)
        };
        if let (Some((id, archived, hidden)), _) = existing {
            if archived {
                self.archive_agent(id.clone(), false)?;
            }
            if hidden {
                self.hide_agent(id.clone(), false)?;
            }
            return Ok(Some(id));
        }
        let defined = existing.1;
        let cid = defined.as_ref().map(|d| d.id.clone()).filter(|s| !s.is_empty());
        let target_name = defined.as_ref().map(|d| d.name.clone()).unwrap_or_else(|| trimmed.clone());
        // If paused, unpause before waking it.
        if defined.as_ref().is_some_and(|d| d.state == DefinedState::Paused) {
            self.pause_defined(target_name.clone(), false)?;
        }
        // Try the computer that holds this agent first, then every other online computer.
        let preferred_computer = defined.as_ref().and_then(|d| d.computer.clone());
        let mut radios: Vec<(StationId, String, Arc<Radio>)> = {
            let state = self.shared.state.lock().unwrap();
            state
                .computers
                .iter()
                .filter(|c| c.online)
                .map(|c| (c.id(), state.computer_name(&c.id()), c.radio.clone()))
                .collect()
        };
        if let Some(pref) = preferred_computer.as_deref() {
            radios.sort_by_key(|(_, cname, _)| !cname.eq_ignore_ascii_case(pref));
        }
        if radios.is_empty() {
            return Err(RadioError::Told { reason: "No computer is online to start that agent.".into() });
        }
        let wake_prompt = prompt
            .map(|p| p.trim().to_string())
            .filter(|p| !p.is_empty())
            .or_else(|| Some("The user opened a conversation with you from Airband. Briefly confirm you're ready and ask how you can help.".into()));
        let mut last = RadioError::gone("agent");
        for (station, _, radio) in radios {
            match radio.run_engine_agent(cid.clone(), target_name.clone(), wake_prompt.clone()) {
                Ok(airband_core::engine::Ran::Started { run }) => {
                    let run_agent = run.agent.clone();
                    // Wait briefly for the newly started session to check in on that computer's roster.
                    let wait = std::time::Duration::from_secs(90);
                    let found_id = {
                        let state = self.shared.state.wait_for(&self.shared.moved, wait, |s| {
                            let Some(c) = s.computer(&station) else { return false };
                            if !c.online {
                                return false;
                            }
                            !c.agents.iter().any(|a| {
                                !a.archived
                                    && (run_agent.as_deref() == Some(a.id.as_str())
                                        || cid.as_deref().is_some_and(|i| a.defined_id.as_deref() == Some(i))
                                        || a.defined_as.as_deref().is_some_and(|n| n.eq_ignore_ascii_case(&target_name))
                                        || a.callsign.eq_ignore_ascii_case(&target_name))
                            })
                        });
                        state.computer(&station).and_then(|c| {
                            c.agents
                                .iter()
                                .find(|a| {
                                    !a.archived
                                        && (run_agent.as_deref() == Some(a.id.as_str())
                                            || cid.as_deref().is_some_and(|i| a.defined_id.as_deref() == Some(i))
                                            || a.defined_as.as_deref().is_some_and(|n| n.eq_ignore_ascii_case(&target_name))
                                            || a.callsign.eq_ignore_ascii_case(&target_name))
                                })
                                .map(|a| a.id.clone())
                        })
                    };
                    let _ = defined_from(&self.shared);
                    return Ok(found_id.or(run_agent));
                }
                Ok(airband_core::engine::Ran::Refused { why }) => {
                    // Another computer holds it: keep trying the rest before reporting the refusal.
                    last = RadioError::Told { reason: why };
                }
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

    fn charter_id_of(&self, name_or_id: &str) -> Option<String> {
        let q = name_or_id.trim();
        if q.is_empty() {
            return None;
        }
        let state = self.shared.state.lock().unwrap();
        state
            .defined
            .iter()
            .find(|d| (!d.id.is_empty() && d.id.eq_ignore_ascii_case(q)) || d.name.eq_ignore_ascii_case(q))
            .map(|d| d.id.clone())
            .filter(|id| !id.is_empty())
    }
}

/// Load locally cached defined agents from `defined.json` in `data_dir` so avatars, roles, and Edit agent
/// details show immediately on cold app restart before any computer responds.
pub(super) fn load_cached(data_dir: &str) -> (Option<std::path::PathBuf>, Vec<DefinedAgent>) {
    if data_dir.is_empty() {
        return (None, Vec::new());
    }
    let path = std::path::Path::new(data_dir).join("defined.json");
    let agents = airband_io::files::read_bytes(&path)
        .ok()
        .flatten()
        .and_then(|bytes| serde_json::from_slice::<Vec<DefinedAgent>>(&bytes).ok())
        .unwrap_or_default();
    (Some(path), agents)
}

fn save_cached(path: &std::path::Path, agents: &[DefinedAgent]) {
    if let Ok(bytes) = serde_json::to_vec(agents) {
        airband_io::files::write_atomic(path, &bytes).ok();
    }
}

/// Apply a freshly loaded or cached `DefinedAgent` list to in-memory lookup maps (`defined`, `leads`, `avatars`).
pub(super) fn apply_defined(state: &mut State, agents: Vec<DefinedAgent>) {
    state.defined = agents;
    for a in &state.defined {
        if let Some(id) = &a.agent {
            state.leads.insert(a.name.to_lowercase(), id.clone());
        }
        let id_key = (!a.id.is_empty()).then(|| format!("id:{}", a.id));
        match &a.avatar {
            Some(v) => {
                state.avatars.insert(a.name.to_lowercase(), v.clone());
                if let Some(ik) = id_key {
                    state.avatars.insert(ik, v.clone());
                }
            }
            None => {
                state.avatars.remove(&a.name.to_lowercase());
                if let Some(ik) = id_key {
                    state.avatars.remove(&ik);
                }
            }
        };
    }
}

/// Look up an agent's cached avatar version by immutable charter id first, then by lowercase display name.
pub(super) fn avatar_version(state: &State, defined_id: Option<&str>, defined_as: Option<&str>) -> Option<String> {
    defined_id
        .filter(|id| !id.is_empty())
        .and_then(|id| state.avatars.get(&format!("id:{id}")))
        .or_else(|| defined_as.and_then(|name| state.avatars.get(&name.to_lowercase())))
        .cloned()
}

/// The agents defined in memory, from every computer he can reach, as one tree ([`Desk::defined_agents`]). Each
/// one's session and picture are kept for the chat and persisted locally on disk. Blocks.
pub(super) fn defined_from(shared: &Arc<Shared>) -> DefinedAgents {
    defined_from_recording(shared).0
}

fn defined_from_recording(shared: &Arc<Shared>) -> (DefinedAgents, Vec<StationId>) {
    if shared.state.lock().unwrap().demo.on() {
        return (demo_agents(), Vec::new());
    }
    let radios: Vec<(StationId, String, Arc<Radio>)> = {
        let state = shared.state.lock().unwrap();
        state.computers.iter().filter(|c| c.online).map(|c| (c.id(), state.computer_name(&c.id()), c.radio.clone())).collect()
    };
    let answers: Vec<(StationId, String, Result<airband_core::engine::EngineListed, RadioError>)> = std::thread::scope(|s| {
        let asked: Vec<_> = radios.iter().map(|(id, name, radio)| (id.clone(), name.clone(), s.spawn(|| radio.engine_agents()))).collect();
        asked.into_iter().map(|(id, name, h)| (id, name, h.join().unwrap_or_else(|_| Err(RadioError::gone("computer"))))).collect()
    });
    let mut on = false;
    let mut known = false;
    let mut answered_stations = Vec::new();
    let mut said = Vec::new();
    for (station, computer, got) in answers {
        let Ok(listed) = got else { continue };
        known = true;
        on |= listed.on;
        answered_stations.push(station);
        said.extend(listed.agents.into_iter().map(|a| (computer.clone(), a)));
    }
    let agents = joined(said);
    let to_save = if known {
        let mut state = shared.state.lock().unwrap();
        apply_defined(&mut state, agents.clone());
        state.defined_path.clone().map(|p| (p, agents.clone()))
    } else {
        None
    };
    if let Some((path, agents)) = to_save {
        save_cached(&path, &agents);
    }
    shared.host.changed();
    (DefinedAgents { on, known, agents }, answered_stations)
}

/// Keep defined-agent metadata and avatars synced as each computer comes online or introduces a newly named
/// session. Tracks which computers have answered since launch so a staggered second computer or transient
/// startup failure never permanently drops avatars.
pub(super) fn avatars_due(shared: &Arc<Shared>) {
    let names_seen: Vec<String> = {
        let mut state = shared.state.lock().unwrap();
        if state.avatars_asked.2 || state.demo.on() {
            return;
        }
        // Drop offline stations from the synced set so they refresh when they reconnect.
        let online_ids: HashSet<StationId> = state.computers.iter().filter(|c| c.online).map(|c| c.id()).collect();
        if online_ids.is_empty() {
            return;
        }
        state.avatars_asked.0.retain(|id| online_ids.contains(id));
        let names: std::collections::BTreeSet<String> = state.computers.iter().filter(|c| c.online).flat_map(|c| c.agents.iter().filter_map(|a| a.defined_as.as_ref().map(|d| d.to_lowercase()))).collect();
        let new_station = online_ids.iter().any(|id| !state.avatars_asked.0.contains(id));
        let new_name = names.iter().any(|n| !state.avatars_asked.1.contains(n));
        if !new_station && !new_name {
            return;
        }
        state.avatars_asked.2 = true;
        names.into_iter().collect()
    };
    let shared = shared.clone();
    std::thread::spawn(move || {
        let (_, answered) = defined_from_recording(&shared);
        let mut state = shared.state.lock().unwrap();
        if !answered.is_empty() {
            state.avatars_asked.0.extend(answered);
            state.avatars_asked.1.extend(names_seen);
        }
        state.avatars_asked.2 = false;
    });
}

/// The demo's agents defined in memory: a lead watching shops and two workers under it, one paused.
fn demo_agents() -> DefinedAgents {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
    let agent = |name: &str, reports_to: Option<&str>, purpose: &str, state: DefinedState, every: u32| DefinedAgent {
        id: airband_core::engine::path_charter_id(&format!("agents/{name}.md")),
        name: name.into(),
        team: Some("shops".into()),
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
        AgentListed { id: Some(airband_core::engine::path_charter_id(&format!("agents/{name}.md"))), name: name.into(), path: format!("agents/{name}.md"), team: None, state, why: None, holder: None, agent: None, reports_to: reports_to.map(Into::into), manages: false, purpose: None, card: None, triggers: Vec::new(), harness: None, model: None, computers: Vec::new(), avatar: None, may: Vec::new(), asks: Vec::new(), never: Vec::new() }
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

    #[test]
    fn joined_keeps_avatar_from_second_computer_when_first_has_none() {
        let mut with_pic = listed("marketing", Engine::Elsewhere, None);
        with_pic.avatar = Some("de0cb43a26409d6b".into());
        let without_pic = listed("marketing", Engine::Here, None);
        let merged = joined(vec![("laptop".into(), without_pic), ("pc".into(), with_pic)]);
        assert_eq!(merged.len(), 1);
        assert_eq!(merged[0].avatar.as_deref(), Some("de0cb43a26409d6b"));
        assert_eq!(merged[0].agent_card.avatar.as_deref(), Some("de0cb43a26409d6b"));
    }

    #[test]
    fn defined_agents_and_avatars_persist_on_disk_across_desk_restarts() {
        let dir = std::env::temp_dir().join(format!("airband-defined-cache-{}", random_hex(6)));
        std::fs::create_dir_all(&dir).unwrap();
        let mut with_pic = listed("lead", Engine::Here, None);
        with_pic.avatar = Some("ba28c3b058bfa033".into());
        let sample = joined(vec![("pc".into(), with_pic)]);
        let path = dir.join("defined.json");
        save_cached(&path, &sample);

        let host: Arc<dyn DeskHost> = Arc::new(SilentDeskHost);
        let reopened = Desk::open(dir.display().to_string(), host);
        let cached = reopened.cached_defined_agents().expect("defined.json should seed cache on Desk::open");
        assert_eq!(cached.agents.len(), 1);
        assert_eq!(cached.agents[0].avatar.as_deref(), Some("ba28c3b058bfa033"));
        assert_eq!(reopened.shared.state.lock().unwrap().avatars.get("lead").map(String::as_str), Some("ba28c3b058bfa033"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn dormant_lists_top_level_named_agents_not_running_and_excludes_workers_and_live_agents() {
        let host: Arc<dyn DeskHost> = Arc::new(SilentDeskHost);
        let desk = Desk::open(String::new(), host);
        let mut live_lead = listed("live lead", Engine::Here, None);
        live_lead.agent = Some("sess-live".into());
        let dormant_lead = listed("model trainer", Engine::Here, None);
        let paused_lead = listed("paused lead", Engine::Paused, None);
        let worker = listed("trainer helper", Engine::Here, Some("model trainer"));
        let refused = listed("refused lead", Engine::Refused, None);
        let sample = joined(vec![
            ("laptop".into(), live_lead),
            ("laptop".into(), dormant_lead),
            ("laptop".into(), paused_lead),
            ("workstation".into(), worker),
            ("laptop".into(), refused),
        ]);
        {
            let mut state = desk.shared.state.lock().unwrap();
            apply_defined(&mut state, sample);
            // Put `live lead` on the active roster.
            let mut comp = crate::desk::tests::station("laptop", 1, &[("sess-live", "ml")], Vec::new());
            comp.agents[0].defined_as = Some("live lead".into());
            state.computers.push(comp);
        }
        let dormant_names: Vec<String> = desk.view().dormant.into_iter().map(|d| d.name).collect();
        assert_eq!(dormant_names, vec!["model trainer".to_string(), "paused lead".to_string()]);
    }

    #[test]
    fn immutable_charter_id_deduplicates_across_renames_and_keeps_avatar_and_session_link() {
        let host: Arc<dyn DeskHost> = Arc::new(SilentDeskHost);
        let desk = Desk::open(String::new(), host);
        let cid = airband_core::engine::path_charter_id("agents/reels.md");
        let mut renamed = listed("marketing", Engine::Here, None);
        renamed.id = Some(cid.clone());
        renamed.path = "agents/reels.md".into();
        let mut stale_peer = listed("reels refresh", Engine::Elsewhere, None);
        stale_peer.id = Some(cid.clone());
        stale_peer.path = "agents/reels.md".into();
        stale_peer.avatar = Some("ab12cd34ef567890".into());
        stale_peer.team = Some("studio".into());

        let merged = joined(vec![("pc".into(), renamed), ("mac".into(), stale_peer)]);
        assert_eq!(merged.len(), 1, "same charter id on two peers must not duplicate mid-rename");
        assert_eq!(merged[0].id, cid);
        assert_eq!(merged[0].name, "marketing");
        assert_eq!(merged[0].team.as_deref(), Some("studio"));
        assert_eq!(merged[0].agent_card.team.as_deref(), Some("studio"));
        assert_eq!(merged[0].avatar.as_deref(), Some("ab12cd34ef567890"));

        {
            let mut state = desk.shared.state.lock().unwrap();
            apply_defined(&mut state, merged);
            let mut comp = crate::desk::tests::station("pc", 1, &[("sess-1", "mkt")], Vec::new());
            // Session still reports old display name, but carries the immutable charter id.
            comp.agents[0].defined_as = Some("reels refresh".into());
            comp.agents[0].defined_id = Some(cid.clone());
            state.computers.push(comp);
        }
        let view = desk.view();
        assert!(view.dormant.is_empty(), "live session matched by immutable defined_id must not appear dormant");
        let member = &view.rooms[0].members[0];
        assert_eq!(member.defined_id.as_deref(), Some(cid.as_str()));
        assert_eq!(member.avatar.as_deref(), Some("ab12cd34ef567890"));
    }

    #[test]
    fn hidden_or_archived_named_agents_do_not_reappear_in_dormant_even_without_agent_link() {
        let host: Arc<dyn DeskHost> = Arc::new(SilentDeskHost);
        let desk = Desk::open(String::new(), host);
        let hidden_cid = airband_core::engine::path_charter_id("agents/quiet-lead.md");
        let archived_cid = airband_core::engine::path_charter_id("agents/old-lead.md");
        let mut quiet = listed("quiet lead", Engine::Here, None);
        quiet.id = Some(hidden_cid.clone());
        quiet.agent = None; // tower strips `agent` from hidden named agents
        let mut old = listed("old lead", Engine::Here, None);
        old.id = Some(archived_cid.clone());
        old.agent = None;
        let visible_dormant = listed("fresh lead", Engine::Here, None);
        let merged = joined(vec![("pc".into(), quiet), ("pc".into(), old), ("pc".into(), visible_dormant)]);
        {
            let mut state = desk.shared.state.lock().unwrap();
            apply_defined(&mut state, merged);
            let mut comp = crate::desk::tests::station("pc", 1, &[("sess-h", "ql"), ("sess-a", "ol")], Vec::new());
            comp.agents[0].hidden = true;
            comp.agents[0].defined_id = Some(hidden_cid);
            comp.agents[1].archived = true;
            comp.agents[1].defined_id = Some(archived_cid);
            state.computers.push(comp);
        }
        let dormant_names: Vec<String> = desk.view().dormant.into_iter().map(|d| d.name).collect();
        assert_eq!(dormant_names, vec!["fresh lead".to_string()]);
    }
}
