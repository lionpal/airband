//! Where his next words go, as the place he types and talks says it: the message he picked to answer, or the
//! agent he is looking at, and the words the box and the line above the buttons show for it. The desk keeps the
//! message he picked ([`Desk::pick`]) and lets go of it when it is answered, sent to or no longer in view.
use super::*;

/// The place he types and talks, as it stands: who his words go to and what it says of that.
#[derive(Debug, Clone, PartialEq, Eq, Default, uniffi::Record)]
pub struct DeskComposer {
    /// The message he picked to answer, by id: what he sends or says next answers it. Nothing when he picked none.
    pub picked: Option<String>,
    /// The agent his words go to, by id, when that is settled: the one that wrote the message he picked, or the
    /// one he is looking at. A message he picked says who even when that is nobody: then nothing.
    pub agent: Option<String>,
    /// What the one his words go to is called now, when that is settled.
    pub to: Option<String>,
    /// What the box he types in says while it is empty: "reply to shop two", "message shop", "say anything".
    pub placeholder: String,
    /// The quiet line above the buttons, while the microphone is open or a message is picked: where his words go
    /// and what a tap does. Nothing otherwise; the line then shows what the radio is doing.
    pub line: Option<String>,
    /// Who his words go to is shown beside that line, with its badge.
    pub shows_to: bool,
    /// What the commands of the agent his words go to are called, for the way into their list: that agent's
    /// tool's word for them, or a word for any tool's.
    pub commands_title: String,
    /// What he pasted, to go with the next thing he says or types: its chip by the box. Nothing when he pasted
    /// nothing.
    pub pasted: Option<DeskPasted>,
    /// The clipboard holds text he has not pasted or put aside: the way to paste is shown, by the attach button.
    pub paste: bool,
    /// What a hint where his words will show says while the microphone is open and he has said nothing yet,
    /// when his words go to nobody in particular. Nothing when they are for someone already: a message he
    /// picked or answers, the agent he is looking at, or a picture's.
    pub hint: Option<DeskMicHint>,
    /// Who what he types goes to, for the send button: one agent (the writer of the message he picked, or the
    /// one he is looking at) or the team he is looking at. Nothing when that is nobody in particular: the button
    /// is the plain arrow.
    pub send_to: Option<DeskSendTo>,
    /// Words he said and then moved to the keyboard, made out: the app adds them to the box and says so
    /// ([`Desk::in_box`]). Nothing otherwise.
    pub into_box: Option<DeskIntoBox>,
    /// He moved what he was saying to the keyboard and its words are still being made out: they come to the
    /// box ([`DeskComposer::into_box`]) once they are.
    pub into_box_waiting: bool,
}

/// Words for the box he types in ([`DeskComposer::into_box`]).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct DeskIntoBox {
    /// The turn at the microphone they were said in: what [`Desk::in_box`] takes.
    pub turn: u64,
    pub text: String,
}

/// Who the send button says his words go to ([`DeskComposer::send_to`]).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct DeskSendTo {
    /// The agent's two characters; nothing for a team.
    pub badge: Option<String>,
    /// Its team's place in the host's list of team colours.
    pub colour: Option<u8>,
    /// What it is called, whole: for "Send to <name>".
    pub name: String,
    /// What it is called, cut to fit on the button.
    pub short: String,
}

/// The most characters of a name the send button shows; longer ones end in an ellipsis.
const SEND_TO_CHARS: usize = 12;

impl DeskSendTo {
    fn new(badge: Option<String>, colour: Option<u8>, name: &str) -> Self {
        let short = if name.chars().count() > SEND_TO_CHARS { format!("{}\u{2026}", name.chars().take(SEND_TO_CHARS - 1).collect::<String>().trim_end()) } else { name.to_string() };
        DeskSendTo { badge, colour, name: name.to_string(), short }
    }
}

/// The hint while he talks to nobody in particular ([`DeskComposer::hint`]).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct DeskMicHint {
    /// An agent's name to give as the example of naming one, as it is said and shown: the one active last in
    /// what he is looking at. Nothing when no agent is there to name: then what he says can start one.
    pub example: Option<String>,
}

#[uniffi::export]
impl Desk {
    /// He picked a message to answer (its id), or let go of the one he had picked (nothing). What he sends or says
    /// next answers it, unless he looks elsewhere first.
    pub fn pick(&self, message: Option<String>) {
        self.shared.state.lock().unwrap().picked = message.filter(|m| !m.is_empty());
        self.shared.host.changed();
    }
}

