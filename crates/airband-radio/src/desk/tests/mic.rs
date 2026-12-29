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
    /// How much sound it has given, in bytes.
    given: Mutex<usize>,
    /// Opened, and nothing read off it yet: what it heard from its start is there to read, however late the
    /// core comes for it, even once he has closed it.
    fresh: Mutex<bool>,
    notes: Mutex<Vec<String>>,
    /// Its listening model hears "ship it" in anything.
    hears: bool,
    /// While set, its listening model has not made out his words yet.
    slow: Mutex<bool>,
    made_out: Condvar,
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
    fn vault(&self) -> Arc<dyn crate::Vault> {
        Arc::new(crate::vault::Memory::default())
    }
    fn play(&self, _: u32, _: Vec<u8>, _: bool) -> Option<String> { None }
    fn record_start(&self, _: u32) -> bool {
        *self.starts.lock().unwrap() += 1;
        *self.fresh.lock().unwrap() = true;
        *self.open.lock().unwrap() = true;
        self.moved.notify_all();
        true
    }
    fn record_read(&self) -> Vec<u8> {
        let open = self.open.lock().unwrap();
        let fresh = std::mem::take(&mut *self.fresh.lock().unwrap());
        if !*open && !fresh {
            return Vec::new();
        }
        // a tenth of a second of him talking
        let (open, _) = self.moved.wait_timeout_while(open, Duration::from_millis(100), |open| *open).unwrap();
        drop(open);
        *self.given.lock().unwrap() += 3200;
        crate::takes::tests::speech(1)[..3200].to_vec()
    }
    fn record_stop(&self) {
        *self.stops.lock().unwrap() += 1;
        self.close();
    }
    fn changed(&self) {}
    fn status(&self, _: RadioStatus) {}
    fn note(&self, text: String, _: NoteLevel) {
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
        drop(self.made_out.wait_while(self.slow.lock().unwrap(), |slow| *slow).unwrap());
        (self.hears && job == ChoiceJob::Ears).then(|| b"ship it".to_vec())
    }
}

/// A listening model the host runs, chosen and not ready yet: what he says is recorded whole and kept.
fn listening_chosen(desk: &Desk) {
    let m = crate::models::Model { kind: "tiny".into(), name: "Tiny".into(), short: String::new(), job: airband_core::providers::Job::Ears, engine: "host-only".into(), version: "1".into(), base: "https://airband.dev/models/tiny".into(), files: Vec::new(), voices: Vec::new(), usual_voice: String::new(), credit: String::new(), by_arch: None, with: [(crate::models::field::PREPARE.name().to_string(), serde_json::json!("Getting it ready"))].into() };
    desk.shared.senses.ears.set(Some(crate::ears::Own::Model(crate::engines::Held::of(&m, "/models/tiny/1".into(), crate::engines::DeviceKind::Phone))));
}

/// A listening model the host runs, chosen and ready: it hears what the phone's engine says.
fn ready_listening_chosen(desk: &Desk) {
    let m = crate::models::Model { kind: "tiny".into(), name: "Tiny".into(), short: String::new(), job: airband_core::providers::Job::Ears, engine: "host-only".into(), version: "1".into(), base: "https://airband.dev/models/tiny".into(), files: Vec::new(), voices: Vec::new(), usual_voice: String::new(), credit: String::new(), by_arch: None, with: Default::default() };
    desk.shared.senses.ears.set(Some(crate::ears::Own::Model(crate::engines::Held::of(&m, "/models/tiny/1".into(), crate::engines::DeviceKind::Phone))));
}

