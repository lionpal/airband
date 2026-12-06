//! Whether a catalogue is taken: its signature, and what it may and may not change in the copy in hand. Whether
//! it is well formed is `form`.
use super::*;

/// What became of a copy that was offered.
#[derive(Debug, Default, PartialEq)]
pub struct Taken {
    /// It is now the one in use.
    pub newer: bool,
    /// What it holds that this build does not use, each with why: for a line in a log.
    pub left_out: Vec<LeftOut>,
    /// Something worth a line in a log about a copy that was not taken.
    pub note: Option<Note>,
}

/// What is worth saying about a copy that was not taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Note {
    /// It has the rev of the one in hand and other rows: the one in hand is kept.
    SameRevOtherRows { rev: u64 },
}

impl std::fmt::Display for Note {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Note::SameRevOtherRows { rev } => write!(f, "a catalog with the same rev ({rev}) has different rows; the one in hand is kept"),
        }
    }
}

/// Why a copy of the catalogue was not taken (or, for one about to be published, would not be).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotTaken {
    /// It is not signed by airband's key, or its signature does not read.
    NotSigned,
    /// It does not read as a catalogue: why, for the log.
    Unreadable(String),
    /// It is of a newer shape than this build reads (it says this one): this build is to be updated.
    NewerShape(String),
    /// It says it is something other than a catalogue this build reads (this).
    NotACatalog(String),
    /// It does not say until when it may be taken.
    NoEnd,
    /// It has run out: it was replaced long ago, and is not served again.
    RunOut,
    /// It is not well formed.
    Malformed(Malformed),
    /// It would do something a later copy may not.
    Forbidden(Forbidden),
    /// The hash it carries is not the hash of its rows.
    WrongHash,
    /// Its rev is not higher than this one's, the copy published before it.
    NotNewer(u64),
}

/// What a later copy may not do, whoever signed it ([`allowed`]), with the row it is about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Forbidden {
    /// Change how a provider this build knows is reached.
    HowReached(String),
    /// Change where it is reached.
    WhereReached(String),
    /// Have it reached a new way.
    NewWay(String),
    /// Change whether it takes a key.
    TakesKey(String),
    /// Change where a key for it is sent to be tested.
    KeyTestedAt(String),
    /// Change the program run to start a coding tool.
    Program(String),
    /// Name a model that is not airband's to offer.
    NotOurs(String),
    /// Change a model's files without a new version.
    Files(String),
}

impl From<Malformed> for NotTaken {
    fn from(m: Malformed) -> NotTaken {
        NotTaken::Malformed(m)
    }
}

impl std::fmt::Display for NotTaken {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            NotTaken::NotSigned => f.write_str("the catalog is not signed by airband"),
            NotTaken::Unreadable(why) => write!(f, "the catalog does not read: {why}"),
            NotTaken::NewerShape(said) => write!(f, "this copy of the catalog is of a newer shape ({said}) than this build reads ({SPEAKS})"),
            NotTaken::NotACatalog(said) => write!(f, "this is not a catalog this build reads (it says {said})"),
            NotTaken::NoEnd => f.write_str("this copy of the catalog does not say until when it may be taken"),
            NotTaken::RunOut => f.write_str("this copy of the catalog has run out"),
            NotTaken::Malformed(m) => write!(f, "{m}"),
            NotTaken::Forbidden(what) => write!(f, "{what}"),
            NotTaken::WrongHash => f.write_str("the hash it carries is not the hash of its rows"),
            NotTaken::NotNewer(rev) => write!(f, "its rev is not higher than the one before ({rev})"),
        }
    }
}

impl std::fmt::Display for Forbidden {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Forbidden::HowReached(p) => write!(f, "the catalog would change how {p} is reached"),
            Forbidden::WhereReached(p) => write!(f, "the catalog would change where {p} is reached"),
            Forbidden::NewWay(p) => write!(f, "the catalog would have {p} reached a new way"),
            Forbidden::TakesKey(p) => write!(f, "the catalog would change whether {p} takes a key"),
            Forbidden::KeyTestedAt(p) => write!(f, "the catalog would change where a key for {p} is sent to be tested"),
            Forbidden::Program(t) => write!(f, "the catalog would change the program run to start {t}"),
            Forbidden::NotOurs(m) => write!(f, "the catalog names a model that is not airband's to offer: {m}"),
            Forbidden::Files(m) => write!(f, "the catalog would change the files of {m} without a new version"),
        }
    }
}

