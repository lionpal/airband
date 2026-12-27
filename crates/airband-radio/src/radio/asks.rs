//! The radio's plain requests to its computer: one request each, answered or refused, for the desk and the
//! command line. Nothing here keeps state.
use super::*;

impl Radio {
    /// A request whose answer is nothing but that it was done.
    fn done<E: wire::Endpoint<Query = Nothing, Answer = wire::Done>>(&self, body: &E::Body) -> Result<(), RadioError> {
        self.link.call::<E>(None, &Nothing {}, body)?;
        Ok(())
    }

    /// The rest of a message: the fuller spoken version, or with `full` exactly what the agent wrote.
    pub(crate) fn more(&self, id: String, full: bool) -> Result<String, RadioError> {
        let form = Some(if full { airband_core::radio::Form::Full } else { airband_core::radio::Form::Detail });
        Ok(self.link.call::<at::Message>(Some(&id), &wire::MessageQuery { form, part: None }, &Nothing {})?.text)
    }

    /// A conversation between agents on his computers, as much of it as this computer was part of. Blocks:
    /// call it off the main thread.
    pub(crate) fn thread(&self, id: &str) -> Result<airband_core::radio::PeerThread, RadioError> {
        Ok(self.link.call::<at::Thread>(Some(id), &Nothing {}, &Nothing {})?)
    }

    /// The accounts the agents on this computer can run under, and how much of each is used. `fresh` asks the
    /// tower to check again now. Blocks: call it off the main thread.
    pub(crate) fn accounts(&self, fresh: bool, names_only: bool) -> Result<airband_core::radio::Accounts, RadioError> {
        Ok(self.link.call::<at::Accounts>(None, &wire::AccountsQuery { fresh, names_only }, &Nothing {})?)
    }

