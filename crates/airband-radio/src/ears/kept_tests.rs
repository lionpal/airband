//! What he says is kept whatever the live listening does: against a stand-in service on this machine that
//! answers, drops the line, or never gives its final words.
use super::*;
use crate::ears_stream::{Opening, Piece, Wire};
use crate::takes::Stage;
use crate::takes::tests::{Folder, speech};
use std::collections::VecDeque;
use std::net::{TcpListener, TcpStream};
use tungstenite::Message;

/// The stand-in's own way of talking: sound goes as binary; it answers words it has not finished as text and
/// its final words as binary, which ends its turn. Where it is, is its row's `stream`.
const WIRE: Wire = Wire { opening: |_, _| Opening::default(), audio: |_, bytes| Message::binary(bytes.to_vec()), end: |_| Message::text("end"), read, header: false, reopens: false };
const LISTENER: Listener = Listener { is: Interface { name: "stand-in", can: &[], told: &[] }, wire: &WIRE, pass: |_, _, _, _| Err(Unheard::Unreachable), once: true };

fn read(m: &Message) -> Vec<Piece> {
    match m {
        Message::Text(t) => vec![Piece::SoFar(t.to_string())],
        Message::Binary(b) => vec![Piece::Finished(String::from_utf8_lossy(b).into_owned()), Piece::TurnEnded],
        _ => Vec::new(),
    }
}

/// What the stand-in does on its one connection, once it is made.
fn stand_in(serve: impl FnOnce(&mut tungstenite::WebSocket<TcpStream>) + Send + 'static) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    thread::spawn(move || {
        let (tcp, _) = listener.accept().unwrap();
        // it takes no more connections: one made again is refused
        drop(listener);
        let mut ws = tungstenite::accept(tcp).unwrap();
        serve(&mut ws);
    });
    port
}

/// A server that takes a connection and drops it before it is a websocket: a listener that fails at once on every
/// system. A port nobody listens on is no such thing: Windows tries a refused connection again for about two
/// seconds.
fn dropping() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    thread::spawn(move || drop(listener.accept()));
    port
}

/// A microphone that gives this sound a tenth of a second at a time, `pause` apart, then stops: he tapped send.
struct Mic {
    left: Mutex<VecDeque<Vec<u8>>>,
    pause: Duration,
    stopped: Mutex<bool>,
    /// How many times he was told something went wrong: the tone, and the banner.
    told: Mutex<usize>,
    /// What the host's model engine gives back (nothing: it could not), and how many times it was asked.
    model: Mutex<Option<Vec<u8>>>,
    asked: Mutex<usize>,
    /// What was shown of his words as he spoke.
    shown: Mutex<Vec<String>>,
    /// How far behind the service he was shown it was, each time that changed.
    behind: Mutex<Vec<Option<u32>>>,
    /// What he was told.
    said: Mutex<Vec<String>>,
    /// Each time the screen was told the listening stopped before he did, and when that was over.
    hearing_stopped: Mutex<Vec<bool>>,
}
impl Mic {
    fn of(sound: &[u8], pause: Duration) -> Mic {
        Mic { left: Mutex::new(sound.chunks(3200).map(<[u8]>::to_vec).collect()), pause, stopped: Mutex::new(false), told: Mutex::new(0), model: Mutex::new(None), asked: Mutex::new(0), shown: Mutex::new(Vec::new()), behind: Mutex::new(Vec::new()), said: Mutex::new(Vec::new()), hearing_stopped: Mutex::new(Vec::new()) }
    }
}
impl Microphone for Mic {
    fn record_start(&self, _: u32) -> bool {
        true
    }
    fn record_read(&self) -> Vec<u8> {
        thread::sleep(self.pause);
        self.left.lock().unwrap().pop_front().unwrap_or_default()
    }
    fn record_stop(&self) {
        *self.stopped.lock().unwrap() = true;
    }
}
impl Speaker for Mic {}
impl Screen for Mic {
    fn told(&self, text: String) {
        *self.told.lock().unwrap() += 1;
        self.said.lock().unwrap().push(text);
    }
    fn behind(&self, seconds: Option<u32>) {
        self.behind.lock().unwrap().push(seconds);
    }
    fn status(&self, _: RadioStatus) {}
    fn outbox(&self, _: Vec<Outgoing>, _: Option<crate::Note>) {}
    fn unplaced(&self, _: Outgoing, _: Option<String>, _: Vec<String>) {}
    fn hearing(&self, text: String) {
        self.shown.lock().unwrap().push(text);
    }
    fn hearing_stopped(&self, recording: bool) {
        self.hearing_stopped.lock().unwrap().push(recording);
    }
}
impl Engine for Mic {
    fn run_model(&self, _: String, _: String, _: ChoiceJob, _: Vec<u8>) -> Option<Vec<u8>> {
        *self.asked.lock().unwrap() += 1;
        self.model.lock().unwrap().clone()
    }
}
impl Typed for Mic {}

