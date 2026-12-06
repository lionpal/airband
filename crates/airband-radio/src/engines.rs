//! The programs that run a model on the device, by the name a model's row gives as its `engine`.
//!
//! An engine is either part of this build (a row of `HERE`, one module each under `engines/`) or the host's
//! own (the host says which it has, and is asked to run it through `run_model`). Which it is makes no
//! difference to what uses a model: a voice and a listening model are both a [`Loaded`], whoever runs them.
//!
//! A new model for an engine that is here is a row of the catalogue. A new engine in this build is one module
//! and one row of `HERE`; a new engine in a host is that host saying its name and answering `run_model` for it.
use super::*;
use crate::models::Model;
use std::path::{Path, PathBuf};

#[cfg(feature = "phonon-onnx")]
mod phonon_onnx;
#[cfg(feature = "phonon")]
mod ptts;

/// How an engine the host has is asked to run a model: the engine's name, the folder the model's files are
/// in, the job, and what to work on. For listening that is a recording (16-bit little-endian mono PCM at 16
/// kHz) and the answer is the words, as UTF-8. For a voice it is JSON, `{"text": the words, "voice": the
/// voice's name}`, and the answer is the sound (16-bit little-endian mono PCM at the rate the model's row
/// gives). Nothing when the host could not.
pub(crate) type ByHost<'a> = &'a dyn Fn(&str, &str, ChoiceJob, Vec<u8>) -> Option<Vec<u8>>;

/// A model, loaded and ready to run.
pub(crate) trait Loaded: Send {
    /// Say `text` in `voice`, handing the sound to `sink` as it is made, until it is over or `stop` says to
    /// leave off.
    fn speak(&mut self, host: ByHost, voice: &str, text: &str, sink: &mut dyn FnMut(&[u8]), stop: &dyn Fn() -> bool) -> Result<(), Trouble>;
    /// The words in a recording: 16-bit little-endian mono PCM at 16 kHz.
    fn hear(&mut self, host: ByHost, pcm: Vec<u8>) -> Result<String, Trouble>;
}

/// A program in this build that runs models.
pub(crate) trait Engine: Sync {
    /// Load the model whose files are in `folder`, as its row describes it.
    fn load(&self, folder: &Path, m: &Model) -> Result<Box<dyn Loaded>, Trouble>;
}

/// Why an engine could not load or run a model.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Trouble {
    /// Something airband itself knows, in words for him (no capital, no full stop): a row it cannot read, a host
    /// that gave back nothing.
    Said(String),
    /// What the engine's own program said: for the log, never for him.
    #[cfg_attr(not(any(feature = "phonon", feature = "phonon-onnx")), allow(dead_code, reason = "made only by an engine in this build"))]
    Engine(String),
}

impl Trouble {
    pub(crate) fn said(why: &str) -> Trouble {
        Trouble::Said(why.into())
    }
    /// What an engine's program said went wrong.
    #[cfg_attr(not(any(feature = "phonon", feature = "phonon-onnx")), allow(dead_code, reason = "made only by an engine in this build"))]
    pub(crate) fn engine(e: impl std::fmt::Display) -> Trouble {
        Trouble::Engine(e.to_string())
    }
}

/// The engines in this build, by the name a row gives.
const HERE: &[(&str, &dyn Engine)] = &[
    #[cfg(feature = "phonon")]
    ("ptts", &ptts::Ptts),
    #[cfg(feature = "phonon-onnx")]
    ("phonon-onnx", &phonon_onnx::PhononOnnx),
];

/// What kind of device this runs on, as its host says: what it is called in what he is told.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, uniffi::Enum)]
pub enum DeviceKind {
    #[default]
    Phone,
    Mac,
    /// A Windows computer, which Windows itself calls "this PC".
    Pc,
}

