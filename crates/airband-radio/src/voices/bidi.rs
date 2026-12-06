//! Speech over a live two-way content stream: one WebSocket for each sentence, the voice and how to say the
//! words (`style`, as the model's standing instructions) in its first message, the words as one turn, and the
//! sound coming back a piece at a time as base64 in JSON until the turn is complete. The row says where the
//! stream is (`stream`), how the key is presented (`auth`), how the words are to be said (`style`) and the rate
//! of what comes back (`rate`).
//!
//! Opening a stream takes about as long again as the first sound does, so once a sentence is over the next
//! stream is opened ahead, ready for the sentence after. Each stream is spoken on once and let go: a stream kept
//! for many sentences carries every one of them into the next as context, which is paid for and slows it.
#![expect(clippy::disallowed_macros, reason = "a voice service's own messages")]
use super::{Made, Synth, Unsaid, Voicing};
use crate::ears_stream::{Socket, dial, read_within};
use airband_core::encode::unbase64;
use airband_core::providers::{Answering, By, Interface, Job, Provider, Use};
use serde_json::json;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tungstenite::Message;
use tungstenite::client::IntoClientRequest;

pub(super) const VOICING: Voicing = Voicing { is: Interface { name: "bidi", can: &[], told: &[crate::models::field::STREAM.name(), crate::models::field::STYLE.name(), crate::models::field::AUTH.name(), crate::models::field::RATE.name()] }, make };

/// How long a stream opened ahead is kept for the next sentence. The service ends a stream after some minutes
/// of its own; one older than this is let go and a new one opened.
const SPARE_LASTS: Duration = Duration::from_secs(4 * 60);

/// How long a read waits while the sound comes, so he is never kept waiting on one once he has said stop.
const POLL: Duration = Duration::from_millis(50);

fn make(voice: &Use, by: &By, provider: &Provider) -> Made {
    Ok(Box::new(live(voice, by, provider)?))
}

/// The live voice a setting names, made ready: nothing is opened until it first speaks.
fn live(voice: &Use, by: &By, provider: &Provider) -> Result<Live, Unsaid> {
    let set = |field: &str| voice.get(Job::Voice, field);
    let url = airband_core::providers::fill(by.text(crate::models::field::STREAM), &set).map_err(|why| Unsaid::Setting { why: why.to_string() })?;
    let url = url::Url::parse(&url).ok().filter(|u| matches!(u.scheme(), "wss" | "ws") && u.host_str().is_some()).ok_or_else(|| Unsaid::Setting { why: format!("{url} is not an address a live voice can be reached at.") })?;
    let auth = crate::services::key_header(by, &voice.key).map_err(|why| Unsaid::Setting { why })?;
    let rate = super::rate_in(by.said(crate::models::field::RATE))?;
    // what goes first on every stream: the model, the voice, and how to say the words, never spoken
    let setup = json!({ "setup": {
        "model": format!("models/{}", set(crate::models::field::MODEL.name())),
        "generationConfig": { "responseModalities": ["AUDIO"], "speechConfig": { "voiceConfig": { "prebuiltVoiceConfig": { "voiceName": set(crate::models::field::VOICE.name()) } } } },
        "systemInstruction": { "parts": [{ "text": by.text(crate::models::field::STYLE) }] },
    } });
    let line = Line { url, auth, setup: setup.to_string(), rate, service: Answering::of(provider) };
    Ok(Live { line: Arc::new(line), spare: Arc::new(Mutex::new(None)) })
}

/// Where the stream is and what opens it: all of it from the row and his settings.
struct Line {
    url: url::Url,
    /// The header his key goes in and its value there. Nothing for a service sent no key.
    auth: Option<(String, String)>,
    /// The first message of every stream.
    setup: String,
    rate: u32,
    service: Answering,
}

/// A stream opened ahead, and when.
struct Spare {
    socket: Socket,
    opened: Instant,
}

struct Live {
    line: Arc<Line>,
    /// The stream opened ahead for the next sentence, when there is one.
    spare: Arc<Mutex<Option<Spare>>>,
}

