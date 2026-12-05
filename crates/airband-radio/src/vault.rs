//! What a host keeps where its system keeps secrets (the Keychain on Apple's systems): bytes under a name, in one
//! of two places, and nothing more. What the bytes are, how they are read and changed, and what is never written
//! over is decided here, so every host keeps them the same way and a phone's old ones read as they did.
//!
//! Two things are kept. His keys for services: one JSON object of provider id to key, under [`KEYS`], where only
//! the app reads. Every computer's pairing link: one JSON array of the links, under [`LINKS`], where the app and
//! its notification extension both read. Both are as the app kept them before the core did, byte for byte in
//! meaning, so nothing a phone kept is lost or read differently.
//!
//! A secret is never logged, printed or shown: the types that carry one say only that they do.
use crate::engines::DeviceKind;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

/// Where his keys are kept.
pub(crate) const KEYS: &str = "airband.keys";
/// Where the pairing links are kept.
pub(crate) const LINKS: &str = "airband.links";
/// The status a read gives when what is kept is there but does not read as what it should be. The same number
/// Apple's systems give for it (`errSecDecode`), as the app gave it before.
pub const UNDECODABLE: i32 = -26275;

/// What he is told when his keys cannot be read yet (the device has not been unlocked since it started; a PC
/// has no such lock, and can only be asked again).
pub(crate) fn keys_unread(on: DeviceKind) -> String {
    match on {
        DeviceKind::Pc => "Can\u{2019}t read your keys right now. Try again.".into(),
        _ => format!("Can\u{2019}t read your keys yet. Unlock {} and try again.", on.your()),
    }
}
/// What he is told when a key could not be kept.
pub(crate) fn key_not_kept(on: DeviceKind) -> String {
    format!("Couldn\u{2019}t keep your key on {}. Try again.", on.this())
}

/// Which of the host's places a secret is kept in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, uniffi::Enum)]
pub enum SecretPlace {
    /// Read by the app and by what runs without it (the notification extension): the pairing links.
    Shared,
    /// Read by the app alone: his keys.
    AppOnly,
}

/// What the host found under a name.
#[derive(Clone, PartialEq, Eq, uniffi::Enum)]
pub enum SecretRead {
    Found { bytes: Vec<u8> },
    /// Nothing is kept under it.
    Nothing,
    /// It could not be read (the phone still locked since it started, or any other error): never taken for
    /// "nothing kept", so what is kept is never written over. `status` is the system's own code for why.
    Failed { status: i32 },
}

impl std::fmt::Debug for SecretRead {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SecretRead::Found { bytes } => write!(f, "Found({} bytes)", bytes.len()),
            SecretRead::Nothing => write!(f, "Nothing"),
            SecretRead::Failed { status } => write!(f, "Failed({status})"),
        }
    }
}

/// Where a host keeps secrets, on this device only: never in a backup, never restored elsewhere, readable while
/// the screen is locked once the device has been unlocked since it started. Called on any thread.
#[uniffi::export(with_foreign)]
pub trait Vault: Send + Sync {
    /// What is kept under `name` in `place`.
    fn read(&self, place: SecretPlace, name: String) -> SecretRead;
    /// Keep `bytes` under `name` in `place`, in place of what was there: changed where it is, so a failed write
    /// never leaves nothing kept. Whether it was kept.
    fn write(&self, place: SecretPlace, name: String, bytes: Vec<u8>) -> bool;
    /// Forget what is kept under `name` in `place`. Whether nothing is kept there now.
    fn delete(&self, place: SecretPlace, name: String) -> bool;
}

/// What is kept under one name, read as JSON of type `T`. Bytes that are there and do not read as `T` are a
/// failed read, never "nothing kept".
fn read_json<T: serde::de::DeserializeOwned>(vault: &dyn Vault, place: SecretPlace, name: &str) -> Result<Option<T>, i32> {
    match vault.read(place, name.to_string()) {
        SecretRead::Nothing => Ok(None),
        SecretRead::Failed { status } => Err(status),
        SecretRead::Found { bytes } => serde_json::from_slice(&bytes).map(Some).map_err(|_| UNDECODABLE),
    }
}

