use super::*;
use crate::ears::Got;

/// A folder of its own for one test, removed when it ends.
pub(crate) struct Folder(pub(crate) PathBuf);
impl Folder {
    pub(crate) fn new() -> Folder {
        let dir = std::env::temp_dir().join(format!("airband-takes-{}", random_hex(6)));
        std::fs::create_dir_all(&dir).unwrap();
        Folder(dir)
    }
    pub(crate) fn path(&self) -> String {
        self.0.display().to_string()
    }
}
impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A second of him speaking: loud enough to be heard as speech.
pub(crate) fn speech(seconds: usize) -> Vec<u8> {
    (0..16000 * seconds).flat_map(|i| ((((i as f32) * 0.07).sin() * 9000.0) as i16).to_le_bytes()).collect()
}

/// A take recorded with this sound, ended with what the listening made of it.
pub(crate) fn recorded(takes: &Takes, sound: &[u8], got: Got) -> (String, Listened) {
    let mut rec = takes.begin(Aim { re: Some("q1".into()), ..Aim::default() });
    for piece in sound.chunks(3200) {
        assert!(rec.keep(piece).is_none());
    }
    let id = rec.id.clone();
    (id, takes.ended(rec, got))
}

fn stage(takes: &Takes, id: &str) -> Option<Stage> {
    takes.get(id).map(|t| t.stage)
}
fn on_disk(dir: &Folder, id: &str) -> Option<usize> {
    std::fs::read(Path::new(&takes_folder(dir.path())).join(format!("{id}.pcm"))).ok().map(|b| b.len())
}

#[test]
fn a_take_goes_from_recording_to_heard_to_sent_and_is_deleted_only_when_his_computer_took_it() {
    let dir = Folder::new();
    let (takes, _) = Takes::open(&dir.path(), crate::engines::DeviceKind::Phone);
    let sound = speech(2);
    let mut rec = takes.begin(Aim::default());
    rec.keep(&sound[..32000]);
    // on the disk as it is captured, before it is heard
    assert_eq!((stage(&takes, &rec.id), on_disk(&dir, &rec.id)), (Some(Stage::Recording), Some(32000)));
    rec.keep(&sound[32000..]);
    let id = rec.id.clone();
    let heard = takes.ended(rec, Got::Words(Some(" ship it ".into())));
    assert!(matches!(heard, Listened::Said { ref text, take: Some(ref t) } if text == "ship it" && *t == id));
    // the words came back: the recording stays
    assert_eq!((stage(&takes, &id), on_disk(&dir, &id)), (Some(Stage::Heard { text: "ship it".into() }), Some(64000)));
    takes.sent(&id);
    assert_eq!(stage(&takes, &id), Some(Stage::Sent { text: "ship it".into() }));
    assert!(takes.kept(&id));
    // it can be played, as a WAV of all of it
    assert_eq!(takes.sound(&id).map(|w| w.len()), Some(44 + 64000));
    takes.taken(&id);
    assert_eq!((stage(&takes, &id), on_disk(&dir, &id)), (None, None));
}

#[test]
fn a_take_that_was_not_heard_keeps_all_its_sound_and_says_why() {
    let dir = Folder::new();
    let (takes, _) = Takes::open(&dir.path(), crate::engines::DeviceKind::Phone);
    let (id, heard) = recorded(&takes, &speech(1), Got::Failed(Unheard::Dropped));
    assert!(matches!(heard, Listened::Unheard { ref take, why: Unheard::Dropped } if *take == id));
    assert_eq!((stage(&takes, &id), on_disk(&dir, &id)), (Some(Stage::Unheard { why: Unheard::Dropped }), Some(32000)));
    // speech in it and no words back: not heard either
    let (id, _) = recorded(&takes, &speech(1), Got::Words(None));
    assert_eq!(stage(&takes, &id), Some(Stage::Unheard { why: Unheard::NoWords }));
    // no speech and no words: nothing he said, and nothing kept
    let (id, heard) = recorded(&takes, &vec![0u8; 32000], Got::Words(Some("  ".into())));
    assert!(matches!(heard, Listened::Nothing));
    assert_eq!((stage(&takes, &id), on_disk(&dir, &id)), (None, None));
}

