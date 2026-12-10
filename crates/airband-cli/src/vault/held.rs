//! A secret of his own that the system keeps for him, to seal the tower's keys with: his Windows sign-in (the Data
//! Protection API), or on Linux a key in his login keyring (the Secret Service, where the session's bus offers
//! one) or, with no keyring (a server with no desktop), a key systemd seals for his user on this machine
//! (`systemd-creds --user`, systemd 256 and later): with the machine's TPM where it has one, and with a host key
//! only root can read. A machine's id is no secret: any program on it can read it, and with it and a copy of airband's folder
//! the keys sealed with the id alone open. What one of these seals opens only for him, signed in.
//!
//! Neither ever asks anything on the screen. Windows opens what it sealed in any session he signed in to with
//! his password, PIN or face: at the computer, over Remote Desktop, and the task airband starts at sign-in. It
//! does not in one signed in another way (SSH with a key, a service). A login keyring gives its key only while
//! it is unlocked, which logging in at the computer does. systemd opens what it sealed for the same user on the
//! same machine, with nobody there. Where none can, the words say so and what to do;
//! what they sealed is never opened, or sealed again, any other way.
use serde::{Deserialize, Serialize};

/// What holds the keys for him.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum Holder {
    /// His Windows sign-in: the Data Protection API, for this user alone.
    Windows,
    /// A key kept in his login keyring, through the Secret Service on the session's bus.
    SecretService,
    /// A key systemd sealed for his user on this machine (`systemd-creds --user`), kept beside the keys.
    SystemdCreds,
    /// The tests' own, standing in for either.
    #[cfg(test)]
    StandIn,
}

impl Holder {
    /// What the keys are sealed with, in words for him: "sealed …".
    pub(crate) fn under(self) -> &'static str {
        match self {
            Holder::Windows => "under your Windows sign-in",
            Holder::SecretService => "with a key in your login keyring",
            Holder::SystemdCreds => "with a key systemd keeps for your user",
            #[cfg(test)]
            Holder::StandIn => "by the tests' stand-in",
        }
    }

    /// Why it would not seal or open them here, and what to do: never a reason to try another way.
    fn refused(self, doing: &str, why: &str) -> String {
        match self {
            Holder::Windows => format!(
                "Windows would not {doing} airband's keys here ({why}). They are sealed under your Windows sign-in, which Windows opens only in a session you signed in to with your password, PIN or face: at the computer, over Remote Desktop, or the airband that starts at sign-in. An SSH session signed in with a key, or a service, is not one. Run this at the computer, or over SSH signed in with your password; a command that needs no key works from here"
            ),
            Holder::SecretService => format!(
                "your login keyring would not {doing} airband's keys here ({why}). They are sealed with a key it keeps, which it gives only while it is unlocked: log in at the computer, or unlock the keyring, and try again. The tower waits for it by itself"
            ),
            Holder::SystemdCreds => format!("systemd would not {doing} airband's keys here ({why}). They open only for the user who sealed them, on this computer: run airband as that user"),
            #[cfg(test)]
            Holder::StandIn => format!("the tests' stand-in would not {doing} airband's keys ({why})"),
        }
    }
}

/// What this run can seal with now: Windows' always (it is asked when sealing), a login keyring when the session's
/// bus has one unlocked, else systemd where it seals for a user, and nothing on a Mac, where the keychain does
/// this for a signed build.
#[cfg(not(test))]
pub(crate) fn offered() -> Option<Holder> {
    #[cfg(windows)]
    return Some(Holder::Windows);
    #[cfg(target_os = "linux")]
    return if keyring::offered() { Some(Holder::SecretService) } else { creds::offered().then_some(Holder::SystemdCreds) };
    #[cfg(not(any(windows, target_os = "linux")))]
    None
}
/// In a test, only what the test says ([`tests_held`]): never his own sign-in or keyring unless it asks.
#[cfg(test)]
pub(crate) fn offered() -> Option<Holder> {
    tests_held::get().map(|stand| stand.holder)
}

