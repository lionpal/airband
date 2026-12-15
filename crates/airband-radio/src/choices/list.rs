//! The one list for each job, made from what he chose and the state of things outside.
use super::*;
use crate::desk::Standing;

/// What a list is made from besides what he chose: the state of things outside, gathered once.
pub(super) struct Facts<'a> {
    /// The models this device can run.
    pub(super) models: Vec<Arc<Model>>,
    /// For a model's kind: is it on this device, and is that the version the catalogue names?
    pub(super) here: &'a dyn Fn(&Model) -> (bool, bool),
    /// For a model: how many bytes of the files this device runs it from are still to come, so an update says
    /// what it will download and not the whole model again.
    pub(super) owed: &'a dyn Fn(&Model) -> u64,
    /// For a model: the work this device does with it before first use is done, or there is none.
    pub(super) prepared: &'a dyn Fn(&Model) -> bool,
    /// Why this device could not get a model ready the last time it tried, if it could not.
    pub(super) unready: &'a dyn Fn(&Model) -> Option<String>,
    /// Is a key kept on this device for this provider?
    pub(super) has_key: &'a dyn Fn(&str) -> bool,
    /// Why what is chosen for this job did not work the last time, if it did not.
    pub(super) failed: Option<String>,
    pub(super) work: Option<(String, String, Option<f64>)>,
    /// The model being got ready for this job, and how far it has got.
    pub(super) readying: Option<(Arc<Model>, Readying)>,
    /// The computers paired now, by id.
    pub(super) paired: &'a [StationId],
    /// The model this job starts with, when this device cannot run it, and why.
    pub(super) cannot: Option<(Arc<Model>, crate::engines::CannotRun)>,
    /// The kind of device this is, as he is told it.
    pub(super) on: DeviceKind,
}

pub(super) fn megabytes(m: &Model) -> u32 {
    crate::models::megabytes(m.files.iter().map(|f| f.size).sum::<u64>())
}

/// The line under a model's name: where it runs, its download while it is not here, and, before he picks one
/// that the phone gets ready before first use, how long that takes the first time.
pub(crate) fn model_line(m: &Model, fetched: bool, prepared: bool, on: DeviceKind) -> String {
    let mut line = format!("Runs on {}", on.this());
    if !fetched {
        line += &format!(". {}\u{a0}MB download", megabytes(m));
    }
    if let Some(minutes) = crate::models::prepare_minutes(m).filter(|_| !prepared) {
        let time = if minutes == 1 { "a minute".to_string() } else { format!("{minutes} minutes") };
        line += &format!(". Takes up to {time} to get ready the first time");
    }
    line
}

/// The words of the button on the chosen card that gets it ready, for how it stands. The card shows the
/// model's name already: the button does not say it again.
pub(super) fn action(state: &ChoiceState) -> Option<String> {
    match state {
        ChoiceState::NeedsDownload { megabytes } => Some(format!("Download ({megabytes}\u{a0}MB)")),
        ChoiceState::Stale { megabytes } => Some(format!("Update ({megabytes}\u{a0}MB)")),
        ChoiceState::NotReady { .. } => Some("Try again".into()),
        _ => None,
    }
}

/// The line under a service's name: what it needs from him and what it costs.
pub(super) fn line(s: &Service, has_key: bool) -> String {
    if !s.key {
        return s.about.clone();
    }
    let needs = if has_key { format!("Using your {}", s.key_name) } else { format!("Enter your {}", s.key_name) };
    if s.price.is_empty() { needs } else { format!("{needs}. {}.", s.price) }
}

/// What a service is sent when it does this job, and who it is sent to.
fn sends(job: ChoiceJob, s: &Service) -> Option<String> {
    let what = match job {
        ChoiceJob::Reads => "your agents' messages",
        ChoiceJob::Ears => "the recording of what you say",
        ChoiceJob::Voice => "the words it reads aloud",
    };
    (!s.free).then(|| format!("Sends {what} to {}.", s.name))
}

/// What a service is called in a list: its provider and its offer together. Never taken apart again: a
/// choice carries both beside it.
pub(super) fn service_id(provider: &str, offer: &str) -> String {
    format!("{provider}/{offer}")
}

