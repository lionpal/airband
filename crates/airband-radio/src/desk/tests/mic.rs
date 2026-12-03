//! The microphone is the desk's: it opens only when the desk says so, the screens draw what the desk says, and
//! what he says is kept from the first sample to the last whatever the screens do.
use super::fake::FakeTower;
use super::*;

const LINK: &str = "airband://pair?url=http%3A%2F%2F127.0.0.1%3A9&token=t1&name=studio";

/// A phone's microphone: open from `record_start` until the test closes it, as his second tap does. It
/// says what it was told.
#[derive(Default)]
struct Phone {
    open: Mutex<bool>,
    moved: Condvar,
    starts: Mutex<u32>,
    stops: Mutex<u32>,
    notes: Mutex<Vec<String>>,
    /// Its listening model hears "ship it" in anything.
    hears: bool,
}
impl Phone {
    /// His tap closes the microphone, as the host's capture does: the core reads what is left, then nothing.
    fn close(&self) {
        *self.open.lock().unwrap() = false;
        self.moved.notify_all();
    }
    fn wait_open(&self) {
        let waited = self.moved.wait_timeout_while(self.open.lock().unwrap(), Duration::from_secs(10), |open| !*open).unwrap().1;
        assert!(!waited.timed_out(), "the core never came for the microphone");
    }
}
impl DeskHost for Phone {
    fn secret(&self, _: String) -> Option<String> {
        None
    }
    fn keep_secret(&self, _: String, _: Option<String>) {}
    fn play(&self, _: u32, _: Vec<u8>, _: bool) {}
    fn record_start(&self, _: u32) -> bool {
        *self.starts.lock().unwrap() += 1;
        *self.open.lock().unwrap() = true;
        self.moved.notify_all();
        true
    }
    fn record_read(&self) -> Vec<u8> {
        let open = self.open.lock().unwrap();
        if !*open {
            return Vec::new();
        }
        // a tenth of a second of him talking
        let (open, _) = self.moved.wait_timeout_while(open, Duration::from_millis(100), |open| *open).unwrap();
        drop(open);
        crate::takes::tests::speech(1)[..3200].to_vec()
    }
    fn record_stop(&self) {
        *self.stops.lock().unwrap() += 1;
        self.close();
    }
    fn changed(&self) {}
    fn status(&self, _: RadioStatus) {}
    fn note(&self, text: String) {
        self.notes.lock().unwrap().push(text);
    }
    fn hearing(&self, _: String) {}
    fn words(&self, _: String, _: Vec<u32>, _: Vec<u32>) {}
    fn watching(&self) -> bool {
        true
    }
    fn device(&self) -> HostDevice {
        HostDevice::default()
    }
    fn run_model(&self, _: String, _: String, job: ChoiceJob, _: Vec<u8>) -> Option<Vec<u8>> {
        (self.hears && job == ChoiceJob::Ears).then(|| b"ship it".to_vec())
    }
}

/// A listening model the host runs, chosen and not ready yet: what he says is recorded whole and kept.
fn listening_chosen(desk: &Desk) {
    let m = crate::models::Model { kind: "tiny".into(), name: "Tiny".into(), job: airband_core::providers::Job::Ears, engine: "host-only".into(), version: "1".into(), base: "https://airband.dev/models/tiny".into(), files: Vec::new(), voices: Vec::new(), usual_voice: String::new(), credit: String::new(), with: [(crate::models::field::PREPARE.name().to_string(), serde_json::json!("Getting it ready"))].into() };
    desk.shared.senses.ears.set(Some(crate::ears::Own::Model(crate::engines::Held::of(&m, "/models/tiny/1".into()))));
}

