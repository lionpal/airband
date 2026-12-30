//! The pairing link: one string that tells a radio how to reach its tower, and what that computer is called.
//! Hosts store it and hand it to the radio unread; they know nothing about routes.
//!
//!   airband://pair?relay=https%3A%2F%2Frelay.example&secret=<64 hex>     through a relay, from anywhere
//!   airband://pair?secret=<64 hex>&at=http%3A%2F%2F192.168.1.20%3A7373   sealed the same way, with no relay: straight
//!                                                                        to the tower at its own addresses (several,
//!                                                                        with commas), on its network or a private one
//!   airband://pair?url=http%3A%2F%2F127.0.0.1%3A7373&token=<token>       unsealed, to a tower on this same machine:
//!                                                                        only a loopback address is read, so a
//!                                                                        token is never sent across a network
//!
//! Every link ends `&name=<the computer's name>`: a phone calls the computer that from the moment it is paired.
//! A computer whose system gives its model's identifier adds it (`&model=Mac16,10`): the phone shows the
//! computer's shape from it (`catalog::shape_of`). One whose system gives none adds nothing.
//!
//! A link starts with its version, `schema=airband.pair%2F1` ([`SPEAKS`]). One with none is from before versions
//! and reads as version 0, which has the same shape; a phone that reads no versions skips the field. A link newer
//! than this build reads is refused as such ([`NotALink::Newer`]): the app is to be updated. The secret is read
//! as 64 hex characters here, where the link is read, so a link with a broken one is never kept.
use crate::schema::{Said, Speaks};

/// The versions of the pairing link this build reads, and the one it writes.
pub const SPEAKS: Speaks = Speaks { name: "airband.pair", oldest: 0, newest: 1 };

/// What every canonical pairing link starts with.
const START: &str = "airband://pair?";
/// Web deep link for QR codes scanned by the phone's own camera app: the pairing query lives in the URL
/// fragment (`#...`), so browsers never transmit the secret to the server.
const WEB_START: &str = "https://airband.dev/pair#";
const WEB_WWW_START: &str = "https://www.airband.dev/pair#";

fn query_part(link: &str) -> Option<&str> {
    let trimmed = link.trim();
    trimmed
        .strip_prefix(START)
        .or_else(|| trimmed.strip_prefix(WEB_START))
        .or_else(|| trimmed.strip_prefix(WEB_WWW_START))
}

/// Its debug form says where it reaches and never the secret or the token.
#[derive(Clone, PartialEq, Eq)]
pub enum Pairing {
    Relay { relay: String, secret: String },
    /// No relay: every request goes straight to the tower, sealed with the keys the secret gives. `at` is where
    /// the tower was when the link was made; it says where it is now each time it is asked.
    Near { at: Vec<String>, secret: String },
    /// Unsealed, with the radio's token: only to a tower on this same machine, at a loopback address
    /// ([`is_this_machine`]). The command line's own way to its tower.
    Direct { url: String, token: String },
}

impl std::fmt::Debug for Pairing {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        use crate::redact::Shown;
        match self {
            Pairing::Relay { relay, secret } => f.debug_struct("Relay").field("relay", relay).field("secret", &Shown(secret)).finish(),
            Pairing::Near { at, secret } => f.debug_struct("Near").field("at", at).field("secret", &Shown(secret)).finish(),
            Pairing::Direct { url, token } => f.debug_struct("Direct").field("url", url).field("token", &Shown(token)).finish(),
        }
    }
}

/// Why a string is not a pairing link.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotALink {
    /// It does not start `airband://pair?`.
    NotOne,
    /// It does not say how to reach the computer.
    NoWay,
    /// It does not say what the computer is called.
    NoName,
    /// Its secret is not 64 hex characters: it was cut short or changed.
    Secret,
    /// It is from a newer airband than this app reads: the app is to be updated.
    Newer,
}

impl std::fmt::Display for NotALink {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            NotALink::NotOne => "a pairing link starts with airband://pair?",
            NotALink::NoWay => "that pairing link is cut short: copy it again, or scan the code",
            NotALink::NoName => "that pairing link has no computer name: pair again from your computer",
            NotALink::Secret => "that pairing link is damaged: copy it again, or scan the code",
            NotALink::Newer => "that pairing link is from a newer airband: update the app, then pair again",
        })
    }
}

