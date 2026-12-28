//! He opens the microphone himself: what he says is heard here and sent like anything he types. The desk owns
//! whether the microphone is open: a host opens and closes its audio only when [`Desk::talk`] says so, and
//! draws [`DeskView::mic`].
use super::*;

/// The microphone, as the screens draw it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, uniffi::Enum)]
pub enum MicState {
    /// Shut: a tap opens it.
    #[default]
    Shut,
    /// He opened it: everything he says is heard, through any pause, until he taps again, which sends it.
    Open,
    /// A call opened it for his reply to what was just read: a tap ends his reply.
    Reply,
    /// He closed it, and what he said is still being taken off it.
    Closing,
}

/// What came of a tap on the microphone ([`Desk::talk`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum MicTap {
    /// It is open now: the host starts capturing at once, so nothing he says while the listening gets ready is
    /// lost.
    Opened,
    /// It was open and is closed now: the host stops capturing, and what he said goes.
    Closed,
    /// Nothing changed, and the host does nothing. Anything he needs to know of why he has been told
    /// ([`DeskHost::note`]).
    Nothing,
}

/// His turn at the microphone, as the desk keeps it. Each turn he opens has a number of its own, so what an
/// earlier one reports late never changes a later one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Mic {
    #[default]
    Shut,
    /// Open, and he has not closed it.
    Open(u64),
    /// He closed it; what he said is still being taken off it.
    Closing(u64),
    /// Everything he said has been taken off it: a tap opens it again. The words may still be being heard.
    Taken(u64),
}

/// Whether the host's microphone is recording, as the core knows it: from the moment its `record_start` said
/// it opened until the core stopped it. There are two ways it is opened: for his own turn (his tap, a picked
/// message's Respond, a picture: all [`Desk::talk`]), and by a call, for his reply to what was just read. Each
/// is counted where the host's microphone is reached that way ([`DeskMic`], and the radio's host,
/// `station_host.rs`), so what the screens draw can never say it is shut while it records.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct Recording {
    /// For this turn of his.
    pub(super) turn: Option<u64>,
    /// For a call's reply.
    pub(super) reply: bool,
    /// The listening stopped before he did, and the microphone records on to his end: what he says is kept,
    /// and heard later ([`crate::Screen::hearing_stopped`]).
    pub(super) unheard: bool,
}

/// Words of a turn he moved to the keyboard, made out ([`State::into_box`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct IntoBox {
    pub(super) turn: u64,
    pub(super) text: String,
    /// Its recording: let go of only once the words are in the box.
    pub(super) take: Option<String>,
}

/// A voice turn he sent whose words are still being finalized by the listening engine before entering an outbox.
/// Shown inline in the target chat as a sending bubble (`sending: true`) under its `take` id, so the microphone
/// bar clears immediately and the chat transitions seamlessly into the outbox line under the same id.
#[derive(Debug, Clone)]
pub(crate) struct Finalizing {
    pub(super) turn: u64,
    pub(super) take: String,
    pub(super) at: u64,
    pub(super) text: String,
    pub(super) aim: crate::takes::Aim,
}

impl State {
    /// The microphone as the screens draw it, from whether the host's microphone is recording: open while it
    /// records for him, whatever became of the listening; closing only while the turn he just closed is still
    /// stopping its capture. Once everything he said is off the microphone ([`Mic::Taken`]), the button is shut
    /// and ready for a new turn while his previous message finishes transcribing inline in the chat.
    pub(super) fn mic_shown(&self) -> MicState {
        match (self.mic, self.recording.turn) {
            // he opened it: the host is recording, or starting to
            (Mic::Open(_), _) => MicState::Open,
            (_, _) if self.recording.reply => MicState::Reply,
            (Mic::Closing(n), Some(r)) if n == r => MicState::Closing,
            // recording for a turn already dealt with: drawn open, so he sees it and a tap stops it
            (_, Some(_)) => MicState::Open,
            (Mic::Closing(_), None) => MicState::Closing,
            (Mic::Taken(_) | Mic::Shut, None) => MicState::Shut,
        }
    }
}

