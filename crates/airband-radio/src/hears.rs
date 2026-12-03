//! Listening by upload: a finished recording in, the words out. The services here take a whole clip, where a
//! live one (`ears_stream.rs`) is fed while he talks. The phone calls this, with the key of his that is kept on it.
//!
//! Each way of sending a recording is an interface: a function here and a line of [`UPLOADS`]. A service that
//! speaks the common transcription interface (`POST {url}/audio/transcriptions`) is a row of the catalogue and
//! no code. There is one such interface today.
use airband_core::providers::{By, Interface, Job, Offer, Provider, Use};
use serde_json::Value;
use std::time::Duration;

/// The 44 bytes a WAV file of 16-bit mono PCM at `rate` starts with. `data` is how many bytes of sound
/// follow; a recording still being made does not know, and says nought for both lengths.
pub(crate) fn wav_header(rate: u32, data: Option<u32>) -> Vec<u8> {
    let mut out = Vec::with_capacity(44);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&data.map_or(0, |d| 36 + d).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&rate.to_le_bytes());
    out.extend_from_slice(&(rate * 2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data.unwrap_or(0).to_le_bytes());
    out
}

/// A recording as a WAV file: 16-bit mono PCM at `rate`.
pub fn wav(rate: u32, pcm: &[i16]) -> Vec<u8> {
    let mut out = wav_header(rate, Some((pcm.len() * 2) as u32));
    out.reserve(pcm.len() * 2);
    pcm.iter().for_each(|s| out.extend_from_slice(&s.to_le_bytes()));
    out
}

/// One way of hearing a finished recording: what is used, its row, the recording and the names to expect.
type Hear = fn(&Use, &Provider, &By, &[u8], &[String]) -> Result<String, String>;

/// One way of sending a finished recording to a service.
struct Upload {
    is: Interface,
    /// What was said in a WAV recording, with the names he is likely to say. Err says why not, in words for him.
    hear: Hear,
    /// The largest file the interface takes in one request, in bytes. A longer recording is sent in pieces.
    largest: usize,
}

/// Every upload interface this build speaks. The common transcription interface takes a file of at most 25 MB.
const UPLOADS: &[Upload] = &[Upload { is: Interface { name: "transcribe", can: &[], told: &[] }, hear: transcriptions, largest: 25_000_000 }];

/// How long a service is given to hear a recording sent to it and answer.
const UPLOAD_WAIT: Duration = Duration::from_secs(60);

/// How far back from the end of a piece its cut may move, to fall where he was quietest: ten seconds.
const CUT_WITHIN_SECS: usize = 10;
/// The stretch of sound the quietest moment is looked for in: the endpointer's frame.
const CUT_FRAME: usize = crate::ears::FRAME;

fn upload(offer: &Offer) -> Option<&'static Upload> {
    UPLOADS.iter().find(|u| offer.job == Job::Ears && u.is.fits(offer))
}

/// Does this build have the code to listen with what this offer names, live or by upload?
pub fn listens(offer: &Offer) -> bool {
    crate::ears::live(offer).is_some() || upload(offer).is_some()
}

/// Does this setting listen by upload? False for a live dialect, and for anything that does not listen.
pub(crate) fn by_upload(with: &Use) -> bool {
    with.offer(Job::Ears).is_some_and(|(_, o)| upload(&o).is_some())
}

/// What was said in a recording (16-bit mono samples at `rate`), by the service `with` names. `phrases` are
/// names he is likely to say. Empty when nothing was said. Blocks. Err says why not, in words for him. However
/// long he talked, all of it is sent: a recording longer than the service takes at once goes in pieces.
pub fn transcribe(with: &Use, rate: u32, pcm: &[i16], phrases: &[String]) -> Result<String, String> {
    let (provider, offer) = with.offer(Job::Ears).ok_or_else(crate::ears::unknown_service)?;
    let by = upload(&offer).ok_or_else(crate::ears::cannot_listen)?;
    in_pieces(rate, pcm, by.largest, |wav| (by.hear)(with, &provider, &offer.by, wav, phrases))
}

