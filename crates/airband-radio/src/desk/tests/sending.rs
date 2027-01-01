//! What his words take with them and where an answer from a notification goes, against stand-in towers
//! ([`super::fake::FakeTower`]).
use super::fake::FakeTower;
use super::*;
use airband_core::radio::wire::{Refusal, at};

fn link(n: u8) -> String {
    format!("airband://pair?url=http%3A%2F%2F127.0.0.1%3A9&token=t{n}&name=computer%20{n}")
}
fn desk_with(towers: Vec<(String, Arc<FakeTower>)>) -> Desk {
    let host = Arc::new(Watching(std::sync::atomic::AtomicBool::new(true)));
    Desk::through("", host, move |l| towers.iter().find(|(k, _)| k == l).map(|(_, t)| t.clone()).unwrap_or_default())
}
fn radio_of(desk: &Desk, link: &str) -> Arc<Radio> {
    desk.shared.state.lock().unwrap().computers.iter().find(|s| s.origin.link() == Some(link)).map(|s| s.radio.clone()).unwrap()
}

// A terminal once ran its own loop over what was unsent and decided for itself what "delivered" meant. The
// radio says, by what its outbox knows.
#[test]
fn sent_and_waited_for_the_radio_says_what_came_of_it() {
    use airband_core::radio::{Missed, NotReachable, Outcome, Undelivered};
    let radio_to = |tower: Arc<FakeTower>| {
        let host: Arc<dyn RadioHost> = Arc::new(Quiet);
        Radio::start_with(link(1), host.clone(), Arc::default(), Kept::open("", host), Some(tower)).unwrap()
    };
    let done = Arc::new(FakeTower::default());
    done.answers::<at::Utterance>(&Outcome::Answered { reply: Reply { say: "Sent to shop two.".into(), came: airband_core::radio::Came::Done, ..Reply::default() } });
    let radio = radio_to(done);
    assert!(matches!(radio.deliver_and_wait("ship it".into(), None), Waited::Delivered));
    radio.stop();
    let missed = Arc::new(FakeTower::default());
    missed.answers::<at::Utterance>(&Outcome::Answered { reply: Reply { undelivered: Some(Box::new(Undelivered::Missed { missed: vec![Missed { agent: "a1".into(), why: NotReachable::NoWayIn }] })), ..Reply::default() } });
    let radio = radio_to(missed);
    let Waited::NotDelivered { message } = radio.deliver_and_wait("ship it".into(), None) else { panic!("taken as delivered") };
    assert!(matches!(message.undelivered, Some(crate::NotDelivered::Agents { .. })));
    radio.stop();
}

// Only his own next words take the files he attached and the question he was asked; a button, a command
// or words sent on to another agent go as they are and leave both for him.
#[test]
fn only_his_own_next_words_take_his_files_and_his_question() {
    let desk = desk_with(vec![(link(1), Arc::default())]);
    desk.set_links(vec![link(1)]);
    let radio = radio_of(&desk, &link(1));
    desk.stop();
    radio.session.arm("f1".into());
    radio.session.asked(&Reply { question: Some(airband_core::ids::QuestionId::new("q1")), ..Reply::default() });
    radio.queue_as(Outgoing::of("Keep going.".into()), Carry::Nothing);
    let first = radio.unsent().last().cloned().unwrap();
    assert!(first.attachments.is_empty() && first.answers.is_none(), "a command took his files or his question");
    radio.queue("yes".into(), None, None, None);
    let second = radio.unsent().last().cloned().unwrap();
    assert_eq!((second.attachments, second.answers), (vec!["f1".to_string()], Some("q1".to_string())));
}

// An answer from a notification goes to the computer the notification came from, by its id, and
// nowhere else; one whose computer is gone is told as that, and the question stays waiting on him.
#[test]
fn a_notification_answer_goes_only_to_the_computer_it_came_from() {
    let (one, two) = (Arc::new(FakeTower::default()), Arc::new(FakeTower::default()));
    two.refuses::<at::Utterance>(409, &Refusal::Told { reason: "That question was closed.".into() });
    let desk = desk_with(vec![(link(1), one.clone()), (link(2), two.clone())]);
    desk.set_links(vec![link(1), link(2)]);
    let got = desk.answer_now(station_id(&link(2)).to_string(), "m1".into(), "yes".into(), None);
    let gone = desk.answer_now("not-a-computer".into(), "m2".into(), "yes".into(), None);
    let answered = desk.shared.state.lock().unwrap().answered.clone();
    let kept: Vec<(String, Option<crate::NotDelivered>)> = radio_of(&desk, &link(2)).unsent().into_iter().map(|o| (o.text, o.undelivered)).collect();
    desk.stop();
    assert_eq!(got, AnswerOutcome::Refused { why: "That question was closed. It\u{2019}s in the chat to try again.".into() });
    // what he answered is kept in the chat as not delivered, never let go
    assert_eq!(kept, [("yes".to_string(), Some(crate::NotDelivered::Refused { why: "That question was closed.".into() }))]);
    assert_eq!(one.asked_on::<at::Utterance>(), 0, "it went to another computer");
    assert!(matches!(gone, AnswerOutcome::NotPaired { .. }));
    assert!(!answered.contains("m1") && !answered.contains("m2"), "an answer that never went was taken as given");
}

