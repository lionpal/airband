//! Words a desktop chat says that the phone's draw for themselves today: the way back to the newest line while he
//! reads back, and the talk button in front of one agent's picture or video, which follows the microphone.
use super::*;

/// What the chat says while he has scrolled back from its newest line.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ReadingBackWords {
    /// The small button at the foot of the chat that takes him to the newest line.
    pub latest: String,
    /// The same button, for a screen reader.
    pub to_latest: String,
}

#[uniffi::export]
pub fn reading_back_words() -> ReadingBackWords {
    ReadingBackWords { latest: "latest".into(), to_latest: "Go to the latest message".into() }
}

/// The talk button under a picture or video one agent sent: the line above it, and what it is called.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct PictureTalk {
    /// "tell shop two"; while the microphone is open, what he has said so far, or "listening" before he has said
    /// anything.
    pub line: String,
    /// For a screen reader: talk to the agent about it, or, open, send what he said.
    pub label: String,
}

/// The talk button under a picture `callsign` sent, as the microphone stands: `listening` while it is open, and
/// `heard`, what he has said so far.
#[uniffi::export]
pub fn picture_talk(callsign: String, listening: bool, heard: String) -> PictureTalk {
    if listening {
        let line = if heard.trim().is_empty() { "listening".to_string() } else { heard };
        return PictureTalk { line, label: voice_words().send_said };
    }
    PictureTalk { line: tell_words(callsign.clone()), label: format!("Talk to {callsign} about this picture") }
}
