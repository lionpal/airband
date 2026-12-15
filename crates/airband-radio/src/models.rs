//! Models that run on the device itself: a voice, and a listening model. No key, no computer, no relay, and
//! nothing he says or hears leaves the device.
//!
//! The program that runs a model is part of the app; the model is not. He chooses one on a settings screen and
//! only then is it fetched, once, into the app's own folder. The files come from airband's own address,
//! already in the form the device runs, each checked against its hash before it takes its name.
//!
//! Each model is a row of the catalogue (`catalog/models/`, see `airband_core::catalog`): what job it does,
//! what to show, what to fetch, where it goes and what its engine is told about it. Where he chooses
//! (`choices.rs`) lists them beside the services; a host names none itself.
#![expect(clippy::disallowed_methods, reason = "lists the versions of a model kept on this device, by when each was made whole")]
use super::*;
use crate::engines::HostDevice;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub(crate) use airband_core::catalog::PhoneModel as Model;

/// The models in the catalogue that this build can run on this device (`engines::runs`). Each says which
/// version of its files it is: that is the folder they are kept in.
pub(crate) fn models(device: &HostDevice) -> impl Iterator<Item = Arc<Model>> + '_ {
    airband_core::catalog::current().models.clone().into_iter().filter(move |m| crate::engines::runs(m, device) && !m.version.is_empty()).map(|m| for_device(m, device))
}

/// A model as this device has it: its files are the ones this device fetches and runs it from, every device's
/// and the set for its chip and system when the row has one (`PhoneModel::files_for`), and no other. All that
/// follows, what is fetched, whether it is here whole, its size, goes by these.
pub(crate) fn for_device(m: Arc<Model>, device: &HostDevice) -> Arc<Model> {
    if m.by_arch.is_none() {
        return m;
    }
    // the sets made for one chip are compiled for the phone's system (`coreai-build --platform iOS`): a Mac on
    // 27, whose chip may share a name with a phone's, takes the one for any chip and compiles that itself
    let arch = match device.kind {
        crate::engines::DeviceKind::Phone => device.arch.as_str(),
        crate::engines::DeviceKind::Mac | crate::engines::DeviceKind::Pc => "",
    };
    let mut own = (*m).clone();
    own.files = m.files_for(&device.os, device.os_version, arch);
    own.by_arch = None;
    Arc::new(own)
}

/// The row marked as the one to start with for a job (`usual`), and whether this device can run it. The
/// catalogue marks one row a job at most (`airband_core::catalog`'s checks); nothing when it marks none. Where
/// this device cannot run it, a row that is another form of the same model ([`field::FORM_OF`]) and runs here
/// is the one to start with in its place: the same model, by the same name, as the phone has it.
pub(crate) fn usual_row(device: &HostDevice, job: airband_core::providers::Job) -> Option<(Arc<Model>, Option<crate::engines::CannotRun>)> {
    let rows = &airband_core::catalog::current().models;
    let usual = rows.iter().find(|m| m.job == job && !m.version.is_empty() && is_usual(m))?;
    let Some(cannot) = crate::engines::cannot_run(usual, device) else { return Some((for_device(usual.clone(), device), None)) };
    let forms = || rows.iter().filter(|m| m.job == job && !m.version.is_empty() && m.told(field::FORM_OF) == usual.kind);
    if let Some(form) = forms().find(|m| crate::engines::runs(m, device)) {
        return Some((for_device(form.clone(), device), None));
    }
    // a form this kind of device runs once its system is updated is the one to tell him of
    match forms().find(|m| crate::engines::cannot_run(m, device) == Some(crate::engines::CannotRun::OldSystem)) {
        Some(form) => Some((for_device(form.clone(), device), Some(crate::engines::CannotRun::OldSystem))),
        None => Some((for_device(usual.clone(), device), Some(cannot))),
    }
}

/// The model a row marks as the one to start with for a job (`usual`), when this device can run it.
pub(crate) fn usual(device: &HostDevice, job: airband_core::providers::Job) -> Option<Arc<Model>> {
    usual_row(device, job).filter(|(_, cannot)| cannot.is_none()).map(|(m, _)| m)
}

fn is_usual(m: &Model) -> bool {
    m.said(field::USUAL).and_then(|u| u.as_bool()) == Some(true)
}

pub(crate) mod field;

/// Older catalogues have no link. Only open ordinary HTTPS pages from a model row.
pub(crate) fn license_url(m: &Model) -> Option<String> {
    let url = url::Url::parse(&m.told(field::LICENSE_URL)).ok()?;
    (url.scheme() == "https" && url.has_host() && url.username().is_empty() && url.password().is_none()).then(|| url.to_string())
}

