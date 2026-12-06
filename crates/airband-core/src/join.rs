//! `airband.join/1`: a new client added from one he already has (docs/pairing-from-phone.md).
//!
//! One side shows a code (a QR, and the same as a link); the other scans or pastes it. The code carries a one-time
//! X25519 public key and where the two meet on the relay, never a secret. The scanner says hello there with a
//! one-time key of its own, and both make one key from the two ([`Shared`]); a six-digit check code from it is
//! compared on the side that showed the code, which proves the key it got through the relay is the scanner's.
//! Everything after hello is sealed with that key. Each of his computers seals the new client's pairing link to
//! the joiner's key alone ([`seal_to`]), so the inviter that carries it, and the relay, never hold it.
//!
//! Published standards only, as for the relay: X25519 (RFC 7748), HKDF-SHA256 (RFC 5869), and
//! XChaCha20-Poly1305 (ChaCha20-Poly1305, RFC 8439, with a 24-byte nonce), each message under a random nonce of
//! its own: at 192 bits two never meet, whatever is sealed and however often. Each direction of a meeting has a
//! key of its own made from the shared one, so one side's message can never be passed off as the other's.
use crate::encode::{base64_url, unbase64_url};
use crate::schema::{Said, Speaks};
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use curve25519_dalek::montgomery::MontgomeryPoint;
use hkdf::Hkdf;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// The versions of the join code and of what is said at a meeting that this build reads, and the one it writes.
pub const SPEAKS: Speaks = Speaks { name: "airband.join", oldest: 1, newest: 1 };

/// What every join code starts with.
const START: &str = "airband://join?";

/// How long a code is good for once made, in seconds.
pub const CODE_LIFE: u64 = 10 * 60;
/// A code whose `until` is further ahead than this, by a computer's clock, is refused: a code is never good for long.
pub const UNTIL_MOST: u64 = 15 * 60;

/// The most messages a meeting holds: hello, yes or no, the pairings, paired, and room for a retry.
pub const MEETING_MOST: usize = 8;
/// The largest message left at a meeting, in bytes.
pub const MEETING_MESSAGE: usize = 16 * 1024;
/// Where a meeting is on a relay.
pub const MEETING_ROUTE: &str = "/v1/meetings/{meeting}";
/// On opening a meeting: when it ends, in seconds since 1970.
pub const UNTIL_HEADER: &str = "x-airband-until";

/// Which side a client plays.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[cfg_attr(feature = "ffi", derive(uniffi::Enum))]
pub enum Role {
    /// The new client.
    Joiner,
    /// The client already paired with his computers.
    Inviter,
}

impl Role {
    pub fn word(self) -> &'static str {
        match self {
            Role::Joiner => "joiner",
            Role::Inviter => "inviter",
        }
    }
    pub fn other(self) -> Role {
        match self {
            Role::Joiner => Role::Inviter,
            Role::Inviter => Role::Joiner,
        }
    }
}

/// What kind of client one is. A kind a later build adds reads as `Other`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[cfg_attr(feature = "ffi", derive(uniffi::Enum))]
pub enum ClientKind {
    Phone,
    Mac,
    Pc,
    #[serde(other)]
    Other,
}

impl ClientKind {
    pub fn word(self) -> &'static str {
        match self {
            ClientKind::Phone => "phone",
            ClientKind::Mac => "mac",
            ClientKind::Pc => "pc",
            ClientKind::Other => "other",
        }
    }
    fn of(word: &str) -> ClientKind {
        match word {
            "phone" => ClientKind::Phone,
            "mac" => ClientKind::Mac,
            "pc" => ClientKind::Pc,
            _ => ClientKind::Other,
        }
    }
    /// What he calls one: "a phone", "a Mac", "a PC".
    pub fn a(self) -> &'static str {
        match self {
            ClientKind::Phone => "a phone",
            ClientKind::Mac => "a Mac",
            ClientKind::Pc => "a PC",
            ClientKind::Other => "a device",
        }
    }
}