/// Seal `plain` for him, as `bound` (what it is for: one thing sealed never opens as another).
#[cfg_attr(not(any(test, windows, target_os = "linux")), allow(unused_variables, reason = "a system with no holder of its own seals nothing"))]
pub(crate) fn hold(by: Holder, plain: &[u8], bound: &[u8]) -> Result<Vec<u8>, String> {
    #[cfg(test)]
    if tests_held::get().is_some_and(|stand| stand.refuses) {
        return Err(by.refused("seal", "the test has it refuse"));
    }
    let held: Result<Vec<u8>, String> = match by {
        #[cfg(windows)]
        Holder::Windows => dpapi::protect(plain, bound),
        #[cfg(target_os = "linux")]
        Holder::SecretService => keyring::key(true).and_then(|key| sealed(&key, plain, bound)),
        #[cfg(target_os = "linux")]
        Holder::SystemdCreds => creds::key(true).and_then(|key| sealed(&key, plain, bound)),
        #[cfg(test)]
        Holder::StandIn => sealed(&STAND_IN, plain, bound),
        #[allow(unreachable_patterns, reason = "each system has its own")]
        _ => Err("this system has no such holder".into()),
    };
    held.map_err(|why| by.refused("seal", &why))
}

/// What [`hold`] sealed as `bound`.
#[cfg_attr(not(any(test, windows, target_os = "linux")), allow(unused_variables, reason = "a system with no holder of its own seals nothing"))]
pub(crate) fn open(by: Holder, held: &[u8], bound: &[u8]) -> Result<Vec<u8>, String> {
    #[cfg(test)]
    if tests_held::get().is_some_and(|stand| stand.refuses) {
        return Err(by.refused("open", "the test has it refuse"));
    }
    let plain: Result<Vec<u8>, String> = match by {
        #[cfg(windows)]
        Holder::Windows => dpapi::unprotect(held, bound),
        #[cfg(target_os = "linux")]
        Holder::SecretService => keyring::key(false).and_then(|key| opened(&key, held, bound)),
        #[cfg(target_os = "linux")]
        Holder::SystemdCreds => creds::key(false).and_then(|key| opened(&key, held, bound)),
        #[cfg(test)]
        Holder::StandIn => opened(&STAND_IN, held, bound),
        #[allow(unreachable_patterns, reason = "each system has its own")]
        _ => Err("this system has no such holder".into()),
    };
    plain.map_err(|why| by.refused("open", &why))
}

/// `plain` sealed with a key of 32 bytes, its nonce first.
#[cfg_attr(not(any(test, target_os = "linux")), allow(dead_code, reason = "a key of his own is kept this way on Linux"))]
fn sealed(key: &[u8; 32], plain: &[u8], bound: &[u8]) -> Result<Vec<u8>, String> {
    use chacha20poly1305::aead::{Aead, KeyInit, Payload};
    let mut nonce = [0u8; 12];
    getrandom::fill(&mut nonce).map_err(|e| e.to_string())?;
    let body = chacha20poly1305::ChaCha20Poly1305::new(key.into()).encrypt((&nonce).into(), Payload { msg: plain, aad: bound }).map_err(|_| "it could not be sealed".to_string())?;
    Ok([nonce.as_slice(), &body].concat())
}
/// What [`sealed`] sealed with `key`.
#[cfg_attr(not(any(test, target_os = "linux")), allow(dead_code, reason = "a key of his own is kept this way on Linux"))]
fn opened(key: &[u8; 32], held: &[u8], bound: &[u8]) -> Result<Vec<u8>, String> {
    use chacha20poly1305::aead::{Aead, KeyInit, Payload};
    if held.len() < 12 + 16 {
        return Err("it is cut short".into());
    }
    let (nonce, body) = held.split_at(12);
    chacha20poly1305::ChaCha20Poly1305::new(key.into()).decrypt(nonce.into(), Payload { msg: body, aad: bound }).map_err(|_| "it does not open with the key it keeps, or the file was changed".to_string())
}

#[cfg(test)]
const STAND_IN: [u8; 32] = [7; 32];