// Words waiting for their files go when the last file has got there, not on a clock. One that failed holds them
// (they are not delivered, to try again); words he sent after them to the same computer wait behind them.
#[test]
fn words_waiting_for_files_go_once_every_file_has_got_there() {
    let mut state = two();
    let station = state.computers[0].id();
    let upload = |state: UploadState| Upload { shown: DeskUpload { id: "f1".into(), name: "a.jpg".into(), sent: 0, total: 1, state, why: None, part: None, look: None }, station: station.clone(), message: Some("w1".into()), dropped: Arc::default(), file_path: String::new(), name: "a.jpg".into(), look: None };
    let words = |id: &str, text: &str| AfterFiles { id: id.into(), station: station.clone(), out: Outgoing { id: id.into(), ..Outgoing::of(text.into()) }, said: None };
    state.uploads.push(upload(UploadState::Sending));
    state.after_files = vec![words("w1", "look"), words("w2", "and this")];
    assert!(settled(&mut state).is_empty(), "words went before the file got there");
    state.uploads[0].shown.state = UploadState::Failed;
    assert!(settled(&mut state).is_empty(), "words went without a file that failed");
    assert!(why_held(&state, "w1").is_some_and(|why| why.starts_with("Not delivered.")));
    state.uploads[0].shown.state = UploadState::Ready;
    let desk = desk_of(state);
    let leaving = settled(&mut desk.shared.state.lock().unwrap());
    go(&desk.shared, leaving);
    let state = desk.shared.state.lock().unwrap();
    let went: Vec<_> = state.computers[0].radio.unsent().into_iter().map(|o| (o.text, o.attachments)).collect();
    assert_eq!(went, [("look".to_string(), vec!["f1".to_string()]), ("and this".to_string(), Vec::new())]);
    assert!(state.after_files.is_empty() && state.uploads.is_empty());
}

// A message his computer took half an hour ago and keeps answering "taken" for ends, he is told, and it no longer
// holds up what he says after it. One he wrote hours ago that his computer has only now taken (the relay kept it
// while the computer slept) is given its half hour from now.
#[test]
fn a_message_his_computer_only_ever_says_it_has_ends_and_he_is_told() {
    let tower = Arc::new(FakeTower::default());
    tower.answers::<at::Utterance>(&airband_core::radio::Outcome::Taken);
    let desk = desk_with(vec![(link(1), tower.clone())]);
    desk.set_links(vec![link(1)]);
    let radio = radio_of(&desk, &link(1));
    let long_ago = now_ms() - crate::store::OUTBOX_EXPIRY_MS - 1000;
    radio.queue_as(Outgoing { at: now_ms(), stage: Stage::Taken, taken_at: Some(long_ago), ..Outgoing::of("old".into()) }, Carry::Nothing);
    radio.queue_as(Outgoing { at: long_ago, stage: Stage::Left, ..Outgoing::of("slept".into()) }, Carry::Nothing);
    let find = |text: &str| radio.unsent().into_iter().find(|o| o.text == text);
    let mut ended = None;
    for _ in 0..300 {
        ended = find("old").and_then(|o| o.undelivered);
        if ended.is_some() && find("slept").is_some_and(|o| o.stage == Stage::Taken) {
            break;
        }
        thread::sleep(Duration::from_millis(10));
    }
    desk.stop();
    assert_eq!(ended, Some(crate::NotDelivered::NeverSettled));
    let slept = find("slept").expect("still waiting for what came of it");
    assert_eq!((slept.stage, slept.undelivered), (Stage::Taken, None), "taken just now, so not given up on");
    assert!(slept.taken_at.is_some_and(|t| t > long_ago));
}

// A picture whose parts stop moving forward before the last is only part of one: none
// of it is kept, and he is told.
#[test]
fn a_picture_that_stops_coming_part_way_is_not_kept_as_the_whole() {
    let tower = Arc::new(FakeTower::default());
    tower.answers::<at::Picture>(&airband_core::radio::PicturePart { data: airband_core::encode::base64(b"\xff\xd8 half"), next: 0, done: false, total: None });
    let desk = desk_with(vec![(link(1), tower.clone())]);
    desk.set_links(vec![link(1)]);
    let radio = radio_of(&desk, &link(1));
    let id = airband_core::encode::random_hex(8);
    let got = radio.picture(id.clone());
    desk.stop();
    assert!(matches!(&got, Err(RadioError::Told { reason }) if reason == "Your computer sent only part of that picture."), "{got:?}");
    assert!(!radio.store.pictures().join(format!("{id}.jpg")).exists(), "part of a picture was kept as the whole");
}

