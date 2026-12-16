//! The voice: what speaks on this device. One of two kinds, whichever he chose:
//!
//! - made on the device itself by a model: no key, no computer, no relay, nothing sent anywhere;
//! - a voice service reached straight from the device with a key of his own, kept on the device (`voices.rs`,
//!   by the rows of `airband_core::providers`).
//!
//! His computer sends words only and has no voice: nothing about speaking is set or done there.
//!
//! A model is fetched and kept by `models.rs` and run by its engine (`engines.rs`). While one is chosen it
//! stays loaded, so a sentence starts at once.
use super::*;
use crate::engines::{ByHost, Held};

use crate::voices::Unsaid;

/// How many times a second sound is handed to the host: a quarter of a second at a time, so a slow moment in
/// the making is not heard.
const HANDS_A_SECOND: usize = 4;

/// The voice of the device's own that he chose, when he chose one. One thing at a time: which one is decided
/// where he chooses (`choices.rs`) and only carried out here.
#[derive(Clone)]
pub(crate) enum Own {
    /// A model on the device, and which of its voices speaks.
    Model { held: Arc<Held>, voice: String },
    /// A voice service reached straight from the device with a key of his own.
    Service(airband_core::providers::Use),
    /// What he chose cannot speak as things are, and why. Nothing else speaks in its place.
    Cannot(crate::senses::Cannot),
    /// The host says it, its own way, with no sound made here: a radio in a terminal, which prints. This is
    /// what such a radio is started with ([`Radio::start`]); it is never put in the place of something else.
    Host,
}

/// What speaks on this device: one for everything that shares what he chose (a desk and its radios).
#[derive(Default)]
pub(crate) struct Mouth {
    using: Mutex<Option<Own>>,
    /// Why what he chose did not speak the last time it was tried. Cleared when it next does.
    failed: Mutex<Option<Unsaid>>,
    /// The voice service he chose, made ready once and kept while it is the one chosen, with its connection.
    service: Mutex<Option<(airband_core::providers::Use, Arc<dyn crate::voices::Synth>)>>,
}

/// Why what is chosen makes no sound: for everything but a service or a model.
fn silent(own: Option<Own>) -> Unsaid {
    match own {
        Some(Own::Cannot(why)) => Unsaid::Cannot(why),
        Some(Own::Host) => Unsaid::Prints,
        _ => Unsaid::Cannot(crate::senses::Cannot::NothingChosen(crate::senses::Sense::Voice)),
    }
}

