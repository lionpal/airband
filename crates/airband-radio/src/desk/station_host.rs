//! What one computer's radio is given as its host: the desk's host, with one computer speaking at a time.
use super::*;

/// On a call only one computer may have the floor: its transmission, his answer, its reply. The others wait,
/// so two never talk over each other or take his answer for theirs.
#[derive(Default)]
pub(super) struct Floor {
    /// The computer that has it, by its id.
    pub(super) holder: Mutex<Option<StationId>>,
    pub(super) freed: Condvar,
}
impl Floor {
    pub(super) fn take(&self, computer: &StationId) {
        let mut holder = self.holder.lock().unwrap();
        while holder.as_ref().is_some_and(|h| h != computer) {
            holder = self.freed.wait(holder).unwrap();
        }
        *holder = Some(computer.clone());
    }
    /// Give it up if `computer` has it. Returns whether `computer` may show its status: it has the floor or
    /// nobody does.
    pub(super) fn release(&self, computer: &StationId, give_up: bool) -> bool {
        let mut holder = self.holder.lock().unwrap();
        if give_up && holder.as_ref() == Some(computer) {
            *holder = None;
            self.freed.notify_all();
        }
        holder.as_ref().is_none_or(|h| h == computer)
    }
    /// Nobody has it: the call is over.
    pub(super) fn clear(&self) {
        *self.holder.lock().unwrap() = None;
        self.freed.notify_all();
    }
    /// The floor is let go when the computer holding it is one of these: its connection is being replaced.
    pub(super) fn clear_for(&self, computers: &[StationId]) {
        let mut holder = self.holder.lock().unwrap();
        if holder.as_ref().is_some_and(|h| computers.contains(h)) {
            *holder = None;
            self.freed.notify_all();
        }
    }
}
/// What one computer's radio calls back into: it knows which computer it is, and the desk does the rest.
pub(super) struct ComputerHost {
    pub(super) shared: Arc<Shared>,
    /// The computer, by its id.
    pub(super) station: StationId,
}
impl Microphone for ComputerHost {
    // A radio reaches the host's microphone this way only for a call's reply: his own turns are recorded
    // through the desk's ([`super::talk`]). Recording from when it says it opened until it is stopped.
    fn record_start(&self, rate: u32) -> bool {
        self.shared.floor.take(&self.station);
        let opened = self.shared.host.record_start(rate);
        if opened {
            self.shared.state.lock().unwrap().recording.reply = true;
            self.shared.host.changed();
        }
        opened
    }
    fn record_read(&self) -> Vec<u8> {
        self.shared.host.record_read()
    }
    fn record_stop(&self) {
        self.shared.host.record_stop();
        // all he said is off the microphone: a tap may open it again
        self.shared.state.lock().unwrap().recording.reply = false;
        self.shared.host.changed();
    }
}
impl Speaker for ComputerHost {
    fn play(&self, rate: u32, pcm: Vec<u8>, last: bool) -> Option<String> {
        self.shared.floor.take(&self.station);
        self.shared.host.play(rate, pcm, last)
    }
    fn words(&self, text: String, starts: Vec<u32>, at_ms: Vec<u32>) {
        // only the computer whose turn it is to speak says what is being said: another one's words wait with
        // its sound, or they would be shown over the voice of the one speaking
        self.shared.floor.take(&self.station);
        self.shared.host.words(text, starts, at_ms);
    }
}
impl Screen for ComputerHost {
    fn device_kind(&self) -> crate::engines::DeviceKind {
        self.shared.chooser.kind()
    }
    fn told(&self, text: String) {
        // what he chose stays chosen and now says why it did not work: the screens that show it are told too
        self.shared.host.note(text, NoteLevel::Error);
        self.shared.host.changed();
    }
    fn unplaced(&self, message: Outgoing, elsewhere: Option<String>, ask: Vec<String>) {
        {
            let mut state = self.shared.state.lock().unwrap();
            // it was not delivered here: it is not on its way to this computer's chat. It left the outbox every
            // connection of this computer shares, so an old connection's report of it still counts: dropping it
            // would lose the message
            let Some(s) = state.paired(&self.station) else { return };
            s.landing.retain(|(o, _)| o.id != message.id);
            // the tower read his words as for an agent another computer has: they go there, addressed to it
            let there = elsewhere.as_ref().filter(|c| state.with_agent(c).is_some_and(|s| s.id() != self.station)).cloned();
            match (there, elsewhere) {
                (Some(agent), Some(_)) => {
                    drop(state);
                    place(&self.shared, &self.station, message, agent);
                }
                (_, gone) => {
                    let all = matches!(&message.undelivered, Some(crate::NotDelivered::WhoFor { all: true, .. }));
                    state.asking = Some(Asking { message, guesses: gone.into_iter().chain(ask).collect(), all, at: self.station.clone() });
                }
            }
        }
        self.shared.host.changed();
    }
    fn status(&self, status: RadioStatus) {
        // idle or offline ends that computer's turn
        let ends = matches!(status, RadioStatus::Idle | RadioStatus::Offline);
        // what he said has gone, and took with it the files that were waiting: they leave the tray
        if matches!(status, RadioStatus::Idle) {
            let mut state = self.shared.state.lock().unwrap();
            if let Some(waiting) = state.computer(&self.station).map(|s| s.radio.armed())
                && state.files_went(&self.station, &waiting)
            {
                drop(state);
                self.shared.host.changed();
            }
        }
        // what the microphone is drawn as comes from whether it is recording, not from this
        if self.shared.floor.release(&self.station, ends) {
            self.shared.host.status(status);
        }
    }
    fn hearing(&self, text: String) {
        let (forward, updated_inline) = {
            let mut state = self.shared.state.lock().unwrap();
            match state.mic {
                Mic::Open(n) => {
                    state.turn_hearing = Some((n, text.clone()));
                    (true, false)
                }
                _ if state.recording.reply || state.to_keyboard.is_some() => (true, false),
                Mic::Closing(_) => {
                    let mut changed = false;
                    if !text.trim().is_empty()
                        && let Some(f) = state.finalizing.last_mut()
                        && f.text != text.trim()
                    {
                        f.text = text.trim().to_string();
                        changed = true;
                    }
                    (true, changed)
                }
                Mic::Taken(_) | Mic::Shut => {
                    let mut changed = false;
                    if !text.trim().is_empty()
                        && let Some(f) = state.finalizing.last_mut()
                        && f.text != text.trim()
                    {
                        f.text = text.trim().to_string();
                        changed = true;
                    }
                    (false, changed)
                }
            }
        };
        if forward {
            self.shared.host.hearing(text);
        }
        if updated_inline {
            self.shared.host.changed();
        }
    }
    fn hearing_stopped(&self, recording: bool) {
        self.shared.hearing_stopped(recording);
    }
    fn behind(&self, seconds: Option<u32>) {
        self.shared.state.lock().unwrap().behind = seconds;
        self.shared.host.changed();
    }
    fn launch_answer(&self, id: &str, reply: Result<&Reply, String>) {
        self.shared.state.lock().unwrap().new_agents.answered(id, reply);
        self.shared.moved.notify_all();
    }
    fn outbox(&self, _: Vec<Outgoing>, note: Option<crate::Note>) {
        self.shared.host.changed();
        if let Some(note) = note.filter(|n| !n.text.is_empty()) {
            self.shared.host.note(note.text, note.level);
        }
    }
    fn landed(&self, messages: Vec<Outgoing>) {
        if messages.is_empty() {
            return;
        }
        let mut state = self.shared.state.lock().unwrap();
        let Some(s) = state.paired(&self.station) else { return };
        let now = std::time::Instant::now();
        s.landing.retain(|(_, at)| at.elapsed() < super::LANDING);
        for o in messages {
            if o.undelivered.is_none()
                && !s.messages.iter().any(|m| m.id == o.id)
                && !s.landing.iter().any(|(have, _)| have.id == o.id)
            {
                s.landing.push((o, now));
            }
        }
    }
}
impl Engine for ComputerHost {
    fn run_model(&self, engine: String, folder: String, job: ChoiceJob, input: Vec<u8>) -> Option<Vec<u8>> {
        self.shared.host.run_model(engine, folder, job, input)
    }
}
impl Typed for ComputerHost {
    // a phone's own voice and recognition are never used
    fn speak(&self, _: String) {}
}