/// A stand-in tower that has `file` as a picture's copy: each part from where it is asked, after `wait` (the
/// round trip through a relay), saying how long the whole is when `says_total`, as a tower since it did. How many
/// parts were being asked for at once, at most, is counted.
fn serving(file: Vec<u8>, says_total: bool, wait: Duration) -> (Arc<FakeTower>, Arc<std::sync::atomic::AtomicUsize>) {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let tower = Arc::new(FakeTower::default());
    let (now, most) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
    let counted = most.clone();
    tower.makes_by_query::<at::Picture>(move |q| {
        most.fetch_max(now.fetch_add(1, Ordering::SeqCst) + 1, Ordering::SeqCst);
        thread::sleep(wait);
        now.fetch_sub(1, Ordering::SeqCst);
        let from = (q.from as usize).min(file.len());
        let to = (from + airband_core::radio::PICTURE_PART).min(file.len());
        Ok(airband_core::radio::PicturePart { data: airband_core::encode::base64(&file[from..to]), next: to as u32, done: to >= file.len(), total: says_total.then_some(file.len() as u64) })
    });
    (tower, counted)
}
/// A picture's copy `parts` parts long and a little more, each byte telling where it is.
fn copy_of(parts: usize) -> Vec<u8> {
    (0..airband_core::radio::PICTURE_PART * parts + 1000).map(|i| (i % 251) as u8).collect()
}
fn fetched(tower: Arc<FakeTower>) -> (Result<String, RadioError>, Vec<String>) {
    let desk = desk_with(vec![(link(1), tower.clone())]);
    desk.set_links(vec![link(1)]);
    let radio = radio_of(&desk, &link(1));
    let got = radio.picture(airband_core::encode::random_hex(8));
    desk.stop();
    let asked = tower.asked.lock().unwrap().iter().map(|(_, p)| p.clone()).filter(|p| p.starts_with("/v1/radio/picture/")).collect();
    (got, asked)
}

// A picture many parts long, from a tower that says how long it is, is asked for several parts at once, and comes
// whole and in order, each part asked for once.
#[test]
fn a_picture_of_many_parts_is_asked_for_several_at_once_and_comes_whole_and_in_order() {
    let file = copy_of(13);
    let (tower, most) = serving(file.clone(), true, Duration::from_millis(30));
    let (got, asked) = fetched(tower);
    let kept = std::fs::read(got.unwrap()).unwrap();
    assert!(kept == file, "{} bytes kept of {}, or out of order", kept.len(), file.len());
    assert!(most.load(std::sync::atomic::Ordering::SeqCst) > 1, "its parts were asked for one at a time");
    assert_eq!(asked.len(), 14, "each part once: {asked:?}");
}

// A tower from before parts said how long the whole is still has its pictures fetched, one part after another.
#[test]
fn a_picture_from_a_tower_that_does_not_say_its_length_comes_one_part_after_another() {
    let file = copy_of(3);
    let (tower, most) = serving(file.clone(), false, Duration::from_millis(5));
    let (got, asked) = fetched(tower);
    assert!(std::fs::read(got.unwrap()).unwrap() == file);
    assert_eq!((most.load(std::sync::atomic::Ordering::SeqCst), asked.len()), (1, 4));
}

// A file that did not get there says why, for the tray to show.
#[test]
fn a_file_that_did_not_get_there_keeps_why() {
    let tower = Arc::new(FakeTower::default());
    tower.refuses::<at::Attachment>(413, &Refusal::TooBig);
    let desk = desk_with(vec![(link(1), tower.clone())]);
    desk.set_links(vec![link(1)]);
    let file = std::env::temp_dir().join(format!("airband-upload-{}.png", airband_core::encode::random_hex(6)));
    std::fs::write(&file, b"not much").unwrap();
    desk.attach(file.display().to_string(), "a.png".into(), None, None, None, None).unwrap();
    let mut shown = None;
    for _ in 0..300 {
        shown = desk.shared.state.lock().unwrap().uploads.first().map(|u| u.shown.clone()).filter(|u| u.state == UploadState::Failed);
        if shown.is_some() {
            break;
        }
        thread::sleep(Duration::from_millis(10));
    }
    desk.stop();
    std::fs::remove_file(&file).ok();
    assert_eq!(shown.and_then(|u| u.why).as_deref(), Some("It is too big for your computer."));
}

// Something said aloud that the tower took and then refuses for good ends with the refusal at
// once: it is not asked about for a minute and a half and then given up on in silence.
#[test]
fn a_spoken_message_refused_after_it_was_taken_ends_with_the_refusal() {
    let tower = Arc::new(FakeTower::default());
    tower.first::<at::Utterance>(&airband_core::radio::Outcome::Taken).refuses::<at::Utterance>(409, &Refusal::Told { reason: "That question was closed.".into() });
    let desk = desk_with(vec![(link(1), tower.clone())]);
    desk.set_links(vec![link(1)]);
    let radio = radio_of(&desk, &link(1));
    let began = std::time::Instant::now();
    let got = radio.link.say_and_wait(&Outgoing::of("yes".into()).utterance());
    desk.stop();
    assert!(matches!(&got, Err(crate::link::LinkError::Refused(Refusal::Told { .. }))), "{got:?}");
    assert!(began.elapsed() < Duration::from_secs(10), "it kept asking after a refusal for good");
}

