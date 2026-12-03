//! The copy of the catalogue kept on this device, and fetching a newer one: the one place either is done, for
//! the app and the tower alike. Whether a copy is airband's and newer, and what is worth saying about it, are
//! core's (`airband_core::catalog::accept`, `news`).
use airband_core::catalog::{ADDRESS, KEPT, News, accept, news};
use airband_core::providers::Offer;
use std::path::Path;
use std::time::Duration;

/// Why nothing was fetched.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotFetched {
    /// No answer at all: no network, or the address could not be reached. Nothing to say.
    Unreachable,
    /// The address answered, with something other than 200: worth a line, since the catalogue should be there.
    Status(u16),
}

/// Something worth a line in a log about the catalogue on this device.
#[derive(Debug, Clone, PartialEq)]
pub enum Said {
    /// What a copy that was looked at holds, or why it was not taken ([`news`]).
    News(News),
    /// The copy kept here was not used, and why.
    KeptNotUsed(airband_core::catalog::NotTaken),
    /// The copy kept here could not be read, so the one built in is used.
    KeptUnreadable(String),
    /// A copy kept here with no signature beside it, or a signature and no copy.
    KeptHalf,
    /// The published copy's address answered with this status, not the catalogue.
    PublishedAnswered(u16),
    /// The published copy was not taken, and why.
    NotTaken(airband_core::catalog::NotTaken),
    /// The copy taken could not be kept for next time.
    NotKept(String),
}

impl std::fmt::Display for Said {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Said::News(n) => write!(f, "{n}"),
            Said::KeptNotUsed(why) => write!(f, "catalog: the copy kept here was not used ({why})"),
            Said::KeptUnreadable(e) => write!(f, "catalog: the copy kept here could not be read, so the one built in is used ({e})"),
            Said::KeptHalf => write!(f, "catalog: the copy kept here has no signature beside it (or a signature and no copy), so the one built in is used"),
            Said::PublishedAnswered(status) => write!(f, "catalog: the published copy could not be had (the address answered {status})"),
            Said::NotTaken(why) => write!(f, "catalog: the published copy was not taken ({why})"),
            Said::NotKept(e) => write!(f, "catalog: the copy taken could not be kept for next time ({e})"),
        }
    }
}

fn said_of(news: Vec<News>) -> Vec<Said> {
    news.into_iter().map(Said::News).collect()
}

/// Where a catalogue comes from: the published one, or a test's.
pub trait Fetch {
    /// The bytes at `address`, when it answered 200.
    fn get(&self, address: &str) -> Result<Vec<u8>, NotFetched>;
}

/// How long the published catalogue has to come.
const FETCHED_WITHIN: Duration = Duration::from_secs(6);

/// The published catalogue, over the network: a few seconds at most.
pub struct Published;
impl Fetch for Published {
    fn get(&self, address: &str) -> Result<Vec<u8>, NotFetched> {
        let mut res = crate::http::Client::new(FETCHED_WITHIN).send(crate::http::Ask::get(address)).map_err(|_| NotFetched::Unreachable)?;
        match res.status().as_u16() {
            200 => res.body_mut().read_to_vec().map_err(|_| NotFetched::Unreachable),
            status => Err(NotFetched::Status(status)),
        }
    }
}

/// The kept copy and its signature, in one file (`airband.kept.catalog/1`), so the two are always written
/// together: a copy is never kept beside the signature of another.
#[derive(serde::Serialize, serde::Deserialize)]
struct KeptPair {
    /// The catalogue's bytes, as they were signed: its JSON is UTF-8.
    catalog: String,
    sig: String,
}
impl airband_core::schema::Versioned for KeptPair {
    const SPEAKS: airband_core::schema::Speaks = airband_core::schema::Speaks { name: "airband.kept.catalog", oldest: 1, newest: 1 };
}
impl crate::kept::Keepable for KeptPair {}

/// Where the pair is kept in `dir`.
fn pair_at(dir: &Path) -> std::path::PathBuf {
    dir.join(KEPT).with_extension("pair.json")
}

/// Use the newest catalogue kept in `dir`, if it is newer than the one built in. Nothing is fetched. Returns
/// what is worth a line in a log. `speaks` says whether this program has the code for an offer.
pub fn load_kept(dir: &Path, speaks: &dyn Fn(&Offer) -> bool) -> Vec<Said> {
    let (doc, sig) = match crate::kept::read::<KeptPair>(&pair_at(dir)) {
        Ok(Some(pair)) => (pair.catalog.into_bytes(), pair.sig),
        Err(e) => return vec![Said::KeptUnreadable(e)],
        // kept by a build from before the pair: the copy and its signature in two files beside each other
        Ok(None) => {
            let at = dir.join(KEPT);
            match (crate::files::read_bytes(&at), crate::files::read_text(&at.with_extension("json.sig"))) {
                (Ok(Some(doc)), Ok(Some(sig))) => (doc, sig),
                // none kept yet: nothing to say
                (Ok(None), Ok(None)) => return Vec::new(),
                (Err(e), _) | (_, Err(e)) => return vec![Said::KeptUnreadable(e.to_string())],
                (Ok(_), Ok(_)) => return vec![Said::KeptHalf],
            }
        }
    };
    match accept(&doc, &sig) {
        Ok(taken) => said_of(news(&taken, speaks)),
        Err(why) => vec![Said::KeptNotUsed(why)],
    }
}

