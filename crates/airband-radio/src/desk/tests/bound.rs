//! What he attached belongs to the message he sent it with, from the moment he sends it: the tray is empty, and
//! nothing he does to the tray or sends later touches it.
use super::fake::FakeTower;
use super::*;
use airband_core::radio::wire::{Refusal, at};

/// A file in the tray, still being made ready on the phone, for the agent he is looking at.
fn preparing(desk: &Desk, agent: &str) -> String {
    desk.attach_later(None, None, Some(agent.into())).expect("a computer to send it to")
}
/// What is in the tray, by id.
fn tray(desk: &Desk) -> Vec<String> {
    desk.view().uploads.into_iter().map(|u| u.id).collect()
}
/// The message a file went with, by its id.
fn bound_to(desk: &Desk, file: &str) -> Option<String> {
    desk.shared.state.lock().unwrap().uploads.iter().find(|u| u.shown.id == file).and_then(|u| u.message.clone())
}
/// What waits in a radio's outbox: its words, and the files they take.
fn sent(radio: &Radio) -> Vec<(String, Vec<String>)> {
    radio.unsent().into_iter().map(|o| (o.text, o.attachments)).collect()
}
/// His line in the chat with these words, while it is on its way.
fn line(desk: &Desk, text: &str) -> ChatMessage {
    desk.view().feed.into_iter().find(|m| m.sending && m.text == text).unwrap_or_else(|| panic!("his line {text:?} is not shown"))
}
/// A file of his on its way to the first computer, as the phone made it ready: in the tray.
fn on_its_way(desk: &Desk, id: &str) {
    let mut state = desk.shared.state.lock().unwrap();
    let station = state.computers[0].id();
    let look = DeskLook { still: format!("/phone/{id}.jpg"), width: 1170, height: 2532, seconds: None, video: false };
    state.uploads_mut().push(Upload { shown: DeskUpload { id: id.into(), name: "photo-1.jpg".into(), sent: 3, total: 12, state: UploadState::Sending, why: None, part: None, look: Some(look.clone()) }, station, message: None, dropped: Arc::default(), file_path: String::new(), name: "photo-1.jpg".into(), look: Some(look) });
}
/// The file gets there: whatever waited for it goes.
fn arrives(desk: &Desk, id: &str) {
    let leaving = {
        let mut state = desk.shared.state.lock().unwrap();
        if let Some(u) = state.uploads_mut().iter_mut().find(|u| u.shown.id == id) {
            u.shown.state = UploadState::Ready;
        }
        settled(&mut state)
    };
    go(&desk.shared, leaving);
}

// He sends while a picture is still being made ready on the phone: it is that message's at once, and the tray is
// empty. The words wait for it rather than going without it.
#[test]
fn sent_while_still_being_made_ready_it_leaves_the_tray_with_the_message() {
    let desk = desk_of(two());
    let mini = desk.shared.state.lock().unwrap().computers[0].radio.clone();
    let photo = preparing(&desk, "shop two");
    assert_eq!(tray(&desk), std::slice::from_ref(&photo));
    assert_eq!(desk.view().uploads[0].state, UploadState::Preparing);
    assert_eq!(desk.send("mountains seem a bit low res".into(), None, None, Some("shop two".into())), None);
    assert!(tray(&desk).is_empty(), "the tray kept what went with the message");
    let id = line(&desk, "mountains seem a bit low res").id;
    assert_eq!(bound_to(&desk, &photo), Some(id));
    assert_eq!(desk.view().held, [photo]);
    assert!(sent(&mini).is_empty(), "the words went without the picture");
}

// Taking something off the tray after he sent never touches what he sent: the message keeps its picture, and
// it still goes with it.
#[test]
fn taking_it_off_the_tray_after_sending_leaves_the_message_as_it_was() {
    let desk = desk_of(two());
    let mini = desk.shared.state.lock().unwrap().computers[0].radio.clone();
    on_its_way(&desk, "p1");
    desk.send("look".into(), None, None, Some("shop two".into()));
    let before = line(&desk, "look");
    assert_eq!(before.pictures.len(), 1);
    // the cross on what was in the tray, and on something new he attached since
    let new = preparing(&desk, "shop two");
    desk.detach("p1".into());
    desk.detach(new);
    assert!(tray(&desk).is_empty());
    let after = line(&desk, "look");
    assert_eq!((after.id, after.pictures), (before.id.clone(), before.pictures));
    assert_eq!(bound_to(&desk, "p1"), Some(before.id));
    arrives(&desk, "p1");
    assert_eq!(sent(&mini), [("look".to_string(), vec!["p1".to_string()])]);
}

