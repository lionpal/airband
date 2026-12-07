//! `airband release`: the signed list of a release's files (`airband_core::release`), made, signed and checked
//! by the scripts that publish a release (scripts/sign-release.sh, scripts/check-signed.sh), and checked by
//! install.sh on a Mac, whose own openssl cannot check Ed25519. Checking is always against the key built in.
use airband_core::release;
use std::collections::BTreeMap;
use std::path::Path;

const USAGE: &str = "  airband release list <airband | airband-client-windows> <version> <file>…\n  airband release sign <key file> <release.json>\n  airband release key <key file>\n  airband release pulled <version>…\n  airband release check <release.json> <release.json.sig> --product <product> --version <version> [<file>…]";

pub(crate) fn command(args: &[String]) -> Result<(), String> {
    let read = crate::words("release", args.get(1..).unwrap_or_default(), &["--product", "--version"], &[])?;
    let words = &read.rest;
    match args.first().map(String::as_str) {
        // what release.json says: each file by its name, with its SHA-256 worked out here
        Some("list") => {
            let (product, version) = (words.first().ok_or(USAGE)?, words.get(1).ok_or(USAGE)?);
            known(product)?;
            let mut files = BTreeMap::new();
            for path in words.get(2..).unwrap_or_default() {
                files.insert(name_of(path)?, sha256_of(path)?);
            }
            print!("{}", release::document(product, version, files).ok_or("a release names at least one file, each by a plain name (letters, digits, . - _)")?);
            Ok(())
        }
        // only with the key this build holds the public half of: a list signed with any other would be refused by
        // every build and script, after it had been published
        Some("sign") => {
            let (key, doc) = (words.first().ok_or(USAGE)?, words.get(1).ok_or(USAGE)?);
            let seed = seed_of(key)?;
            let held = release::key().ok_or("this build holds no release key: pin its public half first (scripts/release-key.sh)")?;
            if release::public_of(&seed) != airband_core::encode::base64(&held) {
                return Err("that key is not the release key this build holds: nothing was signed".into());
            }
            println!("{}", release::sign(&seed, &bytes_of(doc)?));
            Ok(())
        }
        // releases/pulled.json: the versions taken back, signed as a release's list is (scripts/pull-release.sh)
        Some("pulled") => {
            print!("{}", airband_core::update::pulled_document(words).ok_or("each version taken back is numbered as a release is (0.9.33)")?);
            Ok(())
        }
        // the public half, to pin (scripts/release-key.sh); the private half is never printed
        Some("key") => {
            println!("{}", release::public_of(&seed_of(words.first().ok_or(USAGE)?)?));
            Ok(())
        }
        Some("check") => {
            let (doc, sig) = (words.first().ok_or(USAGE)?, words.get(1).ok_or(USAGE)?);
            let product = read.flag("product").ok_or(USAGE)?;
            let version = read.flag("version").ok_or(USAGE)?;
            known(product)?;
            let signature = String::from_utf8(bytes_of(sig)?).map_err(|_| release::Refused::NotSigned.to_string())?;
            let r = release::open(&bytes_of(doc)?, &signature, product, version).map_err(|e| e.to_string())?;
            for path in words.get(2..).unwrap_or_default() {
                r.check(&name_of(path)?, &sha256_of(path)?).map_err(|e| e.to_string())?;
            }
            println!("{product} {version}: signed with airband's release key, and every file given is one it names ({} given, {} named).", words.len() - 2, r.files.len());
            Ok(())
        }
        _ => Err(format!("airband release takes:\n{USAGE}")),
    }
}

fn known(product: &str) -> Result<(), String> {
    if [release::TOWER, release::WINDOWS_CLIENT].contains(&product) { Ok(()) } else { Err(format!("a release is of {} or {}, not {product}", release::TOWER, release::WINDOWS_CLIENT)) }
}

/// A file's name as it is published: the last part of its path.
fn name_of(path: &str) -> Result<String, String> {
    Path::new(path).file_name().and_then(|n| n.to_str()).map(str::to_string).ok_or_else(|| format!("{path} names no file"))
}

fn sha256_of(path: &str) -> Result<String, String> {
    use sha2::Digest;
    Ok(airband_core::encode::hex(&sha2::Sha256::digest(bytes_of(path)?)))
}

/// The key's 32-byte seed, in hex, alone in its file: the catalogue key's form.
fn seed_of(path: &str) -> Result<[u8; 32], String> {
    let text = String::from_utf8(bytes_of(path).map_err(|e| format!("cannot read the key file: {e}"))?).map_err(|_| "that file does not hold a key")?;
    airband_core::encode::unhex(text.trim()).and_then(|b| b.try_into().ok()).ok_or_else(|| "that file does not hold a key (32 bytes, in hex)".to_string())
}

fn bytes_of(path: &str) -> Result<Vec<u8>, String> {
    airband_io::files::read_bytes(Path::new(path)).map_err(|e| e.to_string())?.ok_or_else(|| format!("{path} is not there"))
}