/// A listening model the host runs, whose row says the phone gets it ready before first use.
fn host_model() -> Arc<crate::engines::Held> {
    let m = crate::models::Model { kind: "tiny".into(), name: "Tiny".into(), short: String::new(), job: Job::Ears, engine: "host-only".into(), version: "1".into(), base: "https://airband.dev/models/tiny".into(), files: Vec::new(), voices: Vec::new(), usual_voice: String::new(), credit: String::new(), by_arch: None, with: [(crate::models::field::PREPARE.name().to_string(), serde_json::json!("Getting it ready"))].into() };
    crate::engines::Held::of(&m, "/models/tiny/1".into(), crate::engines::DeviceKind::Phone)
}

fn ears_in(dir: &Folder) -> Ears {
    Ears::new(Arc::new(Senses { takes: crate::takes::Takes::open(&dir.path(), crate::engines::DeviceKind::Phone).0, ..Senses::default() }))
}
fn by_stand_in(port: u16) -> super::Mic {
    let by: By = serde_json::from_value(serde_json::json!({ "interface": "stand-in", "with": { crate::models::field::STREAM.name(): format!("ws://127.0.0.1:{port}/") } })).unwrap();
    let grant = Pass { dialect: "stand-in".into(), token: String::new(), set: BTreeMap::new(), phrases: Vec::new(), by, until: None };
    super::Mic::Live { with: &LISTENER, pass: Arc::new(move || Ok(grant.clone())) }
}
fn kept(ears: &Ears, dir: &Folder, id: &str) -> (Option<Stage>, Option<usize>) {
    let stage = ears.takes().all().into_iter().find(|t| t.id == id).map(|t| t.stage);
    (stage, std::fs::read(std::path::Path::new(&crate::takes::takes_folder(dir.path())).join(format!("{id}.pcm"))).ok().map(|b| b.len()))
}

#[test]
fn a_line_that_drops_mid_sentence_stops_neither_the_recording_nor_takes_the_words_it_had() {
    // it hears a little, says some words it has not finished, and the line goes
    let port = stand_in(|ws| {
        for _ in 0..3 {
            ws.read().unwrap();
        }
        ws.send(Message::text("ship it and")).unwrap();
    });
    let dir = Folder::new();
    let ears = ears_in(&dir);
    let sound = speech(3);
    let mic = Mic::of(&sound, Duration::from_millis(15));
    let heard = ears.hear_way(&mic, by_stand_in(port), true, Aim::default());
    let Listened::Unheard { take, why } = heard else { panic!("it was taken as heard") };
    assert_eq!(why, Unheard::Dropped);
    // every sample he said is kept, to the end, after the line went
    assert_eq!(kept(&ears, &dir, &take), (Some(Stage::Unheard { why: Unheard::Dropped }), Some(sound.len())));
    assert!(*mic.stopped.lock().unwrap());
    // and he is told, once: he may believe it went. It is heard by the same service once it can be reached
    assert_eq!(*mic.told.lock().unwrap(), 1);
    assert!(crate::ears::heard_when_back(&why));
    assert!(mic.said.lock().unwrap()[0].ends_with(crate::ears::KEPT_UNTIL_BACK));
}

