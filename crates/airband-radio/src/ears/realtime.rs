//! Listening over a realtime transcription session: a client secret is asked for with his key, saying what the
//! session is (only transcribing, the model, the sound's format); audio goes up as base64 in JSON events
//! (`input_audio_buffer.append`) at 24 kHz, the only rate the session takes; what it has heard so far comes
//! back as pieces of text added to the end (`…input_audio_transcription.delta`), and the whole of a stretch once
//! it is asked to finish it (`input_audio_buffer.commit`, answered by `…completed`). Where the service is, where
//! its secret is asked for, how the key is presented and how long a secret is to last are its row's to say
//! (`stream`, `pass`, `auth`, `lasts`).
#![expect(clippy::disallowed_macros, reason = "a listening service's own messages")]
use super::*;
use crate::ears_stream::{Opening, Piece, Wire, json};
use serde_json::json;
use tungstenite::Message;

pub(super) const LISTENER: Listener = Listener { is: Interface { name: "realtime", can: &[], told: &[crate::models::field::STREAM.name(), crate::models::field::PASS.name(), crate::models::field::AUTH.name(), crate::models::field::LASTS.name()] }, wire: &WIRE, pass, once: true };

const WIRE: Wire = Wire { opening, audio, end: |_| Message::text(json!({ "type": "input_audio_buffer.commit" }).to_string()), read, header: false, reopens: false };

/// The one rate the session takes sound at: the dialect's own, whatever service speaks it.
pub(super) const SESSION_RATE: u32 = 24000;

/// A client secret for one session: what it is to be (transcription only, by the model he chose, of sound at
/// the session's rate, ended by the phone and never by the service's own idea of a pause), good for as long as
/// the row says.
fn pass(by: &By, service: &Provider, set: &BTreeMap<String, String>, key: &str) -> Result<Ticket, Unheard> {
    let seconds = by.said(crate::models::field::LASTS).and_then(Value::as_u64).ok_or_else(|| Unheard::Cannot { why: crate::ears::cannot_listen() })?;
    let body = json!({
        "expires_after": { "anchor": "created_at", "seconds": seconds },
        "session": { "type": "transcription", "audio": { "input": {
            "format": { "type": "audio/pcm", "rate": SESSION_RATE },
            "transcription": { "model": set.get(crate::models::field::MODEL.name()).cloned().unwrap_or_default() },
            "turn_detection": null,
        } } },
    });
    let mut res = ask_pass(by, service, set, key, Some(body))?;
    let v: Value = res.body_mut().read_json().map_err(|_| no_pass(service))?;
    let token = v["value"].as_str().filter(|t| !t.is_empty()).ok_or_else(|| no_pass(service))?.to_string();
    Ok(Ticket { token, until: v["expires_at"].as_u64().and_then(|s| s.checked_mul(1000)) })
}

/// The secret goes in the request's own header; the session was described when it was made.
fn opening(_grant: &Pass, _request: &str) -> Opening {
    Opening { bearer: true, ..Opening::default() }
}

fn audio(_request: &str, bytes: &[u8]) -> Message {
    let at_24k = resample(&airband_core::audio::samples(bytes), crate::ears::RATE, SESSION_RATE);
    let pcm: Vec<u8> = at_24k.iter().flat_map(|s| s.to_le_bytes()).collect();
    Message::text(json!({ "type": "input_audio_buffer.append", "audio": airband_core::encode::base64(&pcm) }).to_string())
}

/// The microphone's sound at another rate, each new sample drawn on a straight line between its two neighbours.
pub(super) fn resample(input: &[i16], from: u32, to: u32) -> Vec<i16> {
    if input.is_empty() || from == to {
        return input.to_vec();
    }
    let n = (input.len() as u64 * u64::from(to) / u64::from(from)) as usize;
    (0..n)
        .map(|i| {
            let at = i as f64 * f64::from(from) / f64::from(to);
            let (j, part) = (at.floor() as usize, at.fract());
            let a = f64::from(input[j.min(input.len() - 1)]);
            let b = f64::from(input[(j + 1).min(input.len() - 1)]);
            (a + (b - a) * part).round() as i16
        })
        .collect()
}

/// A piece of text adds to the stretch so far; the whole of it, once finished, is kept and ends its turn.
fn read(m: &Message) -> Vec<Piece> {
    let Some(v) = json(m) else { return Vec::new() };
    match (v["type"].as_str(), v["delta"].as_str(), v["transcript"].as_str()) {
        (Some("conversation.item.input_audio_transcription.delta"), Some(more), _) => vec![Piece::More(more.into())],
        (Some("conversation.item.input_audio_transcription.completed"), _, Some(done)) => vec![Piece::Finished(done.into()), Piece::TurnEnded],
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn its_pieces_add_up_and_the_finished_stretch_is_kept_and_ends_its_turn() {
        let delta = |d: &str| Message::text(json!({ "type": "conversation.item.input_audio_transcription.delta", "item_id": "i", "content_index": 0, "delta": d }).to_string());
        assert_eq!(read(&delta(" it")), [Piece::More(" it".into())]);
        let done = Message::text(json!({ "type": "conversation.item.input_audio_transcription.completed", "item_id": "i", "content_index": 0, "transcript": "Ship it." }).to_string());
        assert_eq!(read(&done), [Piece::Finished("Ship it.".into()), Piece::TurnEnded]);
    }

    #[test]
    fn sound_goes_at_the_rate_the_session_takes() {
        // a tenth of a second at 16 kHz is a tenth of a second at 24 kHz, the same line drawn through it
        let ramp: Vec<i16> = (0..1600).map(|i| i as i16 * 10).collect();
        let out = resample(&ramp, 16000, 24000);
        assert_eq!(out.len(), 2400);
        assert_eq!((out[0], out[3], out[300]), (0, 20, 2000));
    }
}