/// A model on the phone as a choice, `line` under its name: free, with no key, nothing sent anywhere, and
/// none of its voices, nothing it is getting ready, nothing he can do to it and nothing read again while he
/// talks until the list says so.
fn of_model(m: &Model, line: String, chosen: bool, state: ChoiceState) -> Choice {
    Choice {
        id: m.kind.clone(),
        place: ChoicePlace::Phone,
        license_url: crate::models::license_url(m),
        provider: m.kind.clone(),
        offer: String::new(),
        short: if m.short.is_empty() { m.name.clone() } else { m.short.clone() },
        title: m.name.clone(),
        line,
        sends: None,
        free: true,
        more: false,
        chosen,
        state,
        key: false,
        has_key: false,
        key_name: String::new(),
        keys_at: String::new(),
        asks: Vec::new(),
        voices: Vec::new(),
        voice: String::new(),
        readying: None,
        action: None,
        live: false,
        backup: false,
        can_back_up: false,
    }
}

/// The one list for a job.
pub(super) fn list(job: ChoiceJob, saved: &Saved, facts: &Facts) -> Vec<Choice> {
    let working = |id: &str| facts.work.as_ref().filter(|w| w.0 == id).map(|w| ChoiceState::Working { label: w.1.clone(), fraction: w.2 });
    let of_service = |s: Service, chosen: bool, has_key: bool, voice: String, state: ChoiceState| Choice {
        live: job == ChoiceJob::Ears && airband_core::providers::Use::of(&s.kind, &s.offer).offer(Job::Ears).is_some_and(|(_, o)| crate::ears::live(&o).is_some()),
        line: line(&s, has_key),
        sends: sends(job, &s),
        id: service_id(&s.kind, &s.offer),
        place: ChoicePlace::Service,
        provider: s.kind,
        offer: s.offer,
        short: s.provider_name,
        title: s.name,
        free: s.free,
        more: s.more,
        chosen,
        state,
        key: s.key,
        has_key,
        key_name: s.key_name,
        keys_at: s.keys_at,
        license_url: None,
        asks: s.asks,
        voices: s.voices,
        voice,
        readying: None,
        action: None,
        backup: false,
        can_back_up: false,
    };
    if job == ChoiceJob::Reads {
        // his computer's own list once it has said; until then, what this build knows a computer can use
        let (now, offers): (Option<OfferName>, Vec<(Service, bool)>) = match &saved.offered {
            Some(o) => (
                o.now.clone(),
                o.offers
                    .iter()
                    .map(|r| (Service::from(r), r.has_key))
                    .collect(),
            ),
            None => (None, crate::services::services(Job::Summary).into_iter().map(|s| (s, false)).collect()),
        };
        // what reads now could not, the last time his computer asked it: it stays chosen and says why
        let reads_failed = saved.offered.as_ref().and_then(|o| o.failed);
        let chosen = saved.reads.as_ref().map(|w| OfferName { provider: w.wanted.id.clone(), offer: w.wanted.offer.clone() }).or(now);
        // what uses the sign-in of a coding tool is offered to someone who uses that tool, those first; on a
        // device that was never told which he uses (no first run asks any more) every one is, and the one his
        // computer uses now always is
        let in_use = |s: &Service| chosen.as_ref().is_some_and(|c| c.provider == s.kind && c.offer == s.offer);
        let (mine, rest): (Vec<_>, Vec<_>) = offers
            .into_iter()
            .filter(|(s, _)| s.login.is_empty() || saved.tools.is_empty() || saved.tools.contains(&s.login) || in_use(s))
            .partition(|(s, _)| !s.login.is_empty());
        return mine
            .into_iter()
            .chain(rest)
            .map(|(s, there)| {
                let is = chosen.as_ref().is_some_and(|c| c.provider == s.kind && c.offer == s.offer);
                // he is asked for a key only when some paired computer has said it has none of its own
                let has_key = (facts.has_key)(&s.kind) || (there && !saved.key_wanted(facts.paired, &s.kind));
                let state = working(&service_id(&s.kind, &s.offer)).unwrap_or(match () {
                    // no computer has it yet: it waits, or every computer it was put to said no, and why
                    _ if is && let Some(w) = &saved.reads && w.standing(facts.paired) != Standing::Taken => match w.standing(facts.paired) {
                        Standing::Refused(why) => ChoiceState::Failed { why: why.join(" ") },
                        _ => ChoiceState::Waiting,
                    },
                    _ if is && reads_failed.is_some() => ChoiceState::Failed { why: reads_failed.map(|t| t.said(&s.name)).unwrap_or_default() },
                    _ if s.key && !has_key => ChoiceState::NeedsKey,
                    _ => ChoiceState::Ready,
                });
                of_service(s, is, has_key, String::new(), state)
            })
            .collect();
    }
    let pick = saved.pick(job);
    let failed = |chosen: bool| facts.failed.clone().filter(|_| chosen).map(|why| ChoiceState::Failed { why });
    let mut out: Vec<Choice> = Vec::new();
    for m in facts.models.iter().filter(|m| m.job == job.job()) {
        let m = &**m;
        let (fetched, current) = (facts.here)(m);
        let chosen = pick.as_ref().is_some_and(|p| p.place == ChoicePlace::Phone && p.id == m.kind);
        let size = megabytes(m);
        // what is not here is to be downloaded, whatever was said when it was asked to work: that is what
        // the card offers. Else why it did not work, or could not be got ready, comes before a newer version.
        let state = working(&m.kind).unwrap_or_else(|| match (fetched, current) {
            (false, _) => ChoiceState::NeedsDownload { megabytes: size },
            _ if let Some(why) = (facts.unready)(m) => ChoiceState::NotReady { why },
            _ if let Some(failed) = failed(chosen) => failed,
            (true, false) => ChoiceState::Stale { megabytes: crate::models::megabytes((facts.owed)(m)) },
            (true, true) => ChoiceState::Ready,
        });
        let action = action(&state).filter(|_| chosen);
        out.push(Choice {
            voices: m.voices.iter().map(|airband_core::catalog::ModelVoice { name, about }| VoiceChoice { name: name.clone(), label: name.clone(), about: about.clone(), preview: format!("{}/previews/{name}.m4a", m.base) }).collect(),
            // with none named, the voice the row names as its usual one
            voice: m.voice(pick.as_ref().filter(|_| chosen).map(|p| p.voice.as_str()).unwrap_or_default()).to_string(),
            readying: facts.readying.as_ref().filter(|(r, _)| r.kind == m.kind).map(|(_, r)| r.clone()),
            action,
            // what it has heard so far is read again while he talks
            live: job == ChoiceJob::Ears,
            ..of_model(m, model_line(m, fetched, (facts.prepared)(m), facts.on), chosen, state)
        });
    }
    // the model this job starts with, when this device cannot run it: shown, with why, so he knows to pick
    // something else; never chosen, and nothing is chosen for him in its place
    if let Some((m, why)) = &facts.cannot {
        out.push(of_model(m, why.said(facts.on), false, ChoiceState::CannotRun { why: why.said(facts.on) }));
    }
    // a backup hears him only while a model he chose for this phone is not ready: shown with that alone
    let backs_up = job == ChoiceJob::Ears && pick.as_ref().is_some_and(|p| p.place == ChoicePlace::Phone);
    let backup = saved.backup().filter(|_| backs_up);
    for s in crate::services::services(job.job()) {
        let chosen = pick.as_ref().is_some_and(|p| p.place == ChoicePlace::Service && p.id == s.kind && p.offer == s.offer);
        let has_key = (facts.has_key)(&s.kind);
        let is_backup = backup.as_ref().is_some_and(|b| b.place == ChoicePlace::Service && b.id == s.kind && b.offer == s.offer);
        // only one whose key is here already: picking a backup never asks for one
        let can_back_up = backs_up && !chosen && !is_backup && s.key && has_key;
        let state = working(&service_id(&s.kind, &s.offer)).or(failed(chosen)).unwrap_or(if s.key && !has_key { ChoiceState::NeedsKey } else { ChoiceState::Ready });
        // with none named, the usual answer the row gives for its voice
        let voice = pick.as_ref().filter(|_| chosen).and_then(|p| p.set.get(crate::models::field::VOICE.name()).cloned()).filter(|v| !v.is_empty()).unwrap_or_else(|| s.usual_voice.clone());
        out.push(Choice { backup: is_backup, can_back_up, ..of_service(s, chosen, has_key, voice, state) });
    }
    out
}
