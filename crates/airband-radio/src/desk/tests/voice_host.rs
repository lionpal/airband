//! A host's own sound, as every computer does it ([`super::super::voice_host`]).
use super::*;

#[test]
fn the_voice_catches_up_a_little_faster_only_after_a_real_stutter() {
    let c = voice_catch_up();
    // the Mac's: late by more than its buffers' give, then 12% faster to the end of the clip
    assert_eq!((c.late_ms, c.pace), (50, 1.12));
    assert!(c.pace > 1.0 && c.pace < 1.25, "faster, never so fast he cannot follow");
}

#[test]
fn a_sample_is_not_played_over_the_open_microphone_and_he_is_told_why() {
    assert_eq!(close_mic_for_sample(), "Close the microphone to hear the sample.");
}