impl Mouth {
    fn using(&self) -> Option<Own> {
        self.using.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Speak with this from now on; nothing is nothing. A model is loaded in the background and
    /// stays loaded, so a sentence starts at once. The model that was chosen before is let go of, unless it is
    /// this one again (see [`Mouth::held`]).
    pub(crate) fn set(&self, own: Option<Own>) {
        if let Some(Own::Model { held, .. }) = &own {
            let held = held.clone();
            thread::spawn(move || {
                held.with(|_| ()).ok();
            });
        }
        let was = std::mem::replace(&mut *self.using.lock().unwrap_or_else(|e| e.into_inner()), own);
        *self.failed.lock().unwrap_or_else(|e| e.into_inner()) = None;
        // off this thread: the model may be in the middle of a sentence, and this is called from a screen
        thread::spawn(move || drop(was));
    }

    /// The model to speak with, from that folder: the one already in use when it is the same, so that
    /// changing only its voice loads nothing. (The app's own come from [`crate::choices::Chooser::held`].)
    #[cfg(all(test, feature = "phonon"))]
    pub(crate) fn held(&self, m: &crate::models::Model, folder: std::path::PathBuf) -> Arc<Held> {
        match self.using() {
            Some(Own::Model { held, .. }) if held.is(m, &folder) => held,
            _ => Held::of(m, folder, crate::engines::DeviceKind::Phone),
        }
    }

    /// Why what he chose did not speak the last time, if it did not, in words for him.
    pub(crate) fn failed(&self) -> Option<String> {
        self.failure().map(|why| why.said())
    }
    /// The same, as what it is.
    pub(crate) fn failure(&self) -> Option<Unsaid> {
        self.failed.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// The voice service `with`, as it was made ready the last time it spoke: made again only when what he chose
    /// changed.
    fn synth(&self, with: &airband_core::providers::Use) -> Result<Arc<dyn crate::voices::Synth>, Unsaid> {
        let mut kept = self.service.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((was, synth)) = kept.as_ref()
            && was == with
        {
            return Ok(synth.clone());
        }
        let made: Arc<dyn crate::voices::Synth> = crate::voices::synth(with)?.into();
        *kept = Some((with.clone(), made.clone()));
        Ok(made)
    }

    /// Has he chosen a voice? When the one he chose cannot speak, nothing is said in its place.
    pub(crate) fn ready(&self) -> bool {
        self.using().is_some()
    }
}

/// Does the service speak with this key and these settings? One short real call. Blocks.
pub(crate) fn check(with: &airband_core::providers::Use) -> Result<(), Unsaid> {
    let synth = crate::voices::synth(with)?;
    let mut bytes = 0usize;
    synth.speak("Ready.", &mut |pcm| bytes += pcm.len(), &mut |_, _| {}, &|| false)?;
    if bytes == 0 { Err(Unsaid::Service { why: synth.service().no_answer() }) } else { Ok(()) }
}

/// A clip of sound: 16-bit little-endian mono PCM at `rate` samples a second.
#[derive(Debug, Clone, uniffi::Record)]
pub struct VoiceSample {
    pub rate: u32,
    pub pcm: Vec<u8>,
}

impl Mouth {
    /// A sentence in the device's own voice as it is now set, for a "hear it" button. Blocks while it is made.
    pub(crate) fn sample(&self, host: ByHost) -> Result<VoiceSample, RadioError> {
        const SAMPLE: &str = "Shop two is waiting. The build passed, and it wants to know whether to push.";
        let told = |why: Unsaid| crate::choices::told(why.said());
        let rate = self.rate().map_err(told)?;
        let mut pcm = Vec::new();
        self.speak(host, SAMPLE, &mut |part| pcm.extend_from_slice(part), &mut |_, _| {}, &|| false).map_err(told)?;
        if pcm.is_empty() {
            return Err(told(Unsaid::NoSound));
        }
        Ok(VoiceSample { rate, pcm })
    }

    /// Make `text` into sound with the voice of the device's own that he chose. Err says why it could not.
    fn speak(&self, host: ByHost, text: &str, sink: &mut dyn FnMut(&[u8]), mark: &mut dyn FnMut(u32, u32), stop: &dyn Fn() -> bool) -> Result<(), Unsaid> {
        match self.using() {
            // a service's answer is read until he says stop, and let go of then
            Some(Own::Service(with)) => self.synth(&with)?.speak(text, sink, mark, stop),
            Some(Own::Model { held, voice }) => held.run(|m| m.speak(host, &voice, text, sink, stop)).map_err(|fault| Unsaid::Model { why: fault.told(&held.m.name, held.on) }),
            other => Err(silent(other)),
        }
    }

    /// The rate what he chose speaks at: its service's, or what its model's row says. Err says why there is
    /// none.
    fn rate(&self) -> Result<u32, Unsaid> {
        match self.using() {
            Some(Own::Service(with)) => self.synth(&with).map(|s| s.rate()),
            // the same rule as a service's: a rate a voice can be played at, or why not
            Some(Own::Model { held, .. }) => crate::voices::rate_written(&held.m.told(crate::models::field::RATE), Unsaid::NoRate { model: Some(held.m.name.clone()) }),
            other => Err(silent(other)),
        }
    }

    /// Say `text` in the device's own voice, until it is over or `stop` says to leave off. Err, with why in words
    /// for him, if it did not all come out: nothing was made, or the voice broke off partway. The voice stays
    /// the one he chose, and that is kept for him to see. Sound is handed to the host about a quarter of a
    /// second at a time, so a slow moment in the making is not heard; a service that says when each word is
    /// spoken has that passed on, for showing the words as they are said.
    /// `begun` is called once, as the first of its sound is handed over to be heard: not while the voice is
    /// still being made, which can take a while.
    pub(crate) fn say(&self, host: &dyn RadioHost, text: &str, stop: &dyn Fn() -> bool, begun: &dyn Fn()) -> Result<(), Unsaid> {
        use std::cell::RefCell;
        if matches!(self.using(), Some(Own::Host)) {
            begun();
            host.speak(text.to_string());
            return Ok(());
        }
        // what is waiting to be handed over, whether anything has been, and word timings not yet passed on
        let state = RefCell::new((Vec::<u8>::new(), false, Vec::<(u32, u32)>::new(), false));
        let fail = |why: Unsaid| {
            *self.failed.lock().unwrap_or_else(|e| e.into_inner()) = Some(why.clone());
            Err(why)
        };
        let rate = match self.rate() {
            Ok(rate) => rate,
            Err(why) => return fail(why),
        };
        let hand = rate as usize / HANDS_A_SECOND * 2;
        let mut playback = None;
        let made = self.speak(
            &|engine, folder, job, input| host.run_model(engine.into(), folder.into(), job, input),
            text,
            &mut |pcm| {
                let mut s = state.borrow_mut();
                s.0.extend_from_slice(pcm);
                if s.0.len() >= hand {
                    if !s.2.is_empty() {
                        let marks = std::mem::take(&mut s.2);
                        // the words themselves go with the first timings, and only then
                        host.words(if s.3 { String::new() } else { text.to_string() }, marks.iter().map(|m| m.0).collect(), marks.iter().map(|m| m.1).collect());
                        s.3 = true;
                    }
                    if !s.1 {
                        begun();
                    }
                    if playback.is_none() {
                        playback = host.play(rate, std::mem::take(&mut s.0), false);
                    } else {
                        s.0.clear();
                    }
                    s.1 = true;
                }
            },
            &mut |at, ms| state.borrow_mut().2.push((at, ms)),
            stop,
        );
        if stop() {
            return Ok(());
        }
        let (held, mut started, _, _) = state.into_inner();
        if made.is_ok() && !held.is_empty() && !started {
            begun();
            started = true;
        }
        if started {
            // the rest, and wait until it has all been heard
            let ended = host.play(rate, held, true);
            if let Some(why) = playback.or(ended) {
                return fail(Unsaid::Playback(why));
            }
            // a voice that broke off partway was not heard whole: it is not counted as heard
            if let Err(why) = made {
                return fail(Unsaid::Partway(Box::new(why)));
            }
            *self.failed.lock().unwrap_or_else(|e| e.into_inner()) = None;
            return Ok(());
        }
        fail(match made {
            // a service's reason names it, and a model's names the model: said as it is
            Err(why) => why,
            Ok(_) => Unsaid::NoSound,
        })
    }
}

#[cfg(all(test, feature = "phonon"))]
mod tests {
    use super::*;
    use crate::engines::HostDevice;
    use crate::models::{folder, models};

    /// Fetch each local voice model and speak a sentence in each voice. Run by hand with
    /// `AIRBAND_VOICE_DIR=<folder> cargo test --release -p airband-radio fetched -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn fetched_it_speaks() {
        let dir = std::env::var("AIRBAND_VOICE_DIR").expect("AIRBAND_VOICE_DIR");
        let device = HostDevice::default();
        let voices: Vec<_> = models(&device).filter(|m| m.job == airband_core::providers::Job::Voice).collect();
        assert!(!voices.is_empty());
        for m in voices {
            speak_each_voice(&dir, &m);
        }
    }

    fn speak_each_voice(dir: &str, m: &crate::models::Model) {
        let (_one, fetching) = crate::models::one_fetching_test();
        fetching.fetch(dir.to_owned(), m, None).unwrap();
        assert_eq!(fetching.progress().fraction(), 1.0);
        let mouth = Mouth::default();
        // every voice it offers speaks, and changing voice does not load the model again
        let mut samples = std::collections::HashSet::new();
        let mut loaded: Option<Arc<Held>> = None;
        for airband_core::catalog::ModelVoice { name, .. } in m.voices.clone() {
            let held = mouth.held(m, folder(dir, m));
            assert!(loaded.as_ref().is_none_or(|was| Arc::ptr_eq(was, &held)));
            loaded = Some(held.clone());
            mouth.set(Some(Own::Model { held, voice: name.clone() }));
            assert!(mouth.ready());
            let began = std::time::Instant::now();
            let sample = mouth.sample(&|_, _, _, _| None).unwrap();
            let seconds = sample.pcm.len() as f32 / 2.0 / sample.rate as f32;
            println!("{} {name}: {seconds:.1} s of sound in {:.2} s", m.kind, began.elapsed().as_secs_f32());
            assert!(seconds > 2.0);
            assert!(sample.pcm.iter().any(|&b| b != 0));
            assert!(samples.insert(sample.pcm), "{name} sounds identical to another voice");
        }
        assert!(!samples.is_empty());
    }
}

#[cfg(test)]
mod breaking_off {
    use super::*;
    use std::io::{Read, Write};
    use std::sync::Mutex;