#[test]
fn trying_again_hears_what_was_not_heard_and_sends_what_was_never_listened_to_twice() {
    let dir = Folder::new();
    let (takes, _) = Takes::open(&dir.path(), crate::engines::DeviceKind::Phone);
    let (id, _) = recorded(&takes, &speech(1), Got::Failed(Unheard::Unreachable));
    assert_eq!(takes.again(&id, false), Again::Hear { aim: Aim { re: Some("q1".into()), ..Aim::default() } });
    assert_eq!(stage(&takes, &id), Some(Stage::Hearing { was: Unheard::Unreachable }));
    // a second tap while it is being heard does nothing
    assert_eq!(takes.again(&id, false), Again::Nothing);
    // what it is heard from is the recording, whole
    assert_eq!(takes.replay(&id).map(|p| p.len()), Some(32000));
    // heard again and failed again: unheard, by the new reason
    assert!(matches!(takes.heard_again(&id, Got::Failed(Unheard::TimedOut)), Listened::Unheard { .. }));
    assert_eq!(stage(&takes, &id), Some(Stage::Unheard { why: Unheard::TimedOut }));
    // nothing could listen this time: back as it was
    takes.again(&id, false);
    takes.back(&id);
    assert_eq!(stage(&takes, &id), Some(Stage::Unheard { why: Unheard::TimedOut }));
    // heard: its words go
    takes.again(&id, false);
    assert!(matches!(takes.heard_again(&id, Got::Words(Some("ship it".into()))), Listened::Said { .. }));
    // with no computer to take them, they wait: trying again sends the words, and listens to nothing
    takes.unsent(&id);
    assert_eq!(takes.again(&id, false), Again::Send { text: "ship it".into(), aim: Aim { re: Some("q1".into()), ..Aim::default() } });
    takes.sent(&id);
    // in an outbox, it is the outbox's to send again: nothing here
    assert_eq!(takes.again(&id, true), Again::Nothing);
    // an outbox that is gone (the computer was unpaired): the words go again
    assert_eq!(takes.again(&id, false), Again::Send { text: "ship it".into(), aim: Aim { re: Some("q1".into()), ..Aim::default() } });
    takes.discard(&id);
    assert_eq!((stage(&takes, &id), on_disk(&dir, &id)), (None, None));
}

#[test]
fn what_was_left_partway_when_the_app_closed_is_found_again() {
    let dir = Folder::new();
    let (recording, heard, sent, gone, hearing, wordy) = {
        let (takes, _) = Takes::open(&dir.path(), crate::engines::DeviceKind::Phone);
        // still recording when the app was killed: the file has what was captured
        let mut rec = takes.begin(Aim::default());
        rec.keep(&speech(1));
        let recording = rec.id.clone();
        std::mem::forget(rec);
        let (heard, _) = recorded(&takes, &speech(1), Got::Words(Some("heard".into())));
        let (sent, _) = recorded(&takes, &speech(1), Got::Words(Some("sent".into())));
        takes.sent(&sent);
        // its sound was deleted and its record was not yet
        let (gone, _) = recorded(&takes, &speech(1), Got::Failed(Unheard::Dropped));
        std::fs::remove_file(Path::new(&takes_folder(dir.path())).join(format!("{gone}.pcm"))).unwrap();
        let (hearing, _) = recorded(&takes, &speech(1), Got::Failed(Unheard::Unreachable));
        takes.again(&hearing, false);
        // heard, its sound gone, and not yet in an outbox: the words are his and kept
        let (wordy, _) = recorded(&takes, &speech(1), Got::Words(Some("kept words".into())));
        std::fs::remove_file(Path::new(&takes_folder(dir.path())).join(format!("{wordy}.pcm"))).unwrap();
        (recording, heard, sent, gone, hearing, wordy)
    };
    // sound that belongs to no take (its list was lost), and a file begun with nothing in it
    std::fs::write(Path::new(&takes_folder(dir.path())).join("stray.pcm"), speech(1)).unwrap();
    std::fs::write(Path::new(&takes_folder(dir.path())).join("empty.pcm"), b"").unwrap();
    let (takes, damaged) = Takes::open(&dir.path(), crate::engines::DeviceKind::Phone);
    assert!(damaged.is_none());
    assert_eq!(stage(&takes, &recording), Some(Stage::Unheard { why: Unheard::Interrupted }));
    assert_eq!(on_disk(&dir, &recording), Some(32000));
    assert_eq!(stage(&takes, &heard), Some(Stage::Unsent { text: "heard".into() }));
    assert_eq!(stage(&takes, &sent), Some(Stage::Sent { text: "sent".into() }));
    assert_eq!(stage(&takes, &gone), None);
    assert_eq!(stage(&takes, &hearing), Some(Stage::Unheard { why: Unheard::Unreachable }));
    assert_eq!(stage(&takes, &wordy), Some(Stage::Unsent { text: "kept words".into() }));
    assert_eq!(stage(&takes, "stray"), Some(Stage::Unheard { why: Unheard::Interrupted }));
    assert_eq!(on_disk(&dir, "stray"), Some(32000));
    assert!(!Path::new(&takes_folder(dir.path())).join("empty.pcm").exists());
    // what was found is kept as found
    let (again, _) = Takes::open(&dir.path(), crate::engines::DeviceKind::Phone);
    assert_eq!(again.all().len(), 6);
}

