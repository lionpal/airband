use super::*;

// Throwaway keys, made from fixed seeds here and nowhere else: never the release key.
const SIGNER: [u8; 32] = [7; 32];
const SOMEONE_ELSE: [u8; 32] = [9; 32];

fn public(seed: &[u8; 32]) -> [u8; 32] {
    key_of(&public_of(seed)).unwrap()
}

fn files() -> BTreeMap<String, String> {
    [("airband-1.2.3-x86_64-unknown-linux-gnu.tar.gz", "a".repeat(64)), ("airband-1.2.3-x86_64-pc-windows-msvc.zip", "b".repeat(64))].into_iter().map(|(n, s)| (n.to_string(), s)).collect()
}

fn signed_release() -> (String, String) {
    let doc = document(TOWER, "1.2.3", files()).unwrap();
    let sig = sign(&SIGNER, doc.as_bytes());
    (doc, sig)
}

#[test]
fn a_release_signed_is_taken_and_vouches_for_its_files() {
    let (doc, sig) = signed_release();
    let r = open_with(&public(&SIGNER), doc.as_bytes(), &sig, TOWER, "1.2.3").unwrap();
    assert_eq!(r.check("airband-1.2.3-x86_64-unknown-linux-gnu.tar.gz", &"a".repeat(64)), Ok(()));
    // a sum as Windows writes it, in capitals, is the same sum
    assert_eq!(r.check("airband-1.2.3-x86_64-pc-windows-msvc.zip", &"B".repeat(64)), Ok(()));
}

#[test]
fn a_file_changed_is_refused() {
    let (doc, sig) = signed_release();
    let r = open_with(&public(&SIGNER), doc.as_bytes(), &sig, TOWER, "1.2.3").unwrap();
    let name = "airband-1.2.3-x86_64-unknown-linux-gnu.tar.gz";
    assert_eq!(r.check(name, &"c".repeat(64)), Err(Refused::WrongFile(name.into())));
    assert_eq!(r.check("airband-1.2.3-aarch64-apple-darwin.tar.gz", &"a".repeat(64)), Err(Refused::NoSuchFile("airband-1.2.3-aarch64-apple-darwin.tar.gz".into())));
}

#[test]
fn a_list_changed_after_signing_is_refused() {
    let (doc, sig) = signed_release();
    // the sum of a file swapped for another's: what someone who took the server would do
    let changed = doc.replacen(&"a".repeat(64), &"c".repeat(64), 1);
    assert_ne!(changed, doc);
    assert_eq!(open_with(&public(&SIGNER), changed.as_bytes(), &sig, TOWER, "1.2.3"), Err(Refused::NotSigned));
    // one byte of white space is a change too
    assert_eq!(open_with(&public(&SIGNER), format!("{doc} ").as_bytes(), &sig, TOWER, "1.2.3"), Err(Refused::NotSigned));
}

#[test]
fn a_list_signed_by_another_key_is_refused() {
    let doc = document(TOWER, "1.2.3", files()).unwrap();
    let sig = sign(&SOMEONE_ELSE, doc.as_bytes());
    assert_eq!(open_with(&public(&SIGNER), doc.as_bytes(), &sig, TOWER, "1.2.3"), Err(Refused::NotSigned));
    // and a signature that is not one at all
    assert_eq!(open_with(&public(&SIGNER), doc.as_bytes(), "not a signature", TOWER, "1.2.3"), Err(Refused::NotSigned));
    assert_eq!(open_with(&public(&SIGNER), doc.as_bytes(), "", TOWER, "1.2.3"), Err(Refused::NotSigned));
}

#[test]
fn a_signed_list_of_another_version_or_product_vouches_for_nothing_here() {
    let (doc, sig) = signed_release();
    // an older release's list, signed in its day, cannot vouch for a file said to be of a newer one
    assert_eq!(open_with(&public(&SIGNER), doc.as_bytes(), &sig, TOWER, "1.2.4"), Err(Refused::OtherVersion("1.2.3".into())));
    assert_eq!(open_with(&public(&SIGNER), doc.as_bytes(), &sig, WINDOWS_CLIENT, "1.2.3"), Err(Refused::OtherProduct(TOWER.into())));
}

#[test]
fn a_list_of_another_shape_is_refused_though_signed() {
    let doc = document(TOWER, "1.2.3", files()).unwrap().replace(SCHEMA, "airband.release/2");
    let sig = sign(&SIGNER, doc.as_bytes());
    assert_eq!(open_with(&public(&SIGNER), doc.as_bytes(), &sig, TOWER, "1.2.3"), Err(Refused::OtherShape("airband.release/2".into())));
}

#[test]
fn a_name_no_release_has_is_never_written_or_read() {
    for bad in ["../airband", "a\"b", "with space", ".hidden", ""] {
        let mut f = files();
        f.insert(bad.into(), "a".repeat(64));
        assert_eq!(document(TOWER, "1.2.3", f), None, "{bad}");
    }
    assert_eq!(document(TOWER, "1.2.3", [("a.zip".to_string(), "abc".to_string())].into()), None);
    assert_eq!(document(TOWER, "1.2.3", BTreeMap::new()), None);
    // signed all the same, by a key that signs anything: still not read
    let doc = document(TOWER, "1.2.3", files()).unwrap().replace("airband-1.2.3-x86_64-pc-windows-msvc.zip", "../x");
    let sig = sign(&SIGNER, doc.as_bytes());
    assert!(matches!(open_with(&public(&SIGNER), doc.as_bytes(), &sig, TOWER, "1.2.3"), Err(Refused::Unreadable(_))));
}

