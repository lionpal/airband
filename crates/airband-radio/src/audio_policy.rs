//! How the host sets its sound up, decided here and carried out by the host: which microphone is his for how he
//! is talking, when voice processing is on, how the audio is held for each moment of a conversation, when the
//! sound is somewhere other than the phone itself (hands free), and the tones. A host asks and obeys; it decides
//! none of it.
//!
//! As learned on real phones: voice processing (echo cancellation and noise suppression) makes everything played
//! sound quiet, so it is held only while listening, and only hands free. With the phone in his hand its own
//! microphone is used at its full rate, with any Bluetooth headphones left playing as they were: Bluetooth's call
//! microphone is narrowband and switching to it takes a second or more, the start of what he says. Hands free (the
//! screen off, a call listening for his reply) the headphones' microphone is used, with voice processing, since the
//! phone may be in a pocket and an agent may be speaking. In a car the car's, and the car does its own echo
//! cancelling; the audio is held there only while voice is in use, one way, mixing with nothing.

/// What is happening with the sound now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum SoundMoment {
    /// Nothing said or heard: on a call, waiting.
    Idle,
    /// A voice is speaking.
    Speaking,
    /// The microphone is open. `hands_free` from [`mic_hands_free`].
    Listening { hands_free: bool },
}

/// Who opened the microphone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum MicOpener {
    /// He pressed the button with the app in front of him: the phone is in his hand.
    OnScreen,
    /// He pressed it with the app not in front of him (a lock-screen control, the car's screen).
    OffScreen,
    /// A call opened it for his reply.
    Call,
}

/// Whether the microphone is to be the hands-free one (his headphones', the car's), not the phone's own.
#[uniffi::export]
pub fn mic_hands_free(opener: MicOpener) -> bool {
    !matches!(opener, MicOpener::OnScreen)
}

/// Whether the microphone's voice processing is on while it listens.
#[uniffi::export]
pub fn voice_processing(hands_free: bool, in_car: bool) -> bool {
    hands_free && !in_car
}

/// What the audio is held for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum SoundUse {
    /// Playing only.
    Play,
    /// Playing and recording.
    PlayAndRecord,
}

/// What the audio is tuned for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum SoundTuning {
    Plain,
    /// Spoken prompts: other sound is lowered under it.
    Prompt,
    /// A two-way voice call: the Bluetooth call microphone may be used.
    Call,
}

/// How the audio is held, as the host's system offers it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Record)]
pub struct SoundHold {
    pub used: SoundUse,
    pub tuning: SoundTuning,
    /// Other apps' sound plays on beside it, untouched.
    pub mix_with_others: bool,
    /// Other apps' sound is lowered while it is held.
    pub duck_others: bool,
    /// Bluetooth's call microphone (narrowband) may be the input.
    pub bluetooth_call_mic: bool,
    /// Bluetooth headphones may keep playing as they were (A2DP).
    pub bluetooth_headphones: bool,
    /// What plays comes from the speaker, not the earpiece, when nothing else is connected.
    pub speaker_by_default: bool,
    /// Other apps' sound (his music) is paused while it is held, and told to play again when it is let go.
    pub pauses_others: bool,
}

/// How the audio is to be for a moment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum SoundSession {
    /// Let go, with word to other apps that they may play again: in a car with nothing said or heard.
    LetGo,
    Hold { hold: SoundHold },
}

const PLAIN: SoundHold = SoundHold {
    used: SoundUse::Play,
    tuning: SoundTuning::Plain,
    mix_with_others: false,
    duck_others: false,
    bluetooth_call_mic: false,
    bluetooth_headphones: false,
    speaker_by_default: false,
    pauses_others: false,
};

/// How the audio is held for `moment`.
#[uniffi::export]
pub fn sound_session(moment: SoundMoment, in_car: bool) -> SoundSession {
    let hold = match (moment, in_car) {
        (SoundMoment::Idle, true) => return SoundSession::LetGo,
        // one way in a car, whatever is happening: play and record, plain, mixing with nothing
        (_, true) => SoundHold { used: SoundUse::PlayAndRecord, ..PLAIN },
        // mixing, not ducking: music returns to full volume
        (SoundMoment::Idle, false) => SoundHold { mix_with_others: true, ..PLAIN },
        (SoundMoment::Speaking, false) => SoundHold { tuning: SoundTuning::Prompt, duck_others: true, ..PLAIN },
        // listening pauses his music, so he is not talking over it
        (SoundMoment::Listening { hands_free: true }, false) => {
            SoundHold { used: SoundUse::PlayAndRecord, tuning: SoundTuning::Call, bluetooth_call_mic: true, speaker_by_default: true, pauses_others: true, ..PLAIN }
        }
        // with no Bluetooth microphone allowed the input is the phone's own (or a wired headset's), and headphones
        // keep playing; not tuned for a call, which turns the Bluetooth call microphone on
        (SoundMoment::Listening { hands_free: false }, false) => {
            SoundHold { used: SoundUse::PlayAndRecord, bluetooth_headphones: true, speaker_by_default: true, pauses_others: true, ..PLAIN }
        }
    };
    SoundSession::Hold { hold }
}

