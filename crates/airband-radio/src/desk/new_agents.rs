//! New agents: his defaults for them (Settings, "New agents"), and the New agent card a team's + opens.
//!
//! His defaults are kept the same on every computer (`airband_core::defaults`): a change here is stamped by this
//! device, kept with what every computer is to be told ([`super::intents`]), and sent to each as it is reached;
//! each answers with what it holds, and what wins of that is kept here too and passed on to the others. So a
//! computer that was away catches up from this device, or from another computer, whichever reaches it first.
//!
//! Which settings each tool has, and what each can be, is what his computers say from the tools' rows: the same
//! rows an agent's own settings page shows. Nothing here names a tool or a setting. The first time a default
//! would let every new agent of a tool do everything without asking, he is asked first ([`DeskNewAgents::asking`]),
//! the way he is asked before a stop: the question is held here, and the host only draws it.
use super::agent_menu::{DeskConfirm, DeskSetting, DeskSettingChoice};
use super::fanout::{Reach, fan_out};
use super::*;
use airband_core::defaults::{AgentDefaults, DefaultRow, DefaultsAsk, DefaultsHere, FolderGuess, ToolDefaults, UNSET};
use std::collections::{BTreeMap, HashSet};

/// What his computers last said, and what is being asked of him. Kept in memory: asked again as the app opens.
#[derive(Default)]
pub(crate) struct Held {
    /// The tools each computer starts, with their settings, by the computer's id, as it last answered.
    tools: BTreeMap<StationId, Vec<ToolDefaults>>,
    /// The connections each computer has been asked on: once on each, whatever is owed.
    asked: HashSet<(StationId, u64)>,
    /// The computers being asked now: never two at once.
    asking_now: Vec<StationId>,
    /// The default he is being asked about before it is made.
    question: Option<Pending>,
    /// Only while a New chat card waits for a launch sent through the outbox, by utterance id.
    launches: HashMap<String, LaunchAnswer>,
}

enum LaunchAnswer {
    Waiting,
    Started(Option<String>),
    Refused(String),
}

impl LaunchAnswer {
    fn from_tower(effect: Option<&airband_core::radio::Effect>, say: &str) -> Self {
        use airband_core::radio::Effect;
        match effect {
            Some(Effect::NotLaunched { .. }) => Self::Refused(say.to_string()),
            Some(Effect::Launching(start)) => Self::Started(start.agent.clone()),
            _ => Self::Started(None),
        }
    }

    /// An id can arrive before the session is ready. Older towers give no id: only a single new
    /// member of the requested team on this computer identifies its chat.
    fn listed<'a>(&self, computer: &'a Computer, team: &str, before: &HashSet<String>) -> Option<&'a str> {
        match self {
            Self::Started(Some(id)) => computer.agents.iter().find(|a| a.id == *id).map(|a| a.id.as_str()),
            Self::Started(None) => {
                let mut new = computer.agents.iter().filter(|a| a.team == team && !before.contains(&a.id) && !a.archived && !a.hidden && a.reports_to.is_none());
                let first = new.next()?;
                new.next().is_none().then_some(first.id.as_str())
            }
            _ => None,
        }
    }
}

impl Held {
    pub(super) fn answered(&mut self, id: &str, reply: Result<&Reply, String>) {
        if let Some(answer) = self.launches.get_mut(id) {
            *answer = match reply {
                Err(why) => LaunchAnswer::Refused(why),
                Ok(reply) if reply.undelivered.is_some() => LaunchAnswer::Refused(reply.say.clone()),
                Ok(reply) => LaunchAnswer::from_tower(reply.effect.as_deref(), &reply.say),
            };
        }
    }
}

/// A default waiting on his yes.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Pending {
    harness: String,
    setting: String,
    value: String,
    title: String,
    yes: String,
}

/// Settings, "New agents": each tool his computers start, with what a new agent of it is started with.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct DeskNewAgents {
    /// The page's title.
    pub title: String,
    /// What the page is for, in a line or two.
    pub about: String,
    /// In the catalogue's order.
    pub tools: Vec<DeskToolDefaults>,
    /// He is asked this before the default he picked is made ([`Desk::confirm_new_agent_default`],
    /// [`Desk::cancel_new_agent_default`]). Nothing while nothing is asked.
    pub asking: Option<DeskDefaultQuestion>,
    /// Why there is nothing to show, when there is nothing: no computer has answered yet.
    pub note: Option<String>,
}

/// One tool, with its settings.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct DeskToolDefaults {
    /// The tool's id in the catalogue: what the calls take.
    pub harness: String,
    pub name: String,
    /// In the order of their roles, as an agent's own settings are.
    pub settings: Vec<DeskDefaultSetting>,
}

/// One setting a new agent is started with.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct DeskDefaultSetting {
    /// The setting's id in the tool's row: what the calls take.
    pub id: String,
    pub name: String,
    /// What it is set to, by the tool's id; nothing for the tool's own default (nothing is passed).
    pub value: Option<String>,
    /// What it is set to, as he is shown it: the choice's name, or [`DeskDefaultSetting::unset`].
    pub shown: String,
    /// What the choice that sets nothing is called ("Tool's default"): offered first, before the choices.
    pub unset: String,
    pub choices: Vec<DeskDefaultChoice>,
}

/// One value a setting can have.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct DeskDefaultChoice {
    pub id: String,
    pub name: String,
    pub chosen: bool,
    /// On the New agent card only: he is asked this first, and the agent is started with it only once he says
    /// yes ([`Desk::start_new_agent`]'s `confirmed`). On the Settings page it is always nothing: the core asks
    /// itself ([`DeskNewAgents::asking`]).
    pub asks_first: Option<DeskConfirm>,
}

