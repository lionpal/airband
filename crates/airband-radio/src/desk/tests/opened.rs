//! What an address the app was opened with asks for, and the small words round the logo and the counts
//! ([`super::super::opened`]).
use super::*;

#[test]
fn talk_and_answer_addresses_open_the_microphone_and_every_other_is_a_pairing_link() {
    assert_eq!(opened_with("airband://talk".into()), OpenedWith::Talk);
    assert_eq!(opened_with("airband://answer?agent=shop%20two".into()), OpenedWith::Answer { agent: Some("shop two".into()) });
    assert_eq!(opened_with("airband://answer".into()), OpenedWith::Answer { agent: None }, "no agent named: whoever is waiting");
    assert_eq!(opened_with("airband://answer?agent=".into()), OpenedWith::Answer { agent: None });
    assert_eq!(opened_with("airband://pair?relay=x&secret=y".into()), OpenedWith::Pair);
    // the pairing says what is wrong with these, in its own words
    assert_eq!(opened_with("https://talk".into()), OpenedWith::Pair, "only an airband address asks to talk");
    assert_eq!(opened_with("not a link".into()), OpenedWith::Pair);
    assert_eq!(opened_with(String::new()), OpenedWith::Pair);
}

#[test]
fn a_count_is_written_out_up_to_99_and_with_a_plus_past_it() {
    assert_eq!(unread_count_words(0), "", "none: nothing is drawn");
    assert_eq!(unread_count_words(7), "7");
    assert_eq!(unread_count_words(99), "99");
    assert_eq!(unread_count_words(100), "99+");
    assert_eq!(unread_count_words(4000), "99+");
}

#[test]
fn pictures_on_their_way_are_read_as_one_thing() {
    assert_eq!(pictures_words(1), "Picture");
    assert_eq!(pictures_words(3), "3 pictures");
}
