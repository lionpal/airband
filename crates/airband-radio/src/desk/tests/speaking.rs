//! Talking and listening as a desktop app draws them ([`super::super::speaking`]).
use super::*;
use crate::choices::{ReadyStep, Readying};

#[test]
fn the_line_above_the_buttons_is_who_he_answers_then_what_the_radio_does_then_how_far_listening_has_got() {
    let readying = Readying { step: ReadyStep::Preparing { done: 1, of: 3 }, done: 0.5, step_ends: 0.6, line: "Getting listening ready \u{b7} 50%".into(), talking: String::new() };
    assert_eq!(voice_line(Some("to shop one \u{b7} tap here to undo".into()), RadioStatus::Listening, Some(readying.clone())).as_deref(), Some("to shop one \u{b7} tap here to undo"));
    assert_eq!(voice_line(None, RadioStatus::Listening, None).as_deref(), Some("listening \u{b7} tap to send"));
    assert_eq!(voice_line(None, RadioStatus::Sending, None).as_deref(), Some("sending"));
    assert_eq!(voice_line(None, RadioStatus::Speaking { agent: Some("a".into()), callsign: Some("shop one".into()) }, None).as_deref(), Some("shop one"));
    assert_eq!(voice_line(None, RadioStatus::Speaking { agent: None, callsign: None }, None).as_deref(), Some("airband"), "airband's own words");
    assert_eq!(voice_line(None, RadioStatus::Idle, Some(readying)).as_deref(), Some("Getting listening ready \u{b7} 50%"));
    assert_eq!(voice_line(None, RadioStatus::Idle, None), None);
}

#[test]
fn the_words_are_lit_to_the_end_of_the_word_being_said_by_the_clip_s_own_clock() {
    // "ship it now": words at 0, 5 and 8, said at 0, 300 and 600 ms
    let shown = |ms| caption_shown("ship it now".into(), vec![0, 5, 8], vec![0, 300, 600], ms);
    assert_eq!(shown(0), DeskCaption { said: "ship ".into(), coming: "it now".into() });
    assert_eq!(shown(450), DeskCaption { said: "ship it ".into(), coming: "now".into() });
    assert_eq!(shown(900), DeskCaption { said: "ship it now".into(), coming: String::new() }, "the last word runs to the end");
    // before its first word is said nothing is lit
    assert_eq!(caption_shown("go".into(), vec![0], vec![200], 100), DeskCaption { said: String::new(), coming: "go".into() });
    // timings past the text, or none at all, never go outside it
    assert_eq!(caption_shown("go".into(), vec![0, 40], vec![0, 10], 50).said, "go");
    assert_eq!(caption_shown("go".into(), Vec::new(), Vec::new(), 50).coming, "go");
}

#[test]
fn a_long_message_is_followed_along_keeping_a_little_of_what_was_said_in_view() {
    let text: String = (0..60).map(|i| format!("w{i:02} ")).collect();
    let starts: Vec<u32> = (0..60).map(|i| i * 4).collect();
    let at: Vec<u32> = (0..60).map(|i| i * 100).collect();
    let shown = caption_shown(text.clone(), starts, at, 4000);
    assert_eq!(shown.said.chars().count(), 70, "what was just said stays in view behind the word being said");
    assert!(shown.said.ends_with("w40 "), "lit to the end of the word being said: {:?}", shown.said);
    assert_eq!(shown.said.chars().count() + shown.coming.chars().count(), 140);
}

#[test]
fn the_hints_are_due_until_he_has_used_what_they_are_about() {
    assert!(mic_hint_due(0));
    assert!(mic_hint_due(2));
    assert!(!mic_hint_due(3), "after a few turns with it up he knows it");

    let day = 24 * 3600;
    let now = 100 * day;
    assert!(speaker_hint_due(0, 0, now), "never used, never shown");
    assert!(!speaker_hint_due(0, 5, now), "shown, and not used since: not again");
    assert!(!speaker_hint_due(now - day, 0, now), "used lately");
    assert!(speaker_hint_due(now - 40 * day, now - 50 * day, now), "used long ago, and not shown since");
    assert!(!speaker_hint_due(now - 40 * day, now - 39 * day, now), "shown since he last used it");
}

#[test]
fn the_speaker_hint_comes_when_an_agent_answers_something_he_said_this_run() {
    let said = |id: &str, at: u64, from: &str| ChatMessage { at, ..msg(id, at, from, "", false) };
    let since = 100;
    assert!(speaker_hint_now(vec![said("a", 120, "you"), said("b", 130, "shop one")], since));
    assert!(!speaker_hint_now(vec![said("a", 90, "you"), said("b", 130, "shop one")], since), "his message was before this run");
    assert!(!speaker_hint_now(vec![said("b", 130, "shop one"), said("a", 140, "you")], since), "the newest is his own");
    assert!(!speaker_hint_now(Vec::new(), since));
}

#[test]
fn the_words_for_a_refused_microphone_name_the_system_s_own_settings() {
    assert!(mic_refused("windows".into()).contains("desktop apps"));
    assert!(mic_refused("macos".into()).contains("System Settings"));
    assert!(mic_refused("ios".into()).starts_with("airband needs the microphone"));
    assert_eq!(mic_example("shop one".into()), "e.g. \u{201C}shop one, check the tests\u{201D}");
}
