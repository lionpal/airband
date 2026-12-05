//! The way back to the newest line, and the talk button in front of a picture ([`super::super::reading_back`]).
use super::*;

#[test]
fn the_talk_button_under_a_picture_names_the_agent_then_follows_what_he_says() {
    let shut = picture_talk("shop two".into(), false, String::new());
    assert_eq!(shut.line, "tell shop two");
    assert_eq!(shut.label, "Talk to shop two about this picture");

    let open = picture_talk("shop two".into(), true, " ".into());
    assert_eq!(open.line, "listening", "nothing said yet");
    assert_eq!(open.label, voice_words().send_said, "open, it sends what he said, as the big button does");

    assert_eq!(picture_talk("shop two".into(), true, "make it bigger".into()).line, "make it bigger");
}

#[test]
fn the_way_back_to_the_newest_line_is_short_and_says_where_it_goes() {
    let words = reading_back_words();
    assert_eq!(words.latest, "latest");
    assert!(words.to_latest.contains("latest message"));
}
