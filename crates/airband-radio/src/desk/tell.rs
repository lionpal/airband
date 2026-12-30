//! What every computer is told about this device: where it can be woken, and which coding tools he uses. What
//! is wanted is kept with how each computer stands with it ([`intents`]), so one that says no or cannot be
//! reached changes nothing for the others.
use super::fanout::Reach;
use super::intents::{lines, Intent, Intents};
use super::*;
use airband_core::radio::PushTarget;
use airband_core::relay::PushService;

/// What the screens read of these, through [`Desk::view`] ([`crate::DeskSettings`]).
impl Desk {
    /// How the model that writes his summaries is told to write them: his own text, or the usual one in full
    /// until he changes it. For the box he edits it in. The rest of what that model is told is his computer's,
    /// and fixed.
    pub(crate) fn summary_brief(&self) -> String {
        let state = self.shared.state.lock().unwrap();
        airband_core::summary::how(state.intents.now.brief.as_ref().and_then(|i| i.wanted.0.as_deref())).to_string()
    }
}

#[uniffi::export]
impl Desk {

    /// Write his summaries this way from now on: `text` is the whole of how, in his words. Every computer is
    /// told, now and whenever one is reached. Err, in words for him, when it cannot be used.
    pub fn set_summary_brief(&self, text: String) -> Result<(), RadioError> {
        let his = airband_core::summary::checked(&text).map_err(|why| crate::choices::told(why.said()))?;
        self.want_brief(Some(his));
        Ok(())
    }

    /// Back to the usual text.
    pub fn reset_summary_brief(&self) {
        self.want_brief(None);
    }

    /// Where this device can be woken with a notification: the push service and the device's address there, as
    /// the system gave it. Every paired computer is told, now and whenever one is paired later. Call it each
    /// time the system gives the address; the same one again does nothing.
    pub fn set_push(&self, provider: PushService, token: String) {
        self.want(|i| i.want_push(PushTarget { provider, token }));
    }
}

impl Desk {
    /// Every computer is to write his summaries this way: kept, and sent to each that can be reached now.
    fn want_brief(&self, his: Option<String>) {
        self.want(|i| i.want_brief(his));
    }

    /// Something every computer is to be told about this device has changed (`change` says whether it did):
    /// it is kept, and whatever each computer reached now is owed is sent to it.
    pub(super) fn want(&self, change: impl FnOnce(&mut Intents) -> bool) {
        let (changed, save) = self.shared.state.lock().unwrap().intents.change(change);
        if let Some(lost) = save.write(self.shared.chooser.kind()) {
            self.shared.host.note(lost, NoteLevel::Error);
        }
        self.shared.host.changed();
        if !changed {
            return;
        }
        let shared = self.shared.clone();
        // only one already reached: one not reached yet (just paired, or the app just opened) is told once it is,
        // after its chat has been asked for, never before
        thread::spawn(move || {
            let connections: Vec<(StationId, u64, Arc<Radio>)> = shared.state.lock().unwrap().computers.iter().filter(|s| s.online).map(|s| (s.id(), s.epoch, s.radio.clone())).collect();
            for (station, epoch, radio) in &connections {
                tell_owed(&shared, radio, station, *epoch);
            }
        });
    }

    /// What the computers do not all have yet, for the view.
    pub(super) fn intents_view(&self, state: &State) -> Vec<DeskIntent> {
        let reads = self.shared.chooser.reads_intent();
        let kinds = [
            (IntentKind::Reads, reads.as_ref().map(|i| lines(i, state))),
            (IntentKind::Push, state.intents.now.push.as_ref().map(|i| lines(i, state))),
            (IntentKind::Tools, state.intents.now.tools.as_ref().map(|i| lines(i, state))),
            (IntentKind::Brief, state.intents.now.brief.as_ref().map(|i| lines(i, state))),
            (IntentKind::Peers, state.intents.now.peers.as_ref().map(|i| lines(i, state))),
            (IntentKind::PeersStart, state.intents.now.peers_start.as_ref().map(|i| lines(i, state))),
            (IntentKind::PeersMove, state.intents.now.peers_move.as_ref().map(|i| lines(i, state))),
            (IntentKind::ApproveAll, state.intents.now.approve_all.as_ref().map(|i| lines(i, state))),
            (IntentKind::YourCallAll, state.intents.now.your_call_all.as_ref().map(|i| lines(i, state))),
            (IntentKind::AutoSwitchAccounts, state.intents.now.auto_switch_accounts.as_ref().map(|i| lines(i, state))),
        ];
        kinds.into_iter().filter_map(|(kind, computers)| computers.filter(|c| !c.is_empty()).map(|computers| DeskIntent { kind, computers })).collect()
    }
}

