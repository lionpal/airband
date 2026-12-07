//! Words the apps' screens say alike ([`super::super::host_words`]).
use super::*;

#[test]
fn the_who_for_card_and_the_viewer_say_how_many() {
    assert_eq!(send_to_all(3), "Send to all 3");
    assert_eq!(picture_place(2, 4), "2 of 4");
}