/// The question put before a default that lets new agents do everything without asking.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct DeskDefaultQuestion {
    pub harness: String,
    pub setting: String,
    pub value: String,
    pub question: DeskConfirm,
}

/// The New agent card a team's + opens: which computer, which tool, which folder, and that tool's settings with
/// his defaults in place. Asked again ([`Desk::new_agent_card`]) whenever he picks another computer or tool.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct DeskNewAgentCard {
    /// The room it was opened from.
    pub room: String,
    /// The team's name.
    pub team: String,
    pub words: DeskNewAgentWords,
    /// His computers that answered and start the tool picked (all that answered, before one is), with the tools
    /// each starts.
    pub computers: Vec<DeskCardComputer>,
    /// The computer picked, by [`DeskCardComputer::id`].
    pub computer: Option<String>,
    /// The tools the picked computer starts.
    pub tools: Vec<DeskCardTool>,
    /// The tool picked, by id.
    pub tool: Option<String>,
    /// Where it would work on the picked computer: the team's folder there, or a new folder for it. He can pick
    /// another ([`Desk::folders`]).
    pub folder: Option<DeskCardFolder>,
    /// The picked tool's settings, each with his default in place (unset where he has none).
    pub settings: Vec<DeskDefaultSetting>,
    /// It can be started as it stands.
    pub can_start: bool,
    /// Why not, when it cannot.
    pub note: Option<String>,
}

/// A computer on the card.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct DeskCardComputer {
    pub id: String,
    pub name: String,
    pub chosen: bool,
    pub tools: Vec<DeskCardTool>,
}

/// A coding tool on the card.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct DeskCardTool {
    pub id: String,
    pub name: String,
    pub chosen: bool,
}

/// One tool a new chat can be started with on a computer, as the account it uses there now. The New chat card
/// lists these in place of a list of tools, as "Claude Code · you@example.com": picking one picks the tool.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct DeskChatStart {
    /// Tells it apart from the others on the same computer: what to keep as his last pick. It names the tool
    /// only, so the pick holds when he signs the tool in as someone else.
    pub id: String,
    /// The tool, by its id in the catalogue.
    pub tool: String,
    /// The tool's name.
    pub tool_name: String,
    /// Who makes the tool, as the catalogue says: "Anthropic", "OpenAI", "Google". Empty for a tool it does not
    /// know.
    pub maker: String,
    /// The account the tool uses now on that computer, by its id in the computer's accounts list. Nothing: a
    /// tool with no account listed, or none in use.
    pub account: Option<String>,
    /// That account's label, usually its email. Empty when there is no account.
    pub label: String,
    /// It has an account in use.
    pub live: bool,
}

/// Where a new agent works: a folder there, or with `make` a new one called `name` inside `path`.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct DeskCardFolder {
    pub path: String,
    /// As he is shown it (`~/shop`).
    pub shown: String,
    pub make: bool,
    pub name: String,
}

/// One setting as he chose it on the card: a value, or nothing to pass nothing.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct DeskSettingPick {
    pub id: String,
    pub value: Option<String>,
}

/// The card's words.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct DeskNewAgentWords {
    pub title: String,
    pub computer: String,
    pub tool: String,
    pub folder: String,
    /// The folder's other choice: pick another.
    pub change_folder: String,
    pub settings: String,
    /// A setting left as the tool has it: nothing is passed.
    pub unset: String,
    pub start: String,
    pub cancel: String,
}

impl DeskNewAgentWords {
    fn new() -> DeskNewAgentWords {
        DeskNewAgentWords { title: "New chat".into(), computer: "Computer".into(), tool: "Tool".into(), folder: "Folder".into(), change_folder: "Choose another folder".into(), settings: "Settings".into(), unset: airband_core::defaults::UNSET.into(), start: "Start".into(), cancel: "Cancel".into() }
    }
}

/// The New agent card's words, for an app that draws the card from [`Desk::agent_defaults`] and its own pickers.
#[uniffi::export]
pub fn new_agent_words() -> DeskNewAgentWords {
    DeskNewAgentWords::new()
}

/// What the page says when no computer has said what its tools are.
const NONE_YET: &str = "Waiting for your computers to say which tools they start.";

/// The key a yes to a widest default is kept under.
fn allowed_key(harness: &str, setting: &str, value: &str) -> String {
    format!("{harness}/{setting}/{value}")
}

/// One setting as shown, with `value` in place.
fn setting_shown(row: &DefaultRow, value: Option<&str>) -> DeskDefaultSetting {
    let choices: Vec<DeskDefaultChoice> = row
        .choices
        .iter()
        .map(|c| DeskDefaultChoice {
            id: c.id.clone(),
            name: c.name.clone(),
            chosen: value == Some(c.id.as_str()),
            // never asked first, whatever it allows (kept for the apps that still read it)
            asks_first: None,
        })
        .collect();
    let shown = value.map_or_else(|| UNSET.to_string(), |v| row.choices.iter().find(|c| c.id == v).map_or_else(|| v.to_string(), |c| c.name.clone()));
    DeskDefaultSetting { id: row.id.clone(), name: row.name.clone(), value: value.map(String::from), shown, unset: UNSET.into(), choices }
}