/// Everything one computer is still owed of what every computer is to be told, sent now: for each computer
/// as it is reached, and again on each round while one is not taken.
pub(super) fn tell_owed(shared: &Arc<Shared>, radio: &Arc<Radio>, station: &StationId, epoch: u64) {
    tell_push(shared, radio, station, epoch);
    tell_tools(shared, radio, station, epoch);
    tell_brief(shared, radio, station, epoch);
    super::peers::tell_peers(shared, radio, station, epoch);
    tell_teams(shared, radio, station, epoch);
    super::clients::tell_me(shared, radio, station, epoch);
    super::new_agents::tell_defaults(shared, radio, station, epoch);
}

/// Tell one computer his choices about his teams, whole, if it has not taken them yet.
pub(super) fn tell_teams(shared: &Arc<Shared>, radio: &Arc<Radio>, station: &StationId, epoch: u64) {
    let Some((rev, choices)) = owed(shared, IntentKind::Teams, station, epoch, |i| &i.teams) else { return };
    let reach = Reach::of(radio.team_choices(&choices));
    settle(shared, IntentKind::Teams, station, rev, |i| &mut i.teams, &reach);
}

/// What `slot` wants, when that computer is still owed it on this connection and is not being sent it now: its
/// rev and what is wanted. Asking and marking it as being sent are one step, so two rounds never send it
/// twice; [`settle`] lets it go.
pub(super) fn owed<T: Clone>(shared: &Shared, kind: IntentKind, station: &StationId, epoch: u64, slot: fn(&Intents) -> &Option<Intent<T>>) -> Option<(u64, T)> {
    let mut state = shared.state.lock().unwrap();
    // only a computer of his is told about this device
    if !state.live(station, epoch)?.his() {
        return None;
    }
    if state.telling.iter().any(|(k, s)| *k == kind && s == station) {
        return None;
    }
    let owed = slot(&state.intents.now).as_ref().filter(|i| i.owed(station)).map(|i| (i.rev, i.wanted.clone()))?;
    state.telling.push((kind, station.clone()));
    Some(owed)
}

/// Keep what that computer did with `rev` of what `slot` wants, and let it be sent again. An answer to an
/// older one changes nothing.
pub(super) fn settle<T, R>(shared: &Shared, kind: IntentKind, station: &StationId, rev: u64, slot: fn(&mut Intents) -> &mut Option<Intent<T>>, reach: &Reach<R>) {
    let save = {
        let mut state = shared.state.lock().unwrap();
        state.telling.retain(|(k, s)| !(*k == kind && s == station));
        state.intents.change(|i| if let Some(now) = slot(i).as_mut().filter(|n| n.rev == rev) { now.record(station, reach) }).1
    };
    if let Some(lost) = save.write(shared.chooser.kind()) {
        shared.host.note(lost, NoteLevel::Error);
    }
}

/// Tell one computer where this device can be woken, if it has not taken it yet.
pub(super) fn tell_push(shared: &Arc<Shared>, radio: &Arc<Radio>, station: &StationId, epoch: u64) {
    let Some((rev, target)) = owed(shared, IntentKind::Push, station, epoch, |i| &i.push) else { return };
    let reach = Reach::of(radio.push_target(target.provider, &target.token));
    settle(shared, IntentKind::Push, station, rev, |i| &mut i.push, &reach);
}

/// Tell one computer which coding tools he uses, if it has not taken them yet: a new agent he asks for without
/// naming a tool is started with the one he uses most.
pub(super) fn tell_tools(shared: &Arc<Shared>, radio: &Arc<Radio>, station: &StationId, epoch: u64) {
    let tools = shared.chooser.tools();
    let lost = {
        let mut state = shared.state.lock().unwrap();
        let same = state.intents.now.tools.as_ref().is_some_and(|i| i.wanted == tools);
        (!same).then(|| state.intents.change(|i| i.want_tools(tools)).1)
    };
    if let Some(lost) = lost.and_then(|s| s.write(shared.chooser.kind())) {
        shared.host.note(lost, NoteLevel::Error);
    }
    let Some((rev, tools)) = owed(shared, IntentKind::Tools, station, epoch, |i| &i.tools) else { return };
    let reach = Reach::of(radio.uses_tools(&tools));
    settle(shared, IntentKind::Tools, station, rev, |i| &mut i.tools, &reach);
}

/// Tell one computer how his summaries are to be written, if it has not taken it yet.
pub(super) fn tell_brief(shared: &Arc<Shared>, radio: &Arc<Radio>, station: &StationId, epoch: u64) {
    let Some((rev, brief)) = owed(shared, IntentKind::Brief, station, epoch, |i| &i.brief) else { return };
    let reach = Reach::of(radio.summary_brief(brief.0));
    settle(shared, IntentKind::Brief, station, rev, |i| &mut i.brief, &reach);
}
