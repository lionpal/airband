//! What he said aloud and has not gone yet ([`crate::takes`]), as the chat shows it: play it, try it again, let
//! it go.
use super::*;
use crate::takes::Again;

#[uniffi::export]
impl Desk {
    /// The recording of something he said, as a WAV file to play: one shown in [`DeskView::takes`], or one of
    /// his messages with [`DeskOutgoing::recording`]. Nothing when it is no longer kept, or cannot be read.
    pub fn take_sound(&self, id: String) -> Option<Vec<u8>> {
        self.shared.senses.takes.sound(&id)
    }

    /// Try again something he said that did not go. Not heard: it is heard again from its recording, by what he
    /// has chosen to listen with now, then sent as he aimed it. Heard and not sent: its words are sent, and
    /// nothing listens again. Words already on their way are the outbox's to send again
    /// ([`Desk::send_again`]): nothing is done here. Returns at once; [`DeskView::takes`] shows how it goes.
    pub fn take_again(&self, id: String) {
        let waiting = self.shared.state.lock().unwrap().computers.iter().any(|s| s.radio.unsent().iter().any(|o| o.id == id));
        match self.shared.senses.takes.again(&id, waiting) {
            Again::Send { text, aim } => {
                let _kept = deliver(&self.shared, text, None, aim.re, aim.room, aim.agent, Some(id), None);
            }
            Again::Hear { aim } => {
                let shared = self.shared.clone();
                thread::spawn(move || hear_and_send(&shared, &id, aim));
            }
            Again::Nothing => {}
        }
        self.shared.host.changed();
    }

    /// Let go of something he said that did not go: its recording is deleted for good.
    pub fn discard_take(&self, id: String) {
        self.shared.senses.takes.discard(&id);
        self.shared.host.changed();
    }
}

/// Hear a take again from its recording, by what he has chosen to listen with now, and send what was heard as
/// he aimed it. Blocks while it is heard.
fn hear_and_send(shared: &Arc<Shared>, id: &str, aim: crate::takes::Aim) {
    let side = Side { shared: shared.clone() };
    let heard = crate::ears::Ears::new(shared.senses.clone()).hear_again(&side, id);
    match heard {
        Listened::Said { text, take } => {
            let _kept = deliver(shared, text, None, aim.re, aim.room, aim.agent, take, None);
        }
        Listened::Unheard { why, .. } if crate::ears::heard_when_back(&why) => hear_when_back(shared),
        Listened::Nothing | Listened::Cannot | Listened::Unheard { .. } => {}
    }
    shared.host.changed();
}

/// How long the first try waits to hear again what the listening service could not be reached for, and the
/// longest wait between tries after that.
const BACK_FIRST: Duration = Duration::from_secs(2);
const BACK_MOST: Duration = Duration::from_secs(60);

/// What he said that the listening service he chose could not be reached for, or whose line went
/// ([`crate::ears::heard_when_back`]): heard again by what he has chosen, a wait that grows between tries, until
/// none is left. Each is sent as he aimed it once heard. The chat shows each as it goes; he was told once, when
/// it was not heard, and is not told again on each try. Returns at once; one thread does this at a time.
pub(crate) fn hear_when_back(shared: &Arc<Shared>) {
    use std::sync::atomic::Ordering;
    if shared.senses.ears.retrying.swap(true, Ordering::SeqCst) {
        return;
    }
    let shared = shared.clone();
    thread::spawn(move || {
        let mut backoff = crate::retry::Backoff::new(BACK_FIRST, BACK_MOST);
        loop {
            let waiting = || shared.senses.takes.all().into_iter().filter(heard_by_itself).map(|t| t.id).collect::<Vec<_>>();
            if waiting().is_empty() {
                break;
            }
            thread::sleep(backoff.failed());
            for id in waiting() {
                if let Again::Hear { aim } = shared.senses.takes.again(&id, false) {
                    hear_and_send_quietly(&shared, &id, aim);
                }
            }
        }
        shared.senses.ears.retrying.store(false, Ordering::SeqCst);
        // one may have failed again just as this stopped looking
        if shared.senses.takes.all().iter().any(heard_by_itself) {
            hear_when_back(&shared);
        }
    });
}

/// A call's reply the listening service could not be reached for is heard once it can be, as a turn's is: the
/// call tells its ears ([`crate::ears::Ears::unheard`]), and they start [`hear_when_back`] on this desk.
pub(crate) fn when_back_on_calls(shared: &Arc<Shared>) {
    let back = Arc::downgrade(shared);
    // set once, as the desk is made: a second time keeps the first, which does the same
    let _first = shared.senses.ears.when_back.set(Box::new(move || {
        if let Some(shared) = back.upgrade() {
            hear_when_back(&shared);
        }
    }));
}

