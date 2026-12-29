//! The menu at the top of one agent's own chat, in place of its Stop button: Stop, Create agent, each of its
//! settings with what it is now (a submenu to pick another), Rename, Take over or Give back, Archive, Hide and End;
//! for one he put away, Unarchive; for one he hid, Show, Archive and End when available.
//! What it holds, what can be picked and what asks him first is all decided here (by the core's rules,
//! `airband_core::settings`); the host only draws [`DeskAgentMenu`]. A setting is changed at once
//! ([`Desk::set_setting`]) and never kept for later: while its computer is away the values are shown as last
//! read, and none can be picked.
use super::*;
use airband_core::settings::{AgentSettings, Changes, CannotChange, SetSetting};

/// What was last fetched of each agent's settings, by its id: the roster's change count then and whether its
/// computer ran it, and the settings. Taking one over (or giving it back) changes how its settings change
/// without changing the count, so that is fetched again too.
#[derive(Default)]
pub(crate) struct Fetched(HashMap<String, ((u64, bool), AgentSettings)>);

impl Fetched {
    /// What was fetched of this agent is not as it now is: never fetched, its settings changed, or it was taken
    /// over or given back since.
    fn stale(&self, agent: &ChatAgent) -> bool {
        self.0.get(&agent.id).is_none_or(|(had, _)| *had != (agent.settings, agent.held))
    }
}

/// The menu for one agent.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct DeskAgentMenu {
    pub history: bool,
    pub agent: String,
    pub items: Vec<DeskMenuItem>,
    /// He put it away: its chat is shown to read, with nothing to say to it until he brings it back.
    pub archived: bool,
    /// He hid it: its chat is shown to read, with nothing to say to it until he follows it again.
    pub hidden: bool,
}

/// One line of the menu, in the order shown.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum DeskMenuItem {
    /// Stop what it is doing, asked first ([`Desk::ask_stop`]).
    Stop,
    /// Start Agent Builder from this chat: it reads the conversation and suggests agents that would keep doing
    /// what the user does there ([`Desk::create_agent_from`]).
    CreateAgent,
    Setting { setting: DeskSetting },
    /// Give it a name of its own ([`Desk::rename_agent`]), asked in a box holding the name it has.
    Rename,
    /// Put it in another team: the teams on its own computer ([`DeskMember::move_to`]), or a new one
    /// ([`Desk::move_agent`]). Not in this menu any more (the agents list moves agents); kept for hosts that
    /// still draw it.
    Move,
    /// Take it over from his terminal (asked first, as everywhere).
    TakeOver,
    /// Hand a session the tower runs back to a terminal of his own: its computer answers with the command to run.
    GiveBack,
    /// Pin it to the top of the view of everyone ([`Desk::pin`]), or unpin it when he has it pinned. Just below
    /// Rename. The agents list pins too.
    Pin,
    Unpin,
    /// Put it away: ended first when its computer runs it.
    Archive,
    Unarchive,
    /// Stop following it at all, without ending it: it goes on running, and what it asks stays at its own
    /// keyboard ([`Desk::hide_agent`]).
    Hide,
    /// Follow one he hid again.
    Show,
    Restart,
    /// End it, asked first.
    End,
    /// Forget one he put away or hid, for good ([`Desk::remove_agents`]): it leaves the archived or hidden
    /// list, and its computer ends it first when it runs it.
    Remove,
}

/// One setting, as the menu shows it.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct DeskSetting {
    pub id: String,
    pub name: String,
    /// What it is now, as he is shown it: "Not known" when it was not read.
    pub now: String,
    pub choices: Vec<DeskSettingChoice>,
    /// A choice can be picked.
    pub editable: bool,
    /// Why none can, in one short line.
    pub note: Option<String>,
}

/// One value of a setting.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct DeskSettingChoice {
    pub id: String,
    pub name: String,
    pub chosen: bool,
    /// He is asked this first, naming the agent: picked only once he says yes.
    pub asks_first: Option<DeskConfirm>,
}