// The trail names each request by its endpoint: the id of a picture or a message is never in it.
#[test]
fn the_trail_never_holds_the_id_a_request_names() {
    let tower = Arc::new(FakeTower::default());
    let desk = desk_with(vec![(link(1), tower.clone())]);
    desk.set_links(vec![link(1)]);
    let radio = radio_of(&desk, &link(1));
    let id = airband_core::encode::random_hex(8);
    radio.picture(id.clone()).ok();
    let (trail, lines) = (radio.link_trail(), radio.link.lines());
    desk.stop();
    assert!(lines.iter().any(|l| matches!(l, crate::link::Line::Step(s) if s.what == crate::link::what_of::<at::Picture>())), "the failed request is not in the trail: {trail:?}");
    assert!(trail.iter().all(|l| !l.contains(&id)), "{trail:?}");
}

// Words he sends while a file he attached is still on its way wait for it, shown in the chat as waiting, and
// are never sent ahead of it. More words meanwhile wait behind them, in the order he said them, and never take
// that file.
#[test]
fn words_sent_while_a_file_is_on_its_way_wait_for_it() {
    let desk = desk_with(vec![(link(1), Arc::default())]);
    desk.set_links(vec![link(1)]);
    let radio = radio_of(&desk, &link(1));
    let station = desk.shared.state.lock().unwrap().computers[0].id().clone();
    desk.shared.state.lock().unwrap().uploads.push(Upload { shown: DeskUpload { id: "f1".into(), name: "a.mov".into(), sent: 0, total: 9, state: UploadState::Sending, why: None, part: None, look: None }, station, message: None, dropped: Arc::default(), file_path: String::new(), name: "a.mov".into(), look: None });
    assert_eq!(desk.send("look at this".into(), None, None, None), None);
    assert!(radio.unsent().is_empty(), "the words went ahead of the file");
    // shown as his line, on its way, from the moment he sent them
    let waiting = desk.view().feed.into_iter().filter(|m| m.sending).map(|m| m.text).collect::<Vec<_>>();
    assert_eq!(waiting, ["look at this"]);
    assert_eq!(desk.send("and this".into(), None, None, None), None, "words were put back while others waited");
    assert!(radio.unsent().is_empty(), "later words went ahead of earlier ones");
    // the file gets there: both go, in order, the file with the first alone, and nothing is left waiting
    let leaving = {
        let mut state = desk.shared.state.lock().unwrap();
        state.uploads[0].shown.state = UploadState::Ready;
        settled(&mut state)
    };
    go(&desk.shared, leaving);
    let went: Vec<(String, Vec<String>)> = radio.unsent().into_iter().map(|o| (o.text, o.attachments)).collect();
    assert_eq!(went, [("look at this".to_string(), vec!["f1".to_string()]), ("and this".to_string(), Vec::new())]);
    assert!(desk.shared.state.lock().unwrap().after_files.is_empty());
    desk.stop();
}

#[test]
fn a_file_with_no_computer_to_go_to_is_answered_with_why_and_never_shown_as_on_its_way() {
    // a file attached with no computer paired was given an id and went nowhere, with nothing said
    let desk = desk_with(Vec::new());
    assert_eq!(desk.attach("/nowhere/a.png".into(), "a.png".into(), None, None, None, None), Err(RadioError::no_computer()));
    assert!(desk.view().uploads.is_empty());
}

