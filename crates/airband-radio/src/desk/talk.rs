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
    /// What he said has been dealt with: shut once the radio says it is no longer listening.
    Heard(u64),
}

impl State {
    /// The microphone as the screens draw it: his own turn, or else a call listening for his reply.
    pub(super) fn mic_shown(&self) -> MicState {
        match self.mic {
            Mic::Open(_) => MicState::Open,
            Mic::Closing(_) | Mic::Taken(_) | Mic::Heard(_) => MicState::Closing,
            Mic::Shut if self.listening => MicState::Reply,
            Mic::Shut => MicState::Shut,
        }
    }
    /// The host's microphone was stopped by the core: all he said is off it, and a tap may open it again.
    pub(super) fn mic_stopped(&mut self) {
        if let Mic::Open(n) | Mic::Closing(n) = self.mic {
            self.mic = Mic::Taken(n);
        }
    }
    /// What the radio is doing now, as it is shown: the end of listening ends a turn that has been dealt with.
    pub(super) fn mic_status(&mut self, status: &RadioStatus) {
        self.listening = matches!(status, RadioStatus::Listening);
        if !self.listening && matches!(self.mic, Mic::Heard(_)) {
            self.mic = Mic::Shut;
        }
    }
}

/// What he is told when he opens the microphone with no computer paired.
const NO_COMPUTER: &str = "Pair a computer first.";

/// The host's microphone as the desk opens it for his own turn: stopping it means all he said is off it, and
/// a tap may open it again.
struct DeskMic {
    shared: Arc<Shared>,
}
impl crate::Microphone for DeskMic {
    fn record_start(&self, rate: u32) -> bool {
        self.shared.host.record_start(rate)
    }
    fn record_read(&self) -> Vec<u8> {
        self.shared.host.record_read()
    }
    fn record_stop(&self) {
        self.shared.host.record_stop();
        self.shared.state.lock().unwrap().mic_stopped();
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
        let aim = self.capture.aim.clone();
        self.shared.host.hearing(String::new());
        match heard {
            // under the id of its recording, which is kept until his computer has it, with what he pasted;
            // words that could go nowhere wait in the chat with their recording: nothing comes back
            Listened::Said { text, take } => {
                let _kept = deliver_his(&self.shared, text, aim.re, aim.room, aim.agent, take);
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
            match state.mic {
                Mic::Taken(n) if n == self.n => state.mic = if state.listening { Mic::Heard(n) } else { Mic::Shut },
                // the microphone never opened: nothing is left of the turn
                Mic::Open(n) | Mic::Closing(n) if n == self.n => state.mic = Mic::Shut,
                _ => {}
            }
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
        let (radio, n, re) = {
            let mut state = self.shared.state.lock().unwrap();
            match state.mic {
                Mic::Open(n) => {
                    state.mic = Mic::Closing(n);
                    drop(state);
                    self.shared.host.changed();
                    return MicTap::Closed;
                }
                // closed already, and what he said is still being taken off it: nothing of it is let go
                Mic::Closing(_) => return MicTap::Closed,
                // a call is listening for his reply: this tap ends it
                Mic::Shut if state.listening => return MicTap::Closed,
                Mic::Shut | Mic::Taken(_) | Mic::Heard(_) => {}
            }
            if state.computers.is_empty() {
                drop(state);
                self.shared.host.note(NO_COMPUTER.into());
                return MicTap::Nothing;
            }
            // nothing is chosen to listen with, or what he chose cannot: he is told, and it stays shut
            if let Some(why) = self.shared.senses.ears.cannot() {
                drop(state);
                self.shared.host.note(why);
                return MicTap::Nothing;
            }
            // the message he answers is answered when his words go (`deliver`), not when the microphone opens: he
            // may say nothing, or take it back. The one he picked is what he answers now, and no longer picked
            let re = re.or_else(|| state.take_picked());
            // any computer can do the listening, one that is there first; where the words go is worked out when
            // he sends them, and what he says is kept until then
            let pick = files_at(&state).or_else(|| pick_station(&state, "", re.as_deref(), room.as_deref(), agent.as_deref()));
            let online = |id: &StationId| state.computer(id).is_some_and(|s| s.online);
            let pick = pick.clone().filter(online).or_else(|| state.computers.iter().find(|s| s.online).map(Computer::id)).or(pick).unwrap_or_else(|| state.computers[0].id());
            let Some(radio) = state.computer(&pick).map(|c| c.radio.clone()) else { return MicTap::Nothing };
            state.turns += 1;
            let n = state.turns;
            state.mic = Mic::Open(n);
            (radio, n, re)
        };
        self.shared.host.changed();
        // what he says is on the phone from its first sample, whenever the listening comes for it
        let aim = crate::takes::Aim { re, room, agent };
        let capture = Arc::new(self.shared.senses.takes.capture(aim));
        let mic: Arc<dyn crate::Microphone> = Arc::new(DeskMic { shared: self.shared.clone() });
        {
            let (capture, mic, senses) = (capture.clone(), mic.clone(), self.shared.senses.clone());
            thread::spawn(move || capture.record(&senses.takes, &*mic));
        }
        let turn = Turn { shared: self.shared.clone(), n, capture: capture.clone(), mic: mic.clone(), done: false };
        radio.dictate(capture, mic, Box::new(move |heard| turn.finish(heard)));
        MicTap::Opened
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
            self.shared.host.note(crate::RadioError::gone("agent").said());
            return MicTap::Nothing;
        };
        self.look(Some(room.clone()), Some(agent.clone()));
        if let Some(question) = &question
            && let Some(radio) = self.radio_of(question)
        {
            let read = radio.read_asked(question);
            let still = self.shared.state.lock().unwrap().focus.agent.as_deref() == Some(agent.as_str());
            if read == crate::radio::ReadOut::Stopped || !still {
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
    pub fn cancel_talk(&self) {
        self.shared.senses.takes.let_go_of_recording();
        {
            let mut state = self.shared.state.lock().unwrap();
            if let Mic::Open(n) = state.mic {
                state.mic = Mic::Closing(n);
            }
        }
        self.shared.host.changed();
    }
}
