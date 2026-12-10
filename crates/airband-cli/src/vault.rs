//! The tower's keys, kept encrypted and out of the settings file.
//!
//! `config.json` holds every setting. The secret ones (the tower's tokens, each pairing's secret, the relay's
//! admission key, the API keys for summaries) are taken out of it and kept together,
//! encrypted, in one of two places. Each is a `config::Secret`, and the file has `{"kept": "<name>"}` in its
//! place: the name it is kept under.
//!
//! - The Mac's login keychain, which the system encrypts with his login password. The keychain lets an item
//!   be read without asking only by the program that made it, and it knows a program by its signature. A
//!   build signed with a developer certificate is the same program to it from one build to the next; an
//!   unsigned one is a stranger every time and would be asked about, on a computer where there may be nobody
//!   to answer. So only a signed build uses it, and reading never brings up a question.
//! - Everywhere else (Linux, Windows, an unsigned build on a Mac, a shell with no keychain): a sealed file,
//!   `keys.sealed`. Its outside is sealed with a key made from this machine's own id and a salt kept beside it,
//!   so a copy of the folder on another machine opens nothing. The id is no secret, though: any program here can
//!   read it, and with it the folder opens. So inside that, where the system keeps a secret of his own
//!   (`held.rs`), the keys are sealed again with it: on Windows under his sign-in (the Data Protection API), on
//!   Linux with a key in his login keyring (the Secret Service), where the session's bus has one unlocked, or
//!   else with a key systemd seals for his user (`systemd-creds --user`, systemd 256 and later). Where there is
//!   none (a Linux server with an older systemd, an unsigned build on a Mac) the id's seal is all there is: the
//!   weaker form, and [`weaker`] says so wherever the keys are listed.
//!
//! Keys sealed by the id alone are sealed again under his own the first time the tower starts where it can
//! (`strengthen`), and by any change of them made where it can: written beside the file, read back, and only
//! then put in its place, so a step that fails leaves the file as it was. Once sealed under his own, they are
//! never sealed by the id alone again: where his own will not open them (Windows over SSH signed in with a key,
//! a locked keyring), what needs them fails with words saying why and what to do, and the tower on Linux waits
//! for the keyring to be unlocked.
//!
//! One thing stays in the settings file: the token the hooks and commands on this computer show the tower,
//! over the loopback address only. It is made here, opens nothing from outside, and has to be readable where
//! the keychain is not (a shell over SSH cannot use the login keychain), or agents started there would go
//! unseen. A command run where the keys cannot be read still works for what needs no key; the tower itself
//! will not start without them.
//!
//! What is kept, in either place, is one JSON object: each secret under its name, and `schema`
//! (`airband.kept.keys/<n>`, [`KEYS`]) saying its version, readable once it is opened. One with no `schema` is
//! from before versions, and has the shape of 1. Version 2 is the keys sealed under his own (`Held`): an
//! airband that reads only up to 1 sees a newer version, and neither reads it nor writes over it. Version 3 is
//! the same, sealed by systemd, which an airband that reads up to 2 does not know. One a newer
//! build kept is not read and never written over.
use serde_json::{Map, Value};

mod held;
pub(crate) use held::Holder;

/// The versions of what is kept this build reads, and the newest it writes.
const KEYS: airband_core::schema::Speaks = airband_core::schema::Speaks { name: "airband.kept.keys", oldest: 0, newest: 3 };
/// The version of the keys themselves, as one object: in the keychain, in a file sealed by the machine's id
/// alone, and inside a [`HELD`]. Still written where nothing of his own seals them, so an older airband reads it.
const BARE: u32 = 1;
/// The version of the keys sealed under a secret of his own (`file::Held`).
const HELD: u32 = 2;
/// The same, sealed by a holder an airband that reads up to [`HELD`] does not know (systemd's): it sees a newer
/// version, and neither reads them nor writes over them.
const HELD_NEWER: u32 = 3;

/// The keys as they are kept: their version first, then each by its name.
fn stamped(kept: &Map<String, Value>) -> Map<String, Value> {
    let mut all = Map::with_capacity(kept.len() + 1);
    all.insert("schema".into(), KEYS.at(BARE).into());
    all.extend(kept.iter().filter(|(name, _)| *name != "schema").map(|(n, v)| (n.clone(), v.clone())));
    all
}
/// The keys, from what was kept: its version taken out, and read only when this build reads it.
fn unstamped(mut kept: Map<String, Value>) -> Result<Map<String, Value>, String> {
    use airband_core::schema::Said;
    match kept.remove("schema") {
        None => Ok(kept),
        Some(Value::String(said)) => match KEYS.read(&said) {
            Said::Speaks(v) if v <= BARE => Ok(kept),
            // the keys sealed under his own are opened by the file, never taken for the keys themselves
            Said::Speaks(_) => Err("what is kept as airband's keys is not airband's keys".into()),
            Said::Newer(v) => Err(format!("airband's keys were kept by a newer airband (version {v}; this one reads up to {}), so this one leaves them as they are. Run the newer airband, or update this one", KEYS.newest)),
            Said::Older(_) | Said::Other => Err("what is kept as airband's keys is not airband's keys".into()),
        },
        Some(_) => Err("what is kept as airband's keys is not airband's keys".into()),
    }
}
/// Refuse to keep keys over what a newer build kept (`now`: what is kept there now, when it opens).
fn not_over_newer(now: Result<Map<String, Value>, String>) -> Result<(), String> {
    match now.map(|kept| kept.get("schema").and_then(Value::as_str).map(|said| KEYS.read(said))) {
        Ok(Some(airband_core::schema::Said::Newer(_))) => Err("airband's keys were kept by a newer airband, so this one does not write over them. Run the newer airband, or update this one".into()),
        _ => Ok(()),
    }
}

#[cfg(target_os = "macos")]
const SERVICE: &str = crate::platform::MAC_NAME;
#[cfg(target_os = "macos")]
const ACCOUNT: &str = "keys";