/// The Data Protection API, for this user alone: what it seals opens only for him, on this computer, in a session
/// he signed in to. Never with a question on the screen.
#[cfg(windows)]
mod dpapi {
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData};

    /// Mixed into each seal with what it is for (Windows' "optional entropy"): what airband seals never opens
    /// for another program of his that asks Windows, and one of airband's things never opens as another.
    fn entropy(bound: &[u8]) -> Vec<u8> {
        [b"airband|".as_slice(), bound].concat()
    }

    fn blob(bytes: &[u8]) -> Result<CRYPT_INTEGER_BLOB, String> {
        Ok(CRYPT_INTEGER_BLOB { cbData: u32::try_from(bytes.len()).map_err(|_| "it is too long".to_string())?, pbData: bytes.as_ptr().cast_mut() })
    }

    /// What Windows made, copied out, and its memory given back.
    ///
    /// # Safety
    /// `out` is what CryptProtectData or CryptUnprotectData just made.
    unsafe fn taken(out: CRYPT_INTEGER_BLOB) -> Vec<u8> {
        if out.pbData.is_null() {
            return Vec::new();
        }
        // SAFETY: Windows made `cbData` bytes at `pbData`, and they are ours until given back
        let bytes = unsafe { std::slice::from_raw_parts(out.pbData, out.cbData as usize) }.to_vec();
        // SAFETY: made with LocalAlloc, as the API says, and given back once
        unsafe { LocalFree(out.pbData.cast()) };
        bytes
    }

    pub(super) fn protect(plain: &[u8], bound: &[u8]) -> Result<Vec<u8>, String> {
        let mixed = entropy(bound);
        let (data, mixed) = (blob(plain)?, blob(&mixed)?);
        let mut out = CRYPT_INTEGER_BLOB { cbData: 0, pbData: std::ptr::null_mut() };
        // SAFETY: both blobs point into slices that outlive the call, which only reads them; `out` is written
        if unsafe { CryptProtectData(&data, std::ptr::null(), &mixed, std::ptr::null(), std::ptr::null(), CRYPTPROTECT_UI_FORBIDDEN, &mut out) } == 0 {
            return Err(std::io::Error::last_os_error().to_string());
        }
        // SAFETY: just made by CryptProtectData
        Ok(unsafe { taken(out) })
    }

    pub(super) fn unprotect(held: &[u8], bound: &[u8]) -> Result<Vec<u8>, String> {
        let mixed = entropy(bound);
        let (data, mixed) = (blob(held)?, blob(&mixed)?);
        let mut out = CRYPT_INTEGER_BLOB { cbData: 0, pbData: std::ptr::null_mut() };
        // SAFETY: as in `protect`; no description is asked for
        if unsafe { CryptUnprotectData(&data, std::ptr::null_mut(), &mixed, std::ptr::null(), std::ptr::null(), CRYPTPROTECT_UI_FORBIDDEN, &mut out) } == 0 {
            return Err(std::io::Error::last_os_error().to_string());
        }
        // SAFETY: just made by CryptUnprotectData
        Ok(unsafe { taken(out) })
    }
}

/// A key of 32 bytes kept in his login keyring, one for each airband folder, read through the Secret Service on
/// the session's bus. The keyring is never unlocked from here: that would put a question on the screen, where
/// there may be nobody to answer it.
#[cfg(target_os = "linux")]
mod keyring {
    use secret_service::EncryptionType;
    use secret_service::blocking::{Collection, SecretService};
    use std::collections::HashMap;
    use std::ffi::OsString;

    /// The key, once read: the keyring is asked once in each run.
    static KEY: std::sync::OnceLock<[u8; 32]> = std::sync::OnceLock::new();

    /// How the key is found again: airband's, for this folder.
    fn attributes(folder: &str) -> HashMap<&str, &str> {
        HashMap::from([("application", "airband"), ("kept", "tower keys"), ("folder", folder)])
    }

    /// Does this session name a bus to ask on? Without one (a server with no desktop, most SSH sessions), there is
    /// no keyring to reach and nothing is tried.
    pub(super) fn bus_named(address: Option<OsString>, runtime: Option<OsString>) -> bool {
        address.is_some_and(|a| !a.is_empty()) || runtime.is_some_and(|dir| std::path::Path::new(&dir).join("bus").exists())
    }

