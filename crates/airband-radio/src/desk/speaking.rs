//! Talking and listening as a desktop app draws them (the Mac's, Windows'): the one quiet line above the buttons,
//! the words lit as the voice says them, when the hints about the microphone and the speaker are due, and the words
//! of those screens. Decided once here, so every app says and decides them the same.
use super::*;
use crate::choices::Readying;

/// What a desktop app's talking and listening screens say.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct DeskVoiceWords {
    /// From the speaker button, once, after his first message is answered, while he has not used it lately.
    pub speaker_hint: String,
    /// Said once as he turns the speaker on: what it now does.
    pub speaker_on: String,
    /// The speaker button, each way.
    pub speaker_turn_on: String,
    pub speaker_turn_off: String,
    /// Where his words will show, while he talks to nobody in particular and has said nothing yet: how to reach
    /// one agent, with an example ([`mic_example`]); or, with no agent to name, how to start one.
    pub name_an_agent: String,
    pub start_one: String,
    pub start_example: String,
    /// Under his words while what he said has not all reached the listening service.
    pub catching_up: String,
    /// His words as he says them, for a screen reader: a click puts them in the box to finish by hand.
    pub edit_heard: String,
    /// The microphone button while it is open: a click sends what he said.
    pub send_said: String,
    /// The way out while he talks, and until his words are on their way: nothing is sent.
    pub cancel: String,
    /// Something being read to him, and the way to leave off.
    pub stop_reading: String,
    /// A question read to him with the answers it offers, then the microphone opened for his answer
    /// ([`Desk::answer_aloud`]).
    pub answer_aloud: String,
    /// What he said that did not go: play it, stop it, try it again, let it go.
    pub play: String,
    pub stop: String,
    pub try_again: String,
    pub discard: String,
    /// One of those recordings could not be played: it is gone, or does not read.
    pub recording_unplayable: String,
    /// A recording is not played over the open microphone.
    pub close_mic_to_play: String,
    /// The computer has no microphone the app could open.
    pub no_mic: String,
    /// He tries to talk while the listening model is getting ready and nothing else can hear him.
    pub not_ready: String,
}

#[uniffi::export]
pub fn voice_words() -> DeskVoiceWords {
    DeskVoiceWords {
        speaker_hint: "Hint: turn on the speaker and airband reads you what matters, hands-free".into(),
        speaker_on: "New messages will be read aloud".into(),
        speaker_turn_on: "Read new messages aloud".into(),
        speaker_turn_off: "Stop reading aloud".into(),
        name_an_agent: "Hint: say an agent\u{2019}s name to talk to it directly".into(),
        start_one: "Hint: say what to work on, and where".into(),
        start_example: "e.g. \u{201C}clone github.com/you/app and fix the sign-in\u{201D}".into(),
        catching_up: "Catching up\u{2026}".into(),
        edit_heard: "What you said. Click to edit.".into(),
        send_said: "Send what you said".into(),
        cancel: "Cancel".into(),
        stop_reading: "Stop reading".into(),
        answer_aloud: "Answer aloud".into(),
        play: "Play".into(),
        stop: "Stop".into(),
        try_again: "Try again".into(),
        discard: "Discard".into(),
        recording_unplayable: "That recording could not be played.".into(),
        close_mic_to_play: "Close the microphone to play your recording.".into(),
        no_mic: "No microphone could be opened. Plug one in, or check it is turned on in Sound settings.".into(),
        not_ready: "Listening is getting ready.".into(),
    }
}

/// The example under [`DeskVoiceWords::name_an_agent`], with one of his agents' names ([`DeskMicHint::example`]).
#[uniffi::export]
pub fn mic_example(name: String) -> String {
    format!("e.g. \u{201C}{name}, check the tests\u{201D}")
}

/// What he is told when the system keeps the microphone from the app, by the system's name as
/// [`HostDevice::os`] gives it: a click on it opens the system's own settings for it.
#[uniffi::export]
pub fn mic_refused(os: String) -> String {
    match os.as_str() {
        "ios" => "airband needs the microphone to hear you. Tap to turn it on in Settings.",
        "windows" => "airband needs the microphone to hear you. Turn on \u{201C}Let desktop apps access your microphone\u{201D} in Settings. Click to open them.",
        _ => "airband needs the microphone to hear you. Click to turn it on in System Settings.",
    }
    .into()
}