/// He cancelled words of his that were heard and are on their way: wherever they wait short of his computer
/// (an outbox, or for files to arrive) they are taken back and never sent. Words already handed to a request
/// may still arrive.
fn take_back(shared: &Arc<Shared>, take: &str) {
    let (radios, leaving) = {
        let mut state = shared.state.lock().unwrap();
        let waiting = state.after_files.iter().find(|w| w.said.as_deref() == Some(take)).map(|w| w.id.clone());
        let leaving = waiting.and_then(|id| super::uploads::let_go(&mut state, &id)).map(|_| super::uploads::settled(&mut state)).unwrap_or_default();
        (state.computers.iter().map(|c| c.radio.clone()).collect::<Vec<_>>(), leaving)
    };
    super::uploads::go(shared, leaving);
    for radio in radios {
        radio.withdraw(take);
    }
    shared.host.changed();
}

impl Shared {
    /// The listening stopped before he did and the microphone records on to his end (`recording`), or that
    /// is over ([`crate::Screen::hearing_stopped`]).
    pub(super) fn hearing_stopped(&self, recording: bool) {
        self.state.lock().unwrap().recording.unheard = recording;
        self.host.changed();
    }
    /// The microphone stays shut: the listening model he chose is getting ready, and no backup can hear him
    /// meanwhile ([`DeskView::mic_opens`]).
    pub(crate) fn mic_waits(&self) -> bool {
        self.chooser.mic_readying().is_some() && !self.senses.ears.has_backup()
    }
    /// The turn he is in the middle of goes where he now points: the message he picked (answered), else the
    /// agent he looks at. Called when he picks a message or opens an agent's chat while he talks, so what he says
    /// goes to the one he named last, never to nobody because he went back to everyone's. The microphone stays as it is and nothing he said is
    /// let go. Nothing when no turn of his is open.
    pub(super) fn aim_turn_here(&self) {
        let (take, re, room, agent) = {
            let mut state = self.state.lock().unwrap();
            let Mic::Open(n) = state.mic else { return };
            let Some((_, take)) = state.turn_take.as_ref().filter(|(t, _)| *t == n) else { return };
            let take = take.clone();
            let aim = state.aim_picked();
            let (room, agent) = match (&aim.re, &aim.agent) {
                (None, None) => (state.focus.room.clone(), state.focus.agent.clone()),
                _ => (None, aim.agent),
            };
            state.turn_aimed = aim.re.is_some() || agent.is_some();
            (take, aim.re, room, agent)
        };
        // the takes' own lock, with the desk's let go: keeping them may tell the host something
        let takes = &self.senses.takes;
        let Some(was) = takes.aim(&take) else { return };
        takes.aim_at(&take, crate::takes::Aim { re, room, agent, began: was.began });
        self.host.changed();
    }
}

/// What he is told when he opens the microphone with no computer paired.
const NO_COMPUTER: &str = "Pair a computer first.";

/// The host's microphone as the desk opens it for his turn `n`: recording from when it says it opened, and
/// stopping it means all he said is off it, and a tap may open it again.
pub(super) struct DeskMic {
    pub(super) shared: Arc<Shared>,
    pub(super) n: u64,
}
impl crate::Microphone for DeskMic {
    fn record_start(&self, rate: u32) -> bool {
        let opened = self.shared.host.record_start(rate);
        if opened {
            self.shared.state.lock().unwrap().recording.turn = Some(self.n);
            self.shared.host.changed();
        }
        opened
    }
    fn record_read(&self) -> Vec<u8> {
        self.shared.host.record_read()
    }
    fn record_stop(&self) {
        // only a turn the host is not recording a later one for stops it: an earlier one finishing late leaves
        // the one he has open recording
        let later = self.shared.state.lock().unwrap().recording.turn.is_some_and(|n| n > self.n);
        if !later {
            self.shared.host.record_stop();
        }
        {
            let mut state = self.shared.state.lock().unwrap();
            if state.recording.turn == Some(self.n) {
                state.recording.turn = None;
            }
            match state.mic {
                Mic::Open(n) | Mic::Closing(n) if n == self.n => state.mic = Mic::Taken(n),
                _ => {}
            }
        }
        self.shared.host.changed();
    }
}

/// One turn he opened, until what he said has been dealt with. What he says is written to its take from the
/// moment the microphone opens, whoever comes to listen ([`crate::takes::Capture`]). Handed to a computer's
/// connection to be heard; when that connection is replaced or stopped before it came for the sound, the
/// desk hears it itself, from the first sample, and sends it as he aimed it.
struct Turn {
    shared: Arc<Shared>,
    n: u64,
    capture: Arc<crate::takes::Capture>,
    mic: Arc<dyn crate::Microphone>,
    /// What came of it has been dealt with.
    done: bool,
}