/// What was said in `pcm`, heard by `hear` a WAV file at a time, each file at most `largest` bytes: the words
/// of every piece, in order. One piece not heard is the whole not heard: words with a gap in them are not all
/// he said.
fn in_pieces(rate: u32, pcm: &[i16], largest: usize, mut hear: impl FnMut(&[u8]) -> Result<String, String>) -> Result<String, String> {
    let most = largest.saturating_sub(wav_header(rate, None).len()) / 2;
    let mut said = Vec::new();
    for piece in pieces(pcm, rate, most) {
        let words = hear(&wav(rate, piece))?;
        if !words.is_empty() {
            said.push(words);
        }
    }
    Ok(said.join(" "))
}

/// `pcm` in pieces of at most `most` samples, in order, together the whole of it. Each piece but the last ends
/// at the quietest moment of its last few seconds ([`CUT_WITHIN_SECS`]), so a word is cut in two only when he
/// never paused.
fn pieces(pcm: &[i16], rate: u32, most: usize) -> Vec<&[i16]> {
    let most = most.max(CUT_FRAME);
    let within = (rate as usize * CUT_WITHIN_SECS).min(most / 2);
    let mut out = Vec::new();
    let mut left = pcm;
    while left.len() > most {
        let window = &left[most - within..most];
        let loudness = |frame: &[i16]| frame.iter().map(|s| u64::from(s.unsigned_abs())).sum::<u64>();
        // the quietest frame's end, counted from the window's start; the latest of equals, so a piece is as
        // long as it can be
        let quiet = window.as_chunks::<CUT_FRAME>().0.iter().enumerate().min_by_key(|(i, f)| (loudness(&f[..]), std::cmp::Reverse(*i))).map_or(within, |(i, _)| (i + 1) * CUT_FRAME);
        let (piece, rest) = left.split_at(most - within + quiet);
        out.push(piece);
        left = rest;
    }
    out.push(left);
    out
}

/// The common transcription interface: one multipart form with the file and the model.
fn transcriptions(with: &Use, provider: &Provider, by: &By, wav: &[u8], phrases: &[String]) -> Result<String, String> {
    let set = |field: &str| with.get(Job::Ears, field);
    let edge = format!("airband{}", airband_core::encode::random_hex(12));
    let mut body = Vec::with_capacity(wav.len() + 600);
    let mut field = |name: &str, value: &str| body.extend_from_slice(format!("--{edge}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n").as_bytes());
    field("model", &set(crate::models::field::MODEL.name()));
    field("response_format", "json");
    if !phrases.is_empty() {
        // the interface's own place for words to expect
        field("prompt", &phrases.join(", "));
    }
    body.extend_from_slice(format!("--{edge}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"said.wav\"\r\nContent-Type: audio/wav\r\n\r\n").as_bytes());
    body.extend_from_slice(wav);
    body.extend_from_slice(format!("\r\n--{edge}--\r\n").as_bytes());
    let mut req = crate::net::Ask::post(format!("{}/audio/transcriptions", set(crate::models::field::URL.name()).trim_end_matches('/')));
    // how this service takes a key is its row's to say; one sent no key needs nothing said
    req = crate::services::keyed(req, by, &with.key)?;
    // what went wrong is worded once, for every service, by the service's own row and name
    let service = airband_core::providers::Answering::of(provider);
    let v: Value = airband_io::http::sent(&service, crate::net::Client::new(UPLOAD_WAIT).send(req.bytes(&format!("multipart/form-data; boundary={edge}"), body)))?.body_mut().read_json().map_err(|_| service.no_answer())?;
    // an answer with no text in it is no answer, not silence
    v["text"].as_str().map(|t| t.trim().to_string()).ok_or_else(|| service.no_answer())
}

