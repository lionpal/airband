//! Listening over the Universal Speech Protocol, the wire format of a speech SDK's streaming connection: a
//! text message is headers, a blank line and JSON; an audio message is a two-byte header length, headers, then
//! the audio. The service answers with `speech.hypothesis` (what it has so far, revised as he goes on) and
//! `speech.phrase` (a finished stretch), in the simple format this reads. Where the service is (with anything
//! else its address is to say, such as how it writes words it would mask), where its pass is asked for and how
//! the key is presented are its row's to say (`stream`, `pass`, `auth`).
#![expect(clippy::disallowed_macros, reason = "a listening service's own messages")]
use super::*;
use crate::ears_stream::{Opening, Piece, Wire};
use serde_json::json;
use tungstenite::Message;

pub(super) const LISTENER: Listener = Listener { is: Interface { name: "usp", can: &[], told: &[crate::models::field::STREAM.name(), crate::models::field::PASS.name(), crate::models::field::AUTH.name()] }, wire: &WIRE, pass, once: false };

const WIRE: Wire = Wire { opening, audio, end: |request| audio(request, &[]), read, header: true, reopens: true };

/// `2026-11-19T10:00:00.000Z`, as the service wants on every message.
fn stamp() -> String {
    airband_core::clock::rfc3339(now_ms())
}

fn text(path: &str, request: &str, body: &Value) -> Message {
    Message::text(format!("Path: {path}\r\nX-RequestId: {request}\r\nX-Timestamp: {}\r\nContent-Type: application/json\r\n\r\n{body}", stamp()))
}

fn audio(request: &str, bytes: &[u8]) -> Message {
    let head = format!("Path: audio\r\nX-RequestId: {request}\r\nX-Timestamp: {}\r\nContent-Type: audio/x-wav\r\n", stamp());
    let mut out = Vec::with_capacity(2 + head.len() + bytes.len());
    out.extend_from_slice(&(head.len() as u16).to_be_bytes());
    out.extend_from_slice(head.as_bytes());
    out.extend_from_slice(bytes);
    Message::binary(out)
}

/// What a text message from the service is about, and its JSON.
fn parse(message: &str) -> Option<(String, Value)> {
    let (head, body) = message.split_once("\r\n\r\n")?;
    let path = head.lines().find_map(|l| l.split_once(':').filter(|(k, _)| k.trim().eq_ignore_ascii_case("path")).map(|(_, v)| v.trim().to_lowercase()))?;
    Some((path, serde_json::from_str(body).unwrap_or(Value::Null)))
}

/// Say what is coming: the microphone's format, and the names worth listening for.
fn opening(grant: &Pass, request: &str) -> Opening {
    let query = vec![("language", grant.get(crate::models::field::LANGUAGE.name()).to_string()), ("format", "simple".to_string())];
    let config = json!({ "context": { "system": { "name": "airband", "version": env!("CARGO_PKG_VERSION") }, "os": { "platform": std::env::consts::OS, "name": "airband", "version": "1" }, "audio": { "source": { "connectivity": "Unknown", "manufacturer": "Unknown", "model": "Unknown", "type": "Microphones" } } } });
    let mut first = vec![text("speech.config", request, &config)];
    if !grant.phrases_sent().is_empty() {
        let names: Vec<Value> = grant.phrases_sent().iter().map(|p| json!({ "Text": p })).collect();
        first.push(text("speech.context", request, &json!({ "dgi": { "Groups": [{ "Type": "Generic", "Items": names }] } })));
    }
    Opening { query, bearer: true, headers: vec![("X-ConnectionId", random_hex(crate::ears_stream::REQUEST_ID))], first, ready: None }
}

/// What one message from the service says: an unfinished stretch (replacing the last), a finished one, or
/// that its turn is over.
fn read(m: &Message) -> Vec<Piece> {
    match m.to_text().ok().and_then(parse) {
        Some((path, v)) if path == "speech.hypothesis" => v["Text"].as_str().map(|t| Piece::SoFar(t.into())).into_iter().collect(),
        // one it did not recognise is a finished stretch with no words in it
        Some((path, v)) if path == "speech.phrase" => vec![Piece::Finished(v["DisplayText"].as_str().filter(|_| v["RecognitionStatus"] == "Success").unwrap_or_default().into())],
        Some((path, _)) if path == "turn.end" => vec![Piece::TurnEnded],
        _ => Vec::new(),
    }
}

/// The service's token for a key: asked for with nothing in the request, and the answer is the token itself,
/// a signed token that says when it ends.
fn pass(by: &By, service: &Provider, set: &BTreeMap<String, String>, key: &str) -> Result<Ticket, Unheard> {
    let token = pass_whole(by, service, set, key)?;
    Ok(Ticket { until: signed_until(&token), token })
}