// A picture or video he sends shows in his line from the first frame, at its own shape, as the phone has it,
// with how far it has got; once his computer's chat has the line, the same line keeps the same picture at the
// same size. A video is kept on the phone as he sends it, and plays from there.
#[test]
fn what_he_attaches_shows_in_his_line_at_its_shape_from_the_moment_he_sends_it() {
    let desk = desk_with(vec![(link(1), Arc::default())]);
    desk.set_links(vec![link(1)]);
    let radio = radio_of(&desk, &link(1));
    let station = desk.shared.state.lock().unwrap().computers[0].id().clone();
    let source = std::env::temp_dir().join(format!("airband-clip-{}.mp4", airband_core::encode::random_hex(6)));
    std::fs::write(&source, b"twelve bytes").unwrap();
    let up = airband_core::encode::random_hex(12);
    let kept = radio.store.video(&up);
    let look = DeskLook { still: "/phone/clip.jpg".into(), width: 1080, height: 1920, seconds: Some(12.5), video: true };
    desk.shared.state.lock().unwrap().changing().uploads.push(Upload { shown: DeskUpload { id: up.clone(), name: "a.mov".into(), sent: 3, total: 12, state: UploadState::Sending, why: None, part: None, look: Some(look.clone()) }, station, message: None, dropped: Arc::default(), file_path: source.display().to_string(), name: "a.mov".into(), look: Some(look.clone()) });
    assert_eq!(desk.send("look at this".into(), None, None, None), None);
    // waiting for the file: his line, with the video as the phone has it, a quarter of the way there, and the
    // video itself kept on the phone
    let line = desk.view().feed.into_iter().find(|m| m.sending).expect("his line is not shown");
    let id = line.id.clone();
    let video = ChatVideo { id: up.clone(), bytes: 12, on_phone: Some(kept.display().to_string()) };
    assert_eq!(line.pictures, [ChatPicture { id: up.clone(), width: 1080, height: 1920, on_phone: Some("/phone/clip.jpg".into()), seconds: Some(12.5), sent: Some(0.25), video: Some(video.clone()) }]);
    assert_eq!(std::fs::read(&kept).unwrap(), b"twelve bytes");
    // the file gets there and the words go: the same line, under the same id, with the same picture
    let leaving = {
        let mut state = desk.shared.state.lock().unwrap();
        state.changed();
        state.uploads[0].shown.state = UploadState::Ready;
        settled(&mut state)
    };
    assert_eq!(leaving.len(), 1, "the words were not let go");
    go(&desk.shared, leaving);
    let o = radio.unsent().into_iter().find(|o| o.text == "look at this").expect("the words did not go");
    assert_eq!(o.id, id, "the words went under another id than the line he saw");
    let line = desk.view().feed.into_iter().find(|m| m.id == id).unwrap();
    assert_eq!((line.sending, line.pictures[0].width, line.pictures[0].height, line.pictures[0].on_phone.as_deref(), line.pictures[0].sent), (true, 1080, 1920, Some("/phone/clip.jpg"), None));
    // his computer's chat has it, with its own copy: still the phone's picture, at the same size, and its id,
    // and the video still plays from the phone
    let theirs = ChatVideo { id: up.clone(), bytes: 12, on_phone: None };
    desk.shared.state.lock().unwrap().changing().computers[0].messages.push(ChatMessage { his: true, pictures: vec![ChatPicture { id: "p9".into(), width: 540, height: 960, on_phone: None, seconds: None, sent: None, video: Some(theirs) }], ..msg(&id, 50, "you", "", false) });
    let line = desk.view().feed.into_iter().find(|m| m.id == id).unwrap();
    assert!(!line.sending);
    assert_eq!(line.pictures, [ChatPicture { id: "p9".into(), width: 1080, height: 1920, on_phone: Some("/phone/clip.jpg".into()), seconds: Some(12.5), sent: None, video: Some(video.clone()) }]);
    // played, it is the file on the phone, and nothing is asked of his computer
    desk.open_video(id.clone(), video);
    assert_eq!(desk.view().videos.get(&up), Some(&DeskVideo::Here { path: kept.display().to_string() }));
    desk.stop();
    let _ = std::fs::remove_file(&source);
    let _ = std::fs::remove_file(&kept);
}

// A file with no picture (a PDF) shows in his line as a chip, by the name he picked it under and its size, with
// how far it has got, from the moment he sends it; once the phone lets go of it, by the name his computer's chat
// gives it.
#[test]
fn a_file_with_no_picture_shows_in_his_line_by_name_and_size() {
    let desk = desk_with(vec![(link(1), Arc::default())]);
    desk.set_links(vec![link(1)]);
    let station = desk.shared.state.lock().unwrap().computers[0].id().clone();
    let up = airband_core::encode::random_hex(12);
    desk.shared.state.lock().unwrap().changing().uploads.push(Upload { shown: DeskUpload { id: up.clone(), name: "Q3 report.pdf".into(), sent: 3, total: 12, state: UploadState::Sending, why: None, part: None, look: None }, station, message: None, dropped: Arc::default(), file_path: String::new(), name: "Q3 report.pdf".into(), look: None });
    assert_eq!(desk.send("see the report".into(), None, None, None), None);
    let line = desk.view().feed.into_iter().find(|m| m.sending).expect("his line is not shown");
    assert!(line.pictures.is_empty(), "a file with no picture is shown with none");
    assert_eq!(line.files, [ChatFile { name: "Q3 report.pdf".into(), bytes: 12, sent: Some(0.25), id: None }]);
    // his computer's chat has the line, the file by the name it keeps it under; the phone still holds its own
    let id = line.id.clone();
    let theirs = ChatFile { name: "Q3-report.pdf".into(), bytes: 12, sent: None, id: None };
    desk.shared.state.lock().unwrap().changing().computers[0].messages.push(ChatMessage { his: true, files: vec![theirs.clone()], ..msg(&id, 50, "you", "", false) });
    assert_eq!(desk.view().feed.into_iter().find(|m| m.id == id).unwrap().files[0].name, "Q3 report.pdf");
    // let go of by the phone: as his computer has it
    desk.shared.state.lock().unwrap().changing().looks_mut().clear();
    assert_eq!(desk.view().feed.into_iter().find(|m| m.id == id).unwrap().files, [theirs]);
    desk.stop();
}