/// A desk that keeps what he says in `dir`, its computers stand-ins that do not answer.
fn keeping(phone: Arc<Phone>, dir: &str) -> Desk {
    keeping_through(phone, dir, Arc::default())
}
/// The same, its computers all reached through `tower`.
fn keeping_through(phone: Arc<Phone>, dir: &str, tower: Arc<FakeTower>) -> Desk {
    let (takes, _) = crate::takes::Takes::open(dir, crate::engines::DeviceKind::Phone);
    let dial: Dial = Arc::new(move |_: &str| tower.clone() as Arc<dyn crate::link::Transport>);
    let chooser = crate::choices::Chooser::open(dir, phone.device());
    Desk { shared: Arc::new(Shared::new(State::default(), phone, chooser, Arc::new(Senses { takes, ..Senses::default() }), crate::keys::pretend, Some(dial))), data_dir: dir.into() }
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
fn a_call_listening_for_his_reply_is_drawn_so_while_it_records_and_his_tap_ends_it_without_opening_another() {
    // The other way the microphone opens: a call opens it for his reply, through the radio's host. What is
    // drawn comes from the microphone recording, as for his own turn, and not from the radio saying it listens.
    let phone = Arc::new(Phone::default());
    let desk = Desk::through("", phone.clone(), |_| Arc::new(FakeTower::default()));
    listening_chosen(&desk);
    desk.set_links(vec![LINK.into()]);
    let id = desk.shared.state.lock().unwrap().computers[0].id();
    let host = ComputerHost { shared: desk.shared.clone(), station: id };
    // saying it listens draws nothing: the microphone is not recording
    host.status(RadioStatus::Listening);
    assert_eq!(desk.view().mic, MicState::Shut);
    let capture = desk.shared.senses.takes.capture(crate::takes::Aim::default());
    thread::scope(|s| {
        // as a call records his reply ([`crate::ears::Ears::hear`])
        s.spawn(|| capture.record(&desk.shared.senses.takes, &host));
        phone.wait_open();
        let watch = Watch::start(&desk, &phone);
        thread::sleep(Duration::from_millis(300));
        assert_eq!(watch.stop(), Vec::<MicState>::new(), "it recorded while drawn as something else");
        assert_eq!(desk.view().mic, MicState::Reply);
        // his tap ends it, and opens nothing of his own
        assert_eq!(desk.talk(None, None, None), MicTap::Closed);
        phone.close();
    });
    // stopped: shut, though the radio has not said it stopped listening
    assert_eq!(desk.view().mic, MicState::Shut);
    host.status(RadioStatus::Idle);
    assert_eq!(*phone.starts.lock().unwrap(), 1);
}

/// Watches what the screens draw of the microphone while the host's is recording, until stopped: anything
/// but open or a call's reply while it records is noted.
struct Watch {
    stop: Arc<std::sync::atomic::AtomicBool>,
    seen: thread::JoinHandle<Vec<MicState>>,
}
impl Watch {
    fn start(desk: &Desk, phone: &Arc<Phone>) -> Watch {
        let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let (shared, phone, until) = (desk.shared.clone(), phone.clone(), stop.clone());
        let desk = Desk { shared, data_dir: String::new() };
        let seen = thread::spawn(move || {
            let mut wrong = Vec::new();
            while !until.load(std::sync::atomic::Ordering::SeqCst) {
                let recording = *phone.open.lock().unwrap();
                let mic = desk.view().mic;
                if recording && !matches!(mic, MicState::Open | MicState::Reply) {
                    wrong.push(mic);
                }
                thread::sleep(Duration::from_millis(5));
            }
            wrong
        });
        Watch { stop, seen }
    }
    /// What was drawn wrong while it recorded.
    fn stop(self) -> Vec<MicState> {
        self.stop.store(true, std::sync::atomic::Ordering::SeqCst);
        self.seen.join().unwrap()
    }
}

#[test]
fn answering_hands_free_keeps_the_mic_closed_for_an_unread_question() {
    // the phone once did this itself: looked, read, waited, and opened the microphone if nothing had changed
    let phone = Arc::new(Phone::default());
    let desk = Desk::through("", phone.clone(), |_| Arc::new(FakeTower::default()));
    listening_chosen(&desk);
    desk.shared.state.lock().unwrap().computers.push(station("studio", 1, &[("shop two", "shop")], vec![msg("q1", 1, "shop two", "shop", true)]));
    // nobody of that name: he is told, and nothing opens
    assert_eq!(desk.answer_aloud("nobody".into()), MicTap::Nothing);
    assert_eq!(phone.notes.lock().unwrap().len(), 1);
    // No voice is chosen. He cannot answer a question he did not hear.
    assert_eq!(desk.answer_aloud("shop two".into()), MicTap::Nothing);
    assert_eq!(desk.view().focus.agent.as_deref(), Some("shop two"));
    // Once there is no question, he can still start talking to that agent.
    desk.shared.state.lock().unwrap().computers[0].open.clear();
    assert_eq!(desk.answer_aloud("shop two".into()), MicTap::Opened);
    assert_eq!(desk.view().focus.agent.as_deref(), Some("shop two"));
    // while he is talking, it is not opened again
    desk.shared.state.lock().unwrap().mic = Mic::Open(99);
    assert_eq!(desk.answer_aloud("shop two".into()), MicTap::Nothing);
}

/// A tower reached over a slow link: every request waits `delay` before the stand-in answers it, and with
/// `never` it never answers at all (each request gives up after the delay, as one that timed out).
struct SlowLink {
    tower: Arc<FakeTower>,
    delay: Duration,
    never: std::sync::atomic::AtomicBool,
}
impl crate::link::Transport for SlowLink {
    fn exchange(&self, asked: crate::link::Asked) -> Result<(u16, serde_json::Value), crate::link::LinkError> {
        thread::sleep(self.delay);
        if self.never.load(std::sync::atomic::Ordering::SeqCst) {
            return Err(crate::link::LinkError::Unreachable(crate::link::Way::Paired));
        }
        self.tower.exchange(asked)
    }
}

/// A phone whose listening model on the device hears "ship it", noting when the microphone opened and when
/// his words were first shown.
#[derive(Default)]
struct Timed {
    phone: Phone,
    began: Mutex<Option<std::time::Instant>>,
    opened: Mutex<Option<u128>>,
    shown: Mutex<Option<u128>>,
}
impl Timed {
    fn ms(&self) -> u128 {
        self.began.lock().unwrap().map_or(0, |b| b.elapsed().as_millis())
    }
}
impl DeskHost for Timed {
    fn vault(&self) -> Arc<dyn crate::Vault> {
        Arc::new(crate::vault::Memory::default())
    }
    fn play(&self, _: u32, _: Vec<u8>, _: bool) -> Option<String> { None }
    fn record_start(&self, rate: u32) -> bool {
        self.opened.lock().unwrap().get_or_insert(self.ms());
        self.phone.record_start(rate)
    }
    fn record_read(&self) -> Vec<u8> {
        self.phone.record_read()
    }
    fn record_stop(&self) {
        self.phone.record_stop();
    }
    fn changed(&self) {}
    fn status(&self, _: RadioStatus) {}
    fn note(&self, _: String, _: NoteLevel) {}
    fn hearing(&self, text: String) {
        if !text.is_empty() {
            let at = self.ms();
            self.shown.lock().unwrap().get_or_insert(at);
        }
    }
    fn words(&self, _: String, _: Vec<u32>, _: Vec<u32>) {}
    fn watching(&self) -> bool {
        true
    }
    fn device(&self) -> HostDevice {
        HostDevice::default()
    }
    fn run_model(&self, _: String, _: String, job: ChoiceJob, _: Vec<u8>) -> Option<Vec<u8>> {
        (job == ChoiceJob::Ears).then(|| b"ship it".to_vec())
    }
}

/// He taps, talks for a second and taps again, with the listening model on the device and his computer
/// reached over `link`: when the microphone opened and when his words were first shown, in ms from his tap,
/// and the desk, its phone and the folder its takes are kept in.
fn talk_over(delay: Duration, never: bool) -> (u128, u128, Desk, Arc<Timed>, Arc<SlowLink>, crate::takes::tests::Folder) {
    use airband_core::radio::wire::at;
    let dir = crate::takes::tests::Folder::new();
    let phone = Arc::new(Timed::default());
    let tower = Arc::new(FakeTower::default());
    tower.answers::<at::Utterance>(&airband_core::radio::Outcome::Taken);
    let link = Arc::new(SlowLink { tower, delay, never: std::sync::atomic::AtomicBool::new(never) });
    let (takes, _) = crate::takes::Takes::open(&dir.path(), crate::engines::DeviceKind::Phone);
    let to = link.clone();
    let dial: Dial = Arc::new(move |_: &str| to.clone() as Arc<dyn crate::link::Transport>);
    let chooser = crate::choices::Chooser::open(&dir.path(), phone.device());
    let desk = Desk { shared: Arc::new(Shared::new(State::default(), phone.clone(), chooser, Arc::new(Senses { takes, ..Senses::default() }), crate::keys::pretend, Some(dial))), data_dir: dir.path() };
    ready_listening_chosen(&desk);
    desk.set_links(vec![LINK.into()]);
    *phone.began.lock().unwrap() = Some(std::time::Instant::now());
    assert_eq!(desk.talk(None, None, None), MicTap::Opened);
    phone.phone.wait_open();
    // he talks for a second, while his words are read again as he goes
    thread::sleep(Duration::from_millis(1000));
    assert_eq!(desk.talk(None, None, None), MicTap::Closed);
    phone.phone.close();
    // His words are read again on a thread of their own, and on a busy computer the first reading can come just
    // after he taps again. When it came is what is measured, so it is waited for, not looked for once.
    assert!(within(|| phone.shown.lock().unwrap().is_some()), "his words were never shown");
    let (opened, shown) = (phone.opened.lock().unwrap().expect("the microphone never opened"), phone.shown.lock().unwrap().expect("his words were shown"));
    (opened, shown, desk, phone, link, dir)
}

#[test]
fn with_the_listening_model_on_the_phone_a_slow_or_silent_link_never_slows_his_words() {
    use airband_core::radio::wire::at;
    let (opened, shown, desk, ..) = talk_over(Duration::ZERO, false);
    println!("instant tower: microphone open at {opened} ms, his words shown at {shown} ms");
    assert!(within(|| desk.view().mic == MicState::Shut));
    // a tower that takes three seconds to answer anything, and one that never answers
    for never in [false, true] {
        let (slow_opened, slow_shown, desk, _phone, link, _dir) = talk_over(Duration::from_secs(3), never);
        println!("tower {}: microphone open at {slow_opened} ms, his words shown at {slow_shown} ms", if never { "that never answers" } else { "three seconds slow" });
        // The microphone opens and his words show long before this link could answer anything: every answer
        // of it takes three seconds, so anything that waited on it would come at least that much later than with
        // a tower that answers at once. They are allowed up to two seconds later, not closer: on CI Windows
        // machines the last case has opened the microphone at 752 ms against 9 ms, and at 1520 ms against
        // 239 ms, with the desks of the cases before it still running beside it. Neither is the link, since any
        // wait on it is three seconds.
        let link_takes = 3000;
        assert!(slow_opened + 1000 <= opened + link_takes, "the microphone waited on the link: {slow_opened} ms against {opened} ms");
        assert!(slow_shown + 1000 <= shown + link_takes, "his words waited on the link: {slow_shown} ms against {shown} ms");
        // and the microphone is done with as soon: what he said waits in the outbox, not on the screen
        assert!(within(|| desk.view().mic == MicState::Shut), "the microphone waited on the link");
        // what he said is kept until his computer has it, and goes once the link is back
        assert_eq!(desk.shared.senses.takes.all().len(), 1, "what he said was not kept");
        link.never.store(false, std::sync::atomic::Ordering::SeqCst);
        let delivered = (0..30).any(|_| {
            thread::sleep(Duration::from_millis(500));
            link.tower.asked_on::<at::Utterance>() >= 1 && desk.shared.senses.takes.all().is_empty()
        });
        assert!(delivered, "what he said never reached his computer once the link was back");
    }
}

#[test]
fn what_the_listening_service_could_not_be_reached_for_is_heard_by_itself_once_it_can_be_and_goes() {
    use airband_core::radio::wire::at;
    use crate::takes::Unheard;
    let dir = crate::takes::tests::Folder::new();
    let phone = Arc::new(Phone { hears: true, ..Phone::default() });
    let tower = Arc::new(FakeTower::default());
    tower.answers::<at::Utterance>(&airband_core::radio::Outcome::Taken);
    let desk = keeping_through(phone.clone(), &dir.path(), tower.clone());
    desk.set_links(vec![LINK.into()]);
    // two recordings: the line went for one, and the service said no to the other
    let take = |why: Unheard| {
        let capture = desk.shared.senses.takes.capture(crate::takes::Aim::default());
        thread::scope(|s| {
            s.spawn(|| capture.record(&desk.shared.senses.takes, &DeskMicOf(&phone)));
            phone.wait_open();
            thread::sleep(Duration::from_millis(300));
            phone.close();
        });
        let Listened::Unheard { take, .. } = capture.ended(&desk.shared.senses.takes, crate::ears::Got::Failed(why)) else { panic!("it was taken as heard") };
        take
    };
    let dropped = take(Unheard::Dropped);
    let refused = take(Unheard::Service { why: "Fixture service: that key is not valid.".into() });
    // the listening he chose can be reached now (here a model, which always can)
    ready_listening_chosen(&desk);
    crate::desk::takes::hear_when_back(&desk.shared);
    // the one the service could not hear is heard by it and goes to his computer, with nothing more told him
    assert!(within(|| tower.asked_on::<at::Utterance>() == 1), "it was never heard again");
    assert!(within(|| !desk.shared.senses.takes.all().iter().any(|t| t.id == dropped)), "its recording was kept after his computer had it");
    assert!(phone.notes.lock().unwrap().is_empty(), "{:?}", phone.notes.lock().unwrap());
    // the one it said no to waits for him: trying it again by itself would only be told no again
    assert!(desk.shared.senses.takes.all().iter().any(|t| t.id == refused && matches!(t.stage, crate::takes::Stage::Unheard { .. })));
    assert!(within(|| !desk.shared.senses.ears.retrying.load(std::sync::atomic::Ordering::SeqCst)));
}

/// A call's reply the listening service could not be reached for is heard once it can be, as a turn's is: the
/// call tells its ears, and the desk set them to start hearing it again. And what the app closed on while he
/// spoke is heard once when the desk looks, and goes.
#[test]
fn a_calls_reply_and_a_recording_the_app_closed_on_are_heard_by_themselves() {
    use airband_core::radio::wire::at;
    use crate::takes::Unheard;
    let dir = crate::takes::tests::Folder::new();
    let phone = Arc::new(Phone { hears: true, ..Phone::default() });
    let tower = Arc::new(FakeTower::default());
    tower.answers::<at::Utterance>(&airband_core::radio::Outcome::Taken);
    let desk = keeping_through(phone.clone(), &dir.path(), tower.clone());
    // as the app's desk is made
    crate::desk::takes::when_back_on_calls(&desk.shared);
    desk.set_links(vec![LINK.into()]);
    let take = |why: Unheard| {
        let capture = desk.shared.senses.takes.capture(crate::takes::Aim::default());
        thread::scope(|s| {
            s.spawn(|| capture.record(&desk.shared.senses.takes, &DeskMicOf(&phone)));
            phone.wait_open();
            thread::sleep(Duration::from_millis(300));
            phone.close();
        });
        let Listened::Unheard { take, .. } = capture.ended(&desk.shared.senses.takes, crate::ears::Got::Failed(why)) else { panic!("it was taken as heard") };
        take
    };
    ready_listening_chosen(&desk);
    // on a call: the line to the service went
    let on_call = take(Unheard::Dropped);
    crate::ears::Ears::new(desk.shared.senses.clone()).unheard(&Unheard::Dropped);
    assert!(within(|| tower.asked_on::<at::Utterance>() == 1), "a call's reply was never heard again");
    assert!(within(|| !desk.shared.senses.takes.all().iter().any(|t| t.id == on_call)));
    // the app closed while he spoke
    let cut = take(Unheard::Interrupted);
    crate::desk::takes::hear_cut_off(&desk.shared);
    // heard, and in an outbox on its way to his computer (which sends it once the one before has settled)
    let stage = |id: &str| desk.shared.senses.takes.all().into_iter().find(|t| t.id == id).map(|t| t.stage);
    assert!(matches!(stage(&cut), Some(crate::takes::Stage::Sent { .. })), "what the app closed on was never heard: {:?}", stage(&cut));
    assert!(desk.view().feed.iter().any(|m| m.id == cut && m.his), "and it is his line in the chat");
    assert!(phone.notes.lock().unwrap().is_empty(), "{:?}", phone.notes.lock().unwrap());
}

/// His computers with their agents (`two`), their connections stopped so nothing he says leaves their outboxes,
/// a listening model ready that hears "ship it", and what he says kept in `dir`.
fn agents_desk(phone: Arc<Phone>, dir: &str) -> Desk {
    let (takes, _) = crate::takes::Takes::open(dir, crate::engines::DeviceKind::Phone);
    let chooser = crate::choices::Chooser::open(dir, phone.device());
    let desk = Desk { shared: Arc::new(Shared::new(two(), phone, chooser, Arc::new(Senses { takes, ..Senses::default() }), crate::keys::pretend, None)), data_dir: dir.into() };
    ready_listening_chosen(&desk);
    desk
}

/// What waits in the first computer's outbox.
fn waiting(desk: &Desk) -> Vec<Outgoing> {
    desk.shared.state.lock().unwrap().computers[0].radio.unsent()
}

/// He is in agent A's chat and presses the microphone, as the app does: with where he is looking.
fn talk_in_chat_of_a(desk: &Desk) -> String {
    let a = desk.shared.state.lock().unwrap().computers[0].agents[0].clone();
    desk.look(Some(a.room.clone()), Some(a.id.clone()));
    assert_eq!(desk.talk(None, Some(a.room), Some(a.id.clone())), MicTap::Opened);
    a.id
}

#[test]
fn words_he_began_in_one_agents_chat_go_to_that_agent_wherever_he_is_looking_when_they_are_made_out() {
    // He dictated in one agent's chat, tapped send and went straight back to everyone: who it was for must be
    // where he was when he spoke, never where he is looking once his words are made out.
    let dir = crate::takes::tests::Folder::new();
    let phone = Arc::new(Phone { hears: true, slow: Mutex::new(true), ..Phone::default() });
    let desk = agents_desk(phone.clone(), &dir.path());
    let a = talk_in_chat_of_a(&desk);
    phone.wait_open();
    thread::sleep(Duration::from_millis(200));
    assert_eq!(desk.talk(None, None, None), MicTap::Closed);
    phone.close();
    // back to everyone, before the words are made out
    desk.look(None, None);
    *phone.slow.lock().unwrap() = false;
    phone.made_out.notify_all();
    assert!(within(|| !waiting(&desk).is_empty()), "what he said never went into the outbox");
    let out = waiting(&desk).remove(0);
    assert_eq!(out.to, vec![a], "his words went to whoever he was looking at when they were made out");
}

#[test]
fn picking_another_agent_while_he_talks_keeps_the_microphone_open_and_sends_all_he_said_to_that_one() {
    // In the car, the voice screen over the list: he starts talking with A, picks B from the list and goes on.
    // The microphone never closes, nothing he said is let go, and all of it goes to B.
    let dir = crate::takes::tests::Folder::new();
    let phone = Arc::new(Phone { hears: true, ..Phone::default() });
    let desk = agents_desk(phone.clone(), &dir.path());
    talk_in_chat_of_a(&desk);
    phone.wait_open();
    thread::sleep(Duration::from_millis(200));
    let b = desk.shared.state.lock().unwrap().computers[0].agents[1].id.clone();
    desk.address(Some(b.clone()), None);
    assert_eq!(desk.view().mic, MicState::Open, "picking someone closed the microphone");
    assert_eq!(desk.view().focus.agent.as_deref(), Some(b.as_str()));
    thread::sleep(Duration::from_millis(200));
    assert_eq!(*phone.starts.lock().unwrap(), 1, "the recording was started again");
    assert_eq!(*phone.stops.lock().unwrap(), 0, "the recording stopped at the switch");
    assert_eq!(desk.talk(None, None, None), MicTap::Closed);
    phone.close();
    assert!(within(|| !waiting(&desk).is_empty()), "what he said never went into the outbox");
    let out = waiting(&desk).remove(0);
    assert_eq!(out.to, vec![b.clone()], "his words went to the one he was talking with before he picked");
    // once sent, picking again moves nothing
    desk.address(None, None);
    assert_eq!(waiting(&desk).remove(0).to, vec![b]);
}

#[test]
fn opening_another_agents_chat_while_he_talks_sends_what_he_says_to_that_one() {
    // He starts talking in A's chat, then opens B's: the screen says B, and all he said goes to B, as it does
    // when he picks B in the car.
    let dir = crate::takes::tests::Folder::new();
    let phone = Arc::new(Phone { hears: true, ..Phone::default() });
    let desk = agents_desk(phone.clone(), &dir.path());
    talk_in_chat_of_a(&desk);
    phone.wait_open();
    thread::sleep(Duration::from_millis(200));
    let b = desk.shared.state.lock().unwrap().computers[0].agents[1].clone();
    desk.look(Some(b.room.clone()), Some(b.id.clone()));
    assert_eq!(desk.view().mic, MicState::Open, "looking elsewhere closed the microphone");
    assert_eq!(*phone.stops.lock().unwrap(), 0, "the recording stopped at the switch");
    assert_eq!(desk.talk(None, None, None), MicTap::Closed);
    phone.close();
    assert!(within(|| !waiting(&desk).is_empty()), "what he said never went into the outbox");
    assert_eq!(waiting(&desk).remove(0).to, vec![b.id], "his words went to the chat he began in, not the one he opened");
}

#[test]
fn going_back_to_everyone_while_he_talks_keeps_his_words_for_the_agent_he_began_with() {
    // He starts in A's chat, goes back to everyone's and names nobody: his words still go to A. Opening B's chat
    // after that sends them to B: the last one he named.
    let dir = crate::takes::tests::Folder::new();
    let phone = Arc::new(Phone { hears: true, ..Phone::default() });
    let desk = agents_desk(phone.clone(), &dir.path());
    let a = talk_in_chat_of_a(&desk);
    phone.wait_open();
    let take = desk.shared.state.lock().unwrap().turn_take.clone().expect("a turn").1;
    let aimed = || desk.shared.senses.takes.aim(&take).expect("its aim").agent;
    desk.look(None, None);
    desk.pick(None);
    assert_eq!(aimed(), Some(a), "going back to everyone sent his words to nobody");
    let b = desk.shared.state.lock().unwrap().computers[0].agents[1].clone();
    desk.look(Some(b.room.clone()), Some(b.id.clone()));
    desk.look(None, None);
    assert_eq!(aimed(), Some(b.id), "his words did not go to the last agent he named");
    assert_eq!(desk.talk(None, None, None), MicTap::Closed);
    phone.close();
}

#[test]
fn words_typed_in_one_agents_chat_go_where_the_card_says_after_he_goes_back_to_everyone() {
    // He types in A's chat and goes back to everyone's: the card above the box still says A, and what he sends
    // goes to A. Once the box is empty again, nothing is kept: everyone's names nobody.
    let dir = crate::takes::tests::Folder::new();
    let phone = Arc::new(Phone::default());
    let desk = agents_desk(phone.clone(), &dir.path());
    let a = desk.shared.state.lock().unwrap().computers[0].agents[0].clone();
    desk.look(Some(a.room.clone()), Some(a.id.clone()));
    desk.typing("hello".into(), Some(a.id.clone()));
    desk.look(None, None);
    assert_eq!(desk.view().composer.agent.as_deref(), Some(a.id.as_str()), "the card forgot whom he was typing to");
    assert!(desk.send("hello".into(), None, None, None).is_none(), "it was not taken");
    let to = || {
        let sent = waiting(&desk).into_iter().map(|o| o.to).next();
        sent.or_else(|| desk.view().feed.into_iter().rev().find(|m| m.his).map(|m| m.to_agents))
    };
    assert!(within(|| to().is_some()), "what he typed went nowhere");
    assert_eq!(to(), Some(vec![a.id.clone()]), "what he typed did not go where the card said");
    desk.typing(String::new(), None);
    assert_eq!(desk.view().composer.agent, None, "an empty box still names the one he typed to before");
}

#[test]
fn picking_a_message_while_he_talks_answers_it_with_what_he_says() {
    // He starts talking to everyone and taps one of B's messages: what he says answers it.
    let dir = crate::takes::tests::Folder::new();
    let phone = Arc::new(Phone { hears: true, ..Phone::default() });
    let desk = agents_desk(phone.clone(), &dir.path());
    assert_eq!(desk.talk(None, None, None), MicTap::Opened);
    phone.wait_open();
    thread::sleep(Duration::from_millis(200));
    let b = desk.shared.state.lock().unwrap().computers[0].agents[1].id.clone();
    let m = desk.view().feed.into_iter().rev().find(|m| m.agent.as_deref() == Some(b.as_str())).expect("a message of B's").id;
    desk.pick(Some(m.clone()));
    assert_eq!(desk.view().mic, MicState::Open, "picking closed the microphone");
    assert_eq!(desk.talk(None, None, None), MicTap::Closed);
    phone.close();
    assert!(within(|| !waiting(&desk).is_empty()), "what he said never went into the outbox");
    let out = waiting(&desk).remove(0);
    assert_eq!(out.re.as_deref(), Some(m.as_str()), "his words did not answer the message he picked as he talked");
}

/// A listening service of the catalogue's that takes a whole recording, reached at a stand-in on this machine
/// at `port` that answers each recording with "ship it": his backup.
fn backup_at(port: u16) -> airband_core::providers::Use {
    let (p, o) = airband_core::providers::in_order(airband_core::providers::Job::Ears).into_iter().find(|(p, o)| crate::hears::by_upload(&crate::services::service_of(&p.id, &o.id, "", HashMap::new()))).expect("a row that listens by upload");
    // a key only for a row that says how it takes one
    let key = if p.key { "k" } else { "" };
    crate::services::service_of(&p.id, &o.id, key, HashMap::from([(crate::models::field::URL.name().to_string(), format!("http://127.0.0.1:{port}/v1"))]))
}

/// The stand-in: each request read whole, and answered with these words.
fn uploads_heard(words: &'static str) -> u16 {
    use std::io::{BufRead, Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    thread::spawn(move || {
        for tcp in listener.incoming() {
            let Ok(tcp) = tcp else { return };
            let mut r = std::io::BufReader::new(tcp);
            let mut length = 0usize;
            loop {
                let mut line = String::new();
                if r.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
                    break;
                }
                if let Some((name, value)) = line.split_once(':')
                    && name.eq_ignore_ascii_case("content-length")
                {
                    length = value.trim().parse().unwrap_or(0);
                }
            }
            let mut body = vec![0u8; length];
            let _ = r.read_exact(&mut body);
            let answer = serde_json::json!({ "text": words }).to_string();
            let _ = write!(r.get_mut(), "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{answer}", answer.len());
        }
    });
    port
}

#[test]
fn while_the_listening_model_gets_ready_his_backup_hears_him_and_his_words_go() {
    let dir = crate::takes::tests::Folder::new();
    let phone = Arc::new(Phone::default());
    let desk = agents_desk(phone.clone(), &dir.path());
    listening_chosen(&desk);
    desk.shared.senses.ears.set_backup(Some(backup_at(uploads_heard("ship it"))));
    let a = talk_in_chat_of_a(&desk);
    phone.wait_open();
    thread::sleep(Duration::from_millis(200));
    assert_eq!(desk.talk(None, None, None), MicTap::Closed);
    phone.close();
    assert!(within(|| !waiting(&desk).is_empty()), "what he said was not sent");
    let out = waiting(&desk).remove(0);
    assert_eq!((out.text.as_str(), out.to.clone()), ("ship it", vec![a]));
    // nothing of it is left waiting for the model to be ready
    assert!(!desk.shared.senses.takes.all().iter().any(|t| matches!(t.stage, crate::takes::Stage::Unheard { .. })));
}

#[test]
fn while_the_listening_model_gets_ready_a_backup_that_fails_leaves_what_he_said_for_the_model() {
    let dir = crate::takes::tests::Folder::new();
    let phone = Arc::new(Phone::default());
    let desk = agents_desk(phone.clone(), &dir.path());
    listening_chosen(&desk);
    // nothing answers where the backup is
    desk.shared.senses.ears.set_backup(Some(backup_at(9)));
    talk_in_chat_of_a(&desk);
    phone.wait_open();
    thread::sleep(Duration::from_millis(200));
    assert_eq!(desk.talk(None, None, None), MicTap::Closed);
    phone.close();
    assert_eq!(until(&desk, MicState::Shut), MicState::Shut);
    assert!(within(|| desk.shared.senses.takes.all().iter().any(|t| matches!(&t.stage, crate::takes::Stage::Unheard { why: crate::takes::Unheard::NotReady { model, .. } } if model == "Tiny"))), "not kept until the model is ready");
    assert!(waiting(&desk).is_empty());
}

#[test]
fn his_cancel_while_he_talks_sends_nothing() {
    let dir = crate::takes::tests::Folder::new();
    let phone = Arc::new(Phone { hears: true, ..Phone::default() });
    let desk = agents_desk(phone.clone(), &dir.path());
    talk_in_chat_of_a(&desk);
    phone.wait_open();
    thread::sleep(Duration::from_millis(200));
    desk.cancel_talk();
    phone.close();
    assert_eq!(until(&desk, MicState::Shut), MicState::Shut);
    thread::sleep(Duration::from_millis(200));
    assert!(waiting(&desk).is_empty(), "what he let go of was sent");
    assert!(desk.shared.senses.takes.all().is_empty(), "what he let go of was kept");
}

#[test]
fn his_cancel_after_he_closed_the_microphone_and_before_his_words_are_made_out_sends_nothing() {
    // the cross stays while his words are being made out: a cancel then once went on to send them
    let dir = crate::takes::tests::Folder::new();
    let phone = Arc::new(Phone { hears: true, slow: Mutex::new(true), ..Phone::default() });
    let desk = agents_desk(phone.clone(), &dir.path());
    talk_in_chat_of_a(&desk);
    phone.wait_open();
    thread::sleep(Duration::from_millis(200));
    assert_eq!(desk.talk(None, None, None), MicTap::Closed);
    phone.close();
    assert!(within(|| *phone.stops.lock().unwrap() == 1));
    desk.cancel_talk();
    *phone.slow.lock().unwrap() = false;
    phone.made_out.notify_all();
    assert_eq!(until(&desk, MicState::Shut), MicState::Shut);
    // its record goes when the listening ends, a moment after the microphone shows as shut
    assert!(within(|| desk.shared.senses.takes.all().is_empty()), "what he let go of was kept");
    assert!(waiting(&desk).is_empty(), "what he let go of was sent");
}

#[test]
fn his_cancel_after_his_words_are_waiting_to_go_takes_them_back_before_they_are_sent() {
    // his cancel reached the core a moment after his words went into the outbox
    let dir = crate::takes::tests::Folder::new();
    let phone = Arc::new(Phone { hears: true, ..Phone::default() });
    let desk = agents_desk(phone.clone(), &dir.path());
    talk_in_chat_of_a(&desk);
    phone.wait_open();
    thread::sleep(Duration::from_millis(200));
    assert_eq!(desk.talk(None, None, None), MicTap::Closed);
    phone.close();
    assert!(within(|| !waiting(&desk).is_empty()), "what he said never went into the outbox");
    desk.cancel_talk();
    assert!(waiting(&desk).is_empty(), "what he let go of stayed in the outbox to be sent");
    assert!(desk.shared.senses.takes.all().is_empty(), "what he let go of was kept");
}

#[test]
fn his_cancel_lets_go_of_only_the_turn_he_is_on_and_not_words_of_an_earlier_one_still_being_made_out() {
    let dir = crate::takes::tests::Folder::new();
    let phone = Arc::new(Phone { hears: true, slow: Mutex::new(true), ..Phone::default() });
    let desk = agents_desk(phone.clone(), &dir.path());
    // the first: said and sent, still being made out
    talk_in_chat_of_a(&desk);
    phone.wait_open();
    thread::sleep(Duration::from_millis(200));
    assert_eq!(desk.talk(None, None, None), MicTap::Closed);
    phone.close();
    assert!(within(|| *phone.stops.lock().unwrap() == 1));
    // the second, opened meanwhile, and cancelled
    assert_eq!(desk.talk(None, None, None), MicTap::Opened);
    phone.wait_open();
    thread::sleep(Duration::from_millis(200));
    desk.cancel_talk();
    phone.close();
    *phone.slow.lock().unwrap() = false;
    phone.made_out.notify_all();
    assert!(within(|| waiting(&desk).len() == 1), "the words of his first turn were let go with his second");
    thread::sleep(Duration::from_millis(300));
    assert_eq!(waiting(&desk).len(), 1, "what he let go of was sent");
}

#[test]
fn words_for_an_agent_go_to_him_even_when_his_computers_list_is_still_being_had_again_as_they_go() {
    // he went to the home screen as his words were made out; back, his computer's agents were not listed yet,
    // and the words went to nobody, for his computer to guess who they were for
    let dir = crate::takes::tests::Folder::new();
    let phone = Arc::new(Phone { hears: true, slow: Mutex::new(true), ..Phone::default() });
    let desk = agents_desk(phone.clone(), &dir.path());
    desk.shared.state.lock().unwrap().computers.truncate(1);
    let a = talk_in_chat_of_a(&desk);
    phone.wait_open();
    thread::sleep(Duration::from_millis(200));
    assert_eq!(desk.talk(None, None, None), MicTap::Closed);
    phone.close();
    desk.look(None, None);
    desk.shared.state.lock().unwrap().computers[0].agents.clear();
    *phone.slow.lock().unwrap() = false;
    phone.made_out.notify_all();
    assert!(within(|| !waiting(&desk).is_empty()), "what he said never went into the outbox");
    assert_eq!(waiting(&desk).remove(0).to, vec![a], "his words went to nobody in particular");
}

/// A listening service of the catalogue's heard live, whose pass is asked for at `port` on this machine, where
/// nothing answers: a backup that fails the moment it is tried.
fn live_backup_at(port: u16) -> airband_core::providers::Use {
    let (p, o) = airband_core::providers::in_order(airband_core::providers::Job::Ears).into_iter().find(|(p, o)| p.id == "openai" && crate::ears::live(o).is_some()).expect("a row heard live whose pass is asked for where its url says");
    crate::services::service_of(&p.id, &o.id, "k", HashMap::from([(crate::models::field::URL.name().to_string(), format!("http://127.0.0.1:{port}/v1"))]))
}

/// He holds the microphone open while the listening model gets ready and his live backup fails at once: it is
/// drawn open, and said to be still recording, all the while it records, until he closes it. What he said is
/// kept whole, to be heard by the model once it is ready.
fn backup_fails_at_once_while_he_talks(desk: &Desk, phone: &Arc<Phone>) {
    phone.wait_open();
    let watch = Watch::start(desk, phone);
    // long enough for the backup to have failed, and well past it
    assert!(within(|| desk.view().composer.line.as_deref() == Some("still recording \u{b7} tap to send")), "not said to be still recording: {:?}", desk.view().composer.line);
    thread::sleep(Duration::from_millis(500));
    assert_eq!(desk.view().mic, MicState::Open);
    assert_eq!(*phone.stops.lock().unwrap(), 0, "the core stopped the microphone before he did");
    assert_eq!(watch.stop(), Vec::<MicState>::new(), "it recorded while drawn as something else");
    assert_eq!(desk.talk(None, None, None), MicTap::Closed);
    phone.close();
    assert_eq!(until(desk, MicState::Shut), MicState::Shut);
    assert!(within(|| desk.shared.senses.takes.all().iter().any(|t| matches!(t.stage, crate::takes::Stage::Unheard { .. }))), "not kept");
    let kept = desk.shared.senses.takes.all();
    let crate::takes::Stage::Unheard { why: crate::takes::Unheard::NotReady { model, backup: Some(_) } } = &kept[0].stage else { panic!("not kept for the model: {:?}", kept[0].stage) };
    assert_eq!(model, "Tiny");
    // whole: every sample the microphone gave
    assert_eq!(desk.shared.senses.takes.replay(&kept[0].id).map(|pcm| pcm.len()), Some(*phone.given.lock().unwrap()));
    // nothing said of the microphone: only, when he picked a line, whom his words go to, which stays picked
    assert!(matches!(desk.view().composer.line.as_deref(), None | Some("to shop two \u{b7} tap to deselect")), "{:?}", desk.view().composer.line);
    assert!(waiting(desk).is_empty());
}

#[test]
fn a_backup_that_fails_at_once_leaves_the_microphone_drawn_open_until_he_closes_it_and_keeps_all_he_said() {
    let dir = crate::takes::tests::Folder::new();
    let phone = Arc::new(Phone::default());
    let desk = agents_desk(phone.clone(), &dir.path());
    listening_chosen(&desk);
    desk.shared.senses.ears.set_backup(Some(live_backup_at(9)));
    talk_in_chat_of_a(&desk);
    backup_fails_at_once_while_he_talks(&desk, &phone);
}

#[test]
fn responding_to_a_message_with_a_backup_that_fails_at_once_is_drawn_the_same_as_any_turn() {
    // Respond on a card picks the message and opens the ordinary microphone, as the app does
    let dir = crate::takes::tests::Folder::new();
    let phone = Arc::new(Phone::default());
    let desk = agents_desk(phone.clone(), &dir.path());
    listening_chosen(&desk);
    desk.shared.senses.ears.set_backup(Some(live_backup_at(9)));
    desk.pick(Some("q1".into()));
    assert_eq!(desk.talk(None, None, None), MicTap::Opened);
    backup_fails_at_once_while_he_talks(&desk, &phone);
    assert_eq!(desk.shared.senses.takes.all()[0].aim.re.as_deref(), Some("q1"));
}

#[test]
fn a_turn_dealt_with_while_its_microphone_still_records_is_drawn_open_and_his_tap_stops_it() {
    // whatever became of the listening, a recording microphone is never drawn shut: he can see it, and stop it
    let dir = crate::takes::tests::Folder::new();
    let phone = Arc::new(Phone::default());
    let desk = agents_desk(phone.clone(), &dir.path());
    talk_in_chat_of_a(&desk);
    phone.wait_open();
    let n = desk.shared.state.lock().unwrap().turns;
    within(|| desk.shared.state.lock().unwrap().recording.turn == Some(n));
    // the turn is let go of while the host still records
    desk.shared.state.lock().unwrap().mic = Mic::Shut;
    assert_eq!(desk.view().mic, MicState::Open);
    // his tap stops it, and opens no other
    assert_eq!(desk.talk(None, None, None), MicTap::Closed);
    phone.close();
    assert_eq!(until(&desk, MicState::Shut), MicState::Shut);
    assert_eq!(*phone.starts.lock().unwrap(), 1);
}

#[test]
fn an_earlier_turns_microphone_stopping_late_leaves_the_turn_he_is_on_drawn_open() {
    // the microphone of one turn stopping marked whatever turn was open as taken: one he had just opened was
    // drawn closing while it recorded
    let dir = crate::takes::tests::Folder::new();
    let phone = Arc::new(Phone::default());
    let desk = agents_desk(phone.clone(), &dir.path());
    talk_in_chat_of_a(&desk);
    phone.wait_open();
    let n = desk.shared.state.lock().unwrap().turns;
    assert!(within(|| desk.shared.state.lock().unwrap().recording.turn == Some(n)));
    // the turn before this one: its microphone is stopped only now
    crate::Microphone::record_stop(&super::talk::DeskMic { shared: desk.shared.clone(), n: n - 1 });
    assert_eq!(desk.view().mic, MicState::Open);
    assert_eq!(desk.talk(None, None, None), MicTap::Closed);
    phone.close();
    assert_eq!(until(&desk, MicState::Shut), MicState::Shut);
}

/// A desk on these computers, as `agents_desk` makes one.
fn desk_of(state: State, dir: &str) -> Desk {
    let phone = Arc::new(Phone::default());
    let (takes, _) = crate::takes::Takes::open(dir, crate::engines::DeviceKind::Phone);
    let chooser = crate::choices::Chooser::open(dir, phone.device());
    Desk { shared: Arc::new(Shared::new(state, phone, chooser, Arc::new(Senses { takes, ..Senses::default() }), crate::keys::pretend, None)), data_dir: dir.into() }
}

#[test]
fn no_agents_is_said_only_once_every_computer_has_been_heard_from_and_none_runs_one() {
    let dir = crate::takes::tests::Folder::new();
    let answered = || station("mini", 1, &[], Vec::new());
    let mut untried = station("macbook", 2, &[], Vec::new());
    (untried.online, untried.tried) = (false, false);
    // one computer answered with no agents, the other not heard from yet: its agents may be on their way
    let desk = desk_of(State { computers: vec![answered(), untried], ..State::default() }, &dir.path());
    assert!(!desk.view().no_agents, "said no agents before every computer was heard from");
    // that one failed: the one that answered says it all
    desk.shared.state.lock().unwrap().computers[1].tried = true;
    assert!(desk.view().no_agents, "not said with every computer heard from and no agents");
    // none answering: nothing is known of their agents
    desk.shared.state.lock().unwrap().computers[0].online = false;
    assert!(!desk.view().no_agents, "said no agents with no computer answering");
    // a computer with an agent
    let desk = desk_of(State { computers: vec![station("mini", 1, &[("shop two", "shop")], Vec::new())], ..State::default() }, &dir.path());
    assert!(!desk.view().no_agents, "said no agents with one running");
}

#[test]
fn the_hint_names_one_of_his_agents_only_while_his_words_are_for_nobody_in_particular() {
    let dir = crate::takes::tests::Folder::new();
    let phone = Arc::new(Phone::default());
    let desk = agents_desk(phone.clone(), &dir.path());
    let names = ["shop two", "backoffice login fix", "ff one"];
    // at home: one of his agents, by its name
    let example = looked(&desk, None, None).composer.hint.and_then(|h| h.example);
    assert!(example.as_deref().is_some_and(|e| names.contains(&e)), "the hint's example is not one of his agents: {example:?}");
    // in a team: one of that team's
    let shop = room(&desk.shared.state.lock().unwrap(), "shop");
    assert_eq!(looked(&desk, Some(shop.clone()), None).composer.hint, Some(DeskMicHint { example: Some("shop two".into()) }));
    // in an agent's chat: his words are for that agent
    let agent = desk.shared.state.lock().unwrap().computers[0].agents[0].id.clone();
    assert_eq!(looked(&desk, Some(shop), Some(agent)).composer.hint, None, "a hint in an agent's own chat");
    looked(&desk, None, None);
    // a question he picked, and the turn that answers it once the microphone opens (a card's Respond)
    desk.pick(Some("q1".into()));
    assert_eq!(desk.view().composer.hint, None, "a hint with a question picked");
    assert_eq!(desk.talk(None, None, None), MicTap::Opened);
    assert_eq!(desk.view().composer.hint, None, "a hint while he answers the question he picked");
    over(&desk, &phone);
    // a turn about one message (a picture's agent)
    assert_eq!(desk.talk(Some("d1".into()), None, None), MicTap::Opened);
    assert_eq!(desk.view().composer.hint, None, "a hint while he talks about a picture");
    over(&desk, &phone);
    // the question stays picked through his turns until he lets go of it; then a turn for nobody in particular
    assert_eq!(desk.view().composer.picked.as_deref(), Some("q1"));
    desk.pick(None);
    assert_eq!(desk.talk(None, None, None), MicTap::Opened);
    assert!(desk.view().composer.hint.is_some(), "no hint while his words are for nobody in particular");
    over(&desk, &phone);
}

#[test]
fn the_bubble_over_the_box_names_who_his_words_go_to_when_that_is_settled() {
    let dir = crate::takes::tests::Folder::new();
    let desk = agents_desk(Arc::new(Phone::default()), &dir.path());
    let shop = room(&desk.shared.state.lock().unwrap(), "shop");
    let team = |desk: &Desk| desk.view().rooms.into_iter().find(|r| r.id == shop).unwrap();
    let badge_of = |desk: &Desk, id: &str| desk.view().rooms.into_iter().flat_map(|r| r.members).find(|m| m.id == id).map(|m| m.badge).unwrap();
    // everyone, nothing picked: no bubble
    assert_eq!(looked(&desk, None, None).composer.send_to, None, "the bubble named someone with his words for nobody in particular");
    // a team's view: the team, on its colour, and nothing to undo
    let to = looked(&desk, Some(shop.clone()), None).composer.send_to.expect("the team is not named over the box");
    let shop_team = team(&desk);
    assert_eq!(to, DeskSendTo { badge: None, colour: shop_team.colour, name: shop_team.name.clone(), undo: None });
    // looking at one agent: that agent, with its badge, and nothing to undo
    let to = looked(&desk, None, Some("backoffice login fix".into())).composer.send_to.expect("the agent he is looking at is not named over the box");
    assert_eq!(to, DeskSendTo { badge: Some(badge_of(&desk, "backoffice login fix")), colour: to.colour, name: "backoffice login fix".into(), undo: None });
    // a message he picked: its writer, wherever he is looking, and a tap lets go of it
    looked(&desk, None, None);
    desk.pick(Some("q1".into()));
    let to = desk.view().composer.send_to.expect("the writer of the message he picked is not named over the box");
    assert_eq!(to, DeskSendTo { badge: Some(badge_of(&desk, "shop two")), colour: team(&desk).colour, name: "shop two".into(), undo: Some("tap to deselect".into()) });
    // let go of it: no bubble again
    desk.pick(None);
    assert_eq!(desk.view().composer.send_to, None);
}

#[test]
fn the_keyboard_while_he_talks_puts_all_he_said_in_the_box_and_sending_it_sends_it_once() {
    let dir = crate::takes::tests::Folder::new();
    // his words are made out only once he has moved to the keyboard: the box waits for them
    let phone = Arc::new(Phone { hears: true, slow: Mutex::new(true), ..Phone::default() });
    let desk = agents_desk(phone.clone(), &dir.path());
    let agent = talk_in_chat_of_a(&desk);
    phone.wait_open();
    thread::sleep(Duration::from_millis(200));
    assert_eq!(desk.record_to_keyboard(), MicTap::Closed);
    phone.close();
    assert!(within(|| *phone.stops.lock().unwrap() == 1), "the microphone never closed");
    let composer = desk.view().composer;
    assert!(composer.into_box_waiting, "the box is not told his words are coming");
    assert_eq!(composer.into_box, None);
    assert_eq!(desk.shared.senses.takes.all().len(), 1, "his recording was not kept while his words were made out");
    // made out: in the box, and sent to nobody
    *phone.slow.lock().unwrap() = false;
    phone.made_out.notify_all();
    assert!(within(|| desk.view().composer.into_box.is_some()), "his words never came to the box");
    let words = desk.view().composer.into_box.unwrap();
    assert_eq!(words.text, "ship it");
    assert!(!desk.view().composer.into_box_waiting);
    assert_eq!(until(&desk, MicState::Shut), MicState::Shut);
    thread::sleep(Duration::from_millis(200));
    assert!(waiting(&desk).is_empty(), "words for the box were sent");
    // the recording stays until the app says the words are in the box
    assert_eq!(desk.shared.senses.takes.all().len(), 1, "his recording was let go before his words were in the box");
    desk.in_box(words.turn + 1);
    assert_eq!(desk.shared.senses.takes.all().len(), 1, "another turn's word let go of this recording");
    desk.in_box(words.turn);
    assert!(desk.shared.senses.takes.all().is_empty(), "his recording was kept after his words were in the box");
    assert_eq!(desk.view().composer.into_box, None, "the same words were offered to the box again");
    // he sends what is in the box: it goes once
    assert_eq!(desk.send(words.text.clone(), None, None, Some(agent)), None);
    let sent: Vec<String> = waiting(&desk).into_iter().map(|o| o.text).collect();
    assert_eq!(sent, ["ship it"], "what he sent from the box went other than once");
}

#[test]
fn the_keyboard_with_the_microphone_shut_does_nothing() {
    let dir = crate::takes::tests::Folder::new();
    let desk = agents_desk(Arc::new(Phone::default()), &dir.path());
    assert_eq!(desk.record_to_keyboard(), MicTap::Nothing);
    assert!(!desk.view().composer.into_box_waiting);
}

/// He takes back what he was saying, and the microphone is shut again.
fn over(desk: &Desk, phone: &Phone) {
    phone.wait_open();
    desk.cancel_talk();
    phone.close();
    assert_eq!(until(desk, MicState::Shut), MicState::Shut);
}

#[test]
fn talking_follows_the_line_he_picked_turn_after_turn_until_he_lets_go_of_it() {
    let dir = crate::takes::tests::Folder::new();
    let phone = Arc::new(Phone::default());
    let desk = agents_desk(phone.clone(), &dir.path());
    let aim = |desk: &Desk| {
        let take = desk.shared.state.lock().unwrap().turn_take.clone().expect("a turn").1;
        desk.shared.senses.takes.aim(&take).map(|a| (a.re, a.agent))
    };
    // on everyone's chat he taps shop two's line: his first turn answers it, the next goes to shop two
    desk.pick(Some("q1".into()));
    assert_eq!(desk.talk(None, None, None), MicTap::Opened);
    assert_eq!(aim(&desk), Some((Some("q1".into()), None)));
    over(&desk, &phone);
    assert_eq!(desk.talk(None, None, None), MicTap::Opened);
    assert_eq!(aim(&desk), Some((None, Some("shop two".into()))));
    over(&desk, &phone);
    assert_eq!(desk.view().composer.picked.as_deref(), Some("q1"), "the line was let go of after he talked");
    // let go of it: his words go where the tower works out
    desk.pick(None);
    assert_eq!(desk.talk(None, None, None), MicTap::Opened);
    assert_eq!(aim(&desk), Some((None, None)));
    over(&desk, &phone);
}

#[test]
fn the_microphone_opening_marks_the_newest_message_to_him_and_his_words_go_with_it() {
    // he opens the microphone in the chat of everyone, with nobody picked: ff one's question is the newest to him
    let dir = crate::takes::tests::Folder::new();
    let phone = Arc::new(Phone { hears: true, ..Phone::default() });
    let desk = agents_desk(phone.clone(), &dir.path());
    {
        let mut state = desk.shared.state.lock().unwrap();
        let main = state.computers[0].id();
        state.read.marks.main = Some(main);
    }
    let marked = Some(crate::LastToHim { message: "q2".into(), agent: "ff one".into() });
    assert_eq!(desk.talk(None, None, None), MicTap::Opened);
    phone.wait_open();
    assert_eq!(desk.shared.senses.takes.all()[0].aim.began, marked, "kept with the take, which outlives the app");
    // shop two writes while he talks: he began after ff one's, and still did
    {
        let mut state = desk.shared.state.lock().unwrap();
        let room = state.computers[0].agents[0].room.clone();
        state.changing().computers[0].messages.push(ChatMessage { room, ..msg("n1", 10, "shop two", "shop", false) });
    }
    assert_eq!(desk.talk(None, None, None), MicTap::Closed);
    phone.close();
    assert!(within(|| !waiting(&desk).is_empty()), "what he said never went");
    assert_eq!(waiting(&desk)[0].began_after, marked);
    // his next turn begins after what is newest now
    assert_eq!(desk.talk(None, None, None), MicTap::Opened);
    phone.wait_open();
    assert!(desk.shared.senses.takes.all().iter().any(|t| t.aim.began == Some(crate::LastToHim { message: "n1".into(), agent: "shop two".into() })));
    desk.cancel_talk();
    phone.close();
    assert_eq!(until(&desk, MicState::Shut), MicState::Shut);
}

#[test]
fn sending_voice_shows_inline_immediately_and_unlocks_mic_for_another_agent_before_transcription_finishes() {
    let dir = crate::takes::tests::Folder::new();
    let phone = Arc::new(Phone { hears: true, slow: Mutex::new(true), ..Phone::default() });
    let desk = agents_desk(phone.clone(), &dir.path());
    let a = talk_in_chat_of_a(&desk);
    phone.wait_open();
    let take_a = desk.shared.state.lock().unwrap().turn_take.clone().expect("turn 1 take").1;
    // Simulate live partial words heard before tapping Send.
    {
        let sid = desk.shared.state.lock().unwrap().computers[0].id();
        let host = ComputerHost { shared: desk.shared.clone(), station: sid };
        host.hearing("check the build".into());
    }
    thread::sleep(Duration::from_millis(200));
    assert_eq!(desk.talk(None, None, None), MicTap::Closed);
    // Immediately visible inline in agent A's chat as a sending bubble under the take's id.
    let inline = desk.view().feed.into_iter().find(|m| m.id == take_a).expect("inline sending voice bubble missing");
    assert!(inline.his && inline.sending);
    assert_eq!(inline.text, "check the build");
    assert_eq!(inline.to_agents, vec![a.clone()]);
    // Once the microphone finishes stopping capture, the mic button is shut even while STT is still slow.
    phone.close();
    assert_eq!(until(&desk, MicState::Shut), MicState::Shut);
    assert!(waiting(&desk).is_empty(), "STT should still be blocked");
    // He immediately switches to agent B and starts a second voice turn without waiting for turn 1.
    let b = desk.shared.state.lock().unwrap().computers[0].agents[1].clone();
    desk.look(Some(b.room.clone()), Some(b.id.clone()));
    assert_eq!(desk.talk(None, Some(b.room), Some(b.id.clone())), MicTap::Opened);
    phone.wait_open();
    thread::sleep(Duration::from_millis(200));
    assert_eq!(desk.talk(None, None, None), MicTap::Closed);
    phone.close();
    // Unblock STT: both turns finish into the outbox addressed to their respective agents with no duplicate inline rows.
    *phone.slow.lock().unwrap() = false;
    phone.made_out.notify_all();
    assert!(within(|| waiting(&desk).len() == 2), "both voice turns should reach the outbox");
    let out = waiting(&desk);
    let first = out.iter().find(|o| o.id == take_a).expect("first turn missing from outbox");
    let second = out.iter().find(|o| o.id != take_a).expect("second turn missing from outbox");
    assert_eq!(first.to, vec![a]);
    assert_eq!(second.to, vec![b.id]);
    assert!(within(|| desk.shared.state.lock().unwrap().finalizing.is_empty()));
}
