//! The Windows client's update: a version's signed list and the zip it downloads, each checked before anything is
//! installed. Throwaway keys, from fixed seeds, never the release key.
use crate::desk::client_release::{download_refused_with, release_with};
use airband_core::release::{self, WINDOWS_CLIENT};
use std::collections::BTreeMap;

const SIGNER: [u8; 32] = [3; 32];
const SOMEONE_ELSE: [u8; 32] = [4; 32];

fn key(seed: &[u8; 32]) -> Option<[u8; 32]> {
    airband_core::encode::unbase64(&release::public_of(seed)).and_then(|k| k.try_into().ok())
}

fn list(chips: &[&str]) -> (String, String) {
    let files: BTreeMap<String, String> = chips.iter().map(|c| (format!("airband-client-1.3.140-windows-{c}.zip"), "d".repeat(64))).collect();
    let doc = release::document(WINDOWS_CLIENT, "1.3.140", files).unwrap();
    let sig = release::sign(&SIGNER, doc.as_bytes());
    (doc, sig)
}

#[test]
fn a_signed_release_names_the_zip_for_this_computer() {
    let (doc, sig) = list(&["x64", "arm64"]);
    assert_eq!(release_with(key(&SIGNER), doc.as_bytes(), &sig, "1.3.140", false).file, "airband-client-1.3.140-windows-x64.zip");
    assert_eq!(release_with(key(&SIGNER), doc.as_bytes(), &sig, "1.3.140", true).file, "airband-client-1.3.140-windows-arm64.zip");
    // no Arm build: an Arm computer runs the x64 one, emulated
    let (doc, sig) = list(&["x64"]);
    let r = release_with(key(&SIGNER), doc.as_bytes(), &sig, "1.3.140", true);
    assert_eq!((r.refused.as_str(), r.file.as_str()), ("", "airband-client-1.3.140-windows-x64.zip"));
    assert_eq!(download_refused_with(key(&SIGNER), doc.as_bytes(), &sig, "1.3.140", &r.file, &"d".repeat(64)), "");
}

#[test]
fn a_zip_changed_is_not_installed() {
    let (doc, sig) = list(&["x64"]);
    let said = download_refused_with(key(&SIGNER), doc.as_bytes(), &sig, "1.3.140", "airband-client-1.3.140-windows-x64.zip", &"e".repeat(64));
    assert_eq!(said, "The download is not the file airband signed, so nothing was installed.");
}

#[test]
fn a_list_changed_or_signed_by_another_key_is_not_taken() {
    let (doc, sig) = list(&["x64"]);
    let changed = doc.replace(&"d".repeat(64), &"e".repeat(64));
    for (doc, sig, key) in [(changed.clone(), sig.clone(), key(&SIGNER)), (doc.clone(), release::sign(&SOMEONE_ELSE, doc.as_bytes()), key(&SIGNER))] {
        let r = release_with(key, doc.as_bytes(), &sig, "1.3.140", false);
        assert_eq!((r.refused.as_str(), r.file.as_str()), ("The release is not signed by airband's release key, so nothing was installed.", ""));
        assert_ne!(download_refused_with(key, doc.as_bytes(), &sig, "1.3.140", "airband-client-1.3.140-windows-x64.zip", &"e".repeat(64)), "");
    }
    // a tower's release, or another version's, signed all the same, is not this
    let tower = release::document(release::TOWER, "1.3.140", [("airband-client-1.3.140-windows-x64.zip".to_string(), "d".repeat(64))].into()).unwrap();
    assert_ne!(release_with(key(&SIGNER), tower.as_bytes(), &release::sign(&SIGNER, tower.as_bytes()), "1.3.140", false).refused, "");
    assert_ne!(release_with(key(&SIGNER), doc.as_bytes(), &sig, "1.3.141", false).refused, "");
}

#[test]
fn a_build_with_no_key_takes_nothing_as_signed() {
    let (doc, sig) = list(&["x64"]);
    assert_ne!(release_with(None, doc.as_bytes(), &sig, "1.3.140", false).refused, "");
    assert_eq!(crate::desk::client_release::client_release_key_held(), release::key().is_some());
}