    /// The default keyring, unlocked, for `work`.
    fn unlocked<T>(work: impl FnOnce(&Collection<'_>) -> Result<T, String>) -> Result<T, String> {
        if !bus_named(std::env::var_os("DBUS_SESSION_BUS_ADDRESS"), std::env::var_os("XDG_RUNTIME_DIR")) {
            return Err("this session has no bus to reach it on".into());
        }
        let service = SecretService::connect(EncryptionType::Dh).map_err(|e| format!("no Secret Service answered: {e}"))?;
        let keyring = service.get_default_collection().map_err(|e| format!("it has no default keyring: {e}"))?;
        if keyring.is_locked().map_err(|e| e.to_string())? {
            return Err("it is locked".into());
        }
        work(&keyring)
    }

    /// Is a keyring there, unlocked, to keep a key in?
    #[cfg_attr(test, allow(dead_code, reason = "a test never asks his own keyring"))]
    pub(super) fn offered() -> bool {
        KEY.get().is_some() || unlocked(|_| Ok(())).is_ok()
    }

    /// The key: the one kept for this folder, or (`make`) a new one kept there now when there is none.
    pub(super) fn key(make: bool) -> Result<[u8; 32], String> {
        if let Some(key) = KEY.get() {
            return Ok(*key);
        }
        let folder = crate::config::dir().display().to_string();
        let key = unlocked(|keyring| {
            let found = |keyring: &Collection<'_>| -> Result<Option<[u8; 32]>, String> {
                let items = keyring.search_items(attributes(&folder)).map_err(|e| e.to_string())?;
                let Some(item) = items.first() else { return Ok(None) };
                let secret = item.get_secret().map_err(|e| e.to_string())?;
                <[u8; 32]>::try_from(secret.as_slice()).map(Some).map_err(|_| "what it keeps for airband is not a key".to_string())
            };
            if let Some(key) = found(keyring)? {
                return Ok(key);
            }
            if !make {
                return Err("it keeps no key for airband's folder".into());
            }
            // made by one airband process at a time: two made at once would leave two, and one of them would be
            // the wrong one to open the file
            let _held = crate::lock::take(&crate::config::dir().join("keyring.lock"))?;
            if let Some(key) = found(keyring)? {
                return Ok(key);
            }
            let mut key = [0u8; 32];
            getrandom::fill(&mut key).map_err(|e| e.to_string())?;
            keyring.create_item("airband's keys", attributes(&folder), &key, false, "application/octet-stream").map_err(|e| format!("it did not take a key: {e}"))?;
            Ok(key)
        })?;
        Ok(*KEY.get_or_init(|| key))
    }
}

/// A key of 32 bytes that systemd sealed for his user on this machine (`systemd-creds --user`, systemd 256 and
/// later), kept in `keys.cred` beside the keys. systemd mixes in his user's id and name and the machine's id, and
/// seals with the machine's TPM where there is one and with a host key only root can read: a copy of airband's
/// folder, with the machine's id, opens nothing anywhere, and another user here cannot open it either. Nothing is
/// ever asked on the screen.
#[cfg(target_os = "linux")]
mod creds {
    use std::io::Write;
    use std::path::PathBuf;
    use std::process::Stdio;
    use std::time::{Duration, Instant};

    /// What the key is sealed as: a credential sealed as one thing never opens as another.
    const NAME: &str = "airband-keys";
    /// Long enough for systemd to start its service and ask a TPM, short of one that hangs.
    const WITHIN: Duration = Duration::from_secs(20);

    /// The key, once opened: systemd is asked once in each run.
    static KEY: std::sync::OnceLock<[u8; 32]> = std::sync::OnceLock::new();
    /// Whether systemd seals for a user here, once asked.
    static SEALS: std::sync::OnceLock<bool> = std::sync::OnceLock::new();

    fn at() -> PathBuf {
        crate::config::dir().join("keys.cred")
    }

