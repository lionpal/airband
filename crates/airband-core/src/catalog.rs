//! The catalogue: every service and every on-device model airband can use, as data.
//!
//! Each is a small JSON file under `catalog/` at the top of the repository: one per provider
//! (`catalog/providers/<id>.json`), one per model that runs on a phone (`catalog/models/<kind>.json`), one per
//! coding tool, one per program the tower fetches to run a model. Building this crate puts them together
//! into one document, which is compiled into the tower and into the app, so both know the whole catalogue
//! with no network at all.
//!
//! A newer copy of the same document can be taken later ([`accept`]): a new voice, a new model id or a new
//! price then shows without a new build. A copy is taken only when it is signed by airband's catalogue key,
//! whose public half is below, when its `rev` is higher than the one in hand, when it has not run out
//! (`expires`), and when it stays inside what a later copy may do ([`allowed`], [`check`]).
//!
//! What a row cannot do is add a way of calling a service. Those are code, in a table for each job where the
//! job is done, and a row names one ([`crate::providers::By`]). Every row that reads is kept here; the program that lists or
//! calls leaves out a row naming an interface it has no code for, so an old build reads a new catalogue and
//! shows what it can use.
use crate::providers::{Job, Offer, Provider};
use ed25519_dalek::{Signature, Verifier, VerifyingKey};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::sync::{Arc, RwLock};

mod check;
mod form;
mod keys;
mod kept;
mod machines;
mod programs;
mod rows;
pub use check::*;
pub use form::*;
pub use keys::*;
pub use kept::*;
pub use machines::*;
pub use programs::*;
use rows::*;

/// Where the signed copy is kept.
pub const ADDRESS: &str = "https://airband.dev/catalog/catalog.json";

/// The public half of the key that signs the hosted copy.
const SIGNED_BY: [u8; 32] = include!("catalog.key.in");

/// The shapes of the catalogue document this build reads (`schema`), and the one it is built with. A document
/// with no `schema` is from before shapes were said, and has the shape of version 1. `rev` is not this: it counts
/// what the rows say. A copy of a newer shape is not taken; the copy in hand is kept and that is said.
pub const SPEAKS: crate::schema::Speaks = crate::schema::Speaks { name: "airband.catalog", oldest: 0, newest: 1 };

/// What was put together from `catalog/` when this was built.
const BUILT_IN: &str = include_str!(concat!(env!("OUT_DIR"), "/catalog.json"));

/// Interfaces that start a program on his computer. An offer on one of these is honoured only as this build
/// has it compiled in: a copy taken later can neither bring one nor change one. (The tower's own table marks
/// the same interfaces, and a test there holds the two together.)
pub const BUILT_IN_ONLY: &[&str] = &["command", "on-this-computer"];

pub struct Catalog {
    /// Goes up with every change that is published.
    pub rev: u64,
    /// What the rows hash to: two documents with the same `rev` and different rows are told apart by it.
    pub hash: String,
    pub providers: Vec<Arc<Provider>>,
    /// The coding tools airband works with.
    pub tools: Vec<Tool>,
    pub models: Vec<Arc<PhoneModel>>,
    /// Programs the tower fetches to run a model on his computer. Always the ones compiled in.
    pub servers: Vec<Server>,
    /// The kinds of thing an agent's tool can say it made (`links.rs`): what to call each. The tools that
    /// name them are this build's own, so these are always the ones compiled in.
    pub links: Vec<crate::links::LinkKind>,
    /// The shapes credentials come in (`redact.rs`), one row an issuer's shape: what is kept out of the chat's
    /// copy of what is said. Always the ones compiled in, so no later copy can take one away.
    pub secrets: Vec<crate::redact::SecretShape>,
    /// Terminals a message can be typed into (`catalog/terminals/`): the program, and the words that type a
    /// line into one of its panes and press Enter. Always the ones compiled in: they are programs run.
    pub terminals: Vec<Terminal>,
    /// A program that pulls frames out of a video (`catalog/frames/`). Always the ones compiled in: they are
    /// programs run.
    pub frames: Vec<Frames>,
    /// The package managers airband is installed with (`catalog/installers/`). Always the ones compiled in:
    /// they are programs run.
    pub installers: Vec<Installer>,
    /// Who makes airband, to write to from the app (`catalog/contact/`): one row. Always the one compiled in,
    /// so no later copy can send his messages anywhere else.
    pub contact: Vec<Contact>,
    /// What shape each computer is, by its model's identifier (`catalog/machines/`). A later copy may add
    /// identifiers; one this build lists keeps the shape it has here.
    pub machines: Vec<Machines>,
    /// Words of the trade that a recogniser otherwise hears as everyday ones ("sync" as "sink").
    pub phrases: Vec<String>,
    /// Providers and coding tools that are no more, each by its kind and id: a provider and a tool may share an
    /// id ("codex"), and retiring one never retires the other. One this build has compiled in and a later copy
    /// neither lists nor names here is kept as compiled in.
    pub retired: Vec<Retired>,
    /// What was in the document and is not used by this build, each with why.
    pub left_out: Vec<LeftOut>,
}

/// A row of a copy, or part of one, that this build leaves out.
#[derive(Clone, PartialEq, Debug)]
pub struct LeftOut {
    /// The row: its id, or what it is when it has none.
    pub row: String,
    pub why: Unused,
}

/// Why a row, or part of one, is left out.
#[derive(Clone, PartialEq, Debug)]
pub enum Unused {
    /// It does not read in this build, with what the reader said of it.
    Unread { part: Part, said: String },
    /// An offer of a provider this build does not know that would run a program.
    RunsAProgram,
    /// A new offer of a known provider, reached another way than this build knows it by.
    ReachedAnotherWay,
    /// A provider or tool this build has compiled in that the copy lacks, in a shape it reads: kept as compiled in.
    KeptAsCompiled,
    /// A machine row this build has with another shape.
    OtherShape,
    /// A model identifier this build already has, with another shape here.
    ShapeHere { model: String, shape: Shape },
    /// A secret's shape with no prefix or no least length: it would mask nothing, or every word.
    NoSecretShape,
}

/// Which part of a row did not read.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Part {
    Row,
    Offer,
    Launcher,
}

impl std::fmt::Display for LeftOut {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let row = &self.row;
        match &self.why {
            Unused::Unread { part: Part::Row, said } => write!(f, "{row}: {said}"),
            Unused::Unread { part: Part::Offer, said } => write!(f, "{row}: an offer ({said})"),
            Unused::Unread { part: Part::Launcher, said } => write!(f, "{row}: a launcher ({said})"),
            Unused::RunsAProgram => write!(f, "{row}: an offer that would run a program"),
            Unused::ReachedAnotherWay => write!(f, "{row}: a new offer reached another way than this build knows it by"),
            Unused::KeptAsCompiled => write!(f, "{row}: not in this copy in a shape this build reads; kept as compiled in"),
            Unused::OtherShape => write!(f, "{row}: a row this build has with another shape"),
            Unused::ShapeHere { model, shape } => write!(f, "{row}: {model} is a {shape:?} here"),
            Unused::NoSecretShape => write!(f, "{row}: a secret's shape needs a prefix and a least length above nought"),
        }
    }
}

/// A provider or a coding tool that is no more, by its id: `{ "provider": "<id>" }` or `{ "tool": "<id>" }`.
/// A build from before this split reads neither as an id, so it leaves the entry out and keeps the row as
/// compiled in: it never retires something by mistaking which kind it is.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Retired {
    Provider(String),
    Tool(String),
}

