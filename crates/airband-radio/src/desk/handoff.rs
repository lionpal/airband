//! Handing an agent's work to a new session ([`Desk::hand_off`]): of any coding tool, as any account, with any
//! settings, on its own computer or another of his. The card that asks opens as the agent runs now
//! ([`Desk::handoff_now`]), and its choices are the New chat card's ([`Desk::chat_starts`],
//! [`Desk::agent_defaults`]). The agent's computer does the rest and says what came of it in the agent's chat.
use super::*;

/// An agent as it runs now: what the hand-off card opens with.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct DeskHandoffNow {
    pub callsign: String,
    /// Its computer ([`DeskComputer::id`]), and the computers the card offers: its own first, then his others
    /// that it can hand work to.
    pub computer: String,
    pub computers: Vec<DeskComputer>,
    /// Its coding tool, by id.
    pub tool: String,
    /// Its settings now: setting id → the choice's id, for each one its computer could read.
    pub settings: HashMap<String, String>,
    /// It can be asked for a handoff note first. Not when its last turn failed on its account (a usage limit,
    /// a sign-in): it cannot write one.
    pub can_note: bool,
    /// Why it cannot, in a line under the tick box. Empty when it can.
    pub no_note: String,
    /// It is an agent kept in airband's memory, by that name: its file is changed to the tool, settings and
    /// computer he picks.
    pub defined_as: Option<String>,
}

#[uniffi::export]
impl Desk {
    /// What the hand-off card for `agent` opens with. Blocks (its settings are asked of its computer): call it
    /// off the main thread.
    pub fn handoff_now(&self, agent: String) -> Result<DeskHandoffNow, RadioError> {
        let (mut now, radio) = {
            let state = self.shared.state.lock().unwrap();
            let on = state.with_agent(&agent).ok_or_else(|| RadioError::gone("agent"))?;
            let a = on.agents.iter().find(|a| a.id == agent).ok_or_else(|| RadioError::gone("agent"))?;
            let own = on.id();
            let peers = state.intents.now.peers.as_ref().is_some_and(|i| i.wanted);
            let mut computers = vec![state.shown(on)];
            if peers {
                computers.extend(state.computers.iter().filter(|c| c.id() != own && c.online && c.refused.is_none()).map(|c| state.shown(c)));
            }
            // its newest line says whether its account let it down: his own lines are not its
            let failed = on.radio.history().iter().rev().find(|m| !m.his && m.agent.as_deref() == Some(agent.as_str())).is_some_and(|m| m.account.is_some());
            let now = DeskHandoffNow {
                callsign: a.callsign.clone(),
                computer: own.to_string(),
                computers,
                tool: a.harness.clone(),
                settings: HashMap::new(),
                can_note: !failed,
                no_note: if failed { "It can\u{2019}t write one: its account is out of usage or signed out. The new session gets the conversation.".into() } else { String::new() },
                defined_as: a.defined_as.clone(),
            };
            (now, on.radio.clone())
        };
        // a computer that cannot say its settings leaves the card on his defaults
        if let Ok(got) = radio.agent_settings(agent) {
            now.settings = got.settings.into_iter().filter_map(|s| s.now.map(|now| (s.id, now))).collect();
        }
        Ok(now)
    }

    /// Hand `agent`'s work to a new session: on `computer` ([`DeskComputer::id`]; nothing is its own), of
    /// `tool` as `account` ([`DeskChatStart::account`]), with `settings` (setting id → choice id, an empty one
    /// to pass nothing). With `note` the agent is first asked to save its work and write a handoff note, which
    /// the new session starts from beside what he said word for word; without, the new session is given the
    /// conversation. With `apart`, the new session of an agent kept in memory is not that agent: it has a name
    /// of its own and the agent's file is left as it is. Answered once its computer has taken the ask: what comes of it is said in the agent's
    /// chat. Blocks: call it off the main thread.
    #[expect(clippy::too_many_arguments, reason = "each is one thing he picks on the hand-off card")]
    pub fn hand_off(&self, agent: String, computer: Option<String>, tool: String, account: Option<String>, settings: HashMap<String, String>, note: bool, apart: bool) -> Result<(), RadioError> {
        let (radio, to) = {
            let state = self.shared.state.lock().unwrap();
            let on = state.with_agent(&agent).ok_or_else(|| RadioError::gone("agent"))?;
            let to = computer.map(StationId::new).filter(|c| *c != on.id()).map(|c| state.computer_name(&c));
            (on.radio.clone(), to)
        };
        let settings = settings.into_iter().map(|(id, value)| (id, Some(value).filter(|v| !v.is_empty()))).collect();
        radio.hand_off(&airband_core::radio::Handoff { agent, computer: to, tool: Some(tool).filter(|t| !t.is_empty()), account: account.filter(|a| !a.is_empty()), settings, note, apart })
    }
}