/// A link's query, each value encoded: written with the same rules it is read by.
fn query(pairs: &[(&str, &str)]) -> String {
    url::form_urlencoded::Serializer::new(String::new()).extend_pairs(pairs).finish()
}

/// A link's field `name`, decoded: nothing when it is not there or empty.
fn field(query: &str, name: &str) -> Option<String> {
    url::form_urlencoded::parse(query.as_bytes()).find(|(k, _)| k == name).map(|(_, v)| v.into_owned()).filter(|v| !v.is_empty())
}

/// Is this a pairing secret: 32 bytes, as 64 hex characters.
fn is_secret(secret: &str) -> bool {
    secret.len() == 64 && secret.bytes().all(|b| b.is_ascii_hexdigit())
}

impl Pairing {
    /// How a link reaches its computer. A link that does not also say what the computer is called is not one.
    pub fn parse(link: &str) -> Result<Pairing, NotALink> {
        let query = query_part(link).ok_or(NotALink::NotOne)?;
        let get = |name: &str| field(query, name);
        match get("schema").map(|said| SPEAKS.read(&said)) {
            None | Some(Said::Speaks(_)) => {}
            Some(Said::Newer(_)) => return Err(NotALink::Newer),
            Some(Said::Older(_) | Said::Other) => return Err(NotALink::NotOne),
        }
        let tidy = |u: String| u.trim_end_matches('/').to_string();
        let at = get("at").map(|at| at.split(',').map(|a| tidy(a.to_string())).filter(|a| !a.is_empty()).collect::<Vec<_>>()).filter(|at| !at.is_empty());
        let pairing = match (get("relay"), get("secret"), get("url"), get("token")) {
            (Some(relay), Some(secret), _, _) => Pairing::Relay { relay: tidy(relay), secret },
            (None, Some(secret), _, _) if at.is_some() => Pairing::Near { at: at.unwrap_or_default(), secret },
            (_, _, Some(url), Some(token)) if is_this_machine(&url) => Pairing::Direct { url: tidy(url), token },
            _ => return Err(NotALink::NoWay),
        };
        if let Pairing::Relay { secret, .. } | Pairing::Near { secret, .. } = &pairing
            && !is_secret(secret)
        {
            return Err(NotALink::Secret);
        }
        get("name").ok_or(NotALink::NoName)?;
        Ok(pairing)
    }
    /// Normalize a valid pairing link (either `airband://pair?...` or `https://airband.dev/pair#...`) into its
    /// canonical `airband://pair?...` form for storage and deduplication.
    pub fn canonical(link: &str) -> Option<String> {
        Self::parse(link).ok()?;
        Some(format!("{START}{}", query_part(link)?))
    }
    /// What the computer a link pairs with is called: what a phone calls it from the moment it is paired.
    pub fn computer(link: &str) -> Result<String, NotALink> {
        Pairing::parse(link)?;
        let query = query_part(link).ok_or(NotALink::NotOne)?;
        field(query, "name").ok_or(NotALink::NoName)
    }
    /// The identifier of the model of the computer a link pairs with, as its system gave it. Empty when the link
    /// carries none.
    pub fn model(link: &str) -> String {
        let query = query_part(link).unwrap_or_default();
        field(query, "model").unwrap_or_default()
    }
    /// The link to the computer called `computer`, whose model goes by the identifier `model` (empty when its
    /// system gives none). A computer with no name has no link: Err.
    pub fn link(&self, computer: &str, model: &str) -> Result<String, NotALink> {
        if computer.trim().is_empty() {
            return Err(NotALink::NoName);
        }
        let way = match self {
            Pairing::Relay { relay, secret } => query(&[("relay", relay), ("secret", secret)]),
            Pairing::Near { at, secret } => query(&[("secret", secret), ("at", &at.join(","))]),
            Pairing::Direct { url, token } => query(&[("url", url), ("token", token)]),
        };
        let model = if model.is_empty() { String::new() } else { format!("&{}", query(&[("model", model)])) };
        Ok(format!("{START}{}&{way}{model}&{}", query(&[("schema", &SPEAKS.schema())]), query(&[("name", computer)])))
    }
    /// HTTPS deep-link form (`https://airband.dev/pair#<query>`) for QR codes so a phone's built-in Camera app
    /// opens Airband directly while keeping the secret in the client-only URL fragment.
    pub fn camera_link(&self, computer: &str, model: &str) -> Result<String, NotALink> {
        let link = self.link(computer, model)?;
        let query = link.strip_prefix(START).ok_or(NotALink::NotOne)?;
        Ok(format!("{WEB_START}{query}"))
    }
}