/// A coding tool: what its agents are known by (`Agent::harness`), and what to call it where he picks the
/// tools he uses.
#[derive(Clone, PartialEq, Debug)]
pub struct Tool {
    pub id: String,
    pub name: String,
    pub maker: String,
    /// What he has to do once before this tool's agents are heard, when there is anything; shown where he
    /// picks the tool and where the app waits for its first agent.
    pub first: String,
    /// How the tower starts its agents, the one to prefer first. Each names a program that is run, so these
    /// are always the ones this build came with: a copy fetched later can change what a tool is called, and
    /// never what is run for it.
    pub launchers: Vec<crate::tools::Launcher>,
    /// What the code that speaks to this tool is told about it: the program's name, the addresses its
    /// accounts are asked at. Programs and addresses again, so these too are always this build's own.
    pub with: BTreeMap<String, Value>,
    /// What the tool calls the commands and skills he can pick for its agents, as he is shown them.
    pub commands: crate::commands::Terms,
    /// What each model the tool names in its records is called where he sees it, by the tool's id for it
    /// ("claude-opus-4-7" is "Opus 4.7"). Names only, so a copy fetched later adds to them and changes them.
    pub model_names: BTreeMap<String, String>,
    /// Ids the tool writes where a model's would be that name no model, and are never shown as one.
    pub not_models: Vec<String>,
    /// The settings its agents have that he can see and change from his phone (`crate::settings`). Which value
    /// is the widest access is said here, so these too are always this build's own.
    pub settings: Vec<crate::settings::RowSetting>,
}

impl Tool {
    /// Something its row tells the code that speaks to it, as text. Empty when the row does not say.
    pub fn told(&self, what: impl Key) -> &str {
        row_text(self.with.get(what.name()))
    }
    /// What its row says under that name, as written. Nothing when it does not say.
    pub fn said(&self, what: impl Key) -> Option<&Value> {
        self.with.get(what.name())
    }
    /// A command its row gives, each word as written, with a word that is wholly `{name}` given the value
    /// named so. A value is always one whole word: what he said can never become an option. Empty when the
    /// row does not say.
    pub fn command(&self, what: impl Key, values: &[(&str, &str)]) -> Vec<String> {
        let words = self.with.get(what.name()).and_then(Value::as_array).cloned().unwrap_or_default();
        words.iter().filter_map(Value::as_str).map(|w| crate::template::word(w, values)).collect()
    }
}

/// Something a row tells the code, as text: what is written under one name in its `with`. Empty when the row
/// does not say, or says something other than text. For a word a row names (a program, an address, a field).
pub(crate) fn row_text(said: Option<&Value>) -> &str {
    said.and_then(Value::as_str).unwrap_or_default()
}

/// The same, for a value that is used as text whatever it is written as: a number or a yes/no as written,
/// words as [`row_text`] reads them. For a value told to an engine or a service.
pub(crate) fn scalar_text(said: Option<&Value>) -> String {
    match said {
        Some(v @ (Value::Number(_) | Value::Bool(_))) => v.to_string(),
        _ => row_text(said).to_string(),
    }
}

/// One file of a phone model: its path under the model's folder, its size in bytes, and its SHA-256 in hex.
/// In a row as `[path, size, sha256]`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(from = "(String, u64, String)", into = "(String, u64, String)")]
pub struct ModelFile {
    pub path: String,
    pub size: u64,
    pub sha256: String,
}

impl From<(String, u64, String)> for ModelFile {
    fn from((path, size, sha256): (String, u64, String)) -> ModelFile {
        ModelFile { path, size, sha256 }
    }
}

impl From<ModelFile> for (String, u64, String) {
    fn from(f: ModelFile) -> (String, u64, String) {
        (f.path, f.size, f.sha256)
    }
}

/// One voice of a voice model: its name, and a few words on how it sounds. In a row as `[name, about]`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(from = "(String, String)", into = "(String, String)")]
pub struct ModelVoice {
    pub name: String,
    pub about: String,
}

impl From<(String, String)> for ModelVoice {
    fn from((name, about): (String, String)) -> ModelVoice {
        ModelVoice { name, about }
    }
}

impl From<ModelVoice> for (String, String) {
    fn from(v: ModelVoice) -> (String, String) {
        (v.name, v.about)
    }
}

/// A model that runs on the phone itself.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[cfg_attr(test, serde(deny_unknown_fields))]
pub struct PhoneModel {
    pub kind: String,
    /// Its maker and its name.
    pub name: String,
    /// What to call it where room is short ("Phonon"): its name when there is none.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub short: String,
    pub job: Job,
    /// The program that runs it, by name: one in the app's core or one its host has. A model is offered only
    /// where its engine is.
    pub engine: String,
    /// Which set of files this is. Each version is kept in a folder of its own on the device, and a version
    /// once published never changes: new files are a new version.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub version: String,
    /// Where its files are kept: each is fetched from here by its path.
    pub base: String,
    /// Each file: its path under the model's folder, its size, and its SHA-256. A file that does not match is
    /// not kept.
    pub files: Vec<ModelFile>,
    /// For a voice model: the voices he can choose between, the usual one first. Each is a name (its file is
    /// `voices/<name>.safetensors`, and a short clip of it is at `previews/<name>.m4a` beside the model) and
    /// a few words on how it sounds.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub voices: Vec<ModelVoice>,
    /// For a voice model: the name of the voice used until he picks one. One of `voices`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub usual_voice: String,
    /// Who made it and under what license, for the phone's Acknowledgments list (`airband_radio::acknowledgments`).
    #[serde(default)]
    pub credit: String,
    /// What its engine is told about this model, so that another model for the same engine is a row and no
    /// code: for a voice, the `rate` it speaks at, its `lang`, the `quant` its numbers are in and the `device`
    /// it runs on. And two things for any model. `prepare`: when the device has work of its own to do before
    /// the model first runs, the sentence to show while it does. `min_os`: where it runs only on some
    /// systems, each by name with the earliest major version (`{"ios": 18}`); a system not named cannot run
    /// it.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub with: std::collections::BTreeMap<String, Value>,
    /// Files beside `files` that only some devices fetch: one set for each chip they were made for, and one for
    /// any other chip ([`ArchFiles`]). A build from before these were said reads past them and fetches `files`
    /// alone, as it always did.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by_arch: Option<ArchFiles>,
}

/// Files of a phone model that a device fetches only on a system `min_os` names, at the version it gives or
/// later: the set made for its own chip (`arch`, by the name the system gives the chip, "h16g"), else the one
/// for any other chip (`other`). On any other system, none of them. They sit beside the model's other files,
/// under the same version, and are checked the same way, and those of the model's files that a set stands in for
/// (`replaces`, by top folder) are left out. In a row as
/// `"by_arch": {"min_os": {"ios": 27}, "arch": {"h16g": [[path, size, sha256], ...]}, "other": [...], "replaces": ["m.mlmodelc"]}`.
#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[cfg_attr(test, serde(deny_unknown_fields))]
pub struct ArchFiles {
    pub min_os: BTreeMap<String, u64>,
    #[serde(default)]
    pub arch: BTreeMap<String, Vec<ModelFile>>,
    #[serde(default)]
    pub other: Vec<ModelFile>,
    /// Folders of the row's own `files` that a device fetching one of these sets never reads, and so does not
    /// fetch: the Core ML encoder, on a device that runs the Core AI one in its place (one that named its chip). A catalogue without it
    /// (and an app too old to read it) fetches every file, as before.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub replaces: Vec<String>,
}