/// A join code, as shown and as read. Its debug form leaves the key out: the code is said nowhere.
#[derive(Clone, PartialEq, Eq)]
pub struct Code {
    /// The role of the side that shows it.
    pub role: Role,
    /// That side's one-time public key.
    pub key: [u8; 32],
    /// The relay the two meet at.
    pub relay: String,
    /// What the side that shows it is called, and what kind it is.
    pub name: String,
    pub kind: ClientKind,
    /// When it stops being good, in seconds since 1970.
    pub until: u64,
}

impl std::fmt::Debug for Code {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Code").field("role", &self.role).field("kind", &self.kind).finish_non_exhaustive()
    }
}

/// Why a string is not a join code that can be used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotACode {
    /// It does not start `airband://join?`.
    NotOne,
    /// Something it needs is missing or broken.
    Broken,
    /// It is from a newer airband than this app reads.
    Newer,
    /// Its time is up.
    Expired,
}

impl std::fmt::Display for NotACode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            NotACode::NotOne => "that is not an airband code",
            NotACode::Broken => "that code is not whole: copy it again, or scan it",
            NotACode::Newer => "that code is from a newer version of airband: update the app, then try again",
            NotACode::Expired => "that code has run out: show a new one",
        })
    }
}

/// Is this a join code (whether or not it can still be used)?
pub fn is_code(text: &str) -> bool {
    text.trim().starts_with(START)
}

fn field(query: &str, name: &str) -> Option<String> {
    url::form_urlencoded::parse(query.as_bytes()).find(|(k, _)| k == name).map(|(_, v)| v.into_owned()).filter(|v| !v.is_empty())
}

impl Code {
    /// Read a code, as of `now` (seconds since 1970).
    pub fn parse(text: &str, now: u64) -> Result<Code, NotACode> {
        let query = text.trim().strip_prefix(START).ok_or(NotACode::NotOne)?;
        let get = |name: &str| field(query, name);
        match get("schema").map(|said| SPEAKS.read(&said)) {
            Some(Said::Speaks(_)) => {}
            Some(Said::Newer(_)) => return Err(NotACode::Newer),
            _ => return Err(NotACode::NotOne),
        }
        let role = match get("as").as_deref() {
            Some("joiner") => Role::Joiner,
            Some("inviter") => Role::Inviter,
            _ => return Err(NotACode::Broken),
        };
        let key = get("key").and_then(|k| unbase64_url(&k)).and_then(|k| <[u8; 32]>::try_from(k).ok()).ok_or(NotACode::Broken)?;
        let relay = get("relay").map(|r| r.trim_end_matches('/').to_string()).filter(|r| r.starts_with("https://") || r.starts_with("http://")).ok_or(NotACode::Broken)?;
        let name = get("name").map(|n| n.trim().chars().take(40).collect::<String>()).filter(|n| !n.is_empty()).ok_or(NotACode::Broken)?;
        let kind = ClientKind::of(&get("kind").unwrap_or_default());
        let until = get("until").and_then(|u| u.parse::<u64>().ok()).ok_or(NotACode::Broken)?;
        if until <= now {
            return Err(NotACode::Expired);
        }
        if until > now + UNTIL_MOST {
            return Err(NotACode::Broken);
        }
        Ok(Code { role, key, relay, name, kind, until })
    }
    /// The code as a link.
    pub fn link(&self) -> String {
        let query = url::form_urlencoded::Serializer::new(String::new())
            .extend_pairs([("schema", SPEAKS.schema().as_str()), ("as", self.role.word()), ("key", &base64_url(&self.key)), ("relay", &self.relay), ("name", &self.name), ("kind", self.kind.word()), ("until", &self.until.to_string())])
            .finish();
        format!("{START}{query}")
    }
    /// Where the two meet on the relay.
    pub fn meeting(&self) -> String {
        meeting_of(&self.key)
    }
}

/// Where two meet, from the shown key: the first 32 hex characters of a hash of it. Only one who has the code
/// knows it.
pub fn meeting_of(shown: &[u8; 32]) -> String {
    let mut h = Sha256::new();
    h.update(b"airband.join/1 meeting");
    h.update(shown);
    crate::encode::hex(&h.finalize()[..16])
}