#[test]
fn sound_is_never_deleted_for_having_no_take_even_after_its_list_was_set_aside() {
    let dir = Folder::new();
    let id = {
        let (takes, _) = Takes::open(&dir.path(), crate::engines::DeviceKind::Phone);
        recorded(&takes, &speech(1), Got::Failed(Unheard::Unreachable)).0
    };
    // the list cannot be read: set aside, and the app opens twice
    std::fs::write(crate::kept::file(&dir.path(), "takes.json").unwrap(), b"{ not a list").unwrap();
    let (first, damaged) = Takes::open(&dir.path(), crate::engines::DeviceKind::Phone);
    assert!(damaged.is_some());
    drop(first);
    let (takes, _) = Takes::open(&dir.path(), crate::engines::DeviceKind::Phone);
    assert_eq!(on_disk(&dir, &id), Some(32000), "the sound is still there");
    assert_eq!(stage(&takes, &id), Some(Stage::Unheard { why: Unheard::Interrupted }), "and shown to him");
}

#[test]
fn a_take_the_app_closed_on_is_looked_at_for_speech_again_before_an_empty_answer_could_let_it_go() {
    let dir = Folder::new();
    let id = {
        let (takes, _) = Takes::open(&dir.path(), crate::engines::DeviceKind::Phone);
        let mut rec = takes.begin(Aim::default());
        rec.keep(&speech(1));
        let id = rec.id.clone();
        // killed while recording: whether he spoke was never written
        std::mem::forget(rec);
        id
    };
    let (takes, _) = Takes::open(&dir.path(), crate::engines::DeviceKind::Phone);
    assert!(matches!(takes.again(&id, false), Again::Hear { .. }));
    assert!(takes.replay(&id).is_some());
    // the service gives back nothing: he did speak, so it is kept as not heard
    assert!(matches!(takes.heard_again(&id, Got::Words(None)), Listened::Unheard { why: Unheard::NoWords, .. }));
    assert_eq!(on_disk(&dir, &id), Some(32000));
}

#[test]
fn past_the_limit_nothing_is_deleted_and_he_is_told_once() {
    let told = Arc::new(Mutex::new(Vec::<String>::new()));
    let takes = Takes::default();
    let heard = told.clone();
    takes.told_by(Arc::new(move |t| heard.lock().unwrap().push(t)));
    let mut ids = Vec::new();
    for i in 0..KEEP.takes {
        let (id, _) = recorded(&takes, &speech(1), Got::Failed(Unheard::Dropped));
        if i == 3 {
            takes.stage(&id, |t| t.stage = Stage::Sent { text: "on its way".into() });
        }
        ids.push(id);
    }
    assert!(told.lock().unwrap().is_empty());
    // past it: every take stays, those on their way too, since his computer has none of them yet
    recorded(&takes, &speech(1), Got::Failed(Unheard::Dropped));
    recorded(&takes, &speech(1), Got::Failed(Unheard::Dropped));
    assert!(ids.iter().all(|id| stage(&takes, id).is_some()));
    assert_eq!(takes.all().len(), KEEP.takes + 2);
    // and he is told once, when it went past
    assert_eq!(told.lock().unwrap().len(), 1);
}

