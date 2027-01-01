//! Where his next words go, as the place he types and talks says it: the message he picked to answer, or the
//! agent he is looking at, and the words the box and the line above the buttons show for it. The desk keeps the
//! message he picked ([`Desk::pick`]) after he sends, so he can send its agent several in a row: the first words
//! answer the message, the rest go to its agent. It lets go of it when he taps it off, picks another, looks
//! elsewhere, or its agent ends or is put away. It is kept in memory only: gone when the app is closed.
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
    /// Who what he types goes to, for the bubble above the box while he types ("to [badge] name"): one agent
    /// (the writer of the message he picked, or the one he is looking at) or the team he is looking at. Nothing
    /// when that is nobody in particular: no bubble.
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

/// Who his typed words go to ([`DeskComposer::send_to`]).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct DeskSendTo {
    /// The agent's two characters; nothing for a team.
    pub badge: Option<String>,
    /// Its team's place in the host's list of team colours.
    pub colour: Option<u8>,
    /// What it is called: "to <name>" above the box, "Send to <name>" for VoiceOver.
    pub name: String,
    /// What a tap on the bubble does, in words, when it does something: lets go of the message he picked.
    /// Nothing when he is looking at an agent or a team: there is nothing to undo.
    pub undo: Option<String>,
}

/// What a tap (a click on a Mac or a PC) on who his words go to does while a message is picked.
fn deselect(on: DeviceKind) -> String {
    format!("{} to deselect", on.tap())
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
    /// next answers it, and what he sends after that goes to its agent, until he lets go of it. A turn he is
    /// in the middle of answers it as well.
    pub fn pick(&self, message: Option<String>) {
        let message = message.filter(|m| !m.is_empty());
        let picked = message.is_some();
        self.shared.state.lock().unwrap().set_picked(message);
        // what he is saying now goes to it too; letting go of it leaves the words going where they went
        if picked {
            self.shared.aim_turn_here();
        }
        self.shared.host.changed();
    }
}

/// Where words go by the message he picked ([`State::aim_picked`]).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct PickedAim {
    /// The message they answer: the first words after the pick.
    pub re: Option<String>,
    /// The agent they go to, by id: the words after the first.
    pub agent: Option<String>,
}