/// A listening model the host runs, chosen and ready: it hears what the phone's engine says.
fn ready_listening_chosen(desk: &Desk) {
    let m = crate::models::Model { kind: "tiny".into(), name: "Tiny".into(), job: airband_core::providers::Job::Ears, engine: "host-only".into(), version: "1".into(), base: "https://airband.dev/models/tiny".into(), files: Vec::new(), voices: Vec::new(), usual_voice: String::new(), credit: String::new(), with: Default::default() };
    desk.shared.senses.ears.set(Some(crate::ears::Own::Model(crate::engines::Held::of(&m, "/models/tiny/1".into()))));
}

/// A desk that keeps what he says in `dir`, its computers stand-ins that do not answer.
fn keeping(phone: Arc<Phone>, dir: &str) -> Desk {
    keeping_through(phone, dir, Arc::default())
}
/// The same, its computers all reached through `tower`.
fn keeping_through(phone: Arc<Phone>, dir: &str, tower: Arc<FakeTower>) -> Desk {
    let (takes, _) = crate::takes::Takes::open(dir);
    let dial: Dial = Arc::new(move |_: &str| tower.clone() as Arc<dyn crate::link::Transport>);
    let chooser = crate::choices::Chooser::open(dir, phone.device());
    Desk { shared: Arc::new(Shared { kept_shared: Mutex::default(), state: Mutex::new(State::default()), floor: Floor::default(), moved: Condvar::new(), host: phone, chooser, senses: Arc::new(Senses { takes, ..Senses::default() }), key_test: crate::keys::pretend, dial: Some(dial), given: Mutex::default() }), data_dir: dir.into() }
}

/// Until the desk's microphone is shown as this, for up to a few seconds.
fn until(desk: &Desk, mic: MicState) -> MicState {
    for _ in 0..500 {
        if desk.view().mic == mic {
            break;
        }
        thread::sleep(Duration::from_millis(10));
    }
    desk.view().mic
}

#[test]
fn with_no_computer_the_microphone_stays_shut_and_he_is_told_why() {
    // the Talk tile and airband://talk once opened the microphone with no computer: it recorded with no button
    // on screen, and never closed
    let phone = Arc::new(Phone::default());
    let desk = Desk::through("", phone.clone(), |_| Arc::new(FakeTower::default()));
    listening_chosen(&desk);
    assert_eq!(desk.talk(None, None, None), MicTap::Nothing);
    assert_eq!(desk.view().mic, MicState::Shut);
    assert_eq!(*phone.starts.lock().unwrap(), 0, "the microphone opened");
    assert_eq!(phone.notes.lock().unwrap().as_slice(), ["Pair a computer first."]);
}

#[test]
fn with_nothing_to_listen_the_microphone_stays_shut_and_he_is_told_where_to_choose() {
    let phone = Arc::new(Phone::default());
    let tower = Arc::new(FakeTower::default());
    let t = tower.clone();
    let desk = Desk::through("", phone.clone(), move |_| t.clone());
    desk.set_links(vec![LINK.into()]);
    assert_eq!(desk.talk(None, None, None), MicTap::Nothing);
    assert_eq!(desk.view().mic, MicState::Shut);
    assert_eq!(phone.notes.lock().unwrap().as_slice(), [crate::ears::nothing_chosen()]);
}