/// A new offer of a provider this build knows, reached exactly as one of its offers is, and by nothing that
/// runs a program: the one kind of new offer a later copy may add.
fn known_way(known: &Provider, o: &Offer) -> bool {
    !BUILT_IN_ONLY.contains(&o.by.interface.as_str()) && known.offers.iter().any(|was| was.by == o.by && reach(was) == reach(o))
}

/// How this build starts a coding tool, by its id: its launchers and what its row tells the code. Nothing for
/// a tool this build does not know.
fn own_start(built: &Catalog, id: &str) -> (Vec<crate::tools::Launcher>, BTreeMap<String, Value>) {
    built.tools.iter().find(|b| b.id == id).map(|b| (b.launchers.clone(), b.with.clone())).unwrap_or_default()
}

/// Take a newer copy of the catalogue. `signature` is the 64 bytes of its Ed25519 signature, in base64.
/// An error when it is not signed by airband's key, does not read, has run out, or would do something a
/// later copy may not; then nothing changes.
///
/// The copy taken replaces the one in use ([`current`]); whoever is part way through reading the one
/// before finishes with that.
pub fn accept(document: &[u8], signature: &str) -> Result<Taken, NotTaken> {
    signed(document, signature)?;
    let text = std::str::from_utf8(document).map_err(|e| NotTaken::Unreadable(e.to_string()))?;
    take(&CURRENT, text, crate::clock::now_secs())
}

/// Weigh a copy against the one in use in `slot` and put it in its place, in one hold of the lock: two copies
/// taken at once (the kept one at start and a fetched one) can never leave the older in use.
pub(super) fn take(slot: &RwLock<Option<Arc<Catalog>>>, text: &str, now: u64) -> Result<Taken, NotTaken> {
    let mut slot = slot.write().unwrap_or_else(|e| e.into_inner());
    let in_use = slot.get_or_insert_with(|| built_shared().clone()).clone();
    let (newer, taken) = weigh(text, now, &in_use)?;
    if let Some(newer) = newer {
        *slot = Some(Arc::new(newer));
    }
    Ok(taken)
}

/// Where airband's own on-device models are published: only those may be offered by a later copy.
const MODELS_HOST: &str = "airband.dev";
const MODELS_PATH: &str = "/models/";

/// Is this document signed by airband's catalogue key?
pub fn signed(document: &[u8], signature: &str) -> Result<(), NotTaken> {
    let key = VerifyingKey::from_bytes(&SIGNED_BY).map_err(|_| NotTaken::NotSigned)?;
    let sig = crate::encode::unbase64(signature.trim()).ok_or(NotTaken::NotSigned)?;
    let sig = Signature::from_slice(&sig).map_err(|_| NotTaken::NotSigned)?;
    key.verify(document, &sig).map_err(|_| NotTaken::NotSigned)
}

/// A document about to be published, read and checked the way a build would on taking it: it reads, it is
/// well formed, and it says when it runs out.
pub fn inspect(text: &str) -> Result<Catalog, NotTaken> {
    let c = read(text)?;
    check(&c)?;
    if hash_of(text).map_err(NotTaken::Unreadable)? != c.hash {
        return Err(NotTaken::WrongHash);
    }
    match serde_json::from_str::<Value>(text).ok().and_then(|v| v["expires"].as_u64()) {
        Some(until) if until > crate::clock::now_secs() => Ok(c),
        Some(_) => Err(NotTaken::RunOut),
        None => Err(NotTaken::NoEnd),
    }
}

/// Would this build, holding `before` (the copy published now), take `newer` in its place? Held to the
/// catalogue this build has compiled in: the build being released is the only one that matters, so what an
/// older build had compiled in is never asked. For checking a document against the copy published before it.
pub fn would_take(newer: &str, before: &str) -> Result<(), NotTaken> {
    let before = read(before)?;
    match weigh(newer, crate::clock::now_secs(), &before)? {
        (Some(_), _) => Ok(()),
        (None, _) => Err(NotTaken::NotNewer(before.rev)),
    }
}

