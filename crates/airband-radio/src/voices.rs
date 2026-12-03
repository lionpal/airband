//! The voice services: a sentence in, 16-bit mono PCM out, a piece at a time. The phone uses these itself,
//! with the key of his that is kept on it (`mouth.rs`). His computer makes no speech.
//!
//! Each way of reaching a voice service is an interface: a file under `voices/` with an `impl Synth` and a
//! [`Voicing`] that names it, and a line of [`VOICES`]. A provider's row names the interface it speaks
//! (`by.interface`) and tells it what it needs (`by.with`). A service that speaks the common speech interface
//! is a row and no code; one with a route of its own is one file here and its row.
use airband_core::providers::{By, Interface, Job, Offer, Provider, Use};

mod generate_content;
mod ssml;
mod timed_stream;
mod speech;
use airband_core::providers::Answering;
use crate::senses::{Cannot, Sense};

/// A voice service.
pub(crate) trait Synth: Send + Sync {
    /// Samples a second of the PCM it produces.
    fn rate(&self) -> u32;
    /// Speak `text`, handing each piece of 16-bit little-endian mono PCM to `sink` as it arrives. A service that
    /// says when each word is spoken tells `mark` so, before the sound of that word: where the word starts in
    /// `text` (in characters) and how many milliseconds into the clip. Once `stop` says so, nothing more of the
    /// service's answer is read: what was asked for is let go, and it returns.
    fn speak(&self, text: &str, sink: &mut dyn FnMut(&[u8]), mark: &mut dyn FnMut(u32, u32), stop: &dyn Fn() -> bool) -> Result<(), String>;
    /// The service, for telling him what went wrong.
    fn service(&self) -> &Answering;
}

/// A voice made ready to speak, or why it cannot be, in words for him.
type Made = Result<Box<dyn Synth>, String>;

/// One way of reaching a voice service.
struct Voicing {
    is: Interface,
    /// The voice a setting names, with what the row tells this interface and what the service is called.
    make: fn(&Use, &By, &Provider) -> Made,
}

/// Where a voice service with a route of its own is reached and how, all of it from its row: the address
/// (with his settings filled in where it names them), the header its key goes in, whatever else it must be
/// sent, the rate of the sound it gives back, and its name for when it has to be named to him.
pub(crate) struct Reach {
    url: String,
    /// The header its key goes in and the value there. Nothing for a service sent no key.
    auth: Option<(String, String)>,
    headers: Vec<(String, String)>,
    pub rate: u32,
    service: Answering,
    /// The one connection it is reached by, kept for as long as this voice is: never one for each sentence.
    client: crate::net::Client,
}

/// How long a voice service is given to answer each sentence.
const SENTENCE_WAIT: std::time::Duration = std::time::Duration::from_secs(30);

/// How much of a service's sound is handed on at a time, in bytes: a tenth of a second at 24 kHz.
const HANDED: usize = 4800;

/// The rates a voice's sound can be played at.
const RATES: std::ops::RangeInclusive<u32> = 8000..=48000;

/// Said when a voice service's row does not say the rate of its sound.
const UNSAID_RATE: &str = "That voice service's row does not say the rate of its sound.";