/// Settings as airband wrote them before each secret was its own type (`config::Secret`), made the way they are
/// written now. Read, never written: the next save writes them the new way. Then each place that held a secret
/// was listed by hand, a secret kept in the vault left the word `in-keychain` in its place and was kept under a
/// name made from that place, and the summarizer's key was written as `key:` and the name of a kept key.
pub(crate) fn from_before(doc: &mut Value) {
    const MARK: &str = "in-keychain";
    let kept = |name: String| serde_json::to_value(Kept { kept: name }).unwrap_or_default();
    for name in ["radio_token", "relay_admission"] {
        if let Some(v) = doc.get_mut(name).filter(|v| v.as_str() == Some(MARK)) {
            *v = kept(name.to_string());
        }
    }
    if let Some(keys) = doc.get_mut("keys").and_then(Value::as_object_mut) {
        for (name, k) in keys {
            if let Some(v) = k.get_mut("secret").filter(|v| v.as_str() == Some(MARK)) {
                *v = kept(format!("key:{name}"));
            }
        }
    }
    if let Some(pairings) = doc.get_mut("pairings").and_then(Value::as_array_mut) {
        for p in pairings {
            let name = format!("pairing:{}", p["name"].as_str().unwrap_or(""));
            if let Some(v) = p.get_mut("secret").filter(|v| v.as_str() == Some(MARK)) {
                *v = kept(name);
            }
        }
    }
    // the summarizer's key is its provider's kept key now, and is not written with it
    let kind = doc["summarizer"]["kind"].as_str().unwrap_or_default().to_string();
    let Some(key) = doc.get_mut("summarizer").and_then(Value::as_object_mut).and_then(|s| s.remove("key")) else { return };
    match key.as_str() {
        // a kept key, by its name: the provider's kept key, which it is read as
        Some(named) if named.starts_with("key:") => {}
        // kept in the vault under the summarizer's own name: kept as its provider's, unless the provider has one
        Some(MARK) if !kind.is_empty() && doc["keys"].get(&kind).is_none() => {
            /// A kept key, as the settings write one.
            #[derive(serde::Serialize)]
            struct Key {
                provider: String,
                secret: Value,
            }
            doc["keys"][&kind] = serde_json::to_value(Key { provider: kind.clone(), secret: kept("summarizer.key".into()) }).unwrap_or_default();
        }
        Some(MARK) => {}
        // the key itself, written before keys were kept: kept from the next save
        _ => doc["summarizer"]["key"] = key,
    }
}

/// How a kept secret was written in the settings (`config::Secret`).
#[derive(serde::Serialize)]
struct Kept {
    kept: String,
}

#[cfg(target_os = "macos")]
mod mac {
    use super::*;
    use security_framework::os::macos::keychain::SecKeychain;
    use security_framework::passwords::{delete_generic_password, get_generic_password, set_generic_password};

    /// The keychain is only touched in his real home: under a test's made-up one there is no keychain to find.
    fn at_home() -> bool {
        let Some(real) = crate::config::account().map(|a| a.home) else { return false };
        std::env::var("HOME").is_ok_and(|h| h.trim_end_matches('/') == real.trim_end_matches('/'))
    }

    pub(crate) fn get() -> Result<Map<String, Value>, String> {
        if !at_home() {
            return Err("the keychain is used only from your own home folder".into());
        }
        // never a question on the screen: there may be nobody at it
        let _quiet = SecKeychain::disable_user_interaction().map_err(|e| e.to_string())?;
        let bytes = get_generic_password(SERVICE, ACCOUNT).map_err(|e| format!("the keychain did not give airband its keys ({e}). This copy of airband may not be the signed one that put them there."))?;
        unstamped(raw(&bytes)?)
    }
    fn raw(bytes: &[u8]) -> Result<Map<String, Value>, String> {
        serde_json::from_slice(bytes).map_err(|_| "what the keychain holds for airband cannot be read".to_string())
    }

    pub(crate) fn put(kept: &Map<String, Value>) -> Result<(), String> {
        if !at_home() {
            return Err("the keychain is used only from your own home folder".into());
        }
        let _quiet = SecKeychain::disable_user_interaction().map_err(|e| e.to_string())?;
        not_over_newer(get_generic_password(SERVICE, ACCOUNT).map_err(|e| e.to_string()).and_then(|bytes| raw(&bytes)))?;
        set_generic_password(SERVICE, ACCOUNT, &serde_json::to_vec(&stamped(kept)).unwrap()).map_err(|e| format!("the keychain did not take airband's keys ({e})"))
    }

    /// Take airband's item out of the keychain.
    pub(crate) fn forget() {
        if at_home()
            && let Err(e) = delete_generic_password(SERVICE, ACCOUNT)
        {
            eprintln!("airband: its keys could not be taken out of the keychain: {e}");
        }
    }

    /// Is this program signed with a developer certificate, and in his own home? Only then is it the same
    /// program to the keychain after the next build, with a keychain to find.
    pub(crate) fn signed() -> bool {
        if !at_home() {
            return false;
        }
        // asked of the system in its own code-requirement language: signed by a certificate Apple issued that
        // names a team (its subject's organisational unit), which an ad-hoc or unsigned build is not
        use security_framework::os::macos::code_signing::{Flags, SecCode, SecRequirement};
        let Ok(team) = "anchor apple generic and certificate leaf[subject.OU] exists".parse::<SecRequirement>() else { return false };
        SecCode::for_self(Flags::NONE).is_ok_and(|me| me.check_validity(Flags::NONE, &team).is_ok())
    }
}

/// The sealed file: for wherever there is no keychain this program can use without asking.
mod file {
    use super::*;
    use chacha20poly1305::aead::{Aead, KeyInit, Payload};
    use chacha20poly1305::{ChaCha20Poly1305, Nonce};
    use std::path::PathBuf;

    const BOUND: &[u8] = b"airband.vault/1";

    /// Where the two files are. A test names a folder of its own, and one that names none is stopped: a
    /// test never reads or writes his real keys.
    fn folder() -> PathBuf {
        #[cfg(test)]
        return tests_folder::get().expect("a test keeps its keys in a folder of its own (vault::tests_folder::set)");
        #[cfg(not(test))]
        crate::config::dir()
    }
    fn sealed_at() -> PathBuf {
        folder().join("keys.sealed")
    }
    fn salt_at() -> PathBuf {
        folder().join("keys.salt")
    }

    /// What this machine calls itself to its own system, the same from one start to the next and different on
    /// every other machine. Empty where the system has none to give: nothing is sealed then (`cipher`).
    pub(super) fn machine() -> String {
        static ID: std::sync::OnceLock<String> = std::sync::OnceLock::new();
        ID.get_or_init(|| {
            #[cfg(target_os = "macos")]
            {
                // the hardware's own id, from the system call for it (the IOPlatformUUID), as upper-case hex
                // in the usual 8-4-4-4-12 groups so what was sealed before still opens
                let mut id = [0u8; 16];
                /// How long the system has to give the hardware's id.
                const ID_WITHIN_SECS: libc::time_t = 5;
                let wait = libc::timespec { tv_sec: ID_WITHIN_SECS, tv_nsec: 0 };
                // SAFETY: gethostuuid writes exactly 16 bytes into `id` and reads `wait`; both outlive the call.
                if unsafe { libc::gethostuuid(id.as_mut_ptr(), &wait) } != 0 {
                    return String::new();
                }
                let hex: String = id.iter().map(|b| format!("{b:02X}")).collect();
                format!("{}-{}-{}-{}-{}", &hex[0..8], &hex[8..12], &hex[12..16], &hex[16..20], &hex[20..32])
            }
            #[cfg(not(target_os = "macos"))]
            {
                // the machine's GUID, read from the registry by the system call for it: no program is run for it
                #[cfg(windows)]
                return crate::win::machine_guid().unwrap_or_default();
                #[cfg(not(windows))]
                ["/etc/machine-id", "/var/lib/dbus/machine-id"].iter().find_map(|p| airband_io::files::read_text(std::path::Path::new(p)).ok().flatten()).unwrap_or_default().trim().to_string()
            }
        })
        .clone()
    }