#[test]
fn a_file_larger_than_his_computer_takes_is_refused_before_any_of_it_goes() {
    let desk = desk_with(vec![(link(1), Arc::default())]);
    desk.set_links(vec![link(1)]);
    let big = std::env::temp_dir().join(format!("airband-big-{}.zip", airband_core::encode::random_hex(6)));
    // sparse: as large as it says, with nothing written
    std::fs::File::create(&big).unwrap().set_len(airband_core::radio::rules::ATTACHMENT_MOST + 1).unwrap();
    let refused = desk.attach(big.display().to_string(), "big.zip".into(), None, None, None, None).unwrap_err();
    assert_eq!(refused.said(), "This file is over 600 MB, too big to send.");
    assert!(desk.view().uploads.is_empty(), "nothing of it was shown as on its way");
    desk.stop();
    let _ = std::fs::remove_file(&big);
}

/// Wait until the view says the video `id` is no longer on its way.
fn video_settled(desk: &Desk, id: &str) -> Option<DeskVideo> {
    for _ in 0..300 {
        match desk.view().videos.get(id) {
            Some(DeskVideo::Loading { .. }) | None => std::thread::sleep(Duration::from_millis(10)),
            Some(v) => return Some(v.clone()),
        }
    }
    None
}

// A video that is not on the phone (sent from another device, or let go) is fetched from his computer when he
// plays it, kept, and plays from the phone from then on: the next time nothing is asked.
#[test]
fn a_video_not_on_the_phone_is_fetched_from_his_computer_once_and_kept() {
    let tower = Arc::new(FakeTower::default());
    tower.answers::<at::Video>(&airband_core::radio::PicturePart { data: airband_core::encode::base64(b"a whole clip"), next: 12, done: true, total: None });
    let desk = desk_with(vec![(link(1), tower.clone())]);
    desk.set_links(vec![link(1)]);
    let radio = radio_of(&desk, &link(1));
    let vid = airband_core::encode::random_hex(12);
    let video = ChatVideo { id: vid.clone(), bytes: 12, on_phone: None };
    desk.shared.state.lock().unwrap().changing().computers[0].messages.push(ChatMessage { pictures: vec![ChatPicture { id: "p1".into(), width: 540, height: 960, on_phone: None, seconds: None, sent: None, video: Some(video.clone()) }], ..msg("m1", 50, "shop one", "shop", false) });
    let shown = |desk: &Desk| desk.view().feed.into_iter().find(|m| m.id == "m1").unwrap().pictures[0].video.clone().unwrap();
    assert_eq!(shown(&desk).on_phone, None, "a video not fetched yet is not on the phone");
    desk.open_video("m1".into(), video.clone());
    let kept = radio.store.video(&vid);
    assert_eq!(video_settled(&desk, &vid), Some(DeskVideo::Here { path: kept.display().to_string() }));
    assert_eq!(std::fs::read(&kept).unwrap(), b"a whole clip");
    assert_eq!(shown(&desk).on_phone, Some(kept.display().to_string()), "a video fetched once is on the phone");
    desk.open_video("m1".into(), shown(&desk));
    assert_eq!(tower.asked_on::<at::Video>(), 1, "a video on the phone was asked for again");
    desk.stop();
    let _ = std::fs::remove_file(&kept);
}

// A video whose parts leave a hole is not kept as the whole: he is told, and can ask again.
#[test]
fn a_video_that_stops_coming_part_way_is_not_kept_and_says_why() {
    let tower = Arc::new(FakeTower::default());
    tower.answers::<at::Video>(&airband_core::radio::PicturePart { data: airband_core::encode::base64(b"half"), next: 4, done: false, total: None });
    let desk = desk_with(vec![(link(1), tower.clone())]);
    desk.set_links(vec![link(1)]);
    let radio = radio_of(&desk, &link(1));
    let vid = airband_core::encode::random_hex(12);
    let video = ChatVideo { id: vid.clone(), bytes: 400_000, on_phone: None };
    desk.shared.state.lock().unwrap().changing().computers[0].messages.push(ChatMessage { pictures: vec![ChatPicture { id: "p1".into(), width: 1, height: 1, on_phone: None, seconds: None, sent: None, video: Some(video.clone()) }], ..msg("m1", 50, "shop one", "shop", false) });
    desk.open_video("m1".into(), video);
    assert_eq!(video_settled(&desk, &vid), Some(DeskVideo::Failed { why: "Your computer sent only part of that video.".into() }));
    desk.stop();
    assert!(!radio.store.video(&vid).exists(), "part of a video was kept as the whole");
    assert!(!airband_io::files::beside(&radio.store.video(&vid), ".part").exists(), "what came of it was left behind");
}

/// Wait until the view says the file `id` is no longer on its way.
fn file_settled(desk: &Desk, id: &str) -> Option<DeskVideo> {
    for _ in 0..300 {
        match desk.view().files.get(id) {
            Some(DeskVideo::Loading { .. }) | None => std::thread::sleep(Duration::from_millis(10)),
            Some(v) => return Some(v.clone()),
        }
    }
    None
}

