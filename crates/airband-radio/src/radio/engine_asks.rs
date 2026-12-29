//! The agents defined in memory, for his Agents page (`airband.radio/9`, 0.9.38 on).
use super::*;
use airband_core::radio::wire::{at, Nothing};

impl Radio {
    /// The agents defined in memory, as this computer lists them. Blocks.
    pub(crate) fn engine_agents(&self) -> Result<airband_core::engine::EngineListed, RadioError> {
        Ok(self.link.call::<at::Agents>(None, &Nothing {}, &Nothing {})?)
    }
    /// New agent: start Agent Builder's chat, on the tool and settings given (nothing for his usual), and say
    /// which session it is when the computer says. Blocks.
    pub(crate) fn new_agent_chat(&self, ask: airband_core::engine::NewAgent) -> Result<Option<String>, RadioError> {
        let reply = self.link.call::<at::NewAgent>(None, &Nothing {}, &ask)?;
        match reply.effect.as_deref() {
            Some(airband_core::radio::Effect::Launching(start)) => Ok(start.agent.clone()),
            _ => Err(RadioError::Told { reason: reply.say }),
        }
    }
    /// One agent's file, whole, and its notes. Blocks.
    pub(crate) fn engine_agent_file(&self, id: Option<String>, name: String) -> Result<airband_core::engine::AgentFile, RadioError> {
        Ok(self.link.call::<at::AgentFile>(None, &airband_core::engine::AgentFileQuery { id, name }, &Nothing {})?)
    }
    /// An agent's picture. Blocks.
    pub(crate) fn engine_avatar(&self, id: Option<String>, name: String) -> Result<airband_core::engine::Avatar, RadioError> {
        Ok(self.link.call::<at::AgentAvatar>(None, &airband_core::engine::AvatarQuery { id, name }, &Nothing {})?)
    }
    /// Give an agent a picture, or take it away (`jpeg` nothing). Blocks.
    pub(crate) fn set_engine_avatar(&self, id: Option<String>, name: String, jpeg: Option<String>) -> Result<(), RadioError> {
        self.link.call::<at::SetAvatar>(None, &Nothing {}, &airband_core::engine::SetAvatar { id, name, jpeg })?;
        Ok(())
    }
    /// Pause an agent defined in memory, or let it run again. Blocks.
    pub(crate) fn pause_engine_agent(&self, id: Option<String>, name: String, paused: bool) -> Result<(), RadioError> {
        self.link.call::<at::PauseAgent>(None, &Nothing {}, &airband_core::engine::PauseAgent { id, name, paused })?;
        Ok(())
    }
    /// Wake or start an agent defined in memory now, as if its `asked` trigger fired. Blocks.
    pub(crate) fn run_engine_agent(&self, id: Option<String>, name: String, prompt: Option<String>) -> Result<airband_core::engine::Ran, RadioError> {
        Ok(self.link.call::<at::RunAgent>(None, &Nothing {}, &airband_core::engine::RunNow { id, name, prompt, from: None })?)
    }
}