impl Turn {
    /// What the listening made of it: sent as he aimed it, or kept in the chat.
    fn finish(mut self, heard: Listened) {
        self.done = true;
        // as he aims it now: he may have picked someone else while he talked ([`Desk::address`])
        let aim = self.shared.senses.takes.aim(&self.capture.id).unwrap_or_else(|| self.capture.aim.clone());
        // Only clear live hearing if a newer voice turn has not already opened.
        let newer_open = matches!(self.shared.state.lock().unwrap().mic, Mic::Open(cur) if cur != self.n);
        if !newer_open {
            self.shared.host.hearing(String::new());
        }
        // he moved this turn to the keyboard: its words go into the box, and nowhere else
        let to_box = {
            let mut state = self.shared.state.lock().unwrap();
            let to_box = state.to_keyboard == Some(self.n);
            if to_box {
                state.to_keyboard = None;
            }
            to_box
        };
        if to_box && let Listened::Said { text, take } = heard {
            // he cancelled it as it was heard: nothing comes
            if !take.as_deref().is_some_and(|t| !self.shared.senses.takes.has(t)) {
                let mut state = self.shared.state.lock().unwrap();
                state.into_box = Some(IntoBox { turn: self.n, text, take });
                // what he answered is what he answers when he sends it from the box
                if aim.re.is_some() {
                    state.set_picked(aim.re);
                }
            }
            self.heard();
            return;
        }
        match heard {
            // under the id of its recording, which is kept until his computer has it, with what he pasted;
            // words that could go nowhere wait in the chat with their recording: nothing comes back
            Listened::Said { text, take } => {
                // he cancelled it as it was heard: its take is gone, and nothing goes
                if take.as_deref().is_some_and(|t| !self.shared.senses.takes.has(t)) {
                    self.heard();
                    return;
                }
                let _kept = deliver_his(&self.shared, text, aim.re, aim.room, aim.agent, take.clone(), aim.began);
                // he cancelled it as it went into the outbox: it is taken back before it is tried
                if let Some(take) = take.filter(|t| !self.shared.senses.takes.has(t)) {
                    take_back(&self.shared, &take);
                }
            }
            // its recording waits in the chat, to be heard again: by itself once the listening service can be
            // reached, when that is all that was wrong
            Listened::Unheard { why, .. } => {
                if crate::ears::heard_when_back(&why) {
                    super::takes::hear_when_back(&self.shared);
                }
                self.shared.host.changed();
            }
            // he said nothing, or let it go
            Listened::Nothing => {}
            // why was said where it was found out (`ears.rs`): nothing chosen, what he chose could not, or
            // the microphone did not open
            Listened::Cannot => {}
        }
        self.heard();
    }
    /// What he said has been dealt with.
    fn heard(&self) {
        {
            let mut state = self.shared.state.lock().unwrap();
            state.finalizing.retain(|f| f.turn != self.n);
            if state.turn_hearing.as_ref().is_some_and(|(t, _)| *t == self.n) {
                state.turn_hearing = None;
            }
            match state.mic {
                // the microphone never opened, or what he said is all off it: nothing is left of the turn. One
                // still recording is drawn open from that, until it stops ([`State::mic_shown`])
                Mic::Taken(n) | Mic::Open(n) | Mic::Closing(n) if n == self.n => state.mic = Mic::Shut,
                _ => {}
            }
            state.let_go_of_named();
        }
        self.shared.host.changed();
    }
}

impl Drop for Turn {
    /// Let go of without being dealt with: the connection it was handed to was replaced or stopped before it
    /// came for the sound. The desk hears it here, from its first sample; nothing he said is let go.
    fn drop(&mut self) {
        if self.done || self.capture.taken() {
            if !self.done {
                self.heard();
            }
            return;
        }
        let here = Turn { shared: self.shared.clone(), n: self.n, capture: self.capture.clone(), mic: self.mic.clone(), done: false };
        self.done = true;
        thread::spawn(move || {
            let side = takes::Side { shared: here.shared.clone() };
            let heard = crate::ears::Ears::new(here.shared.senses.clone()).hear_captured(&side, &here.capture, &*here.mic);
            here.finish(heard);
        });
    }
}

