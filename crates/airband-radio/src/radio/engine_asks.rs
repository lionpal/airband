//! The agents defined in memory, for his Agents page (`airband.radio/9`, 0.9.38 on).
use super::*;
use airband_core::radio::wire::{at, Nothing};

impl Radio {
    /// The agents defined in memory, as this computer lists them. Blocks.
    pub(crate) fn engine_agents(&self) -> Result<airband_core::engine::EngineListed, RadioError> {
        Ok(self.link.call::<at::Agents>(None, &Nothing {}, &Nothing {})?)
    }
    /// One agent's file, whole, and its notes. Blocks.
    pub(crate) fn engine_agent_file(&self, name: String) -> Result<airband_core::engine::AgentFile, RadioError> {
        Ok(self.link.call::<at::AgentFile>(None, &airband_core::engine::AgentFileQuery { name }, &Nothing {})?)
    }
    /// Pause an agent defined in memory, or let it run again. Blocks.
    pub(crate) fn pause_engine_agent(&self, name: String, paused: bool) -> Result<(), RadioError> {
        self.link.call::<at::PauseAgent>(None, &Nothing {}, &airband_core::engine::PauseAgent { name, paused })?;
        Ok(())
    }
}
