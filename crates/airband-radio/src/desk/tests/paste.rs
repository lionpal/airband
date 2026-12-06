//! What he pasted goes with his next message, typed or said, to whoever that goes to, against a stand-in tower
//! ([`super::fake::FakeTower`]).
use super::fake::FakeTower;
use super::*;
use crate::desk::paste::{KeptPaste, PASTE_MOST};

fn link() -> String {
    "airband://pair?url=http%3A%2F%2F127.0.0.1%3A9&token=t1&name=computer%201".into()
}
/// One computer, whose tower answers nothing: what he sends stays in its outbox. What he pasted is kept in `dir`.
fn pasting(dir: &std::path::Path) -> (Desk, Arc<Radio>) {
    let host = Arc::new(Watching(std::sync::atomic::AtomicBool::new(true)));
    let tower: Arc<FakeTower> = Arc::default();
    let desk = Desk::through(dir.to_str().unwrap(), host, move |_| tower.clone());
    desk.shared.state.lock().unwrap().paste = KeptPaste::open(dir.to_str().unwrap());
    desk.set_links(vec![link()]);
    let radio = desk.shared.state.lock().unwrap().computers[0].radio.clone();
    (desk, radio)
}
fn last(radio: &Radio) -> String {
    radio.unsent().last().map(|o| o.text.clone()).unwrap_or_default()
}
fn composer(desk: &Desk) -> DeskComposer {
    looked(desk, None, None).composer
}

#[test]
fn what_he_pasted_goes_after_his_next_words_and_then_leaves_the_box() {
    let dir = temp_dir("paste-words");
    let (desk, radio) = pasting(&dir);
    desk.clipboard(5, true);
    assert!(composer(&desk).paste, "the way to paste is not offered");
    desk.paste("https://example.com/pr/12".into(), 5);
    let shown = composer(&desk);
    assert!(!shown.paste, "offered again for what he pasted");
    let chip = shown.pasted.expect("no chip for what he pasted");
    assert_eq!((chip.shown.as_str(), chip.link, chip.cut), ("example.com", true, false));
    assert_eq!(desk.send("have a look".into(), None, None, None), None);
    assert_eq!(last(&radio), "have a look\n\nhttps://example.com/pr/12");
    assert!(composer(&desk).pasted.is_none(), "what he pasted stayed after it went");
    // the next words go as they are
    assert_eq!(desk.send("thanks".into(), None, None, None), None);
    assert_eq!(last(&radio), "thanks");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn what_he_pasted_with_no_words_goes_as_the_message() {
    let dir = temp_dir("paste-alone");
    let (desk, radio) = pasting(&dir);
    desk.paste("  https://example.com/a \n".into(), 1);
    assert_eq!(desk.send(String::new(), None, None, None), None);
    assert_eq!(last(&radio), "https://example.com/a");
    // with nothing pasted, nothing typed sends nothing
    let before = radio.unsent().len();
    assert_eq!(desk.send(String::new(), None, None, None), None);
    assert_eq!(radio.unsent().len(), before);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn what_he_pasted_and_took_off_or_put_aside_does_not_go() {
    let dir = temp_dir("paste-off");
    let (desk, radio) = pasting(&dir);
    desk.paste("https://example.com/a".into(), 1);
    desk.unpaste();
    assert!(composer(&desk).pasted.is_none());
    let _ = desk.send("hello".into(), None, None, None);
    assert_eq!(last(&radio), "hello");
    // put aside: not offered again until the clipboard changes, and nothing attached
    desk.clipboard(2, true);
    desk.put_paste_aside(2);
    assert!(!composer(&desk).paste && composer(&desk).pasted.is_none());
    desk.clipboard(3, true);
    assert!(composer(&desk).paste);
    // a clipboard with no text offers nothing
    desk.clipboard(4, false);
    assert!(!composer(&desk).paste);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_quick_message_leaves_what_he_pasted_for_his_own_words() {
    let dir = temp_dir("paste-quick");
    let (desk, radio) = pasting(&dir);
    desk.paste("https://example.com/a".into(), 1);
    desk.quick("Continue".into(), "Keep going.".into(), None, None, None);
    assert_eq!(last(&radio), "Keep going.");
    assert!(composer(&desk).pasted.is_some(), "a quick message took what he pasted");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn words_that_could_go_nowhere_leave_what_he_pasted_by_the_box() {
    let desk = desk_of(State::default());
    desk.paste("https://example.com/a".into(), 1);
    assert_eq!(desk.send("look".into(), None, None, None), Some("look".into()));
    assert!(composer(&desk).pasted.is_some(), "what he pasted was lost with nowhere to go");
}

#[test]
fn what_he_pasted_is_kept_by_the_box_and_once_sent_in_the_outbox_across_launches() {
    let dir = temp_dir("paste-kept");
    let (desk, _) = pasting(&dir);
    desk.paste("https://example.com/a".into(), 9);
    desk.stop();
    drop(desk);
    let kept: serde_json::Value = serde_json::from_slice(&std::fs::read(dir.join("paste.json")).unwrap()).unwrap();
    assert_eq!(kept["schema"].as_str(), Some("airband.kept.paste/1"), "{kept}");
    // opened again: still by the box, and that clipboard still not offered
    let (desk, radio) = pasting(&dir);
    desk.clipboard(9, true);
    let shown = composer(&desk);
    assert_eq!((shown.pasted.map(|p| p.shown), shown.paste), (Some("example.com".to_string()), false));
    let _ = desk.send("see".into(), None, None, None);
    let id = radio.unsent().last().unwrap().id.clone();
    desk.stop();
    drop((desk, radio));
    // opened again: the message is in the outbox with what he pasted, and nothing is by the box
    let (desk, radio) = pasting(&dir);
    let kept = radio.unsent().into_iter().find(|o| o.id == id).expect("lost from the outbox");
    assert_eq!(kept.text, "see\n\nhttps://example.com/a");
    assert!(composer(&desk).pasted.is_none());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn what_he_pastes_past_the_most_is_cut_and_says_so() {
    let dir = temp_dir("paste-cut");
    let (desk, radio) = pasting(&dir);
    desk.paste("y".repeat(PASTE_MOST * 2), 1);
    let chip = composer(&desk).pasted.unwrap();
    assert!(chip.cut && chip.length as usize == PASTE_MOST);
    let _ = desk.send(String::new(), None, None, None);
    assert_eq!(last(&radio).chars().count(), PASTE_MOST);
    let _ = std::fs::remove_dir_all(&dir);
}