#[test]
fn a_service_slow_to_take_the_line_is_shown_catching_up_and_hears_all_of_it() {
    // it takes three seconds to let the connection open, then hears all he said
    let port = stand_in(|ws| {
        let mut got = 0;
        loop {
            match ws.read() {
                Ok(Message::Binary(b)) => {
                    got += b.len();
                    ws.send(Message::text("ship it")).unwrap();
                }
                Ok(Message::Text(_)) => ws.send(Message::binary(format!("{got} bytes").into_bytes())).unwrap(),
                _ => return,
            }
        }
    });
    let slow = TcpListener::bind("127.0.0.1:0").unwrap();
    let slow_port = slow.local_addr().unwrap().port();
    thread::spawn(move || {
        let (mut there, _) = slow.accept().unwrap();
        thread::sleep(Duration::from_secs(3));
        // from here on the line carries everything both ways, as fast as it can
        let mut service = TcpStream::connect(("127.0.0.1", port)).unwrap();
        let (mut a, mut b) = (there.try_clone().unwrap(), service.try_clone().unwrap());
        thread::spawn(move || std::io::copy(&mut a, &mut b));
        std::io::copy(&mut service, &mut there).ok();
    });
    let dir = Folder::new();
    let ears = ears_in(&dir);
    // five seconds of him talking, as he talks
    let sound = speech(5);
    let mic = Mic::of(&sound, Duration::from_millis(100));
    let heard = ears.hear_way(&mic, by_stand_in(slow_port), true, Aim::default());
    let Listened::Said { text, take: Some(take) } = heard else { panic!("not heard") };
    // nothing he said was lost while the line was not up
    assert_eq!(text, format!("{} bytes", sound.len()));
    assert_eq!(kept(&ears, &dir, &take).1, Some(sound.len()));
    // he was shown it was behind while the line was not up, and that it caught up once it was
    let behind = mic.behind.lock().unwrap().clone();
    assert!(behind.iter().any(|b| b.is_some_and(|s| s >= 2)), "{behind:?}");
    assert_eq!(behind.last(), Some(&None), "{behind:?}");
    assert_eq!(*mic.told.lock().unwrap(), 0);
}

#[test]
fn tapping_send_with_sound_still_to_go_sends_only_the_final_words_for_all_of_it() {
    // words it has not finished come back as the sound arrives; its final words only once it has all of it
    let port = stand_in(|ws| {
        loop {
            match ws.read() {
                Ok(Message::Binary(_)) => ws.send(Message::text("ship")).unwrap(),
                Ok(Message::Text(_)) => {
                    ws.send(Message::text("ship it and")).unwrap();
                    ws.send(Message::binary(b"ship it and deploy".to_vec())).unwrap();
                }
                _ => return,
            }
        }
    });
    let dir = Folder::new();
    let ears = ears_in(&dir);
    // he taps send while most of what he said has not reached the service yet
    let sound = speech(2);
    let heard = ears.hear_way(&Mic::of(&sound, Duration::ZERO), by_stand_in(port), true, Aim::default());
    let Listened::Said { text, take: Some(take) } = heard else { panic!("not heard") };
    assert_eq!(text, "ship it and deploy");
    // heard, and kept until his computer has it
    assert_eq!(kept(&ears, &dir, &take), (Some(Stage::Heard { text: "ship it and deploy".into() }), Some(sound.len())));
}

#[test]
fn final_words_that_never_come_leave_the_take_unheard_with_its_sound_and_nothing_sent() {
    // it says words it has not finished, and never its final ones
    let port = stand_in(|ws| {
        while let Ok(m) = ws.read() {
            if m.is_binary() {
                ws.send(Message::text("ship it")).unwrap();
            }
        }
    });
    let dir = Folder::new();
    let ears = ears_in(&dir);
    let sound = speech(1);
    let heard = ears.hear_way(&Mic::of(&sound, Duration::from_millis(5)), by_stand_in(port), true, Aim::default());
    let Listened::Unheard { take, .. } = heard else { panic!("words it had not finished were taken for what he said") };
    assert_eq!(kept(&ears, &dir, &take), (Some(Stage::Unheard { why: Unheard::TimedOut }), Some(sound.len())));
}