// A file an agent sent him is fetched from his computer when he opens it, kept under its own name (so what opens
// it knows its kind), and opens from the phone from then on; one he attached has no id, and nothing is asked.
#[test]
fn a_file_an_agent_sent_is_fetched_from_his_computer_once_and_kept_and_a_broken_one_says_why() {
    let tower = Arc::new(FakeTower::default());
    tower.answers::<at::File>(&airband_core::radio::PicturePart { data: airband_core::encode::base64(b"%PDF report"), next: 11, done: true, total: None });
    let desk = desk_with(vec![(link(1), tower.clone())]);
    desk.set_links(vec![link(1)]);
    let radio = radio_of(&desk, &link(1));
    let id = airband_core::encode::random_hex(12);
    let file = ChatFile { name: "Q3-report.pdf".into(), bytes: 11, sent: None, id: Some(id.clone()) };
    desk.shared.state.lock().unwrap().changing().computers[0].messages.push(ChatMessage { files: vec![file.clone()], ..msg("m1", 50, "shop one", "shop", false) });
    assert_eq!(desk.view().feed.into_iter().find(|m| m.id == "m1").unwrap().files, std::slice::from_ref(&file), "the line has it, with its id");
    desk.open_file("m1".into(), file.clone());
    let kept = radio.store.file(&id, "Q3-report.pdf");
    assert!(kept.display().to_string().ends_with(".pdf"));
    assert_eq!(file_settled(&desk, &id), Some(DeskVideo::Here { path: kept.display().to_string() }));
    assert_eq!(std::fs::read(&kept).unwrap(), b"%PDF report");
    desk.open_file("m1".into(), file.clone());
    assert_eq!(file_settled(&desk, &id), Some(DeskVideo::Here { path: kept.display().to_string() }));
    assert_eq!(tower.asked_on::<at::File>(), 1, "a file on the phone was asked for again");
    desk.open_file("m1".into(), ChatFile { id: None, ..file });
    assert_eq!(tower.asked_on::<at::File>(), 1, "one he attached is his phone's own");
    let _ = std::fs::remove_file(&kept);
    // parts that leave a hole: not kept, and he is told
    tower.answers::<at::File>(&airband_core::radio::PicturePart { data: airband_core::encode::base64(b"half"), next: 4, done: false, total: None });
    let broken = airband_core::encode::random_hex(12);
    let file = ChatFile { name: "big.zip".into(), bytes: 400_000, sent: None, id: Some(broken.clone()) };
    desk.open_file("m1".into(), file);
    assert_eq!(file_settled(&desk, &broken), Some(DeskVideo::Failed { why: "Your computer sent only part of that file.".into() }));
    desk.stop();
    assert!(!radio.store.file(&broken, "big.zip").exists(), "part of a file was kept as the whole");
}

// Where a video plays from is decided by what is on the phone: the file the line says, else one fetched before,
// else his computer.
#[test]
fn a_video_plays_from_the_phone_when_it_is_there_and_from_his_computer_when_not() {
    let dir = temp_dir("video-from");
    let (said, fetched) = (dir.join("said.mp4"), dir.join("fetched.mp4"));
    let video = |on_phone: Option<&std::path::Path>| ChatVideo { id: "ab".into(), bytes: 1, on_phone: on_phone.map(|p| p.display().to_string()) };
    assert_eq!(reading::video_from(&video(Some(&said)), Some(&fetched)), reading::VideoFrom::Computer, "nothing is on the phone");
    std::fs::write(&fetched, b"x").unwrap();
    assert_eq!(reading::video_from(&video(Some(&said)), Some(&fetched)), reading::VideoFrom::Phone(fetched.display().to_string()));
    std::fs::write(&said, b"x").unwrap();
    assert_eq!(reading::video_from(&video(Some(&said)), Some(&fetched)), reading::VideoFrom::Phone(said.display().to_string()));
    assert_eq!(reading::video_from(&video(None), None), reading::VideoFrom::Computer);
    let _ = std::fs::remove_dir_all(&dir);
}

// Stop exactly between taking a ready upload from the tray and finishing its disk write.
// A second tap can finish first, but it must never get ahead of the picture.
#[test]
fn a_second_send_cannot_overtake_the_upload_handoff() {
    let state = two();
    let station = state.computers[0].id();
    let radio = state.computers[0].radio.clone();
    let desk = desk_of(state);
    let agent = Some("shop two".to_string());
    desk.look(None, agent.clone());
    desk.shared.state.lock().unwrap().uploads.push(upload_on(&station, "photo", UploadState::Sending));
    desk.send("first".into(), None, None, agent.clone());
    let first = desk.view().feed.last().unwrap().id.clone();
    let leaving = {
        let mut state = desk.shared.state.lock().unwrap();
        state.uploads_mut()[0].shown.state = UploadState::Ready;
        settled(&mut state)
    };
    let between = desk.view().feed;
    desk.send("second".into(), None, None, agent);
    go(&desk.shared, leaving);
    let out = radio.unsent();
    assert_eq!(out.iter().map(|o| o.text.as_str()).collect::<Vec<_>>(), ["first", "second"]);
    assert_eq!(out[0].id, first);
    assert_eq!(out[0].attachments, ["photo"]);
    assert!(out[1].attachments.is_empty());
    assert_eq!(between.iter().filter(|m| m.id == first && m.sending).count(), 1);
    assert_eq!(desk.view().feed.iter().filter(|m| m.id == first).count(), 1);
}

