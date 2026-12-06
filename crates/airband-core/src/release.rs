//! A release as airband.dev publishes it, signed. Beside each version's files is `release.json`: which product
//! and version they are and the SHA-256 of each, and `release.json.sig`, its Ed25519 signature by airband's
//! release key, in base64 (the catalogue's form). Whoever installs a download checks it against that document
//! and that document against the key it already holds, never against a checksum the same server serves: anyone who
//! took the server or its bucket could replace both a file and its checksum, but not the signature.
//!
//! The key that signs is held offline (docs/release-signing.md says where); its public half is pinned here, in
//! `release.key`, and written into each install script by `scripts/release-key.sh`, which a test holds to this.
//! It is not the catalogue's key: a signature by one is never taken as the other's, so a catalogue could not pass
//! for a release, nor a release for a catalogue.
use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use std::collections::BTreeMap;

/// The shape of the document, said in it: a later shape is a new name, never this one read another way.
pub const SCHEMA: &str = "airband.release/1";
/// The tower: `airband`, under `releases/<version>/`.
pub const TOWER: &str = "airband";
/// The Windows client, under `releases/client/windows/<version>/`.
pub const WINDOWS_CLIENT: &str = "airband-client-windows";

/// The public half of the release key, in base64, or `unset` before one was made.
const KEY: &str = include_str!("release.key");

/// The document, as `release.json` holds it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Release {
    pub schema: String,
    pub product: String,
    pub version: String,
    /// Each file by its name as published, with its SHA-256 in lower-case hex.
    pub files: BTreeMap<String, String>,
}

/// Why a download, or the document that vouches for it, is not taken.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refused {
    /// This build was made before a release key was: it cannot tell a signed release from any other.
    NoKey,
    /// The signature is not airband's release key's over this document, or does not read.
    NotSigned,
    /// The document does not read as a release: why.
    Unreadable(String),
    /// It is of a shape this build does not read (it says this).
    OtherShape(String),
    /// It is a release of something else (it says this).
    OtherProduct(String),
    /// It is a release of another version (it says this): an older release's document cannot vouch for a newer
    /// file, nor the other way round.
    OtherVersion(String),
    /// The release has no file of this name.
    NoSuchFile(String),
    /// The file is not the one the release names.
    WrongFile(String),
}

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Refused::NoKey => f.write_str("this build holds no release key, so it cannot check a release's signature"),
            Refused::NotSigned => f.write_str("the release is not signed by airband's release key"),
            Refused::Unreadable(why) => write!(f, "the release does not read: {why}"),
            Refused::OtherShape(said) => write!(f, "the release is of a shape this build does not read ({said}; it reads {SCHEMA})"),
            Refused::OtherProduct(said) => write!(f, "that is a release of {said}"),
            Refused::OtherVersion(said) => write!(f, "that is the release of version {said}"),
            Refused::NoSuchFile(name) => write!(f, "the release has no file {name}"),
            Refused::WrongFile(name) => write!(f, "{name} is not the file the release names"),
        }
    }
}

impl std::error::Error for Refused {}

/// The release key's public half this build holds: none before one was made.
pub fn key() -> Option<[u8; 32]> {
    key_of(KEY)
}

fn key_of(text: &str) -> Option<[u8; 32]> {
    crate::encode::unbase64(text.trim())?.try_into().ok()
}

/// Is this document signed by the release key this build holds?
pub fn signed(document: &[u8], signature: &str) -> Result<(), Refused> {
    signed_by(&key().ok_or(Refused::NoKey)?, document, signature)
}

/// Is this document signed by this key? For a key other than the one built in: a test's own.
pub fn signed_by(key: &[u8; 32], document: &[u8], signature: &str) -> Result<(), Refused> {
    let key = VerifyingKey::from_bytes(key).map_err(|_| Refused::NotSigned)?;
    let sig = crate::encode::unbase64(signature).ok_or(Refused::NotSigned)?;
    let sig = Signature::from_slice(&sig).map_err(|_| Refused::NotSigned)?;
    // strict: a key or a signature of a small order, which no key airband made has, is refused
    key.verify_strict(document, &sig).map_err(|_| Refused::NotSigned)
}

/// The document, signed by the release key this build holds, read as the release of this product and version.
pub fn open(document: &[u8], signature: &str, product: &str, version: &str) -> Result<Release, Refused> {
    signed(document, signature)?;
    read(document, product, version)
}

/// The same, signed by this key.
pub fn open_with(key: &[u8; 32], document: &[u8], signature: &str, product: &str, version: &str) -> Result<Release, Refused> {
    signed_by(key, document, signature)?;
    read(document, product, version)
}

/// The document read as the release of this product and version, its signature not looked at: only ever after
/// [`signed`].
fn read(document: &[u8], product: &str, version: &str) -> Result<Release, Refused> {
    let r: Release = serde_json::from_slice(document).map_err(|e| Refused::Unreadable(e.to_string()))?;
    if r.schema != SCHEMA {
        return Err(Refused::OtherShape(r.schema));
    }
    if let Some((name, _)) = r.files.iter().find(|(name, sum)| !name_fits(name) || !sum_fits(sum)) {
        return Err(Refused::Unreadable(format!("it names a file as no release does: {name}")));
    }
    if r.product != product {
        return Err(Refused::OtherProduct(r.product));
    }
    if r.version != version {
        return Err(Refused::OtherVersion(r.version));
    }
    Ok(r)
}

impl Release {
    /// Is this file, by its name as published and the SHA-256 of what was downloaded, the one the release names?
    pub fn check(&self, name: &str, sha256: &str) -> Result<(), Refused> {
        match self.files.get(name) {
            None => Err(Refused::NoSuchFile(name.to_string())),
            Some(want) if want.eq_ignore_ascii_case(sha256.trim()) => Ok(()),
            Some(_) => Err(Refused::WrongFile(name.to_string())),
        }
    }
}

/// The document for these files, as it is published and signed. One line to each file, `"<name>": "<sha256>"`,
/// in the order of their names: install.sh reads it line by line, having no JSON reader, once its signature
/// holds. None when a name or a sum is not one a release has.
pub fn document(product: &str, version: &str, files: BTreeMap<String, String>) -> Option<String> {
    let files: BTreeMap<String, String> = files.into_iter().map(|(n, s)| (n, s.to_ascii_lowercase())).collect();
    if files.is_empty() || files.iter().any(|(n, s)| !name_fits(n) || !sum_fits(s)) || !name_fits(version) || !name_fits(product) {
        return None;
    }
    let r = Release { schema: SCHEMA.into(), product: product.into(), version: version.into(), files };
    serde_json::to_string_pretty(&r).ok().map(|text| text + "\n")
}

/// A document's signature by the key whose 32-byte seed this is, in base64: what `release.json.sig` holds.
pub fn sign(seed: &[u8; 32], document: &[u8]) -> String {
    crate::encode::base64(&SigningKey::from_bytes(seed).sign(document).to_bytes())
}

/// The public half of the key whose seed this is, in base64: what `release.key` and the install scripts pin.
pub fn public_of(seed: &[u8; 32]) -> String {
    crate::encode::base64(SigningKey::from_bytes(seed).verifying_key().as_bytes())
}

/// A file's name as a release publishes it: letters, digits, `.`, `-` and `_`, so it is safe in a line of shell and
/// a path on every system.
fn name_fits(name: &str) -> bool {
    !name.is_empty() && name.len() <= 200 && !name.starts_with('.') && name.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
}

fn sum_fits(sum: &str) -> bool {
    sum.len() == 64 && sum.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}

#[cfg(test)]
mod tests;