/// Whether an address is plain HTTP to this same machine: a loopback IP address, written as one (a name such as
/// `localhost` could be made to mean another machine). An unsealed link reaches nowhere else.
pub fn is_this_machine(url: &str) -> bool {
    let Some(rest) = url.trim().strip_prefix("http://") else { return false };
    let host_port = rest.split(['/', '?', '#']).next().unwrap_or_default();
    if host_port.contains('@') {
        return false;
    }
    let host = match host_port.strip_prefix('[') {
        Some(v6) => match v6.split_once(']') {
            Some((ip, port)) if port.is_empty() || port.starts_with(':') => ip,
            _ => return false,
        },
        None => host_port.rsplit_once(':').map_or(host_port, |(h, _)| h),
    };
    host.parse::<std::net::IpAddr>().is_ok_and(|ip| ip.is_loopback())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unsealed_link_reaches_only_this_machine() {
        for at in ["http://127.0.0.1:7373", "http://127.0.0.1", "http://127.5.0.1:80/", "http://[::1]:7373"] {
            assert!(is_this_machine(at), "{at}");
        }
        for at in ["http://100.64.0.7:7373", "http://192.168.1.20:7373", "https://127.0.0.1:7373", "http://localhost:7373", "http://127.0.0.1.example.com:7373", "http://127.0.0.1@evil.example:7373", "http://[::1].example:7373", "http://0.0.0.0:7373", "127.0.0.1:7373"] {
            assert!(!is_this_machine(at), "{at}");
        }
        // a link that would send its token to another machine is not read as a way to reach it
        let off = Pairing::Direct { url: "http://192.168.1.20:7373".into(), token: "t0k-en".into() }.link("Studio Mac", "").unwrap();
        assert_eq!(Pairing::parse(&off), Err(NotALink::NoWay));
    }

    #[test]
    fn round_trips() {
        for p in [Pairing::Relay { relay: "https://relay.example".into(), secret: "ab".repeat(32) }, Pairing::Near { at: vec!["http://192.168.1.20:7373".into(), "http://100.64.0.7:7373".into()], secret: "cd".repeat(32) }, Pairing::Direct { url: "http://127.0.0.1:7373".into(), token: "t0k-en".into() }] {
            let link = p.link("Studio Mac", "Mac16,9").unwrap();
            assert_eq!(Pairing::parse(&link).unwrap(), p);
            assert_eq!(Pairing::computer(&link).unwrap(), "Studio Mac");
            // the model goes and comes back exactly as the system gave it
            assert_eq!(Pairing::model(&link), "Mac16,9");
            assert_eq!(crate::catalog::shape_of(&Pairing::model(&link)), Some(crate::catalog::Shape::Studio));
            // a computer whose system gives no model: the link carries none, and says nothing of a shape
            let plain = p.link("Studio Mac", "").unwrap();
            assert!(!plain.contains("model="));
            assert_eq!((Pairing::parse(&plain).unwrap(), Pairing::model(&plain)), (p.clone(), String::new()));
        }
        assert_eq!(Pairing::parse("airband://pair?url=http%3A%2F%2F127.0.0.1%3A1%2F&token=a&name=x").unwrap(), Pairing::Direct { url: "http://127.0.0.1:1".into(), token: "a".into() });
    }
    #[test]
    fn a_link_always_says_what_its_computer_is_called() {
        let relay = Pairing::Relay { relay: "https://relay.example".into(), secret: "ab".repeat(32) };
        assert_eq!(relay.link(" ", "Mac16,10"), Err(NotALink::NoName));
        let nameless = format!("airband://pair?relay=https%3A%2F%2Frelay.example&secret={}", "ab".repeat(32));
        assert_eq!(Pairing::parse(&nameless), Err(NotALink::NoName));
        assert_eq!(Pairing::computer(&nameless), Err(NotALink::NoName));
        // where a link reaches its computer is not its name
        let direct = "airband://pair?url=http%3A%2F%2F127.0.0.1%3A7373&token=t";
        assert_eq!(Pairing::computer(direct), Err(NotALink::NoName));
    }
    #[test]
    fn a_link_says_its_version_and_one_from_before_versions_still_pairs() {
        let relay = Pairing::Relay { relay: "https://relay.example".into(), secret: "ab".repeat(32) };
        let link = relay.link("Studio Mac", "").unwrap();
        assert!(link.starts_with("airband://pair?schema=airband.pair%2F1&"), "{link}");
        // as a tower from before versions wrote it
        let before = format!("airband://pair?relay=https%3A%2F%2Frelay.example&secret={}&name=Studio+Mac", "ab".repeat(32));
        assert_eq!(Pairing::parse(&before), Ok(relay.clone()));
        // a phone from before versions reads a link by its fields alone: the version is one more it skips
        let fields: Vec<(String, String)> = url::form_urlencoded::parse(link.strip_prefix(START).unwrap().as_bytes()).into_owned().collect();
        assert!(fields.contains(&("secret".into(), "ab".repeat(32))) && fields.contains(&("name".into(), "Studio Mac".into())));
        // one from a newer airband is said to be so, and one that names another thing is not a link
        let newer = link.replace("airband.pair%2F1", "airband.pair%2F2");
        assert_eq!(Pairing::parse(&newer), Err(NotALink::Newer));
        assert_eq!(Pairing::parse(&link.replace("airband.pair%2F1", "airband.radio%2F1")), Err(NotALink::NotOne));
    }

    #[test]
    fn a_secret_that_is_not_64_hex_is_refused_where_the_link_is_read() {
        for secret in ["ab".repeat(31), "zz".repeat(32), "ab".repeat(33)] {
            for link in [format!("airband://pair?relay=https%3A%2F%2Fr&secret={secret}&name=x"), format!("airband://pair?secret={secret}&at=http%3A%2F%2F10.0.0.2%3A7373&name=x")] {
                assert_eq!(Pairing::parse(&link), Err(NotALink::Secret), "{link}");
            }
        }
        // a token is the tower's own, of any shape
        assert!(Pairing::parse("airband://pair?url=http%3A%2F%2F127.0.0.1%3A1&token=t&name=x").is_ok());
    }

    #[test]
    fn refuses_what_is_not_a_pairing() {
        assert_eq!(Pairing::parse("https://example.com/?relay=a&secret=b&name=x"), Err(NotALink::NotOne));
        assert_eq!(Pairing::parse("airband://pair?relay=https%3A%2F%2Fr&name=x"), Err(NotALink::NoWay));
        // a secret alone reaches nothing
        assert_eq!(Pairing::parse(&format!("airband://pair?secret={}&name=x", "ab".repeat(32))), Err(NotALink::NoWay));
        assert_eq!(Pairing::parse("airband://pair?url=%ZZ&token=&name=x"), Err(NotALink::NoWay));
    }

    #[test]
    fn camera_web_link_keeps_secret_in_fragment_and_canonicalizes_to_scheme() {
        let relay = Pairing::Relay { relay: "https://relay.example".into(), secret: "ab".repeat(32) };
        let canonical = relay.link("Studio Mac", "Mac16,9").unwrap();
        let web = relay.camera_link("Studio Mac", "Mac16,9").unwrap();
        assert!(web.starts_with("https://airband.dev/pair#schema=airband.pair%2F1&"), "{web}");
        assert!(!web.contains('?'), "query must stay in the fragment, never sent to the server: {web}");
        assert_eq!(Pairing::parse(&web), Ok(relay));
        assert_eq!(Pairing::computer(&web).unwrap(), "Studio Mac");
        assert_eq!(Pairing::model(&web), "Mac16,9");
        assert_eq!(Pairing::canonical(&web).as_deref(), Some(canonical.as_str()));
        assert_eq!(Pairing::canonical(&canonical).as_deref(), Some(canonical.as_str()));
        assert_eq!(Pairing::parse("https://airband.dev/pair?relay=https%3A%2F%2Fr&secret=ab&name=x"), Err(NotALink::NotOne));
    }
}