/// Each tool with its settings, joined from what every computer said: a tool or a setting any has, with the
/// values any of them lists. In the order the first that has each said it.
fn joined(said: &BTreeMap<StationId, Vec<ToolDefaults>>) -> Vec<ToolDefaults> {
    let mut all: Vec<ToolDefaults> = Vec::new();
    for tools in said.values() {
        for tool in tools {
            let Some(have) = all.iter_mut().find(|t| t.harness == tool.harness) else {
                all.push(tool.clone());
                continue;
            };
            for row in &tool.settings {
                match have.settings.iter_mut().find(|r| r.id == row.id) {
                    Some(r) => row.choices.iter().for_each(|c| if !r.choices.iter().any(|h| h.id == c.id) { r.choices.push(c.clone()) }),
                    None => have.settings.push(row.clone()),
                }
            }
        }
    }
    let catalog = airband_core::catalog::current();
    all.sort_by_key(|t| (catalog.tools.iter().position(|c| c.id == t.harness).unwrap_or(usize::MAX), t.harness.clone()));
    all
}

impl State {
    fn defaults_now(&self) -> AgentDefaults {
        self.intents.now.defaults.as_ref().map(|i| i.wanted.clone()).unwrap_or_default()
    }
}

/// Ask one computer, on this connection, when it has not been asked on it or is owed his defaults: they are sent,
/// what it holds is taken (what wins), and what it starts is kept for the page. Called as each computer is reached.
pub(super) fn tell_defaults(shared: &Arc<Shared>, radio: &Arc<Radio>, station: &StationId, epoch: u64) {
    let (rev, mine) = {
        let mut state = shared.state.lock().unwrap();
        let Some(his) = state.live(station, epoch).map(|c| c.his()) else { return };
        if state.new_agents.asking_now.contains(station) {
            return;
        }
        let first = !state.new_agents.asked.contains(&(station.clone(), epoch));
        let owed = his && state.intents.now.defaults.as_ref().is_some_and(|i| i.owed(station));
        if !first && !owed {
            return;
        }
        state.new_agents.asking_now.push(station.clone());
        // only a computer of his is told his defaults; the demo's is asked only what it starts
        (state.intents.now.defaults.as_ref().map(|i| i.rev).filter(|_| his), if his { state.defaults_now() } else { AgentDefaults::default() })
    };
    let reach = Reach::of(radio.defaults(&DefaultsAsk { defaults: mine, ..DefaultsAsk::default() }));
    took(shared, station, epoch, rev, reach);
}

/// What one computer answered: kept, and what wins of its defaults taken here and passed on.
fn took(shared: &Arc<Shared>, station: &StationId, epoch: u64, rev: Option<u64>, reach: Reach<DefaultsHere>) {
    let (saves, changed) = {
        let mut state = shared.state.lock().unwrap();
        state.new_agents.asking_now.retain(|s| s != station);
        if !matches!(reach, Reach::Unreachable) {
            state.new_agents.asked.insert((station.clone(), epoch));
        }
        // only a computer of his holds his defaults: the demo's is shown, and nothing of it is taken
        let his = state.computers.iter().any(|c| c.id() == *station && c.his());
        let answered = match &reach {
            Reach::Done(here) => {
                state.new_agents.tools.insert(station.clone(), here.tools.clone());
                his.then(|| here.defaults.clone())
            }
            _ => None,
        };
        let ((), save) = state.intents.change(|i| {
            if let Some(now) = i.defaults.as_mut().filter(|n| Some(n.rev) == rev) {
                now.record(station, &reach);
            }
        });
        // what it holds that wins over what is here is every computer's to have
        let mut saves = vec![save];
        let mut changed = false;
        if let Some(theirs) = answered {
            let (c, save) = state.intents.change(|i| i.want_defaults(|d| d.take(theirs)));
            saves.push(save);
            changed = c;
        }
        (saves, changed)
    };
    for save in saves {
        if let Some(lost) = save.write(shared.chooser.kind()) {
            shared.host.note(lost, NoteLevel::Error);
        }
    }
    shared.host.changed();
    if changed {
        tell_everyone(shared);
    }
}

/// Send what every computer is owed to each reachable now, to one side.
fn tell_everyone(shared: &Arc<Shared>) {
    let shared = shared.clone();
    thread::spawn(move || {
        let connections: Vec<(StationId, u64, Arc<Radio>)> = shared.state.lock().unwrap().computers.iter().map(|s| (s.id(), s.epoch, s.radio.clone())).collect();
        for (station, epoch, radio) in &connections {
            tell_defaults(&shared, radio, station, *epoch);
        }
    });
}

#[uniffi::export]
impl Desk {
    /// Settings, "New agents", as last heard from his computers. Reads only: [`Desk::load_new_agents`] asks them
    /// again.
    pub fn new_agents(&self) -> DeskNewAgents {
        let state = self.shared.state.lock().unwrap();
        let defaults = state.defaults_now();
        let tools: Vec<DeskToolDefaults> = joined(&state.new_agents.tools)
            .into_iter()
            .map(|t| DeskToolDefaults { settings: t.settings.iter().map(|r| setting_shown(r, defaults.value(&t.harness, &r.id))).collect(), harness: t.harness, name: t.name })
            .collect();
        let asking = state.new_agents.question.clone().map(|p| DeskDefaultQuestion { harness: p.harness, setting: p.setting, value: p.value, question: DeskConfirm { title: p.title, yes: p.yes } });
        let note = tools.is_empty().then(|| NONE_YET.to_string());
        DeskNewAgents { title: "New chats".into(), about: "What a new chat airband starts is set to, on all your computers. Chats you start yourself in a terminal are left as they are.".into(), tools, asking, note }
    }