// What he sends next, to another agent on another computer, takes nothing of an earlier message: it goes as it
// is, and the earlier one keeps its picture and goes with it once it is there.
#[test]
fn the_next_message_to_another_agent_carries_nothing_of_an_earlier_one() {
    let desk = desk_of(two());
    let (mini, macbook) = {
        let state = desk.shared.state.lock().unwrap();
        (state.computers[0].radio.clone(), state.computers[1].radio.clone())
    };
    on_its_way(&desk, "p1");
    desk.send("mountains seem a bit low res".into(), None, None, Some("shop two".into()));
    let first = line(&desk, "mountains seem a bit low res");
    assert_eq!(desk.send("how is the build".into(), None, None, Some("ff one".into())), None);
    assert_eq!(sent(&macbook), [("how is the build".to_string(), Vec::new())]);
    assert!(!desk.shared.state.lock().unwrap().looks.contains_key(&macbook.unsent()[0].id), "the next message shows a picture of the earlier one");
    // the earlier one is as it was, and still waits for its picture
    assert_eq!(line(&desk, "mountains seem a bit low res").pictures, first.pictures);
    assert_eq!(bound_to(&desk, "p1"), Some(first.id));
    assert!(sent(&mini).is_empty());
    arrives(&desk, "p1");
    assert_eq!(sent(&mini), [("mountains seem a bit low res".to_string(), vec!["p1".to_string()])]);
    assert_eq!(sent(&macbook), [("how is the build".to_string(), Vec::new())]);
}

fn link(n: u8) -> String {
    format!("airband://pair?url=http%3A%2F%2F127.0.0.1%3A9&token=t{n}&name=computer%20{n}")
}
fn desk_with(tower: Arc<FakeTower>) -> (Desk, Arc<Radio>) {
    let host = Arc::new(Watching(std::sync::atomic::AtomicBool::new(true)));
    let desk = Desk::through("", host, move |_| tower.clone());
    desk.set_links(vec![link(1)]);
    let radio = desk.shared.state.lock().unwrap().computers[0].radio.clone();
    (desk, radio)
}
fn photo_file() -> std::path::PathBuf {
    let file = std::env::temp_dir().join(format!("airband-bound-{}.jpg", airband_core::encode::random_hex(6)));
    std::fs::write(&file, b"a small photo").unwrap();
    file
}
/// Wait a few seconds at most for `fact`.
fn until(fact: impl Fn() -> bool) -> bool {
    (0..300).any(|_| {
        let now = fact();
        if !now {
            thread::sleep(Duration::from_millis(10));
        }
        now
    })
}

// The phone finishes making a picture ready after he sent it: it goes to the message he sent it with, which
// shows it, and the words go with it once it is on his computer. The tray never has it back.
#[test]
fn made_ready_after_he_sent_it_it_goes_with_the_message_he_sent_it_with() {
    let tower = Arc::new(FakeTower::default());
    tower.answers::<at::Attachment>(&airband_core::radio::wire::AttachmentNext { next: 1 << 20 });
    let (desk, radio) = desk_with(tower);
    let photo = desk.attach_later(None, None, None).unwrap();
    desk.send("look at this".into(), None, None, None);
    let id = line(&desk, "look at this").id;
    let file = photo_file();
    let look = DeskLook { still: "/phone/still.jpg".into(), width: 1170, height: 2532, seconds: None, video: false };
    desk.attach_made(photo.clone(), file.display().to_string(), "photo-1.jpg".into(), Some(look)).unwrap();
    assert!(tray(&desk).is_empty(), "the tray had it back");
    assert!(until(|| radio.unsent().iter().any(|o| o.id == id)), "the words did not go once the picture got there");
    let o = radio.unsent().into_iter().find(|o| o.id == id).unwrap();
    assert_eq!((o.text.as_str(), o.attachments), ("look at this", vec![photo]));
    let line = desk.view().feed.into_iter().find(|m| m.id == id).unwrap();
    assert_eq!(line.pictures.iter().map(|p| p.on_phone.as_deref()).collect::<Vec<_>>(), [Some("/phone/still.jpg")]);
    assert!(desk.view().held.is_empty() && tray(&desk).is_empty());
    desk.stop();
    std::fs::remove_file(&file).ok();
}