/// Whether silence is played on a call while nothing else is, so the system keeps the app running with the screen
/// off. Not in a car: nothing is held there while he waits.
#[uniffi::export]
pub fn keeps_alive(in_car: bool) -> bool {
    !in_car
}

/// Where sound can go, as the host's system names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum SoundOutput {
    /// The phone's own loudspeaker.
    PhoneSpeaker,
    /// The phone's earpiece.
    PhoneEarpiece,
    WiredHeadphones,
    Bluetooth,
    Car,
    /// AirPlay, HDMI, USB, a line out, or anything else not on the phone itself.
    Other,
}

/// The sound goes somewhere other than the phone itself (headphones, a car): reading aloud goes on with the app
/// put away.
#[uniffi::export]
pub fn hands_free_route(outputs: Vec<SoundOutput>) -> bool {
    outputs.iter().any(|o| !matches!(o, SoundOutput::PhoneSpeaker | SoundOutput::PhoneEarpiece))
}

/// A sound the host makes to tell him something.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum Tone {
    /// The microphone is really listening: what he said before it is already caught. Sounded once the first sound
    /// has been caught.
    YourTurn,
    /// The microphone has closed.
    GotIt,
    /// Something went wrong and he may not be looking: two short low notes, the second lower.
    UhOh,
}

/// One note of a tone.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ToneNote {
    /// The sound: a mono 16-bit WAV.
    pub wav: Vec<u8>,
    /// How loud it is played, from 0 to 1.
    pub volume: f32,
    /// How long after it starts the next note, or anything else on the host's sound queue, may start.
    pub then_ms: u32,
}

const NOTE_SECONDS: f64 = 0.12;
const NOTE_VOLUME: f32 = 0.5;
const NOTE_THEN_MS: u32 = 180;

/// The notes of a tone, played one after another.
#[uniffi::export]
pub fn tone_notes(tone: Tone) -> Vec<ToneNote> {
    let hz: &[f64] = match tone {
        Tone::YourTurn => &[880.0],
        Tone::GotIt => &[660.0],
        Tone::UhOh => &[392.0, 294.0],
    };
    hz.iter().map(|&f| ToneNote { wav: tone_wav(f, NOTE_SECONDS), volume: NOTE_VOLUME, then_ms: NOTE_THEN_MS }).collect()
}