    fn cipher(make_salt: bool) -> Result<ChaCha20Poly1305, String> {
        // the machine's own id is what keeps a copy of the folder from opening anywhere else: without one the
        // salt beside the file would open it, so nothing is sealed
        if machine().is_empty() {
            return Err("this computer gave no id of its own, so airband cannot keep keys on it safely".into());
        }
        // a new salt only where there is none: one that cannot be read now is not written over, or the
        // sealed file it opens could never be opened again
        let salt = match airband_io::files::read_bytes(&salt_at()) {
            Ok(Some(salt)) if salt.len() == 32 => salt,
            Ok(None) if make_salt => {
                let mut salt = vec![0u8; 32];
                getrandom::fill(&mut salt).map_err(|e| e.to_string())?;
                crate::config::write_private(&salt_at(), &salt).map_err(|e| format!("cannot write the keys' salt: {e}"))?;
                salt
            }
            Ok(None) => return Err("the sealed keys have lost their salt and cannot be opened".into()),
            Ok(Some(_)) => return Err("the sealed keys' salt is damaged, so they cannot be opened".into()),
            Err(e) => return Err(format!("cannot read the keys' salt: {e}")),
        };
        let mut key = [0u8; 32];
        hkdf::Hkdf::<sha2::Sha256>::new(Some(&salt), machine().as_bytes()).expand(BOUND, &mut key).map_err(|e| e.to_string())?;
        Ok(ChaCha20Poly1305::new((&key).into()))
    }

    pub(crate) fn has() -> bool {
        sealed_at().is_file()
    }

