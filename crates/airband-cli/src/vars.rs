//! The environment variables airband sets on the programs it starts and reads back in them: each name once.

/// Set on a program airband runs for itself (a model on this computer, a held agent's program, a tool asked for
/// its list of commands): its hooks report nothing. Whatever starts an agent for him takes it out, so the new
/// agent reports.
pub(crate) const INTERNAL: &str = "AIRBAND_INTERNAL";
/// Set by a holder on the program it runs (`tower/held/starting.rs`): this agent is one the tower holds.
pub(crate) const HELD: &str = "AIRBAND_HELD";
/// Set by a holder whose program was not started under the id the tower gave it: that id.
pub(crate) const HELD_ID: &str = "AIRBAND_HELD_ID";
/// What he called the agent when he started it from his phone, for its hooks to report.
pub(crate) const NAME: &str = "AIRBAND_NAME";
/// Set on an agent's own delivery command (`Deliver::Command`): which agent his words are for.
pub(crate) const AGENT_ID: &str = "AIRBAND_AGENT_ID";
