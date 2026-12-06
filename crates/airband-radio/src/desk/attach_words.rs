//! What attaching says beyond [`super::ComposerWords`], and the few rules that go with it, for a desktop app that
//! draws the same tray: why the send button waits while something is still on its way, a file that only a cloud
//! drive held and could not be had from it, how long to wait for that drive, and how far the ends of a trim move
//! for one press of an arrow key. The Mac's and the phone's screens said these in Swift (AttachTray.swift,
//! AttachPrepare.swift); they are here so another app says and does the same.

/// The words, beyond [`super::ComposerWords`], around what he attached.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct AttachWords {
    /// Why the send button waits with nothing typed: what he attached has not all reached his computer yet.
    pub still_on_its_way: String,
    /// The tray's own send, for what he attached with nothing said.
    pub send_attached: String,
}

/// The words, beyond [`super::ComposerWords`], around what he attached.
#[uniffi::export]
pub fn attach_words() -> AttachWords {
    AttachWords { still_on_its_way: "Still on its way to your computer".into(), send_attached: "Send what is attached".into() }
}

/// A file he picked that only a cloud drive held (`place`, as the system names it: "OneDrive"; nothing when it
/// does not say), and that could not be downloaded from it in time: why, and that a click tries again.
#[uniffi::export]
pub fn not_downloaded(place: Option<String>) -> String {
    match place.map(|p| p.trim().to_owned()).filter(|p| !p.is_empty()) {
        Some(place) => format!("This could not be downloaded from {place}. Try again."),
        None => "This could not be downloaded. Try again.".into(),
    }
}

/// How long a file only a cloud drive holds is waited for, in seconds, before it is given up so he can try again:
/// long enough for a large one on a poor connection, never for ever.
#[uniffi::export]
pub fn cloud_patience_seconds() -> u64 {
    CLOUD_PATIENCE_SECONDS
}

pub(crate) const CLOUD_PATIENCE_SECONDS: u64 = 600;

/// How far one end of a trim moves for one press of an arrow key, in seconds: a tenth of a second, or a whole one
/// with the key that makes steps large (Shift). Where it may go from there is [`crate::attaching::trim_start`]'s and
/// [`crate::attaching::trim_end`]'s to say.
#[uniffi::export]
pub fn trim_step(large: bool) -> f64 {
    if large { 1.0 } else { 0.1 }
}