#[test]
fn the_desk_opens_the_microphone_and_closes_it_on_his_second_tap_and_keeps_what_he_said() {
    let dir = std::env::temp_dir().join(format!("airband-mic-{}", airband_core::encode::random_hex(4)));
    std::fs::create_dir_all(&dir).unwrap();
    let phone = Arc::new(Phone::default());
    let desk = keeping(phone.clone(), &dir.display().to_string());
    listening_chosen(&desk);
    desk.set_links(vec![LINK.into()]);
    // first tap: open, drawn open, and the core comes for the audio
    assert_eq!(desk.talk(None, None, None), MicTap::Opened);
    assert_eq!(desk.view().mic, MicState::Open);
    phone.wait_open();
    // he talks for a while
    thread::sleep(Duration::from_millis(800));
    // a tap while it is open closes it: the host closes its audio, and it is drawn closing at once
    assert_eq!(desk.talk(None, None, None), MicTap::Closed);
    assert_eq!(desk.view().mic, MicState::Closing);
    phone.close();
    // what he said is taken off it, dealt with, and the microphone is shut
    assert_eq!(until(&desk, MicState::Shut), MicState::Shut);
    assert_eq!(*phone.starts.lock().unwrap(), 1);
    // kept, from the first sample to the last, until his computer has it
    let kept = desk.shared.senses.takes.all();
    assert_eq!(kept.len(), 1, "what he said was not kept");
    assert!(desk.shared.senses.takes.replay(&kept[0].id).is_some_and(|pcm| !pcm.is_empty()));
    // and the next tap opens it again
    assert_eq!(desk.talk(None, None, None), MicTap::Opened);
    phone.wait_open();
    desk.cancel_talk();
    phone.close();
    assert_eq!(until(&desk, MicState::Shut), MicState::Shut);
    std::fs::remove_dir_all(&dir).ok();
}

/// Until `done` says so, for up to ten seconds.
fn within(done: impl Fn() -> bool) -> bool {
    for _ in 0..1000 {
        if done() {
            return true;
        }
        thread::sleep(Duration::from_millis(10));
    }
    done()
}

#[test]
fn a_connection_replaced_before_it_came_for_the_sound_loses_none_of_it_and_it_reaches_his_computer() {
    // The host opens its capture as the desk says Opened. The connection the turn was handed to was stopped
    // before it came for the sound, and replaced while he was still talking: the host's capture was let go,
    // and what he had said by then was lost.
    use airband_core::radio::wire::at;
    let dir = crate::takes::tests::Folder::new();
    let phone = Arc::new(Phone { hears: true, ..Phone::default() });
    let tower = Arc::new(FakeTower::default());
    tower.answers::<at::Utterance>(&airband_core::radio::Outcome::Taken);
    let desk = keeping_through(phone.clone(), &dir.path(), tower.clone());
    ready_listening_chosen(&desk);
    desk.set_links(vec![LINK.into()]);
    desk.shared.state.lock().unwrap().computers[0].radio.stop();
    assert_eq!(desk.talk(None, None, None), MicTap::Opened);
    // the microphone is opened at once, and what he says is on the phone from its first sample
    phone.wait_open();
    thread::sleep(Duration::from_millis(300));
    let take = desk.shared.senses.takes.all().into_iter().next().expect("what he is saying is not on the phone");
    assert!(std::fs::metadata(std::path::Path::new(&crate::takes::takes_folder(dir.path())).join(format!("{}.pcm", take.id))).is_ok_and(|m| m.len() > 0), "nothing he said is on the phone yet");
    // his computer's connection is replaced while he talks: the microphone stays open
    desk.reconnect();
    thread::sleep(Duration::from_millis(300));
    assert_eq!(desk.view().mic, MicState::Open);
    assert_eq!(*phone.stops.lock().unwrap(), 0, "the host's capture was let go while he talked");
    // his tap closes it: what he said is heard, and goes to his computer under the id of its take
    assert_eq!(desk.talk(None, None, None), MicTap::Closed);
    phone.close();
    assert!(within(|| tower.asked_on::<at::Utterance>() == 1), "what he said never reached his computer");
    assert!(within(|| desk.shared.senses.takes.all().is_empty()), "his computer took it, and its recording was kept");
    assert_eq!(until(&desk, MicState::Shut), MicState::Shut);
    assert_eq!(*phone.starts.lock().unwrap(), 1);
}

/// A desk host's microphone, as a radio host's.
struct DeskMicOf<'a>(&'a Phone);
impl crate::Microphone for DeskMicOf<'_> {
    fn record_start(&self, rate: u32) -> bool {
        self.0.record_start(rate)
    }
    fn record_read(&self) -> Vec<u8> {
        self.0.record_read()
    }
    fn record_stop(&self) {
        self.0.record_stop();
    }
}