#[test]
fn a_late_outbox_callback_cannot_restore_a_delivered_line() {
    let state = two();
    let station = state.computers[0].id();
    let radio = state.computers[0].radio.clone();
    let desk = desk_of(state);
    let host = ComputerHost { shared: desk.shared.clone(), station };
    desk.send("first".into(), None, None, Some("shop two".into()));
    let old = radio.unsent();
    host.outbox(old.clone(), None);
    host.landed(old.clone());
    radio.store.change(|s| s.outbox.clear());
    host.outbox(Vec::new(), None);
    host.outbox(old, None);
    let state = desk.shared.state.lock().unwrap();
    assert!(state.computers[0].radio.unsent().is_empty());
    assert_eq!(state.computers[0].landing.len(), 1);
}

// With voice off, a typed message routed to a tower launch follow-up question ("Which should start it?")
// never vanishes: it stays in the feed via landing before the feed arrives, then shows alongside the
// open question card from airband, and tapping an option sends `re` + `Act::Option` and folds the card.
#[test]
fn typed_message_routed_to_launch_question_stays_visible_with_voice_off() {
    use airband_core::radio::{Act, Came, Outcome};
    let tower = Arc::new(FakeTower::default());
    tower.answers::<at::Utterance>(&Outcome::Answered {
        reply: Reply {
            say: "Which should start it: c or d?".into(),
            listen: true,
            question: Some(airband_core::ids::QuestionId::new("q-launch")),
            came: Came::Done,
            ..Reply::default()
        },
    });
    let desk = desk_with(vec![(link(1), tower.clone())]);
    desk.set_links(vec![link(1)]);
    assert!(!desk.view().calling, "voice is off");
    assert_eq!(desk.send("spin up an agent to fix the tests".into(), None, None, None), None);
    let radio = radio_of(&desk, &link(1));
    // Wait for the utterance to be settled by the fake tower.
    let mut settled = false;
    for _ in 0..200 {
        if radio.unsent().is_empty() && tower.asked_on::<at::Utterance>() >= 1 {
            settled = true;
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(settled, "utterance should settle");
    // Even before the feed brings the recorded lines, his typed message stays visible via landing.
    let before_feed = desk.view();
    let landed = before_feed.feed.iter().find(|m| m.his && m.text == "spin up an agent to fix the tests");
    assert!(landed.is_some(), "typed message must not disappear before feed arrives: {:?}", before_feed.feed);
    let his_id = landed.unwrap().id.clone();

    // Stop the radio's feed polling thread directly while keeping the computer mounted on the desk, then
    // inject the tower's feed snapshot carrying both his recorded message (labelled `to: ["airband"]`) and
    // airband's open question card.
    radio.stop();
    {
        let mut state = desk.shared.state.lock().unwrap();
        let c = state.computers_mut().next().unwrap();
        let now = now_ms();
        c.messages = vec![
            ChatMessage { his: true, to: vec!["airband".into()], text: "spin up an agent to fix the tests".into(), agent: None, ..msg(&his_id, now, "you", "", false) },
            ChatMessage { text: "Which should start it: c or d?".into(), options: vec!["c".into(), "d".into()], open: true, agent: None, ..msg("q-launch", now + 1, "airband", "", true) },
        ];
        c.open.insert("q-launch".into());
        c.settle_rooms();
    }
    let after_feed = desk.view();
    assert!(after_feed.feed.iter().any(|m| m.his && m.id == his_id && m.to == ["airband"] && m.text == "spin up an agent to fix the tests"), "his bubble stays visible");
    // `view.latest` must settle to `sending: false` so every existing client stops the send-button spinner.
    assert_eq!(after_feed.latest, Some(DeskLatest { message: his_id.clone(), read_at: None, sending: false }));
    let card = after_feed.feed.iter().find(|m| m.id == "q-launch").expect("airband question card is visible");
    assert_eq!((card.his, card.from.as_str(), card.needs_you, card.open, card.options.as_slice()), (false, "airband", true, true, &["c".to_string(), "d".to_string()][..]));

    // Tapping "c" on the card queues an option reply referencing q-launch and folds the card immediately.
    desk.tap("q-launch".into(), Tapped::Option { index: 0 }).unwrap();
    let queued = radio.unsent().last().cloned().expect("tap queued");
    assert_eq!((queued.text.as_str(), queued.re.as_deref(), queued.act), ("c", Some("q-launch"), Some(Act::Option { index: 0 })));
    let after_tap = desk.view();
    assert!(!after_tap.feed.iter().find(|m| m.id == "q-launch").unwrap().open, "question card folds on tap");
    desk.stop();
}