// A picture that does not get there holds the message it went with: shown as not delivered, with why and the
// picture, to try again or delete. Nothing of his is let go: deleting gives his words back.
#[test]
fn a_picture_that_did_not_get_there_shows_on_its_message_to_try_again() {
    let tower = Arc::new(FakeTower::default());
    tower.refuses::<at::Attachment>(413, &Refusal::TooBig);
    let (desk, radio) = desk_with(tower.clone());
    let file = photo_file();
    let look = DeskLook { still: "/phone/still.jpg".into(), width: 1170, height: 2532, seconds: None, video: false };
    let photo = desk.attach(file.display().to_string(), "photo-1.jpg".into(), Some(look), None, None, None).unwrap();
    desk.send("look at this".into(), None, None, None);
    assert!(until(|| !desk.view().sending.is_empty()), "the failed picture is not shown on its message");
    let held = desk.view().sending.remove(0);
    assert_eq!(held.not_delivered.as_deref(), Some("Not delivered. The photo did not reach your computer. It is too big for your computer."));
    assert_eq!(held.pictures.len(), 1);
    assert!(desk.view().feed.iter().all(|m| m.id != held.id), "shown twice");
    assert!(tray(&desk).is_empty() && radio.unsent().is_empty());
    // tried again: sent again, for this message alone
    let asked = tower.asked_on::<at::Attachment>();
    desk.send_again(held.id.clone());
    assert!(until(|| tower.asked_on::<at::Attachment>() > asked && !desk.view().sending.is_empty()), "it was not sent again");
    assert_eq!(bound_to(&desk, &photo), Some(held.id.clone()));
    // deleted: his words come back, and the picture goes with the message
    assert_eq!(desk.discard_unsent(held.id).as_deref(), Some("look at this"));
    assert!(desk.view().sending.is_empty() && desk.view().held.is_empty() && radio.unsent().is_empty());
    desk.stop();
    std::fs::remove_file(&file).ok();
}

// Something he attaches after he sent is for his next message: when the message before it goes, it stays in the
// tray, even once it has reached his computer, and goes with the next thing he sends.
#[test]
fn what_he_attaches_after_sending_stays_for_his_next_message() {
    let desk = desk_of(two());
    let mini = desk.shared.state.lock().unwrap().computers[0].radio.clone();
    on_its_way(&desk, "p1");
    desk.send("look".into(), None, None, Some("shop two".into()));
    on_its_way(&desk, "p2");
    // the second gets there first: in the tray, armed for what he says next
    if let Some(u) = desk.shared.state.lock().unwrap().uploads_mut().iter_mut().find(|u| u.shown.id == "p2") {
        u.shown.state = UploadState::Ready;
    }
    mini.arm("p2".into());
    arrives(&desk, "p1");
    assert_eq!(sent(&mini), [("look".to_string(), vec!["p1".to_string()])]);
    assert_eq!(tray(&desk), ["p2"]);
    desk.send("and this".into(), None, None, Some("shop two".into()));
    assert_eq!(sent(&mini).pop(), Some(("and this".to_string(), vec!["p2".to_string()])));
    assert!(tray(&desk).is_empty() && mini.armed().is_empty());
}

#[test]
fn retrying_a_photo_that_could_not_be_prepared_never_sends_a_blank_message() {
    let desk = desk_of(two());
    let radio = desk.shared.state.lock().unwrap().computers[0].radio.clone();
    let photo = preparing(&desk, "shop two");
    let agent = Some("shop two".to_string());
    desk.send(String::new(), None, None, agent.clone());
    let id = bound_to(&desk, &photo).unwrap();
    desk.attach_unmade(photo, "Could not read the photo.".into());
    desk.send("second".into(), None, None, agent);
    desk.send_again(id.clone());
    assert!(radio.unsent().is_empty());
    assert_eq!(desk.view().sending[0].id, id);
    desk.discard_unsent(id);
    assert_eq!(sent(&radio), [("second".into(), vec![])]);
}