/// Does the service take this key and these settings? One real call, with half a second of silence.
pub fn check(with: &Use) -> Result<(), String> {
    transcribe(with, crate::ears::RATE, &[0i16; crate::ears::RATE as usize / 2], &[]).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A row the phone reads (a model's, or a voice or listening service's `by`) says only what the phone
    /// reads, by the names it knows (`models::field`): one written wrong is caught here.
    #[test]
    fn a_row_says_only_what_the_phone_reads() {
        use airband_core::catalog::{ByKey, Key, ModelKey, unknown};
        let known = [crate::models::field::Field::NAMES, ByKey::NAMES, ModelKey::NAMES];
        let c = airband_core::catalog::built();
        for m in &c.models {
            let unknown = unknown(m.with.keys(), &known);
            assert!(unknown.is_empty(), "{}: its row says what nothing reads: {unknown:?}", m.kind);
        }
        for p in &c.providers {
            for o in p.offers.iter().filter(|o| matches!(o.job, Job::Voice | Job::Ears)) {
                let unknown = unknown(o.by.with.keys(), &known);
                assert!(unknown.is_empty(), "{} {}: its row says what nothing reads: {unknown:?}", p.id, o.id);
            }
        }
    }

    #[test]
    fn every_listener_in_the_catalogue_is_one_this_build_has() {
        for p in &airband_core::catalog::built().providers {
            for o in p.offers.iter().filter(|o| o.job == Job::Ears) {
                assert!(listens(o), "{}: nothing here listens by \"{}\"", p.id, o.by.interface);
                // one way or the other, never both
                assert!(by_upload(&Use::of(&p.id, &o.id)) != crate::ears::live(o).is_some(), "{}", p.id);
                // one that takes a key by upload says how the key is presented
                assert!(!p.key || upload(o).is_none() || o.by.auth().is_some(), "{}: its row does not say how its key is presented", p.id);
            }
        }
        let odd: Offer = serde_json::from_value(serde_json::json!({ "id": "new", "job": "ears", "by": { "interface": "martian" }, "label": "New" })).unwrap();
        assert!(!listens(&odd));
    }

    /// However long he talked, the service is sent all of it: a recording longer than it takes at once goes in
    /// pieces, each one it takes, cut where he paused, and the words come back in order.
    #[test]
    fn a_recording_longer_than_a_service_takes_goes_in_pieces() {
        let rate = 16000;
        // speech, with a pause near the end of each minute
        let minute: Vec<i16> = (0..rate as usize * 60).map(|i| if (55 * rate as usize..56 * rate as usize).contains(&i) { 0 } else { 3000 }).collect();
        let pcm: Vec<i16> = minute.iter().copied().cycle().take(minute.len() * 25).collect();
        let largest = 2 * rate as usize * 60 * 4; // four minutes a file
        let mut sent = Vec::new();
        let said = in_pieces(rate, &pcm, largest, |wav| {
            sent.push(wav.len());
            Ok(format!("piece{}", sent.len()))
        })
        .unwrap();
        assert!(sent.len() > 1 && sent.iter().all(|&n| n <= largest), "{sent:?}");
        // nothing left out
        assert_eq!(sent.iter().map(|n| (n - 44) / 2).sum::<usize>(), pcm.len());
        assert_eq!(said, (1..=sent.len()).map(|n| format!("piece{n}")).collect::<Vec<_>>().join(" "));
        // each cut falls in a pause
        let mut at = 0;
        for piece in pieces(&pcm, rate, (largest - 44) / 2).iter().rev().skip(1).rev() {
            at += piece.len();
            assert_eq!(pcm[at - 1], 0, "cut mid-word at {at}");
        }
        // one piece not heard is the whole not heard
        let mut n = 0;
        assert!(in_pieces(rate, &pcm, largest, |_| { n += 1; if n == 2 { Err("no".into()) } else { Ok("yes".into()) } }).is_err());
        // a short one goes whole
        let mut whole = 0;
        assert_eq!(in_pieces(rate, &pcm[..rate as usize], largest, |w| { whole += 1; assert_eq!(w.len(), 44 + 2 * rate as usize); Ok(String::new()) }), Ok(String::new()));
        assert_eq!(whole, 1);
    }

    #[test]
    fn a_wav_says_how_long_it_is() {
        let w = wav(16000, &[1, -1, 2]);
        assert_eq!((w.len(), &w[..4], u32::from_le_bytes(w[40..44].try_into().unwrap()), u32::from_le_bytes(w[4..8].try_into().unwrap())), (50, &b"RIFF"[..], 6, 42));
        assert_eq!(&w[44..46], &1i16.to_le_bytes());
    }
}
