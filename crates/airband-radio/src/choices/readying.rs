//! How far the listening model chosen for this phone has got towards being ready, from facts only: the bytes
//! of its download, then each step its engine says it has done (for a Core ML model, each encoder compiled for
//! this phone). Nothing moves between two facts: a step that has nothing to measure it by is shown as under
//! way, over the part of the ring it will fill, until the engine says it is done.
use super::*;

/// Where on the ring each part of getting a model ready lies: its download, then the engine's work. A model
/// whose row says how the two compare ([`crate::models::download_part`]) has them share the ring in that
/// measure. One with nothing to do after its download has the download fill it. One whose row does not say has
/// each fill the whole ring in turn: how they compare is not known, and is not guessed.
/// Returns how much of the ring the download fills, from its start, and where the engine's work starts (it
/// fills the rest).
fn parts(m: &Model) -> (f64, f64) {
    match (crate::models::needs_preparing(m), crate::models::download_part(m)) {
        (false, _) => (1.0, 1.0),
        (true, Some(part)) => (part, part),
        (true, None) => (1.0, 0.0),
    }
}

/// Where getting the model ready has got.
#[derive(Debug, Clone, PartialEq, uniffi::Enum)]
pub enum ReadyStep {
    /// Its download waits for another model's to end: one is fetched at a time.
    WaitingTurn,
    /// Its download waits for a network the phone can use.
    WaitingNetwork,
    /// Its files are coming: `got` of `of` bytes.
    Downloading { got: u64, of: u64 },
    /// The engine is getting it ready: `done` of its `of` steps. `of` is 0 until the engine has said how
    /// many there are.
    Preparing { done: u32, of: u32 },
}

/// The listening model he chose is getting ready, and how far it has got: for the ring around the
/// microphone, a line under the composer and on its card, and what he is told when he talks meanwhile.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct Readying {
    pub step: ReadyStep,
    /// How much of the ring is done, from 0 to 1.
    pub done: f64,
    /// Where on the ring the step under way ends. Past `done` when that step has nothing to measure it by (a
    /// wait, or the engine at work on one of its steps): that span is shown as under way, never as filling.
    /// Equal to `done` while a download fills the ring byte by byte.
    pub step_ends: f64,
    /// One short line: how far it has got.
    pub line: String,
    /// What he is told when he opens the microphone before it is ready: what he says is kept, and heard
    /// once it is.
    pub talking: String,
}

impl Readying {
    /// `on`: the kind of device it is got ready on, as he is told it.
    pub(super) fn of(step: ReadyStep, m: &Model, on: DeviceKind) -> Readying {
        let (download, engine_at) = parts(m);
        let engine = 1.0 - engine_at;
        let (done, step_ends) = match step {
            ReadyStep::WaitingTurn | ReadyStep::WaitingNetwork => (0.0, download),
            ReadyStep::Downloading { got, of } => {
                let d = if of == 0 { 0.0 } else { download * got.min(of) as f64 / of as f64 };
                (d, d)
            }
            // how many steps there are is not said yet: the whole of the engine's part is under way
            ReadyStep::Preparing { of: 0, .. } => (engine_at, engine_at + engine),
            ReadyStep::Preparing { done, of } => {
                let each = engine / of as f64;
                (engine_at + each * done as f64, (engine_at + each * (done + 1) as f64).min(1.0))
            }
        };
        let percent = (done * 100.0).floor() as u32;
        // in the words of what it is for: what listens to him, or the voice that speaks to him
        let (what, getting) = match m.job {
            Job::Voice => ("The voice", "the voice"),
            Job::Ears => ("Listening", "listening"),
            Job::Summary => ("Summaries", "summaries"),
        };
        let line = match step {
            ReadyStep::WaitingTurn => format!("{what} waits for the other download"),
            ReadyStep::WaitingNetwork => format!("{what} waits for the network"),
            _ => format!("Getting {getting} ready \u{b7} {percent}%"),
        };
        let this = on.this();
        let talking = match m.job {
            Job::Voice => format!("The voice on {this} is getting ready ({percent}%)."),
            Job::Summary => format!("Summaries on {this} are getting ready ({percent}%)."),
            Job::Ears => format!("Listening on {this} is getting ready ({percent}%). Your words will show up when it\u{2019}s done."),
        };
        Readying { step, done, step_ends, line, talking }
    }

    /// His backup hears him while the listening model he chose gets ready: the line says that it is what
    /// listens now, with how far the model has got, and what he says shows up as he says it.
    pub(crate) fn with_backup(mut self) -> Readying {
        let percent = (self.done * 100.0).floor() as u32;
        self.line = format!("Using backup listener \u{b7} {percent}%");
        self.talking = "Using backup listener while listening gets ready.".into();
        self
    }
}