impl DeviceKind {
    /// What he calls it: "phone", "Mac", "PC".
    pub(crate) fn word(self) -> &'static str {
        match self {
            DeviceKind::Phone => "phone",
            DeviceKind::Mac => "Mac",
            DeviceKind::Pc => "PC",
        }
    }
    /// "this phone", "this Mac".
    pub(crate) fn this(self) -> &'static str {
        match self {
            DeviceKind::Phone => "this phone",
            DeviceKind::Mac => "this Mac",
            DeviceKind::Pc => "this PC",
        }
    }
    /// The same, starting a sentence: "This phone", "This Mac".
    pub(crate) fn this_capital(self) -> &'static str {
        match self {
            DeviceKind::Phone => "This phone",
            DeviceKind::Mac => "This Mac",
            DeviceKind::Pc => "This PC",
        }
    }
    /// "your phone", "your Mac".
    pub(crate) fn your(self) -> &'static str {
        match self {
            DeviceKind::Phone => "your phone",
            DeviceKind::Mac => "your Mac",
            DeviceKind::Pc => "your PC",
        }
    }
    /// The same, starting a sentence: "Your phone", "Your Mac".
    pub(crate) fn your_capital(self) -> &'static str {
        match self {
            DeviceKind::Phone => "Your phone",
            DeviceKind::Mac => "Your Mac",
            DeviceKind::Pc => "Your PC",
        }
    }
    /// What he does to something on its screen: a phone's is tapped (an iPad says it is one), a Mac's or a PC's
    /// clicked. By the kind and not [`HostDevice::os`], which the Mac gives as "ios" so the catalogue's rows
    /// for the phone count for it too.
    pub(crate) fn tap(self) -> &'static str {
        match self {
            DeviceKind::Phone => "tap",
            DeviceKind::Mac | DeviceKind::Pc => "click",
        }
    }
    /// The same, starting a sentence: "Tap", "Click".
    pub(crate) fn tap_capital(self) -> &'static str {
        match self {
            DeviceKind::Phone => "Tap",
            DeviceKind::Mac | DeviceKind::Pc => "Click",
        }
    }
}

/// What the host calls this kind of device in what he is told ("phone", "Mac"): the core's own word, so the
/// app's screens say it the same way.
#[uniffi::export]
pub fn device_word(kind: DeviceKind) -> String {
    kind.word().into()
}

/// What the device this runs on can do, as its host says.
#[derive(Debug, Clone, Default, PartialEq, uniffi::Record)]
pub struct HostDevice {
    /// The engines the host runs itself, by the name a model's row gives.
    pub engines: Vec<String>,
    /// The operating system, as a model's row names it under `min_os` ("ios"), and its major version.
    pub os: String,
    pub os_version: u32,
    /// What the system calls the chip's architecture where a model's files are made for one ("h16g": Core AI's
    /// `AIModel.deviceArchitectureName`), from iOS and macOS 27; empty before, or when it gives none. It picks
    /// which of a model's sets of files for one chip this device fetches (`airband_core::catalog::ArchFiles`).
    pub arch: String,
    /// What a model got ready for this device was got ready for: the build of that system ("23A341"), and on
    /// the phone the app's own build too. Work an engine keeps for a model (Core ML's compiled models) can be
    /// dropped when either is updated, and is then done again.
    pub os_build: String,
    /// How many team colours the host draws with: the phone hands out places in that list, and no more.
    pub team_colours: u8,
    /// What kind of device it is: what it is called in what he is told.
    pub kind: DeviceKind,
}

/// Can this build, on this device, run the model? Its engine is here or the host's, and where the row says
/// which version of an operating system it needs, this is that system at that version or later.
pub(crate) fn runs(m: &Model, device: &HostDevice) -> bool {
    cannot_run(m, device).is_none()
}

/// Why this device cannot run the model, when it cannot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CannotRun {
    /// Its row names a newer version of this device's system than it has.
    OldSystem,
    /// Its row allows other systems, not this one, or nothing here or in the host runs its engine.
    NotHere,
}

impl CannotRun {
    /// In words for him, on this kind of device.
    pub(crate) fn said(self, on: DeviceKind) -> String {
        let this = on.this_capital();
        match self {
            CannotRun::OldSystem => format!("{this} can't run it until its software is updated."),
            CannotRun::NotHere => format!("{this} can't run it."),
        }
    }
}

pub(crate) fn cannot_run(m: &Model, device: &HostDevice) -> Option<CannotRun> {
    let engine = HERE.iter().any(|(name, _)| *name == m.engine) || device.engines.contains(&m.engine);
    let system = match m.said(crate::models::field::MIN_OS) {
        None => Ok(()),
        Some(needs) => match needs.get(&device.os).and_then(|v| v.as_u64()) {
            None => Err(CannotRun::NotHere),
            Some(least) if u64::from(device.os_version) < least => Err(CannotRun::OldSystem),
            Some(_) => Ok(()),
        },
    };
    match (engine, system) {
        (false, _) => Some(CannotRun::NotHere),
        (true, Err(why)) => Some(why),
        (true, Ok(())) => None,
    }
}

/// What he is told when a host's engine gave back nothing.
const NOTHING: &str = "it gave back nothing";

/// A model run by an engine the host has: nothing is loaded here, the host keeps it.
struct Hosted {
    engine: String,
    folder: String,
}