    /// How the keys are sealed in the file.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub(crate) enum Form {
        /// There is no file.
        None,
        /// With the machine's id alone: the weaker form.
        Machine,
        /// Under a secret of his own, inside the id's seal.
        Held(Holder),
    }

    /// The keys sealed under a secret of his own, as the file holds them inside the id's seal. Its version is the
    /// first thing an older airband reads: one newer than it reads, so it neither opens it nor writes over it.
    #[derive(serde::Serialize, serde::Deserialize)]
    struct Held {
        schema: String,
        /// What sealed them.
        held: Holder,
        /// The keys as one object ([`stamped`]), sealed by `held`, in base64.
        keys: String,
    }

    /// What the keys are sealed as inside, under his own: never opened as anything else.
    const HELD_AS: &[u8] = b"airband.vault.held/2";

    /// How the keys are sealed, from what the file holds once the id's seal is opened.
    fn form_of(raw: &Map<String, Value>) -> Form {
        raw.get("held").and_then(|h| serde_json::from_value(h.clone()).ok()).map_or(Form::Machine, Form::Held)
    }

    pub(crate) fn form() -> Result<Form, String> {
        if !has() {
            return Ok(Form::None);
        }
        raw(&sealed_at()).map(|raw| form_of(&raw))
    }

    pub(crate) fn get() -> Result<Map<String, Value>, String> {
        keys_from(raw(&sealed_at())?)
    }

    /// The keys, from what the file holds once the id's seal is opened: opened again by his own holder when it
    /// sealed them.
    fn keys_from(raw: Map<String, Value>) -> Result<Map<String, Value>, String> {
        if !raw.contains_key("held") {
            return unstamped(raw);
        }
        use airband_core::schema::Said;
        match raw.get("schema").and_then(Value::as_str).map(|said| KEYS.read(said)) {
            Some(Said::Speaks(HELD | HELD_NEWER)) => {}
            // a newer airband's: said as one, by the same words as the keys themselves
            Some(Said::Newer(_)) => return unstamped(raw),
            _ => return Err("what is kept as airband's keys is not airband's keys".into()),
        }
        let held: Held = serde_json::from_value(Value::Object(raw)).map_err(|_| "what is kept as airband's keys is not airband's keys".to_string())?;
        let sealed = airband_core::encode::unbase64(&held.keys).ok_or("the sealed keys cannot be read")?;
        let plain = super::held::open(held.held, &sealed, HELD_AS)?;
        unstamped(serde_json::from_slice(&plain).map_err(|_| "the sealed keys cannot be read".to_string())?)
    }

    /// What the file at `at` holds, with the id's seal opened, its version and all.
    fn raw(at: &std::path::Path) -> Result<Map<String, Value>, String> {
        let sealed = airband_io::files::read_bytes(at).map_err(|e| format!("cannot read airband's sealed keys: {e}"))?.ok_or_else(|| "airband's keys are not on this computer".to_string())?;
        let plain = opened(&sealed, BOUND).map_err(|why| why.words(true))?;
        serde_json::from_slice(&plain).map_err(|_| "the sealed keys cannot be read".to_string())
    }

    /// The keys, made ready to be sealed by the id: under `by` when one is given, else as they are.
    fn held_by(kept: &Map<String, Value>, by: Option<Holder>) -> Result<Map<String, Value>, String> {
        let Some(by) = by else { return Ok(stamped(kept)) };
        let sealed = super::held::hold(by, &serde_json::to_vec(&stamped(kept)).map_err(|e| e.to_string())?, HELD_AS)?;
        let version = if by == Holder::SystemdCreds { HELD_NEWER } else { HELD };
        let held = Held { schema: KEYS.at(version), held: by, keys: airband_core::encode::base64(&sealed) };
        match serde_json::to_value(held) {
            Ok(Value::Object(doc)) => Ok(doc),
            _ => Err("the sealed keys could not be written".into()),
        }
    }

    pub(crate) fn put(kept: &Map<String, Value>) -> Result<(), String> {
        let mut was = Form::None;
        if has() {
            let now = raw(&sealed_at());
            if let Ok(now) = &now {
                was = form_of(now);
            }
            not_over_newer(now)?;
        }
        let doc = match was {
            // what his own sealed is never sealed again by the id alone: where it will not seal them, nothing changes
            Form::Held(by) => held_by(kept, Some(by))?,
            // otherwise under his own where this run has one; where it will not (Windows over SSH signed in with a
            // key), as they were, until a run that can
            Form::None | Form::Machine => super::held::offered().and_then(|by| held_by(kept, Some(by)).ok()).map_or_else(|| held_by(kept, None), Ok)?,
        };
        written_checked(&doc, kept)
    }

    /// Keys sealed by the id alone, sealed again under his own where this run has one. Which, when it did.
    pub(crate) fn strengthen() -> Result<Option<Holder>, String> {
        if !has() {
            return Ok(None);
        }
        let now = raw(&sealed_at())?;
        let (Form::Machine, Some(by)) = (form_of(&now), super::held::offered()) else { return Ok(None) };
        let kept = keys_from(now)?;
        written_checked(&held_by(&kept, Some(by))?, &kept)?;
        Ok(Some(by))
    }

    /// Seal `doc` beside the file, read it back as `kept`, and only then put it in the file's place: a seal, a
    /// write or a holder that fails leaves the file as it was.
    fn written_checked(doc: &Map<String, Value>, kept: &Map<String, Value>) -> Result<(), String> {
        let beside = airband_io::files::beside(&sealed_at(), ".new");
        let plain = serde_json::to_vec(doc).map_err(|e| e.to_string())?;
        let sealed = sealed(&plain, BOUND).map_err(|_| "the keys could not be sealed".to_string())?;
        crate::config::write_private(&beside, sealed).map_err(|e| format!("cannot write the sealed keys: {e}"))?;
        let same = |back: &Map<String, Value>| back.len() == kept.iter().filter(|(name, _)| *name != "schema").count() && back.iter().all(|(name, v)| kept.get(name) == Some(v));
        let checked = match raw(&beside).and_then(keys_from) {
            Ok(back) if same(&back) => airband_io::files::move_to(&beside, &sealed_at()).map_err(|e| format!("cannot write the sealed keys: {e}")),
            Ok(_) => Err("the sealed keys did not read back the same, so they are as they were".into()),
            Err(why) => Err(format!("{why}; the keys are as they were")),
        };
        if checked.is_err() {
            airband_io::files::remove(&beside).ok();
        }
        checked
    }

    /// Take the sealed file away. One left behind would be read in place of the keychain (`get` prefers it), so
    /// a file that cannot be removed is an error; the salt only goes with it. A key in his login keyring stays:
    /// it opens nothing without the file.
    pub(crate) fn forget() -> Result<(), String> {
        airband_io::files::remove(&sealed_at()).map_err(|e| format!("cannot remove the old sealed keys: {e}"))?;
        airband_io::files::remove(&airband_io::files::beside(&sealed_at(), ".new")).ok();
        airband_io::files::remove(&salt_at()).map_err(|e| format!("cannot remove the old keys' salt: {e}"))
    }

    /// `plain` sealed with the machine's key, as `bound`, its nonce first.
    fn sealed(plain: &[u8], bound: &[u8]) -> Result<Vec<u8>, String> {
        let mut nonce = [0u8; 12];
        getrandom::fill(&mut nonce).map_err(|e| e.to_string())?;
        let sealed = cipher(true)?.encrypt(Nonce::from_slice(&nonce), Payload { msg: plain, aad: bound }).map_err(|_| "it could not be sealed".to_string())?;
        Ok([nonce.as_slice(), &sealed].concat())
    }
    /// What [`sealed`] sealed as `bound`, on this machine.
    fn opened(sealed: &[u8], bound: &[u8]) -> Result<Vec<u8>, Unopened> {
        if sealed.len() < 12 + 16 {
            return Err(Unopened::Short);
        }
        let (nonce, body) = sealed.split_at(12);
        cipher(false).map_err(Unopened::Key)?.decrypt(Nonce::from_slice(nonce), Payload { msg: body, aad: bound }).map_err(|_| Unopened::Elsewhere)
    }
    /// Why the machine's seal did not open.
    enum Unopened {
        Short,
        Elsewhere,
        /// The machine's key could not be made: why.
        Key(String),
    }
    impl Unopened {
        /// In words, of the keys (`many`) or of one thing sealed apart.
        fn words(self, many: bool) -> String {
            match (self, many) {
                (Unopened::Short, true) => "the sealed keys are cut short".into(),
                (Unopened::Short, false) => "it is cut short".into(),
                (Unopened::Elsewhere, true) => "the sealed keys do not open on this machine. They were sealed on another, or the file was changed.".into(),
                (Unopened::Elsewhere, false) => "it does not open on this machine. It was sealed on another, or the file was changed.".into(),
                (Unopened::Key(why), _) => why,
            }
        }
    }

    /// Put before what [`seal_apart`] sealed under his own holder, with the holder's name: what the id's seal
    /// holds then never reads as what was sealed by it alone (that is JSON, and never starts with a nul).
    const HELD_MARK: &[u8] = b"\0airband held by ";

    /// Seal `plain` for something besides the tower's keys, as `bound` (what it is for, so that one thing sealed
    /// can never be opened as another): under his own holder where this run has one, inside the id's seal.
    /// An airband from before holders opens the id's seal and finds what it cannot read, so it writes nothing.
    pub(crate) fn seal_apart(plain: &[u8], bound: &[u8]) -> Result<Vec<u8>, String> {
        let inner = match super::held::offered().and_then(|by| super::held::hold(by, plain, bound).ok().map(|held| (by, held))) {
            Some((by, held)) => [HELD_MARK, airband_core::encode::word(&by).unwrap_or_default().as_bytes(), b"\n", &held].concat(),
            None => plain.to_vec(),
        };
        sealed(&inner, bound).map_err(|_| "it could not be sealed".to_string())
    }
    /// What [`seal_apart`] sealed as `bound`, on this machine, opened by his own holder when it sealed it.
    pub(crate) fn open_apart(sealed: &[u8], bound: &[u8]) -> Result<Vec<u8>, String> {
        let inner = opened(sealed, bound).map_err(|why| why.words(false))?;
        let Some(rest) = inner.strip_prefix(HELD_MARK) else { return Ok(inner) };
        let (name, held) = rest.split_at(rest.iter().position(|b| *b == b'\n').ok_or("it cannot be read")?);
        let by: Holder = serde_json::from_value(Value::String(String::from_utf8_lossy(name).into_owned())).map_err(|_| "it was sealed by something this airband does not know")?;
        super::held::open(by, &held[1..], bound)
    }
    /// What `sealed` holds, sealed again under his own holder, when it was sealed by the id alone and this run has
    /// one; None when there is nothing to change. Read back before it is given, so nothing is written over with
    /// what would not open.
    pub(crate) fn stronger_apart(sealed: &[u8], bound: &[u8]) -> Result<Option<Vec<u8>>, String> {
        let inner = opened(sealed, bound).map_err(|why| why.words(false))?;
        if inner.starts_with(HELD_MARK) || super::held::offered().is_none() {
            return Ok(None);
        }
        let again = seal_apart(&inner, bound)?;
        let held = opened(&again, bound).is_ok_and(|outer| outer.starts_with(HELD_MARK));
        if !held || open_apart(&again, bound)? != inner {
            return Err("it did not open again the same once sealed under your own".into());
        }
        Ok(Some(again))
    }

    #[cfg(test)]
    pub(crate) mod tests_folder {
        thread_local!(static DIR: std::cell::RefCell<Option<std::path::PathBuf>> = const { std::cell::RefCell::new(None) });
        pub(crate) fn set(dir: std::path::PathBuf) {
            DIR.with(|d| *d.borrow_mut() = Some(dir));
        }
        pub(crate) fn get() -> Option<std::path::PathBuf> {
            DIR.with(|d| d.borrow().clone())
        }
    }
}