/// What the ring and its lines show at this step for the listening model this build starts with, whatever this
/// phone has: for a development build's screenshot of each step (`-airband.devReadying`), on this kind of device.
#[uniffi::export]
pub fn readying_shown(step: ReadyStep, device: DeviceKind) -> Option<Readying> {
    let m = airband_core::catalog::current().models.iter().find(|m| m.job == Job::Ears && crate::models::needs_preparing(m))?.clone();
    Some(Readying::of(step, &m, device))
}

impl Chooser {
    /// How far the model being got ready for this job has got, when one is: its download, or its engine's
    /// steps. Nothing for a service, and nothing when no work is being done for the job.
    pub(super) fn readying_for(&self, job: ChoiceJob) -> Option<(Arc<Model>, Readying)> {
        let w = self.working.lock().unwrap_or_else(|e| e.into_inner()).get(&job).cloned()?;
        let m = self.model(&w.id).filter(|m| m.job == job.job())?;
        let step = if w.fetching {
            let p = self.fetching.progress();
            match () {
                _ if p.kind.as_deref() != Some(m.kind.as_str()) => ReadyStep::WaitingTurn,
                _ if p.offline && !p.whole => ReadyStep::WaitingNetwork,
                _ => ReadyStep::Downloading { got: if p.whole { p.of } else { p.got.min(p.of) }, of: p.of },
            }
        } else {
            let (done, of) = crate::models::steps_in(&crate::models::folder(&self.dir, &m)).unwrap_or((0, 0));
            ReadyStep::Preparing { done, of }
        };
        let r = Readying::of(step, &m, self.kind());
        Some((m, r))
    }

    /// The listening model he chose is getting ready: how far it has got. Nothing when what he chose to listen
    /// with is not a model on this phone, or is one that is not being got ready now (ready, or waiting for
    /// him to download it or try again).
    pub(crate) fn mic_readying(&self) -> Option<Readying> {
        let pick = self.saved().pick(ChoiceJob::Ears).filter(|p| p.place == ChoicePlace::Phone)?;
        self.readying_for(ChoiceJob::Ears).filter(|(m, _)| m.kind == pick.id).map(|(_, r)| r)
    }