impl Loaded for Hosted {
    fn speak(&mut self, host: ByHost, voice: &str, text: &str, sink: &mut dyn FnMut(&[u8]), _: &dyn Fn() -> bool) -> Result<(), Trouble> {
        let pcm = host(&self.engine, &self.folder, ChoiceJob::Voice, serde_json::to_vec(&HostVoice { text, voice }).expect("words write as JSON")).ok_or(Trouble::said(NOTHING))?;
        sink(&pcm);
        Ok(())
    }
    fn hear(&mut self, host: ByHost, pcm: Vec<u8>) -> Result<String, Trouble> {
        let said = host(&self.engine, &self.folder, ChoiceJob::Ears, pcm).ok_or(Trouble::said(NOTHING))?;
        String::from_utf8(said).map_err(|_| Trouble::said("what it heard was not words"))
    }
}

/// A model he chose, with what it takes to run it. It is loaded when first used and stays loaded for as long
/// as this is kept, so a sentence starts at once.
pub(crate) struct Held {
    pub(crate) m: Model,
    /// The kind of device it runs on, for what he is told when it fails ([`Fault::told`]).
    pub(crate) on: DeviceKind,
    folder: PathBuf,
    loaded: Mutex<Option<Box<dyn Loaded>>>,
    /// What its engine needs before first use is done on this device (for a Core ML model, compiling it for
    /// this phone's Neural Engine, which takes minutes): running it now takes moments, or as long as loading
    /// what was compiled, which the run waits for. Set from what is kept ([`crate::models::prepared`]) when it
    /// is made, and once it has run.
    ready: std::sync::atomic::AtomicBool,
}

impl Held {
    pub(crate) fn of(m: &Model, folder: PathBuf, on: DeviceKind) -> Arc<Held> {
        Arc::new(Held { m: m.clone(), on, folder, loaded: Mutex::new(None), ready: std::sync::atomic::AtomicBool::new(false) })
    }

    /// It can be run now without the engine first doing minutes of work: its row names no such work, or that
    /// work is done.
    pub(crate) fn ready(&self) -> bool {
        !crate::models::needs_preparing(&self.m) || self.ready.load(std::sync::atomic::Ordering::SeqCst)
    }
    /// What is kept says that work is done, or its engine could no longer load it.
    pub(crate) fn set_ready(&self, ready: bool) {
        self.ready.store(ready, std::sync::atomic::Ordering::SeqCst);
    }

    /// Is this that model, from that folder? Then it need not be loaded again.
    pub(crate) fn is(&self, m: &Model, folder: &Path) -> bool {
        self.m == *m && self.folder == folder
    }

    /// Do something with the model, loading it first if it is not loaded. One thing at a time for an engine
    /// in this build; a host's engine keeps the model itself, and is asked for each run as it comes (so
    /// getting it ready, which takes minutes, holds up nothing here: the quiet load at launch, getting it ready
    /// and his dictation each wait only on the host's engine).
    pub(crate) fn with<T>(&self, f: impl FnOnce(&mut dyn Loaded) -> T) -> Result<T, Fault> {
        let Some((_, engine)) = HERE.iter().find(|(name, _)| *name == self.m.engine) else {
            return Ok(f(&mut Hosted { engine: self.m.engine.clone(), folder: self.folder.display().to_string() }));
        };
        let mut loaded = self.loaded.lock().unwrap_or_else(|e| e.into_inner());
        if loaded.is_none() {
            *loaded = Some(engine.load(&self.folder, &self.m).map_err(Fault::Load)?);
        }
        Ok(f(loaded.as_mut().unwrap().as_mut()))
    }
    /// Run the model at its job, loading it first: what the engine made, or what went wrong.
    pub(crate) fn run<T>(&self, f: impl FnOnce(&mut dyn Loaded) -> Result<T, Trouble>) -> Result<T, Fault> {
        self.with(f).and_then(|ran| ran.map_err(Fault::Run))
    }
}

/// What went wrong with a model on this device. It is put in a sentence once, where the job is done
/// ([`Fault::told`]), never wrapped again.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Fault {
    Load(Trouble),
    Run(Trouble),
}

impl Fault {
    /// In a sentence for him, naming the model and the kind of device it is on. What the engine's program said
    /// goes to the log, not to him.
    pub(crate) fn told(&self, name: &str, on: DeviceKind) -> String {
        let (Fault::Load(trouble) | Fault::Run(trouble)) = self;
        let this = on.this();
        let failed = match self {
            Fault::Load(_) => format!("{name} could not be loaded on {this}"),
            Fault::Run(_) => format!("{name} did not run on {this}"),
        };
        match trouble {
            Trouble::Said(why) => format!("{failed}: {why}."),
            Trouble::Engine(words) => {
                crate::log::line(format_args!("{failed}: {words}"));
                format!("{failed}.")
            }
        }
    }
}

/// What a host's own voice engine is given, as [`DeskHost::run_model`] says: the words, and the voice's name.
#[derive(serde::Serialize)]
struct HostVoice<'a> {
    text: &'a str,
    voice: &'a str,
}