    /// Ask every computer of his reachable now what it holds and which tools it starts, then redraw. Blocks:
    /// call it off the main thread, as the page opens.
    pub fn load_new_agents(&self) {
        let connections: Vec<(StationId, u64, Arc<Radio>)> = {
            let mut state = self.shared.state.lock().unwrap();
            let all: Vec<(StationId, u64, Arc<Radio>)> = state.computers.iter().filter(|c| c.online).map(|s| (s.id(), s.epoch, s.radio.clone())).collect();
            for (station, epoch, _) in &all {
                state.new_agents.asked.remove(&(station.clone(), *epoch));
            }
            all
        };
        for (station, epoch, radio) in &connections {
            tell_defaults(&self.shared, radio, station, *epoch);
        }
    }

    /// Make `value` the default for one setting of a tool (nothing: the tool's own, and nothing is passed), on
    /// every computer, at once: the widest too, which he is never asked about. Err for a tool or setting no
    /// computer said.
    pub fn set_new_agent_default(&self, harness: String, setting: String, value: Option<String>) -> Result<(), RadioError> {
        {
            let state = self.shared.state.lock().unwrap();
            let tools = joined(&state.new_agents.tools);
            let tool = tools.iter().find(|t| t.harness == harness).ok_or_else(|| RadioError::gone("tool"))?;
            tool.settings.iter().find(|r| r.id == setting).ok_or_else(|| RadioError::gone("setting"))?;
        }
        self.make_default(&harness, &setting, value, false);
        Ok(())
    }

    /// He said yes to the question: the default is made, and he is not asked about it again.
    pub fn confirm_new_agent_default(&self) {
        let Some(p) = self.shared.state.lock().unwrap().new_agents.question.take() else { return };
        self.make_default(&p.harness, &p.setting, Some(p.value), true);
    }

    /// He did not mean it: nothing changes.
    pub fn cancel_new_agent_default(&self) {
        self.shared.state.lock().unwrap().new_agents.question = None;
        self.shared.host.changed();
    }

    /// The New agent card for a team: `room` as [`DeskRoom::id`] gives it; `computer` and `tool` as he picked
    /// them, or nothing for the card to pick (the computer the team's agents are on, its usual tool). Asks each
    /// computer of his. Blocks: call it off the main thread, each time he picks another computer or tool.
    pub fn new_agent_card(&self, room: String, computer: Option<String>, tool: Option<String>) -> Result<DeskNewAgentCard, RadioError> {
        let (targets, name, key, team_on, mine) = {
            let state = self.shared.state.lock().unwrap();
            let in_room = || state.computers.iter().flat_map(|c| c.agents.iter().map(move |a| (c, a))).filter(|(_, a)| a.room == room);
            let (_, first) = in_room().next().ok_or_else(|| RadioError::gone("team"))?;
            let (name, key) = (first.group.clone(), first.team_key.clone());
            let team_on: BTreeMap<StationId, String> = in_room().map(|(c, a)| (c.id(), a.team.clone())).collect();
            let targets: Vec<(StationId, Arc<Radio>)> = state.computers.iter().filter(|c| c.online).map(|c| (c.id(), c.radio.clone())).collect();
            (targets, name, key, team_on, state.defaults_now())
        };
        let answers = fan_out(targets.clone(), |radio| {
            // each computer is asked about the team by its own id for it, else by which project it is
            let station = targets.iter().find(|(_, r)| std::ptr::eq(&**r, radio)).map(|(s, _)| s.clone());
            let team = station.and_then(|s| team_on.get(&s).cloned()).map(airband_core::ids::TeamId::new);
            Reach::of(radio.defaults(&DefaultsAsk { defaults: mine.clone(), team, project: key.clone(), name: Some(name.clone()) }))
        });
        // what each holds is taken, as when it is reached
        let epochs: BTreeMap<StationId, u64> = self.shared.state.lock().unwrap().computers.iter().map(|c| (c.id(), c.epoch)).collect();
        let mut here: Vec<(StationId, DefaultsHere)> = Vec::new();
        for (station, reach) in answers {
            if let Reach::Done(h) = &reach {
                here.push((station.clone(), h.clone()));
            }
            let rev = self.shared.state.lock().unwrap().intents.now.defaults.as_ref().map(|i| i.rev);
            took(&self.shared, &station, epochs.get(&station).copied().unwrap_or_default(), rev, reach);
        }
        let state = self.shared.state.lock().unwrap();
        let defaults = state.defaults_now();
        Ok(card(&room, &name, here, |s| state.computer_name(s), &team_on, computer.as_deref(), tool.as_deref(), &defaults))
    }

    /// Start the agent the card says: on `computer`, of `tool`, in `folder` (as the card gave it, or one he
    /// picked), with each setting as he left it (`settings`: a value, or nothing to pass nothing). `confirmed`:
    /// he said yes to a choice's question ([`DeskDefaultChoice::asks_first`]). Answers with the team's room.
    /// Blocks: call it off the main thread.
    pub fn start_new_agent(&self, room: String, computer: String, tool: String, folder: DeskCardFolder, settings: Vec<DeskSettingPick>, _confirmed: bool) -> Result<String, RadioError> {
        let station = StationId::new(computer);
        let (radio, name) = {
            let state = self.shared.state.lock().unwrap();
            let c = state.computers.iter().find(|c| c.id() == station).ok_or_else(|| RadioError::gone("computer"))?;
            let name = c.agents.iter().find(|a| a.room == room).or_else(|| state.computers.iter().flat_map(|c| c.agents.iter()).find(|a| a.room == room)).map(|a| a.group.clone()).ok_or_else(|| RadioError::gone("team"))?;
            (c.radio.clone(), name)
        };
        let picks = settings.into_iter().map(|p| (p.id, p.value)).collect();
        let ask = airband_core::radio::NewProject { name: if folder.make { folder.name } else { name }, folder: folder.path, make: folder.make, tool: Some(tool), settings: picks, account: None };
        let made = room_id(&station, &radio.new_agent_in(&ask)?);
        {
            let mut state = self.shared.state.lock().unwrap();
            state.focus = Focus { room: Some(made.clone()), agent: None, made: Some(made.clone()) };
        }
        self.shared.host.changed();
        Ok(made)
    }
}