    /// A model chosen for this job is on its way to this device: its download is under way or waits its turn.
    pub(super) fn on_its_way(&self, job: ChoiceJob, m: &Model) -> bool {
        self.working.lock().unwrap_or_else(|e| e.into_inner()).get(&job).is_some_and(|w| w.fetching && w.id == m.kind)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The part of the ring the test model's row says its download is.
    const DOWNLOAD_PART: f64 = 0.2;

    fn model(prepare: bool) -> Model {
        let with = if prepare { [(crate::models::field::PREPARE.name().to_string(), serde_json::json!("Getting it ready")), (crate::models::field::DOWNLOAD_PART.name().to_string(), serde_json::json!(DOWNLOAD_PART))].into() } else { Default::default() };
        Model { kind: "tiny".into(), name: "Tiny".into(), short: String::new(), job: Job::Ears, engine: "host-only".into(), version: "1".into(), base: "https://airband.dev/models/tiny".into(), files: vec![("a.bin".into(), 3, "0".repeat(64)).into()], voices: Vec::new(), usual_voice: String::new(), credit: String::new(), by_arch: None, with }
    }

    #[test]
    fn the_ring_moves_only_on_facts_and_a_step_with_no_measure_is_shown_as_under_way() {
        let m = model(true);
        let at = |step| Readying::of(step, &m, DeviceKind::Phone);
        // waiting for its turn, or for a network: nothing done, the download's part under way
        assert_eq!((at(ReadyStep::WaitingTurn).done, at(ReadyStep::WaitingTurn).step_ends), (0.0, DOWNLOAD_PART));
        assert_eq!(at(ReadyStep::WaitingNetwork).line, "Listening waits for the network");
        // a download fills its part byte by byte, with nothing under way past it
        let half = at(ReadyStep::Downloading { got: 50, of: 100 });
        assert_eq!((half.done, half.step_ends), (DOWNLOAD_PART / 2.0, DOWNLOAD_PART / 2.0));
        assert_eq!(half.line, "Getting listening ready \u{b7} 10%");
        // the engine has not said how many steps: the whole of its part is under way, and nothing more is done
        let unsaid = at(ReadyStep::Preparing { done: 0, of: 0 });
        assert_eq!((unsaid.done, unsaid.step_ends), (DOWNLOAD_PART, 1.0));
        // three steps: each an equal part, the one under way shown as such, never as filling
        let each = (1.0 - DOWNLOAD_PART) / 3.0;
        let one = at(ReadyStep::Preparing { done: 1, of: 3 });
        assert!((one.done - (DOWNLOAD_PART + each)).abs() < 1e-9 && (one.step_ends - (DOWNLOAD_PART + 2.0 * each)).abs() < 1e-9);
        assert_eq!(one.line, "Getting listening ready \u{b7} 46%");
        assert_eq!(one.talking, "Listening on this phone is getting ready (46%). Your words will show up when it\u{2019}s done.");
        let all = at(ReadyStep::Preparing { done: 3, of: 3 });
        assert_eq!((all.done, all.step_ends), (1.0, 1.0));
        // a model with nothing to get ready after its download: the download is the whole ring
        let plain = Readying::of(ReadyStep::Downloading { got: 1, of: 2 }, &model(false), DeviceKind::Phone);
        assert_eq!(plain.done, 0.5);
    }

    #[test]
    fn how_a_download_and_getting_ready_share_the_ring_is_the_rows_and_never_guessed() {
        // a row that says another measure is shown in it (it was one model's ratio, written in the code)
        let mut m = model(true);
        m.with.insert(crate::models::field::DOWNLOAD_PART.name().into(), serde_json::json!(0.5));
        assert_eq!(Readying::of(ReadyStep::Downloading { got: 1, of: 2 }, &m, DeviceKind::Phone).done, 0.25);
        assert_eq!(Readying::of(ReadyStep::Preparing { done: 1, of: 2 }, &m, DeviceKind::Phone).done, 0.75);
        // one that does not say: each fills the whole ring in turn
        m.with.remove(crate::models::field::DOWNLOAD_PART.name());
        assert_eq!(Readying::of(ReadyStep::Downloading { got: 1, of: 2 }, &m, DeviceKind::Phone).done, 0.5);
        assert_eq!(Readying::of(ReadyStep::Preparing { done: 1, of: 2 }, &m, DeviceKind::Phone).done, 0.5);
        assert_eq!((Readying::of(ReadyStep::Preparing { done: 0, of: 0 }, &m, DeviceKind::Phone).done, Readying::of(ReadyStep::Preparing { done: 0, of: 0 }, &m, DeviceKind::Phone).step_ends), (0.0, 1.0));
    }

    #[test]
    fn every_model_got_ready_after_its_download_says_how_the_two_compare() {
        for m in &airband_core::catalog::built().models {
            assert!(!crate::models::needs_preparing(m) || crate::models::download_part(m).is_some(), "{}", m.kind);
        }
    }

    #[test]
    fn a_voice_on_its_way_is_told_as_the_voice_never_as_listening() {
        // a voice model's card said "Listening waits for the network" while it downloaded
        let voice = Model { job: Job::Voice, ..model(false) };
        assert_eq!(Readying::of(ReadyStep::WaitingNetwork, &voice, DeviceKind::Phone).line, "The voice waits for the network");
        assert_eq!(Readying::of(ReadyStep::WaitingTurn, &voice, DeviceKind::Phone).line, "The voice waits for the other download");
        assert_eq!(Readying::of(ReadyStep::Downloading { got: 1, of: 2 }, &voice, DeviceKind::Phone).line, "Getting the voice ready \u{b7} 50%");
        assert!(!Readying::of(ReadyStep::Downloading { got: 1, of: 2 }, &voice, DeviceKind::Phone).talking.contains("Listening"));
    }

    #[test]
    fn on_a_mac_each_job_getting_ready_is_said_as_on_this_mac() {
        let ears = model(true);
        let half = ReadyStep::Downloading { got: 1, of: 2 };
        assert_eq!(Readying::of(half.clone(), &ears, DeviceKind::Mac).talking, "Listening on this Mac is getting ready (10%). Your words will show up when it\u{2019}s done.");
        assert_eq!(Readying::of(half.clone(), &Model { job: Job::Voice, ..model(false) }, DeviceKind::Mac).talking, "The voice on this Mac is getting ready (50%).");
        assert_eq!(Readying::of(half.clone(), &Model { job: Job::Summary, ..model(false) }, DeviceKind::Mac).talking, "Summaries on this Mac are getting ready (50%).");
        // the phone's words are as they were
        assert_eq!(Readying::of(half, &Model { job: Job::Voice, ..model(false) }, DeviceKind::Phone).talking, "The voice on this phone is getting ready (50%).");
    }
}