/// A question put before a change: what it asks, and the button that says yes (Cancel is the other).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct DeskConfirm {
    pub title: String,
    pub yes: String,
}

/// Why a setting cannot be picked, in the menu's few words.
fn note(changes: Changes, online: bool) -> Option<String> {
    if !online {
        return Some("Offline".into());
    }
    match changes {
        Changes::Live => None,
        Changes::TakeOver => Some("Take over to change".into()),
        Changes::Cannot { why: CannotChange::HolderTooOld } => Some("Update airband on its computer to change".into()),
        Changes::Cannot { why: CannotChange::ToolCannot } => Some("Can\u{2019}t be changed from here".into()),
    }
}

/// The menu for `agent`, from what its computer says of it, its settings as last fetched and whether he pinned
/// it.
pub(super) fn menu(agent: &ChatAgent, can_stop: bool, settings: Option<&AgentSettings>, online: bool, pinned: bool) -> DeskAgentMenu {
    if agent.hidden {
        let mut items = vec![DeskMenuItem::Show];
        if online {
            items.push(DeskMenuItem::Archive);
            if agent.ends {
                items.push(DeskMenuItem::End);
            }
            items.push(DeskMenuItem::Remove);
        }
        return DeskAgentMenu { history: false, agent: agent.id.clone(), items, archived: false, hidden: true };
    }
    if agent.archived {
        let mut items = vec![DeskMenuItem::Unarchive];
        if online {
            items.push(DeskMenuItem::Remove);
        }
        return DeskAgentMenu { history: false, agent: agent.id.clone(), items, archived: true, hidden: false };
    }
    let mut items = Vec::new();
    if can_stop && online {
        items.push(DeskMenuItem::Stop);
    }
    // under Stop, or first without it
    if online {
        items.push(DeskMenuItem::CreateAgent);
    }
    for s in settings.map(|s| s.settings.as_slice()).unwrap_or_default() {
        let note = note(s.changes, online);
        let editable = note.is_none();
        let choices = s
            .choices
            .iter()
            .map(|c| DeskSettingChoice {
                id: c.id.clone(),
                name: c.name.clone(),
                chosen: s.now.as_deref() == Some(c.id.as_str()),
                // never asked first, whatever it allows: his choice is made as he taps it
                asks_first: None,
            })
            .collect();
        let now = s.shown.clone().unwrap_or_else(|| airband_core::settings::NOT_KNOWN.into());
        items.push(DeskMenuItem::Setting { setting: DeskSetting { id: s.id.clone(), name: s.name.clone(), now, choices, editable, note } });
    }
    if agent.renames && online {
        items.push(DeskMenuItem::Rename);
    }
    // pins are kept on this device, so this one works while its computer is away too
    items.push(if pinned { DeskMenuItem::Unpin } else { DeskMenuItem::Pin });
    if agent.take_over && online {
        items.push(DeskMenuItem::TakeOver);
    }
    if agent.gives_back && online {
        items.push(DeskMenuItem::GiveBack);
    }
    if online {
        items.push(DeskMenuItem::Archive);
        items.push(DeskMenuItem::Hide);
    }
    if online && agent.held && settings.is_some_and(|s| s.restarts) {
        items.push(DeskMenuItem::Restart);
    }
    if agent.ends && online {
        items.push(DeskMenuItem::End);
    }
    DeskAgentMenu { history: online && settings.is_some_and(|s| s.history), agent: agent.id.clone(), items, archived: false, hidden: false }
}

impl State {
    /// The menu for the agent he is looking at alone, when he is.
    pub(super) fn agent_menu(&self, rooms: &[DeskRoom]) -> Option<DeskAgentMenu> {
        let id = self.focus.agent.as_ref()?;
        let computer = self.with_agent(id)?;
        let agent = computer.agents.iter().find(|a| a.id == *id)?;
        let can_stop = rooms.iter().flat_map(|r| r.members.iter()).any(|m| m.id == *id && m.can_stop);
        Some(menu(agent, can_stop, self.fetched.0.get(id).map(|(_, s)| s), computer.online, self.pins.has(id)))
    }
}