#[uniffi::export]
impl Desk {
    /// The microphone button. Shut, it opens when something can listen and a computer is paired: what he says
    /// goes to the message `re` if he picked one; otherwise the tower works out who it is for, among the agents
    /// of `room` or all of them. Open, this tap closes it and what he said goes. A host starts or stops its
    /// audio by what this returns, and nothing else.
    pub fn talk(&self, re: Option<String>, room: Option<String>, agent: Option<String>) -> MicTap {
        // before the state is held: the chooser has locks of its own
        let waits = self.shared.mic_waits();
        let (radio, n, re, agent, began) = {
            let mut state = self.shared.state.lock().unwrap();
            match state.mic {
                Mic::Open(n) => {
                    state.mic = Mic::Closing(n);
                    let take = state.turn_take.as_ref().filter(|(t, _)| *t == n).map(|(_, id)| id.clone());
                    let text = state.turn_hearing.take().filter(|(t, _)| *t == n).map(|(_, s)| s.trim().to_string()).unwrap_or_default();
                    drop(state);
                    // Put the sent voice turn inline in the target chat right away while STT finalizes, so the
                    // bottom bar unlocks immediately and he can switch agents and start another message.
                    if let Some(take) = take
                        && let Some(aim) = self.shared.senses.takes.aim(&take)
                    {
                        let mut state = self.shared.state.lock().unwrap();
                        if state.to_keyboard != Some(n)
                            && state.cancelled_turn != Some(n)
                            && !state.finalizing.iter().any(|f| f.turn == n)
                        {
                            state.finalizing.push(Finalizing { turn: n, take, at: now_ms(), text, aim });
                        }
                    }
                    self.shared.host.hearing(String::new());
                    self.shared.host.changed();
                    return MicTap::Closed;
                }
                // closed already, and what he said is still being taken off it: nothing of it is let go
                Mic::Closing(_) => return MicTap::Closed,
                // the host's microphone is recording all the same: a call's reply, or a turn already dealt
                // with. This tap ends it, and opens nothing
                _ if matches!(state.mic_shown(), MicState::Open | MicState::Reply) => return MicTap::Closed,
                Mic::Shut | Mic::Taken(_) => {}
            }
            // the listening model is getting ready and nothing can hear him meanwhile: the button shows how far
            // ([`DeskView::mic_opens`]), and it stays shut
            if waits {
                return MicTap::Nothing;
            }
            if state.computers.is_empty() {
                drop(state);
                self.shared.host.note(NO_COMPUTER.into(), NoteLevel::Warning);
                return MicTap::Nothing;
            }
            // nothing is chosen to listen with, or what he chose cannot: he is told, and it stays shut
            if let Some(why) = self.shared.senses.ears.cannot() {
                drop(state);
                self.shared.host.note(why, NoteLevel::Warning);
                return MicTap::Nothing;
            }
            // the message he answers is answered when his words go (`deliver`), not when the microphone opens: he
            // may say nothing, or take it back. The one he picked is what he answers now, or once answered its
            // agent is whom he talks to; it stays picked
            let (re, agent) = match re {
                Some(re) => (Some(re), agent),
                None => {
                    let aim = state.aim_picked();
                    (aim.re, aim.agent.or(agent).or_else(|| state.named_agent()))
                }
            };
            // any computer can do the listening, one that is there first; where the words go is worked out when
            // he sends them, and what he says is kept until then
            let pick = files_at(&state).or_else(|| pick_station(&state, "", re.as_deref(), room.as_deref(), agent.as_deref()));
            let online = |id: &StationId| state.computer(id).is_some_and(|s| s.online);
            let pick = pick.clone().filter(online).or_else(|| state.computers.iter().find(|s| s.online).map(Computer::id)).or(pick).unwrap_or_else(|| state.computers[0].id());
            let Some(radio) = state.computer(&pick).map(|c| c.radio.clone()) else { return MicTap::Nothing };
            state.turns += 1;
            let n = state.turns;
            state.mic = Mic::Open(n);
            state.turn_hearing = None;
            state.turn_aimed = re.is_some() || agent.is_some();
            state.recording.unheard = false;
            // he begins now: the agent's message to him that is the newest now is the one, whatever comes while
            // he speaks
            (radio, n, re, agent, state.last_to_him())
        };
        self.shared.host.changed();
        // what he says is on the phone from its first sample, whenever the listening comes for it
        let aim = crate::takes::Aim { re, room, agent, began };
        let capture = Arc::new(self.shared.senses.takes.capture(aim));
        let cancelled = {
            let mut state = self.shared.state.lock().unwrap();
            state.turn_take = Some((n, capture.id.clone()));
            state.cancelled_turn.take() == Some(n)
        };
        // he cancelled it in the moment before its take was made
        if cancelled {
            self.shared.senses.takes.let_go_of(&capture.id);
        }
        let mic: Arc<dyn crate::Microphone> = Arc::new(DeskMic { shared: self.shared.clone(), n });
        {
            let (capture, mic, senses) = (capture.clone(), mic.clone(), self.shared.senses.clone());
            thread::spawn(move || capture.record(&senses.takes, &*mic));
        }
        let turn = Turn { shared: self.shared.clone(), n, capture: capture.clone(), mic: mic.clone(), done: false };
        radio.dictate(capture, mic, Box::new(move |heard| turn.finish(heard)));
        MicTap::Opened
    }
    /// The keyboard, while he talks: the microphone closes, and what he said goes into the box he types in
    /// rather than to anyone ([`DeskComposer::into_box`]), once it is made out; nothing of it is sent and its
    /// recording is kept until the app says the words are in the box ([`Desk::in_box`]). Closed already and
    /// still being made out, the words go to the box all the same. The host stops capturing on `Closed`, as for
    /// [`Desk::talk`].
    pub fn record_to_keyboard(&self) -> MicTap {
        let tap = {
            let mut state = self.shared.state.lock().unwrap();
            match state.mic {
                Mic::Open(n) => {
                    state.mic = Mic::Closing(n);
                    state.to_keyboard = Some(n);
                    state.finalizing.retain(|f| f.turn != n);
                    MicTap::Closed
                }
                Mic::Closing(n) | Mic::Taken(n) => {
                    state.to_keyboard = Some(n);
                    state.finalizing.retain(|f| f.turn != n);
                    MicTap::Closed
                }
                Mic::Shut => MicTap::Nothing,
            }
        };
        self.shared.host.changed();
        tap
    }
    /// The words of `turn` are in the box he types in ([`DeskComposer::into_box`]): their recording is let go
    /// of. What he sends from the box goes as anything he types.
    pub fn in_box(&self, turn: u64) {
        let take = {
            let mut state = self.shared.state.lock().unwrap();
            match state.into_box.take() {
                Some(b) if b.turn == turn => b.take,
                other => {
                    state.into_box = other;
                    return;
                }
            }
        };
        if let Some(take) = take {
            self.shared.senses.takes.discard(&take);
        }
        self.shared.host.changed();
    }
    /// He picked who he talks with while the conversation is on (in the car, from the list under the voice
    /// screen): one agent, or with none, everyone. He looks at them, and the turn he is in the middle of goes
    /// to them, answering `re` when it is set: the microphone stays as it is and nothing he said is let go.
    /// Picking again the one it already goes to keeps the message it answers. Words he has already sent are
    /// not moved.
    pub fn address(&self, agent: Option<String>, re: Option<String>) {
        let agent = agent.filter(|a| !a.is_empty());
        self.look(None, agent.clone());
        let take = {
            let state = self.shared.state.lock().unwrap();
            let Mic::Open(n) = state.mic else { return };
            let Some((_, take)) = state.turn_take.as_ref().filter(|(t, _)| *t == n) else { return };
            take.clone()
        };
        // the takes' own lock, with the desk's let go: keeping them may tell the host something
        let takes = &self.shared.senses.takes;
        let Some(was) = takes.aim(&take) else { return };
        let re = if re.is_none() && was.agent == agent { was.re } else { re };
        let aimed = re.is_some() || agent.is_some();
        takes.aim_at(&take, crate::takes::Aim { re, room: None, agent, began: was.began });
        self.shared.state.lock().unwrap().turn_aimed = aimed;
        self.shared.host.changed();
    }
    /// Answer an agent waiting on him, hands free: he looks at it, its question is read to him with the answers
    /// it offers, and then the microphone opens for his answer, in whatever words he uses. It stays shut when he
    /// left off the reading or looked elsewhere meanwhile. With no question open it opens at once, for that
    /// agent. Blocks while the question is read: call it off the main thread. What came of the microphone, as
    /// [`Desk::talk`].
    pub fn answer_aloud(&self, agent: String) -> MicTap {
        let found = {
            let state = self.shared.state.lock().unwrap();
            // he is talking already: that goes on
            if matches!(state.mic_shown(), MicState::Open | MicState::Reply) {
                return MicTap::Nothing;
            }
            let room = state.everyone().into_iter().find(|a| a.id == agent).map(|a| a.room.clone());
            let question = state.merged().iter().rev().find(|m| m.needs_you && m.agent.as_deref() == Some(agent.as_str()) && state.is_open(&m.id)).map(|m| m.id.clone());
            room.map(|room| (room, question))
        };
        let Some((room, question)) = found else {
            self.shared.host.note(crate::RadioError::gone("agent").said(), NoteLevel::Error);
            return MicTap::Nothing;
        };
        self.look(Some(room.clone()), Some(agent.clone()));
        if let Some(question) = &question {
            let Some(radio) = self.radio_of(question) else { return MicTap::Nothing };
            let read = radio.read_asked(question);
            let state = self.shared.state.lock().unwrap();
            if read != crate::radio::ReadOut::Heard || !state.is_open(question) || state.focus.agent.as_deref() != Some(agent.as_str()) {
                return MicTap::Nothing;
            }
        }
        self.talk(question, Some(room), Some(agent))
    }
    /// While he talks to a live listening service over a slow line: how many whole seconds of what he has said
    /// have not reached it yet, so his words on screen are catching up. Nothing when it is keeping up. All he
    /// says is recorded on the phone either way, and goes when the line lets it. Read it when told of a change.
    pub fn listening_behind(&self) -> Option<u32> {
        self.shared.state.lock().unwrap().behind
    }
    /// Why the microphone would be opened for nothing as things are, in words for him: nothing is chosen to
    /// listen with, or what he chose cannot be used. Nothing when something can listen.
    pub fn cannot_listen(&self) -> Option<String> {
        self.shared.senses.ears.cannot()
    }
    /// The phone is showing on a car's screen, or has stopped. In the car he hears what he would otherwise
    /// look at: that his computer has what he said.
    pub fn set_in_car(&self, car: bool) {
        self.shared.senses.car.store(car, std::sync::atomic::Ordering::SeqCst);
    }
    /// He took back what he was saying, whoever opened the microphone for it: he did, or a call did for his
    /// reply. The host closes the microphone next; nothing is sent, and its recording is deleted: he chose to
    /// let it go.
    ///
    /// His own turn is let go of whatever it has got to short of his computer having it: while he talks, after
    /// he closed it and before his words are made out, and once they are made out and waiting to go. Only that
    /// turn: words of an earlier turn still being heard are his and go.
    pub fn cancel_talk(&self) {
        let turn = {
            let mut state = self.shared.state.lock().unwrap();
            let n = match state.mic {
                Mic::Open(n) => {
                    state.mic = Mic::Closing(n);
                    Some(n)
                }
                Mic::Closing(n) | Mic::Taken(n) => Some(n),
                // a call listening for his reply: that reply
                Mic::Shut if state.recording.reply => None,
                // his turn was dealt with a moment before his cancel reached here: its words, if they still wait
                Mic::Shut => state.turn_take.as_ref().map(|(n, _)| *n),
            };
            if let Some(n) = n {
                state.finalizing.retain(|f| f.turn != n);
                if state.turn_hearing.as_ref().is_some_and(|(t, _)| *t == n) {
                    state.turn_hearing = None;
                }
            }
            n.map(|n| match &state.turn_take {
                Some((t, take)) if *t == n => Some(take.clone()),
                _ => {
                    state.cancelled_turn = Some(n);
                    None
                }
            })
        };
        match turn {
            Some(Some(take)) => {
                if self.shared.senses.takes.let_go_of(&take) {
                    take_back(&self.shared, &take);
                }
            }
            // its take is still being made: let go of as soon as it is
            Some(None) => {}
            None => self.shared.senses.takes.let_go_of_recording(),
        }
        self.shared.host.changed();
    }
}