#[test]
fn only_his_computer_taking_it_deletes_the_recording() {
    use airband_core::radio::{Outcome, Rejected};
    let dir = Folder::new();
    let (takes, _) = Takes::open(&dir.path(), crate::engines::DeviceKind::Phone);
    let store = Store::open("", None);
    let host = crate::ears_stream::Tape::of(&[], false);
    let (id, _) = recorded(&takes, &speech(1), Got::Words(Some("ship it".into())));
    takes.sent(&id);
    store.change(|s| s.outbox.push(Outgoing::new(id.clone(), "ship it".into(), None, None, None, Vec::new(), Vec::new())));
    // refused: it stays, to send again
    settle(&store, &host, &takes, &id, Outcome::Rejected { why: Rejected::TooOld });
    assert!(on_disk(&dir, &id).is_some());
    // his computer has it
    settle(&store, &host, &takes, &id, Outcome::Taken);
    assert_eq!((stage(&takes, &id), on_disk(&dir, &id)), (None, None));
    // answered straight away is taken too
    let (id, _) = recorded(&takes, &speech(1), Got::Words(Some("again".into())));
    settle(&store, &host, &takes, &id, Outcome::Answered { reply: Reply::default() });
    assert_eq!(on_disk(&dir, &id), None);
}

#[test]
fn his_words_are_never_printed() {
    let t = Take { id: "a".into(), at: 0, aim: Aim::default(), stage: Stage::Sent { text: "secret plans".into() }, spoke: true, bytes: 0 };
    let shown = format!("{t:?}");
    assert!(!shown.contains("secret") && shown.contains("12 characters"), "{shown}");
}

#[test]
fn a_kept_take_is_read_only_as_this_build_writes_it() {
    let take = Take { id: "t1".into(), at: 1, aim: Aim { re: Some("q1".into()), ..Aim::default() }, stage: Stage::Recording, spoke: true, bytes: 0 };
    let written = serde_json::to_value(&take).unwrap();
    assert!(serde_json::from_value::<Take>(written.clone()).is_ok());
    // a take without where it was aimed, or without whether he spoke, is not made whole with a stand-in
    for field in ["aim", "spoke"] {
        let mut short = written.clone();
        short.as_object_mut().unwrap().remove(field);
        assert!(serde_json::from_value::<Take>(short).is_err(), "{field}");
    }
}

#[test]
fn a_call_can_wait_for_his_computer_to_take_what_he_said_and_never_for_words_that_are_not_on_their_way() {
    use std::time::Duration;
    let takes = std::sync::Arc::new(Takes::default());
    let sent = takes.begin(Aim::default());
    let id = sent.id.clone();
    let _ = takes.ended(sent, Got::Words(Some("ship it".into())));
    takes.sent(&id);
    // taken a moment later, from elsewhere: the wait ends then
    let (t, i) = (takes.clone(), id.clone());
    let later = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(150));
        t.taken(&i);
    });
    assert_eq!(takes.wait_settled(&id, Duration::from_secs(5), &|| true), Some(Settled::Taken));
    later.join().unwrap();
    // and once taken it stays known as taken
    assert_eq!(takes.wait_settled(&id, Duration::from_millis(1), &|| true), Some(Settled::Taken));
    // taken back by him: nothing to wait for
    let back = takes.begin(Aim::default());
    let back_id = back.id.clone();
    let _ = takes.ended(back, Got::Words(Some("never mind".into())));
    takes.discard(&back_id);
    let at = std::time::Instant::now();
    assert_eq!(takes.wait_settled(&back_id, Duration::from_secs(5), &|| true), None);
    assert!(at.elapsed() < Duration::from_secs(1));
    // still on its way when the wait runs out, or the call ends
    let slow = takes.begin(Aim::default());
    let slow_id = slow.id.clone();
    let _ = takes.ended(slow, Got::Words(Some("later".into())));
    takes.sent(&slow_id);
    assert_eq!(takes.wait_settled(&slow_id, Duration::from_millis(300), &|| true), None);
    assert_eq!(takes.wait_settled(&slow_id, Duration::from_secs(5), &|| false), None);
}

