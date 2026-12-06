//! What the chat itself shows around the lines (everything but the box he types in), decided here so every app
//! draws it the same: which of his lines sit close under the one before, which short lines are cut all the same,
//! how a task between agents stands in words, the mark a kind of link is drawn with where the platform's symbols
//! are not Apple's, and the words of the chat's own buttons and lines.
use super::*;

/// How close in time two of his messages to the same agents are for the second to sit close under the first, with
/// who it went to said once: ten minutes, in milliseconds.
const TOGETHER_MS: u64 = 10 * 60 * 1000;
/// A line no model could shorten is cut to its first lines all the same once it is longer than this, in
/// characters, unless he opens it.
const UNSHORTENED_LONG: usize = 280;

/// His lines, by id, that follow another of his to the same agents within a few minutes: drawn close under it,
/// without saying again whom it is to. `feed` is the view's, oldest first.
#[uniffi::export]
pub fn feed_following(feed: Vec<ChatMessage>) -> Vec<String> {
    feed.windows(2)
        .filter(|w| {
            let (before, m) = (&w[0], &w[1]);
            before.his && m.his && !m.to.is_empty() && m.to == before.to && m.at >= before.at && m.at - before.at < TOGETHER_MS
        })
        .map(|w| w[1].id.clone())
        .collect()
}

/// A line that is cut to its first few lines although it is not `long`: no model could shorten it
/// ([`LineMark::Unjudged`]), so what came is all it wrote, and it runs past [`UNSHORTENED_LONG`]. The button beside
/// it opens the rest, which is already here.
#[uniffi::export]
pub fn feed_cut(message: ChatMessage) -> bool {
    !message.long && message.marks.contains(&LineMark::Unjudged) && message.text.chars().count() > UNSHORTENED_LONG
}

/// Where a task between agents on two of his computers stands, in a word, under the last message of a task that
/// has no answer ([`ThreadTurn::state`]).
#[uniffi::export]
pub fn peer_state_words(state: airband_core::radio::PeerState) -> String {
    use airband_core::radio::PeerState;
    match state {
        PeerState::Waiting => "Waiting",
        PeerState::Working => "Working",
        PeerState::Done => "Done",
        PeerState::Failed => "Failed",
        PeerState::Stopped => "Stopped",
        PeerState::TurnedDown => "Turned down",
    }
    .into()
}

/// The two agents of a conversation between his computers, as its page is titled: who asked first, then who was
/// asked. Nothing said yet: the page's own name.
#[uniffi::export]
pub fn thread_title(turns: Vec<ThreadTurn>) -> String {
    match turns.first() {
        Some(first) => format!("{} and {}", first.from.agent, first.to.agent),
        None => CONVERSATION.into(),
    }
}

/// Who wrote one message of that conversation, and to whom: each with its computer.
#[uniffi::export]
pub fn thread_turn_head(turn: ThreadTurn) -> String {
    format!("{} \u{b7} {} \u{2192} {} \u{b7} {}", turn.from.computer, turn.from.agent, turn.to.computer, turn.to.agent)
}

const CONVERSATION: &str = "Conversation";

/// The mark a kind of link is drawn with where the system's symbols are Segoe Fluent Icons' (Windows), for the
/// mark the catalogue names in Apple's set ([`ChatLink::symbol`]): one glyph, as text. Empty for a mark there is
/// none for, which is drawn without one. Every mark the catalogue names has one (tested).
#[uniffi::export]
pub fn link_glyph(symbol: String) -> String {
    match symbol.as_str() {
        // two branches coming together
        "arrow.triangle.pull" => "\u{E8AB}",
        // a page with words on it
        "doc.richtext" => "\u{E8A5}",
        _ => "",
    }
    .into()
}

