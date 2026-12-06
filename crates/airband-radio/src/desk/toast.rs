//! A notification a desktop app shows itself ([`Desk::notices`]), made ready to show with the same buttons and
//! reply box as the phone's: the phone's come from the tower in the notification itself, a desktop's from the
//! chat it already holds. What a button does is then the phone's rule ([`notice_response`]).
use super::*;

/// A desktop's notification of a question, ready to show.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct DeskToast {
    /// What the notification keeps for when he acts on it: handed back to [`notice_response`] with the id of the
    /// button he used and what he typed.
    pub carry: String,
    /// Its buttons, in order, each with the id [`notice_response`] reads back: Allow and Deny for a request for
    /// leave (Deny alone when the notification cannot show all of the command), else the question's first answers.
    pub buttons: Vec<NoticeAnswer>,
    /// The box to answer in his own words. Nothing when the question is no longer in the chat: the notification
    /// then only opens the agent's chat.
    pub reply: Option<NoticeReply>,
}

/// The reply box of a notification: its id, the words in it before he types, and its button.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct NoticeReply {
    pub id: String,
    pub placeholder: String,
    pub button: String,
}

#[uniffi::export]
impl Desk {
    /// The notification for `notice`, made ready to show: what it carries and its buttons, from the question as
    /// the chat has it now.
    pub fn toast(&self, notice: DeskNotice) -> DeskToast {
        let state = self.shared.state.lock().unwrap();
        let Some((computer, m)) = state.message(&notice.question) else {
            return DeskToast { carry: notice_carry(NoticeCarry::Told { room: notice.room, agent: notice.agent }), buttons: Vec::new(), reply: None };
        };
        let buttons = if m.permission {
            let deny = NoticeAnswer { id: notice_deny_id(), title: label_words(ButtonWords::Deny) };
            // what is shown is its short form: allowing what he has not read whole is done in the app
            if m.long { vec![deny] } else { vec![NoticeAnswer { id: notice_allow_id(), title: label_words(ButtonWords::Allow) }, deny] }
        } else if m.multiple {
            // one tap would send one of the several he may mean: those are marked in the app, or said in words
            Vec::new()
        } else {
            notice_answers(m.options.clone())
        };
        let carry = NoticeCarry::Message {
            station: computer.id().to_string(),
            message: m.id.clone(),
            rev: computer.radio.followed_to(),
            room: notice.room,
            agent: notice.agent,
            options: if m.permission { Vec::new() } else { m.options.clone() },
            from: m.from.clone(),
            words: notice.body,
            tag: notice.question,
        };
        DeskToast { carry: notice_carry(carry), buttons, reply: Some(NoticeReply { id: notice_reply_id(), placeholder: "Message".into(), button: label_words(ButtonWords::Reply) }) }
    }
}