    /// None means this tower predates account discovery. An empty list is authoritative.
    pub(crate) fn start_accounts(&self) -> Result<Option<airband_core::radio::Accounts>, RadioError> {
        match self.link.call::<at::Accounts>(None, &wire::AccountsQuery { fresh: false, names_only: true }, &Nothing {}) {
            Ok(answer) => Ok(Some(answer)),
            Err(crate::link::LinkError::Trouble(404)) => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    /// Move this computer's sessions of one harness to another account. Returns how things stand afterwards.
    /// Blocks: call it off the main thread.
    pub(crate) fn use_account(&self, computer: &crate::DeskComputer, harness: String, id: String) -> Result<StationAccounts, RadioError> {
        Ok(StationAccounts::from(computer, self.link.call::<at::UseAccount>(None, &Nothing {}, &airband_core::radio::UseAccount { harness, id })?))
    }

    /// Whether the chats in his terminals on this computer come back after it restarts: set it with `on`, or with
    /// nothing only read it. Blocks: call it off the main thread.
    pub(crate) fn resume(&self, on: Option<bool>) -> Result<bool, RadioError> {
        Ok(self.link.call::<at::Resume>(None, &Nothing {}, &airband_core::radio::ResumeChats { on })?.on)
    }

    /// Put an agent in another team: one that exists, or a new one of that name. Returns what the agent is
    /// called now and the team it is in. Blocks: call it off the main thread.
    pub(crate) fn move_agent(&self, agent: String, to: airband_core::radio::TeamPick) -> Result<airband_core::radio::Moved, RadioError> {
        Ok(self.link.call::<at::Team>(None, &Nothing {}, &airband_core::radio::MoveAgent { agent: agent.into(), to })?)
    }

    /// Stop what an agent the tower runs is doing, now. Blocks: call it off the main thread.
    pub(crate) fn restart_agent(&self, agent: String) -> Result<(), RadioError> {
        self.done::<at::Restart>(&airband_core::radio::StopAgent { agent: agent.into(), queued: None })
    }

    pub(crate) fn stop_agent(&self, agent: String, queued: Option<String>) -> Result<(), RadioError> {
        self.done::<at::Stop>(&airband_core::radio::StopAgent { agent: agent.into(), queued: queued.map(Into::into) })
    }
    /// End an agent the tower runs. Blocks: call it off the main thread.
    pub(crate) fn end_agent(&self, agent: String) -> Result<(), RadioError> {
        self.done::<at::End>(&airband_core::radio::EndAgent { agent: agent.into() })
    }
    /// Tell this computer which names his other computers' agents go by. Blocks.
    pub(crate) fn taken(&self, taken: &airband_core::radio::Taken) -> bool {
        self.done::<at::Taken>(taken).is_ok()
    }

    /// Tell the tower his choices about his teams, whole (`POST /v1/radio/teams`). A computer too old to have the
    /// route says so (not found), and is not asked again until they change.
    pub(crate) fn team_choices(&self, choices: &airband_core::radio::TeamChoices) -> Result<(), RadioError> {
        self.done::<at::Teams>(choices)
    }
    /// Let a question go without answering it. Blocks: call it off the main thread.
    pub(crate) fn dismiss(&self, message: String) -> Result<(), RadioError> {
        self.done::<at::Dismiss>(&airband_core::radio::Dismiss { message: message.into() })
    }
    /// Choose what reads for this tower. Blocks while the tower tries it with a real call.
    pub(crate) fn set_reads(&self, wanted: &airband_core::radio::SetReads) -> Result<(), RadioError> {
        self.link.call::<at::Reads>(None, &Nothing {}, wanted)?;
        Ok(())
    }

    /// What this computer can read with, and what it reads with now, by its own account. Blocks.
    pub(crate) fn reads_offered(&self) -> Result<airband_core::radio::ReadsOffered, RadioError> {
        Ok(self.link.call::<at::ReadsOffered>(None, &Nothing {}, &Nothing {})?)
    }

    /// Rename one of his teams on this computer. Answers with the name it now has. Blocks.
    pub(crate) fn rename_team(&self, team: String, to: String) -> Result<String, RadioError> {
        Ok(self.link.call::<at::RenameTeam>(None, &Nothing {}, &airband_core::radio::RenameTeam { team: airband_core::ids::TeamId::new(team), to })?.team)
    }
    /// Choose the colour of one of his teams on this computer, for every radio. Blocks.
    pub(crate) fn recolour_team(&self, team: String, colour: u8) -> Result<(), RadioError> {
        self.link.call::<at::RecolourTeam>(None, &Nothing {}, &airband_core::radio::RecolourTeam { team: airband_core::ids::TeamId::new(team), colour })?;
        Ok(())
    }
    /// Read one team's org and communication policy. Blocks.
    pub(crate) fn team_org(&self, team: String) -> Result<airband_core::org::TeamOrg, RadioError> {
        Ok(self.link.call::<at::TeamOrg>(None, &airband_core::org::TeamOrgQuery { team }, &Nothing {})?)
    }
    /// Save one team's org and communication policy. Blocks.
    pub(crate) fn save_team_org(&self, org: airband_core::org::TeamOrg) -> Result<(), RadioError> {
        self.link.call::<at::SetTeamOrg>(None, &Nothing {}, &org)?;
        Ok(())
    }
    /// Give one of the agents on this computer a name of its own. Answers with what it is called now. Blocks.
    pub(crate) fn rename_agent(&self, agent: String, to: String) -> Result<airband_core::routing::Callsign, RadioError> {
        Ok(self.link.call::<at::RenameAgent>(None, &Nothing {}, &airband_core::radio::RenameAgent { agent: agent.into(), to })?.callsign)
    }
    /// The folders inside one of his on this computer. Blocks.
    pub(crate) fn folders(&self, under: String) -> Result<airband_core::radio::Folders, RadioError> {
        Ok(self.link.call::<at::Folders>(None, &Nothing {}, &airband_core::radio::FoldersAsk { under })?)
    }
    pub(crate) fn conversation_history(&self, agent: String) -> Result<airband_core::history::ConversationHistory, RadioError> {
        Ok(self.link.call::<at::ConversationHistory>(None, &airband_core::commands::CommandsQuery { agent: agent.into() }, &Nothing {})?)
    }
    pub(crate) fn continue_from(&self, ask: airband_core::history::ContinueFrom) -> Result<String, RadioError> {
        Ok(self.link.call::<at::ContinueFrom>(None, &Nothing {}, &ask)?.agent.into_string())
    }
    /// The commands and skills an agent's tool takes, each with whether it runs from here. Blocks.
    pub(crate) fn commands(&self, agent: String) -> Result<airband_core::commands::Commands, RadioError> {
        Ok(self.link.call::<at::Commands>(None, &airband_core::commands::CommandsQuery { agent: agent.into() }, &Nothing {})?)
    }
    /// An agent's own settings, as its computer reads them. Blocks.
    pub(crate) fn agent_settings(&self, agent: String) -> Result<airband_core::settings::AgentSettings, RadioError> {
        Ok(self.link.call::<at::Settings>(None, &airband_core::settings::SettingsQuery { agent: agent.into() }, &Nothing {})?)
    }
    /// Change one of an agent's settings, now. Answers with all of them as they now are. Blocks.
    pub(crate) fn set_setting(&self, ask: &airband_core::settings::SetSetting) -> Result<airband_core::settings::AgentSettings, RadioError> {
        Ok(self.link.call::<at::SetSetting>(None, &Nothing {}, ask)?)
    }
    /// Put an agent away, or bring it back. Blocks.
    pub(crate) fn archive(&self, agent: String, archived: bool) -> Result<(), RadioError> {
        self.done::<at::Archive>(&airband_core::radio::ArchiveAgent { agent: agent.into(), archived })
    }
    /// Stop following an agent, or follow it again (`POST hide`).
    pub(crate) fn hide(&self, agent: String, hidden: bool) -> Result<(), RadioError> {
        self.done::<at::Hide>(&airband_core::radio::HideAgent { agent: agent.into(), hidden })
    }
    /// Forget agents he put away or hid, for good (`POST remove`). Blocks.
    pub(crate) fn remove_agents(&self, agents: Vec<String>) -> Result<(), RadioError> {
        self.done::<at::Remove>(&airband_core::radio::RemoveAgents { agents: agents.into_iter().map(Into::into).collect() })
    }
    /// The folders the coding tools on this computer have had sessions in, newest first. Blocks.
    pub(crate) fn recent(&self) -> Result<airband_core::radio::Recent, RadioError> {
        Ok(self.link.call::<at::Recent>(None, &Nothing {}, &Nothing {})?)
    }
    /// Make a new team on this computer, or start another agent in one that is there. Blocks.
    /// Answers with the team's id on the computer.
    pub(crate) fn new_project(&self, name: String, folder: String, make: bool, tool: Option<String>) -> Result<String, RadioError> {
        Ok(self.link.call::<at::Project>(None, &Nothing {}, &airband_core::radio::NewProject { name, folder, make, tool, settings: Default::default(), account: None })?.id.into_string())
    }

    /// Take back something he said that is still waiting its turn. Blocks: call it off the main thread.
    pub(crate) fn unsend(&self, message: String) -> Result<(), RadioError> {
        self.done::<at::Unsend>(&airband_core::radio::Unsend { message: message.into() })
    }

    /// Have the tower take over an agent he started in a terminal: that session ends there and carries on in a
    /// process the tower holds. Blocks: call it off the main thread. Ok says whether it is only under way, with
    /// how it ends to come on the roster; a tower from before that answered once it was done.
    pub(crate) fn take_over(&self, agent: String) -> Result<airband_core::radio::TakeOverAnswer, RadioError> {
        Ok(self.link.call::<at::TakeOver>(None, &Nothing {}, &airband_core::radio::TakeOver { agent: agent.into() })?)
    }

    /// Have the tower give an agent it runs back to a terminal of his own: what carries the session on there.
    /// Blocks: call it off the main thread.
    pub(crate) fn give_back(&self, agent: String) -> Result<airband_core::radio::GivenBack, RadioError> {
        Ok(self.link.call::<at::GiveBack>(None, &Nothing {}, &airband_core::radio::GiveBack { agent: agent.into() })?)
    }

    /// Have this computer bring an agent here from another of his computers (`POST /v1/radio/move`). It answers
    /// once it has asked, before the agent has moved: what comes of it is said in the agent's chat.
    pub(crate) fn move_here(&self, ask: &airband_core::peer::local::Move) -> Result<(), RadioError> {
        self.done::<at::Move>(ask)
    }

    /// Have this computer hand one of its agents' work to a new session (`POST /v1/radio/handoff`). It answers
    /// once it has taken the ask: what comes of it is said in the agent's chat. A computer too old to have the
    /// route says so (not found).
    pub(crate) fn hand_off(&self, ask: &airband_core::radio::Handoff) -> Result<(), RadioError> {
        self.done::<at::Handoff>(ask)
    }

    /// Tell the tower which coding tools he uses, the one he uses most first.
    pub(crate) fn uses_tools(&self, tools: &[String]) -> Result<(), RadioError> {
        self.done::<at::Tools>(&airband_core::radio::UsesTools { tools: tools.to_vec() })
    }

    /// Introduce this computer to another of his, or end that (`POST /v1/radio/peer`). A computer too old to have
    /// the route says so (not found), and is not introduced.
    pub(crate) fn peer(&self, change: &airband_core::peer::Change) -> Result<(), RadioError> {
        self.done::<at::Peer>(change)
    }

    /// Ask the tower to make a pairing for a new client, sealed to its one-time key (docs/pairing-from-phone.md).
    /// A tower too old to have the route answers not found. Blocks.
    pub(crate) fn add_client(&self, ask: &airband_core::join::AddClient) -> Result<airband_core::join::ClientAdded, crate::link::LinkError> {
        self.link.call::<at::AddClient>(None, &Nothing {}, ask)
    }
    /// Every client paired with this computer. Blocks.
    pub(crate) fn clients(&self) -> Result<airband_core::join::Clients, crate::link::LinkError> {
        self.link.call::<at::Clients>(None, &Nothing {}, &Nothing {})
    }
    /// Tell the tower which device this client is. Blocks.
    pub(crate) fn client_me(&self, me: &airband_core::join::ClientMe) -> Result<(), crate::link::LinkError> {
        self.link.call::<at::ClientMe>(None, &Nothing {}, me).map(|_| ())
    }
    /// Disconnect another client from this computer, by its id there. Blocks.
    pub(crate) fn remove_client(&self, id: &str) -> Result<(), crate::link::LinkError> {
        self.link.call::<at::RemoveClient>(None, &Nothing {}, &airband_core::join::RemoveClient { id: id.into() }).map(|_| ())
    }

    /// Tell the tower his defaults for new agents as this device holds them, and ask what it holds, the
    /// settings of each tool it starts, and where a new agent of a team would work there. Blocks.
    pub(crate) fn defaults(&self, ask: &airband_core::defaults::DefaultsAsk) -> Result<airband_core::defaults::DefaultsHere, RadioError> {
        Ok(self.link.call::<at::Defaults>(None, &Nothing {}, ask)?)
    }

    /// Start a new agent in a folder, as a [`airband_core::radio::NewProject`] says: in the team that works there,
    /// or a new one. Answers with the team's id there. Blocks.
    pub(crate) fn new_agent_in(&self, ask: &airband_core::radio::NewProject) -> Result<String, RadioError> {
        Ok(self.start_in_folder(ask)?.id.into_string())
    }

    /// The whole answer, including which agent the tower started, when it says.
    pub(crate) fn start_in_folder(&self, ask: &airband_core::radio::NewProject) -> Result<airband_core::radio::ProjectMade, RadioError> {
        Ok(self.link.call::<at::Project>(None, &Nothing {}, ask)?)
    }

    /// Tell the tower how his summaries are to be written, in his words, or with nothing to use the usual text.
    pub(crate) fn summary_brief(&self, text: Option<String>) -> Result<(), RadioError> {
        self.done::<at::Brief>(&airband_core::radio::SummaryBrief { text })
    }

    /// Tell the tower where this radio can be woken with a notification (its address at a push service), or
    /// with an empty token that it no longer can.
    pub(crate) fn push_target(&self, provider: desk::PushService, token: &str) -> Result<(), RadioError> {
        self.done::<at::Push>(&airband_core::radio::PushTarget { provider, token: token.into() })
    }
}