fn write_json<T: serde::Serialize>(vault: &dyn Vault, place: SecretPlace, name: &str, value: &T) -> bool {
    match serde_json::to_vec(value) {
        Ok(bytes) => vault.write(place, name.to_string(), bytes),
        Err(_) => false,
    }
}

/// His keys are read, changed and written one at a time, so two keys kept at once never lose one of them.
static KEYS_TURN: Mutex<()> = Mutex::new(());

/// The key kept for a provider, when there is one and the keys can be read.
pub(crate) fn key(vault: &dyn Vault, provider: &str) -> Option<String> {
    let _turn = KEYS_TURN.lock().unwrap_or_else(|e| e.into_inner());
    read_json::<BTreeMap<String, String>>(vault, SecretPlace::AppOnly, KEYS).ok().flatten()?.remove(provider)
}

/// Why a key was not kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum KeyNotKept {
    /// The keys kept already could not be read: they are not written over with this one alone.
    Unread,
    /// The host could not write them.
    NotWritten,
}

impl KeyNotKept {
    /// What he is told, on this kind of device.
    pub(crate) fn words(self, on: DeviceKind) -> String {
        match self {
            KeyNotKept::Unread => keys_unread(on),
            KeyNotKept::NotWritten => key_not_kept(on),
        }
    }
}

/// Keep `value` as the key for `provider` from now on, beside every other key kept; with nothing, forget it.
pub(crate) fn keep_key(vault: &dyn Vault, provider: &str, value: Option<&str>) -> Result<(), KeyNotKept> {
    let _turn = KEYS_TURN.lock().unwrap_or_else(|e| e.into_inner());
    let mut all: BTreeMap<String, String> = read_json(vault, SecretPlace::AppOnly, KEYS).map_err(|_| KeyNotKept::Unread)?.unwrap_or_default();
    match value {
        Some(value) => all.insert(provider.to_string(), value.to_string()),
        None => all.remove(provider),
    };
    if write_json(vault, SecretPlace::AppOnly, KEYS, &all) { Ok(()) } else { Err(KeyNotKept::NotWritten) }
}

/// What was found where the pairing links are kept.
#[derive(Clone, PartialEq, Eq, uniffi::Enum)]
pub enum LinksFound {
    Found { links: Vec<String> },
    /// None are kept: none were ever paired, or none were kept yet.
    Nothing,
    /// They could not be read, with the system's code for why: nothing is written over them.
    Failed { status: i32 },
}

impl std::fmt::Debug for LinksFound {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LinksFound::Found { links } => write!(f, "Found({} links)", links.len()),
            LinksFound::Nothing => write!(f, "Nothing"),
            LinksFound::Failed { status } => write!(f, "Failed({status})"),
        }
    }
}

/// Every computer's pairing link, as the host keeps them.
#[uniffi::export]
pub fn pairing_links(vault: Arc<dyn Vault>) -> LinksFound {
    match read_json::<Vec<String>>(&*vault, SecretPlace::Shared, LINKS) {
        Ok(Some(links)) => LinksFound::Found { links },
        Ok(None) => LinksFound::Nothing,
        Err(status) => LinksFound::Failed { status },
    }
}

/// Keep these pairing links in place of those kept. Whether they were kept.
#[uniffi::export]
pub fn keep_pairing_links(vault: Arc<dyn Vault>, links: Vec<String>) -> bool {
    write_json(&*vault, SecretPlace::Shared, LINKS, &links)
}

/// A vault in memory, for the tests: each place and name as a host would keep it, and a way to make it fail.
#[cfg(test)]
#[derive(Default)]
pub(crate) struct Memory {
    pub(crate) kept: Mutex<std::collections::HashMap<(SecretPlace, String), Vec<u8>>>,
    /// Every read fails with this status, while set.
    pub(crate) failing: Mutex<Option<i32>>,
    /// Every write fails, while set.
    pub(crate) full: std::sync::atomic::AtomicBool,
}