/// Everything about taking a copy but the signature: is it newer than `have`, in date, and within what a
/// later copy may do? The catalogue to use from now on, when it is.
pub(super) fn weigh(text: &str, now: u64, have: &Catalog) -> Result<(Option<Catalog>, Taken), NotTaken> {
    let built = built();
    let expires = serde_json::from_str::<Value>(text).map_err(|e| NotTaken::Unreadable(e.to_string()))?["expires"].as_u64().ok_or(NotTaken::NoEnd)?;
    // a signed copy says until when it may be taken, so one that was replaced long ago cannot be served again
    if expires <= now {
        return Err(NotTaken::RunOut);
    }
    let mut newer = read(text)?;
    if newer.rev < have.rev {
        return Ok((None, Taken::default()));
    }
    if newer.rev == have.rev {
        let note = (newer.hash != have.hash).then_some(Note::SameRevOtherRows { rev: have.rev });
        return Ok((None, Taken { note, ..Taken::default() }));
    }
    // A provider this build has never heard of may not bring a program to run: such an offer is left out, so
    // the rest of the copy can still be taken.
    for p in newer.providers.iter_mut().filter(|p| !built.providers.iter().any(|b| b.id == p.id)) {
        let before = p.offers.len();
        Arc::make_mut(p).offers.retain(|o| !BUILT_IN_ONLY.contains(&o.by.interface.as_str()));
        if p.offers.len() < before {
            newer.left_out.push(LeftOut { row: p.id.clone(), why: Unused::RunsAProgram });
        }
    }
    // An offer new to a provider this build knows is kept only when it is reached exactly as one of that
    // provider's compiled-in offers is: the same interface told the same things, at the same address. That
    // is a new model of a service he may already have given a key for. Anything else would send that key
    // somewhere this build was never told about, and is left out. So is any new offer that runs a program,
    // even one worded exactly as a compiled-in offer is.
    for p in newer.providers.iter_mut() {
        let Some(known) = built.providers.iter().find(|b| b.id == p.id) else { continue };
        let before = p.offers.len();
        Arc::make_mut(p).offers.retain(|o| known.offers.iter().any(|was| was.id == o.id) || known_way(known, o));
        if p.offers.len() < before {
            newer.left_out.push(LeftOut { row: p.id.clone(), why: Unused::ReachedAnotherWay });
        }
    }
    newer.servers = built.servers.clone();
    newer.links = built.links.clone();
    newer.secrets = built.secrets.clone();
    newer.terminals = built.terminals.clone();
    newer.frames = built.frames.clone();
    newer.installers = built.installers.clone();
    newer.contact = built.contact.clone();
    newer.machines = with_later(&built.machines, std::mem::take(&mut newer.machines), &mut newer.left_out);
    // How a coding tool is started is a program to run, and is this build's own for every tool it knows. What
    // a later copy says about that is not kept: a tool new to this build comes with no way to start it.
    for t in newer.tools.iter_mut() {
        (t.launchers, t.with) = own_start(built, &t.id);
        t.settings = built.tools.iter().find(|b| b.id == t.id).map(|b| b.settings.clone()).unwrap_or_default();
        // what models are called is only names: the copy's are taken, over this build's for the same id, and
        // a name this build has that the copy does not say stays
        if let Some(own) = built.tools.iter().find(|b| b.id == t.id) {
            let mut names = own.model_names.clone();
            names.append(&mut t.model_names);
            t.model_names = names;
            for id in &own.not_models {
                if !t.not_models.contains(id) {
                    t.not_models.push(id.clone());
                }
            }
        }
    }
    if newer.providers.is_empty() {
        return Err(Malformed::NoProviders.into());
    }
    // A provider or tool this build has compiled in is never lost by taking a copy: when the copy does not list it
    // (or lists it in a shape this build cannot read) and does not say it is retired, the compiled-in row
    // stays. What he has chosen keeps working.
    for known in &built.providers {
        if !newer.providers.iter().any(|p| p.id == known.id) && !newer.retired.contains(&Retired::Provider(known.id.clone())) {
            newer.left_out.push(LeftOut { row: known.id.clone(), why: Unused::KeptAsCompiled });
            newer.providers.push(known.clone());
        }
    }
    // the same for a coding tool this build knows: his agents of it are still heard
    for known in &built.tools {
        if !newer.tools.iter().any(|t| t.id == known.id) && !newer.retired.contains(&Retired::Tool(known.id.clone())) {
            newer.left_out.push(LeftOut { row: known.id.clone(), why: Unused::KeptAsCompiled });
            newer.tools.push(known.clone());
        }
    }
    check(&newer)?;
    allowed(&newer, built).map_err(NotTaken::Forbidden)?;
    let left_out = newer.left_out.clone();
    Ok((Some(newer), Taken { newer: true, left_out, note: None }))
}

