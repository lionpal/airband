//! A recording of his played a few seconds at a time, read from the disk as it is heard: a long one is never held
//! whole, by the core or by the host. [`Desk::take_sound`] gives it whole, for a host that has not moved to this.
use super::*;

/// A recording to be played as it is read ([`Desk::take_clip`]).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct DeskTakeClip {
    /// Its sound: 16-bit little-endian PCM, this many samples a second, this many channels.
    pub rate: u32,
    pub channels: u16,
    /// How long it is, in bytes of that sound.
    pub bytes: u64,
    /// How much to read at a time ([`Desk::take_clip_part`]): half a second.
    pub part: u32,
    /// How far ahead of what is being heard to have queued, in milliseconds: enough that reading the next part
    /// never leaves a gap, and little enough that a long recording takes no more memory than a short one.
    pub ahead_ms: u32,
}

#[uniffi::export]
impl Desk {
    /// The recording of something he said, to be played a part at a time ([`Desk::take_clip_part`]): one shown
    /// in [`DeskView::takes`], or one of his messages with [`DeskOutgoing::recording`]. Nothing when it is no
    /// longer kept, cannot be read, or is longer than a take can be: then [`DeskVoiceWords::recording_unplayable`].
    pub fn take_clip(&self, id: String) -> Option<DeskTakeClip> {
        let bytes = self.shared.senses.takes.clip(&id)?;
        Some(take_clip(bytes))
    }

    /// Up to `length` bytes of a recording's sound from `from`, on a whole sample: empty past its end, or when it
    /// is no longer kept or cannot be read.
    pub fn take_clip_part(&self, id: String, from: u64, length: u32) -> Vec<u8> {
        self.shared.senses.takes.part(&id, from, length).unwrap_or_default()
    }
}

fn take_clip(bytes: u64) -> DeskTakeClip {
    let rate = crate::ears::RATE;
    DeskTakeClip { rate, channels: 1, bytes, part: rate, ahead_ms: 2000 }
}