#[cfg(test)]
pub(crate) use file::tests_folder;
pub(crate) use file::{open_apart, seal_apart, stronger_apart};

/// A digest of this machine's own id ([`file::machine`]): the same on this machine every time, different on
/// every other, and never the id itself, which keeps the sealed keys and so is never written down.
pub(crate) fn machine_digest() -> String {
    use sha2::{Digest, Sha256};
    airband_core::encode::hex(&Sha256::digest(format!("airband tower|{}", file::machine()).as_bytes())[..16])
}

/// Can this program use the keychain without anyone being asked? A signed build on a Mac. Never a test's.
#[cfg(target_os = "macos")]
fn keychain() -> bool {
    if cfg!(test) {
        return false;
    }
    static SIGNED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *SIGNED.get_or_init(mac::signed)
}

/// Where the keys are kept on this computer, in words for him.
pub(crate) fn place() -> String {
    #[cfg(target_os = "macos")]
    if keychain() && !file::has() {
        return "in the keychain".into();
    }
    // none yet: how the first will be
    let by = match file::form() {
        Ok(file::Form::Held(by)) => Some(by),
        Ok(file::Form::None) => held::offered(),
        _ => None,
    };
    by.map_or_else(|| "sealed on this computer with a key made from its id".into(), |by| format!("sealed {} on this computer", by.under()))
}

/// When the keys are in the weaker form, sealed by the machine's id alone: that it is, why, and what would make
/// it stronger. Said wherever the keys are listed (`airband keys`, `airband status`, setup).
pub(crate) fn weaker() -> Option<String> {
    #[cfg(target_os = "macos")]
    if keychain() && !file::has() {
        return None;
    }
    let offered = held::offered();
    match file::form() {
        Ok(file::Form::Held(_)) => return None,
        Ok(file::Form::None) if offered.is_some() => return None,
        _ => {}
    }
    let what = "airband's keys are sealed with this computer's id alone, the weaker form: the id is no secret (any program on this computer can read it), so anyone with a copy of airband's folder and the id can open them.";
    let why = match offered {
        // Windows over SSH signed in with a key, which will not seal under his sign-in
        Some(by) => format!("The tower seals them {} the next time it starts.", by.under()),
        None if cfg!(target_os = "macos") => "This copy of airband is not signed, and the keychain would ask about it each time, where there may be nobody to answer. A build signed with a developer certificate keeps them in your login keychain:  scripts/sign-mac.sh".into(),
        None if cfg!(target_os = "linux") => "No login keyring is unlocked here, and systemd does not seal keys for a user (that needs systemd 256 or later). Where either can, airband seals them with it by itself, the next time the tower starts.".into(),
        None => "This system keeps no secret of yours for airband to seal them with.".into(),
    };
    Some(format!("{what} {why}"))
}

/// Keys sealed by the machine's id alone, sealed again under a secret of his own where this run has one: the
/// tower, at its start. Which, when it did; nothing when there was nothing to do; why when it could not, and the
/// file is then as it was.
pub(crate) fn strengthen() -> Result<Option<Holder>, String> {
    #[cfg(target_os = "macos")]
    if keychain() {
        return Ok(None);
    }
    file::strengthen()
}

/// Could keys that will not open now open later in this same place, with nothing changed but his unlocking
/// something, or the system finishing its start? The login keyring, which logging in at the computer unlocks, and
/// systemd's, whose service may not be up yet early in a start: the tower waits for either then.
pub(crate) fn opens_later() -> bool {
    matches!(file::form(), Ok(file::Form::Held(Holder::SecretService | Holder::SystemdCreds)))
}

/// The keys. From the keychain where this program can use it, else from the sealed file.
pub(crate) fn get() -> Result<Map<String, Value>, String> {
    #[cfg(target_os = "macos")]
    if keychain() && !file::has() {
        return mac::get();
    }
    file::get()
}

/// Keep the keys. In the keychain for a signed build on a Mac, and in the sealed file for every other (an
/// unsigned build, another system). Never anywhere in the clear. A keychain that will not take them is an
/// error he is told: they are not quietly put somewhere else.
pub(crate) fn put(kept: &Map<String, Value>) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    if keychain() {
        return kept_then_forgotten(|kept| mac::put(kept).map_err(|why| format!("{why}. Run this at the computer itself, logged in, and not over SSH.")), kept);
    }
    file::put(kept)
}

/// Keep the keys where `keep` puts them, then take the sealed file away. A sealed file that stays would shadow
/// the newer keys (`get` reads it first, `settle` puts it back), so one that cannot be removed is an error.
#[cfg(any(target_os = "macos", all(test, unix)))]
fn kept_then_forgotten(keep: impl FnOnce(&Map<String, Value>) -> Result<(), String>, kept: &Map<String, Value>) -> Result<(), String> {
    keep(kept)?;
    file::forget().map_err(|why| format!("The keys are kept, but {why}; remove it, or the older keys are read in their place."))
}

/// Where a request to carry the keys waits for a tower that can read the keychain (a shell over SSH cannot).
pub(crate) fn carry_asked() -> std::path::PathBuf {
    crate::config::dir().join("carry-keys")
}

/// Before this program is replaced by a copy signed with another certificate: move the keys out of the
/// keychain into the sealed file. The keychain knows a program by the certificate that signed it, so the new
/// copy could not read what this one put there. It reads the sealed file instead, and puts the keys back in
/// the keychain as its own (`settle`). Nothing is taken out of the keychain until the file gives the same
/// keys back. Ok(false) when there was nothing in the keychain to move.
pub(crate) fn carry() -> Result<bool, CarryFailed> {
    #[cfg(target_os = "macos")]
    if keychain() && !file::has() {
        let kept = mac::get().map_err(CarryFailed::Keychain)?;
        sealed_and_checked(&kept, file::get).map_err(CarryFailed::Sealing)?;
        mac::forget();
        return Ok(true);
    }
    Ok(false)
}

/// Why the keys could not be carried out of the keychain: the keychain could not be read from here (a run that
/// can read it does the carrying), or the sealed file could not be made, which no other run would do better.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(not(target_os = "macos"), allow(dead_code, reason = "carrying the keys out of a keychain is for a Mac"))]
pub(crate) enum CarryFailed {
    Keychain(String),
    Sealing(String),
}

