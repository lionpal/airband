//! What a host asks of the desk about choices, and what is done when a computer can be reached.
use super::*;

/// How long the place a voice's sample is kept is given to send it.
const PREVIEW_WAIT: Duration = Duration::from_secs(20);

/// Have this device (`on`) keep a key, and see that it did: a key it could not keep is not taken for kept, and
/// the service is not chosen with nothing to call it with.
pub(super) fn keep(host: &dyn DeskHost, on: DeviceKind, provider: &str, key: &str) -> Result<(), RadioError> {
    let vault = host.vault();
    if let Err(why) = crate::vault::keep_key(&*vault, provider, Some(key)) {
        host.note(why.words(on), NoteLevel::Error);
    }
    match crate::vault::key(&*vault, provider) {
        Some(kept) if kept == key => Ok(()),
        _ => Err(told(format!("{} could not keep the key, so nothing was changed. Try again.", on.this_capital()))),
    }
}

/// What writes his summaries being sent to these computers, by one sender alone: his choosing, or a computer
/// being reached while the choice is owed. Each computer is sent it by one of them at a time, so the same choice
/// never goes to it twice at once, and a newer one never goes ahead of an older one still on its way. Let go when
/// dropped, after what came of it is kept, so the next sender sees that.
struct SendingReads<'a> {
    shared: &'a Shared,
    stations: Vec<StationId>,
}

impl<'a> SendingReads<'a> {
    /// These computers, once nothing else is sending to any of them. Blocks while something is.
    fn wait_for(shared: &'a Shared, stations: Vec<StationId>) -> SendingReads<'a> {
        let busy = |s: &State| s.telling.iter().any(|(k, c)| *k == IntentKind::Reads && stations.contains(c));
        let mut state = shared.state.wait_while(&shared.moved, shared.state.lock().unwrap(), |s| busy(s));
        state.telling.extend(stations.iter().map(|c| (IntentKind::Reads, c.clone())));
        SendingReads { shared, stations }
    }
    /// This computer, unless something is sending to it now.
    fn take(shared: &'a Shared, station: &StationId) -> Option<SendingReads<'a>> {
        let mut state = shared.state.lock().unwrap();
        if state.telling.iter().any(|(k, c)| *k == IntentKind::Reads && c == station) {
            return None;
        }
        state.telling.push((IntentKind::Reads, station.clone()));
        Some(SendingReads { shared, stations: vec![station.clone()] })
    }
}

impl Drop for SendingReads<'_> {
    fn drop(&mut self) {
        self.shared.state.lock().unwrap_or_else(|e| e.into_inner()).telling.retain(|(k, c)| !(*k == IntentKind::Reads && self.stations.contains(c)));
        self.shared.moved.notify_all();
    }
}

/// What the screens read of his choices, through [`Desk::view`] ([`crate::DeskSettings`]).
impl Desk {
    /// The jobs he chooses something for, in the order to ask about them.
    pub(crate) fn choice_jobs(&self) -> Vec<ChoiceJob> {
        vec![ChoiceJob::Reads, ChoiceJob::Ears, ChoiceJob::Voice]
    }

    /// Everything he can choose for a job, in the order to show it, each with how it stands. Cheap: nothing
    /// is asked of a network.
    pub(crate) fn choices(&self, job: ChoiceJob) -> Vec<Choice> {
        let paired: Vec<StationId> = self.shared.state.lock().unwrap().computers.iter().filter(|c| c.his()).map(|c| c.id()).collect();
        self.shared.chooser.choices(job, &*self.shared.host, &self.shared.senses, &paired)
    }

    /// What is chosen for a job, in a few words, for a row of a settings list.
    pub(crate) fn chosen_label(&self, job: ChoiceJob) -> String {
        let all = self.choices(job);
        let backup = all.iter().find(|c| c.backup).map(|c| c.short.clone());
        match all.into_iter().find(|c| c.chosen) {
            Some(c) if c.state == ChoiceState::Waiting => "Waiting for your computer".into(),
            Some(c) => match backup {
                // both by their short names, so the row keeps to one line
                Some(backup) => format!("{} \u{b7} backup {backup}", c.short),
                None => c.title,
            },
            // what listens and what speaks are this device's: with none chosen, it says so
            None if job != ChoiceJob::Reads => "Nothing chosen".into(),
            None => String::new(),
        }
    }