#[test]
fn a_take_not_heard_is_heard_again_whole_from_its_recording() {
    let dir = Folder::new();
    let ears = ears_in(&dir);
    // the first time, nothing can be reached
    let sound = speech(2);
    let Listened::Unheard { take, .. } = ears.hear_way(&Mic::of(&sound, Duration::ZERO), by_stand_in(1), true, Aim::default()) else { panic!() };
    // the second, the service has all of the recording before it answers
    let port = stand_in(|ws| {
        let mut got = 0;
        loop {
            match ws.read() {
                Ok(Message::Binary(b)) => got += b.len(),
                Ok(Message::Text(_)) => ws.send(Message::binary(format!("{got} bytes").into_bytes())).unwrap(),
                _ => return,
            }
        }
    });
    let side = Mic::of(&[], Duration::ZERO);
    ears.takes().again(&take, false);
    let mic = by_stand_in(port);
    let got = ears.by(&crate::takes::Replay::of(&side, &ears.takes().replay(&take).unwrap(), false), mic, true);
    let Listened::Said { text, .. } = ears.takes().heard_again(&take, got) else { panic!() };
    assert_eq!(text, format!("{} bytes", sound.len()));
}

#[test]
fn a_recording_heard_again_by_a_live_service_is_given_no_faster_than_it_was_spoken() {
    let side = Mic::of(&[], Duration::ZERO);
    let sound = speech(2);
    let replay = crate::takes::Replay::of(&side, &sound, true);
    let began = std::time::Instant::now();
    while !replay.record_read().is_empty() {}
    // two seconds of sound: the second is given a second after the first
    assert!(began.elapsed() >= Duration::from_millis(950), "{:?}", began.elapsed());
    let fast = crate::takes::Replay::of(&side, &sound, false);
    let began = std::time::Instant::now();
    while !fast.record_read().is_empty() {}
    assert!(began.elapsed() < Duration::from_millis(500));
}

#[test]
fn an_upload_closes_the_microphone_when_he_stops_and_not_after_the_upload() {
    // a recording read by a reader that only records when the microphone was stopped before it was asked
    let dir = Folder::new();
    let ears = ears_in(&dir);
    let mic = Mic::of(&speech(1), Duration::ZERO);
    let capture = ears.takes().capture(Aim::default());
    let tape = capture.tape(&mic);
    thread::scope(|s| {
        s.spawn(|| capture.record(ears.takes(), &mic));
        assert!(record(&crate::Over { mic: &tape, host: &mic }, true).is_some());
        tape.record_stop();
        tape.record_stop();
    });
    assert!(*mic.stopped.lock().unwrap());
    // stopped once, whoever asks: nothing more is read from it
    assert!(tape.record_read().is_empty());
}

/// However long he talks, every sample is kept: the microphone is his to close, and nothing past any length
/// is let go (the phone once held at most four minutes of it).
#[test]
fn a_take_is_as_long_as_he_talks() {
    let dir = Folder::new();
    let ears = ears_in(&dir);
    // a microphone left open for ten minutes
    let longest = crate::ears::RATE as usize * 2 * 600;
    let mic = Mic::of(&vec![1u8; longest], Duration::ZERO);
    let capture = ears.takes().capture(Aim::default());
    let tape = capture.tape(&mic);
    let mut read = 0;
    thread::scope(|s| {
        s.spawn(|| capture.record(ears.takes(), &mic));
        loop {
            let got = tape.record_read();
            if got.is_empty() {
                break;
            }
            read += got.len();
        }
    });
    assert_eq!(read, longest);
    assert!(*mic.stopped.lock().unwrap());
    assert_eq!(kept(&ears, &dir, &capture.id).1, Some(longest));
}

