//! Listening over a two-way content stream, with a model that only transcribes: the model, the language and
//! the names to expect go in the first message, audio goes up as base64 in JSON, and finished and unfinished
//! stretches come back as JSON. Where the service is, where its pass is asked for, how the key is presented,
//! how long a pass is to last and how many names it takes are its row's to say (`stream`, `pass`, `auth`,
//! `lasts`, `most_phrases`).
#![expect(clippy::disallowed_macros, reason = "a listening service's own messages")]
use super::*;
use crate::ears_stream::{Opening, Piece, Ready, Wire, json};
use serde_json::json;
use tungstenite::Message;

pub(super) const LISTENER: Listener = Listener { is: Interface { name: "bidi", can: &[], told: &[crate::models::field::STREAM.name(), crate::models::field::PASS.name(), crate::models::field::AUTH.name(), crate::models::field::LASTS.name()] }, wire: &WIRE, pass, once: false };

const WIRE: Wire = Wire { opening, audio, end: |_| Message::text(json!({ "realtimeInput": { "audioStreamEnd": true } }).to_string()), read, header: false, reopens: false };

/// The service's short-lived token: asked for with how long it is to last, as the row says, and good for any
/// number of connections in that time, so one fetched ahead is still good when he opens the microphone, and
/// again if a connection drops.
fn pass(by: &By, service: &Provider, set: &BTreeMap<String, String>, key: &str) -> Result<Ticket, Unheard> {
    let ends = lasts(by).ok_or_else(|| Unheard::Cannot { why: crate::ears::cannot_listen() })?;
    let until = airband_core::clock::rfc3339(ends);
    let body = serde_json::json!({ "uses": 0, "expireTime": until, "newSessionExpireTime": until });
    // it ends when it was asked to: that is when a new one is fetched ahead
    Ok(Ticket { token: pass_field(by, service, set, key, Some(body), "name")?, until: Some(ends) })
}

/// The pass goes in the address; the model, the language and the names to expect go in the first message,
/// and it says when it is ready.
fn opening(grant: &Pass, _request: &str) -> Opening {
    let mut hearing = json!({ "mode": "VERBATIM" });
    if !grant.get(crate::models::field::LANGUAGE.name()).is_empty() {
        hearing["languageCodes"] = json!([grant.get(crate::models::field::LANGUAGE.name())]);
    }
    if !grant.phrases_sent().is_empty() {
        hearing["customVocabulary"] = json!(grant.phrases_sent());
    }
    // the model is named as the dialect's own resource, under `models/`
    let setup = json!({ "setup": { "model": format!("models/{}", grant.get(crate::models::field::MODEL.name())), "generationConfig": { "responseModalities": ["TEXT"] }, "inputAudioTranscription": hearing } });
    let ready = |v: &Value| if v.get("setupComplete").is_some() { Ready::Yes } else { Ready::NotYet };
    Opening { query: vec![("access_token", grant.token.clone())], first: vec![Message::text(setup.to_string())], ready: Some(ready), ..Opening::default() }
}

fn audio(_request: &str, bytes: &[u8]) -> Message {
    Message::text(json!({ "realtimeInput": { "audio": { "data": airband_core::encode::base64(bytes), "mimeType": format!("audio/pcm;rate={}", crate::ears::RATE) } } }).to_string())
}

/// A finished stretch, and the unfinished one starting again from nothing; or the unfinished one so far. Either
/// may come with the end of its turn.
fn read(m: &Message) -> Vec<Piece> {
    let Some(v) = json(m) else { return Vec::new() };
    let content = &v["serverContent"];
    let mut out = Vec::new();
    if content["turnComplete"] == true || content["generationComplete"] == true {
        out.push(Piece::TurnEnded);
    }
    if let Some(done) = content["inputTranscription"]["text"].as_str() {
        out.push(Piece::Finished(done.into()));
    } else if let Some(now) = content["interimInputTranscription"]["text"].as_str() {
        out.push(Piece::SoFar(now.into()));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_finished_stretch_and_the_end_of_its_turn_can_come_in_one_message() {
        let m = |v: Value| Message::text(v.to_string());
        assert_eq!(read(&m(json!({ "serverContent": { "interimInputTranscription": { "text": "ship" } } }))), [Piece::SoFar("ship".into())]);
        assert_eq!(read(&m(json!({ "serverContent": { "turnComplete": true, "inputTranscription": { "text": "Ship it." } } }))), [Piece::TurnEnded, Piece::Finished("Ship it.".into())]);
        assert!(read(&Message::text("not json")).is_empty());
    }
}