    /// A host that keeps what it was told and how much sound it was handed.
    #[derive(Default)]
    struct Heard {
        told: Mutex<Vec<String>>,
        played: Mutex<usize>,
        reject: bool,
    }
    impl Microphone for Heard {}
    impl Speaker for Heard {
        fn play(&self, _: u32, pcm: Vec<u8>, last: bool) -> Option<String> {
            *self.played.lock().unwrap() += pcm.len();
            (last && self.reject).then(|| "Output interrupted.".into())
        }
    }
    impl Screen for Heard {
        fn told(&self, text: String) {
            self.told.lock().unwrap().push(text);
        }
        fn unplaced(&self, _: crate::Outgoing, _: Option<String>, _: Vec<String>) {}
        fn status(&self, _: crate::RadioStatus) {}
        fn outbox(&self, _: Vec<crate::Outgoing>, _: Option<crate::Note>) {}
        fn hearing(&self, _: String) {}
    }
    impl Engine for Heard {}
    impl Typed for Heard {}

    #[test]
    fn a_voice_that_breaks_off_partway_is_not_counted_as_heard() {
        check_delivery(false);
    }

    #[test]
    fn failed_final_playback_does_not_mark_a_complete_stream_heard() {
        check_delivery(true);
    }

    fn check_delivery(reject: bool) {
        // Either synthesis stops short, or it completes and the player fails.
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let at = format!("http://{}/v1", listener.local_addr().unwrap());
        let server = std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let mut asked = [0u8; 4096];
            let _ = s.read(&mut asked).unwrap();
            s.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: audio/pcm\r\nContent-Length: 48000\r\n\r\n").unwrap();
            s.write_all(&[0u8; 24000]).unwrap();
            if reject { s.write_all(&[0u8; 24000]).unwrap(); }
            // hung up cleanly, and kept until it lets go: a socket closed with what was sent to it unread is
            // reset, and on Windows a reset throws away what the other end had not read yet
            s.shutdown(std::net::Shutdown::Write).unwrap();
            let _ = s.read_to_end(&mut Vec::new());
        });
        let mut with = airband_core::providers::Use::of("local", "voice-server");
        with.set.insert(crate::models::field::URL.name().into(), serde_json::json!(at));
        with.set.insert(crate::models::field::RATE.name().into(), serde_json::json!("24000"));
        let mouth = Mouth::default();
        mouth.set(Some(Own::Service(with)));
        let host = Heard { reject, ..Heard::default() };
        let said = crate::voice::say_until(&host, &mouth, "Shop two is waiting.", &|| false, &|| {});
        server.join().unwrap();
        // what came out was played, but it was not heard whole: it counts as not heard, and he is told
        assert!(*host.played.lock().unwrap() > 0);
        assert!(matches!(said, crate::voice::Said::Nothing(_)));
        if reject {
            assert_eq!(mouth.failure(), Some(Unsaid::Playback("Output interrupted.".into())));
        } else {
            assert!(matches!(mouth.failure(), Some(Unsaid::Partway(_))), "{:?}", mouth.failure());
        }
        assert_eq!(host.told.lock().unwrap().len(), 1);
    }
}