#[test]
fn a_model_not_ready_yet_is_not_run_and_what_he_said_waits_with_why() {
    // Getting a Core ML model ready takes minutes on a phone, on the Neural Engine and the graphics processor
    // alike. Run then, it kept him waiting with no words and no error: now it is not run at all until it is.
    let dir = Folder::new();
    let ears = ears_in(&dir);
    let held = host_model();
    assert!(!held.ready());
    let sound = speech(2);
    let mic = Mic::of(&sound, Duration::ZERO);
    *mic.model.lock().unwrap() = Some(b"ship it".to_vec());
    let Listened::Unheard { take, why } = ears.hear_way(&mic, super::Mic::Model(held.clone()), true, Aim::default()) else { panic!("not kept as unheard") };
    assert_eq!(why, Unheard::NotReady { model: "Tiny".into(), backup: None });
    assert_eq!(*mic.asked.lock().unwrap(), 0, "the engine was asked while it was not ready");
    // all of it is kept, with the reason the chat shows beside it. He was told as he opened the microphone
    // (`Readying::talking`), and is not told again: nothing went wrong, and it is heard by itself once ready
    assert_eq!(kept(&ears, &dir, &take), (Some(Stage::Unheard { why: why.clone() }), Some(sound.len())));
    assert_eq!(*mic.told.lock().unwrap(), 0);
    assert_eq!(why.told(), "Waiting for Tiny to get ready. Your words will show up then.");
    // once it has been got ready, the take is heard again by it
    held.set_ready(true);
    ears.takes().again(&take, false);
    let got = ears.by(&crate::takes::Replay::of(&mic, &ears.takes().replay(&take).unwrap(), false), super::Mic::Model(held), true);
    let Listened::Said { text, .. } = ears.takes().heard_again(&take, got) else { panic!("not heard once ready") };
    assert_eq!(text, "ship it");
}

/// His backup, a live service on this machine that answers "ship it" once it has all he said; heard in the
/// place of `held` while that is not ready.
fn backup_for(held: &crate::engines::Held, port: u16) -> super::Mic {
    super::Mic::Backup { model: held.m.name.clone(), mic: Box::new(by_stand_in(port)) }
}

#[test]
fn a_model_not_ready_yet_with_a_backup_has_the_backup_hear_him_and_his_words_go() {
    let port = stand_in(|ws| {
        loop {
            match ws.read() {
                Ok(Message::Binary(_)) => {}
                Ok(Message::Text(_)) => ws.send(Message::binary(b"ship it".to_vec())).unwrap(),
                _ => return,
            }
        }
    });
    let dir = Folder::new();
    let ears = ears_in(&dir);
    let held = host_model();
    let sound = speech(2);
    let mic = Mic::of(&sound, Duration::ZERO);
    *mic.model.lock().unwrap() = Some(b"not this".to_vec());
    let Listened::Said { text, take: Some(take) } = ears.hear_way(&mic, backup_for(&held, port), true, Aim::default()) else { panic!("not heard by the backup") };
    assert_eq!(text, "ship it");
    // the model getting ready was never asked, and nothing waits for it
    assert_eq!(*mic.asked.lock().unwrap(), 0);
    assert_eq!(kept(&ears, &dir, &take), (Some(Stage::Heard { text }), Some(sound.len())));
    assert_eq!(*mic.told.lock().unwrap(), 0);
}

#[test]
fn a_backup_that_cannot_hear_him_leaves_what_he_said_whole_for_the_model_once_it_is_ready() {
    let dir = Folder::new();
    let ears = ears_in(&dir);
    let held = host_model();
    let sound = speech(2);
    let mic = Mic::of(&sound, Duration::ZERO);
    *mic.model.lock().unwrap() = Some(b"ship it".to_vec());
    // nothing answers where the backup is: no network, or a key it no longer takes
    let Listened::Unheard { take, why } = ears.hear_way(&mic, backup_for(&held, 1), true, Aim::default()) else { panic!("not kept") };
    // and he is told why the backup could not
    assert!(matches!(&why, Unheard::NotReady { model, backup: Some(_) } if model == "Tiny"), "{why:?}");
    assert_eq!(kept(&ears, &dir, &take), (Some(Stage::Unheard { why: why.clone() }), Some(sound.len())));
    // it waits quietly, as with no backup, and is heard by the model once it is ready
    assert_eq!(*mic.told.lock().unwrap(), 0);
    held.set_ready(true);
    ears.takes().again(&take, false);
    let got = ears.by(&crate::takes::Replay::of(&mic, &ears.takes().replay(&take).unwrap(), false), super::Mic::Model(held), true);
    let Listened::Said { text, .. } = ears.takes().heard_again(&take, got) else { panic!("not heard once ready") };
    assert_eq!(text, "ship it");
}