/// Keep this copy and its signature in `dir`, written whole and together: one that could not be is said, and the
/// copy kept before stays as it was. The two files of a build from before the pair are let go once it is kept.
fn keep(dir: &Path, doc: &[u8], sig: String) -> Vec<Said> {
    let kept = std::str::from_utf8(doc).map_err(std::io::Error::other).and_then(|catalog| crate::kept::save(&pair_at(dir), &KeptPair { catalog: catalog.to_string(), sig }));
    if let Err(e) = kept {
        return vec![Said::NotKept(e.to_string())];
    }
    let at = dir.join(KEPT);
    [at.with_extension("json.sig"), at].iter().filter_map(|old| crate::files::remove(old).err().map(|e| Said::NotKept(format!("{} could not be removed ({e})", old.display())))).collect()
}

/// Fetch the published catalogue and, if it is airband's and newer, use it and keep it in `dir`. True when
/// it is now the one in use, with what is worth a line in a log. Does nothing with no network.
pub fn refresh(dir: &Path, speaks: &dyn Fn(&Offer) -> bool) -> (bool, Vec<Said>) {
    refresh_from(&Published, dir, speaks)
}

/// [`refresh`], from `from`.
pub fn refresh_from(from: &dyn Fetch, dir: &Path, speaks: &dyn Fn(&Offer) -> bool) -> (bool, Vec<Said>) {
    let (doc, sig) = match (from.get(ADDRESS), from.get(&format!("{ADDRESS}.sig"))) {
        (Ok(doc), Ok(sig)) => (doc, sig),
        (Err(NotFetched::Status(status)), _) | (_, Err(NotFetched::Status(status))) => return (false, vec![Said::PublishedAnswered(status)]),
        _ => return (false, Vec::new()),
    };
    let sig = String::from_utf8_lossy(&sig).to_string();
    match accept(&doc, &sig) {
        Ok(taken) => {
            let mut lines = said_of(news(&taken, speaks));
            if taken.newer {
                lines.extend(keep(dir, &doc, sig));
            }
            (taken.newer, lines)
        }
        Err(why) => (false, vec![Said::NotTaken(why)]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::folder;

    struct Nothing;
    impl Fetch for Nothing {
        fn get(&self, _: &str) -> Result<Vec<u8>, NotFetched> {
            Err(NotFetched::Unreachable)
        }
    }
    struct Missing;
    impl Fetch for Missing {
        fn get(&self, _: &str) -> Result<Vec<u8>, NotFetched> {
            Err(NotFetched::Status(404))
        }
    }
    struct Forged;
    impl Fetch for Forged {
        fn get(&self, address: &str) -> Result<Vec<u8>, NotFetched> {
            Ok(if address.ends_with(".sig") { b"not a signature".to_vec() } else { b"{}".to_vec() })
        }
    }

    #[test]
    fn a_kept_copy_that_cannot_be_read_is_said_and_one_not_signed_is_never_kept() {
        let dir = folder();
        // nothing kept: nothing said
        assert!(load_kept(&dir, &|_| true).is_empty());
        // a copy kept without its signature: said, never passed over unseen
        std::fs::write(dir.join(KEPT), b"{}").unwrap();
        assert_eq!(load_kept(&dir, &|_| true), [Said::KeptHalf]);
        std::fs::remove_file(dir.join(KEPT)).unwrap();
        // no network: nothing, quietly; a forged copy: said, and nothing kept
        assert_eq!(refresh_from(&Nothing, &dir, &|_| true), (false, Vec::new()));
        // K-N1: an address that answers, but not with the catalogue, is said
        let (taken, said) = refresh_from(&Missing, &dir, &|_| true);
        assert!(!taken && said == [Said::PublishedAnswered(404)], "{said:?}");
        let (taken, said) = refresh_from(&Forged, &dir, &|_| true);
        assert!(!taken && matches!(said.as_slice(), [Said::NotTaken(_)]), "{said:?}");
        assert!(!dir.join(KEPT).exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_published_copy_is_its_bytes_on_200_the_status_otherwise_and_nothing_where_nothing_answers() {
        use std::io::{Read, Write};
        let serve = |answer: &'static str| {
            let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let at = format!("http://{}/catalog.json", listener.local_addr().unwrap());
            std::thread::spawn(move || {
                let (mut conn, _) = listener.accept().unwrap();
                assert!(conn.read(&mut [0u8; 2048]).unwrap() > 0);
                conn.write_all(answer.as_bytes()).unwrap();
            });
            at
        };
        assert_eq!(Published.get(&serve("HTTP/1.1 200 OK\r\ncontent-length: 2\r\nconnection: close\r\n\r\n{}")), Ok(b"{}".to_vec()));
        assert_eq!(Published.get(&serve("HTTP/1.1 404 Not Found\r\ncontent-length: 0\r\nconnection: close\r\n\r\n")), Err(NotFetched::Status(404)));
        let free = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
        assert_eq!(Published.get(&format!("http://{free}/catalog.json")), Err(NotFetched::Unreachable));
    }

    #[test]
    fn a_copy_and_its_signature_are_kept_together_in_one_file_and_two_from_before_are_still_read() {
        let dir = folder();
        let not_signed = || vec![Said::KeptNotUsed(airband_core::catalog::NotTaken::NotSigned)];
        // kept by a build from before the pair: still read
        std::fs::write(dir.join(KEPT), b"{}").unwrap();
        std::fs::write(dir.join(KEPT).with_extension("json.sig"), b"not a signature").unwrap();
        assert_eq!(load_kept(&dir, &|_| true), not_signed());
        // kept now: one file, read in place of the two, which are let go
        assert!(keep(&dir, b"{}", "not a signature".into()).is_empty());
        assert!(pair_at(&dir).exists() && !dir.join(KEPT).exists() && !dir.join(KEPT).with_extension("json.sig").exists());
        assert_eq!(load_kept(&dir, &|_| true), not_signed());
        // one that cannot be read is said
        std::fs::write(pair_at(&dir), b"{ half").unwrap();
        assert!(matches!(load_kept(&dir, &|_| true).as_slice(), [Said::KeptUnreadable(_)]));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