mod fetch;
pub use fetch::Transfers;
pub(crate) use fetch::{Fetching, megabytes};
#[cfg(test)]
pub(crate) use fetch::one_fetching_test;

pub(crate) fn model(kind: &str, device: &HostDevice) -> Option<Arc<Model>> {
    models(device).find(|m| m.kind == kind)
}

/// Everything of one model on this device, under the app's folder: a folder for each version of it.
pub(super) fn home(dir: &str, m: &Model) -> PathBuf {
    Path::new(dir).join("models").join(&m.kind)
}
/// Where the version the catalogue now names is kept.
pub(super) fn version_folder(dir: &str, m: &Model) -> PathBuf {
    home(dir, m).join(&m.version)
}
/// Left in a version's folder when every file of it has been fetched and checked: it says the folder is whole
/// without the catalogue row it was fetched by, which may since have moved on.
pub(super) const WHOLE: &str = ".whole";

/// The version the catalogue names is on this device, whole: each file was checked against its hash before
/// it took its name.
pub(crate) fn current(dir: &str, m: &Model) -> bool {
    m.files.iter().all(|airband_core::catalog::ModelFile { path: to, size, .. }| std::fs::metadata(version_folder(dir, m).join(to)).is_ok_and(|f| f.is_file() && f.len() == *size))
}

/// How many bytes of the version the catalogue names are still to come: those of each file not here whole.
pub(crate) fn owed(dir: &str, m: &Model) -> u64 {
    m.files.iter().filter(|f| std::fs::metadata(version_folder(dir, m).join(&f.path)).map_or(true, |h| !h.is_file() || h.len() != f.size)).map(|f| f.size).sum()
}

/// Where to run the model from: the version the catalogue names when it is here whole; else a version
/// fetched earlier, which stays in use until the new one is whole. Nothing when none is here.
pub(crate) fn usable(dir: &str, m: &Model) -> Option<PathBuf> {
    if current(dir, m) {
        return Some(version_folder(dir, m));
    }
    // the one made whole last, by when its mark was written: a version's name says nothing about its order
    std::fs::read_dir(home(dir, m)).into_iter().flatten().flatten().map(|e| e.path()).filter_map(|p| std::fs::metadata(p.join(WHOLE)).and_then(|f| f.modified()).ok().map(|at| (at, p))).max_by_key(|(at, _)| *at).map(|(_, p)| p)
}

/// Where a model's files are, to run it: see [`usable`]. Before any are here, where they will be.
pub(crate) fn folder(dir: &str, m: &Model) -> PathBuf {
    usable(dir, m).unwrap_or_else(|| version_folder(dir, m))
}
/// The model can be run on this device now.
pub(crate) fn fetched(dir: &str, m: &Model) -> bool {
    usable(dir, m).is_some()
}

/// Left in a version's folder once the device has done the work its row says it does before first use
/// ([`field::PREPARE`]): it holds the build of the system it was done on, as the host says it
/// ([`crate::HostDevice::os_build`]). On another build it is done again.
pub(super) const READY: &str = ".ready";

/// The device has work of its own to do with this model before first use (its row says what, in words).
pub(crate) fn needs_preparing(m: &Model) -> bool {
    !m.told(field::PREPARE).is_empty()
}
/// That work is done for the version in use on this build of the system, or there is none to do.
pub(crate) fn prepared(dir: &str, m: &Model, os_build: &str) -> bool {
    !needs_preparing(m) || usable(dir, m).and_then(|f| airband_io::files::read_text(&f.join(READY)).ok().flatten()).is_some_and(|on| on.trim() == os_build)
}
/// Say that work is done for the version in use, on this build of the system.
pub(crate) fn mark_prepared(dir: &str, m: &Model, os_build: &str) -> bool {
    usable(dir, m).is_some_and(|f| airband_io::files::write_atomic(&f.join(READY), os_build).is_ok())
}

/// How many of its steps a host's engine has done getting the model in each folder ready, and how many there
/// are, as the engine last said ([`model_steps`]). By the folder as the engine is given it.
static STEPS: Mutex<BTreeMap<String, (u32, u32)>> = Mutex::new(BTreeMap::new());

