//! What attaching says beyond the box's words ([`super::super::attach_words`]).
use super::*;

#[test]
fn a_file_not_downloaded_names_the_drive_when_the_system_does() {
    assert_eq!(not_downloaded(Some("OneDrive".into())), "This could not be downloaded from OneDrive. Try again.");
    assert_eq!(not_downloaded(Some("  ".into())), "This could not be downloaded. Try again.", "a blank name is no name");
    assert_eq!(not_downloaded(None), "This could not be downloaded. Try again.");
}

#[test]
fn a_cloud_file_is_waited_for_a_while_and_not_for_ever() {
    assert_eq!(cloud_patience_seconds(), 600);
}

#[test]
fn an_arrow_moves_an_end_a_tenth_of_a_second_or_a_whole_one() {
    assert_eq!(trim_step(false), 0.1);
    assert_eq!(trim_step(true), 1.0);
}

#[test]
fn every_word_says_something() {
    let words = attach_words();
    assert!([&words.still_on_its_way, &words.send_attached].iter().all(|w| !w.trim().is_empty()));
}