    /// What a first run asks once before it downloads anything: the models chosen for this phone that are not
    /// on it, with their size in all. Nothing when there are none.
    pub(crate) fn downloads_wanted(&self) -> Option<DownloadAsk> {
        let owed = self.shared.chooser.owed();
        if owed.is_empty() {
            return None;
        }
        let megabytes = crate::models::megabytes(owed.iter().map(|(_, m)| crate::models::owed(&self.shared.chooser.dir, m)).sum());
        let what: Vec<&str> = owed.iter().map(|(job, _)| if *job == ChoiceJob::Voice { "the voice" } else { "speech recognition" }).collect();
        Some(DownloadAsk { megabytes, title: format!("Download {}?", what.join(" and ")), button: format!("Download ({megabytes}\u{a0}MB)") })
    }

    /// The coding tools he uses, by id.
    pub(crate) fn tools(&self) -> Vec<String> {
        self.shared.chooser.tools()
    }

    /// Whose sign-in writes his summaries, among his coding tools: the one chosen, the ones he can pick from,
    /// and whether he is to be asked now (several can and none is chosen).
    pub(crate) fn summary_tool(&self) -> SummaryTool {
        let saved = self.shared.chooser.saved();
        SummaryTool { chosen: saved.summary_tool.clone(), can: saved.summary_tools(), ask: saved.summary_tool_wanted() }
    }
}

#[uniffi::export]
impl Desk {
    /// Choose `id` (one of [`Desk::choices`]) for a job. `key` is a key he has just typed for it; nothing uses
    /// the one already kept. `settings` is what else it is told. A service is tried with one real call before
    /// it is taken, and a model is fetched and made ready; with `later`, a model is only noted, to be fetched
    /// by [`Desk::finish_choices`] (a first run asks about everything before it downloads anything). Err says
    /// what is wrong. When no computer took it, what was chosen before still is; for his summaries, when some
    /// computers took it and others said no, it says which, and those that took it keep it. Blocks: call it
    /// off the main thread.
    pub fn choose_for(&self, job: ChoiceJob, id: String, key: Option<String>, settings: HashMap<String, String>, later: bool) -> Result<(), RadioError> {
        self.choose_typed(job, id, key, settings, later).map_err(|why| why.told())
    }

    /// Hear him with `id` (one of [`Desk::choices`] whose [`Choice::can_back_up`] is set) while the listening
    /// model he chose is not ready yet; nothing stops using a backup. Only listening has one, and it is never
    /// what he chose to listen with. Its key is the one kept already: nothing is asked for or tested here.
    pub fn choose_backup(&self, job: ChoiceJob, id: Option<String>) -> Result<(), RadioError> {
        if job != ChoiceJob::Ears {
            return Err(NotChosen::NotOffered.told());
        }
        let pick = match id {
            None => None,
            Some(id) => {
                let c = self.choices(job).into_iter().find(|c| c.id == id).ok_or(NotChosen::NotOffered.told())?;
                if !c.can_back_up && !c.backup {
                    return Err(match c.chosen {
                        true => told("That already listens."),
                        false if c.key && !c.has_key => NotChosen::NoKey { key_name: c.key_name }.told(),
                        false => NotChosen::NotOffered.told(),
                    });
                }
                Some(Pick { place: ChoicePlace::Service, id: c.provider, offer: c.offer, set: BTreeMap::new(), voice: String::new() })
            }
        };
        let chooser = &self.shared.chooser;
        let went = chooser.change(|s| s.ears_backup = pick);
        chooser.apply(&*self.shared.host, &self.shared.senses);
        self.shared.host.changed();
        went
    }