/// A one-time X25519 key: made for one code or one hello, and forgotten with it.
#[derive(Clone)]
pub struct OneTime([u8; 32]);

impl std::fmt::Debug for OneTime {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("OneTime(…)")
    }
}

impl Default for OneTime {
    fn default() -> Self {
        Self::new()
    }
}

impl OneTime {
    pub fn new() -> OneTime {
        let mut secret = [0u8; 32];
        getrandom::fill(&mut secret).expect("the system has no random source");
        OneTime(secret)
    }
    pub fn public(&self) -> [u8; 32] {
        MontgomeryPoint::mul_base_clamped(self.0).to_bytes()
    }
    /// The secret this key and another make. None for a key that makes nothing (a point of small order).
    fn dh(&self, other: &[u8; 32]) -> Option<[u8; 32]> {
        let shared = MontgomeryPoint(*other).mul_clamped(self.0).to_bytes();
        (shared != [0u8; 32]).then_some(shared)
    }
    /// The key two sides of a meeting share: this side's key with the other's, the shown key and the scanner's
    /// in what is hashed, so both make the same and nobody else can.
    pub fn meet(&self, other: &[u8; 32], shown: &[u8; 32], scanner: &[u8; 32]) -> Option<Shared> {
        let dh = self.dh(other)?;
        let hk = Hkdf::<Sha256>::new(Some(b"airband.join/1"), &dh);
        let mut key = [0u8; 32];
        hk.expand(&[shown.as_slice(), scanner.as_slice()].concat(), &mut key).ok()?;
        Some(Shared(key))
    }
    /// Open what was sealed to this key alone ([`seal_to`]) under `label`: a pairing link sealed for one
    /// computer's entry does not open under another's.
    pub fn open(&self, label: &str, sealed: &[u8]) -> Option<Vec<u8>> {
        if sealed.len() < 32 + NONCE + 16 {
            return None;
        }
        let (from, rest) = sealed.split_at(32);
        let from: [u8; 32] = from.try_into().ok()?;
        let key = sealed_key(&self.dh(&from)?, &from, &self.public())?;
        open_with(&key, label.as_bytes(), rest)
    }
}

/// The nonce in front of every sealed message, in bytes.
const NONCE: usize = 24;

/// The key something sealed to one key is sealed with: the sender's one-time key and the receiver's are both in
/// what is hashed.
fn sealed_key(dh: &[u8; 32], from: &[u8; 32], to: &[u8; 32]) -> Option<[u8; 32]> {
    let hk = Hkdf::<Sha256>::new(Some(b"airband.join/1 sealed"), dh);
    let mut key = [0u8; 32];
    hk.expand(&[from.as_slice(), to.as_slice()].concat(), &mut key).ok()?;
    Some(key)
}

fn seal_with(key: &[u8; 32], aad: &[u8], plain: &[u8]) -> Vec<u8> {
    let mut nonce = [0u8; NONCE];
    getrandom::fill(&mut nonce).expect("the system has no random source");
    let sealed = XChaCha20Poly1305::new(key.into()).encrypt(XNonce::from_slice(&nonce), Payload { msg: plain, aad }).expect("sealing cannot fail");
    [nonce.as_slice(), &sealed].concat()
}

fn open_with(key: &[u8; 32], aad: &[u8], sealed: &[u8]) -> Option<Vec<u8>> {
    if sealed.len() < NONCE + 16 {
        return None;
    }
    let (nonce, body) = sealed.split_at(NONCE);
    XChaCha20Poly1305::new(key.into()).decrypt(XNonce::from_slice(nonce), Payload { msg: body, aad }).ok()
}

/// Seal something to a one-time key alone, with a key of the sender's made for this alone: only the holder of
/// that key's secret opens it, and only under the same `label`. What a computer hands a new client its pairing
/// in, labelled with the computer's name.
pub fn seal_to(to: &[u8; 32], label: &str, plain: &[u8]) -> Option<Vec<u8>> {
    let mine = OneTime::new();
    let from = mine.public();
    let key = sealed_key(&mine.dh(to)?, &from, to)?;
    Some([from.as_slice(), &seal_with(&key, label.as_bytes(), plain)].concat())
}

