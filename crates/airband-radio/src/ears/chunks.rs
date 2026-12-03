//! Listening by audio chunks with manual commits: each piece of audio goes up as base64 in JSON, what he has
//! said so far comes back whole each time (`partial_transcript`), and a stretch is closed when it is asked to
//! be (`commit` on a final piece of silence, when he has finished) or by the service itself after about half a
//! minute of speech (`committed_transcript`). Where the service is, where its pass is asked for, how the key
//! is presented and how many names it takes are its row's to say (`stream`, `pass`, `auth`, `most_phrases`).
#![expect(clippy::disallowed_macros, reason = "a listening service's own messages")]
use super::*;
use crate::ears_stream::{Opening, Piece, Ready, Wire, json};
use serde_json::json;
use tungstenite::Message;

/// The silence the last piece is, in bytes: a tenth of a second, which is what it is asked to commit on.
const END_SILENCE: usize = crate::ears::RATE as usize / 10 * 2;

pub(super) const LISTENER: Listener = Listener { is: Interface { name: "chunks", can: &[], told: &[crate::models::field::STREAM.name(), crate::models::field::PASS.name(), crate::models::field::AUTH.name()] }, wire: &WIRE, pass, once: true };

const WIRE: Wire = Wire { opening, audio: |_, bytes| chunk(bytes, false), end: |_| chunk(&[0u8; END_SILENCE], true), read, header: false, reopens: false };

/// The service's token: asked for with nothing in the request, good for a quarter of an hour and for one
/// connection.
fn pass(by: &By, service: &Provider, set: &BTreeMap<String, String>, key: &str) -> Result<Ticket, Unheard> {
    // good for one connection: never kept, so when it ends is not needed
    Ok(Ticket { token: pass_field(by, service, set, key, None, "token")?, until: None })
}

/// A language tag's primary subtag (BCP 47: the letters before the first hyphen), when it has one.
fn primary_subtag(tag: &str) -> Option<&str> {
    let primary = tag.split_once('-').map_or(tag, |(p, _)| p);
    (primary.len() >= 2 && primary.chars().all(|c| c.is_ascii_alphabetic())).then_some(primary)
}

/// The pass goes in the address, with the model, the language and the names he is likely to say; it says when
/// the session has started, or that it will not.
fn opening(grant: &Pass, _request: &str) -> Opening {
    let mut query = vec![("model_id", grant.get(crate::models::field::MODEL.name()).to_string()), ("audio_format", format!("pcm_{}", crate::ears::RATE)), ("commit_strategy", "manual".to_string()), ("token", grant.token.clone())];
    // its language codes are the primary subtag ("en") of the tag a setting gives ("en-US")
    if let Some(language) = primary_subtag(grant.get(crate::models::field::LANGUAGE.name())) {
        query.push(("language_code", language.to_string()));
    }
    // the names he is likely to say, so "shop two" is not heard as something else
    query.extend(grant.phrases_sent().iter().map(|term| ("keyterms", term.clone())));
    let ready = |v: &Value| match v["message_type"].as_str() {
        Some("session_started") => Ready::Yes,
        Some(_) => Ready::Refused,
        None => Ready::NotYet,
    };
    Opening { query, ready: Some(ready), ..Opening::default() }
}

fn chunk(bytes: &[u8], commit: bool) -> Message {
    Message::text(json!({ "message_type": "input_audio_chunk", "audio_base_64": airband_core::encode::base64(bytes), "commit": commit, "sample_rate": crate::ears::RATE }).to_string())
}

/// A partial replaces the one before it; a committed stretch is final and ends its turn, and the next partial
/// starts from nothing. One without its text says nothing about what was heard, and is passed over.
fn read(m: &Message) -> Vec<Piece> {
    let Some(v) = json(m) else { return Vec::new() };
    let Some(text) = v["text"].as_str() else { return Vec::new() };
    match v["message_type"].as_str() {
        Some("partial_transcript") => vec![Piece::SoFar(text.into())],
        Some("committed_transcript") => vec![Piece::Finished(text.into()), Piece::TurnEnded],
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_partial_replaces_the_last_and_a_committed_stretch_ends_its_turn() {
        let m = |v: Value| Message::text(v.to_string());
        assert_eq!(read(&m(json!({ "message_type": "partial_transcript", "text": "ship" }))), [Piece::SoFar("ship".into())]);
        assert_eq!(read(&m(json!({ "message_type": "committed_transcript", "text": "Ship it." }))), [Piece::Finished("Ship it.".into()), Piece::TurnEnded]);
        // one without its text says nothing
        assert!(read(&m(json!({ "message_type": "partial_transcript" }))).is_empty());
    }
}