/// How a turn on a stream ended, when it ended well.
#[derive(Debug, PartialEq)]
enum Ended {
    /// The service said it was complete.
    Complete,
    /// He said stop: nothing more of it was read.
    Stopped,
}

/// A turn that went wrong: why, and whether any of its sound had been handed on.
#[derive(Debug)]
struct Failed {
    why: Unsaid,
    sounded: bool,
}

/// One of the service's messages, as far as speaking goes. Anything else it says is passed over.
#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct Said {
    #[serde(default)]
    setup_complete: Option<serde::de::IgnoredAny>,
    #[serde(default)]
    server_content: Option<Content>,
}
#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct Content {
    #[serde(default)]
    model_turn: Option<Turn>,
    #[serde(default)]
    turn_complete: bool,
}
#[derive(serde::Deserialize)]
struct Turn {
    #[serde(default)]
    parts: Vec<Part>,
}
#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct Part {
    #[serde(default)]
    inline_data: Option<Inline>,
}
#[derive(serde::Deserialize)]
struct Inline {
    data: String,
}

/// What a frame from the service is: one of its messages, its closing (with why, when it says), or
/// something this build cannot read. Nothing for a frame that says nothing (a ping).
enum Frame {
    Said(Said),
    Closed(Option<String>),
    Unreadable,
}

fn frame(m: Message) -> Option<Frame> {
    let read = |bytes: &[u8]| serde_json::from_slice::<Said>(bytes).map_or(Frame::Unreadable, Frame::Said);
    match m {
        Message::Text(t) => Some(read(t.as_str().as_bytes())),
        Message::Binary(b) => Some(read(&b)),
        Message::Close(c) => Some(Frame::Closed(c.map(|c| c.reason.as_str().to_string()).filter(|r| !r.trim().is_empty()))),
        _ => None,
    }
}

/// Was this read only a wait that ran out?
fn waited(e: &tungstenite::Error) -> bool {
    matches!(e, tungstenite::Error::Io(e) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut))
}

impl Line {
    /// A new stream, made ready: opened with his key, told what it is to do, and answered that it is ready.
    /// Err says why not, in the service's words when it gave any.
    fn open(&self) -> Result<Socket, Unsaid> {
        let unreachable = || Unsaid::Service { why: self.service.unreachable() };
        let mut req = self.url.as_str().into_client_request().map_err(|_| unreachable())?;
        if let Some((header, value)) = &self.auth {
            // a key with something in it no header can carry (a line break pasted with it) is said, not sent
            let unsendable = || Unsaid::Setting { why: "That key cannot be sent as it is written.".into() };
            let name = tungstenite::http::HeaderName::from_bytes(header.as_bytes()).map_err(|_| unsendable())?;
            req.headers_mut().insert(name, value.parse().map_err(|_| unsendable())?);
        }
        let mut socket = dial(&self.url, req).map_err(|()| unreachable())?;
        socket.send(Message::text(self.setup.clone())).map_err(|_| unreachable())?;
        // it says it is ready, or closes saying why not (a key it does not know, a model it does not have)
        loop {
            match socket.read() {
                Ok(m) => match frame(m) {
                    Some(Frame::Said(said)) if said.setup_complete.is_some() => return Ok(socket),
                    Some(Frame::Said(_)) | None => {}
                    Some(Frame::Closed(Some(why))) => return Err(Unsaid::Service { why: format!("{}: {why}", self.service.name) }),
                    Some(Frame::Closed(None)) => return Err(Unsaid::Service { why: self.service.no_answer() }),
                    Some(Frame::Unreadable) => return Err(super::unreadable(&self.service)),
                },
                Err(e) if waited(&e) => return Err(Unsaid::Service { why: self.service.no_answer() }),
                Err(_) => return Err(unreachable()),
            }
        }
    }