#[test]
fn a_backup_that_fails_at_once_says_it_is_still_recording_until_he_stops_and_keeps_it_all() {
    let dir = Folder::new();
    let ears = ears_in(&dir);
    let held = host_model();
    let sound = speech(3);
    // he talks on for a while after the backup has failed
    let mic = Mic::of(&sound, Duration::from_millis(15));
    let Listened::Unheard { take, why } = ears.hear_way(&mic, backup_for(&held, dropping()), true, Aim::default()) else { panic!("not kept") };
    assert!(matches!(&why, Unheard::NotReady { backup: Some(_), .. }), "{why:?}");
    // the screen was told once, while it still recorded, and told it was over once it stopped
    assert_eq!(*mic.hearing_stopped.lock().unwrap(), vec![true, false]);
    assert_eq!(mic.shown.lock().unwrap().last().map(String::as_str), Some(""));
    assert_eq!(kept(&ears, &dir, &take), (Some(Stage::Unheard { why }), Some(sound.len())));
}

#[test]
fn a_listening_that_fails_after_he_stopped_says_nothing_of_still_recording() {
    // the upload, say, could not be made: he had already stopped, and nothing is still recording
    let dir = Folder::new();
    let ears = ears_in(&dir);
    let sound = speech(2);
    let mic = Mic::of(&sound, Duration::ZERO);
    let with = crate::services::service_of("openai", &airband_core::providers::provider("openai").unwrap().offers.iter().find(|o| o.job == Job::Ears).unwrap().id, "k", std::collections::HashMap::from([(crate::models::field::URL.name().to_string(), "http://127.0.0.1:1/v1".to_string())]));
    let Listened::Unheard { .. } = ears.hear_way(&mic, super::Mic::OwnUpload { with, phrases: Vec::new() }, true, Aim::default()) else { panic!("not kept") };
    assert!(mic.hearing_stopped.lock().unwrap().is_empty());
}

#[test]
fn a_backup_is_heard_with_only_while_the_model_he_chose_is_not_ready() {
    let ears = ears_in(&Folder::new());
    let held = host_model();
    ears.chosen.ears.set(Some(Own::Model(held.clone())));
    // no backup: the model, which keeps what he says until it is ready
    assert!(matches!(ears.way(), Way::Mic(super::Mic::Model(_))));
    let (p, o) = airband_core::providers::in_order(Job::Ears).into_iter().find(|(_, o)| live(o).is_some()).expect("a row that listens live");
    ears.chosen.ears.set_backup(Some(crate::services::service_of(&p.id, &o.id, "k", std::collections::HashMap::new())));
    assert!(matches!(ears.way(), Way::Mic(super::Mic::Backup { ref model, .. }) if model == "Tiny"));
    // nothing is asked of the backup until the microphone is open
    assert!(ears.chosen.passes.pass.lock().unwrap().is_none());
    // ready: the model it is
    held.set_ready(true);
    assert!(matches!(ears.way(), Way::Mic(super::Mic::Model(_))));
}

#[test]
fn a_model_that_gives_back_nothing_leaves_what_he_said_unheard_and_says_so() {
    let dir = Folder::new();
    let ears = ears_in(&dir);
    let held = host_model();
    // it was got ready, and now its engine gives back nothing
    held.set_ready(true);
    let sound = speech(2);
    let mic = Mic::of(&sound, Duration::ZERO);
    let Listened::Unheard { take, why } = ears.hear_way(&mic, super::Mic::Model(held), true, Aim::default()) else { panic!("its silence was taken for his") };
    assert!(matches!(&why, Unheard::Model { why } if why.starts_with("Tiny did not run on this phone")), "{why:?}");
    assert_eq!(kept(&ears, &dir, &take), (Some(Stage::Unheard { why }), Some(sound.len())));
    assert_eq!(*mic.told.lock().unwrap(), 1);
}

#[test]
fn a_model_on_the_phone_shows_his_words_as_he_speaks() {
    let dir = Folder::new();
    let ears = ears_in(&dir);
    let held = host_model();
    held.set_ready(true);
    let mic = Mic::of(&speech(3), Duration::from_millis(100));
    *mic.model.lock().unwrap() = Some(b"ship it".to_vec());
    let Listened::Said { text, .. } = ears.hear_way(&mic, super::Mic::Model(held), false, Aim::default()) else { panic!("not heard") };
    assert_eq!(text, "ship it");
    assert!(!mic.shown.lock().unwrap().is_empty(), "nothing shown as he spoke");
}