#[uniffi::export]
impl Desk {
    /// One tool's settings on a computer, as a new agent of it would be started: each with his default chosen
    /// (none chosen where he has none, and [`DeskSetting::now`] says it is the tool's own), every choice
    /// pickable. `computer` is its [`DeskComputer::id`], or nothing when he has only one; `tool` its id. A
    /// widest choice that is not his default asks first ([`DeskSettingChoice::asks_first`]). Blocks: call it off
    /// the main thread.
    pub fn agent_defaults(&self, computer: Option<String>, tool: String) -> Result<Vec<DeskSetting>, RadioError> {
        let here = self.here_on(computer, None)?;
        let defaults = self.shared.state.lock().unwrap().defaults_now();
        Ok(here.tools.iter().find(|t| t.harness == tool).map(|t| t.settings.iter().map(|r| as_menu(&t.harness, &t.name, r, &defaults)).collect()).unwrap_or_default())
    }

    /// The coding tools a computer starts agents of, in the catalogue's order. `computer` as for
    /// [`Desk::agent_defaults`]. Blocks: call it off the main thread.
    pub fn computer_tools(&self, computer: Option<String>) -> Result<Vec<crate::services::CodingTool>, RadioError> {
        let here = self.here_on(computer, None)?;
        let first = |id: &str| airband_core::catalog::current().tools.iter().find(|t| t.id == id).map(|t| t.first.clone()).unwrap_or_default();
        Ok(here.tools.into_iter().map(|t| crate::services::CodingTool { first: first(&t.harness), id: t.harness, name: t.name }).collect())
    }

    /// Each tool the computer found or has an account in use for, in catalogue order. `computer` as for
    /// [`Desk::agent_defaults`]. Blocks: call it off the main thread.
    pub fn chat_starts(&self, computer: Option<String>) -> Result<Vec<DeskChatStart>, RadioError> {
        let here = self.here_on(computer.clone(), None)?;
        let (radio, _) = self.station_of(computer.map(StationId::new).as_ref())?;
        match radio.start_accounts()? {
            Some(answer) => {
                let mut starts = chat_starts(&here.tools, &answer.accounts);
                // Local names can come from the last successful check. Show the name,
                // but never switch a tool back to a cached login when starting a chat.
                if answer.checked_at == 0 {
                    for start in &mut starts { start.account = None; }
                }
                Ok(starts)
            }
            None => {
                // Towers predating the accounts endpoint only know their tools.
                let found = here.tools.iter().any(|tool| tool.found);
                Ok(here.tools.iter().filter(|tool| !found || tool.found).map(|tool| {
                    start_row(&tool.harness, &here.tools, None)
                }).collect())
            }
        }
    }

    /// Where a new agent of a team would work on a computer: the team's folder there, or a new folder for it in
    /// the projects folder. `room` as [`DeskRoom::id`] gives it. Nothing when the computer can say neither.
    /// Blocks: call it off the main thread.
    pub fn room_folder(&self, room: String, computer: Option<String>) -> Result<Option<DeskCardFolder>, RadioError> {
        let here = self.here_on(computer, Some(&room))?;
        Ok(here.folder.map(|FolderGuess { path, shown, make, name }| DeskCardFolder { path, shown, make, name }))
    }

    /// Start a new agent in a team, as [`Desk::new_agent`] does, with what he chose on the card in place of his
    /// defaults: by setting id, the choice's id, or an empty one to pass nothing. A setting left out has his
    /// default.
    pub fn new_agent_set(&self, room: String, tool: Option<crate::services::CodingTool>, settings: HashMap<String, String>) -> Result<(), RadioError> {
        self.new_agent_set_on(room, None, tool, settings)
    }

    /// Start in this team's folder on the selected computer. A shared room can have different
    /// local team IDs on each computer; the radio and team ID must come from the same one.
    pub fn new_agent_set_on(&self, room: String, computer: Option<String>, tool: Option<crate::services::CodingTool>, settings: HashMap<String, String>) -> Result<(), RadioError> {
        let state = self.shared.state.lock().unwrap();
        let destination = match computer {
            Some(id) => {
                let station = state.computer(&StationId::new(id)).ok_or_else(|| RadioError::gone("computer"))?;
                station.agents.iter().find(|a| a.room == room).map(|a| (station.radio.clone(), a.team.clone(), a.group.clone()))
            }
            None => state.room(&room),
        };
        let (radio, team, name) = destination.ok_or_else(|| RadioError::gone("team"))?;
        drop(state);
        let shown = match &tool {
            Some(tool) => format!("New {} chat in {name}", tool.name),
            None => format!("New chat in {name}"),
        };
        let launch = airband_core::radio::Launch { team: airband_core::ids::TeamId::new(team), tool: tool.map(|t| t.id), model: None, effort: None, task: String::new(), settings: picked(settings), account: None };
        radio.queue_as(Outgoing::of(shown).with_act(Some(&Act::Launch(launch))), Carry::Nothing);
        Ok(())
    }