/// The rate a voice's sound is played at, from what the row or his setting says (`given`): Err in words for
/// him when nothing says it, or it is not a rate a voice can be played at. The one rule, for every voice.
pub(crate) fn rate_of(given: Option<u64>) -> Result<u32, String> {
    match given {
        None => Err(UNSAID_RATE.into()),
        Some(r) => u32::try_from(r).ok().filter(|r| RATES.contains(r)).ok_or_else(|| format!("{r} is not a rate a voice can be played at. It is a number like 24000.")),
    }
}
/// The rate a setting or a model's row writes as text: `unsaid` when it writes none, and a rate written as
/// anything but a number is told as written.
pub(crate) fn rate_written(given: &str, unsaid: impl FnOnce() -> String) -> Result<u32, String> {
    match given.trim() {
        "" => Err(unsaid()),
        r => r.parse::<u64>().map_err(|_| format!("\"{r}\" is not a rate a voice can be played at. It is a number like 24000.")).and_then(|r| rate_of(Some(r))),
    }
}
/// The rate a row gives: a rate written as anything but a number (`"24000"`) is told as written, not as one
/// that is missing.
fn rate_in(given: Option<&serde_json::Value>) -> Result<u32, String> {
    match given {
        Some(v) if v.as_u64().is_none() => Err(format!("{v} is not a rate a voice can be played at. It is a number like 24000.")),
        given => rate_of(given.and_then(serde_json::Value::as_u64)),
    }
}

/// What he is told when a voice service stopped with an error: what it said, when it said it in words
/// (`message`, or the error itself as a line), and that it stopped with one when it did not.
fn service_said(service: &Answering, error: &serde_json::Value) -> String {
    let said = error.get("message").and_then(serde_json::Value::as_str).or_else(|| error.as_str());
    match said {
        Some(said) => format!("{}: {said}", service.name),
        None => format!("{}: it stopped with an error.", service.name),
    }
}

/// What he is told when a voice service's answer holds something this build cannot read.
fn unreadable(service: &Answering) -> String {
    format!("{} sent something this version of airband cannot read.", service.name)
}

use crate::services::key_header;

/// Hand a service's sound on as it arrives, a tenth of a second at a time, until it ends or `stop` says so.
fn pump(mut sound: impl std::io::Read, sink: &mut dyn FnMut(&[u8]), stop: &dyn Fn() -> bool) -> Result<(), String> {
    let mut buf = [0u8; HANDED];
    loop {
        if stop() {
            return Ok(());
        }
        match sound.read(&mut buf).map_err(|e| e.to_string())? {
            0 => return Ok(()),
            n => sink(&buf[..n]),
        }
    }
}

impl Reach {
    /// A service reached as its row says, given `timeout` to answer each sentence.
    fn of(voice: &Use, by: &By, provider: &Provider, timeout: std::time::Duration) -> Result<Reach, String> {
        let url = airband_core::providers::fill(by.text(crate::models::field::URL), &|field| voice.get(Job::Voice, field))?;
        let rate = rate_in(by.said(crate::models::field::RATE))?;
        Reach::at(url, voice, by, provider, rate, timeout)
    }
    /// The same at `url`, at `rate`: the key in the header its row names and whatever else the row says to
    /// send, from the row alone.
    fn at(url: String, voice: &Use, by: &By, provider: &Provider, rate: u32, timeout: std::time::Duration) -> Result<Reach, String> {
        let auth = key_header(by, &voice.key)?;
        let headers = by.said(crate::models::field::HEADERS).and_then(serde_json::Value::as_object).map(|h| h.iter().filter_map(|(k, v)| v.as_str().map(|v| (k.clone(), v.to_string()))).collect()).unwrap_or_default();
        Ok(Reach { url, auth, headers, rate, service: Answering::of(provider), client: crate::net::Client::new(timeout) })
    }

    /// A request to it, with the key and what else the row says to send.
    fn post(&self) -> crate::net::Ask {
        crate::net::Ask::post(&self.url).headers(self.auth.iter().chain(self.headers.iter()).map(|(k, v)| (k, v)))
    }

    /// The request, sent: its answer when it gives the sound, else what went wrong, in words for him.
    fn sent(&self, ask: crate::net::Ask) -> Result<crate::net::Response, String> {
        airband_io::http::sent(&self.service, self.client.send(ask))
    }
}

/// Every voice interface this build speaks.
const VOICES: &[Voicing] = &[speech::VOICING, generate_content::VOICING, ssml::VOICING, timed_stream::VOICING];

