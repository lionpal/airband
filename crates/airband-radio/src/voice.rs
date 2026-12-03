//! Outbound: saying something aloud. The words come from his computer; the sound is made on this device, by the
//! voice he chose on it ([`crate::mouth`]): a model here, or a service reached with a key of his kept here. His
//! computer makes no sound. With no voice chosen nothing is said, and the reason goes back so what was not
//! heard is not counted as heard. Nothing ever speaks in place of what he chose.
use super::*;

/// Why nothing was said, when no voice is chosen. Also what he is told where he turns reading aloud on.
pub(crate) fn nothing_chosen() -> String {
    crate::senses::Cannot::NothingChosen(crate::senses::Sense::Voice).told()
}

/// How saying something went.
pub(crate) enum Said {
    /// He heard it, or stopped it himself.
    Aloud,
    /// No sound came out, and why. It has not been heard.
    Nothing(String),
}

/// Say `text` with the voice he chose on this device.
pub(crate) fn say(host: &dyn RadioHost, mouth: &crate::mouth::Mouth, text: &str, begun: &dyn Fn()) {
    say_until(host, mouth, text, &|| false, begun);
}

/// The same, leaving off as soon as `stop` says so, and saying how it went: only what made a sound counts as
/// heard.
/// `begun` is called as its first sound is heard ([`crate::mouth::Mouth::say`]).
pub(crate) fn say_until(host: &dyn RadioHost, mouth: &crate::mouth::Mouth, text: &str, stop: &dyn Fn() -> bool, begun: &dyn Fn()) -> Said {
    if text.trim().is_empty() || stop() {
        return Said::Aloud;
    }
    // When the voice he chose cannot speak, it stays the one he chose and he is told: nothing else speaks in
    // its place.
    if mouth.ready() {
        return match mouth.say(host, text, stop, begun).map_err(|why| why.said()) {
            Ok(()) => Said::Aloud,
            Err(why) => {
                host.told(why.clone());
                Said::Nothing(why)
            }
        };
    }
    Said::Nothing(nothing_chosen())
}