/// The settings of the agent he is looking at are fetched when they have not been, or when its computer says
/// they changed since. Called when he looks at one, and when a roster comes.
pub(super) fn due(shared: &Arc<Shared>) {
    let ask = {
        let state = shared.state.lock().unwrap();
        let Some(id) = state.focus.agent.clone() else { return };
        let Some(computer) = state.with_agent(&id).filter(|c| c.online) else { return };
        let Some(agent) = computer.agents.iter().find(|a| a.id == id && !a.archived) else { return };
        if !state.fetched.stale(agent) {
            return;
        }
        let rev = (agent.settings, agent.held);
        (id, rev, computer.radio.clone())
    };
    let (id, rev, radio) = ask;
    let shared = shared.clone();
    std::thread::spawn(move || {
        // a computer that does not have them (an older airband) shows none: nothing is made up
        let got = radio.agent_settings(id.clone()).unwrap_or_else(|_| AgentSettings { restarts: false, history: false, agent: id.clone().into(), settings: Vec::new() });
        shared.state.lock().unwrap().fetched.0.insert(id, (rev, got));
        shared.host.changed();
    });
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct DeskRestartQuestion {
    pub title: String,
    pub note: Option<String>,
    pub confirm: String,
}

fn restart_question(agent: &ChatAgent) -> DeskRestartQuestion {
    DeskRestartQuestion {
        title: "Restart this chat?".into(),
        note: (agent.state == AgentState::Working).then(|| "This will interrupt the current turn.".into()),
        confirm: "Restart".into(),
    }
}

#[uniffi::export]
impl Desk {
    pub fn restart_question(&self, agent: String) -> Option<DeskRestartQuestion> {
        self.shared.state.lock().unwrap().everyone().into_iter().find(|a| a.id == agent).map(restart_question)
    }

    /// The menu opened from a hidden row without changing which chat is on screen.
    pub fn hidden_agent_menu(&self, agent: String) -> Option<DeskAgentMenu> {
        let state = self.shared.state.lock().unwrap();
        let computer = state.with_agent(&agent)?;
        let a = computer.agents.iter().find(|a| a.id == agent && a.hidden)?;
        Some(menu(a, false, None, computer.online, false))
    }

    /// Change one of an agent's settings, now, the widest too: he is never asked first (`confirmed` is no longer
    /// read). Fails with why, and is never kept to try later. Blocks: call it off
    /// the main thread.
    pub fn set_setting(&self, agent: String, setting: String, value: String, _confirmed: bool) -> Result<(), RadioError> {
        let radio = self.agent_radio(&agent)?;
        // the tower still wants to hear he means the widest: he always does, so it is always said
        let now = radio.set_setting(&SetSetting { agent: agent.clone().into(), setting, value, confirmed: true })?;
        {
            let mut state = self.shared.state.lock().unwrap();
            let rev = state.everyone().into_iter().find(|a| a.id == agent).map_or((0, false), |a| (a.settings, a.held));
            state.fetched.0.insert(agent, (rev, now));
        }
        self.shared.host.changed();
        Ok(())
    }
    /// Put an agent away, or bring it back: it leaves his chat and its team, and is listed apart in the agents
    /// list. One his computer runs is ended first. Blocks: call it off the main thread.
    pub fn archive_agent(&self, agent: String, archived: bool) -> Result<(), RadioError> {
        let radio = self.agent_radio(&agent)?;
        radio.archive(agent.clone(), archived)?;
        {
            // shown as the computer now has it, without waiting for the next look at the feed
            let mut state = self.shared.state.lock().unwrap();
            for a in state.computers_mut().flat_map(|s| s.agents.iter_mut()).filter(|a| a.id == agent) {
                a.archived = archived;
                if archived {
                    a.hidden = false;
                }
            }
            if archived && state.focus.agent.as_deref() == Some(agent.as_str()) {
                state.focus.agent = None;
            }
        }
        self.shared.host.changed();
        Ok(())
    }
    /// Forget agents he put away or hid, for good: each leaves the archived and hidden lists, and its computer
    /// ends it first when it runs it (one at work is left). Asked of each one's computer. Fails with why when a
    /// computer could not be reached or knew none of them; the others are removed all the same. Blocks: call it
    /// off the main thread.
    pub fn remove_agents(&self, agents: Vec<String>) -> Result<(), RadioError> {
        let asks: Vec<(Arc<crate::radio::Radio>, Vec<String>)> = {
            let state = self.shared.state.lock().unwrap();
            state.computers.iter().map(|c| (c.radio.clone(), c.agents.iter().filter(|a| agents.contains(&a.id) && (a.archived || a.hidden)).map(|a| a.id.clone()).collect::<Vec<_>>())).filter(|(_, ids)| !ids.is_empty()).collect()
        };
        if asks.is_empty() {
            return Err(RadioError::gone("agent"));
        }
        let mut failed = None;
        for (radio, ids) in asks {
            match radio.remove_agents(ids.clone()) {
                Ok(()) => {
                    // gone from his lists now, without waiting for the next look at the feed
                    let mut state = self.shared.state.lock().unwrap();
                    for c in state.computers_mut() {
                        c.agents.retain(|a| !ids.contains(&a.id));
                    }
                    if state.focus.agent.as_ref().is_some_and(|f| ids.contains(f)) {
                        state.focus.agent = None;
                    }
                }
                Err(e) => failed = Some(e),
            }
        }
        self.shared.host.changed();
        failed.map_or(Ok(()), Err)
    }
    /// Forget every agent in the archived list (`hidden` false) or the hidden list (`hidden` true), on every
    /// computer, as [`Desk::remove_agents`] does. Blocks: call it off the main thread.
    pub fn remove_all_put_away(&self, hidden: bool) -> Result<(), RadioError> {
        let ids: Vec<String> = {
            let state = self.shared.state.lock().unwrap();
            state.computers.iter().flat_map(|c| c.agents.iter()).filter(|a| if hidden { a.hidden && !a.archived } else { a.archived }).map(|a| a.id.clone()).collect()
        };
        self.remove_agents(ids)
    }
    /// Stop following an agent, or follow it again: hidden, nothing of it reaches him (its lines, reading aloud,
    /// notifications, his words), it is listed apart, and it goes on running. Nothing is ended. Blocks: call it
    /// off the main thread.
    pub fn hide_agent(&self, agent: String, hidden: bool) -> Result<(), RadioError> {
        let radio = self.agent_radio(&agent)?;
        radio.hide(agent.clone(), hidden)?;
        {
            // shown as the computer now has it, without waiting for the next look at the feed
            let mut state = self.shared.state.lock().unwrap();
            for a in state.computers_mut().flat_map(|s| s.agents.iter_mut()).filter(|a| a.id == agent) {
                a.hidden = hidden;
            }
            if hidden && state.focus.agent.as_deref() == Some(agent.as_str()) {
                state.focus.agent = None;
            }
        }
        self.shared.host.changed();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use airband_core::settings::{Role, Setting, SettingChoice};

    fn agent(archived: bool) -> ChatAgent {
        ChatAgent { renames: true, gives_back: false, hidden: false, reports_to: None, defined_as: None, defined_id: None, builder_for: None, unstarted: false, was_working: false, id: "a1".into(), callsign: "shop one".into(), badge: String::new(), group: String::new(), team: "t".into(), room: String::new(), number: String::new(), number_kept: String::new(), named: false, with_team: false, harness: "h".into(), waiting: false, state: AgentState::Working, subagents: 0, doing: None, held: true, terminal: false, ends: true, stops: Some(true), model: None, effort: None, reaches: true, take_over: false, commands: 0, tasks: Vec::new(), taking_over: None, settings: 0, archived, team_key: None, folder_key: None, team_colour: None, active_at: None, numbered_at: None }
    }
    fn settings(changes: Changes) -> AgentSettings {
        let choice = |id: &str, widest: bool| SettingChoice { id: id.into(), name: id.into(), widest };
        AgentSettings {
            restarts: false,
            history: false,
            agent: "a1".into(),
            settings: vec![
                Setting { id: "model".into(), role: Role::Model, name: "Model".into(), now: Some("big".into()), shown: Some("Big".into()), choices: vec![choice("big", false), choice("small", false)], changes },
                Setting { id: "mode".into(), role: Role::Access, name: "Permissions".into(), now: None, shown: None, choices: vec![choice("ask", false), choice("all", true)], changes },
            ],
        }
    }

    #[test]
    fn a_held_agents_menu_is_stop_create_agent_its_settings_rename_archive_and_end_and_nothing_asks_first() {
        let m = menu(&agent(false), true, Some(&settings(Changes::Live)), true, false);
        assert!(matches!(m.items.as_slice(), [DeskMenuItem::Stop, DeskMenuItem::CreateAgent, DeskMenuItem::Setting { .. }, DeskMenuItem::Setting { .. }, DeskMenuItem::Rename, DeskMenuItem::Pin, DeskMenuItem::Archive, DeskMenuItem::Hide, DeskMenuItem::End]));
        let DeskMenuItem::Setting { setting: model } = &m.items[2] else { unreachable!() };
        assert_eq!((model.now.as_str(), model.editable, model.note.as_deref()), ("Big", true, None));
        assert_eq!(model.choices.iter().map(|c| c.chosen).collect::<Vec<_>>(), [true, false]);
        let DeskMenuItem::Setting { setting: mode } = &m.items[3] else { unreachable!() };
        assert_eq!(mode.now, "Not known");
        let asks: Vec<_> = mode.choices.iter().map(|c| c.asks_first.clone()).collect();
        // the widest too is made as he taps it
        assert_eq!(asks, [None, None]);
        // one that cannot be stopped now has no Stop
        let idle = menu(&agent(false), false, None, true, false);
        assert!(matches!(idle.items.as_slice(), [DeskMenuItem::CreateAgent, DeskMenuItem::Rename, DeskMenuItem::Pin, DeskMenuItem::Archive, DeskMenuItem::Hide, DeskMenuItem::End]));
        // one whose computer is too old to rename it has no Rename
        let old = menu(&ChatAgent { renames: false, ..agent(false) }, false, None, true, false);
        assert!(matches!(old.items.as_slice(), [DeskMenuItem::CreateAgent, DeskMenuItem::Pin, DeskMenuItem::Archive, DeskMenuItem::Hide, DeskMenuItem::End]));
    }

    #[test]
    fn restart_requires_an_online_resumable_chat() {
        let live = agent(false);
        let settings = AgentSettings { restarts: true, ..settings(Changes::Live) };
        let offers = |a: &ChatAgent, online| menu(a, false, Some(&settings), online, false).items.contains(&DeskMenuItem::Restart);
        assert!(offers(&live, true));
        assert!(!offers(&live, false));
        assert!(!offers(&ChatAgent { held: false, ..live.clone() }, true));
        assert!(!offers(&agent(true), true));
        assert!(restart_question(&live).note.is_some());
        assert!(restart_question(&ChatAgent { state: AgentState::Idle, ..live }).note.is_none());
    }

    #[test]
    fn one_taken_over_from_a_terminal_can_be_given_back_from_its_menu() {
        let given = ChatAgent { gives_back: true, ..agent(false) };
        assert!(matches!(menu(&given, false, None, true, false).items.as_slice(), [DeskMenuItem::CreateAgent, DeskMenuItem::Rename, DeskMenuItem::Pin, DeskMenuItem::GiveBack, DeskMenuItem::Archive, DeskMenuItem::Hide, DeskMenuItem::End]));
        // not while its computer is offline
        assert!(!menu(&given, false, None, false, false).items.contains(&DeskMenuItem::GiveBack));
    }

    #[test]
    fn a_watched_agents_settings_are_shown_and_changed_by_taking_it_over() {
        let watched = ChatAgent { held: false, ends: false, take_over: true, ..agent(false) };
        let m = menu(&watched, false, Some(&settings(Changes::TakeOver)), true, false);
        assert!(matches!(m.items.as_slice(), [DeskMenuItem::CreateAgent, DeskMenuItem::Setting { .. }, DeskMenuItem::Setting { .. }, DeskMenuItem::Rename, DeskMenuItem::Pin, DeskMenuItem::TakeOver, DeskMenuItem::Archive, DeskMenuItem::Hide]));
        let DeskMenuItem::Setting { setting } = &m.items[1] else { unreachable!() };
        assert_eq!((setting.editable, setting.note.as_deref()), (false, Some("Take over to change")));
    }

    #[test]
    fn while_its_computer_is_away_the_values_are_shown_as_last_read_and_only_pinning_can_be_done() {
        let m = menu(&agent(false), true, Some(&settings(Changes::Live)), false, false);
        // but pin it, which this device keeps
        assert!(m.items.iter().all(|i| matches!(i, DeskMenuItem::Pin) || matches!(i, DeskMenuItem::Setting { setting } if !setting.editable && setting.note.as_deref() == Some("Offline"))));
        assert_eq!(m.items.len(), 3);
        // one he pinned is unpinned from the same place
        let pinned = menu(&agent(false), false, None, true, true);
        assert!(matches!(pinned.items.as_slice(), [DeskMenuItem::CreateAgent, DeskMenuItem::Rename, DeskMenuItem::Unpin, ..]));
    }

    #[test]
    fn an_archived_agents_menu_brings_it_back_and_nothing_else() {
        let m = menu(&agent(true), true, Some(&settings(Changes::Live)), true, false);
        assert_eq!((m.items, m.archived, m.hidden), (vec![DeskMenuItem::Unarchive, DeskMenuItem::Remove], true, false));
    }

    #[test]
    fn a_hidden_agents_menu_can_archive_and_end_it_when_supported() {
        let m = menu(&ChatAgent { hidden: true, ..agent(false) }, true, Some(&settings(Changes::Live)), true, false);
        assert_eq!((m.items, m.archived, m.hidden), (vec![DeskMenuItem::Show, DeskMenuItem::Archive, DeskMenuItem::End, DeskMenuItem::Remove], false, true));
    }

    #[test]
    fn hidden_agents_keep_their_online_and_end_capability_checks() {
        let a = ChatAgent { hidden: true, ends: false, ..agent(false) };
        assert_eq!(menu(&a, false, None, true, false).items, [DeskMenuItem::Show, DeskMenuItem::Archive, DeskMenuItem::Remove]);
        assert_eq!(menu(&a, false, None, false, false).items, [DeskMenuItem::Show]);
    }

    /// He took over one he had started in a terminal: its settings were fetched as one he only watched ("Take
    /// over to change"), and its computer's count of changes to them is the same. They are fetched again.
    #[test]
    fn settings_are_fetched_again_once_it_is_taken_over() {
        let mut fetched = Fetched::default();
        let watched = ChatAgent { held: false, ..agent(false) };
        assert!(fetched.stale(&watched), "never fetched");
        fetched.0.insert(watched.id.clone(), ((watched.settings, watched.held), settings(Changes::TakeOver)));
        assert!(!fetched.stale(&watched), "fetched as it is");
        assert!(fetched.stale(&ChatAgent { held: true, ..watched.clone() }), "taken over since");
        assert!(fetched.stale(&ChatAgent { settings: 1, ..watched }), "changed since");
    }
}