/// A host's engine, getting the model in `folder` ready, has done `done` of its `of` steps (for a Core ML model,
/// each encoder compiled for this phone). Said once it knows how many there are (with `done` 0) and as each
/// ends. Only what the engine has done: nothing is guessed between two of them.
#[uniffi::export]
pub fn model_steps(folder: String, done: u32, of: u32) {
    STEPS.lock().unwrap_or_else(|e| e.into_inner()).insert(folder, (done.min(of), of));
}
/// How many of its steps the engine has done getting the model in `folder` ready, and of how many; nothing
/// before it has said.
pub(crate) fn steps_in(folder: &Path) -> Option<(u32, u32)> {
    STEPS.lock().unwrap_or_else(|e| e.into_inner()).get(&folder.display().to_string()).copied()
}
/// What the engine said of the model in `folder` is over: it is being got ready afresh, or it is ready.
pub(crate) fn steps_over(folder: &Path) {
    STEPS.lock().unwrap_or_else(|e| e.into_inner()).remove(&folder.display().to_string());
}

/// For a model that is got ready after its download, the part of the way to ready its download is, when its
/// row says ([`field::DOWNLOAD_PART`]): a number between 0 and 1. Nothing when it does not say one.
pub(crate) fn download_part(m: &Model) -> Option<f64> {
    m.said(field::DOWNLOAD_PART).and_then(serde_json::Value::as_f64).filter(|p| *p > 0.0 && *p < 1.0)
}
/// How long getting the model ready takes the first time at most, as measured on a phone, in minutes, when its
/// row says ([`field::PREPARE_MINUTES`]).
pub(crate) fn prepare_minutes(m: &Model) -> Option<u64> {
    m.said(field::PREPARE_MINUTES).and_then(|n| n.as_u64()).filter(|n| *n > 0)
}

/// One of the voices a voice model can speak in.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct VoiceChoice {
    /// What to pass back as the voice.
    pub name: String,
    /// What to call it where he chooses.
    pub label: String,
    /// A few words on how it sounds.
    pub about: String,
    /// A short clip of it, to hear before choosing: an address the host can fetch and play, whether or not
    /// the model is on the device yet.
    pub preview: String,
}

#[cfg(test)]
mod tests {
    use super::*;
    use airband_core::providers::Job;

    #[test]
    fn every_model_says_what_to_fetch_and_who_made_it() {
        // every model in the catalogue, whoever can run it
        let models = || airband_core::catalog::current().models.clone().into_iter();
        for m in models() {
            assert!(license_url(&m).is_some(), "missing license for {}", m.kind);
            assert!(!m.files.is_empty() && !m.credit.is_empty() && m.base.starts_with("https://"), "{}", m.kind);
            assert!(m.files.iter().all(|airband_core::catalog::ModelFile { path: to, size, sha256: sha }| !to.starts_with('/') && *size > 0 && sha.len() == 64 && sha.bytes().all(|b| b.is_ascii_hexdigit())), "{}", m.kind);
            assert_eq!(models().filter(|o| o.kind == m.kind).count(), 1, "{} is listed twice", m.kind);
        }
        // nothing is here until it is fetched
        let dir = std::env::temp_dir().join(format!("airband-models-{}", random_hex(4))).display().to_string();
        assert!(models().all(|m| !fetched(&dir, &m)));
    }

    #[test]
    fn a_model_does_not_open_a_local_file_or_an_app() {
        let mut m = (*airband_core::catalog::current().models[0]).clone();
        let key = field::LICENSE_URL.name();
        m.with.remove(key);
        assert_eq!(license_url(&m), None);
        for bad in ["file:///model", "airband://open", "http://example.com/", "https://user@example.com/"] {
            m.with.insert(key.into(), serde_json::json!(bad));
            assert_eq!(license_url(&m), None);
        }
    }

    #[test]
    fn a_form_of_a_model_names_one_of_its_job_by_its_name() {
        let rows = &airband_core::catalog::current().models;
        for m in rows.iter().filter(|m| !m.told(field::FORM_OF).is_empty()) {
            let of = rows.iter().find(|o| o.kind == m.told(field::FORM_OF)).unwrap_or_else(|| panic!("{}: a form of nothing", m.kind));
            // he is shown one model, whichever form of it runs here
            assert_eq!((&of.job, &of.name, &of.short, &of.credit), (&m.job, &m.name, &m.short, &m.credit), "{}", m.kind);
            // and it is never the one marked usual itself
            assert!(!is_usual(m), "{}", m.kind);
        }
    }

