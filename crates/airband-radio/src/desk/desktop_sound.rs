//! How a desktop app's sound sits beside the rest of the computer's, as the phone's does (Voice.swift): his music
//! paused while he talks and played again after, other sound lowered while a voice speaks or a call listens for
//! his reply, which microphone is his for how he is talking, and the computer kept from sleeping while a call is
//! on. The phone sets its audio session from [`sound_session`]; a desktop has no session, so this says the same
//! things in the terms a desktop can carry out, and the host only does them.
use crate::audio_policy::{keeps_alive, mic_hands_free, sound_session, voice_processing, MicOpener, SoundMoment, SoundSession};

/// What is happening with a desktop app's sound now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum DeskSoundMoment {
    /// Nothing said or heard.
    Idle,
    /// A voice is speaking: something read to him, or a recording of his played back.
    Speaking,
    /// The microphone is open, opened by `opener`.
    Listening { opener: MicOpener },
}

/// What the host does with the computer's sound for a moment ([`desk_sound`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Record)]
pub struct DeskSound {
    /// Media other apps are playing (his music) is paused, and when the moment is over, played again: only what
    /// this paused, never something he paused himself.
    pub pause_media: bool,
    /// Other apps' sound is lowered while it lasts: what plays is played, or the microphone opened, as a
    /// communication, which the system lowers other sound for.
    pub lower_others: bool,
    /// The microphone's voice processing is on: echo cancellation and noise suppression, so the computer's own
    /// speaker and the room stay out of what is heard. It makes everything played sound quiet, so only hands free.
    pub voice_processing: bool,
    /// A Bluetooth headset's call microphone is not used: it is narrowband, and switching a headset to it takes a
    /// second or more, the start of what he says. Another microphone (the computer's own, a USB or wired one) is
    /// used while there is one, and the headset keeps playing as it was.
    pub avoid_call_mic: bool,
}

/// What the host does with the computer's sound for `moment`. `pause_music` is his setting ([`DeskSoundWords::
/// pause_music`]), on unless he turned it off.
///
/// As on the phone: the microphone he opened himself pauses his music, so he is not talking over it; a call
/// listening for his reply after something was read to him only turns it down, as a voice speaking does. Pressed
/// with the app in front of him the computer's own microphone is used, plain; hands free, the headset's, with its
/// voice processing.
#[uniffi::export]
pub fn desk_sound(moment: DeskSoundMoment, pause_music: bool) -> DeskSound {
    let nothing = DeskSound { pause_media: false, lower_others: false, voice_processing: false, avoid_call_mic: false };
    match moment {
        DeskSoundMoment::Idle => nothing,
        DeskSoundMoment::Speaking => DeskSound { lower_others: ducks(SoundMoment::Speaking), ..nothing },
        DeskSoundMoment::Listening { opener } => {
            let hands_free = mic_hands_free(opener);
            let pressed = opener != MicOpener::Call;
            DeskSound {
                pause_media: pause_music && pressed && pauses(SoundMoment::Listening { hands_free }),
                // a call's microphone lowers his music where the phone's tuned-for-a-call session does
                lower_others: !pressed,
                voice_processing: voice_processing(hands_free, false),
                avoid_call_mic: !hands_free,
            }
        }
    }
}

/// The phone's own hold for `moment` lowers other sound.
fn ducks(moment: SoundMoment) -> bool {
    matches!(sound_session(moment, false), SoundSession::Hold { hold } if hold.duck_others)
}

/// The phone's own hold for `moment` pauses other sound.
fn pauses(moment: SoundMoment) -> bool {
    matches!(sound_session(moment, false), SoundSession::Hold { hold } if hold.pauses_others)
}

/// Whether the computer is kept from sleeping, by its own idle timer, while `calling` (the speaker on): what
/// arrives is read aloud and his reply listened for with nobody touching it, as the phone keeps itself running on
/// a call with its screen off. The screen may still turn off.
#[uniffi::export]
pub fn desk_stays_awake(calling: bool) -> bool {
    calling && keeps_alive(false)
}

/// The words of a desktop app's sound around the rest of the computer's.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct DeskSoundWords {
    /// Why the computer is kept awake, where the system lists what keeps it so.
    pub awake_reason: String,
    /// The setting that pauses his music while he talks, and what it does.
    pub pause_music: String,
    pub pause_music_note: String,
    /// The button by [`mic_refused`](super::mic_refused) that opens the system's own microphone settings.
    pub open_settings: String,
}

#[uniffi::export]
pub fn desk_sound_words() -> DeskSoundWords {
    DeskSoundWords {
        awake_reason: "airband is reading new messages aloud and listening for your reply".into(),
        pause_music: "Pause music while you talk".into(),
        pause_music_note: "It plays again when you are done.".into(),
        open_settings: "Open Settings".into(),
    }
}
