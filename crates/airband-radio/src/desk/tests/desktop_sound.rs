//! A desktop app's sound beside the rest of the computer's ([`super::super::desktop_sound`]), as the phone's.
use super::*;

const NOTHING: DeskSound = DeskSound { pause_media: false, lower_others: false, voice_processing: false, avoid_call_mic: false };

#[test]
fn nothing_said_or_heard_leaves_the_computers_sound_alone() {
    assert_eq!(desk_sound(DeskSoundMoment::Idle, true), NOTHING);
    assert_eq!(desk_sound(DeskSoundMoment::Idle, false), NOTHING);
}

#[test]
fn a_voice_speaking_lowers_other_sound_and_pauses_nothing() {
    for pause_music in [true, false] {
        assert_eq!(desk_sound(DeskSoundMoment::Speaking, pause_music), DeskSound { lower_others: true, ..NOTHING });
    }
}

#[test]
fn the_microphone_he_opened_pauses_his_music_with_the_computers_own_microphone() {
    let pressed = desk_sound(DeskSoundMoment::Listening { opener: MicOpener::OnScreen }, true);
    // paused, not lowered; plain, so nothing played is made quiet; never the headset's call microphone
    assert_eq!(pressed, DeskSound { pause_media: true, avoid_call_mic: true, ..NOTHING });
    // his setting off: his music plays on
    assert_eq!(desk_sound(DeskSoundMoment::Listening { opener: MicOpener::OnScreen }, false), DeskSound { avoid_call_mic: true, ..NOTHING });
}

#[test]
fn pressed_away_from_the_app_he_is_hands_free_and_his_music_still_pauses() {
    let away = desk_sound(DeskSoundMoment::Listening { opener: MicOpener::OffScreen }, true);
    assert_eq!(away, DeskSound { pause_media: true, voice_processing: true, ..NOTHING });
}

#[test]
fn a_call_listening_for_his_reply_lowers_his_music_and_cancels_the_speakers_echo() {
    for pause_music in [true, false] {
        let call = desk_sound(DeskSoundMoment::Listening { opener: MicOpener::Call }, pause_music);
        assert_eq!(call, DeskSound { lower_others: true, voice_processing: true, ..NOTHING }, "never paused by a call: {pause_music}");
    }
}

#[test]
fn the_computer_stays_awake_only_on_a_call() {
    assert!(desk_stays_awake(true));
    assert!(!desk_stays_awake(false));
}

#[test]
fn the_words_are_said_once_here() {
    let w = desk_sound_words();
    assert_eq!(w.pause_music, "Pause music while you talk");
    assert_eq!(w.open_settings, "Open Settings");
    assert!(w.awake_reason.starts_with("airband "), "{}", w.awake_reason);
}