/// The key the two sides of a meeting share.
#[derive(Clone)]
pub struct Shared([u8; 32]);

impl std::fmt::Debug for Shared {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Shared(…)")
    }
}

impl Shared {
    /// The six-digit check code, as shown: "482 193".
    pub fn check_code(&self) -> String {
        let hk = Hkdf::<Sha256>::from_prk(&self.0).expect("a 32-byte key");
        let mut out = [0u8; 8];
        hk.expand(b"airband.join/1 code", &mut out).expect("8 bytes");
        let n = u64::from_be_bytes(out) % 1_000_000;
        format!("{:03} {:03}", n / 1000, n % 1000)
    }
    /// The key of one direction: what `from` says is sealed with it, and nothing the other side says is.
    fn from(&self, from: Side) -> [u8; 32] {
        let hk = Hkdf::<Sha256>::from_prk(&self.0).expect("a 32-byte key");
        let mut key = [0u8; 32];
        let info = match from {
            Side::Shower => "airband.join/1 shower\u{2192}scanner",
            Side::Scanner => "airband.join/1 scanner\u{2192}shower",
        };
        hk.expand(info.as_bytes(), &mut key).expect("32 bytes");
        key
    }
    /// Seal what this side says, as from `side` (the shower or the scanner).
    pub fn seal(&self, side: Side, said: &Inner) -> Vec<u8> {
        seal_with(&self.from(side), b"airband.join/1", &serde_json::to_vec(said).unwrap_or_default())
    }
    /// Open what the other side said, as from `side`.
    pub fn open(&self, side: Side, sealed: &[u8]) -> Option<Inner> {
        serde_json::from_slice(&open_with(&self.from(side), b"airband.join/1", sealed)?).ok()
    }
}

/// The two sides of a meeting, by what they did with the code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Shower,
    Scanner,
}

impl Side {
    fn word(self) -> &'static str {
        match self {
            Side::Shower => "shower",
            Side::Scanner => "scanner",
        }
    }
}

/// One message left at a meeting, as the relay passes it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Message {
    /// The scanner's one-time public key, on its hello alone (base64url).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hello: Option<String>,
    /// Who sent it: `shower` or `scanner`.
    pub from: String,
    /// What it says, sealed with the shared key (base64url).
    #[serde(rename = "box")]
    pub sealed: String,
}

/// What is said inside a message, sealed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "said", rename_all = "snake_case")]
pub enum Inner {
    /// The scanner: what it is.
    Hello { name: String, kind: ClientKind, device: String },
    /// The side that compared the check code: it matched, and he said yes.
    Yes,
    /// He said no, or it went wrong: nothing is paired.
    No { why: String },
    /// The inviter: each computer's pairing, sealed to the joiner's key, and the computers that did not make one.
    Pairings { pairings: Vec<Sealed>, missed: Vec<Missed> },
    /// The joiner: what it is now paired with.
    Paired { computers: Vec<String> },
}

/// One computer's pairing, sealed to the joiner's key (base64url of [`seal_to`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sealed {
    pub computer: String,
    pub sealed: String,
}

/// A computer that made no pairing, and why, in words.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Missed {
    pub computer: String,
    pub why: String,
}

/// What a meeting answers to a look: every message after the one asked from, oldest first, each as it was left.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Meeting {
    pub said: Vec<String>,
}

/// `GET` a meeting: the messages after this many.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MeetingQuery {
    #[serde(default)]
    pub after: u32,
}