    /// Make a new team, or start another agent in one, as [`Desk::new_team`] does, with what he chose in place
    /// of his defaults, as for [`Desk::new_agent_set`]. Blocks: call it off the main thread.
    pub fn new_team_set(&self, computer: Option<String>, name: String, folder: String, make: bool, tool: Option<String>, settings: HashMap<String, String>) -> Result<String, RadioError> {
        self.new_team_with(computer, name, folder, make, tool, None, settings)
    }
}

impl Desk {
    /// [`Desk::new_team_set`], its first agent started as `account` (as [`Desk::new_team_as`] says) or, with
    /// nothing, as whichever account its tool uses.
    #[allow(clippy::too_many_arguments)]
    fn new_team_with(&self, computer: Option<String>, name: String, folder: String, make: bool, tool: Option<String>, account: Option<String>, settings: HashMap<String, String>) -> Result<String, RadioError> {
        let (radio, station) = self.station_of(computer.map(StationId::new).as_ref())?;
        let ask = airband_core::radio::NewProject { name, folder, make, tool: tool.filter(|t| !t.is_empty()), settings: picked(settings), account: account.filter(|a| !a.is_empty()) };
        let room = room_id(&station, &radio.new_agent_in(&ask)?);
        // a team it already had for that folder is listed by its project's room: that one, as the list has it
        let room = {
            let mut state = self.shared.state.lock().unwrap();
            let room = State::room_now_in(&state.computers, &room).unwrap_or(room);
            state.focus = Focus { room: Some(room.clone()), agent: None, made: Some(room.clone()) };
            room
        };
        self.shared.host.changed();
        Ok(room)
    }
}

#[uniffi::export]
impl Desk {
    /// Start a new chat in a team, as [`Desk::new_agent_set_on`] does, as one of the computer's accounts: `account`
    /// is its id from [`Desk::chat_starts`], and its computer switches that tool to it first when it is not the
    /// one in use. Nothing starts it as whichever is in use. Blocks: call it off the main thread.
    pub fn new_chat_on(&self, room: String, computer: Option<String>, tool: Option<String>, account: Option<String>, settings: HashMap<String, String>) -> Result<(), RadioError> {
        let (radio, _, out) = self.chat_request(room, computer, tool, account, settings)?;
        radio.queue_as(out, Carry::Nothing);
        Ok(())
    }

    /// Start a chat from the card and return the agent once its computer lists it. Either the reply
    /// or the roster can arrive first. The caller chooses whether to open it, since the card might
    /// already have closed. Nothing means it could not be confirmed in time. Blocks.
    pub fn start_chat_and_wait(&self, computer: String, room: Option<String>, folder: Option<DeskCardFolder>, start: DeskChatStart, settings: HashMap<String, String>) -> Result<Option<String>, RadioError> {
        let began = std::time::Instant::now();
        let station = StationId::new(computer.clone());
        let before: HashSet<String> = {
            let state = self.shared.state.lock().unwrap();
            let here = state.computer(&station).ok_or_else(|| RadioError::gone("computer"))?;
            here.agents.iter().map(|a| a.id.clone()).collect()
        };
        let (team, request, answer) = if let Some(folder) = folder {
            let (radio, _) = self.station_of(Some(&station))?;
            let ask = airband_core::radio::NewProject { name: folder.name, folder: folder.path, make: folder.make, tool: Some(start.tool), settings: picked(settings), account: start.account };
            let made = match radio.start_in_folder(&ask) {
                // With no reply the agent may still have started. Do not offer to start a second one.
                Err(RadioError::Offline) => return Ok(None),
                result => result?,
            };
            (made.id.into_string(), None, LaunchAnswer::from_tower(made.effect.as_deref(), &made.say))
        } else {
            let room = room.ok_or_else(|| RadioError::gone("team"))?;
            let (radio, team, out) = self.chat_request(room, Some(computer), Some(start.tool), start.account, settings)?;
            // Register before queuing: a reply can come back before queue_as returns.
            self.shared.state.lock().unwrap().new_agents.launches.insert(out.id.clone(), LaunchAnswer::Waiting);
            (team, Some(radio.queue_as(out, Carry::Nothing)), LaunchAnswer::Waiting)
        };
        // Match the tower's 120-second ACP startup timeout so slow tools (like Antigravity) can finish booting.
        let left = Duration::from_secs(130).saturating_sub(began.elapsed());
        let mut state = self.shared.state.wait_for(&self.shared.moved, left, |s| {
            let Some(here) = s.computer(&station) else { return false };
            let got = request.as_ref().and_then(|id| s.new_agents.launches.get(id)).unwrap_or(&answer);
            !matches!(got, LaunchAnswer::Refused(_)) && got.listed(here, &team, &before).is_none()
        });
        let got = request.and_then(|id| state.new_agents.launches.remove(&id)).unwrap_or(answer);
        if let LaunchAnswer::Refused(reason) = got {
            return Err(RadioError::Told { reason });
        }
        Ok(state.computer(&station).and_then(|here| got.listed(here, &team, &before)).map(str::to_owned))
    }
}

impl Desk {
    fn chat_request(&self, room: String, computer: Option<String>, tool: Option<String>, account: Option<String>, settings: HashMap<String, String>) -> Result<(Arc<Radio>, String, Outgoing), RadioError> {
        let state = self.shared.state.lock().unwrap();
        let destination = match computer {
            Some(id) => {
                let station = state.computer(&StationId::new(id)).ok_or_else(|| RadioError::gone("computer"))?;
                station.agents.iter().find(|a| a.room == room).map(|a| (station.radio.clone(), a.team.clone(), a.group.clone()))
            }
            None => state.room(&room),
        };
        let (radio, team, name) = destination.ok_or_else(|| RadioError::gone("team"))?;
        drop(state);
        let tool = tool.filter(|t| !t.is_empty());
        let tool_name = tool.as_deref().map(|id| airband_core::catalog::current().tools.iter().find(|t| t.id == id).map_or_else(|| id.to_string(), |t| t.name.clone()));
        let shown = match tool_name {
            Some(tool) => format!("New {tool} chat in {name}"),
            None => format!("New chat in {name}"),
        };
        let launch = airband_core::radio::Launch { team: airband_core::ids::TeamId::new(team.as_str()), tool, model: None, effort: None, task: String::new(), settings: picked(settings), account: account.filter(|a| !a.is_empty()) };
        Ok((radio, team, Outgoing::of(shown).with_act(Some(&Act::Launch(launch)))))
    }
}

