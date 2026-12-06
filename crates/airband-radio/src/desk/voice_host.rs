//! What a host's own sound does that is the same on every computer, decided once here: how the voice catches up
//! after the line stutters, and what he is told when a voice's sample cannot play over the open microphone.
//! The Mac holds both in Swift (Voice.swift, RadioModel+Choices.swift); Windows reads them from here.

/// How the voice catches up when the line stutters: what was queued ran out before the next part came.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct DeskCatchUp {
    /// The next part came this many milliseconds after what was queued ran out: the line stuttered. Less is
    /// the ordinary give of the device's own buffers.
    pub late_ms: u32,
    /// From then until the clip ends, it is played this much faster, its pitch held, so he is not left further
    /// and further behind. Each new clip starts again at its own pace.
    pub pace: f64,
}

#[uniffi::export]
pub fn voice_catch_up() -> DeskCatchUp {
    DeskCatchUp { late_ms: 50, pace: 1.12 }
}

/// He asked to hear a voice's sample while the microphone is open or on its way: nothing is played over what he
/// is saying.
#[uniffi::export]
pub fn close_mic_for_sample() -> String {
    "Close the microphone to hear the sample.".into()
}