impl State {
    /// The message he picked, taken: his words are on their way to it.
    pub(super) fn take_picked(&mut self) -> Option<String> {
        self.picked.take()
    }
    /// He answered this message another way, or let it go: it is no longer the one he picked.
    pub(super) fn unpick(&mut self, message: &str) {
        if self.picked.as_deref() == Some(message) {
            self.picked = None;
        }
    }
}

/// The place he types and talks, from what he picked, what he is looking at and the microphone. `all` is every
/// message, `rooms` every team, `listed` the same teams as the list of agents orders them.
pub(super) fn composer(state: &State, all: &[ChatMessage], rooms: &[DeskRoom], listed: &[DeskRoom], agents: &[&ChatAgent]) -> DeskComposer {
    // a message he picked that is no longer in the chat is not picked
    let picked = state.picked.as_ref().and_then(|id| all.iter().find(|m| m.id == *id));
    let looking = state.focus.agent.as_ref().and_then(|id| agents.iter().find(|a| a.id == *id));
    let (agent, to) = match picked {
        // who said it, by what it is called now
        Some(m) => (m.agent.clone().filter(|a| !a.is_empty()), Some(m.from.clone())),
        None => (looking.map(|a| a.id.clone()), looking.map(|a| a.callsign.clone())),
    };
    let team = state.focus.room.as_ref().and_then(|r| rooms.iter().find(|x| x.id == *r));
    let placeholder = match (&to, picked) {
        (Some(to), Some(_)) => format!("reply to {to}"),
        (Some(to), None) => format!("message {to}"),
        (None, _) => match team {
            Some(room) => format!("message {}", room.name),
            None => "say anything".into(),
        },
    };
    // the send button: the agent, with its badge on its team's colour, or the team he is looking at
    let send_to = match (&agent, &to) {
        (Some(id), Some(name)) => {
            let found = rooms.iter().find_map(|r| r.members.iter().find(|m| m.id == *id).map(|m| (m.badge.clone(), r.colour)));
            let (badge, colour) = found.or_else(|| picked.filter(|m| !m.badge.is_empty()).map(|m| (m.badge.clone(), m.colour))).map_or((None, None), |(b, c)| (Some(b), c));
            Some(DeskSendTo::new(badge, colour, name))
        }
        (None, None) => team.map(|r| DeskSendTo::new(None, r.colour, &r.name)),
        // a message he picked whose writer is nobody in particular
        _ => None,
    };
    let shown = state.mic_shown();
    let open = shown == MicState::Open;
    let line = match (open, picked.is_some(), &to) {
        // the listening stopped and the microphone records on: he is shown it is, and that a tap ends it
        _ if state.recording.unheard && matches!(shown, MicState::Open | MicState::Reply) => Some("still recording \u{b7} tap to send".into()),
        (true, _, Some(to)) => Some(format!("to {to} \u{b7} tap to send")),
        (true, _, None) => Some("listening \u{b7} tap to send".into()),
        // a tap on the line lets go of the message he picked
        (false, true, Some(to)) => Some(format!("to {to} \u{b7} tap here to undo")),
        _ => None,
    };
    let commands_title = agent.as_ref().and_then(|id| agents.iter().find(|a| a.id == *id)).map_or_else(|| super::slash::title_for(None), |a| super::slash::title_for(Some(&a.harness)));
    // for someone already: what he picked, the agent he is looking at, or the turn he is taking (an answer, a
    // picture's agent)
    let aimed = picked.is_some() || looking.is_some() || (state.turn_aimed && shown != MicState::Shut);
    let hint = (!aimed).then(|| DeskMicHint { example: listed.iter().filter(|r| state.focus.room.as_ref().is_none_or(|x| r.id == *x)).flat_map(|r| r.members.first()).next().map(|m| m.callsign.clone()) });
    DeskComposer { picked: picked.map(|m| m.id.clone()), shows_to: (open || picked.is_some()) && to.is_some(), agent, to, placeholder, line, commands_title, pasted: state.pasted(), paste: state.paste_offered(), hint, send_to, into_box: state.into_box.as_ref().map(|b| DeskIntoBox { turn: b.turn, text: b.text.clone() }), into_box_waiting: state.to_keyboard.is_some() }
}