/// What the chat's own buttons and lines say, as the phone's say them: each once, here.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FeedWords {
    /// No computer can be reached and the chat is empty: what to check, the command (drawn as one), and after it.
    pub check_online_before: String,
    pub status_command: String,
    pub check_online_after: String,
    pub try_again: String,
    /// The chat of everyone, with a computer paired and no agents: one line and the button that starts one.
    pub no_agents: String,
    pub new_agent: String,
    /// Opened from a notification while the chat catches up to the message.
    pub catching_up: String,
    /// All of a long reply could not be had: these words, then why.
    pub whole_failed: String,
    /// The buttons beside a line cut short: open it all, or back to the short form.
    pub show_everything: String,
    pub show_short: String,
    /// A line an agent wrote: a click on who said it shows only that agent; on a message between agents, the
    /// whole conversation.
    pub show_only_agent: String,
    pub see_conversation: String,
    /// The two small buttons in the corner of an open question.
    pub about_question: String,
    pub ignore_question: String,
    /// Answer it in his own words: by voice, or typed.
    pub respond: String,
    pub answer_by_voice: String,
    pub type_answer: String,
    /// A question that takes several answers: send the ones he marked.
    pub send: String,
    /// An answer from here would not count: why, in place of the answers ([`ChatMessage::answer_apart`]).
    pub answer_apart: String,
    /// A take-over under way.
    pub taking_over: String,
    /// Asking before an agent is taken over to answer it, or to send it what did not reach it.
    pub take_over_and_answer: String,
    pub take_over_answer_line: String,
    pub take_over_and_send: String,
    pub take_over_send_line: String,
    pub cancel: String,
    /// Holding a line: copy it, or send the same words to another agent.
    pub copy: String,
    pub send_to_someone_else: String,
    /// Before his line: who it went to.
    pub to: String,
    /// Something of his not delivered: let it go, or try again, or ask who it is for.
    pub delete: String,
    pub pick_agent: String,
    /// Something of his still on its way, once it has left the phone and his computer has not answered.
    pub waiting_for_computer: String,
    /// It has been tried for a while: these words, then the time it started ("Trying since 12:17."), when known.
    pub trying: String,
    pub trying_since: String,
    /// The conversation between agents: the page, why it could not be had, and the way to close it.
    pub conversation: String,
    pub conversation_failed: String,
    pub done: String,
    pub close: String,
    /// The live panel: a line came in under where he scrolled back to.
    pub new_lines: String,
    /// Back to everyone's chat from a team's or an agent's.
    pub all_teams: String,
    /// A picture or video opened full size: what it is, and the way between them.
    pub picture: String,
    pub video: String,
    pub previous: String,
    pub next: String,
    pub play: String,
    pub pause: String,
    /// A file an agent sent: what it is, and that a click opens it.
    pub file: String,
}

#[uniffi::export]
pub fn feed_words() -> FeedWords {
    FeedWords {
        check_online_before: "Check it\u{2019}s awake and online.\nThen run ".into(),
        status_command: "airband status".into(),
        check_online_after: " on it.".into(),
        try_again: "Try again".into(),
        no_agents: "Start an agent and talk to it hands-free.".into(),
        new_agent: "New agent".into(),
        catching_up: "Catching up".into(),
        whole_failed: "Couldn\u{2019}t load the full reply.".into(),
        show_everything: "Show everything it wrote".into(),
        show_short: "Show the short version".into(),
        show_only_agent: "Show only this agent.".into(),
        see_conversation: "See the whole conversation.".into(),
        about_question: "More about this question".into(),
        ignore_question: "Ignore this question".into(),
        respond: "Respond".into(),
        answer_by_voice: "Answer by voice".into(),
        type_answer: "Type an answer".into(),
        send: "Send".into(),
        answer_apart: "Answer this on your computer, or take it over and answer here.".into(),
        taking_over: "Taking over\u{2026}".into(),
        take_over_and_answer: "Take over and answer".into(),
        take_over_answer_line: "Its terminal session ends and airband carries on the same conversation, then gives it your answer.".into(),
        take_over_and_send: "Take over and send".into(),
        take_over_send_line: "Its terminal session ends and airband carries on the same conversation, then sends this.".into(),
        cancel: "Cancel".into(),
        copy: "Copy".into(),
        send_to_someone_else: "Send to someone else".into(),
        to: "to".into(),
        delete: "Delete".into(),
        pick_agent: "Pick agent".into(),
        waiting_for_computer: "Waiting for your computer.".into(),
        trying: "Trying.".into(),
        trying_since: "Trying since".into(),
        conversation: CONVERSATION.into(),
        conversation_failed: "Couldn\u{2019}t load this conversation.".into(),
        done: "Done".into(),
        close: "Close".into(),
        new_lines: "New".into(),
        all_teams: "All teams".into(),
        picture: "Picture".into(),
        video: "Video".into(),
        previous: "Previous".into(),
        next: "Next".into(),
        play: "Play".into(),
        pause: "Pause".into(),
        file: "File".into(),
    }
}

/// Asking before an agent is taken over: "Take over shop two?"
#[uniffi::export]
pub fn take_over_title(callsign: String) -> String {
    format!("Take over {callsign}?")
}

/// What a talk button in front of one agent's picture says: "tell shop two".
#[uniffi::export]
pub fn tell_words(callsign: String) -> String {
    format!("tell {callsign}")
}