#[test]
fn his_cancel_lets_go_of_what_he_was_saying_even_a_calls_reply() {
    // On screen, cancel is the cross that closes the microphone and sends nothing, or a tap on his words that
    // moves them to the box to finish by hand: either way he chose to let the recording go. A reply a call
    // opened the microphone for, which is no turn of his own at the desk, once went on to his computer after
    // he cancelled it.
    let dir = crate::takes::tests::Folder::new();
    let phone = Arc::new(Phone::default());
    let desk = keeping(phone.clone(), &dir.path());
    let capture = desk.shared.senses.takes.capture(crate::takes::Aim::default());
    thread::scope(|s| {
        s.spawn(|| capture.record(&desk.shared.senses.takes, &DeskMicOf(&phone)));
        phone.wait_open();
        desk.cancel_talk();
        phone.close();
    });
    assert!(matches!(capture.ended(&desk.shared.senses.takes, crate::ears::Got::Words(Some("ship it".into()))), Listened::Nothing), "what he let go of was sent");
    assert!(desk.shared.senses.takes.all().is_empty(), "its recording was kept");
    // what he said and did not let go of is his, and kept
    let kept = desk.shared.senses.takes.capture(crate::takes::Aim::default());
    thread::scope(|s| {
        s.spawn(|| kept.record(&desk.shared.senses.takes, &DeskMicOf(&phone)));
        phone.wait_open();
        phone.close();
    });
    assert!(matches!(kept.ended(&desk.shared.senses.takes, crate::ears::Got::Words(Some("ship it".into()))), Listened::Said { .. }));
    assert_eq!(desk.shared.senses.takes.all().len(), 1);
}

#[test]
fn a_call_listening_for_his_reply_is_drawn_so_and_his_tap_ends_it_without_opening_another() {
    let phone = Arc::new(Phone::default());
    let desk = Desk::through("", phone.clone(), |_| Arc::new(FakeTower::default()));
    listening_chosen(&desk);
    desk.set_links(vec![LINK.into()]);
    let id = desk.shared.state.lock().unwrap().computers[0].id();
    let host = ComputerHost { shared: desk.shared.clone(), station: id };
    host.status(RadioStatus::Listening);
    assert_eq!(desk.view().mic, MicState::Reply);
    assert_eq!(desk.talk(None, None, None), MicTap::Closed);
    host.status(RadioStatus::Idle);
    assert_eq!(desk.view().mic, MicState::Shut);
    assert_eq!(*phone.starts.lock().unwrap(), 0);
}

#[test]
fn answering_hands_free_reads_the_question_then_opens_the_microphone_for_that_agent() {
    // the phone once did this itself: looked, read, waited, and opened the microphone if nothing had changed
    let phone = Arc::new(Phone::default());
    let desk = Desk::through("", phone.clone(), |_| Arc::new(FakeTower::default()));
    listening_chosen(&desk);
    desk.shared.state.lock().unwrap().computers.push(station("studio", 1, &[("shop two", "shop")], vec![msg("q1", 1, "shop two", "shop", true)]));
    // nobody of that name: he is told, and nothing opens
    assert_eq!(desk.answer_aloud("nobody".into()), MicTap::Nothing);
    assert_eq!(phone.notes.lock().unwrap().len(), 1);
    // no voice is chosen there, so nothing is read (he is told so by that computer's radio), and the microphone
    // opens for his answer, looking at that agent
    assert_eq!(desk.answer_aloud("shop two".into()), MicTap::Opened);
    assert_eq!(desk.view().focus.agent.as_deref(), Some("shop two"));
    // while he is talking, it is not opened again
    desk.shared.state.lock().unwrap().mic = Mic::Open(99);
    assert_eq!(desk.answer_aloud("shop two".into()), MicTap::Nothing);
}