/// install.sh has no JSON reader: once the signature holds it reads a field, or a file's sum, as the line
/// `  "<key>": "<value>",` split at its quotes into five parts (its awk). Each must read so, and nothing else.
#[test]
fn the_list_reads_line_by_line_as_install_sh_reads_it() {
    let doc = document(TOWER, "1.2.3", files()).unwrap();
    let field = |key: &str| doc.lines().map(|l| l.split('"').collect::<Vec<_>>()).find(|p| p.len() == 5 && p[1] == key && p[2] == ": ").map(|p| p[3].to_string());
    assert_eq!(field("schema").as_deref(), Some(SCHEMA));
    assert_eq!(field("product").as_deref(), Some(TOWER));
    assert_eq!(field("version").as_deref(), Some("1.2.3"));
    for (name, sum) in files() {
        assert_eq!(field(&name), Some(sum));
    }
    assert_eq!(field("files"), None);
    let script = include_str!("../../../../site/install.sh");
    assert!(script.contains(r#"awk -F'"' -v key="$2" 'NF == 5 && $2 == key && $3 == ": " { print $4; exit }'"#), "install.sh reads the list another way: change this test with it");
}

#[test]
fn a_build_with_no_key_takes_no_release_as_signed() {
    let (doc, sig) = signed_release();
    match key() {
        None => assert_eq!(signed(doc.as_bytes(), &sig), Err(Refused::NoKey)),
        // a release key, and a throwaway one is not it
        Some(k) => {
            assert_ne!(k, public(&SIGNER));
            assert_eq!(signed(doc.as_bytes(), &sig), Err(Refused::NotSigned));
        }
    }
}

/// The key built in here is the one each install script pins: `scripts/release-key.sh` writes all four, and
/// one changed by hand alone would refuse every release, or take one this build would not.
#[test]
fn every_install_script_pins_the_key_built_in() {
    let pinned = KEY.trim();
    assert!(pinned == "unset" || key().is_some(), "release.key holds neither a key nor `unset`: {pinned}");
    let sh = include_str!("../../../../site/install.sh");
    assert_eq!(sh.lines().filter(|l| l.starts_with("release_key=")).collect::<Vec<_>>(), [format!("release_key={pinned}")]);
    for (name, script) in [("install.ps1", include_str!("../../../../site/install.ps1")), ("install-client.ps1", include_str!("../../../../site/install-client.ps1"))] {
        let lines: Vec<&str> = script.lines().map(str::trim).filter(|l| l.starts_with("$releaseKey =")).collect();
        assert_eq!(lines, [format!("$releaseKey = '{pinned}'")], "{name}");
    }
}

/// The two PowerShell installers check a release with the same code, word for word: each is run on its own
/// (`irm … | iex`), so neither can take it from the other.
#[test]
fn both_powershell_installers_check_a_release_with_the_same_code() {
    let part = |script: &'static str| {
        let from = script.find("# --- the release's signature").expect("the shared part starts");
        let to = script.find("# --- end of the part that is the same in both ---").expect("the shared part ends");
        script[from..to].replace("\r\n", "\n")
    };
    assert_eq!(part(include_str!("../../../../site/install.ps1")), part(include_str!("../../../../site/install-client.ps1")));
}

/// install.sh first asks openssl to check RFC 8032's second example, to tell an openssl that cannot check Ed25519
/// from a signature that does not hold. The example it holds must be one that holds.
#[test]
fn the_example_install_sh_tries_openssl_on_holds() {
    let sh = include_str!("../../../../site/install.sh");
    let quoted = |after: &str| {
        let at = sh.find(after).unwrap() + after.len();
        sh[at..].split('\'').nth(1).unwrap().to_string()
    };
    let sig = quoted("printf %s ");
    let key: [u8; 32] = crate::encode::unbase64(&quoted("ed25519_holds \"$1\" ")).unwrap().try_into().unwrap();
    assert_eq!(signed_by(&key, b"r", &sig), Ok(()));
    assert_eq!(signed_by(&key, b"s", &sig), Err(Refused::NotSigned));
    // the same example, as RFC 8032 writes it
    assert_eq!(crate::encode::hex(&key), "3d4017c3e843895a92b70aa74d1b7ebc9c982ccf2ec4968cc0cd55f12af4660c");
}

/// The PEM install.sh makes of the key: the 12 bytes that say "an Ed25519 public key" in front of its 32, which
/// in base64 are a fixed 16 characters before the key's own 44.
#[test]
fn the_pem_install_sh_makes_is_the_key() {
    let prefix = crate::encode::unbase64("MCowBQYDK2VwAyEA").unwrap();
    assert_eq!(crate::encode::hex(&prefix), "302a300506032b6570032100");
    let k = public_of(&SIGNER);
    let whole = crate::encode::unbase64(&format!("MCowBQYDK2VwAyEA{k}")).unwrap();
    assert_eq!(&whole[12..], &public(&SIGNER));
}

#[test]
fn the_pinned_key_reads_from_its_file_as_scripts_release_key_sh_writes_it() {
    assert_eq!(key_of("unset\n"), None);
    assert_eq!(key_of(&format!("{}\n", public_of(&SIGNER))), Some(public(&SIGNER)));
    // not 32 bytes: no key, never a key cut or padded
    assert_eq!(key_of("AAAA\n"), None);
}
