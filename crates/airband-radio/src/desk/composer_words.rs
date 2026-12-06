//! What the place he types says around his words, the same in every app: the way to attach and to paste, the
//! tray, what he pasted, the question of who his words are for, his messages still on their way or not
//! delivered, the question before an agent is taken over, and trimming a video. The Mac's screens said these in
//! Swift; a desktop app of another kind needs the same words, so they are here, once.

/// The words around the box he types in.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ComposerWords {
    /// The button that attaches, and what it offers: his photos and videos, any file.
    pub attach: String,
    pub photo_or_video: String,
    pub file: String,
    /// Dragging files over the chat: let go and they are attached.
    pub drop_to_attach: String,
    /// The way to paste what he copied, what it does, and putting it aside until the clipboard changes.
    pub paste: String,
    pub paste_does: String,
    pub hide: String,
    /// What he pasted, on its chip, as a link or as text.
    pub link: String,
    pub pasted_text: String,
    /// Takes one thing off the tray, or what he pasted off its chip.
    pub remove: String,
    /// The send button, as it stands: nothing typed yet, on its way, and not sent (a click tries again).
    pub send: String,
    pub sending: String,
    pub not_sent: String,
    /// One thing in the tray: what it is, and how far it has got.
    pub photo: String,
    pub video: String,
    pub on_its_way: String,
    pub ready: String,
    pub did_not_send: String,
    /// One whose copy could not be made: a click tries again.
    pub try_again: String,
    /// A video in the tray: a click opens it to watch and keep only part of it.
    pub watch_and_trim: String,
    /// Why something he attached could not be made ready to send.
    pub not_smaller: String,
    pub unread: String,
    pub not_opened: String,
    /// His words could not be placed: the question, and letting them go to nobody.
    pub who_for: String,
    pub send_to_nobody: String,
    /// Under something of his not delivered.
    pub delete: String,
    pub copy: String,
    pub pick_agent: String,
    pub take_over_and_send: String,
    /// Under something of his still on its way: the relay keeps it for his computer, or how the tries go.
    pub waiting_for_computer: String,
    pub trying: String,
    /// What a line of his on its way, or not delivered, is read out as, before its words.
    pub on_its_way_label: String,
    pub not_delivered_label: String,
    /// Taking over an agent he started in a terminal: the button, while it is under way, what it means, and
    /// what it means when a message of his then goes to it.
    pub take_over: String,
    pub taking_over: String,
    pub take_over_means: String,
    pub take_over_and_send_means: String,
    pub cancel: String,
    /// One of his messages, held: copied, or sent to another agent.
    pub send_to_someone_else: String,
    /// Trimming a video: using what is kept, playing it, and the two ends.
    pub use_kept: String,
    pub play: String,
    pub pause: String,
    pub start: String,
    pub end: String,
}

/// The words around the box he types in.
#[uniffi::export]
pub fn composer_words() -> ComposerWords {
    ComposerWords {
        attach: "Attach".into(),
        photo_or_video: "Photo or video".into(),
        file: "File".into(),
        drop_to_attach: "Drop to attach".into(),
        paste: "Paste".into(),
        paste_does: "Adds what you copied to your next message".into(),
        hide: "Hide".into(),
        link: "Link".into(),
        pasted_text: "Pasted text".into(),
        remove: "Remove".into(),
        send: "Send".into(),
        sending: "Sending".into(),
        not_sent: "Not sent. Try again.".into(),
        photo: "Photo".into(),
        video: "Video".into(),
        on_its_way: "sending".into(),
        ready: "ready".into(),
        did_not_send: "did not send".into(),
        try_again: "Try again".into(),
        watch_and_trim: "Watch and trim".into(),
        not_smaller: "This video could not be made small enough to send.".into(),
        unread: "This could not be read.".into(),
        not_opened: "This could not be opened. Try again.".into(),
        who_for: "Who is this for?".into(),
        send_to_nobody: "Send it to nobody".into(),
        delete: "Delete".into(),
        copy: "Copy".into(),
        pick_agent: "Pick agent".into(),
        take_over_and_send: "Take over and send".into(),
        waiting_for_computer: "Waiting for your computer.".into(),
        trying: "Trying.".into(),
        on_its_way_label: "Sending".into(),
        not_delivered_label: "Not delivered".into(),
        take_over: "Take over".into(),
        taking_over: "Taking over\u{2026}".into(),
        take_over_means: "Its terminal session ends and airband carries on the same conversation.".into(),
        take_over_and_send_means: "Its terminal session ends and airband carries on the same conversation, then sends this.".into(),
        cancel: "Cancel".into(),
        send_to_someone_else: "Send to someone else".into(),
        use_kept: "Use".into(),
        play: "Play from the start of what is kept".into(),
        pause: "Pause".into(),
        start: "Start".into(),
        end: "End".into(),
    }
}

/// The question before an agent is taken over, naming it.
#[uniffi::export]
pub fn take_over_question(callsign: String) -> String {
    format!("Take over {callsign}?")
}

/// How the tries at sending something of his go, once they have gone on a while ([`super::DeskOutgoing::trying`]):
/// since when, as the host's clock says `since` (nothing when it is not known), then how the last try went.
#[uniffi::export]
pub fn trying_line(since: Option<String>, trying: String) -> String {
    let first = since.map_or_else(|| composer_words().trying, |at| format!("Trying since {at}."));
    format!("{first} {trying}")
}

/// What an agent in the list of `@` names is read out as: picking it sends his words to it.
#[uniffi::export]
pub fn mention_label(callsign: String) -> String {
    format!("Send to {callsign}")
}