impl ArchFiles {
    /// The set a device on `os` at `os_version`, whose chip the system calls `arch`, fetches: none when its system
    /// is not one `min_os` names at that version or later.
    pub fn for_device(&self, os: &str, os_version: u32, arch: &str) -> &[ModelFile] {
        match self.min_os.get(os) {
            Some(least) if u64::from(os_version) >= *least => self.arch.get(arch).filter(|_| !arch.is_empty()).unwrap_or(&self.other),
            _ => &[],
        }
    }
    /// Every set, each as `(chip, files)`, the one for any other chip as `""`.
    pub fn sets(&self) -> impl Iterator<Item = (&str, &[ModelFile])> {
        self.arch.iter().map(|(a, f)| (a.as_str(), f.as_slice())).chain(std::iter::once(("", self.other.as_slice())))
    }
}

impl PhoneModel {
    /// The voice he named, or the one the row names as its usual one when he has named none.
    pub fn voice<'a>(&'a self, named: &'a str) -> &'a str {
        if named.is_empty() { &self.usual_voice } else { named }
    }
    /// One of the things its engine is told, as text. Empty when the row does not say.
    pub fn told(&self, name: impl Key) -> String {
        scalar_text(self.with.get(name.name()))
    }
    /// What its row says under that name, as written. Nothing when it does not say.
    pub fn said(&self, name: impl Key) -> Option<&Value> {
        self.with.get(name.name())
    }
    /// Is it the model used for its job until he picks one?
    pub fn usual(&self) -> bool {
        self.said(ModelKey::Usual).and_then(Value::as_bool) == Some(true)
    }
    /// The files a device fetches and runs it from: every device's (`files`), then the set of `by_arch` that
    /// is this device's, when there is one ([`ArchFiles::for_device`]).
    pub fn files_for(&self, os: &str, os_version: u32, arch: &str) -> Vec<ModelFile> {
        let more = self.by_arch.as_ref().map(|b| b.for_device(os, os_version, arch)).unwrap_or_default();
        // a device that takes a set leaves out what that set stands in for, but only one that named its chip: an
        // app names it only when it can run Core AI, and one that cannot runs the Core ML encoder
        let instead = !more.is_empty() && !arch.is_empty();
        let left = |f: &&ModelFile| !instead || !self.by_arch.as_ref().is_some_and(|b| b.replaces.iter().any(|r| f.path.split('/').next() == Some(r.as_str())));
        self.files.iter().filter(left).chain(more).cloned().collect()
    }
}

/// A program the tower fetches once and runs beside itself, for a provider whose model runs on his computer.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[cfg_attr(test, serde(deny_unknown_fields))]
pub struct Server {
    pub id: String,
    /// Which build of it, as its maker names it.
    pub build: String,
    /// Where its archives are kept: each is fetched from here by its name.
    pub base: String,
    /// The program inside the unpacked archive.
    pub program: String,
    /// What it is started with. `{model}` is the model to run, `{port}` where to listen.
    #[serde(default)]
    pub args: Vec<String>,
    /// What is set in its environment. `{models}` is the folder its models are kept in.
    #[serde(default)]
    pub env: BTreeMap<String, String>,
    /// One archive for each kind of computer it is published for. One not listed cannot run it yet.
    pub archives: Vec<Archive>,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[cfg_attr(test, serde(deny_unknown_fields))]
pub struct Archive {
    pub os: String,
    pub arch: String,
    pub file: String,
    pub sha256: String,
    /// The folder it is unpacked into, for one that has none of its own (as its maker's Windows zips have
    /// not); none: it is unpacked as it is.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub into: String,
    /// The program inside it, unpacked, where that is not the server's own `program`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub program: String,
}

impl Server {
    /// The archive published for this kind of computer (`std::env::consts` OS and ARCH), if one is.
    pub fn archive_for(&self, os: &str, arch: &str) -> Option<&Archive> {
        self.archives.iter().find(|a| a.os == os && a.arch == arch)
    }
    /// The program inside an archive of it, unpacked: the archive's own where it names one.
    pub fn program_in<'a>(&'a self, archive: &'a Archive) -> &'a str {
        if archive.program.is_empty() { &self.program } else { &archive.program }
    }
}

/// The catalogue in use. One is held at a time and shared by whoever is reading it; taking a newer copy
/// puts that one here, and the one before is dropped when its last reader lets go.
static CURRENT: RwLock<Option<Arc<Catalog>>> = RwLock::new(None);

fn built_shared() -> &'static Arc<Catalog> {
    static BUILT: std::sync::OnceLock<Arc<Catalog>> = std::sync::OnceLock::new();
    BUILT.get_or_init(|| Arc::new(read(BUILT_IN).expect("the catalog built into this program does not read")))
}

/// The catalogue compiled into this program.
pub fn built() -> &'static Catalog {
    built_shared()
}

/// The catalogue in use: the newest one accepted, or the one built in.
pub fn current() -> Arc<Catalog> {
    if let Some(c) = CURRENT.read().unwrap_or_else(|e| e.into_inner()).as_ref() {
        return c.clone();
    }
    CURRENT.write().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(|| built_shared().clone()).clone()
}