impl std::fmt::Display for CarryFailed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CarryFailed::Keychain(why) => write!(f, "the keychain could not be read ({why})"),
            CarryFailed::Sealing(why) => write!(f, "the keys could not be sealed in a file ({why})"),
        }
    }
}

/// What `airband keys carry` does when carrying failed: one the keychain refused from here is left for the next
/// run that can read it, and said; one whose sealing failed is an error, and nothing is left for later.
pub(crate) fn after_failed_carry(why: &CarryFailed) -> Result<String, String> {
    match why {
        CarryFailed::Keychain(why) => {
            airband_io::files::write_atomic(&carry_asked(), "").map_err(|e| e.to_string())?;
            Ok(format!("The keychain cannot be read from here ({why}).\nairband moves the keys the next time it starts:  airband install"))
        }
        CarryFailed::Sealing(why) => Err(format!("The keys could not be sealed in a file, so they are where they were ({why}).")),
    }
}

/// Seal `kept` in the file and read it back (`read`). However that fails, a written file is taken away again,
/// and one that cannot be is said: left there, it would be read in place of the keychain.
#[cfg_attr(not(target_os = "macos"), allow(dead_code, reason = "carrying the keys out of a keychain is for a Mac"))]
fn sealed_and_checked(kept: &Map<String, Value>, read: impl FnOnce() -> Result<Map<String, Value>, String>) -> Result<(), String> {
    let why = match file::put(kept).and_then(|()| read()) {
        Ok(back) if back == *kept => return Ok(()),
        Ok(_) => "the sealed file did not give the keys back".to_string(),
        Err(why) => why,
    };
    match file::forget() {
        Ok(()) => Err(format!("{why}; they are still in the keychain")),
        Err(left) => Err(format!("{why}, and {left}; remove it, or it is read in place of the keychain")),
    }
}