    /// A short clip of one of a voice model's voices, for him to hear before choosing it: fetched from where
    /// the model is kept (its [`crate::VoiceChoice::preview`]), so it works before the model is on the phone.
    /// Through the one way to the network, as everything the app fetches is. Blocks for one request.
    pub fn voice_preview(&self, preview: String) -> Result<Vec<u8>, RadioError> {
        const UNREACHED: &str = "The sample could not be fetched. Check the connection.";
        if airband_core::links::web(&preview).is_none() {
            return Err(told("That sample is not at an address that can be reached."));
        }
        let mut res = crate::net::Client::new(PREVIEW_WAIT).send(crate::net::Ask::get(&preview)).map_err(|_| told(UNREACHED))?;
        if res.status().as_u16() != 200 {
            return Err(told(format!("The sample could not be fetched ({}).", res.status().as_u16())));
        }
        res.body_mut().read_to_vec().map_err(|_| told(UNREACHED))
    }

    /// A sentence in the device's own voice as it is now set, for a "hear it" button. Blocks while it is made.
    pub fn own_voice_sample(&self) -> Result<crate::mouth::VoiceSample, RadioError> {
        let host = &self.shared.host;
        self.shared.senses.mouth.sample(&|engine, folder, job, input| host.run_model(engine.into(), folder.into(), job, input))
    }

    /// Speak in this one of the chosen voice's voices from now on (a `name` from its [`Choice::voices`]). For a
    /// model it takes effect at once; a service is tried with it first. Blocks.
    pub fn choose_voice(&self, name: String) -> Result<(), RadioError> {
        let chooser = &self.shared.chooser;
        let Some(pick) = chooser.saved().pick(ChoiceJob::Voice) else { return Err(told(crate::voice::nothing_chosen())) };
        match pick.place {
            ChoicePlace::Phone => {
                chooser.change(|s| {
                    if let Some(p) = s.voice.as_mut() {
                        p.voice = name;
                    }
                })?;
                chooser.apply(&*self.shared.host, &self.shared.senses);
                self.shared.host.changed();
                Ok(())
            }
            ChoicePlace::Service => {
                let mut set: HashMap<String, String> = pick.set.into_iter().collect();
                set.insert(crate::models::field::VOICE.name().into(), name);
                self.choose_for(ChoiceJob::Voice, service_id(&pick.id, &pick.offer), None, set, false)
            }
        }
    }

    /// The end of a first run: fetch and make ready each model he chose that is not on this device yet, the
    /// voice and then the listening. Err is the first thing that went wrong; what he chose stays chosen, and
    /// can be fetched again where he chooses. Blocks for as long as the downloads take.
    pub fn finish_choices(&self) -> Result<(), RadioError> {
        let chooser = &self.shared.chooser;
        let host = &*self.shared.host;
        let todo: Vec<(ChoiceJob, Arc<Model>)> = [ChoiceJob::Voice, ChoiceJob::Ears].into_iter().filter_map(|job| Some((job, chooser.model(&chooser.saved().pick(job).filter(|p| p.place == ChoicePlace::Phone)?.id)?))).collect();
        // each is on its way from now, the second waiting its turn: the microphone opens meanwhile, and what he
        // says is kept to be heard once the listening model is ready
        for (job, m) in todo.iter().filter(|(_, m)| !crate::models::current(&chooser.dir, m)) {
            chooser.work(*job, &m.kind, String::new(), true);
        }
        chooser.apply(host, &self.shared.senses);
        host.changed();
        let mut went = Ok(());
        for (job, m) in &todo {
            if went.is_ok() {
                went = chooser.make_ready(*job, m, host);
            }
            chooser.rest(*job);
        }
        chooser.apply(host, &self.shared.senses);
        host.changed();
        crate::desk::hear_held_back(&self.shared);
        went
    }

    /// Get ready the models chosen for this phone that are here and not ready on this build of the system,
    /// shown as being got ready while it happens. Blocks until each has been tried: for the host to call from
    /// work the system lets it do in the background, so it can finish while the app is away.
    pub fn prepare_models(&self) {
        let chooser = &self.shared.chooser;
        let todo = chooser.queue_chosen();
        self.shared.host.changed();
        chooser.prepare_chosen(todo, &*self.shared.host, &self.shared.senses);
        crate::desk::hear_held_back(&self.shared);
    }

    /// Whether a model chosen for this phone is not ready on this build of the system: the host asks for
    /// time in the background to get it ready ([`Desk::prepare_models`]).
    pub fn models_unprepared(&self) -> bool {
        !self.shared.chooser.unprepared().is_empty()
    }

