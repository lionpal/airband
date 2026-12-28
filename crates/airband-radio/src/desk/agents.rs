//! What a host can do with an agent or a computer: start one, move it, stop it, end it, and the accounts it runs under.
use super::*;

impl State {
    /// The queue belongs to the computer even while the screen shows another chat.
    fn queued_for(&self, agent: &str, message: &str) -> Option<&Computer> {
        self.with_agent(agent).filter(|c| c.messages.iter().any(|m|
            m.id == message && m.his && m.queued && m.to_agents == [agent]
        ))
    }
}

#[uniffi::export]
impl Desk {
    /// The folders inside one of his on a computer, for choosing where a new team works. `computer` is its
    /// [`DeskComputer::id`], or nothing when he has only one; `under` is a folder's whole path, or empty for his
    /// home folder. Blocks: call it off the main thread.
    pub fn folders(&self, computer: Option<String>, under: String) -> Result<DeskFolders, RadioError> {
        let f = self.station_radio(computer.map(StationId::new).as_ref())?.folders(under)?;
        Ok(DeskFolders { path: f.path, shown: f.shown, up: f.up, folders: f.folders.into_iter().map(|f| DeskFolder { name: f.name, path: f.path }).collect(), team: f.team, has_team: f.has_team })
    }
    /// The folders the coding tools on a computer have had sessions in, newest first, then the teams there
    /// that no tool has a record of. `computer` is its [`DeskComputer::id`], or nothing when he has only one. Blocks: call it
    /// off the main thread.
    /// With them, the folder new projects are made in.
    pub fn recent_folders(&self, computer: Option<String>) -> Result<DeskRecents, RadioError> {
        let recent = self.station_radio(computer.map(StationId::new).as_ref())?.recent()?;
        // each tool by its name; one this phone's catalogue does not have is left out, never shown by its id
        let folders = recent.folders.into_iter().map(|r| DeskRecent { tools: r.tools.iter().filter_map(|t| crate::services::tool_name(t)).collect(), folder: r.folder, shown: r.shown, name: r.name, team: r.team.is_some(), at: r.at }).collect();
        Ok(DeskRecents { folders, projects: recent.projects, projects_shown: recent.projects_shown })
    }
    /// Make a new team on a computer, or start another agent in one that is there: its name as he wrote it,
    /// and the folder its agents work in (with `make`, the folder a new one called by that name is made in).
    /// Its first agent is started there with nothing to do yet. Blocks: call it off the main thread.
    /// `tool` is the coding tool its first agent is, by id; nothing is the computer's usual one.
    /// `computer` is its [`DeskComputer::id`], or nothing when he has only one. Answers with the team's room on
    /// his screen ([`DeskRoom::id`]).
    pub fn new_team(&self, computer: Option<String>, name: String, folder: String, make: bool, tool: Option<String>) -> Result<String, RadioError> {
        let (radio, station) = self.station_of(computer.map(StationId::new).as_ref())?;
        let room = room_id(&station, &radio.new_project(name, folder, make, tool.filter(|t| !t.is_empty()))?);
        // he is shown the team at once, and it stays open, empty, until its first agent shows up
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
    /// Start a new agent in a team: `room` is the room on his screen, as [`DeskRoom::id`] gives it. It is
    /// started with nothing to do yet and shows up at once, waiting for his first word. Err for a room no
    /// computer has now.
    /// `tool` is the coding tool it is, by id, with what to call that tool; nothing is the computer's usual one.
    pub fn new_agent(&self, room: String, tool: Option<CodingTool>) -> Result<(), RadioError> {
        let (radio, team, name) = self.shared.state.lock().unwrap().room(&room).ok_or_else(|| RadioError::gone("team"))?;
        // sent as what it is; the words are only what the chat shows for it
        let shown = match &tool {
            Some(tool) => format!("New {} chat in {name}", tool.name),
            None => format!("New chat in {name}"),
        };
        let launch = airband_core::radio::Launch { team: airband_core::ids::TeamId::new(team), tool: tool.map(|t| t.id), model: None, effort: None, task: String::new(), settings: Default::default(), account: None };
        radio.queue_as(Outgoing::of(shown).with_act(Some(&Act::Launch(launch))), Carry::Nothing);
        Ok(())
    }
    /// Every paired computer's accounts, in the order the computers were paired. A computer that cannot be
    /// reached, or whose airband is too old, comes back with a note and no accounts. Blocks: call it off the
    /// main thread.
    pub fn accounts(&self, fresh: bool) -> Vec<StationAccounts> {
        // a computer is always headed by a name: its own, or until it has said one what the desk calls it
        let radios = self.shared.state.lock().unwrap().named_radios();
        // one after another, not all at once: two computers on the same account asking its provider in the same
        // moment is how one of them gets refused
        let told: Vec<(DeskComputer, Result<airband_core::radio::Accounts, RadioError>)> = radios.into_iter().map(|(computer, radio)| { let got = radio.accounts(fresh, false); (computer, got) }).collect();
        let answered: Vec<(DeskComputer, airband_core::radio::Accounts)> = told.iter().filter_map(|(c, got)| got.as_ref().ok().map(|a| (c.clone(), a.clone()))).collect();
        let mut filled = StationAccounts::across(&answered).into_iter();
        told.into_iter()
            .map(|(computer, got)| match got {
                Ok(_) => filled.next().expect("one for each that answered"),
                Err(e) => StationAccounts {
                    station: computer.id,
                    name: computer.name,
                    accounts: Vec::new(),
                    note: Some(e.said()),
                    checked_at: 0,
                },
            })
            .collect()
    }
    /// Read one computer without waiting for the others. For the first look, ask only for local
    /// names and any cached usage. A zero check time means the allowances still need to be read.
    pub fn computer_accounts(&self, station: String, names_only: bool, fresh: bool) -> Result<StationAccounts, RadioError> {
        let (computer, radio) = self.shared.state.lock().unwrap().named_radios().into_iter()
            .find(|(computer, _)| computer.id == station).ok_or_else(|| crate::choices::told(UNPAIRED))?;
        let answer = radio.accounts(fresh, names_only)?;
        let mut state = self.shared.state.lock().unwrap();
        let Some(here) = state.computers_mut().find(|c| Arc::ptr_eq(&c.radio, &radio)) else {
            return Err(crate::choices::told(UNPAIRED));
        };
        if answer.checked_at > 0 {
            here.account_usage = Some((std::time::Instant::now(), answer.clone()));
        }
        // Use allowances another computer already answered, without making the open page wait for it.
        let mut answers = vec![(computer, answer)];
        for other in state.computers.iter().filter(|c| !Arc::ptr_eq(&c.radio, &radio)) {
            if let Some((_, cached)) = other.account_usage.as_ref().filter(|(at, _)| at.elapsed() < Duration::from_secs(300)) {
                answers.push((state.shown(other), cached.clone()));
            }
        }
        Ok(StationAccounts::across(&answers).remove(0))
    }
    /// Move one computer's sessions to another of its accounts. `station`, `harness` and `id` are as
    /// [`Desk::accounts`] gave them. Blocks: call it off the main thread.
    pub fn use_account(&self, station: String, harness: String, id: String) -> Result<StationAccounts, RadioError> {
        let radio = self.station_radio(Some(&StationId::new(station.as_str())))?;
        let computer = self.shared.state.lock().unwrap().named_radios().into_iter().map(|(c, _)| c).find(|c| c.id == station).ok_or_else(|| crate::choices::told(UNPAIRED))?;
        radio.use_account(&computer, harness, id)
    }
    /// Whether the chats open in his terminals on a computer come back, run by airband, after it restarts: with
    /// `on` it is set, with nothing only read. Answers how it is now. Err from a computer too old to say, whose
    /// switch is then not shown. Blocks: call it off the main thread.
    pub fn terminal_chats_come_back(&self, station: String, on: Option<bool>) -> Result<bool, RadioError> {
        self.station_radio(Some(&StationId::new(station.as_str())))?.resume(on)
    }
    /// Put an agent in another team: a room on screen with that agent's computer ([`DeskRoom::id`]), or a new
    /// team of the name he gave. `agent` is its id. The list shows it there at once. Blocks: call it off the
    /// main thread.
    /// Wherever it goes, every agent opened in its folder, on every computer of his, goes there too, now and
    /// later, unless he placed it himself: his computers are told as they are told his other choices. One whose
    /// computer is older than that moves only there.
    pub fn move_agent(&self, agent: String, to: DeskTeamPick) -> Result<(), RadioError> {
        let radio = self.agent_radio(&agent)?;
        let id = airband_core::ids::AgentId::new(agent.as_str());
        let pick = match to {
            DeskTeamPick::Room { room } => {
                let state = self.shared.state.lock().unwrap();
                state.room(&room).ok_or(crate::choices::told(NO_TEAM))?;
                let computer = state.with_agent(&agent);
                // the room's team on the agent's own computer, by its id there
                let here = computer.and_then(|c| c.agents.iter().find(|a| a.room == room)).map(|a| a.team.clone());
                let room_key = state.computers.iter().flat_map(|c| c.agents.iter()).find(|a| a.room == room).and_then(|a| a.team_key.clone());
                let folder_key = state.everyone().into_iter().find(|a| a.id == agent).and_then(|a| a.folder_key.clone());
                match (here, room_key, folder_key) {
                    (Some(team), _, _) => airband_core::radio::TeamPick::Team { id: airband_core::ids::TeamId::new(team) },
                    // a team of a project only his other computers have yet: its own computer makes it, told with
                    // his other choices, now or when it is reached
                    (None, Some(to), Some(from)) => {
                        drop(state);
                        self.want(|i| i.want_team_move(from, to, Some(id)));
                        return Ok(());
                    }
                    (None, ..) => {
                        let callsign = state.everyone().into_iter().find(|a| a.id == agent).map(|a| a.callsign.clone()).unwrap_or_default();
                        let computer = computer.map(|c| state.computer_name(&c.id())).unwrap_or_default();
                        return Err(crate::choices::told(super::view::moves_only_on(&callsign, &computer)));
                    }
                }
            }
            DeskTeamPick::New { name } => airband_core::radio::TeamPick::New { name },
        };
        let folder_key = self.shared.state.lock().unwrap().everyone().into_iter().find(|a| a.id == agent).and_then(|a| a.folder_key.clone());
        let now = radio.move_agent(agent.clone(), pick)?;
        // where it went, for every agent opened in its folder on every computer
        if let (Some(from), Some(to)) = (folder_key, now.team_key.clone()) {
            self.want(|i| i.want_team_move(from, to, Some(id)));
        }
        {
            // shown as the tower now has it, without waiting for the next look at the feed
            let mut state = self.shared.state.lock().unwrap();
            for s in state.computers_mut().filter(|s| s.agents.iter().any(|a| a.id == agent)) {
                for a in s.agents.iter_mut().filter(|a| a.id == agent) {
                    a.call(now.callsign.clone());
                    a.team = now.team.to_string();
                    if now.team_key.is_some() {
                        a.team_key = now.team_key.clone();
                    }
                }
                s.settle_rooms();
            }
            state.name_everyone();
        }
        self.shared.host.changed();
        Ok(())
    }
    /// Rename one of his teams: `room` is its room on his screen ([`DeskRoom::id`]). Only what it is called
    /// changes: its agents, its room and its colour stay. Answers with the name it now has. Blocks: call it
    /// off the main thread.
    /// A team of a project his other computers have too is called that on every one of them: they are told as
    /// they are told his other choices, now or when each is reached.
    pub fn rename_team(&self, room: String, to: String) -> Result<String, RadioError> {
        let ((radio, team, _), key) = {
            let state = self.shared.state.lock().unwrap();
            let key = state.computers.iter().flat_map(|c| c.agents.iter()).find(|a| a.room == room).and_then(|a| a.team_key.clone());
            (state.room(&room).ok_or(crate::choices::told(NO_TEAM))?, key)
        };
        let now = radio.rename_team(team, to)?;
        if let Some(key) = key {
            let name = now.clone();
            self.want(|i| i.want_team_name(key, name));
        }
        {
            // shown as the tower now has it, without waiting for the next look at the feed
            let mut state = self.shared.state.lock().unwrap();
            for a in state.computers_mut().flat_map(|s| s.agents.iter_mut()).filter(|a| a.room == room) {
                a.call(airband_core::routing::Callsign { project: now.clone(), ..a.parts() });
            }
            state.name_everyone();
        }
        self.shared.host.changed();
        Ok(now)
    }
    /// Give an agent a name of its own: what follows its team's name, as he typed it, with the team's name in
    /// front or without. Its computer decides what it is called and refuses a name another agent of his has,
    /// saying so. Answers with what it is called now, as the chat shows it. Blocks: call it off the main thread.
    pub fn rename_agent(&self, agent: String, to: String) -> Result<String, RadioError> {
        let radio = self.agent_radio(&agent)?;
        let now = radio.rename_agent(agent.clone(), to)?;
        let shown = now.shown();
        {
            // shown as the tower now has it, without waiting for the next look at the feed
            let mut state = self.shared.state.lock().unwrap();
            for a in state.computers_mut().flat_map(|s| s.agents.iter_mut()).filter(|a| a.id == agent) {
                a.call(now.clone());
            }
            state.name_everyone();
        }
        self.shared.host.changed();
        Ok(shown)
    }
    /// He asked to stop what an agent is doing: he is asked first, naming it and its computer
    /// ([`DeskView::stopping`]). Wherever he asked from (the top of its chat, the agents list), the asking is
    /// the same.
    pub fn ask_stop(&self, agent: String) {
        self.shared.state.lock().unwrap().stopping = Some(agent);
        self.shared.host.changed();
    }
    /// He did not mean it: nothing is stopped.
    pub fn cancel_stop(&self) {
        self.shared.state.lock().unwrap().stopping = None;
        self.shared.host.changed();
    }
    /// He said yes: what the agent he was asked about is doing stops now, when there is still something to
    /// stop. One that stopped working meanwhile is left as it is. What he said to it meanwhile it then reads
    /// together. Blocks: call it off the main thread.
    pub fn confirm_stop(&self) -> Result<(), RadioError> {
        let agent = self.shared.state.lock().unwrap().stopping.take();
        self.shared.host.changed();
        match agent {
            Some(agent) => self.stop_agent(agent),
            None => Ok(()),
        }
    }
    /// Restart a held chat to pick up tool updates. The caller confirms first. Its page stays open while it is
    /// off the roster between its old process and its new one.
    pub fn restart_agent(&self, agent: String) -> Result<(), RadioError> {
        let radio = self.agent_radio(&agent)?;
        self.shared.state.lock().unwrap().restarting.insert(agent.clone(), (std::time::Instant::now(), false));
        let done = radio.restart_agent(agent.clone());
        if done.is_err() {
            self.shared.state.lock().unwrap().restarting.remove(&agent);
        }
        done
    }

    /// Interrupt the selected agent's turn immediately. Blocks off the UI thread.
    pub fn stop_agent(&self, agent: String) -> Result<(), RadioError> {
        let radio = {
            let state = self.shared.state.lock().unwrap();
            let can = state.everyone().into_iter().any(|a| a.id == agent && a.stops == Some(true));
            state.radio_with_agent(&agent).filter(|_| can)
        };
        match radio {
            Some(radio) => radio.stop_agent(agent, None),
            // it finished, or left, before the request: nothing to stop
            None => Ok(()),
        }
    }
    /// Send now stops a turn only for a message still waiting for that agent. The feed can arrive
    /// before or after the reply. Wait off the UI thread for both, bounded in case the feed went away: a
    /// message still waiting then is not one that failed, and he is told the stop was taken.
    pub fn send_queued_now(&self, agent: String, message_id: String) -> Result<(), RadioError> {
        let radio = {
            let state = self.shared.state.lock().unwrap();
            let Some(c) = state.queued_for(&agent, &message_id) else { return Ok(()) };
            // said, not passed over in silence: the button did nothing and he could not tell why
            if !c.agents.iter().any(|a| a.id == agent && a.stops == Some(true)) {
                return Err(crate::choices::told("This agent can't be stopped in the middle of a turn. Your message goes when it finishes."));
            }
            c.radio.clone()
        };
        let result = radio.stop_agent(agent.clone(), Some(message_id.clone()));
        let state = self.shared.state.wait_for(&self.shared.moved, std::time::Duration::from_secs(8), |s| {
            result.is_ok() && s.queued_for(&agent, &message_id).is_some()
        });
        if state.queued_for(&agent, &message_id).is_some() {
            result?;
            // its computer took it: the agent reads it once the step it is on is over (or once it has stopped,
            // where its tool reads nothing within a turn), and nothing is to be sent again
            return Err(crate::choices::told("Sent. The agent reads it after the step it's on. No need to send it again."));
        }
        Ok(())
    }

    /// The recent conversation points its computer can restore. Blocks off the UI thread.
    pub fn conversation_history(&self, agent: String) -> Result<airband_core::history::ConversationHistory, RadioError> {
        self.agent_radio(&agent)?.conversation_history(agent)
    }

    pub fn continue_from(&self, agent: String, revision: String, point: String, action: airband_core::history::HistoryAction) -> Result<String, RadioError> {
        self.agent_radio(&agent)?.continue_from(airband_core::history::ContinueFrom { agent: agent.into(), revision, point, action })
    }

    /// Give an agent its computer runs back to a terminal of his own: its computer ends its copy once it is
    /// between turns, and answers with what carries the same session on in a terminal, for him to copy.
    /// Blocks: call it off the main thread.
    pub fn give_back(&self, agent: String) -> Result<DeskGivenBack, RadioError> {
        let radio = self.agent_radio(&agent)?;
        let given = radio.give_back(agent)?;
        Ok(DeskGivenBack { command: terminal_line(&given.cwd, &given.argv), cwd: given.cwd, argv: given.argv })
    }
    /// Move an agent to another of his computers (one of [`DeskMember::move_to_computers`], by its id): that
    /// computer asks the agent's own for its session, and the work in its folder too when `workspace`, carries it
    /// on, and only then is it ended where it was. Answered once that computer has asked: "Moved here from …", or
    /// why it stayed, then comes in the agent's chat. Blocks: call it off the main thread.
    pub fn move_to_computer(&self, agent: String, computer: String, workspace: bool) -> Result<(), RadioError> {
        let (from, agent_there) = {
            let state = self.shared.state.lock().unwrap();
            let on = state.with_agent(&agent).ok_or_else(|| RadioError::gone("agent"))?;
            if on.id().as_str() == computer {
                return Err(crate::choices::told("It's on that computer already."));
            }
            (state.computer_name(&on.id()), agent.clone())
        };
        let radio = self.station_radio(Some(&StationId::new(computer)))?;
        radio.move_here(&airband_core::peer::local::Move { from: airband_core::peer::Address { computer: from, agent: agent_there }, workspace, into: None })
    }
    /// End an agent its computer runs itself: it finishes and leaves the radio. Blocks: call it off the main thread.
    pub fn end_agent(&self, agent: String) -> Result<(), RadioError> {
        let radio = self.agent_radio(&agent)?;
        radio.end_agent(agent)
    }
    /// Let a question go without answering it: it stops waiting on him, here at once and on its computer. When
    /// its computer does not let it go, it waits on him here again. Blocks: call it off the main thread.
    pub fn dismiss(&self, message_id: String) -> Result<(), RadioError> {
        let radio = self.radio_of(&message_id).ok_or_else(|| RadioError::gone("message"))?;
        let hid = {
            let mut state = self.shared.state.lock().unwrap();
            state.answered_picked(&message_id);
            if !state.answered.insert(message_id.clone()) {
                return Ok(());
            }
            true
        };
        self.shared.host.changed();
        let done = radio.dismiss(message_id.clone());
        // his computer did not let it go: it still waits on him, and is shown again
        if done.is_err() && hid {
            self.shared.state.lock().unwrap().answered.remove(&message_id);
            self.shared.host.changed();
        }
        done
    }
}

/// An agent given back to a terminal of his: what carries its session on there.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct DeskGivenBack {
    /// The folder it runs in, and the command, word by word, as his computer said them.
    pub cwd: String,
    pub argv: Vec<String>,
    /// The two as one line to paste into a terminal: into the folder, then the command, each word quoted
    /// for the shell where it has to be.
    pub command: String,
}

/// `cd` into `cwd`, then `argv`, as one line a POSIX shell reads back as exactly these words.
fn terminal_line(cwd: &str, argv: &[String]) -> String {
    let word = |w: &str| {
        let plain = !w.is_empty() && w.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_./=:@%+,".contains(&b));
        if plain { w.to_string() } else { format!("'{}'", w.replace('\'', "'\\''")) }
    };
    let command: Vec<String> = argv.iter().map(|w| word(w)).collect();
    format!("cd {} && {}", word(cwd), command.join(" "))
}

#[cfg(test)]
mod give_back_tests {
    #[test]
    fn the_line_to_paste_reads_back_as_the_same_words() {
        let argv = ["claude", "--resume", "abc-123", "--permission-mode", "acceptEdits", "it's here"].map(String::from);
        assert_eq!(super::terminal_line("/Users/x/My Projects/shop", &argv), "cd '/Users/x/My Projects/shop' && claude --resume abc-123 --permission-mode acceptEdits 'it'\\''s here'");
        assert_eq!(super::terminal_line("/srv/a", &["a".into(), String::new()]), "cd /srv/a && a ''");
    }
}
