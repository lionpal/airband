//! Whether the Windows client may update itself to a version airband.dev names: the version's signed list of files
//! (`airband_core::release`) is checked against the release key built into this core, and so is the zip it
//! downloads, before anything is installed. airband.dev's own checksum is never what decides: whoever took the
//! server could change it with the zip.
use airband_core::release::{self, Refused};

/// What the client makes of the signed list of a version's files.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct DeskClientRelease {
    /// Why it is not taken, in words to show him; empty when it is airband's signed release of that version.
    pub refused: String,
    /// The zip of it this computer downloads, by its name as published, when it is taken: an Arm computer takes
    /// the Arm build where the release has one, and otherwise the x64 build, which Windows runs emulated.
    pub file: String,
}

/// Does this build hold a release key? One made before there was one cannot check a release, and updates as the
/// copies before it did, through the installer airband.dev serves.
#[uniffi::export]
pub fn client_release_key_held() -> bool {
    release::key().is_some()
}

/// The signed list of `version`'s files (`release.json` and the text of `release.json.sig`), checked.
#[uniffi::export]
pub fn client_release(document: Vec<u8>, signature: String, version: String, arm: bool) -> DeskClientRelease {
    release_with(release::key(), &document, &signature, &version, arm)
}

/// Why the zip downloaded (`file`, with the SHA-256 worked out of what arrived) is not the one the signed list
/// names; empty when it is.
#[uniffi::export]
pub fn client_download_refused(document: Vec<u8>, signature: String, version: String, file: String, sha256: String) -> String {
    download_refused_with(release::key(), &document, &signature, &version, &file, &sha256)
}

pub(crate) fn release_with(key: Option<[u8; 32]>, document: &[u8], signature: &str, version: &str, arm: bool) -> DeskClientRelease {
    match open(key, document, signature, version) {
        Err(why) => DeskClientRelease { refused: why, file: String::new() },
        Ok(r) => {
            let named = |chip: &str| format!("airband-client-{version}-windows-{chip}.zip");
            let file = [arm.then(|| named("arm64")), Some(named("x64"))].into_iter().flatten().find(|f| r.files.contains_key(f));
            match file {
                Some(file) => DeskClientRelease { refused: String::new(), file },
                None => DeskClientRelease { refused: format!("airband client {version} has no build for this computer"), file: String::new() },
            }
        }
    }
}

pub(crate) fn download_refused_with(key: Option<[u8; 32]>, document: &[u8], signature: &str, version: &str, file: &str, sha256: &str) -> String {
    match open(key, document, signature, version).and_then(|r| r.check(file, sha256).map_err(|e| said(&e))) {
        Ok(()) => String::new(),
        Err(why) => why,
    }
}

fn open(key: Option<[u8; 32]>, document: &[u8], signature: &str, version: &str) -> Result<release::Release, String> {
    let key = key.ok_or_else(|| said(&Refused::NoKey))?;
    release::open_with(&key, document, signature, release::WINDOWS_CLIENT, version).map_err(|e| said(&e))
}

/// The words for why: what was refused, then that nothing was installed.
fn said(why: &Refused) -> String {
    let what = match why {
        Refused::WrongFile(_) | Refused::NoSuchFile(_) => "The download is not the file airband signed".to_string(),
        other => {
            let s = other.to_string();
            let mut c = s.chars();
            c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
        }
    };
    format!("{what}, so nothing was installed.")
}