/// Whether a take is heard again by itself, over and over ([`hear_when_back`]): the listening service could not
/// be reached for it.
fn heard_by_itself(t: &crate::takes::Take) -> bool {
    matches!(&t.stage, crate::takes::Stage::Unheard { why } if crate::ears::heard_when_back(why))
}

/// What the app closed on while he was speaking, found when it opens: each heard once, quietly, by what he has
/// chosen, and sent as he aimed it (one found with no record of its aim goes as words picked for no one, which
/// his computer places). One the listening service could not be reached for is then heard once it can be
/// ([`hear_when_back`]); one that could not be heard for any other reason waits in the chat for him, as before.
/// Blocks while they are heard.
pub(crate) fn hear_cut_off(shared: &Arc<Shared>) {
    let cut: Vec<String> = shared.senses.takes.all().into_iter().filter(|t| matches!(t.stage, crate::takes::Stage::Unheard { why: crate::takes::Unheard::Interrupted })).map(|t| t.id).collect();
    for id in cut {
        if let Again::Hear { aim } = shared.senses.takes.again(&id, false) {
            hear_and_send_quietly(shared, &id, aim);
        }
    }
}

/// [`hear_and_send`], telling him nothing: the chat shows how it goes.
fn hear_and_send_quietly(shared: &Arc<Shared>, id: &str, aim: crate::takes::Aim) {
    let quiet = Quiet { shared: shared.clone() };
    let heard = crate::ears::Ears::new(shared.senses.clone()).hear_again(&quiet, id);
    if let Listened::Said { text, take } = heard {
        let _kept = deliver(shared, text, None, aim.re, aim.room, aim.agent, take, None);
    }
    shared.host.changed();
}

/// Hearing a take again by itself, with nothing told him: the desk's host's engines, and no screen.
struct Quiet {
    shared: Arc<Shared>,
}
impl Microphone for Quiet {}
impl Speaker for Quiet {}
impl Screen for Quiet {
    fn told(&self, _: String) {}
    fn status(&self, _: RadioStatus) {}
    fn outbox(&self, _: Vec<Outgoing>, _: Option<String>) {}
    fn hearing(&self, _: String) {}
    fn unplaced(&self, _: Outgoing, _: Option<String>, _: Vec<String>) {}
}
impl Engine for Quiet {
    fn run_model(&self, engine: String, folder: String, job: ChoiceJob, input: Vec<u8>) -> Option<Vec<u8>> {
        self.shared.host.run_model(engine, folder, job, input)
    }
    fn hear_meanwhile(&self, engine: String, folder: String, input: Vec<u8>) -> Option<Vec<u8>> {
        self.shared.host.hear_meanwhile(engine, folder, input)
    }
}
impl Typed for Quiet {}

/// The listening model he chose is ready: what he said while it was getting ready (kept, and not heard, for
/// that reason alone) is heard now by it, one after another, and sent as he aimed it. Nothing while what
/// listens is anything else, or not ready. Blocks while they are heard.
pub(crate) fn hear_held_back(shared: &Arc<Shared>) {
    use crate::takes::{Stage, Unheard};
    if !matches!(shared.senses.ears.using(), Some(crate::ears::Own::Model(held)) if held.ready()) {
        return;
    }
    for take in shared.senses.takes.all() {
        if !matches!(take.stage, Stage::Unheard { why: Unheard::NotReady { .. } }) {
            continue;
        }
        if let Again::Hear { aim } = shared.senses.takes.again(&take.id, false) {
            hear_and_send(shared, &take.id, aim);
        }
    }
}

/// What hearing a take again is done for: the desk's host, for running a model and telling him. It is not the
/// microphone and not a call: no computer's turn is taken, and nothing is shown as he speaks.
pub(super) struct Side {
    pub(super) shared: Arc<Shared>,
}

// the recording is read in its place ([`crate::takes::Replay`], [`crate::takes::Tape`])
impl Microphone for Side {}
impl Speaker for Side {}
impl Screen for Side {
    fn told(&self, text: String) {
        self.shared.host.note(text);
        self.shared.host.changed();
    }
    fn status(&self, _: RadioStatus) {}
    fn outbox(&self, _: Vec<Outgoing>, _: Option<String>) {}
    fn hearing(&self, _: String) {}
    fn unplaced(&self, _: Outgoing, _: Option<String>, _: Vec<String>) {}
}
impl Engine for Side {
    fn run_model(&self, engine: String, folder: String, job: ChoiceJob, input: Vec<u8>) -> Option<Vec<u8>> {
        self.shared.host.run_model(engine, folder, job, input)
    }
    fn hear_meanwhile(&self, engine: String, folder: String, input: Vec<u8>) -> Option<Vec<u8>> {
        self.shared.host.hear_meanwhile(engine, folder, input)
    }
}
impl Typed for Side {}