#[test]
fn a_take_his_computer_took_is_known_as_taken_by_the_time_it_is_deleted() {
    let dir = Folder::new();
    let (takes, _) = Takes::open(&dir.path(), crate::engines::DeviceKind::Phone);
    let takes = Arc::new(takes);
    let (id, _) = recorded(&takes, &speech(1), Got::Words(Some("ship it".into())));
    takes.sent(&id);
    // its folder is gone, so the list cannot be kept without it: that is told just after the take leaves the
    // list, and what a wait would find is looked at there
    std::fs::remove_dir_all(&dir.0).unwrap();
    std::fs::write(&dir.0, "").unwrap();
    let found = Arc::new(Mutex::new(None));
    let (seen, asked, by) = (found.clone(), id.clone(), Arc::downgrade(&takes));
    takes.told_by(Arc::new(move |_| {
        let takes = by.upgrade().unwrap();
        *seen.lock().unwrap() = Some((takes.get(&asked).is_some(), takes.wait_settled(&asked, std::time::Duration::ZERO, &|| true)));
    }));
    takes.taken(&id);
    std::fs::remove_file(&dir.0).unwrap();
    assert_eq!(*found.lock().unwrap(), Some((false, Some(Settled::Taken))));
}

#[test]
fn words_his_computer_could_not_place_settle_as_a_question_for_him_even_after_they_were_taken() {
    use std::time::Duration;
    let takes = std::sync::Arc::new(Takes::default());
    let sent = takes.begin(Aim::default());
    let id = sent.id.clone();
    let _ = takes.ended(sent, Got::Words(Some("ship it".into())));
    takes.sent(&id);
    let asked = Settled::Asked { say: "Who is that for? Shop one or shop two.".into(), question: Some("q1".into()) };
    // taken first, and answered with a question a moment later: the wait ends with the question
    let (t, i, a) = (takes.clone(), id.clone(), asked.clone());
    let later = std::thread::spawn(move || {
        t.taken(&i);
        std::thread::sleep(Duration::from_millis(100));
        t.came_of(&i, a);
    });
    assert_eq!(takes.wait_settled(&id, Duration::from_secs(5), &|| true), Some(asked.clone()));
    later.join().unwrap();
    // a "taken" told again does not undo the question; its sound is gone either way
    takes.taken(&id);
    assert_eq!(takes.wait_settled(&id, Duration::from_millis(1), &|| true), Some(asked));
    assert!(takes.get(&id).is_none());
}

#[test]
fn a_recording_is_played_a_part_at_a_time_and_one_longer_than_a_take_can_be_is_not_played() {
    let dir = Folder::new();
    let (takes, _) = Takes::open(&dir.path(), crate::engines::DeviceKind::Phone);
    let sound = speech(2);
    let (id, _) = recorded(&takes, &sound, Got::Failed(Unheard::Dropped));
    assert_eq!(takes.clip(&id), Some(64000));
    // parts read in turn are the whole of it, each on a whole sample, and nothing past the end
    let mut read = Vec::new();
    while let Some(part) = takes.part(&id, read.len() as u64, 16001).filter(|p| !p.is_empty()) {
        assert!(part.len() <= 16000 && part.len() % 2 == 0);
        read.extend(part);
    }
    assert_eq!(read, sound);
    assert_eq!(takes.part(&id, 1 << 40, 16000), Some(vec![]));
    // never more than a part at once, however much is asked for
    assert_eq!(takes.part(&id, 0, u32::MAX).map(|p| p.len()), Some(64000));
    assert!(takes.part("nobody", 0, 16000).is_none() && takes.clip("nobody").is_none());

    // eight hours is as long as a take can be; past it, a recording left by something gone wrong is not played
    let longest = LONGEST_SECONDS * u64::from(crate::ears::RATE) * 2;
    assert!(could_be_a_take(longest) && !could_be_a_take(longest + 2));
    let file = Path::new(&takes_folder(dir.path())).join(format!("{id}.pcm"));
    // set to that length without being written
    airband_io::files::for_writing(&file).unwrap().set_len(longest + 2).unwrap();
    assert_eq!((takes.clip(&id), takes.sound(&id), takes.replay(&id)), (None, None, None));
    // it is still his to let go of
    assert!(takes.kept(&id));
}