    /// A computer with no engine of its own starts with Phonon as the phone does, in the form it runs here.
    #[cfg(feature = "phonon-onnx")]
    #[test]
    fn a_computer_starts_with_the_phones_listening_model_in_its_own_form() {
        let pc = HostDevice { engines: Vec::new(), os: "windows".into(), os_version: 11, team_colours: 0, os_build: "26300".into(), kind: crate::engines::DeviceKind::Pc, ..HostDevice::default() };
        let phone = HostDevice { engines: vec!["phonon-coreml".into()], os: "ios".into(), os_version: 18, team_colours: 0, os_build: String::new(), kind: crate::engines::DeviceKind::Phone, ..HostDevice::default() };
        let (on_pc, on_phone) = (usual(&pc, Job::Ears).expect("a listening model on Windows"), usual(&phone, Job::Ears).expect("one on the phone"));
        assert_eq!(on_pc.told(field::FORM_OF), on_phone.kind);
        assert_eq!(on_pc.name, on_phone.name);
        assert_eq!(usual_row(&pc, Job::Ears).unwrap().1, None);
        // too old a Windows is told to update for the model it would have had
        let old = HostDevice { os_version: 8, ..pc };
        assert_eq!(usual_row(&old, Job::Ears).map(|(m, why)| (m.kind.clone(), why)), Some((on_pc.kind.clone(), Some(crate::engines::CannotRun::OldSystem))));
        // a computer nothing here runs it on is told of the phone's
        let linux = HostDevice { os: "linux".into(), ..old };
        assert_eq!(usual_row(&linux, Job::Ears).map(|(m, why)| (m.kind.clone(), why)), Some((on_phone.kind.clone(), Some(crate::engines::CannotRun::NotHere))));
    }

    /// The listening model's row has Core AI files for iOS 27 (`by_arch`): a phone fetches the Core ML files it
    /// always did, and from 27 the set compiled for its chip, else the portable one, in place of the Core ML
    /// encoder. Whatever it fetches is what
    /// it waits for, counts and checks.
    #[test]
    fn a_phone_fetches_core_ai_files_only_from_ios_27_and_only_its_own_chips() {
        let Some(row) = airband_core::catalog::current().models.iter().find(|m| m.by_arch.is_some()).cloned() else { return };
        let on = |os_version: u32, arch: &str| {
            let device = HostDevice { engines: vec![row.engine.clone()], os: "ios".into(), os_version, arch: arch.into(), ..HostDevice::default() };
            let m = model(&row.kind, &device).unwrap();
            assert!(m.by_arch.is_none(), "a device's own copy says only its own files");
            m.files.iter().map(|f| f.path.clone()).collect::<Vec<_>>()
        };
        let core_ml: Vec<String> = row.files.iter().map(|f| f.path.clone()).collect();
        // on 27 the Core AI set stands in for the Core ML encoder: everything else of the row is still fetched
        let replaced = |p: &String| row.by_arch.as_ref().unwrap().replaces.iter().any(|r| p.split('/').next() == Some(r.as_str()));
        let kept: Vec<String> = core_ml.iter().filter(|p| !replaced(p)).cloned().collect();
        assert!(kept.len() < core_ml.len(), "the Core ML encoder is not fetched on 27");
        let extra = |paths: Vec<String>| paths.into_iter().filter(|p| !core_ml.contains(p)).map(|p| p.split('/').next().unwrap().to_string()).collect::<std::collections::BTreeSet<_>>();
        // iOS 26: Core ML only, as before
        assert_eq!(on(26, "h16g"), core_ml);
        // iOS 27 on a chip there is a compiled set for: that set and no other
        let chip = row.by_arch.as_ref().unwrap().arch.keys().next().unwrap().clone();
        let all = on(27, &chip);
        assert_eq!(all[..kept.len()], kept[..]);
        assert_eq!(extra(all), [format!("Phonon-2.5-English.{chip}.aimodelc")].into());
        // a chip there is none for, or none said: the portable one
        assert_eq!(extra(on(27, "h99g")), ["Phonon-2.5-English.aimodel".to_string()].into());
        // a Mac on 27, whatever its chip: the portable one, as the compiled ones are the phone's
        let mac = HostDevice { engines: vec![row.engine.clone()], os: "ios".into(), os_version: 27, arch: chip.clone(), kind: crate::engines::DeviceKind::Mac, ..HostDevice::default() };
        assert_eq!(extra(model(&row.kind, &mac).unwrap().files.iter().map(|f| f.path.clone()).collect()), ["Phonon-2.5-English.aimodel".to_string()].into());
        assert_eq!(extra(on(27, "")), ["Phonon-2.5-English.aimodel".to_string()].into());
        // an app that named no chip was built without Core AI: it keeps the Core ML encoder it runs
        assert_eq!(on(27, "")[..core_ml.len()], core_ml[..]);
        // a row with none (an older catalogue): its files, on 27 as on 26
        let old = Arc::new(Model { by_arch: None, ..(*row).clone() });
        let device = HostDevice { os: "ios".into(), os_version: 27, arch: chip, ..HostDevice::default() };
        assert!(Arc::ptr_eq(&for_device(old.clone(), &device), &old));
    }

