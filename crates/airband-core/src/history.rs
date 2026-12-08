//! Earlier points in a conversation at which its tool can continue. A point includes the
//! selected reply. Neither action changes files in the working directory.
use serde::{Deserialize, Serialize};

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct ConversationPoint {
    pub id: String,
    pub preview: String,
}

#[derive(Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct ConversationHistory {
    /// An opaque revision the tower checks when the choice comes back.
    pub revision: String,
    /// The most recent eligible reply first.
    pub points: Vec<ConversationPoint>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Enum))]
#[serde(rename_all = "snake_case")]
pub enum HistoryAction {
    Rewind,
    Fork,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct ContinueFrom {
    pub agent: crate::ids::AgentId,
    pub revision: String,
    pub point: String,
    pub action: HistoryAction,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Continued {
    pub agent: crate::ids::AgentId,
}