#[cfg(test)]
mod tests {
    use super::*;
    use airband_core::providers::Job;

    fn row(engine: &str, with: serde_json::Value) -> Model {
        Model { kind: "tiny".into(), name: "Tiny".into(), short: String::new(), job: Job::Ears, engine: engine.into(), version: "1".into(), base: "https://airband.dev/models/tiny".into(), files: Vec::new(), voices: Vec::new(), usual_voice: String::new(), credit: String::new(), by_arch: None, with: serde_json::from_value(with).unwrap() }
    }

    #[test]
    fn a_model_is_offered_only_where_its_engine_and_its_system_are() {
        let phone = HostDevice { engines: vec!["host-new".into()], os: "ios".into(), os_version: 18, team_colours: 0, arch: String::new(), os_build: String::new(), kind: DeviceKind::Phone };
        // an engine nobody here has: not offered
        assert!(!runs(&row("unheard-of", serde_json::json!({})), &phone));
        // the host's own, with nothing said about the system
        assert!(runs(&row("host-new", serde_json::json!({})), &phone));
        assert!(!runs(&row("host-new", serde_json::json!({})), &HostDevice::default()));
        // the row says what it needs: this system at that version or later, and no other system
        assert!(runs(&row("host-new", serde_json::json!({"min_os": {"ios": 18}})), &phone));
        assert!(!runs(&row("host-new", serde_json::json!({"min_os": {"ios": 19}})), &phone));
        assert_eq!(cannot_run(&row("host-new", serde_json::json!({"min_os": {"ios": 19}})), &phone), Some(CannotRun::OldSystem));
        assert_eq!(cannot_run(&row("host-new", serde_json::json!({"min_os": {"android": 12}})), &phone), Some(CannotRun::NotHere));
        assert!(!runs(&row("host-new", serde_json::json!({"min_os": {"android": 12}})), &phone));
        // one in this build needs nothing of the host
        #[cfg(feature = "phonon")]
        assert!(runs(&row("ptts", serde_json::json!({})), &HostDevice::default()));
    }

    #[test]
    fn a_hosts_engine_is_asked_by_name_and_folder_for_either_job() {
        let held = Held::of(&row("host-new", serde_json::json!({})), PathBuf::from("/models/tiny/1"), DeviceKind::Phone);
        let asked = Mutex::new(Vec::new());
        let host = |engine: &str, folder: &str, job: ChoiceJob, input: Vec<u8>| {
            asked.lock().unwrap().push((engine.to_string(), folder.to_string(), job, input));
            Some(match job {
                ChoiceJob::Ears => b"shop two".to_vec(),
                _ => vec![1, 0, 2, 0],
            })
        };
        assert_eq!(held.with(|m| m.hear(&host, vec![0, 0])).unwrap(), Ok("shop two".into()));
        let mut sound = Vec::new();
        held.with(|m| m.speak(&host, "Zoey", "Hello.", &mut |pcm| sound.extend_from_slice(pcm), &|| false)).unwrap().unwrap();
        assert_eq!(sound, [1, 0, 2, 0]);
        let asked = asked.into_inner().unwrap();
        assert_eq!(asked[0], ("host-new".into(), "/models/tiny/1".into(), ChoiceJob::Ears, vec![0, 0]));
        assert_eq!((&asked[1].0, &asked[1].2), (&"host-new".to_string(), &ChoiceJob::Voice));
        // words with a line in them reach the host whole, beside the voice
        assert_eq!(serde_json::from_slice::<serde_json::Value>(&asked[1].3).unwrap(), serde_json::json!({ "text": "Hello.", "voice": "Zoey" }));
        // a host that cannot says so, and nothing is made up in its place
        assert_eq!(held.run(|m| m.hear(&|_, _, _, _| None, vec![0, 0])), Err(Fault::Run(Trouble::said(NOTHING))));
        // said once, naming the model
        assert_eq!(Fault::Run(Trouble::said(NOTHING)).told("Tiny", DeviceKind::Phone), "Tiny did not run on this phone: it gave back nothing.");
        // what an engine's program said is for the log alone
        assert_eq!(Fault::Load(Trouble::engine("safetensors: header too large at /var/mobile/x")).told("Tiny", DeviceKind::Phone), "Tiny could not be loaded on this phone.");
        // on a Mac, said as the Mac
        assert_eq!(Fault::Run(Trouble::said(NOTHING)).told("Tiny", DeviceKind::Mac), "Tiny did not run on this Mac: it gave back nothing.");
        assert_eq!(CannotRun::OldSystem.said(DeviceKind::Mac), "This Mac can't run it until its software is updated.");
        assert_eq!(CannotRun::NotHere.said(DeviceKind::Phone), "This phone can't run it.");
    }
}