/// The one quiet line above the buttons: who he is answering, as the composer says ([`DeskComposer::line`]); else
/// what the radio is doing (`status`, as [`DeskHost::status`] last said); else how far the listening model he
/// chose has got ([`DeskView::mic_readying`]). Nothing when there is nothing to say. A phone's says tap, a
/// computer's click, by the kind of device the app's desk was opened on.
#[uniffi::export]
pub fn voice_line(composer_line: Option<String>, status: RadioStatus, readying: Option<Readying>) -> Option<String> {
    voice_line_on(crate::link::this_device(), composer_line, status, readying)
}

/// [`voice_line`], on this kind of device.
pub(crate) fn voice_line_on(on: DeviceKind, composer_line: Option<String>, status: RadioStatus, readying: Option<Readying>) -> Option<String> {
    if composer_line.is_some() {
        return composer_line;
    }
    match status {
        RadioStatus::Listening => Some(format!("listening \u{b7} {} to send", on.tap())),
        RadioStatus::Sending => Some("sending".into()),
        RadioStatus::Speaking { callsign, .. } => Some(callsign.unwrap_or_else(|| "airband".into())),
        RadioStatus::Offline | RadioStatus::Idle => readying.map(|r| r.line),
    }
}

/// The words the voice is saying, split where it has got to: what has been said, lit, and what is coming.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct DeskCaption {
    pub said: String,
    pub coming: String,
}

/// How much of a long message stays in view behind the word being said, and how much is shown in all, in
/// characters: a long message is followed along, the words just said and the ones coming.
const CAPTION_BEHIND: usize = 70;
const CAPTION_SHOWN: usize = 140;

/// What the voice is saying, as [`DeskHost::words`] gave it (`text`; where each word starts in it, in
/// characters; when each is said, in milliseconds into the clip), `clip_ms` into the clip by the sound's own clock:
/// the part in view, split at the end of the word being said.
#[uniffi::export]
pub fn caption_shown(text: String, starts: Vec<u32>, at_ms: Vec<u32>, clip_ms: u32) -> DeskCaption {
    let chars: Vec<char> = text.chars().collect();
    let marks: Vec<(usize, u32)> = starts.iter().zip(&at_ms).map(|(&s, &t)| (s as usize, t)).collect();
    // the end of the word being said: where the next one starts, or the end of the text after the last
    let reached = match marks.iter().rposition(|&(_, t)| t <= clip_ms) {
        None => 0,
        Some(i) => marks.get(i + 1).map_or(chars.len(), |&(at, _)| at),
    }
    .min(chars.len());
    let from = reached.saturating_sub(CAPTION_BEHIND);
    let to = (from + CAPTION_SHOWN).min(chars.len());
    let said: String = chars[from..reached].iter().collect();
    let coming: String = chars[reached..to.max(reached)].iter().collect();
    DeskCaption { said, coming }
}

/// How many turns at the microphone he speaks in with its hint up before he knows it.
const MIC_TURNS_ENOUGH: u32 = 3;

/// Whether the hint where his words will show is still due, after `turns` turns spoken with it up.
#[uniffi::export]
pub fn mic_hint_due(turns: u32) -> bool {
    turns < MIC_TURNS_ENOUGH
}

/// Not used for this long, the speaker counts as not used, in seconds.
const SPEAKER_FORGOTTEN_S: u64 = 30 * 24 * 3600;

/// Whether the speaker's hint is due: he has not had the speaker on lately, and it has not been shown since he
/// last did. `used` and `hinted` are when he last had it on and when it was last shown, in seconds since 1970
/// (0 for never); `now` is now.
#[uniffi::export]
pub fn speaker_hint_due(used: u64, hinted: u64, now: u64) -> bool {
    let lately = used > 0 && now.saturating_sub(used) < SPEAKER_FORGOTTEN_S;
    !lately && hinted <= used
}

/// Whether this is the moment for the speaker's hint, by the chat: the newest line is an agent's, and answers a
/// message of his from this run of the app (`since`, milliseconds since 1970, when it began). The host shows it
/// once a run, while it is due ([`speaker_hint_due`]) and nothing is being said or read.
#[uniffi::export]
pub fn speaker_hint_now(feed: Vec<ChatMessage>, since: u64) -> bool {
    let Some(last) = feed.last().filter(|m| !m.his) else { return false };
    feed.iter().any(|m| m.his && m.at >= since && m.at <= last.at)
}
