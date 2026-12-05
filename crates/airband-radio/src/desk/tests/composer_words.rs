//! The words around the box he types in ([`super::super::composer_words`]).
use super::*;

#[test]
fn how_the_tries_go_says_since_when_in_the_hosts_clock_or_only_that_it_is_trying() {
    assert_eq!(trying_line(Some("12:17".into()), "The relay says your computer is not connected.".into()), "Trying since 12:17. The relay says your computer is not connected.");
    assert_eq!(trying_line(None, "No answer.".into()), "Trying. No answer.", "with no time known, only that it is being tried");
}

#[test]
fn the_questions_name_the_agent() {
    assert_eq!(take_over_question("shop two".into()), "Take over shop two?");
    assert_eq!(mention_label("shop two".into()), "Send to shop two");
}

#[test]
fn every_word_around_the_box_says_something() {
    let words = composer_words();
    let all = [&words.attach, &words.photo_or_video, &words.file, &words.drop_to_attach, &words.paste, &words.paste_does, &words.hide, &words.link, &words.pasted_text, &words.remove, &words.send, &words.sending, &words.not_sent, &words.photo, &words.video, &words.on_its_way, &words.ready, &words.did_not_send, &words.try_again, &words.watch_and_trim, &words.not_smaller, &words.unread, &words.not_opened, &words.who_for, &words.send_to_nobody, &words.delete, &words.copy, &words.pick_agent, &words.take_over_and_send, &words.waiting_for_computer, &words.trying, &words.on_its_way_label, &words.not_delivered_label, &words.take_over, &words.taking_over, &words.take_over_means, &words.take_over_and_send_means, &words.cancel, &words.send_to_someone_else, &words.use_kept, &words.play, &words.pause, &words.start, &words.end];
    assert!(all.iter().all(|w| !w.trim().is_empty()), "a host draws each as it is: none is left for it to fill");
}