impl State {
    /// Words of his are in the making: in the box he types in, or said into the open microphone.
    pub(super) fn composing(&self) -> bool {
        self.began.is_some() || self.mic_shown() == MicState::Open
    }
    /// The agent his words go to when no message is picked: the one he is looking at, else, while words are in
    /// the making, the last one he named. One answer for the card above the box ([`composer`]) and for where
    /// they go ([`Desk::send`], [`Desk::talk`]), so they never disagree.
    pub(super) fn named_agent(&self) -> Option<String> {
        self.focus.agent.clone().or_else(|| self.kept.clone().filter(|_| self.composing()))
    }
    /// He is about to look elsewhere: while words are in the making, the one they were going to is kept for
    /// them. With nothing in the making, nothing is kept.
    pub(super) fn keep_named(&mut self) {
        self.kept = if self.composing() { self.picked_agent().or_else(|| self.named_agent()) } else { None };
    }
    /// Nothing is in the making any more: nothing is kept for it.
    pub(super) fn let_go_of_named(&mut self) {
        if !self.composing() {
            self.kept = None;
        }
    }
    /// The message he picked, or none: not yet answered.
    pub(super) fn set_picked(&mut self, message: Option<String>) {
        self.picked = message;
        self.pick_used = false;
    }
    /// Where his words go by the message he picked, now that they are on their way: the first answer it, and those
    /// after go to its agent (the writer, for a line between agents on two computers). It stays picked. A message
    /// of nobody in particular is answered each time.
    pub(super) fn aim_picked(&mut self) -> PickedAim {
        let Some(id) = self.picked.clone() else { return PickedAim::default() };
        // one no longer in the chat, or whose agent ended or was put away, is not picked: as the composer shows it
        if !self.merged().iter().any(|m| m.id == id && agent_here(self, m)) {
            self.set_picked(None);
            return PickedAim::default();
        }
        if !self.pick_used {
            self.pick_used = true;
            return PickedAim { re: Some(id), agent: None };
        }
        match self.picked_agent() {
            Some(agent) => PickedAim { re: None, agent: Some(agent) },
            None => PickedAim { re: Some(id), agent: None },
        }
    }
    /// The agent the message he picked is from, by id, when it is anybody: resolved through [`State::picked_target`]
    /// so tapping a peer line inside an agent's chat stays with that agent, and tapping a managed worker outside its
    /// own chat routes to a direct-report participant or its lead.
    pub(super) fn picked_agent(&self) -> Option<String> {
        let id = self.picked.as_ref()?;
        let all = self.merged();
        let m = all.iter().find(|m| m.id == *id)?;
        self.picked_target(m)
    }
    /// Whether `id` is an active agent that reports directly to him (not archived, hidden, or reporting to a lead).
    pub(super) fn is_direct_report(&self, id: &str) -> bool {
        self.everyone().iter().any(|a| a.id == id && !a.archived && !a.hidden && a.reports_to.is_none())
    }
    /// Whether `id` is a managed worker reporting to another agent.
    pub(super) fn is_managed_worker(&self, id: &str) -> bool {
        self.everyone().iter().any(|a| a.id == id && a.reports_to.is_some())
    }
    /// The top-level direct-report lead at the head of a worker's `reports_to` chain, if one is live here.
    pub(super) fn top_lead(&self, worker_id: &str) -> Option<String> {
        let all = self.everyone();
        let mut current = all.iter().copied().find(|a| a.id == worker_id)?;
        let mut seen = HashSet::new();
        seen.insert(current.id.clone());
        while let Some(lead) = current.reports_to.as_deref() {
            let lead_trim = lead.trim();
            if lead_trim.is_empty() {
                return None;
            }
            let by_lead = self.leads.get(&lead_trim.to_lowercase());
            let matches = |a: &&ChatAgent| match (&a.defined_as, by_lead) {
                (Some(name), _) => name.trim().eq_ignore_ascii_case(lead_trim),
                (None, Some(id)) => a.id == *id,
                (None, None) => a.callsign.trim().eq_ignore_ascii_case(lead_trim)
                    || (!a.number.trim().is_empty() && a.number.trim().eq_ignore_ascii_case(lead_trim)),
            };
            // Prefer a live visible parent over an archived/hidden copy with the same name.
            let next = all
                .iter()
                .copied()
                .find(|a| !a.archived && !a.hidden && matches(a))
                .or_else(|| all.iter().copied().find(|a| matches(a)))?;
            if !seen.insert(next.id.clone()) {
                return None;
            }
            if next.reports_to.is_none() && !next.archived && !next.hidden {
                return Some(next.id.clone());
            }
            current = next;
        }
        None
    }
    /// Who words replying to `m` should address, shared by the composer pill and delivery routing so they never
    /// disagree:
    /// - Inside an agent's own chat, picking a peer message involving that agent replies to that agent (with the
    ///   peer message as context) instead of hijacking to the other side.
    /// - Outside a worker's own chat, picking a message from a managed worker targets a direct-report participant
    ///   on the message, or walks up `reports_to` to its top-level lead.
    pub(super) fn picked_target(&self, m: &ChatMessage) -> Option<String> {
        if let Some(p) = &m.peer {
            let writer = p.writer.clone().or_else(|| m.writer.agent.clone()).filter(|w| self.with_agent(w).is_some());
            let reader = m.reader.as_ref().and_then(|r| r.agent.clone()).filter(|r| self.with_agent(r).is_some());
            if let Some(focused) = self.focus.agent.as_deref()
                && self.with_agent(focused).is_some()
                && (writer.as_deref() == Some(focused) || reader.as_deref() == Some(focused) || p.agents.iter().any(|a| a == focused))
            {
                return Some(focused.to_string());
            }
            if let Some(w) = writer.as_ref().filter(|w| self.is_direct_report(w)) {
                return Some(w.clone());
            }
            if let Some(r) = reader.as_ref().filter(|r| self.is_direct_report(r)) {
                return Some(r.clone());
            }
            if let Some(w) = writer.as_deref()
                && let Some(lead) = self.top_lead(w)
            {
                return Some(lead);
            }
            if let Some(a) = p.agents.iter().find(|a| self.is_direct_report(a)) {
                return Some(a.clone());
            }
            if let Some(a) = m.agent.as_ref().filter(|a| !a.is_empty() && self.is_direct_report(a)) {
                return Some(a.clone());
            }
            return writer.or_else(|| m.agent.clone().filter(|a| !a.is_empty()));
        }
        let raw = m.agent.clone().filter(|a| !a.is_empty())?;
        if self.focus.agent.as_deref() == Some(raw.as_str()) {
            return Some(raw);
        }
        if self.is_managed_worker(&raw) {
            return self.top_lead(&raw).or(Some(raw));
        }
        Some(raw)
    }
    /// He answered this message another way (a button, his words to it) or let it go: it stays picked, and what
    /// he sends next goes to its agent.
    pub(super) fn answered_picked(&mut self, message: &str) {
        if self.picked.as_deref() == Some(message) {
            self.pick_used = true;
        }
    }
    /// The agent of the message he picked ended or was put away: it is no longer picked. Nothing changes while no
    /// computer is there to say.
    pub(super) fn keep_picked(&mut self) {
        let Some(id) = self.picked.clone() else { return };
        if !self.computers.iter().any(|s| s.online) {
            return;
        }
        let all = self.merged();
        let Some(m) = all.iter().find(|m| m.id == id) else { return };
        if !agent_here(self, m) {
            self.set_picked(None);
        }
    }
}

/// The agent a message is from is still among his agents, and not put away. A message of nobody in particular is
/// there all the same, and so is a line between agents on two computers: its agent may be on a computer this
/// phone does not have.
fn agent_here(state: &State, m: &ChatMessage) -> bool {
    m.peer.is_some() || m.agent.as_deref().filter(|a| !a.is_empty()).is_none_or(|a| state.everyone().iter().any(|x| x.id == a && !x.archived && !x.hidden))
}