/// What a copy taken later may not do, whoever signed it. The signature says it came from airband; these say
/// that even airband's own key cannot, through a catalogue, run a different program on his computer or send
/// a key he has already entered somewhere new. Those take a new build, which he installs himself.
///
/// - An offer this build knows (by its provider and its own id) keeps the job it does, the interface it is
///   reached through and everything that interface is told (`by`, which includes how a key is presented),
///   and the usual of every setting that says where it is reached (`reach`). So a row that changes how a
///   known service is called is refused, not read as the old call.
/// - An offer new to a provider this build knows is reached exactly as one of its known offers is, or it is
///   not there ([`weigh`] leaves the others out). So nothing that runs a program ([`BUILT_IN_ONLY`]) is
///   added to a known provider, and a key he gave is sent nowhere new. A provider this build does not know
///   cannot bring a program either.
/// - Whether a known provider takes a key does not change, nor where and how its key is sent to be tested.
/// - A version of a model this build knows keeps its files, and each set of them only some devices fetch
///   ([`ArchFiles`]); a set for a chip new since it may be added. Other new files are a new version.
/// - A model's files come from airband's address.
pub(super) fn allowed(newer: &Catalog, built: &Catalog) -> Result<(), Forbidden> {
    for p in &newer.providers {
        let Some(known) = built.providers.iter().find(|b| b.id == p.id) else { continue };
        for o in &p.offers {
            match known.offers.iter().find(|x| x.id == o.id) {
                Some(was) => {
                    if o.by != was.by || o.job != was.job {
                        return Err(Forbidden::HowReached(p.id.clone()));
                    }
                    if reach(o) != reach(was) {
                        return Err(Forbidden::WhereReached(p.id.clone()));
                    }
                }
                None if !known_way(known, o) => return Err(Forbidden::NewWay(p.id.clone())),
                None => {}
            }
        }
        if known.key != p.key {
            return Err(Forbidden::TakesKey(p.id.clone()));
        }
        // testing a key sends it: where and how is this build's own for every provider it knows
        if known.check != p.check {
            return Err(Forbidden::KeyTestedAt(p.id.clone()));
        }
    }
    // the same for how a coding tool is started: only what this build came with
    for t in &newer.tools {
        if (t.launchers.clone(), t.with.clone()) != own_start(built, &t.id) {
            return Err(Forbidden::Program(t.id.clone()));
        }
        // which value is the widest access is this build's own: a copy that said otherwise could drop the question
        if t.settings != built.tools.iter().find(|b| b.id == t.id).map(|b| b.settings.clone()).unwrap_or_default() {
            return Err(Forbidden::Program(t.id.clone()));
        }
    }
    for m in &newer.models {
        // fetched from airband's own site, as the address is built: its host and its path, read by the rules for
        // web addresses
        let ours = crate::links::web(&m.base).is_some_and(|u| u.scheme() == "https" && u.host_str() == Some(MODELS_HOST) && u.path().starts_with(MODELS_PATH));
        if !ours {
            return Err(Forbidden::NotOurs(m.kind.clone()));
        }
        if built.models.iter().any(|b| b.kind == m.kind && b.version == m.version && (b.files != m.files || !keeps_sets(b, m))) {
            return Err(Forbidden::Files(m.kind.clone()));
        }
    }
    Ok(())
}

/// Every set of files only some devices fetch that this build has for a version of a model is in the copy as it
/// is: a set for a chip new since this build may be added, and none of the ones here changed or taken away.
fn keeps_sets(built: &PhoneModel, newer: &PhoneModel) -> bool {
    let Some(had) = &built.by_arch else { return true };
    let Some(has) = &newer.by_arch else { return false };
    had.min_os == has.min_os && had.other == has.other && had.arch.iter().all(|(a, files)| has.arch.get(a) == Some(files))
}

/// Where an offer is reached: the usual of each of its settings that says so.
pub(super) fn reach(o: &Offer) -> Vec<(String, String)> {
    o.asks.iter().filter(|a| a.reach).map(|a| (a.field.clone(), a.usual.clone())).collect()
}