#[uniffi::export]
impl Desk {
    /// Make a new team, or start another chat in one, as [`Desk::new_team_set`] does, as one of the computer's
    /// accounts (`account` as for [`Desk::new_chat_on`]). The computer starts its first agent as that account,
    /// switching its tool to it first when it is not the one in use; an older one starts it as the one in use.
    /// Blocks: call it off the main thread.
    #[allow(clippy::too_many_arguments)]
    pub fn new_team_as(&self, computer: Option<String>, name: String, folder: String, make: bool, tool: Option<String>, account: Option<String>, settings: HashMap<String, String>) -> Result<String, RadioError> {
        self.new_team_with(computer, name, folder, make, tool, account, settings)
    }
}

/// A tool can start with its own login while account details are unavailable. Never
/// select a saved login by position: passing an account id can switch every session.
pub(crate) fn chat_starts(tools: &[ToolDefaults], accounts: &[airband_core::radio::Account]) -> Vec<DeskChatStart> {
    let catalog = airband_core::catalog::current();
    let mut seen = HashSet::new();
    let mut rows: Vec<_> = accounts.iter().filter(|a| a.live && seen.insert(&a.harness))
        .map(|a| start_row(&a.harness, tools, Some(a))).collect();
    for tool in tools {
        if tool.found && seen.insert(&tool.harness) {
            rows.push(start_row(&tool.harness, tools, None));
        }
    }
    rows.sort_by_key(|row| (catalog.tools.iter().position(|t| t.id == row.tool).unwrap_or(usize::MAX), row.tool.clone()));
    rows
}

fn start_row(harness: &str, tools: &[ToolDefaults], account: Option<&airband_core::radio::Account>) -> DeskChatStart {
    let catalog = airband_core::catalog::current();
    let entry = catalog.tools.iter().find(|t| t.id == harness);
    let name = tools.iter().find(|t| t.harness == harness).map(|t| t.name.clone())
        .or_else(|| entry.map(|t| t.name.clone())).unwrap_or_else(|| harness.to_string());
    DeskChatStart {
        id: format!("tool:{harness}"), tool: harness.to_string(), tool_name: name,
        maker: entry.map(|t| t.maker.clone()).unwrap_or_default(),
        account: account.map(|a| a.id.clone()), label: account.map(|a| a.label.clone()).unwrap_or_default(),
        live: account.is_some(),
    }
}

/// What he chose on the card, as a computer takes it: an empty choice passes nothing.
fn picked(settings: HashMap<String, String>) -> BTreeMap<String, Option<String>> {
    settings.into_iter().map(|(id, v)| (id, Some(v).filter(|v| !v.is_empty()))).collect()
}

/// One setting as an agent's own menu shows one ([`DeskSetting`]), with his default chosen.
fn as_menu(harness: &str, tool: &str, row: &DefaultRow, defaults: &AgentDefaults) -> DeskSetting {
    let value = defaults.value(harness, &row.id).filter(|v| row.choices.is_empty() || row.choices.iter().any(|c| c.id == *v));
    let unset = value.is_none();
    let shown = setting_shown(row, value);
    // nothing chosen: the tool opens with its own, which the computer says: named, as "Codex's default (Low)"
    let opens = row.opens_with.as_ref().and_then(|o| row.choices.iter().find(|c| c.id == *o)).map(|c| format!("{tool}\u{2019}s default ({})", c.name));
    let choices = shown.choices.into_iter().map(|c| DeskSettingChoice { name: if c.id == UNSET { opens.clone().unwrap_or(c.name) } else { c.name }, id: c.id, chosen: c.chosen, asks_first: c.asks_first }).collect();
    let now = if unset { opens.unwrap_or(shown.shown) } else { shown.shown };
    DeskSetting { id: shown.id, name: shown.name, now, choices, editable: true, note: None }
}

impl Desk {
    /// What one computer answers: `computer` as for [`Desk::agent_defaults`]; `room`, the team asked about.
    fn here_on(&self, computer: Option<String>, room: Option<&str>) -> Result<DefaultsHere, RadioError> {
        let (radio, station) = self.station_of(computer.map(StationId::new).as_ref())?;
        let (ask, epoch, rev) = {
            let state = self.shared.state.lock().unwrap();
            let first = room.and_then(|room| state.computers.iter().flat_map(|c| c.agents.iter().map(move |a| (c, a))).find(|(_, a)| a.room == room));
            let team = room.and_then(|room| state.computers.iter().find(|c| c.id() == station).and_then(|c| c.agents.iter().find(|a| a.room == room)).map(|a| airband_core::ids::TeamId::new(a.team.clone())));
            let ask = DefaultsAsk { defaults: state.defaults_now(), team, project: first.and_then(|(_, a)| a.team_key.clone()), name: first.map(|(_, a)| a.group.clone()) };
            let epoch = state.computers.iter().find(|c| c.id() == station).map_or(0, |c| c.epoch);
            (ask, epoch, state.intents.now.defaults.as_ref().map(|i| i.rev))
        };
        let here = radio.defaults(&ask)?;
        took(&self.shared, &station, epoch, rev, Reach::Done(here.clone()));
        Ok(here)
    }