/// The place he types and talks, from what he picked, what he is looking at and the microphone. `all` is every
/// message, `rooms` every team, `listed` the same teams as the list of agents orders them. `on` is the kind of
/// device it is drawn on: a phone's line says tap, a computer's click.
pub(super) fn composer(state: &State, all: &[ChatMessage], rooms: &[DeskRoom], listed: &[DeskRoom], agents: &[&ChatAgent], on: DeviceKind) -> DeskComposer {
    // a message he picked that is no longer in the chat, or whose agent ended or was put away, is not picked
    let picked = state.picked.as_ref().and_then(|id| all.iter().find(|m| m.id == *id)).filter(|m| agent_here(state, m));
    let everyone = state.everyone();
    let find_agent = |id: &str| agents.iter().copied().find(|a| a.id == id).or_else(|| everyone.iter().copied().find(|a| a.id == id));
    let named = state.named_agent();
    let looking = named.as_deref().and_then(find_agent);
    let (agent, to) = match picked {
        // who it goes to, by what it is called now: the same agent his words go to (`picked_agent`)
        Some(m) => {
            let id = state.picked_agent();
            let name = id.as_deref().and_then(find_agent).map(|a| a.callsign.clone());
            (id, name.or_else(|| Some(m.writer.name.clone()).filter(|n| !n.is_empty())).or_else(|| Some(m.from.clone())))
        }
        None => (looking.map(|a| a.id.clone()), looking.map(|a| a.callsign.clone())),
    };
    let team = state.focus.room.as_ref().and_then(|r| rooms.iter().find(|x| x.id == *r));
    let placeholder = match (&to, picked) {
        (Some(to), Some(_)) if !state.pick_used => format!("reply to {to}"),
        (Some(to), Some(_)) => format!("message {to}"),
        (Some(to), None) => format!("message {to}"),
        (None, _) => match team {
            Some(room) => format!("message {}", room.name),
            None => "say anything".into(),
        },
    };
    // above the box: the agent, with its badge on its team's colour, or the team he is looking at; a tap lets go
    // of a message he picked
    let undo = picked.map(|_| deselect(on));
    let send_to = match (&agent, &to) {
        (Some(id), Some(name)) => {
            let found = rooms
                .iter()
                .find_map(|r| r.members.iter().find(|m| m.id == *id).map(|m| (m.badge.clone(), r.colour)))
                .or_else(|| find_agent(id).filter(|a| !a.badge.is_empty()).map(|a| (a.badge.clone(), state.colour(&a.room))));
            let (badge, colour) = found.or_else(|| picked.filter(|m| !m.badge.is_empty()).map(|m| (m.badge.clone(), m.colour))).map_or((None, None), |(b, c)| (Some(b), c));
            Some(DeskSendTo { badge, colour, name: name.clone(), undo })
        }
        (None, None) => team.map(|r| DeskSendTo { badge: None, colour: r.colour, name: r.name.clone(), undo: None }),
        // a message he picked whose writer is nobody in particular
        _ => None,
    };
    let shown = state.mic_shown();
    let open = shown == MicState::Open;
    let line = match (open, picked.is_some(), &to) {
        // the listening stopped and the microphone records on: he is shown it is, and that a tap ends it
        _ if state.recording.unheard && matches!(shown, MicState::Open | MicState::Reply) => Some(format!("still recording \u{b7} {} to send", on.tap())),
        (true, _, Some(to)) => Some(format!("to {to} \u{b7} {} to send", on.tap())),
        (true, _, None) => Some(format!("listening \u{b7} {} to send", on.tap())),
        // a tap on the line lets go of the message he picked
        (false, true, Some(to)) => Some(format!("to {to} \u{b7} {}", deselect(on))),
        _ => None,
    };
    let commands_title = agent.as_deref().and_then(find_agent).map_or_else(|| super::slash::title_for(None), |a| super::slash::title_for(Some(&a.harness)));
    // for someone already: what he picked, the agent he is looking at, or the turn he is taking (an answer, a
    // picture's agent)
    let aimed = picked.is_some() || looking.is_some() || (state.turn_aimed && shown != MicState::Shut);
    let hint = (!aimed).then(|| DeskMicHint { example: listed.iter().filter(|r| state.focus.room.as_ref().is_none_or(|x| r.id == *x)).flat_map(|r| r.members.first()).next().map(|m| m.callsign.clone()) });
    DeskComposer { picked: picked.map(|m| m.id.clone()), shows_to: (open || picked.is_some()) && to.is_some(), agent, to, placeholder, line, commands_title, pasted: state.pasted(), paste: state.paste_offered(), hint, send_to, into_box: state.into_box.as_ref().map(|b| DeskIntoBox { turn: b.turn, text: b.text.clone() }), into_box_waiting: state.to_keyboard.is_some() }
}