    /// Say `text` on a stream that is ready, handing its sound to `sink` until the turn is complete or `stop`
    /// says so.
    fn turn(&self, socket: &mut Socket, text: &str, sink: &mut dyn FnMut(&[u8]), stop: &dyn Fn() -> bool) -> Result<Ended, Failed> {
        let mut sounded = false;
        let failed = |why: Unsaid, sounded: bool| Failed { why, sounded };
        let words = json!({ "clientContent": { "turns": [{ "role": "user", "parts": [{ "text": text }] }], "turnComplete": true } });
        socket.send(Message::text(words.to_string())).map_err(|_| failed(super::broke(&self.service), false))?;
        read_within(socket, POLL);
        let mut heard = Instant::now();
        loop {
            if stop() {
                return Ok(Ended::Stopped);
            }
            let m = match socket.read() {
                Ok(m) => m,
                // a service that goes quiet for as long as any voice is given for a sentence is not answering
                Err(e) if waited(&e) => {
                    if heard.elapsed() > super::SENTENCE_WAIT {
                        return Err(failed(Unsaid::Service { why: self.service.no_answer() }, sounded));
                    }
                    continue;
                }
                Err(_) => return Err(failed(super::broke(&self.service), sounded)),
            };
            heard = Instant::now();
            let said = match frame(m) {
                None => continue,
                Some(Frame::Said(said)) => said,
                Some(Frame::Closed(why)) => {
                    let why = match why {
                        Some(why) => Unsaid::Stopped { service: self.service.name.clone(), said: Some(why) },
                        None => super::broke(&self.service),
                    };
                    return Err(failed(why, sounded));
                }
                Some(Frame::Unreadable) => return Err(failed(super::unreadable(&self.service), sounded)),
            };
            let Some(content) = said.server_content else { continue };
            for part in content.model_turn.into_iter().flat_map(|t| t.parts) {
                let Some(inline) = part.inline_data else { continue };
                // sound that does not read is not taken for silence
                let pcm = unbase64(&inline.data).ok_or_else(|| failed(super::unreadable(&self.service), sounded))?;
                sounded |= !pcm.is_empty();
                sink(&pcm);
            }
            if content.turn_complete {
                return Ok(Ended::Complete);
            }
        }
    }
}

impl Live {
    /// The stream opened ahead, when there is one still young enough to use.
    fn take_spare(&self) -> Option<Socket> {
        self.spare.lock().unwrap_or_else(|e| e.into_inner()).take().filter(|s| s.opened.elapsed() < SPARE_LASTS).map(|s| s.socket)
    }

    /// Open the next stream on a thread of its own, for the sentence after this one.
    fn open_ahead(&self) {
        let (line, spare) = (self.line.clone(), self.spare.clone());
        std::thread::Builder::new().name("voice-ahead".into()).spawn(move || {
            if let Ok(socket) = line.open() {
                *spare.lock().unwrap_or_else(|e| e.into_inner()) = Some(Spare { socket, opened: Instant::now() });
            }
        })
        .ok();
    }
}

/// A stream that was spoken on is let go of, saying so.
fn let_go(mut socket: Socket) {
    socket.close(None).ok();
    socket.flush().ok();
}