    /// Make a default, stamped by this device, and tell every computer. `allowed`: he said yes to it.
    fn make_default(&self, harness: &str, setting: &str, value: Option<String>, allowed: bool) {
        let by = self.shared.device_id.get().cloned().unwrap_or_default();
        let now = airband_core::clock::now_ms();
        if allowed && let Some(v) = &value {
            let key = allowed_key(harness, setting, v);
            let (_, save) = self.shared.state.lock().unwrap().intents.change(|i| i.widest_allowed.insert(key));
            if let Some(lost) = save.write(self.shared.chooser.kind()) {
                self.shared.host.note(lost, NoteLevel::Error);
            }
        }
        self.want(|i| i.want_defaults(|d| d.set(harness, setting, value, &by, now)));
    }
}

/// The card, from what each computer answered: the computers that start the tool picked, the picked one (his
/// pick, else the one the team's agents are on, else the first), its tools, the tool (his pick, else its usual,
/// else its first), where it would work, and the tool's settings with his defaults in place. A default its
/// computer no longer lists is shown unset.
#[allow(clippy::too_many_arguments)]
fn card(room: &str, team: &str, here: Vec<(StationId, DefaultsHere)>, name_of: impl Fn(&StationId) -> String, team_on: &BTreeMap<StationId, String>, computer: Option<&str>, tool: Option<&str>, defaults: &AgentDefaults) -> DeskNewAgentCard {
    let words = DeskNewAgentWords::new();
    let starts = |h: &DefaultsHere, tool: &str| h.tools.iter().any(|t| t.harness == tool);
    let picked = here
        .iter()
        .find(|(s, h)| Some(s.as_str()) == computer && tool.is_none_or(|t| starts(h, t)))
        .or_else(|| here.iter().find(|(s, h)| team_on.contains_key(s) && tool.is_none_or(|t| starts(h, t))))
        .or_else(|| here.iter().find(|(_, h)| tool.is_none_or(|t| starts(h, t))));
    let tools_of = |h: &DefaultsHere, chosen: Option<&str>| h.tools.iter().map(|t| DeskCardTool { id: t.harness.clone(), name: t.name.clone(), chosen: chosen == Some(t.harness.as_str()) }).collect::<Vec<_>>();
    let tool_now = picked.and_then(|(_, h)| tool.filter(|t| starts(h, t)).map(String::from).or_else(|| h.usual.clone().filter(|u| starts(h, u))).or_else(|| h.tools.first().map(|t| t.harness.clone())));
    let computers = here
        .iter()
        .filter(|(_, h)| tool_now.as_deref().is_none_or(|t| starts(h, t)))
        .map(|(s, h)| DeskCardComputer { id: s.to_string(), name: name_of(s), chosen: picked.is_some_and(|(p, _)| p == s), tools: tools_of(h, None) })
        .collect();
    let Some((station, h)) = picked else {
        return DeskNewAgentCard { room: room.into(), team: team.into(), words, computers, computer: None, tools: Vec::new(), tool: None, folder: None, settings: Vec::new(), can_start: false, note: Some("Can\u{2019}t reach a computer that starts agents.".into()) };
    };
    let rows = tool_now.as_deref().and_then(|t| h.tools.iter().find(|x| x.harness == t));
    let settings = rows
        .map(|t| {
            t.settings
                .iter()
                .map(|r| {
                    let value = defaults.value(&t.harness, &r.id).filter(|v| r.choices.is_empty() || r.choices.iter().any(|c| c.id == *v));
                    setting_shown(r, value)
                })
                .collect()
        })
        .unwrap_or_default();
    let folder = h.folder.clone().map(|FolderGuess { path, shown, make, name }| DeskCardFolder { path, shown, make, name });
    let note = if tool_now.is_none() {
        Some(format!("{} has no coding tool airband can start.", name_of(station)))
    } else if folder.is_none() {
        Some("Choose a folder for it to work in.".into())
    } else {
        None
    };
    DeskNewAgentCard { room: room.into(), team: team.into(), words, computers, computer: Some(station.to_string()), tools: tools_of(h, tool_now.as_deref()), tool: tool_now, folder, settings, can_start: note.is_none(), note }
}

#[cfg(test)]
mod opens_with_tests {
    use super::*;
    use airband_core::settings::SettingChoice;

    /// Nothing chosen for a setting: the card names what the tool opens with, not the first choice and not a
    /// bare "Tool's default"; chosen, it shows the choice.
    #[test]
    fn a_setting_left_unset_names_what_the_tool_opens_with() {
        let choice = |id: &str, name: &str| SettingChoice { id: id.into(), name: name.into(), widest: false };
        let row = DefaultRow { id: "effort".into(), role: airband_core::settings::Role::Effort, name: "Effort".into(), choices: vec![choice("medium", "Medium"), choice("low", "Low")], opens_with: Some("low".into()) };
        let menu = as_menu("codex", "Codex", &row, &AgentDefaults::default());
        assert_eq!(menu.now, "Codex\u{2019}s default (Low)");
        assert!(!menu.choices.iter().any(|c| c.chosen && c.id != UNSET), "a choice is picked for him: {:?}", menu.choices);
        let mut defaults = AgentDefaults::default();
        assert!(defaults.set("codex", "effort", Some("medium".into()), "phone", 1));
        assert_eq!(as_menu("codex", "Codex", &row, &defaults).now, "Medium");
    }
}