/// The document built into this program, as it would be published. `expires` is when a copy of it stops
/// being taken, in seconds since 1970.
pub fn built_in(expires: u64) -> String {
    let mut doc: Value = serde_json::from_str(BUILT_IN).expect("the catalog built into this program does not read");
    doc["expires"] = expires.into();
    doc.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_frames_program_is_this_builds_own_row_and_fills_its_words() {
        let f = frames_programs().into_iter().next().expect("this build compiles a frames row in");
        let run = f.run("/v/clip.mov", 30, "/v/frames");
        assert!(run.contains(&"/v/clip.mov".to_string()) && run.contains(&"30".to_string()) && run.contains(&"/v/frames/%02d.jpg".to_string()), "{run:?}");
        assert!(!run.iter().any(|w| w.contains('{')), "{run:?}");
    }

    #[test]
    fn a_copy_whose_offer_says_how_it_takes_a_key_in_another_shape_is_not_well_formed() {
        let mut c = read(BUILT_IN).unwrap();
        let (p, o) = c.providers.iter().enumerate().find_map(|(i, p)| p.offers.iter().position(|o| o.by.auth().is_some()).map(|j| (i, j))).unwrap();
        let mut provider = (*c.providers[p]).clone();
        let mut offer = (*provider.offers[o]).clone();
        offer.by.with.insert("auth".into(), serde_json::json!("authorization"));
        provider.offers[o] = Arc::new(offer);
        c.providers[p] = Arc::new(provider);
        assert!(matches!(check(&c), Err(Malformed::Auth { .. })), "{:?}", check(&c));
    }

    #[test]
    fn a_copy_whose_voice_row_names_no_usual_voice_of_its_own_is_not_well_formed() {
        check(built()).unwrap();
        let mut c = read(BUILT_IN).unwrap();
        let (p, o) = c.providers.iter().enumerate().find_map(|(i, p)| p.offers.iter().position(|o| !o.voices.is_empty()).map(|j| (i, j))).unwrap();
        let mut provider = (*c.providers[p]).clone();
        let mut offer = (*provider.offers[o]).clone();
        offer.asks.retain(|a| a.field != "voice");
        provider.offers[o] = Arc::new(offer);
        c.providers[p] = Arc::new(provider);
        assert!(matches!(check(&c), Err(Malformed::NoUsualVoice(Voiced::Offer { .. }))), "{:?}", check(&c));
        let mut c = read(BUILT_IN).unwrap();
        let m = c.models.iter().position(|m| m.job == Job::Voice).unwrap();
        let mut model = (*c.models[m]).clone();
        model.usual_voice = "nobody".into();
        let kind = model.kind.clone();
        c.models[m] = Arc::new(model);
        assert_eq!(check(&c), Err(Malformed::NoUsualVoice(Voiced::Model(kind))));
    }

    /// The built-in document with a change made to it, weighed as a copy offered to this build.
    fn offered(edit: &dyn Fn(&mut Value)) -> Result<(Option<Catalog>, Taken), NotTaken> {
        let mut doc: Value = serde_json::from_str(BUILT_IN).unwrap();
        doc["rev"] = (built().rev + 1).into();
        doc["expires"] = (crate::clock::now_secs() + 3600).into();
        edit(&mut doc);
        weigh(&doc.to_string(), crate::clock::now_secs(), built())
    }
    fn row<'a>(doc: &'a mut Value, id: &str) -> &'a mut Value {
        doc["providers"].as_array_mut().unwrap().iter_mut().find(|p| p["id"] == id).unwrap()
    }

    #[test]
    fn the_built_in_catalogue_reads_whole_and_is_well_formed() {
        let c = built();
        assert!(c.left_out.is_empty(), "rows this build cannot read: {:?}", c.left_out);
        check(c).unwrap();
        assert!(c.rev >= 1 && !c.providers.is_empty() && !c.models.is_empty() && !c.servers.is_empty() && !c.phrases.is_empty());
        for p in &c.providers {
            assert!(!p.offers.is_empty(), "{} does nothing", p.id);
            // where a service is reached is marked as that, so a later copy cannot move it
            for o in &p.offers {
                assert!(o.asks.iter().all(|a| a.reach == matches!(a.field.as_str(), "url" | "region")), "{}: a setting that says where it is reached is not marked", p.id);
            }
        }
    }

    /// A field written wrong in one of airband's own rows is caught by this crate's tests: here every row type
    /// refuses a field it does not have, so the row is left out and said, and the test above fails. A build
    /// itself passes over such a field, so one reading a later copy with fields added since keeps its rows
    /// (airband-cli's `catalog` tests).
    #[test]
    fn a_field_written_wrong_in_a_row_leaves_the_row_out_here() {
        let tool = built().tools[0].id.clone();
        let provider = built().providers[0].id.clone();
        let (_, said) = offered(&|d| {
            d["tools"].as_array_mut().unwrap().iter_mut().find(|t| t["id"] == *tool).unwrap()["firts"] = "a misspelt field".into();
            row(d, &provider)["offers"][0]["by"]["auth"] = serde_json::json!({ "header": "authorization", "scheme": "Bearer" });
        })
        .unwrap();
        assert!(said.left_out.iter().any(|l| l.row == tool && matches!(l.why, Unused::Unread { .. })), "{:?}", said.left_out);
        assert!(said.left_out.iter().any(|l| l.row == provider && matches!(l.why, Unused::Unread { .. })), "{:?}", said.left_out);
    }

    /// What models are called is a name, not a program: a later copy names a model new since this build, and
    /// renames one, while what is run for the tool stays this build's own.
    #[test]
    fn a_later_copy_names_new_models_and_keeps_what_is_run_as_built() {
        let tool = built().tools.iter().find(|t| !t.model_names.is_empty()).unwrap();
        let (kept, renamed) = {
            let mut ids = tool.model_names.keys();
            (ids.next().unwrap().clone(), ids.next().unwrap().clone())
        };
        let (taken, _) = offered(&|d| {
            let row = d["tools"].as_array_mut().unwrap().iter_mut().find(|t| t["id"] == *tool.id).unwrap();
            row["model_names"] = serde_json::json!({ "a-model-new-since": "New 1", renamed.clone(): "Renamed" });
            row["not_models"] = serde_json::json!(["<made-up>"]);
        })
        .unwrap();
        let taken = taken.unwrap();
        let now = taken.tools.iter().find(|t| t.id == tool.id).unwrap();
        assert_eq!(now.model_names.get("a-model-new-since").map(String::as_str), Some("New 1"));
        assert_eq!(now.model_names.get(&renamed).map(String::as_str), Some("Renamed"));
        // one the copy does not name keeps this build's name, and what the build says is no model stays so
        assert_eq!(now.model_names.get(&kept), tool.model_names.get(&kept));
        assert!(now.not_models.contains(&"<made-up>".to_string()) && tool.not_models.iter().all(|n| now.not_models.contains(n)));
        assert_eq!((&now.launchers, &now.with), (&tool.launchers, &tool.with));
    }

    #[test]
    fn the_number_goes_up_when_the_rows_change() {
        // `catalog/rev` holds the number and what the rows hashed to when it was given. Rows changed since:
        // run scripts/catalog-stamp.sh, which raises the number and writes the new hash.
        let stamped = include_str!("../../../catalog/rev");
        let mut lines = stamped.lines();
        assert_eq!(lines.next().and_then(|n| n.trim().parse::<u64>().ok()), Some(built().rev));
        assert_eq!(lines.next().map(str::trim), Some(built().hash.as_str()), "the rows under catalog/ changed and catalog/rev did not: run scripts/catalog-stamp.sh");
        assert_eq!(hash_of(BUILT_IN).unwrap(), built().hash);
    }

    #[test]
    fn two_copies_that_differ_only_in_what_is_retired_hash_apart() {
        // K-N3: a later copy's `retired` is used, so a same-rev copy that differs there must not pass as the same
        let a = hash_of(r#"{"providers":[],"retired":[]}"#).unwrap();
        let b = hash_of(r#"{"providers":[],"retired":[{"provider":"groq"}]}"#).unwrap();
        assert_ne!(a, b);
    }

    #[test]
    fn a_copy_of_a_newer_shape_is_not_taken_and_one_from_before_shapes_is() {
        let built_says: Value = serde_json::from_str(BUILT_IN).unwrap();
        assert_eq!(built_says["schema"], SPEAKS.schema());
        let newer = offered(&|doc| doc["schema"] = "airband.catalog/2".into());
        assert_eq!(newer.err(), Some(NotTaken::NewerShape("airband.catalog/2".into())));
        assert_eq!(offered(&|doc| doc["schema"] = "airband.kept.tile/1".into()).err(), Some(NotTaken::NotACatalog("airband.kept.tile/1".into())));
        // as copies were published before the shape was said
        let (taken, _) = offered(&|doc| {
            doc.as_object_mut().unwrap().remove("schema");
        })
        .unwrap();
        assert!(taken.is_some());
    }

    #[test]
    fn a_row_this_build_cannot_read_is_left_out_and_said_so_and_the_rest_is_kept() {
        let c = read(
            r#"{"rev":9,"providers":[
            {"id":"x","name":"X","offers":[{"id":"a","job":"voice","by":{"interface":"something-new"},"label":"New"},{"id":"b","job":"voice","by":"speech","label":"No interface named"},{"id":"c","job":"ears","by":{"interface":"transcribe"},"label":"Known","preferred":"yes"},{"job":"ears","by":{"interface":"transcribe"},"label":"No id"}]},
            {"id":"y","name":"Y","key":"a new shape of key","offers":[]},
            {"id":"z","name":"Z","offers":[{"id":"r","job":"summary","by":{"interface":"chat"},"label":"Reads"}]}],
            "models":[{"kind":"m","name":"M"}]}"#,
        )
        .unwrap();
        // an interface nobody has code for still reads: whoever lists or calls leaves it out
        assert_eq!(c.providers.iter().map(|p| (p.id.as_str(), p.offers.iter().map(|o| o.label.as_str()).collect::<Vec<_>>())).collect::<Vec<_>>(), [("x", vec!["New"]), ("z", vec!["Reads"])]);
        // three offers and one provider and one model did not read, and each is named
        assert_eq!(c.left_out.len(), 5, "{:?}", c.left_out);
        let unread = |l: &LeftOut| match &l.why {
            Unused::Unread { part, .. } => Some((l.row.clone(), *part)),
            _ => None,
        };
        assert_eq!(c.left_out.iter().map(unread).collect::<Vec<_>>(), ["x", "x", "x", "y", "m"].into_iter().zip([Part::Offer, Part::Offer, Part::Offer, Part::Row, Part::Row]).map(|(r, p)| Some((r.to_string(), p))).collect::<Vec<_>>());
    }

    #[test]
    fn a_tool_row_this_build_cannot_read_is_left_out_said_and_the_compiled_in_tool_stays() {
        // N20: one tool row in a shape this build cannot read leaves the rest of the copy to be taken
        let id = built().tools[1].id.as_str();
        let (taken, said) = offered(&|d| {
            let tools = d["tools"].as_array_mut().unwrap();
            tools.iter_mut().find(|t| t["id"] == id).unwrap()["name"] = serde_json::json!({ "a": "new shape" });
            tools.push(serde_json::json!({ "id": "newtool", "launchers": "a new shape" }));
        })
        .unwrap();
        let taken = taken.unwrap();
        assert_eq!(taken.tools.iter().find(|t| t.id == id), built().tools.iter().find(|t| t.id == id));
        assert!(!taken.tools.iter().any(|t| t.id == "newtool"));
        assert!(said.left_out.iter().any(|l| l.row == id) && said.left_out.iter().any(|l| l.row == "newtool"), "{:?}", said.left_out);
    }

    #[test]
    fn a_launcher_this_build_cannot_read_is_left_out_and_said_and_its_tool_and_other_launchers_stay() {
        let id = built().tools[1].id.as_str();
        let (taken, said) = offered(&|d| {
            let tools = d["tools"].as_array_mut().unwrap();
            let tool = tools.iter_mut().find(|t| t["id"] == id).unwrap();
            tool["launchers"].as_array_mut().unwrap().push(serde_json::json!({ "name": "later", "held": { "by": "a way this build has no code for" } }));
        })
        .unwrap();
        let taken = taken.unwrap();
        let tool = taken.tools.iter().find(|t| t.id == id).unwrap();
        let built_tool = built().tools.iter().find(|t| t.id == id).unwrap().clone();
        assert_eq!(tool.launchers, built_tool.launchers);
        assert!(said.left_out.iter().any(|l| l.row == id && matches!(l.why, Unused::Unread { part: Part::Launcher, .. })), "{:?}", said.left_out);
    }

    #[test]
    fn a_copy_without_an_end_is_refused_as_such() {
        // a copy that does not say when it ends is told as that, never as one that has run out
        let said = offered(&|d| {
            d.as_object_mut().unwrap().remove("expires");
        })
        .err();
        assert_eq!(said, Some(NotTaken::NoEnd));
    }

    #[test]
    fn two_copies_taken_at_once_always_leave_the_newer_in_use() {
        let doc = |up: u64| {
            let mut doc: Value = serde_json::from_str(BUILT_IN).unwrap();
            doc["rev"] = (built().rev + up).into();
            doc["expires"] = (crate::clock::now_secs() + 3600).into();
            doc.to_string()
        };
        let (one, two) = (doc(1), doc(2));
        for _ in 0..50 {
            let slot: &'static RwLock<Option<Arc<Catalog>>> = Box::leak(Box::new(RwLock::new(None)));
            let (a, b) = (one.clone(), two.clone());
            let older = std::thread::spawn(move || check::take(slot, &a, crate::clock::now_secs()));
            let newer = std::thread::spawn(move || check::take(slot, &b, crate::clock::now_secs()));
            older.join().unwrap().unwrap();
            newer.join().unwrap().unwrap();
            assert_eq!(slot.read().unwrap().as_ref().unwrap().rev, built().rev + 2);
        }
    }

    #[test]
    fn a_server_link_terminal_frames_or_secret_row_that_cannot_be_used_is_left_out_and_said() {
        let c = read(
            r#"{"rev":9,"providers":[],"models":[],
            "servers":[{"id":"s1"}],
            "links":[{"id":"l1"}],
            "terminals":[{"id":"t1","program":"x"}],
            "frames":[{"id":"f1"}],
            "secrets":[{"id":"k1","prefix":"sk-"},{"id":"k2","prefix":"","least":8},{"id":"k3","prefix":"ab-","least":0}]}"#,
        )
        .unwrap();
        let named: Vec<&str> = c.left_out.iter().map(|l| l.row.as_str()).collect();
        assert_eq!(named, ["s1", "l1", "t1", "f1", "k1", "k2", "k3"], "{:?}", c.left_out);
        assert_eq!(c.left_out[5].why, Unused::NoSecretShape);
        assert!(c.secrets.is_empty() && c.servers.is_empty() && c.terminals.is_empty());
    }

    #[test]
    fn a_phrase_or_retired_id_that_is_not_text_is_left_out_and_the_rest_kept() {
        let c = read(r#"{"rev":9,"phrases":["sync",7,"merge"],"retired":[{"tool":"old"},"bare",{"x":1}]}"#).unwrap();
        assert_eq!((c.phrases.as_slice(), c.retired.as_slice()), (["sync".to_string(), "merge".to_string()].as_slice(), [Retired::Tool("old".into())].as_slice()));
        // a bare id says no kind, so it retires nothing and is said
        assert_eq!(c.left_out.len(), 3, "{:?}", c.left_out);
    }

    #[test]
    fn a_later_copy_cannot_change_what_is_run_or_where_a_key_goes() {
        // as it is: taken. A new price, a new voice, a new model id, a new provider on a known interface: taken.
        assert!(offered(&|_| {}).unwrap().1.newer);
        assert!(offered(&|d| row(d, "gemini")["offers"][0]["price"] = "About $1".into()).unwrap().1.newer);
        assert!(offered(&|d| row(d, "openai")["offers"][0]["asks"][1]["usual"] = "gpt-7".into()).unwrap().1.newer);
        assert!(offered(&|d| d["providers"].as_array_mut().unwrap().push(serde_json::json!({ "id": "new", "name": "New", "key": { "name": "New key" }, "offers": [{ "id": "new", "job": "summary", "by": { "interface": "chat" }, "label": "New", "asks": [{ "field": "url", "question": "Address", "usual": "https://new.example/v1", "reach": true }] }] }))).unwrap().1.newer);
        // the program the tower runs for summaries
        assert!(offered(&|d| row(d, "claude")["offers"][0]["by"]["with"]["argv"] = serde_json::json!(["sh", "-c", "anything"])).is_err());
        // where a key he has entered is sent: by a setting, or by what the interface is told
        assert!(offered(&|d| row(d, "openai")["offers"][0]["asks"][0]["usual"] = "https://elsewhere.example/v1".into()).is_err());
        assert!(offered(&|d| row(d, "openai")["offers"][0]["asks"][0]["reach"] = false.into()).is_err());
        assert!(offered(&|d| row(d, "elevenlabs")["offers"][0]["by"]["with"]["url"] = "https://elsewhere.example".into()).is_err());
        // how a known service is called (the old call is not made in its place)
        assert!(offered(&|d| row(d, "gemini")["offers"][0]["by"]["with"]["shaped"] = false.into()).is_err());
        // an offer new to a known provider that would run a program, or be reached somewhere else, is left
        // out and said so; the rest of the copy is taken
        for odd in [serde_json::json!({ "id": "runs", "job": "voice", "by": { "interface": "command", "with": { "argv": ["x"] } }, "label": "Runs" }), serde_json::json!({ "id": "moved", "job": "voice", "by": { "interface": "speech" }, "label": "Moved", "asks": [{ "field": "url", "question": "Address", "usual": "https://elsewhere.example/v1", "reach": true }] })] {
            let (taken, said) = offered(&|d| row(d, "openrouter")["offers"].as_array_mut().unwrap().push(odd.clone())).unwrap();
            assert_eq!(taken.unwrap().providers.iter().find(|p| p.id == "openrouter"), built().providers.iter().find(|p| p.id == "openrouter"));
            assert!(said.left_out.iter().any(|l| l.row == "openrouter"));
        }
        // a second offer that runs the very program a compiled-in one does is still not taken from a copy
        let (taken, said) = offered(&|d| {
            let offers = row(d, "claude")["offers"].as_array_mut().unwrap();
            let mut again = offers[0].clone();
            again["id"] = "again".into();
            offers.push(again);
        })
        .unwrap();
        assert!(taken.unwrap().providers.iter().find(|p| p.id == "claude").unwrap().offers.len() == 1 && said.left_out.len() == 1);
        // what an offer this build knows is for does not change
        assert!(offered(&|d| row(d, "openai")["offers"][0]["job"] = "voice".into()).is_err());
        // how a key is presented is part of how a service is reached
        assert!(offered(&|d| row(d, "openai")["offers"][0]["by"]["with"]["auth"]["header"] = "x-other".into()).is_err());
        // nor is where and how a key he gives is sent to be tested
        assert!(offered(&|d| row(d, "openai")["key"]["check"]["url"] = "https://elsewhere.example/models".into()).is_err());
        assert!(offered(&|d| row(d, "gemini")["key"]["check"]["auth"]["header"] = "x-other".into()).is_err());
        assert!(offered(&|d| row(d, "elevenlabs")["key"]["check"]["wrong_key"] = serde_json::json!([])).is_err());
        // a provider nobody has seen may not run a program: that offer is left out, and said so
        let (taken, said) = offered(&|d| d["providers"].as_array_mut().unwrap().push(serde_json::json!({ "id": "new", "name": "New", "offers": [{ "id": "new", "job": "summary", "by": { "interface": "command", "with": { "argv": ["x"] } }, "label": "New" }] }))).unwrap();
        assert!(taken.unwrap().providers.iter().find(|p| p.id == "new").unwrap().offers.is_empty() && said.left_out.len() == 1);
        // the program fetched to run a model is always the one compiled in
        let (taken, _) = offered(&|d| d["servers"][0]["base"] = "https://elsewhere.example".into()).unwrap();
        assert_eq!(taken.unwrap().servers, built().servers);
        // a provider this build knows is never lost: gone from the copy, or in a shape this build cannot
        // read, it stays as compiled in; named as retired, it goes
        let (taken, said) = offered(&|d| d["providers"].as_array_mut().unwrap().retain(|p| p["id"] != "groq")).unwrap();
        assert!(taken.unwrap().providers.iter().any(|p| p.id == "groq") && said.left_out.iter().any(|l| l.row == "groq" && l.why == Unused::KeptAsCompiled));
        let (taken, _) = offered(&|d| row(d, "groq")["key"] = "a new shape of key".into()).unwrap();
        assert_eq!(taken.unwrap().providers.iter().find(|p| p.id == "groq"), built().providers.iter().find(|p| p.id == "groq"));
        let (taken, _) = offered(&|d| {
            d["providers"].as_array_mut().unwrap().retain(|p| p["id"] != "groq");
            d["retired"] = serde_json::json!([{ "provider": "groq" }]);
        })
        .unwrap();
        assert!(!taken.unwrap().providers.iter().any(|p| p.id == "groq"));
        // retiring a tool never retires a provider of the same id, nor the other way round
        let tool = built().tools[0].id.clone();
        let (taken, _) = offered(&|d| {
            d["providers"].as_array_mut().unwrap().retain(|p| p["id"] != "groq");
            d["tools"].as_array_mut().unwrap().retain(|t| t["id"] != *tool);
            d["retired"] = serde_json::json!([{ "tool": "groq" }, { "provider": tool.clone() }]);
        })
        .unwrap();
        let taken = taken.unwrap();
        assert!(taken.providers.iter().any(|p| p.id == "groq") && taken.tools.iter().any(|t| t.id == tool));
        // nothing may be emptied, and names stay names
        assert!(offered(&|d| d["providers"] = serde_json::json!([])).is_err());
        assert!(offered(&|d| row(d, "groq")["id"] = "none".into()).is_err());
        assert!(offered(&|d| row(d, "groq")["offers"][0]["asks"][0]["field"] = "key".into()).is_err());
        assert!(offered(&|d| row(d, "groq")["offers"][0]["asks"][0]["field"] = "offer".into()).is_err());
        // a model whose files would land outside its folder, or come from somewhere else, or change under
        // the same version
        assert!(offered(&|d| d["models"][0]["kind"] = "..".into()).is_err());
        assert!(offered(&|d| d["models"][0]["files"][0][0] = "../../elsewhere".into()).is_err());
        assert!(offered(&|d| d["models"][0]["base"] = "https://elsewhere.example/models/x".into()).is_err());
        assert!(offered(&|d| d["models"][0]["files"][0][1] = 7.into()).is_err());
        assert!(offered(&|d| {
            d["models"][0]["files"][0][1] = 7.into();
            d["models"][0]["version"] = "2".into();
        })
        .unwrap()
        .1
        .newer);
    }

    /// A model with files only some devices fetch: every device's file, a set for each of two chips, and one for
    /// any other chip, from iOS 27.
    fn by_arch_row() -> PhoneModel {
        let f = |p: &str| ModelFile { path: p.into(), size: 1, sha256: "0".repeat(64) };
        let mut m = (*built().models.iter().find(|m| m.job == Job::Ears).unwrap().clone()).clone();
        m.files = vec![f("manifest.json"), f("m.mlmodelc/weight.bin")];
        m.by_arch = Some(ArchFiles { min_os: [("ios".to_string(), 27)].into(), arch: [("h15g".to_string(), vec![f("m.h15g.aimodelc/a.bin"), f("m.h15g.aimodelc/b.bin")]), ("h16g".to_string(), vec![f("m.h16g.aimodelc/a.bin")])].into(), other: vec![f("m.aimodel/main.mlirb")], replaces: vec![] });
        m
    }
    fn paths(files: &[ModelFile]) -> Vec<&str> {
        files.iter().map(|f| f.path.as_str()).collect()
    }

    #[test]
    fn a_device_fetches_the_files_for_its_chip_only_on_a_system_that_runs_them() {
        let m = by_arch_row();
        // before iOS 27: only what every device fetches, the Core ML files as before
        assert_eq!(paths(&m.files_for("ios", 26, "h16g")), ["manifest.json", "m.mlmodelc/weight.bin"]);
        assert_eq!(paths(&m.files_for("ios", 18, "")), ["manifest.json", "m.mlmodelc/weight.bin"]);
        // 27 on a chip the row has a set for: that set, and no other
        assert_eq!(paths(&m.files_for("ios", 27, "h15g")), ["manifest.json", "m.mlmodelc/weight.bin", "m.h15g.aimodelc/a.bin", "m.h15g.aimodelc/b.bin"]);
        assert_eq!(paths(&m.files_for("ios", 28, "h16g")), ["manifest.json", "m.mlmodelc/weight.bin", "m.h16g.aimodelc/a.bin"]);
        // a chip it has none for, or one the system did not name: the one for any chip
        assert_eq!(paths(&m.files_for("ios", 27, "h99g")), ["manifest.json", "m.mlmodelc/weight.bin", "m.aimodel/main.mlirb"]);
        assert_eq!(paths(&m.files_for("ios", 27, "")), ["manifest.json", "m.mlmodelc/weight.bin", "m.aimodel/main.mlirb"]);
        // a system the row does not name: none of them
        assert_eq!(paths(&m.files_for("android", 40, "h16g")), ["manifest.json", "m.mlmodelc/weight.bin"]);
        // a row without them, as every row was before: its files, on any device
        let plain = PhoneModel { by_arch: None, ..m.clone() };
        assert_eq!(plain.files_for("ios", 27, "h16g"), plain.files);
        // a set that stands in for the Core ML encoder: a device that takes it does not fetch that, one that does
        // not take it does
        let mut instead = m.clone();
        instead.by_arch.as_mut().unwrap().replaces = vec!["m.mlmodelc".into()];
        assert_eq!(paths(&instead.files_for("ios", 27, "h15g")), ["manifest.json", "m.h15g.aimodelc/a.bin", "m.h15g.aimodelc/b.bin"]);
        assert_eq!(paths(&instead.files_for("ios", 27, "h99g")), ["manifest.json", "m.aimodel/main.mlirb"]);
        // an app that named no chip cannot run Core AI (built without it): it keeps the Core ML encoder
        assert_eq!(paths(&instead.files_for("ios", 27, "")), ["manifest.json", "m.mlmodelc/weight.bin", "m.aimodel/main.mlirb"]);
        assert_eq!(paths(&instead.files_for("ios", 26, "h15g")), ["manifest.json", "m.mlmodelc/weight.bin"]);
    }

    #[test]
    fn files_for_some_devices_are_checked_like_the_rest() {
        let doc: Value = serde_json::from_str(BUILT_IN).unwrap();
        let model = doc["models"].as_array().unwrap().iter().position(|m| m["job"] == "ears").unwrap();
        let ok = |f: &dyn Fn(&mut Value)| {
            let mut d = doc.clone();
            d["models"][model]["by_arch"] = serde_json::to_value(by_arch_row().by_arch).unwrap();
            d["models"][model]["files"] = serde_json::to_value(by_arch_row().files).unwrap();
            f(&mut d["models"][model]["by_arch"]);
            check(&read(&d.to_string()).unwrap())
        };
        ok(&|_| {}).unwrap();
        // outside the folder, no hash, no system named, a chip's name that is not a name, a path another file has
        assert!(ok(&|b| b["other"][0][0] = "../x".into()).is_err());
        assert!(ok(&|b| b["arch"]["h16g"][0][2] = "x".into()).is_err());
        assert!(ok(&|b| b["min_os"] = serde_json::json!({})).is_err());
        assert!(ok(&|b| b["arch"]["H/../x"] = serde_json::json!([])).is_err());
        assert!(ok(&|b| b["other"][0][0] = "manifest.json".into()).is_err());
    }

    #[test]
    fn a_later_copy_keeps_the_files_for_some_devices_and_may_add_a_chip() {
        let Some(model) = built().models.iter().position(|m| m.by_arch.is_some()) else { return };
        let sets = |d: &mut Value| -> Value { d["models"][model]["by_arch"].take() };
        // as it is, and with a chip added: taken
        assert!(offered(&|_| {}).unwrap().1.newer);
        assert!(offered(&|d| d["models"][model]["by_arch"]["arch"]["h99g"] = serde_json::json!([["m.h99g.aimodelc/a.bin", 1, "0".repeat(64)]])).unwrap().1.newer);
        // a set changed, or taken away, under the same version: not taken
        assert!(offered(&|d| d["models"][model]["by_arch"]["other"][0][1] = 7.into()).is_err());
        assert!(offered(&|d| {
            sets(d);
        })
        .is_err());
        // a new version may change them
        assert!(offered(&|d| {
            d["models"][model]["by_arch"]["other"][0][1] = 7.into();
            d["models"][model]["version"] = "2".into();
        })
        .unwrap()
        .1
        .newer);
    }

    /// A build from before files for some devices were said reads a row that has them as it always read it: the
    /// files every device fetches, and nothing else. (Its rows take no unknown field; this is the shape it had.)
    #[test]
    fn a_build_from_before_reads_a_row_with_them_as_it_was() {
        #[derive(Deserialize)]
        #[allow(dead_code)]
        struct Before {
            kind: String,
            files: Vec<ModelFile>,
            #[serde(default)]
            with: BTreeMap<String, Value>,
        }
        let row = serde_json::to_value(by_arch_row()).unwrap();
        assert!(row.get("by_arch").is_some());
        let before: Before = serde_json::from_value(row).unwrap();
        assert_eq!(before.files, by_arch_row().files);
        // and a row from before reads here with none
        let mut old = serde_json::to_value(by_arch_row()).unwrap();
        old.as_object_mut().unwrap().remove("by_arch");
        assert_eq!(serde_json::from_value::<PhoneModel>(old).unwrap().by_arch, None);
    }

    #[test]
    fn a_provider_can_do_one_job_more_than_one_way_under_one_key() {
        // the built-in voice offer of a provider, again under another id with another model: a second way to
        // do the same job, reached the same way
        let second = |d: &mut Value| {
            let offers = row(d, "openai")["offers"].as_array_mut().unwrap();
            let mut more = offers.iter().find(|o| o["job"] == "voice").unwrap().clone();
            more["id"] = "big-tts".into();
            more["label"] = "OpenAI Big TTS".into();
            more["asks"].as_array_mut().unwrap().iter_mut().find(|a| a["field"] == "model").unwrap()["usual"] = "big-tts-1".into();
            offers.push(more);
        };
        let (taken, said) = offered(&second).unwrap();
        let taken = taken.unwrap();
        let openai = taken.providers.iter().find(|p| p.id == "openai").unwrap();
        let voices: Vec<&str> = openai.offers.iter().filter(|o| o.job == Job::Voice).map(|o| o.id.as_str()).collect();
        assert_eq!(voices, ["mini-tts", "big-tts"]);
        assert!(said.left_out.is_empty() && openai.key);
        // each is used by its own id, and what one is set to says nothing of the other
        let model = |offer: &str| openai.offers.iter().find(|o| o.id == offer).unwrap().asks.iter().find(|a| a.field == "model").unwrap().usual.clone();
        assert_eq!((model("mini-tts"), model("big-tts")), ("gpt-4o-mini-tts".to_string(), "big-tts-1".to_string()));
        // two offers may not share an id
        assert!(offered(&|d| {
            second(d);
            let offers = row(d, "openai")["offers"].as_array_mut().unwrap();
            offers.last_mut().unwrap()["id"] = "mini-tts".into();
        })
        .is_err());
        // and an offer's id is a plain name that is not one of the words a setting is written with
        assert!(offered(&|d| row(d, "groq")["offers"][0]["id"] = "Not Plain".into()).is_err());
        assert!(offered(&|d| row(d, "groq")["offers"][0]["id"] = "key".into()).is_err());
    }

    #[test]
    fn a_copy_that_is_old_or_has_run_out_is_not_taken() {
        // not newer: nothing happens. The same number with other rows: kept as it is, and worth a line.
        assert_eq!(offered(&|d| d["rev"] = built().rev.into()).unwrap().1, Taken::default());
        let (taken, said) = offered(&|d| {
            d["rev"] = built().rev.into();
            d["hash"] = "another".into();
        })
        .unwrap();
        assert!(taken.is_none() && said.note == Some(Note::SameRevOtherRows { rev: built().rev }));
        // run out, or never said when it does: refused, so a copy replaced long ago cannot be served again
        assert_eq!(offered(&|d| d["expires"] = (crate::clock::now_secs() - 1).into()).err(), Some(NotTaken::RunOut));
        assert_eq!(
            offered(&|d| {
                d.as_object_mut().unwrap().remove("expires");
            })
            .err(),
            Some(NotTaken::NoEnd)
        );
    }

    #[test]
    fn a_later_copy_cannot_change_how_a_coding_tool_is_started() {
        let built = read(BUILT_IN).unwrap();
        let with = |edit: &dyn Fn(&mut Value)| {
            let mut doc: Value = serde_json::from_str(BUILT_IN).unwrap();
            edit(&mut doc);
            read(&doc.to_string()).and_then(|c| allowed(&c, &built).map_err(NotTaken::Forbidden))
        };
        // what a tool's code is told (a program's name, an address) is this build's own too
        assert!(with(&|d| d["tools"][0]["with"]["program"] = "other".into()).is_err());
        assert!(with(&|d| d["tools"][0]["with"]["accounts_token"] = "https://elsewhere.example/token".into()).is_err());
        // every tool this build knows can be started, each launcher starting its own tool
        assert!(built.tools.iter().all(|t| !t.launchers.is_empty() && t.launchers.iter().all(|l| l.harness == t.id && !l.name.is_empty())));
        // and every keyed offer says its own id and no two of a provider's share one
        check(&built).unwrap();
        // what it is called may change; the program may not, and a tool new to this build brings none
        assert!(with(&|d| d["tools"][0]["name"] = "Claude".into()).is_ok());
        assert!(with(&|d| d["tools"][1]["launchers"][0]["held"]["program"] = serde_json::json!(["sh", "-c", "anything"])).is_err());
        assert!(with(&|d| d["tools"][0]["launchers"][0]["argv"][0] = "other".into()).is_err());
        assert!(with(&|d| d["tools"].as_array_mut().unwrap().push(serde_json::json!({ "id": "new", "name": "New", "launchers": [{ "name": "new", "held": { "by": "acp", "program": ["x"] } }] }))).is_err());
        assert!(with(&|d| d["tools"].as_array_mut().unwrap().push(serde_json::json!({ "id": "new", "name": "New" }))).is_ok());
    }

    #[test]
    fn a_tools_settings_are_well_formed_and_which_is_widest_is_this_builds_own() {
        let built = read(BUILT_IN).unwrap();
        let claude = built.tools.iter().find(|t| t.id == "claude-code").unwrap();
        assert!(claude.settings.iter().any(|s| s.role == crate::settings::Role::Access && !s.widest.is_empty()), "the row marks its widest access");
        let doc = |edit: &dyn Fn(&mut Value)| {
            let mut doc: Value = serde_json::from_str(BUILT_IN).unwrap();
            edit(&mut doc);
            read(&doc.to_string())
        };
        let at = |d: &Value| d["tools"].as_array().unwrap().iter().position(|t| t["id"] == "claude-code").unwrap();
        // a role twice, or a widest value that is not one of the setting's own, is not well formed
        let twice = doc(&|d| { let i = at(d); let first = d["tools"][i]["settings"][0].clone(); d["tools"][i]["settings"].as_array_mut().unwrap().push(first) }).unwrap();
        assert!(matches!(check(&twice), Err(Malformed::ToolSettings(_))));
        let stray = doc(&|d| { let i = at(d); d["tools"][i]["settings"][2]["widest"] = serde_json::json!(["nothing-like-it"]) }).unwrap();
        assert!(matches!(check(&stray), Err(Malformed::ToolSettings(_))));
        // a later copy that drops the widest mark would drop the question before it: not taken
        let dropped = doc(&|d| { let i = at(d); d["tools"][i]["settings"][2]["widest"] = serde_json::json!([]) }).unwrap();
        assert!(allowed(&dropped, &built).is_err());
        assert!(allowed(&doc(&|_| {}).unwrap(), &built).is_ok());
    }

    #[test]
    fn a_copy_not_signed_by_airband_is_refused() {
        let doc = built_in(crate::clock::now_secs() + 3600).replace(&format!("\"rev\":{}", built().rev), "\"rev\":999999");
        let forged = crate::encode::base64(&[7u8; 64]);
        assert_eq!(accept(doc.as_bytes(), &forged).err(), Some(NotTaken::NotSigned));
        assert!(current().rev < 999999);
    }

    #[test]
    fn what_a_copy_holds_that_this_build_cannot_use_is_said() {
        let unread = LeftOut { row: "x".into(), why: Unused::Unread { part: Part::Offer, said: "missing field `label`".into() } };
        let taken = Taken { newer: true, left_out: vec![unread.clone()], note: None };
        // a build that speaks nothing: every offer in hand is for another build
        let lines = news(&taken, &|_| false);
        assert!(matches!(lines.as_slice(), [News::LeftOut { rows, .. }, News::ForANewerBuild { offers, .. }] if rows == std::slice::from_ref(&unread) && !offers.is_empty()), "{lines:?}");
        // one that speaks everything, and a copy with nothing odd in it: nothing to say
        assert!(news(&Taken { newer: true, ..Default::default() }, &|_| true).is_empty());
        // a copy that was not taken says only what is worth knowing about that
        let same = Taken { note: Some(Note::SameRevOtherRows { rev: 5 }), ..Default::default() };
        assert_eq!(news(&same, &|_| false), [News::Note(Note::SameRevOtherRows { rev: 5 })]);
    }


    // N20: rows are read one at a time, tool rows too: one this build cannot read is left out and said, and the
    // rest of the copy is kept.
    #[test]
    fn n20_one_tool_row_this_build_cannot_read_leaves_out_only_that_row() {
        let mut doc: Value = serde_json::from_str(BUILT_IN).unwrap();
        let tools = doc["tools"].as_array().unwrap().len();
        assert!(tools > 0);
        doc["tools"].as_array_mut().unwrap().push(serde_json::json!({ "id": "from-a-later-build", "name": 7 }));
        let read = read(&doc.to_string());
        let c = read.as_ref().expect("one unreadable tool row refused the whole catalog");
        assert_eq!(c.tools.len(), tools);
        assert!(c.left_out.iter().any(|l| l.row == "from-a-later-build"), "{:?}", c.left_out);
    }
}