/// A mono 16-bit WAV of a sine tone at `frequency` (0: silence) for `seconds`, its ends faded so it does not click.
#[uniffi::export]
pub fn tone_wav(frequency: f64, seconds: f64) -> Vec<u8> {
    const RATE: u32 = 22050;
    let count = (RATE as f64 * seconds) as usize;
    let mut samples = Vec::with_capacity(count * 2);
    for i in 0..count {
        let edge = (i.min(count - i) as f64 / (RATE as f64 * 0.01)).min(1.0);
        let v = if frequency == 0.0 { 0.0 } else { (2.0 * std::f64::consts::PI * frequency * i as f64 / RATE as f64).sin() * 0.6 * edge };
        samples.extend_from_slice(&((v * i16::MAX as f64) as i16).to_le_bytes());
    }
    let mut wav = Vec::with_capacity(44 + samples.len());
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + samples.len() as u32).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&RATE.to_le_bytes());
    wav.extend_from_slice(&(RATE * 2).to_le_bytes());
    wav.extend_from_slice(&2u16.to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&(samples.len() as u32).to_le_bytes());
    wav.extend_from_slice(&samples);
    wav
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hold(moment: SoundMoment, in_car: bool) -> SoundHold {
        match sound_session(moment, in_car) {
            SoundSession::Hold { hold } => hold,
            SoundSession::LetGo => panic!("{moment:?} let go"),
        }
    }

    #[test]
    fn the_phones_own_microphone_in_his_hand_and_the_hands_free_one_otherwise() {
        assert!(!mic_hands_free(MicOpener::OnScreen));
        assert!(mic_hands_free(MicOpener::OffScreen));
        assert!(mic_hands_free(MicOpener::Call));
        // voice processing only hands free, and never in a car
        assert!(voice_processing(true, false));
        assert!(!voice_processing(false, false));
        assert!(!voice_processing(true, true));
        assert!(!voice_processing(false, true));
    }

    #[test]
    fn each_moment_holds_the_audio_as_the_phone_did() {
        // waiting: playing only, mixing, so his music is at full volume
        assert_eq!(hold(SoundMoment::Idle, false), SoundHold { mix_with_others: true, ..PLAIN });
        // speaking: a prompt, his music lowered under it
        assert_eq!(hold(SoundMoment::Speaking, false), SoundHold { tuning: SoundTuning::Prompt, duck_others: true, ..PLAIN });
        // listening hands free: tuned for a call, the Bluetooth call microphone allowed, music paused
        let free = hold(SoundMoment::Listening { hands_free: true }, false);
        assert_eq!((free.used, free.tuning, free.bluetooth_call_mic, free.bluetooth_headphones, free.speaker_by_default, free.pauses_others), (SoundUse::PlayAndRecord, SoundTuning::Call, true, false, true, true));
        // in his hand: never the Bluetooth call microphone, headphones keep playing, music paused
        let hand = hold(SoundMoment::Listening { hands_free: false }, false);
        assert_eq!((hand.used, hand.tuning, hand.bluetooth_call_mic, hand.bluetooth_headphones, hand.speaker_by_default, hand.pauses_others), (SoundUse::PlayAndRecord, SoundTuning::Plain, false, true, true, true));
        assert!(!free.mix_with_others && !free.duck_others && !hand.mix_with_others && !hand.duck_others);
    }

    #[test]
    fn in_a_car_the_audio_is_held_one_way_only_while_voice_is_in_use() {
        assert_eq!(sound_session(SoundMoment::Idle, true), SoundSession::LetGo);
        for moment in [SoundMoment::Speaking, SoundMoment::Listening { hands_free: true }, SoundMoment::Listening { hands_free: false }] {
            assert_eq!(hold(moment, true), SoundHold { used: SoundUse::PlayAndRecord, ..PLAIN }, "{moment:?}");
        }
        assert!(!keeps_alive(true) && keeps_alive(false));
    }

    #[test]
    fn hands_free_is_any_sound_not_on_the_phone_itself() {
        assert!(!hands_free_route(vec![]));
        assert!(!hands_free_route(vec![SoundOutput::PhoneSpeaker]));
        assert!(!hands_free_route(vec![SoundOutput::PhoneEarpiece]));
        for other in [SoundOutput::WiredHeadphones, SoundOutput::Bluetooth, SoundOutput::Car, SoundOutput::Other] {
            assert!(hands_free_route(vec![SoundOutput::PhoneSpeaker, other]), "{other:?}");
        }
    }

    #[test]
    fn the_tones_are_the_notes_the_phone_played() {
        let hz = |tone| tone_notes(tone).iter().map(|n| (n.wav.clone(), n.volume, n.then_ms)).collect::<Vec<_>>();
        assert_eq!(hz(Tone::YourTurn), vec![(tone_wav(880.0, 0.12), 0.5, 180)]);
        assert_eq!(hz(Tone::GotIt), vec![(tone_wav(660.0, 0.12), 0.5, 180)]);
        assert_eq!(hz(Tone::UhOh), vec![(tone_wav(392.0, 0.12), 0.5, 180), (tone_wav(294.0, 0.12), 0.5, 180)]);
    }

    #[test]
    fn a_tones_wav_is_the_one_the_phone_built() {
        let wav = tone_wav(880.0, 0.12);
        let count = (22050.0 * 0.12) as usize;
        assert_eq!(wav.len(), 44 + count * 2);
        assert_eq!(&wav[..4], b"RIFF");
        assert_eq!(u32::from_le_bytes(wav[4..8].try_into().unwrap()) as usize, 36 + count * 2);
        assert_eq!(&wav[8..16], b"WAVEfmt ");
        assert_eq!(u32::from_le_bytes(wav[24..28].try_into().unwrap()), 22050);
        assert_eq!(&wav[36..40], b"data");
        let sample = |i: usize| i16::from_le_bytes([wav[44 + i * 2], wav[45 + i * 2]]);
        // faded in from nothing, and at full strength (0.6) a hundredth of a second in
        assert_eq!(sample(0), 0);
        let peak = (0..count).map(|i| sample(i).unsigned_abs()).max().unwrap();
        assert!((peak as f64 - 0.6 * i16::MAX as f64).abs() < 0.01 * i16::MAX as f64, "{peak}");
        // the Swift sum, sample by sample: Int16(v * Int16.max), truncated toward zero
        let i = 1000;
        let v = (2.0 * std::f64::consts::PI * 880.0 * i as f64 / 22050.0).sin() * 0.6;
        assert_eq!(sample(i), (v * i16::MAX as f64) as i16);
        // silence is silence
        assert!(tone_wav(0.0, 0.12)[44..].iter().all(|b| *b == 0));
    }
}