impl Message {
    /// A message whose words are sealed, from one side.
    pub fn sealed(side: Side, shared: &Shared, said: &Inner) -> Message {
        Message { hello: None, from: side.word().into(), sealed: base64_url(&shared.seal(side, said)) }
    }
    /// The scanner's hello.
    pub fn hello(key: &[u8; 32], shared: &Shared, said: &Inner) -> Message {
        Message { hello: Some(base64_url(key)), ..Message::sealed(Side::Scanner, shared, said) }
    }
    /// Which side sent it, as it says.
    pub fn side(&self) -> Option<Side> {
        match self.from.as_str() {
            "shower" => Some(Side::Shower),
            "scanner" => Some(Side::Scanner),
            _ => None,
        }
    }
    /// The scanner's key, on a hello.
    pub fn hello_key(&self) -> Option<[u8; 32]> {
        self.hello.as_deref().and_then(unbase64_url).and_then(|k| k.try_into().ok())
    }
    /// What it says, opened.
    pub fn open(&self, shared: &Shared) -> Option<Inner> {
        shared.open(self.side()?, &unbase64_url(&self.sealed)?)
    }
}

// What a client asks of a computer: the radio routes `clients/…` (added within `airband.radio/9`).

/// `POST clients/add`: make a pairing for a new client, sealed to its key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AddClient {
    /// The joiner's one-time key (base64url).
    pub key: String,
    pub name: String,
    pub kind: ClientKind,
    /// The joiner's device id: one client's pairings on all his computers go by it.
    pub device: String,
    /// When the code it came from runs out, in seconds since 1970.
    pub until: u64,
}

/// `POST clients/add`'s answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClientAdded {
    /// What the computer calls the new pairing.
    pub name: String,
    /// What the computer is called (its station).
    pub computer: String,
    /// The pairing link, sealed to the joiner's key (base64url of [`seal_to`]).
    pub sealed: String,
}

/// `GET clients`: every client paired with this computer.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Clients {
    pub clients: Vec<Client>,
}

/// One pairing of a computer's, as a client sees it: never its secret or its channel.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Client {
    /// A short tag of the pairing, made from its channel.
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<ClientKind>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device: Option<String>,
    /// When it was added, in seconds since 1970, when it was added by a client.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub added: Option<u64>,
    /// The name of the client that added it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub added_by: Option<String>,
    /// When it was last heard from, in seconds since 1970.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seen: Option<u64>,
    /// It is the one asking.
    #[serde(default)]
    pub you: bool,
}

/// `POST clients/me`: which device the asking client is, so its pairings on all his computers are one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClientMe {
    pub device: String,
    pub kind: ClientKind,
    pub name: String,
}

/// `POST clients/remove`: unpair a client from this computer, by its id.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemoveClient {
    pub id: String,
}

/// The id a pairing is shown by, from its channel: 12 hex characters of a hash of it, so neither the channel nor
/// the secret is told.
pub fn client_id(channel: &str) -> String {
    let mut h = Sha256::new();
    h.update(b"airband client");
    h.update(channel.as_bytes());
    crate::encode::hex(&h.finalize()[..6])
}