    #[test]
    fn an_update_owes_only_the_files_not_here() {
        let dir = std::env::temp_dir().join(format!("airband-models-owed-{}", random_hex(4)));
        let at = dir.display().to_string();
        let m = small("1");
        assert_eq!(owed(&at, &m), 5);
        std::fs::create_dir_all(dir.join("models/tiny/1")).unwrap();
        std::fs::write(dir.join("models/tiny/1/a.bin"), "abc").unwrap();
        assert_eq!(owed(&at, &m), 2);
        put(&dir.join("models/tiny/1"));
        assert_eq!(owed(&at, &m), 0);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// A model like one in the catalogue, with two small files.
    fn small(version: &str) -> Model {
        Model { kind: "tiny".into(), name: "Tiny".into(), short: String::new(), job: Job::Voice, engine: "ptts".into(), version: version.into(), base: "https://airband.dev/models/tiny".into(), files: vec![("a.bin".into(), 3, "0".repeat(64)).into(), ("voices/b.bin".into(), 2, "0".repeat(64)).into()], voices: Vec::new(), usual_voice: String::new(), credit: String::new(), by_arch: None, with: Default::default() }
    }
    fn put(folder: &Path) {
        std::fs::create_dir_all(folder.join("voices")).unwrap();
        std::fs::write(folder.join("a.bin"), "abc").unwrap();
        std::fs::write(folder.join("voices/b.bin"), "de").unwrap();
    }

    #[test]
    fn a_version_here_stays_in_use_until_the_new_one_is_whole() {
        let dir = std::env::temp_dir().join(format!("airband-models-{}", random_hex(4)));
        let at = dir.display().to_string();
        let (one, two) = (small("1"), small("2"));
        // version 1 is here, whole
        put(&dir.join("models/tiny/1"));
        std::fs::write(dir.join("models/tiny/1/.whole"), "").unwrap();
        assert!(fetched(&at, &one) && current(&at, &one));
        assert_eq!(folder(&at, &one), dir.join("models/tiny/1"));
        // the catalogue moves on to version 2: version 1 is still what runs, and it is known to be behind
        assert!(fetched(&at, &two) && !current(&at, &two));
        assert_eq!(folder(&at, &two), dir.join("models/tiny/1"));
        // half of version 2 changes nothing
        std::fs::create_dir_all(dir.join("models/tiny/2")).unwrap();
        std::fs::write(dir.join("models/tiny/2/a.bin"), "abc").unwrap();
        assert_eq!(folder(&at, &two), dir.join("models/tiny/1"));
        // whole: it is the one that runs
        put(&dir.join("models/tiny/2"));
        assert!(current(&at, &two));
        assert_eq!(folder(&at, &two), dir.join("models/tiny/2"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn of_two_earlier_versions_the_one_made_whole_last_runs_whatever_their_names() {
        let dir = std::env::temp_dir().join(format!("airband-models-order-{}", random_hex(4)));
        let at = dir.display().to_string();
        // "10" sorts before "9" as text; 10 was made whole after 9
        for v in ["9", "10"] {
            put(&dir.join(format!("models/tiny/{v}")));
            std::fs::write(dir.join(format!("models/tiny/{v}/.whole")), "").unwrap();
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        // the catalogue names a version not here yet
        assert_eq!(usable(&at, &small("11")), Some(dir.join("models/tiny/10")));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// The real download, from where the app gets it, every file checked against its hash. Run by hand:
    /// `AIRBAND_MODEL_DIR=<folder> AIRBAND_MODEL=phonon-2.5-en cargo test --release -p airband-radio fetches -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn fetches_a_model_whole() {
        let (dir, kind) = (std::env::var("AIRBAND_MODEL_DIR").unwrap(), std::env::var("AIRBAND_MODEL").unwrap());
        let began = std::time::Instant::now();
        // a phone that has every engine the catalogue names
        let device = HostDevice { engines: airband_core::catalog::current().models.iter().map(|m| m.engine.clone()).collect(), os: "ios".into(), os_version: u32::MAX, team_colours: 0, arch: String::new(), os_build: String::new(), kind: crate::engines::DeviceKind::Phone };
        let m = model(&kind, &device).unwrap();
        let (_one, fetching) = one_fetching_test();
        fetching.fetch(dir.clone(), &m, None).unwrap();
        assert!(fetched(&dir, &m) && fetching.progress().fraction() == 1.0);
        println!("{kind}: fetched to {} in {:.0} s", folder(&dir, &m).display(), began.elapsed().as_secs_f32());
    }
}