/// Does this build have the code to speak through what this offer names?
pub fn speaks(offer: &Offer) -> bool {
    offer.job == Job::Voice && VOICES.iter().any(|v| v.is.fits(offer))
}

/// The voice a setting names, through whichever interface its row says. Err says why not, in words for him.
pub(crate) fn synth(voice: &Use) -> Made {
    if voice.is_none() {
        return Err(crate::voice::nothing_chosen());
    }
    let (provider, offer) = voice.offer(Job::Voice).ok_or_else(|| Cannot::UnknownService(Sense::Voice).told())?;
    let voicing = VOICES.iter().find(|v| v.is.fits(&offer)).ok_or_else(|| Cannot::ServiceNotUsed(Sense::Voice).told())?;
    (voicing.make)(voice, &offer.by, &provider)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_voice_in_the_catalogue_is_one_this_build_speaks() {
        let mut named: Vec<&str> = VOICES.iter().map(|v| v.is.name).collect();
        named.dedup();
        assert_eq!(named.len(), VOICES.len(), "an interface is in the table twice");
        for p in &airband_core::catalog::built().providers {
            for o in p.offers.iter().filter(|o| o.job == Job::Voice) {
                assert!(speaks(o), "{}: nothing here speaks \"{}\", or its row does not tell it what it needs", p.id, o.by.interface);
                // and it can be made ready with nothing but the row's usual settings
                assert!(synth(&Use::of(&p.id, &o.id)).is_ok(), "{}", p.id);
            }
        }
    }

    /// Against a real service. VOICE_WITH is a provider's id in the catalogue, VOICE_KEY its key, and VOICE_SET
    /// any of its settings as `field=value,field=value`:
    ///   VOICE_WITH=… VOICE_KEY=… VOICE_SET=region=… cargo test -p airband-radio -- --ignored --nocapture speaks_with
    #[test]
    #[ignore]
    fn speaks_with_a_real_service() {
        let provider = airband_core::providers::provider(&std::env::var("VOICE_WITH").unwrap()).expect("a provider in the catalogue");
        let offer = provider.offers.iter().find(|o| o.job == Job::Voice).expect("an offer of its that speaks");
        let mut with = Use::of(&provider.id, &offer.id);
        with.key = std::env::var("VOICE_KEY").unwrap();
        for (field, value) in std::env::var("VOICE_SET").unwrap_or_default().split(',').filter_map(|s| s.split_once('=')) {
            with.set.insert(field.into(), serde_json::json!(value));
        }
        let synth = synth(&with).unwrap();
        let (mut bytes, mut marks) = (0usize, 0usize);
        synth.speak("Shop two is waiting.", &mut |pcm| bytes += pcm.len(), &mut |_, _| marks += 1, &|| false).unwrap();
        println!("{}: {:.1} s of sound at {} Hz, {marks} word timings", provider.name, bytes as f32 / 2.0 / synth.rate() as f32, synth.rate());
        assert!(bytes > synth.rate() as usize);
        // and a key it does not know is said by the service's own name, from its row
        with.key = "airband-not-a-key".into();
        let why = super::synth(&with).unwrap().speak("Shop two.", &mut |_| {}, &mut |_, _| {}, &|| false).unwrap_err();
        println!("  with a broken key: {why}");
        assert!(why.starts_with(&provider.name));
    }

    #[test]
    fn a_rate_written_as_text_is_read_by_the_one_rule() {
        let unsaid = || "unsaid".to_string();
        assert_eq!(rate_written(" 24000 ", unsaid), Ok(24000));
        assert_eq!(rate_written("", unsaid), Err("unsaid".into()));
        assert_eq!(rate_written("fast", unsaid), Err("\"fast\" is not a rate a voice can be played at. It is a number like 24000.".into()));
        assert_eq!(rate_written("5", unsaid), rate_of(Some(5)));
    }

    #[test]
    fn a_service_reached_at_the_common_speech_endpoint_is_sent_what_its_row_says() {
        // the common speech endpoint was reached with no headers, whatever its row said to send
        let by = By { interface: "speech".into(), with: serde_json::json!({ crate::models::field::HEADERS.name(): { "x-tenant": "t1" } }).as_object().unwrap().clone() };
        let provider = Provider { id: "p".into(), name: "P".into(), key: false, key_name: String::new(), keys_at: String::new(), check: None, offers: Vec::new(), offered: true };
        let reach = Reach::at("http://127.0.0.1:9/audio/speech".into(), &Use::of("p", "o"), &by, &provider, 24000, std::time::Duration::from_secs(1)).unwrap();
        assert_eq!(reach.headers, [("x-tenant".to_string(), "t1".to_string())]);
    }

    #[test]
    fn what_a_voice_service_is_sent_besides_the_words_is_its_rows() {
        // an SSML service's own client name was written in the code
        for p in &airband_core::catalog::built().providers {
            for o in p.offers.iter().filter(|o| o.job == Job::Voice && o.by.interface == "ssml") {
                let mut with = Use::of(&p.id, &o.id);
                with.set.insert("region".into(), serde_json::json!("eastus"));
                let reach = Reach::of(&with, &o.by, p, std::time::Duration::from_secs(1)).unwrap();
                assert!(reach.headers.iter().any(|(k, _)| k.eq_ignore_ascii_case("user-agent")), "{}", p.id);
            }
        }
    }

    #[test]
    fn a_services_error_is_told_in_its_words_and_a_stop_ends_its_answer() {
        let service = Answering { name: "Voices".into(), check: None };
        assert_eq!(service_said(&service, &serde_json::json!({ "message": "quota used up" })), "Voices: quota used up");
        assert_eq!(service_said(&service, &serde_json::json!("voice not found")), "Voices: voice not found");
        assert_eq!(service_said(&service, &serde_json::json!({ "code": 7 })), "Voices: it stopped with an error.");
        // a stream he stopped is let go of, not read to its end
        let (mut got, reads) = (0usize, std::cell::Cell::new(0));
        let stop = || reads.get() >= 2;
        pump(std::io::Read::take(std::io::repeat(1), 48_000), &mut |pcm| {
            got += pcm.len();
            reads.set(reads.get() + 1);
        }, &stop)
        .unwrap();
        assert_eq!(got, 2 * HANDED);
    }

    #[test]
    fn a_voice_this_build_cannot_speak_is_not_offered_and_says_why() {
        let offer: Offer = serde_json::from_value(serde_json::json!({ "id": "new", "job": "voice", "by": { "interface": "something-new" }, "label": "New" })).unwrap();
        assert!(!speaks(&offer));
        // an interface it has, asked for something it cannot do yet, or not told what it needs
        let needs: Offer = serde_json::from_value(serde_json::json!({ "id": "new", "job": "voice", "by": { "interface": "speech" }, "label": "New", "needs": ["word-timings"] })).unwrap();
        let untold: Offer = serde_json::from_value(serde_json::json!({ "id": "new", "job": "voice", "by": { "interface": "generate-content" }, "label": "New" })).unwrap();
        assert!(!speaks(&needs) && !speaks(&untold));
        // a rate that is not one is said, not replaced with a guess
        let odd = Use { kind: "local".into(), offer: "voice-server".into(), key: String::new(), set: [("rate".to_string(), serde_json::json!("fast"))].into_iter().collect() };
        assert!(synth(&odd).is_err_and(|why| why.contains("rate")));
        // a rate the row writes as text is told as written, not as missing
        assert_eq!(rate_in(Some(&serde_json::json!("24000"))), Err("\"24000\" is not a rate a voice can be played at. It is a number like 24000.".into()));
        assert_eq!(rate_in(Some(&serde_json::json!(24000))), Ok(24000));
        assert!(rate_in(None).is_err_and(|why| why.contains("does not say")));
    }
}