impl Synth for Live {
    fn rate(&self) -> u32 {
        self.line.rate
    }
    fn service(&self) -> &Answering {
        &self.line.service
    }
    fn speak(&self, text: &str, sink: &mut dyn FnMut(&[u8]), _mark: &mut dyn FnMut(u32, u32), stop: &dyn Fn() -> bool) -> Result<(), Unsaid> {
        let spare = self.take_spare();
        let ahead = spare.is_some();
        let mut socket = match spare {
            Some(socket) => socket,
            None => self.line.open()?,
        };
        let mut said = self.line.turn(&mut socket, text, sink, stop);
        // a stream opened ahead that the service has since closed is opened again, as long as none of the
        // sentence was heard on it: what was heard is never said twice
        if let Err(Failed { sounded: false, .. }) = said
            && ahead
        {
            socket = self.line.open()?;
            said = self.line.turn(&mut socket, text, sink, stop);
        }
        let_go(socket);
        match said {
            Ok(_) => {
                self.open_ahead();
                Ok(())
            }
            Err(Failed { why, .. }) => Err(why),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    /// A stand-in for the service: for each stream it takes, the first message it was sent, what it was asked
    /// to say, and the sound it answers with, then the turn complete. `refuse` closes the stream instead of
    /// saying it is ready, saying why.
    /// For each stream: the first message, the words, and the key it was opened with.
    type Served = std::thread::JoinHandle<Vec<(serde_json::Value, serde_json::Value, String)>>;

    #[expect(clippy::result_large_err, reason = "the handshake callback's signature is the WebSocket library's")]
    fn service(streams: usize, refuse: Option<&'static str>) -> (String, Served) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let at = format!("ws://{}/live", listener.local_addr().unwrap());
        let served = std::thread::spawn(move || {
            let mut got = Vec::new();
            for _ in 0..streams {
                let (tcp, _) = listener.accept().unwrap();
                let mut key = String::new();
                let mut ws = tungstenite::accept_hdr(tcp, |req: &tungstenite::handshake::server::Request, res| {
                    key = req.headers().get("x-goog-api-key").and_then(|v| v.to_str().ok()).unwrap_or_default().to_string();
                    Ok(res)
                })
                .unwrap();
                let setup: serde_json::Value = serde_json::from_str(ws.read().unwrap().to_text().unwrap()).unwrap();
                if let Some(why) = refuse {
                    ws.close(Some(tungstenite::protocol::CloseFrame { code: tungstenite::protocol::frame::coding::CloseCode::Invalid, reason: why.into() })).ok();
                    ws.read().ok();
                    got.push((setup, serde_json::Value::Null, key));
                    continue;
                }
                ws.send(Message::text(json!({ "setupComplete": {} }).to_string())).unwrap();
                // a stream opened ahead may be let go of with nothing said on it
                let Some(words) = ws.read().ok().and_then(|m| serde_json::from_str::<serde_json::Value>(m.to_text().ok()?).ok()) else {
                    got.push((setup, serde_json::Value::Null, key));
                    continue;
                };
                for piece in [[1u8, 0, 2, 0], [3, 0, 4, 0]] {
                    ws.send(Message::binary(json!({ "serverContent": { "modelTurn": { "parts": [{ "inlineData": { "mimeType": "audio/pcm;rate=24000", "data": airband_core::encode::base64(&piece) } }] } } }).to_string().into_bytes())).ok();
                }
                ws.send(Message::text(json!({ "serverContent": { "turnComplete": true }, "usageMetadata": { "totalTokenCount": 9 } }).to_string())).ok();
                got.push((setup, words, key));
                // held until the other end lets go
                while ws.read().is_ok() {}
            }
            got
        });
        (at, served)
    }

    /// The catalogue's live voice, reached at `at` instead, with a key.
    fn voice_at(at: &str) -> Live {
        let (provider, offer) = airband_core::catalog::built().providers.iter().find_map(|p| p.offers.iter().find(|o| o.job == Job::Voice && o.by.interface == "bidi").map(|o| (p.clone(), o.clone()))).expect("a live voice in the catalogue");
        let mut by = offer.by.clone();
        by.with.insert(crate::models::field::STREAM.name().into(), json!(at));
        let mut with = Use::of(&provider.id, &offer.id);
        with.key = "k-test".into();
        live(&with, &by, &provider).unwrap()
    }

    /// Wait until the voice has a stream opened ahead.
    fn opened_ahead(voice: &Live) {
        let until = Instant::now() + Duration::from_secs(5);
        while voice.spare.lock().unwrap().is_none() {
            assert!(Instant::now() < until, "no stream was opened ahead");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    fn a_sentence_is_said_on_a_stream_of_its_own_with_the_rows_voice_and_style_and_the_next_is_opened_ahead() {
        let (at, served) = service(2, None);
        let voice = voice_at(&at);
        let mut pcm = Vec::new();
        voice.speak("Shop two is waiting.", &mut |p| pcm.extend_from_slice(p), &mut |_, _| {}, &|| false).unwrap();
        assert_eq!(pcm, [1, 0, 2, 0, 3, 0, 4, 0]);
        opened_ahead(&voice);
        // the next sentence goes on the stream opened ahead, not on the one the first was said on
        let mut again = Vec::new();
        voice.speak("Tests passed.", &mut |p| again.extend_from_slice(p), &mut |_, _| {}, &|| false).unwrap();
        assert_eq!(again.len(), 8);
        drop(voice);
        let got = served.join().unwrap();
        assert_eq!(got.len(), 2);
        let (setup, words, key) = &got[0];
        assert_eq!(key, "k-test");
        let offer = airband_core::catalog::built().providers.iter().flat_map(|p| p.offers.clone()).find(|o| o.by.interface == "bidi" && o.job == Job::Voice).unwrap();
        assert_eq!(setup["setup"]["model"], json!(format!("models/{}", offer.usual("model").unwrap())));
        assert_eq!(setup["setup"]["generationConfig"]["speechConfig"]["voiceConfig"]["prebuiltVoiceConfig"]["voiceName"], json!(offer.usual("voice").unwrap()));
        assert_eq!(setup["setup"]["generationConfig"]["responseModalities"], json!(["AUDIO"]));
        // how to say it goes as standing instructions, never in the words themselves
        assert_eq!(setup["setup"]["systemInstruction"]["parts"][0]["text"], json!(offer.by.text(crate::models::field::STYLE)));
        assert_eq!(words["clientContent"]["turns"][0]["parts"][0]["text"], json!("Shop two is waiting."));
        assert_eq!(got[1].1["clientContent"]["turns"][0]["parts"][0]["text"], json!("Tests passed."));
    }

    #[test]
    fn a_stream_the_service_refuses_is_told_in_its_words() {
        let (at, served) = service(1, Some("API key not valid. Please pass a valid API key."));
        let why = voice_at(&at).speak("Shop two.", &mut |_| {}, &mut |_, _| {}, &|| false).unwrap_err();
        served.join().unwrap();
        assert_eq!(why.said(), "Google Gemini: API key not valid. Please pass a valid API key.");
    }

    #[test]
    fn nothing_listening_is_a_service_that_cannot_be_reached() {
        let at = { let l = TcpListener::bind("127.0.0.1:0").unwrap(); format!("ws://{}/live", l.local_addr().unwrap()) };
        let why = voice_at(&at).speak("Shop two.", &mut |_| {}, &mut |_, _| {}, &|| false).unwrap_err();
        assert!(matches!(why, Unsaid::Service { .. }), "{why:?}");
    }

    #[test]
    fn a_stop_lets_the_stream_go_with_nothing_more_read() {
        let (at, served) = service(2, None);
        let voice = voice_at(&at);
        let mut pcm = Vec::new();
        voice.speak("Shop two is waiting.", &mut |p| pcm.extend_from_slice(p), &mut |_, _| {}, &|| true).unwrap();
        assert!(pcm.is_empty());
        opened_ahead(&voice);
        drop(voice);
        // and the next stream was opened ahead all the same
        assert_eq!(served.join().unwrap().len(), 2);
    }

    #[test]
    fn what_the_service_says_is_read_by_its_shape() {
        let read = |v: serde_json::Value| match frame(Message::text(v.to_string())) {
            Some(Frame::Said(s)) => (s.setup_complete.is_some(), s.server_content.map(|c| (c.turn_complete, c.model_turn.map_or(0, |t| t.parts.len())))),
            _ => panic!("not read"),
        };
        assert_eq!(read(json!({ "setupComplete": {} })), (true, None));
        assert_eq!(read(json!({ "serverContent": { "generationComplete": true } })), (false, Some((false, 0))));
        assert_eq!(read(json!({ "serverContent": { "modelTurn": { "parts": [{ "inlineData": { "data": "AAA=" } }] }, "turnComplete": true } })), (false, Some((true, 1))));
        assert!(matches!(frame(Message::text("not json")), Some(Frame::Unreadable)));
        assert!(matches!(frame(Message::Close(None)), Some(Frame::Closed(None))));
    }
}