#[cfg(test)]
impl Vault for Memory {
    fn read(&self, place: SecretPlace, name: String) -> SecretRead {
        if let Some(status) = *self.failing.lock().unwrap() {
            return SecretRead::Failed { status };
        }
        match self.kept.lock().unwrap().get(&(place, name)) {
            Some(bytes) => SecretRead::Found { bytes: bytes.clone() },
            None => SecretRead::Nothing,
        }
    }
    fn write(&self, place: SecretPlace, name: String, bytes: Vec<u8>) -> bool {
        if self.full.load(std::sync::atomic::Ordering::SeqCst) {
            return false;
        }
        self.kept.lock().unwrap().insert((place, name), bytes);
        true
    }
    fn delete(&self, place: SecretPlace, name: String) -> bool {
        self.kept.lock().unwrap().remove(&(place, name));
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bytes(vault: &Memory, place: SecretPlace, name: &str) -> Option<Vec<u8>> {
        vault.kept.lock().unwrap().get(&(place, name.to_string())).cloned()
    }

    #[test]
    fn keys_the_app_kept_before_read_as_they_were_and_stay_beside_a_new_one() {
        // as the app's JSONEncoder wrote them: slashes escaped, in no order
        let vault = Memory::default();
        vault.write(SecretPlace::AppOnly, KEYS.into(), br#"{"openai":"sk-a\/b+c=","deepgram":"dg-1"}"#.to_vec());
        assert_eq!(key(&vault, "openai").as_deref(), Some("sk-a/b+c="));
        assert_eq!(key(&vault, "deepgram").as_deref(), Some("dg-1"));
        assert_eq!(key(&vault, "elevenlabs"), None);
        keep_key(&vault, "elevenlabs", Some("el-2")).unwrap();
        let all: BTreeMap<String, String> = serde_json::from_slice(&bytes(&vault, SecretPlace::AppOnly, KEYS).unwrap()).unwrap();
        assert_eq!(all, BTreeMap::from([("openai".into(), "sk-a/b+c=".into()), ("deepgram".into(), "dg-1".into()), ("elevenlabs".into(), "el-2".into())]));
        // forgetting one leaves the others; forgetting the last leaves an empty set, as the app wrote it
        keep_key(&vault, "openai", None).unwrap();
        keep_key(&vault, "deepgram", None).unwrap();
        keep_key(&vault, "elevenlabs", None).unwrap();
        assert_eq!(bytes(&vault, SecretPlace::AppOnly, KEYS).unwrap(), b"{}");
        // and kept only where the app alone reads
        assert!(vault.kept.lock().unwrap().keys().all(|(place, _)| *place == SecretPlace::AppOnly));
    }

    #[test]
    fn keys_that_cannot_be_read_are_never_written_over() {
        let vault = Memory::default();
        keep_key(&vault, "openai", Some("sk-1")).unwrap();
        let before = bytes(&vault, SecretPlace::AppOnly, KEYS);
        // the phone locked since it started
        *vault.failing.lock().unwrap() = Some(-25308);
        assert_eq!(key(&vault, "openai"), None);
        assert_eq!(keep_key(&vault, "deepgram", Some("dg-1")), Err(KeyNotKept::Unread));
        *vault.failing.lock().unwrap() = None;
        assert_eq!(bytes(&vault, SecretPlace::AppOnly, KEYS), before);
        // something there that is not a set of keys: not "nothing kept" either
        vault.write(SecretPlace::AppOnly, KEYS.into(), b"not json".to_vec());
        assert_eq!(keep_key(&vault, "deepgram", Some("dg-1")), Err(KeyNotKept::Unread));
        assert_eq!(bytes(&vault, SecretPlace::AppOnly, KEYS).unwrap(), b"not json");
        // a write that fails says so
        vault.write(SecretPlace::AppOnly, KEYS.into(), b"{}".to_vec());
        vault.full.store(true, std::sync::atomic::Ordering::SeqCst);
        assert_eq!(keep_key(&vault, "deepgram", Some("dg-1")), Err(KeyNotKept::NotWritten));
        assert_eq!(KeyNotKept::Unread.words(DeviceKind::Phone), "Can\u{2019}t read your keys yet. Unlock your phone and try again.");
        assert_eq!(KeyNotKept::NotWritten.words(DeviceKind::Phone), "Couldn\u{2019}t keep your key on this phone. Try again.");
        assert_eq!(KeyNotKept::Unread.words(DeviceKind::Mac), "Can\u{2019}t read your keys yet. Unlock your Mac and try again.");
        assert_eq!(KeyNotKept::NotWritten.words(DeviceKind::Mac), "Couldn\u{2019}t keep your key on this Mac. Try again.");
    }

    #[test]
    fn keys_kept_at_once_are_all_kept() {
        let vault = Arc::new(Memory::default());
        let threads: Vec<_> = (0..8)
            .map(|i| {
                let vault = vault.clone();
                std::thread::spawn(move || keep_key(&*vault, &format!("p{i}"), Some(&format!("k{i}"))).unwrap())
            })
            .collect();
        threads.into_iter().for_each(|t| t.join().unwrap());
        assert!((0..8).all(|i| key(&*vault, &format!("p{i}")) == Some(format!("k{i}"))));
    }

    #[test]
    fn links_the_app_kept_before_read_as_they_were() {
        let vault = Arc::new(Memory::default());
        assert_eq!(pairing_links(vault.clone()), LinksFound::Nothing);
        // as the app's JSONEncoder wrote them
        vault.write(SecretPlace::Shared, LINKS.into(), br#"["https:\/\/airband.dev\/p#a1","https:\/\/airband.dev\/p#b2"]"#.to_vec());
        let found = LinksFound::Found { links: vec!["https://airband.dev/p#a1".into(), "https://airband.dev/p#b2".into()] };
        assert_eq!(pairing_links(vault.clone()), found);
        // kept again, they read the same, where the extension reads them
        assert!(keep_pairing_links(vault.clone(), vec!["https://airband.dev/p#c3".into()]));
        assert_eq!(pairing_links(vault.clone()), LinksFound::Found { links: vec!["https://airband.dev/p#c3".into()] });
        assert!(keep_pairing_links(vault.clone(), vec![]));
        assert_eq!(bytes(&vault, SecretPlace::Shared, LINKS).unwrap(), b"[]");
        assert_eq!(pairing_links(vault.clone()), LinksFound::Found { links: vec![] });
        assert!(vault.kept.lock().unwrap().keys().all(|(place, _)| *place == SecretPlace::Shared));
    }

    #[test]
    fn links_that_cannot_be_read_say_why_and_are_never_taken_for_none() {
        let vault = Arc::new(Memory::default());
        *vault.failing.lock().unwrap() = Some(-25308);
        assert_eq!(pairing_links(vault.clone()), LinksFound::Failed { status: -25308 });
        *vault.failing.lock().unwrap() = None;
        vault.write(SecretPlace::Shared, LINKS.into(), b"{\"not\":\"a list\"}".to_vec());
        assert_eq!(pairing_links(vault.clone()), LinksFound::Failed { status: UNDECODABLE });
        vault.full.store(true, std::sync::atomic::Ordering::SeqCst);
        assert!(!keep_pairing_links(vault.clone(), vec![]));
    }

    #[test]
    fn what_carries_a_secret_never_shows_it() {
        let read = SecretRead::Found { bytes: b"sk-very-secret".to_vec() };
        let links = LinksFound::Found { links: vec!["https://airband.dev/p#secret".into()] };
        for shown in [format!("{read:?}"), format!("{links:?}")] {
            assert!(!shown.contains("secret"), "{shown}");
        }
    }
}