/// A name for a new pairing, made unique among `taken`: "PC", then "PC 2". Letters, digits, spaces and `-'.`
/// only, 32 at most; nothing usable is "client".
pub fn pairing_name(asked: &str, taken: &[String]) -> String {
    let cleaned: String = asked.chars().filter(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '\'' | '.')).collect();
    let mut base: String = cleaned.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(32).collect();
    if base.is_empty() || base.starts_with('-') {
        base = "client".into();
    }
    let free = |n: &str| !taken.iter().any(|t| t.eq_ignore_ascii_case(n));
    if free(&base) {
        return base;
    }
    (2..).map(|n| format!("{base} {n}")).find(|n| free(n)).unwrap_or(base)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn code(role: Role, key: [u8; 32]) -> Code {
        Code { role, key, relay: "https://relay.example".into(), name: "Charles's PC".into(), kind: ClientKind::Pc, until: 1_000 + CODE_LIFE }
    }

    #[test]
    fn a_code_goes_and_comes_back_and_runs_out() {
        let key = OneTime::new().public();
        let c = code(Role::Joiner, key);
        let link = c.link();
        assert!(link.starts_with("airband://join?schema=airband.join%2F1&as=joiner&"), "{link}");
        assert_eq!(Code::parse(&link, 1_000), Ok(c.clone()));
        assert_eq!(Code::parse(&link, 1_000 + CODE_LIFE), Err(NotACode::Expired));
        assert_eq!(Code::parse(&link.replace("join%2F1", "join%2F2"), 1_000), Err(NotACode::Newer));
        assert_eq!(Code::parse(&link.replace("as=joiner", "as=boss"), 1_000), Err(NotACode::Broken));
        assert_eq!(Code::parse("airband://pair?secret=x", 1_000), Err(NotACode::NotOne));
        // one good for longer than any code is made for is not one we made
        assert_eq!(Code::parse(&Code { until: 1_000 + UNTIL_MOST + 1, ..c.clone() }.link(), 1_000), Err(NotACode::Broken));
        // the debug form says nothing of the key
        assert!(!format!("{c:?}").contains(&base64_url(&key)));
        assert!(is_code(&link) && !is_code("airband://pair?x"));
    }

    #[test]
    fn both_sides_make_one_key_and_one_check_code_and_a_key_put_in_between_does_not() {
        let shower = OneTime::new();
        let scanner = OneTime::new();
        let (s, c) = (shower.public(), scanner.public());
        let at_scanner = scanner.meet(&s, &s, &c).unwrap();
        let at_shower = shower.meet(&c, &s, &c).unwrap();
        assert_eq!(at_scanner.check_code(), at_shower.check_code());
        assert_eq!(at_scanner.check_code().len(), 7);
        // the relay puts its own key in place of the scanner's: the shower's code is another
        let relay = OneTime::new();
        let fooled = shower.meet(&relay.public(), &s, &relay.public()).unwrap();
        assert_ne!(fooled.check_code(), at_scanner.check_code());
        // what one side seals the other opens, and never as from itself
        let hello = Inner::Hello { name: "iPhone".into(), kind: ClientKind::Phone, device: "d1".into() };
        let m = Message::hello(&c, &at_scanner, &hello);
        assert_eq!(m.hello_key(), Some(c));
        assert_eq!(m.open(&at_shower), Some(hello));
        let reflected = Message { from: "shower".into(), ..m.clone() };
        assert_eq!(reflected.open(&at_shower), None);
        // each message under a nonce of its own: the same words twice are sealed differently
        assert_ne!(at_scanner.seal(Side::Scanner, &Inner::Yes), at_scanner.seal(Side::Scanner, &Inner::Yes));
        assert_eq!(m.open(&fooled), None);
        // a key of small order makes nothing
        assert!(shower.meet(&[0u8; 32], &s, &[0u8; 32]).is_none());
    }

    #[test]
    fn what_is_sealed_to_a_key_opens_with_that_key_alone() {
        let joiner = OneTime::new();
        let sealed = seal_to(&joiner.public(), "studio", b"airband://pair?secret").unwrap();
        assert_eq!(joiner.open("studio", &sealed).as_deref(), Some(&b"airband://pair?secret"[..]));
        assert_eq!(OneTime::new().open("studio", &sealed), None);
        // one computer's pairing is never taken for another's
        assert_eq!(joiner.open("linux", &sealed), None);
        let mut changed = sealed.clone();
        *changed.last_mut().unwrap() ^= 1;
        assert_eq!(joiner.open("studio", &changed), None);
        // the same thing sealed twice is two different things
        assert_ne!(seal_to(&joiner.public(), "studio", b"x"), seal_to(&joiner.public(), "studio", b"x"));
    }

    #[test]
    fn a_new_pairing_has_a_name_of_its_own() {
        let taken = vec!["phone".to_string(), "PC".to_string()];
        assert_eq!(pairing_name("PC", &taken), "PC 2");
        assert_eq!(pairing_name("Charles's iPhone", &taken), "Charles's iPhone");
        assert_eq!(pairing_name("--help", &taken), "client");
        assert_eq!(pairing_name("  <>  ", &taken), "client");
        assert_eq!(pairing_name("pc", &["PC".into(), "pc 2".into()]), "pc 3");
    }

    #[test]
    fn a_client_is_shown_by_a_tag_never_its_channel() {
        let id = client_id("abcdef0123456789abcdef0123456789");
        assert_eq!(id.len(), 12);
        assert!(!"abcdef0123456789abcdef0123456789".contains(&id));
    }
}