    /// He picked the coding tool whose sign-in writes his summaries. Nothing changes for one that is not his or
    /// cannot.
    pub fn set_summary_tool(&self, tool: String) {
        let mut took = false;
        if let Err(e) = self.shared.chooser.change(|s| took = s.summaries_by(tool)) {
            self.shared.host.note(e.to_string(), NoteLevel::Error);
        }
        if took {
            self.shared.host.changed();
        }
    }

    /// He uses these coding tools. What can write his summaries follows from them.
    /// Ids the catalogue does not have are left out; with none left, nothing changes, so one always stays.
    pub fn set_tools(&self, tools: Vec<String>) {
        let known: Vec<String> = tools.into_iter().filter(|t| airband_core::catalog::current().tools.iter().any(|k| k.id == *t)).collect();
        if !known.is_empty() {
            if let Err(e) = self.shared.chooser.change(|s| s.use_tools(known)) {
                self.shared.host.note(e.to_string(), NoteLevel::Error);
            }
            self.shared.host.changed();
        }
    }

}

/// What one computer does with what is to write his summaries, given what it said it can read with: sent the
/// choice, with a key only where it has none of its own, unless `still` says the choice has changed since. When
/// it takes it, its own account comes back, with what it reads now as it took it.
fn send_reads(wanted: &ReadsWanted, phone_key: Option<&str>, radio: &Radio, mut offered: ReadsOffered, still: impl Fn() -> bool) -> Option<Reach<ReadsOffered>> {
    let body = match wanted.body_for(phone_key, &offered) {
        Ok(body) => body,
        Err(why) => return Some(Reach::Skipped(why)),
    };
    // a choice he made while it was being asked goes in its own round: this older one is not sent
    if !still() {
        return None;
    }
    Some(Reach::of(radio.set_reads(&body)).map(|()| {
        // it tried it with a real call before it said yes: that is what it reads with now, and it works
        offered.now = Some(airband_core::radio::OfferName { provider: wanted.id.clone(), offer: wanted.offer.clone() });
        offered.failed = None;
        offered
    }))
}

/// A computer can be reached, on its connection `epoch`: what waits to write his summaries is sent to it if it
/// is owed it, and the main computer's word on what it can read with is kept. It is asked what it can read with
/// once. One that could not say is asked again later: nothing is decided about it from what it did not say.
/// Blocks: called on a thread of its own, when it is reached and on each round while it is owed the choice.
pub(crate) fn tell_reads(shared: &Shared, station: &StationId, epoch: u64, ask_offered: bool) {
    let chooser = &shared.chooser;
    // something else is sending it there now (he is choosing): what that sends is newer, and is kept when done
    let Some(_sending) = SendingReads::take(shared, station) else { return };
    let (radio, is_main) = {
        let mut state = shared.state.lock().unwrap();
        let is_main = state.main().is_some_and(|s| s.id() == *station);
        let Some(computer) = state.live(station, epoch) else { return };
        (computer.radio.clone(), is_main)
    };
    let owed = chooser.saved().reads.filter(|i| i.owed(station));
    if owed.is_none() && !ask_offered {
        return;
    }
    // what the main computer said can read is taken only if nothing newer was kept while this was asked
    let asked_at = chooser.saved().offered;
    let asked = radio.reads_offered();
    if let Ok(offered) = &asked
        && let Err(e) = chooser.change(|s| s.heard_from(station, offered))
    {
        shared.host.note(e.said(), NoteLevel::Error);
    }
    let offered = match (owed, asked) {
        (Some(intent), Ok(offered)) => {
            let phone_key = kept_key(&*shared.host, &intent.wanted.id);
            let still = || chooser.saved().reads.is_some_and(|i| i.rev == intent.rev);
            let Some(reach) = send_reads(&intent.wanted, phone_key.as_deref(), &radio, offered.clone(), still) else { return };
            // what changes is the choice that was sent: one he made meanwhile is left as it is
            let kept = chooser.change(|s| {
                if let Some(now) = s.reads.as_mut().filter(|i| i.rev == intent.rev) {
                    now.record(station, &reach);
                }
            });
            if let Err(e) = kept {
                shared.host.note(e.said(), NoteLevel::Error);
            }
            match reach {
                Reach::Done(after) => after,
                _ => offered,
            }
        }
        (Some(intent), Err(e)) => {
            let reach: Reach<ReadsOffered> = Reach::of(Err(e));
            let kept = chooser.change(|s| {
                if let Some(now) = s.reads.as_mut().filter(|i| i.rev == intent.rev) {
                    now.record(station, &reach);
                }
            });
            if let Err(e) = kept {
                shared.host.note(e.said(), NoteLevel::Error);
            }
            return;
        }
        (None, Ok(offered)) => offered,
        // it could not say: nothing is decided from that, and it is asked again when it is reached
        (None, Err(_)) => return,
    };
    // what can write summaries, and what does now, as the main computer says: another computer's word on it
    // does not stand in for the main one's, and a computer no longer the main one, or on a connection since
    // replaced, is not taken at its word
    let still_main = || {
        let mut state = shared.state.lock().unwrap();
        state.main().is_some_and(|s| s.id() == *station) && state.live(station, epoch).is_some()
    };
    if is_main
        && still_main()
        && let Err(e) = chooser.change(|s| {
            if s.offered == asked_at {
                s.offered = Some(offered);
            }
        })
    {
        shared.host.note(e.said(), NoteLevel::Error);
    }
    shared.host.changed();
}

/// What a first run asks before it downloads what runs on this phone ([`Desk::downloads_wanted`]).
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct DownloadAsk {
    /// Their size in all.
    pub megabytes: u32,
    /// The question.
    pub title: String,
    /// The button that says yes, with the size.
    pub button: String,
}

/// Whose sign-in writes his summaries, among his coding tools ([`Desk::summary_tool`]).
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct SummaryTool {
    /// The coding tool chosen, by id.
    pub chosen: Option<String>,
    /// His coding tools whose sign-in can, by id.
    pub can: Vec<String>,
    /// He is to be asked which, now.
    pub ask: bool,
}

/// Why what he chose was not taken.
#[derive(Debug)]
pub(crate) enum NotChosen {
    /// It is not one of the choices offered here.
    NotOffered,
    /// This device cannot run it, and why, as its card says.
    CannotRun { why: String },
    /// It takes a key and none was given or kept: what the key is called.
    NoKey { key_name: String },
    /// Its row says no way to test a key.
    KeyUntestable,
    /// The key was tested and did not pass: the service's name, and what came of the test.
    Key { service: String, outcome: airband_core::providers::KeyCheck },
    /// Something else, already in words for him.
    Other(RadioError),
}

impl From<RadioError> for NotChosen {
    fn from(why: RadioError) -> NotChosen {
        NotChosen::Other(why)
    }
}

impl NotChosen {
    /// As it is told to him.
    fn told(self) -> RadioError {
        match self {
            NotChosen::NotOffered => told("That is not offered here."),
            NotChosen::CannotRun { why } => told(why),
            NotChosen::NoKey { key_name } => told(format!("Enter your {key_name}.")),
            NotChosen::KeyUntestable => told("This version of airband cannot test that key."),
            NotChosen::Key { service, outcome } => told(outcome.said(&service).unwrap_or_default()),
            NotChosen::Other(why) => why,
        }
    }
}

impl Desk {
    /// [`Desk::choose_for`], with why it was not taken as what it is.
    pub(crate) fn choose_typed(&self, job: ChoiceJob, id: String, key: Option<String>, settings: HashMap<String, String>, later: bool) -> Result<(), NotChosen> {
        let chooser = &self.shared.chooser;
        let host = &*self.shared.host;
        let choice = self.choices(job).into_iter().find(|c| c.id == id).ok_or(NotChosen::NotOffered)?;
        if let ChoiceState::CannotRun { why } = &choice.state {
            return Err(NotChosen::CannotRun { why: why.clone() });
        }
        let key = key.map(|k| k.trim().to_string()).filter(|k| !k.is_empty());
        let set: BTreeMap<String, String> = settings.into_iter().map(|(k, v)| (k, v.trim().to_string())).filter(|(_, v)| !v.is_empty()).collect();
        let done = |r: Result<(), NotChosen>| {
            chooser.rest(job);
            if r.is_ok() {
                chooser.apply(host, &self.shared.senses);
            }
            host.changed();
            r
        };
        // a key is kept under its provider's id, whichever of the provider's offers it was given for
        let (provider, offer) = (choice.provider.clone(), choice.offer.clone());
        // the key he gave now, else the one kept for that provider
        let the_key = || key.clone().or_else(|| kept_key(host, &provider)).unwrap_or_default();
        // A service that takes a key is asked, by this device, whether it takes this one: the request its row
        // names, which costs nothing. A key that does not pass is not kept and goes nowhere else.
        // A summary service whose key his computer keeps: that key is the computer's own, and the phone has none
        // to test or send.
        let kept_there = job == ChoiceJob::Reads && key.is_none() && kept_key(host, &provider).is_none() && choice.has_key;
        let row = airband_core::providers::provider(&provider).filter(|p| p.key && choice.place == ChoicePlace::Service && !kept_there);
        if let Some(p) = &row {
            let with = crate::services::service_of(&provider, &offer, &the_key(), set.clone().into_iter().collect());
            if with.key.is_empty() {
                return done(Err(NotChosen::NoKey { key_name: p.key_name.clone() }));
            }
            chooser.work(job, &id, "Testing the key", false);
            host.changed();
            let Some(check) = p.check.as_ref() else { return done(Err(NotChosen::KeyUntestable)) };
            let outcome = (self.shared.key_test)(check, &with.key, &with.settings(job.job()));
            if outcome.trouble().is_some() {
                return done(Err(NotChosen::Key { service: p.name.clone(), outcome }));
            }
            if outcome == (airband_core::providers::KeyCheck::Good { paid: true }) {
                host.note(crate::keys::charged(p), NoteLevel::Info);
            }
        }
        if job == ChoiceJob::Reads {
            if let Some(key) = &key
                && let Err(why) = keep(host, self.shared.chooser.kind(), &provider, key) {
                    return done(Err(why.into()));
                }
            let wanted = ReadsWanted { id: provider.clone(), offer: offer.clone(), set: set.clone(), his: true };
            let phone_key = kept_key(host, &provider);
            let (online, everyone, main) = {
                let state = self.shared.state.lock().unwrap();
                let online = state.computers.iter().filter(|s| s.online && s.his()).map(|s| (s.id(), s.radio.clone())).collect::<Vec<_>>();
                (online, state.computers.iter().filter(|s| s.his()).map(|s| s.id()).collect::<Vec<_>>(), state.main().map(|s| s.id()))
            };
            if !online.is_empty() {
                chooser.work(job, &id, "Asking your computer to switch", false);
                host.changed();
            }
            // sent by this alone until what came of it is kept: a computer reached meanwhile is not sent it too
            let _sending = SendingReads::wait_for(&self.shared, online.iter().map(|(c, _)| c.clone()).collect());
            // every computer it can reach is asked at once, each with what it needs: a key only where it has none
            let per = fan_out(online, |radio| match radio.reads_offered() {
                // he is choosing now: nothing newer can be waiting
                Ok(offered) => send_reads(&wanted, phone_key.as_deref(), radio, offered, || true).unwrap_or(Reach::Unreachable),
                Err(e) => Reach::of(Err(e)),
            });
            // every computer it reached said no: nothing changed anywhere, and he is told why
            if !per.is_empty() && per.values().all(|r| r.why_not().is_some()) {
                let why: Vec<String> = {
                    let state = self.shared.state.lock().unwrap();
                    per.iter().map(|(c, r)| if per.len() == 1 { r.why_not().unwrap_or_default() } else { format!("{}: {}", state.computer_name(c), r.why_not().unwrap_or_default()) }).collect()
                };
                // the host is told once the state is let go
                return done(Err(told(why.join(" ")).into()));
            }
            // what is offered and in use is the main computer's: the one he chose, or the only one
            let offered = main.and_then(|m| match per.get(&m) { Some(Reach::Done(o)) => Some(o.clone()), _ => None });
            // each computer's answer is kept: one that said no is shown with why and not asked again, one not
            // reached is sent it when it is, and the ones that took it keep it. It is kept after every computer
            // has it too, for a computer paired later.
            return done(chooser.change(|s| {
                per.iter().for_each(|(c, r)| if let Reach::Done(o) = r { s.heard_from(c, o) });
                let mut intent = Intent::after(s.reads.as_ref(), wanted.clone());
                everyone.iter().for_each(|c| intent.record(c, per.get(c).unwrap_or(&Reach::Unreachable)));
                s.reads = Some(intent);
                if offered.is_some() {
                    s.offered = offered;
                }
            }).map_err(NotChosen::from));
        }
        let pick = match choice.place {
            ChoicePlace::Service => {
                let with = crate::services::service_of(&provider, &offer, &the_key(), set.clone().into_iter().collect());
                // one with no key (a server of his own) has nothing to test but itself: one short real call
                if row.is_none() {
                    let tried = match job {
                        ChoiceJob::Voice => crate::mouth::check(&with).map_err(|why| why.said()),
                        _ => crate::ears::check(&with),
                    };
                    if let Err(why) = tried {
                        return done(Err(told(why).into()));
                    }
                }
                if let Some(key) = key
                    && let Err(why) = keep(host, self.shared.chooser.kind(), &provider, &key) {
                        return done(Err(why.into()));
                    }
                Pick { place: ChoicePlace::Service, id: provider, offer, set, voice: String::new() }
            }
            ChoicePlace::Phone => {
                let m = chooser.model(&id).ok_or_else(|| told("This app has no such model."))?;
                if !later
                    && let Err(why) = chooser.make_ready(job, &m, host) {
                        return done(Err(why.into()));
                    }
                // the same model again keeps the voice he had picked for it
                let before = chooser.saved().pick(job);
                Pick { place: ChoicePlace::Phone, voice: before.filter(|b| b.place == ChoicePlace::Phone && b.id == id).map(|b| b.voice).unwrap_or_default(), id, offer: String::new(), set: BTreeMap::new() }
            }
        };
        let went = done(chooser.change(|s| match job {
            ChoiceJob::Ears => {
                // what listens is never its own backup
                if s.ears_backup.as_ref().is_some_and(|b| b.place == pick.place && b.id == pick.id && b.offer == pick.offer) {
                    s.ears_backup = None;
                }
                s.ears = Some(pick);
            }
            _ => s.voice = Some(pick),
        }).map_err(NotChosen::from));
        if job == ChoiceJob::Ears {
            crate::desk::hear_held_back(&self.shared);
        }
        went
    }
}

/// What a device he adds is given of his choices here (`Carried`, in `desk/joining.rs`), and takes there.
impl Desk {
    /// What a device he adds from this one takes from it: the coding tools he uses, whose sign-in writes his
    /// summaries, and what writes them.
    pub(crate) fn choices_to_carry(&self) -> (Vec<String>, Option<String>, Option<ReadsWanted>) {
        let saved = self.shared.chooser.saved();
        (saved.tools.clone(), saved.summary_tool.clone(), saved.reads.as_ref().map(|i| i.wanted.clone()))
    }

    /// What the device that added this one had chosen, taken where this one has chosen nothing yet. What writes
    /// his summaries goes first: the coding tools after it would otherwise choose it afresh from themselves.
    pub(crate) fn take_carried_choices(&self, tools: Vec<String>, summary_tool: Option<String>, reads: Option<ReadsWanted>) {
        let known: Vec<String> = tools.into_iter().filter(|t| airband_core::catalog::current().tools.iter().any(|k| k.id == *t)).collect();
        let mut took = false;
        let kept = self.shared.chooser.change(|s| {
            if !s.tools.is_empty() || known.is_empty() {
                return;
            }
            took = true;
            if s.reads.is_none()
                && let Some(wanted) = reads
            {
                s.reads = Some(Intent::after(None, wanted));
            }
            s.use_tools(known);
            if let Some(tool) = summary_tool {
                s.summaries_by(tool);
            }
        });
        if let Err(e) = kept {
            self.shared.host.note(e.to_string(), NoteLevel::Error);
        }
        if took {
            self.shared.host.changed();
        }
    }
}