    /// `systemd-creds --user` doing `what` with `input`: what it wrote, or why not.
    fn run(what: &str, input: &[u8]) -> Result<Vec<u8>, String> {
        let mut child = airband_io::child::command("systemd-creds")
            .args(["--user", what, &format!("--name={NAME}"), "-", "-"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("systemd-creds could not be run: {e}"))?;
        if let Some(mut stdin) = child.stdin.take() {
            stdin.write_all(input).map_err(|e| e.to_string())?;
        }
        let until = Instant::now() + WITHIN;
        loop {
            match child.try_wait() {
                Ok(Some(_)) => break,
                Ok(None) if Instant::now() < until => std::thread::sleep(Duration::from_millis(50)),
                _ => {
                    child.kill().ok();
                    child.wait().ok();
                    return Err(format!("systemd-creds did not answer within {} seconds", WITHIN.as_secs()));
                }
            }
        }
        let out = child.wait_with_output().map_err(|e| e.to_string())?;
        if out.status.success() {
            Ok(out.stdout)
        } else {
            Err(airband_core::prose::clip(String::from_utf8_lossy(&out.stderr).trim(), 160))
        }
    }

    /// Does systemd seal for a user here? A key sealed already says so; else a sealing is tried and opened again.
    #[cfg_attr(test, allow(dead_code, reason = "a test never asks the system"))]
    pub(super) fn offered() -> bool {
        KEY.get().is_some()
            || at().exists()
            || *SEALS.get_or_init(|| {
                let mut probe = [0u8; 16];
                getrandom::fill(&mut probe).is_ok() && run("encrypt", &probe).and_then(|sealed| run("decrypt", &sealed)).is_ok_and(|back| back == probe)
            })
    }

    /// The key: the one sealed beside the keys, or (`make`) a new one sealed there now when there is none.
    pub(super) fn key(make: bool) -> Result<[u8; 32], String> {
        if let Some(key) = KEY.get() {
            return Ok(*key);
        }
        let opened = |sealed: &[u8]| -> Result<[u8; 32], String> { <[u8; 32]>::try_from(run("decrypt", sealed)?.as_slice()).map_err(|_| "what it keeps for airband is not a key".to_string()) };
        let read = || airband_io::files::read_bytes(&at()).map_err(|e| format!("{} could not be read: {e}", at().display()));
        if let Some(sealed) = read()? {
            let key = opened(&sealed)?;
            return Ok(*KEY.get_or_init(|| key));
        }
        if !make {
            return Err(format!("there is no {}", at().display()));
        }
        // made by one airband process at a time: two made at once would leave the keys sealed with the wrong one
        let _held = crate::lock::take(&crate::config::dir().join("keys.cred.lock"))?;
        if let Some(sealed) = read()? {
            let key = opened(&sealed)?;
            return Ok(*KEY.get_or_init(|| key));
        }
        let mut key = [0u8; 32];
        getrandom::fill(&mut key).map_err(|e| e.to_string())?;
        let sealed = run("encrypt", &key)?;
        // opened again before it is kept: a key systemd would not give back is never used
        if opened(&sealed)? != key {
            return Err("it did not give back the key it sealed".into());
        }
        airband_io::files::write_private(&at(), &sealed).map_err(|e| format!("{} could not be written: {e}", at().display()))?;
        Ok(*KEY.get_or_init(|| key))
    }
}

/// Whether the session names a bus a login keyring could answer on (see `keyring::bus_named`).
#[cfg(all(test, target_os = "linux"))]
pub(crate) fn bus_named(address: Option<std::ffi::OsString>, runtime: Option<std::ffi::OsString>) -> bool {
    keyring::bus_named(address, runtime)
}

/// What a test has the system offer to seal with, and whether it refuses, as Windows does in a session he did not
/// sign in to with his password. None (the default): nothing, as on a server with no keyring.
#[cfg(test)]
pub(crate) mod tests_held {
    use super::Holder;

    #[derive(Debug, Clone, Copy)]
    pub(crate) struct Stand {
        pub(crate) holder: Holder,
        pub(crate) refuses: bool,
    }

    thread_local!(static STAND: std::cell::Cell<Option<Stand>> = const { std::cell::Cell::new(None) });
    pub(crate) fn set(stand: Option<Stand>) {
        STAND.with(|s| s.set(stand));
    }
    pub(crate) fn get() -> Option<Stand> {
        STAND.with(std::cell::Cell::get)
    }
}