/// Keys sealed in the file by a run that could not use the keychain are moved into it by one that can: the
/// tower, at its start. True when it moved them, false when there was nothing to move, and why when it could
/// not: the keys then stay in the file, which is still read.
pub(crate) fn settle() -> Result<bool, String> {
    #[cfg(target_os = "macos")]
    if keychain() && file::has() {
        let kept = file::get()?;
        mac::put(&kept)?;
        if !mac::get().is_ok_and(|back| back == kept) {
            return Err("the keychain did not give back what was put in it".into());
        }
        // moved only when the file is gone too: one left would be read again in place of the keychain
        file::forget()?;
        return Ok(true);
    }
    Ok(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_keychain_that_cannot_be_read_from_here_is_left_for_the_next_run() {
        let home = std::env::temp_dir().join(format!("airband-carry-{}", crate::config::random_hex(4)));
        crate::config::tests_home::set(home.clone());
        std::fs::create_dir_all(crate::config::dir()).unwrap();
        assert!(after_failed_carry(&CarryFailed::Sealing("disk full".into())).unwrap_err().contains("sealed"));
        assert!(!carry_asked().exists(), "a sealing that failed is not blamed on the keychain");
        assert!(after_failed_carry(&CarryFailed::Keychain("locked".into())).unwrap().contains("keychain"));
        assert!(carry_asked().exists());
        let _ = std::fs::remove_dir_all(&home);
    }
    use serde_json::json;

    #[test]
    fn the_sealed_file_opens_here_and_holds_nothing_readable() {
        let dir = std::env::temp_dir().join(format!("airband-vault-{}", crate::config::random_hex(4)));
        std::fs::create_dir_all(&dir).unwrap();
        file::tests_folder::set(dir.clone());
        let kept: Map<String, Value> = serde_json::from_value(json!({"key:eleven": "SECRET-ONE", "pairing:phone": "SECRET-TWO"})).unwrap();
        file::put(&kept).unwrap();
        assert_eq!(file::get().unwrap(), kept);
        let on_disk = std::fs::read(dir.join("keys.sealed")).unwrap();
        assert!(!String::from_utf8_lossy(&on_disk).contains("SECRET"));
        // a changed file does not open, and neither does one whose salt has gone
        let mut bent = on_disk.clone();
        *bent.last_mut().unwrap() ^= 1;
        std::fs::write(dir.join("keys.sealed"), &bent).unwrap();
        assert!(file::get().is_err());
        std::fs::write(dir.join("keys.sealed"), &on_disk).unwrap();
        std::fs::write(dir.join("keys.salt"), [7u8; 32]).unwrap();
        assert!(file::get().is_err());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn keys_from_before_versions_open_and_a_newer_builds_are_never_written_over() {
        let dir = std::env::temp_dir().join(format!("airband-vault-{}", crate::config::random_hex(4)));
        std::fs::create_dir_all(&dir).unwrap();
        file::tests_folder::set(dir.clone());
        let sealed = |doc: Value| std::fs::write(dir.join("keys.sealed"), seal_apart(doc.to_string().as_bytes(), b"airband.vault/1").unwrap()).unwrap();
        // from before versions: the secrets alone
        sealed(json!({ "key:eleven": "SECRET-ONE" }));
        let kept = file::get().unwrap();
        assert_eq!(kept, *json!({ "key:eleven": "SECRET-ONE" }).as_object().unwrap());
        // kept again, its version is in it, read once it is opened
        file::put(&kept).unwrap();
        let opened: Value = serde_json::from_slice(&open_apart(&std::fs::read(dir.join("keys.sealed")).unwrap(), b"airband.vault/1").unwrap()).unwrap();
        assert_eq!(opened["schema"], "airband.kept.keys/1");
        assert_eq!(file::get().unwrap(), kept);
        // a newer build's: not read, and not written over
        sealed(json!({ "schema": "airband.kept.keys/4", "moved": { "key:eleven": "SECRET-ONE" } }));
        let newer = std::fs::read(dir.join("keys.sealed")).unwrap();
        assert!(file::get().is_err());
        assert!(file::put(&kept).is_err());
        assert_eq!(std::fs::read(dir.join("keys.sealed")).unwrap(), newer);
        let _ = std::fs::remove_dir_all(dir);
    }

    use held::tests_held::{self, Stand};

    /// A folder of the test's own for the keys, and the system offering `stand` to seal them with.
    fn keys_here(stand: Option<Stand>) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("airband-vault-{}", crate::config::random_hex(4)));
        std::fs::create_dir_all(&dir).unwrap();
        file::tests_folder::set(dir.clone());
        tests_held::set(stand);
        dir
    }
    fn offers(holder: Holder) -> Option<Stand> {
        Some(Stand { holder, refuses: false })
    }
    fn refuses(holder: Holder) -> Option<Stand> {
        Some(Stand { holder, refuses: true })
    }
    /// What the file holds with the machine's seal opened.
    fn inside(dir: &std::path::Path) -> Value {
        serde_json::from_slice(&open_apart(&std::fs::read(dir.join("keys.sealed")).unwrap(), b"airband.vault/1").unwrap()).unwrap()
    }
    fn two() -> Map<String, Value> {
        serde_json::from_value(json!({"key:eleven": "SECRET-ONE", "pairing:phone": "SECRET-TWO"})).unwrap()
    }

    #[test]
    fn keys_sealed_under_his_own_open_here_hold_nothing_readable_and_are_a_version_an_older_airband_leaves_alone() {
        let dir = keys_here(offers(Holder::StandIn));
        file::put(&two()).unwrap();
        assert_eq!(file::get().unwrap(), two());
        assert_eq!(file::form(), Ok(file::Form::Held(Holder::StandIn)));
        assert!(weaker().is_none());
        assert_eq!(place(), "sealed by the tests' stand-in on this computer");
        let on_disk = std::fs::read(dir.join("keys.sealed")).unwrap();
        assert!(!String::from_utf8_lossy(&on_disk).contains("SECRET"));
        // inside the machine's seal: only what holds them, and the keys sealed again
        let held = inside(&dir);
        assert_eq!(held["schema"], "airband.kept.keys/2");
        assert_eq!(held["held"], "stand-in");
        assert!(!held.to_string().contains("SECRET"));
        // an airband that reads up to version 1 finds a newer one: it neither reads it nor writes over it
        let older = airband_core::schema::Speaks { name: "airband.kept.keys", oldest: 0, newest: 1 };
        assert_eq!(older.read(held["schema"].as_str().unwrap()), airband_core::schema::Said::Newer(2));
        // changed outside or inside, it does not open
        let mut bent = on_disk.clone();
        *bent.last_mut().unwrap() ^= 1;
        std::fs::write(dir.join("keys.sealed"), &bent).unwrap();
        assert!(file::get().is_err());
        tests_held::set(None);
        let mut inner = held.clone();
        inner["keys"] = Value::String(airband_core::encode::base64(b"not what was sealed, and long enough to look it"));
        std::fs::write(dir.join("keys.sealed"), seal_apart(inner.to_string().as_bytes(), b"airband.vault/1").unwrap()).unwrap();
        tests_held::set(offers(Holder::StandIn));
        assert!(file::get().is_err());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn keys_sealed_by_the_id_alone_are_sealed_again_under_his_own_and_a_failed_try_leaves_the_file_as_it_was() {
        // sealed where nothing of his own was offered, as every airband before this did
        let dir = keys_here(None);
        file::put(&two()).unwrap();
        assert_eq!(inside(&dir)["schema"], "airband.kept.keys/1");
        assert_eq!(file::form(), Ok(file::Form::Machine));
        assert!(place().contains("made from its id"));
        assert!(weaker().is_some_and(|w| w.contains("weaker form")));
        assert_eq!(strengthen(), Ok(None), "nothing of his own to seal them with: as they are");
        let before = std::fs::read(dir.join("keys.sealed")).unwrap();
        // his own refuses: an error, and the file is as it was, with nothing left beside it
        tests_held::set(refuses(Holder::StandIn));
        assert!(strengthen().is_err());
        assert_eq!(std::fs::read(dir.join("keys.sealed")).unwrap(), before);
        assert!(!dir.join("keys.sealed.new").exists());
        assert_eq!(file::get().unwrap(), two());
        // and a change made meanwhile is kept as before, never lost for want of it
        let mut three = two();
        three.insert("pairing:pad".into(), "SECRET-THREE".into());
        file::put(&three).unwrap();
        assert_eq!(file::form(), Ok(file::Form::Machine));
        assert_eq!(file::get().unwrap(), three);
        // where it seals: sealed again, the same keys, once
        tests_held::set(offers(Holder::StandIn));
        assert_eq!(strengthen(), Ok(Some(Holder::StandIn)));
        assert_eq!(file::form(), Ok(file::Form::Held(Holder::StandIn)));
        assert_eq!(file::get().unwrap(), three);
        assert_eq!(strengthen(), Ok(None));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn keys_his_own_sealed_are_never_sealed_by_the_id_alone_where_it_will_not_open_them() {
        let dir = keys_here(offers(Holder::StandIn));
        file::put(&two()).unwrap();
        let before = std::fs::read(dir.join("keys.sealed")).unwrap();
        tests_held::set(refuses(Holder::StandIn));
        assert!(file::get().unwrap_err().contains("would not open"));
        assert!(file::put(&Map::new()).unwrap_err().contains("would not seal"));
        assert_eq!(std::fs::read(dir.join("keys.sealed")).unwrap(), before);
        assert!(!dir.join("keys.sealed.new").exists());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn where_windows_will_not_open_his_keys_he_is_told_why_and_what_to_do() {
        // as over SSH signed in with a key: the words, the same on every system that reads the file
        let dir = keys_here(offers(Holder::StandIn));
        file::put(&two()).unwrap();
        let mut held = inside(&dir);
        held["held"] = "windows".into();
        tests_held::set(None);
        std::fs::write(dir.join("keys.sealed"), seal_apart(held.to_string().as_bytes(), b"airband.vault/1").unwrap()).unwrap();
        let before = std::fs::read(dir.join("keys.sealed")).unwrap();
        tests_held::set(refuses(Holder::Windows));
        let why = file::get().unwrap_err();
        assert!(why.contains("Windows would not open") && why.contains("SSH") && why.contains("Remote Desktop"), "{why}");
        assert!(file::put(&two()).unwrap_err().contains("Windows would not seal"));
        assert_eq!(strengthen(), Ok(None));
        assert_eq!(std::fs::read(dir.join("keys.sealed")).unwrap(), before);
        assert!(!opens_later(), "the tower started at sign-in can; one started elsewhere says why and stops");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    #[cfg(windows)]
    fn keys_sealed_under_his_windows_sign_in_open_for_him_alone() {
        // his own sign-in, for real: what is sealed here is test keys in a folder of the test's own
        let dir = keys_here(offers(Holder::Windows));
        file::put(&two()).unwrap();
        assert_eq!(file::form(), Ok(file::Form::Held(Holder::Windows)));
        assert_eq!(file::get().unwrap(), two());
        assert!(!std::fs::read_to_string(dir.join("keys.sealed")).unwrap_or_default().contains("SECRET"));
        // sealed as one thing, never opened as another
        let sealed = held::hold(Holder::Windows, b"SECRET", b"one").unwrap();
        assert_eq!(held::open(Holder::Windows, &sealed, b"one").unwrap(), b"SECRET");
        assert!(held::open(Holder::Windows, &sealed, b"another").is_err());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn where_no_keyring_answers_the_keys_are_sealed_as_before_and_said_to_be_the_weaker_form() {
        let dir = keys_here(None);
        assert!(weaker().is_some(), "said before the first key is kept");
        file::put(&two()).unwrap();
        assert_eq!(inside(&dir)["schema"], "airband.kept.keys/1", "as every airband before wrote it");
        let why = weaker().unwrap();
        assert!(why.contains("weaker form") && why.contains("copy of airband's folder"), "{why}");
        #[cfg(target_os = "linux")]
        {
            assert!(why.contains("login keyring") && why.contains("systemd"), "{why}");
            assert!(!held::bus_named(None, None));
            assert!(!held::bus_named(Some("".into()), Some(dir.clone().into_os_string())), "a runtime folder with no bus in it");
            assert!(held::bus_named(Some("unix:path=/run/user/1000/bus".into()), None));
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn things_sealed_apart_are_sealed_again_under_his_own_and_never_opened_without_it() {
        let _dir = keys_here(None);
        let bound = b"airband.claude-logins/1";
        let before = seal_apart(b"{\"me\":\"SECRET\"}", bound).unwrap();
        assert_eq!(stronger_apart(&before, bound), Ok(None), "nothing of his own to seal it with");
        tests_held::set(offers(Holder::StandIn));
        let again = stronger_apart(&before, bound).unwrap().unwrap();
        assert_eq!(open_apart(&again, bound).unwrap(), b"{\"me\":\"SECRET\"}");
        assert_eq!(stronger_apart(&again, bound), Ok(None), "sealed once");
        assert!(open_apart(&again, b"another").is_err());
        // where his own will not open it, neither does anything else; an older airband finds what it cannot read
        tests_held::set(refuses(Holder::StandIn));
        assert!(open_apart(&again, bound).unwrap_err().contains("would not open"));
        assert!(stronger_apart(&before, bound).is_err(), "and what was sealed by the id alone stays so");
        tests_held::set(None);
        assert!(serde_json::from_slice::<Value>(&file_opened(&again, bound)).is_err());
        let _ = std::fs::remove_dir_all(_dir);
    }
    /// What the machine's seal holds, as an airband from before holders opens it.
    fn file_opened(sealed: &[u8], bound: &[u8]) -> Vec<u8> {
        use chacha20poly1305::aead::{Aead, KeyInit, Payload};
        let salt = std::fs::read(file::tests_folder::get().unwrap().join("keys.salt")).unwrap();
        let mut key = [0u8; 32];
        hkdf::Hkdf::<sha2::Sha256>::new(Some(&salt), file::machine().as_bytes()).expand(b"airband.vault/1", &mut key).unwrap();
        let (nonce, body) = sealed.split_at(12);
        chacha20poly1305::ChaCha20Poly1305::new((&key).into()).decrypt(nonce.into(), Payload { msg: body, aad: bound }).unwrap()
    }

    #[test]
    fn keys_carried_to_a_file_that_cannot_be_read_back_leave_no_file_to_shadow_the_keychain() {
        let dir = std::env::temp_dir().join(format!("airband-vault-{}", crate::config::random_hex(4)));
        std::fs::create_dir_all(&dir).unwrap();
        file::tests_folder::set(dir.clone());
        let kept: Map<String, Value> = serde_json::from_value(json!({"pairing:phone": "NEW"})).unwrap();
        // the read back fails: no file is left
        assert!(sealed_and_checked(&kept, || Err("it could not be opened".into())).is_err());
        assert!(!file::has());
        // it reads back other keys: no file is left
        assert!(sealed_and_checked(&kept, || Ok(Map::new())).is_err());
        assert!(!file::has());
        // it reads back the same keys: the file stays, to be settled into the next keychain
        assert!(sealed_and_checked(&kept, file::get).is_ok());
        assert!(file::has());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    #[cfg(unix)]
    fn a_sealed_file_that_cannot_be_removed_after_the_keys_move_is_an_error_never_left_to_shadow_them() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("airband-vault-{}", crate::config::random_hex(4)));
        std::fs::create_dir_all(&dir).unwrap();
        file::tests_folder::set(dir.clone());
        let kept: Map<String, Value> = serde_json::from_value(json!({"pairing:phone": "OLD"})).unwrap();
        file::put(&kept).unwrap();
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o500)).unwrap();
        let moved = kept_then_forgotten(|_| Ok(()), &kept);
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).unwrap();
        assert!(moved.is_err(), "the stale file stays, so this must not say the keys are kept");
        assert!(kept_then_forgotten(|_| Ok(()), &kept).is_ok());
        assert!(!file::has());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_salt_that_cannot_be_read_is_never_written_over() {
        let dir = std::env::temp_dir().join(format!("airband-vault-{}", crate::config::random_hex(4)));
        std::fs::create_dir_all(dir.join("keys.salt")).unwrap();
        file::tests_folder::set(dir.clone());
        let kept: Map<String, Value> = serde_json::from_value(json!({"pairing:phone": "S"})).unwrap();
        // a folder where the salt goes cannot be read as one: an error, and nothing is made in its place
        assert!(file::put(&kept).is_err());
        assert!(dir.join("keys.salt").is_dir());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn settings_as_airband_wrote_them_before_are_read_the_way_they_are_written_now() {
        let mut doc = json!({ "token": "local", "radio_token": "in-keychain", "name": "C", "summarizer": { "kind": "maker", "key": "in-keychain", "model": "v" }, "keys": { "other": { "provider": "other", "secret": "in-keychain" } }, "pairings": [{ "name": "phone", "secret": "in-keychain" }, { "name": "pad", "secret": "s2" }] });
        from_before(&mut doc);
        assert_eq!(doc, json!({ "token": "local", "radio_token": { "kept": "radio_token" }, "name": "C", "summarizer": { "kind": "maker", "model": "v" }, "keys": { "other": { "provider": "other", "secret": { "kept": "key:other" } }, "maker": { "provider": "maker", "secret": { "kept": "summarizer.key" } } }, "pairings": [{ "name": "phone", "secret": { "kept": "pairing:phone" } }, { "name": "pad", "secret": "s2" }] }));
        // the summarizer's key by a kept key's name is that key; the key itself is read as it was
        let mut named = json!({ "summarizer": { "kind": "other", "key": "key:other" }, "keys": { "other": { "provider": "other", "secret": "in-keychain" } } });
        from_before(&mut named);
        assert_eq!(named["summarizer"], json!({ "kind": "other" }));
        let mut plain = json!({ "summarizer": { "kind": "other", "key": "sk-1" } });
        from_before(&mut plain);
        assert_eq!(plain["summarizer"]["key"], "sk-1");
        // his name, the same word as the mark, is his name
        let mut his = json!({ "name": "in-keychain" });
        from_before(&mut his);
        assert_eq!(his["name"], "in-keychain");
    }
}
