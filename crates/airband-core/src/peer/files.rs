//! Files that go with a message between his agents, and with its answer: the same files he and an agent send each
//! other, by the same rules, carried the same way.
//!
//! The sending tower keeps a copy of each file it offers, under an id of its own, and names it on the message
//! ([`FILES`], [`Attached`]). The receiving tower asks for it in parts on the pair's sealed channel
//! (`POST /v1/peer/file`, [`FilePartAsk`]), a part at a time as his phone fetches a file an agent sent him, and
//! keeps it in a folder of that task's own, where the agent it is for opens it by its path. The relay sees sealed
//! calls and nothing else. A tower gives a file only to the pair it offered it to.
//!
//! What may go is the rule for what an agent may send him: a file in its folder, or named whole, that is not where
//! his keys and secrets live. One that is ([`PeerFile::secret`]) goes only when he allows that one transfer on his
//! phone ([`SecretSend`], the card, and [`Grants`], the approval it gives). Nothing an agent says or sends, and
//! nothing another computer says, is that approval: only his answer to the card on his radio, which is tied to the
//! file's bytes and where it goes, used once, and over after [`APPROVAL_FOR_SECS`].
use super::Address;
use crate::radio::PeerParty;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// The A2A extension a message's files are named under, on its metadata: [`Attached`].
pub const FILES: &str = "https://airband.dev/a2a/ext/files/v1";
/// How long his approval to send one secret file stands, from when the card was put to him: past this the card is
/// over and nothing is sent.
pub const APPROVAL_FOR_SECS: u64 = 10 * 60;

/// What a file is, by what its own first bytes say: a picture is shown as one, a video by its first frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Enum))]
#[serde(rename_all = "snake_case")]
pub enum FileKind {
    Picture,
    Video,
    File,
}

/// One file on a message between agents, or on its answer: the attachment, as both towers read it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PeerFile {
    /// The sending tower's id for its copy: what `/v1/peer/file` is asked for, by this pair alone.
    pub id: String,
    /// Its name, made safe: letters, digits, dot, dash and underscore.
    pub name: String,
    pub bytes: u64,
    /// The SHA-256 of its bytes, in hex: the receiving tower keeps it only when what came is this.
    pub sha256: String,
    pub kind: FileKind,
    /// It is from where his keys and secrets live, and he allowed this one transfer on his phone. Kept where only
    /// its owner can read it, and never put into what an agent is told or what his chat shows.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub secret: bool,
    /// For a secret one: the approval it went under ([`SecretSend::approval`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub approval: Option<String>,
}

/// What the [`FILES`] extension says on a message: its files, in the order the agent named them.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Attached {
    pub files: Vec<PeerFile>,
}

/// `POST /v1/peer/file`: one part of a file this computer offered the one asking, from byte `from`. Answered with a
/// [`crate::radio::PicturePart`], as his phone is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FilePartAsk {
    pub id: String,
    #[serde(default)]
    pub from: u64,
}

/// The line in his chat for a message between agents that carried files (`Message::transfer`): who sent what to
/// whom. A secret one is marked; its name and size are all that is said of it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct PeerTransfer {
    pub from: PeerParty,
    pub to: PeerParty,
    pub files: Vec<TransferFile>,
    /// It is the answer to a task, carried back to the agent that asked.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub answer: bool,
}

/// One file of a [`PeerTransfer`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct TransferFile {
    pub name: String,
    pub bytes: u64,
    pub kind: FileKind,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub secret: bool,
}

impl TransferFile {
    pub fn of(file: &PeerFile) -> TransferFile {
        TransferFile { name: file.name.clone(), bytes: file.bytes, kind: file.kind, secret: file.secret }
    }
}

/// The card that asks him to allow one secret file to go (`Message::secret_send`): the file, who sends it, the
/// computer and agent it goes to, and the agent's reason. The line's `permission` and its Allow and Deny are those
/// of every request for leave; this says what this one is, typed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct SecretSend {
    /// The approval his answer gives or refuses: one transfer, of these bytes, to this agent.
    pub approval: String,
    /// The file's name, made safe, and its size.
    pub file: String,
    pub bytes: u64,
    /// The SHA-256 of the bytes that go, in hex.
    pub sha256: String,
    pub from: PeerParty,
    pub to: PeerParty,
    /// Why the agent says it must go, in its own words.
    pub reason: String,
    /// When the card is over and nothing is sent, in milliseconds since 1970.
    pub expires: u64,
}

/// Where a secret file is allowed to go: the pair it goes over (`here` for an agent on the same computer) and the
/// agent there, as the tower found it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Destination {
    pub pair: String,
    pub to: Address,
}

/// Why an approval does not let a file go.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NotGranted {
    /// No card of this id was put to him.
    Unknown,
    /// He has not allowed it, or he refused it.
    NotAllowed,
    /// It let a file go already.
    Used,
    /// Its time is over.
    Expired,
    /// The bytes are not the ones the card named.
    OtherFile,
    /// It goes somewhere the card did not name.
    OtherDestination,
}

/// One card's approval, as the tower keeps it while the card stands.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Grant {
    sha256: String,
    to: Destination,
    expires: u64,
    allowed: bool,
    used: bool,
}

/// The approvals the cards he was shown give: each for one transfer, of the bytes it names, to the destination it
/// names, until it expires. Only [`Grants::allow`] makes one usable, and the tower calls that only with his answer
/// to the card on his radio.
#[derive(Debug, Default)]
pub struct Grants {
    all: HashMap<String, Grant>,
}

impl Grants {
    /// A card is put to him for `approval`: nothing it names may go yet.
    pub fn asked(&mut self, approval: &str, sha256: &str, to: Destination, now_ms: u64) -> u64 {
        let expires = now_ms + APPROVAL_FOR_SECS * 1000;
        self.all.insert(approval.into(), Grant { sha256: sha256.into(), to, expires, allowed: false, used: false });
        expires
    }
    /// He allowed it, on his radio.
    pub fn allow(&mut self, approval: &str) {
        if let Some(g) = self.all.get_mut(approval) {
            g.allowed = true;
        }
    }
    /// Let one file go under `approval`, when it is these bytes, to this destination, in time, allowed, and not yet
    /// used: and from now it is used, whatever comes of the sending.
    pub fn take(&mut self, approval: &str, sha256: &str, to: &Destination, now_ms: u64) -> Result<(), NotGranted> {
        let g = self.all.get_mut(approval).ok_or(NotGranted::Unknown)?;
        if g.used {
            return Err(NotGranted::Used);
        }
        if now_ms >= g.expires {
            return Err(NotGranted::Expired);
        }
        if !g.allowed {
            return Err(NotGranted::NotAllowed);
        }
        if g.sha256 != sha256 {
            return Err(NotGranted::OtherFile);
        }
        if &g.to != to {
            return Err(NotGranted::OtherDestination);
        }
        g.used = true;
        Ok(())
    }
    /// Cards over long ago are forgotten.
    pub fn prune(&mut self, now_ms: u64) {
        self.all.retain(|_, g| now_ms < g.expires + APPROVAL_FOR_SECS * 1000);
    }
}

/// `POST /v1/agent/answer-files`: files to go back with the answer an agent here is writing to another agent's
/// task (the turn that task started).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AnswerFiles {
    pub from: super::local::Sender,
    pub files: Vec<String>,
}

/// What came of [`AnswerFiles`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "said", rename_all = "snake_case")]
pub enum AnswerTaken {
    /// What became of each file: they go with the answer this turn ends with.
    Taken { files: Vec<crate::agent::ShareOutcome> },
    /// The agent is not answering another agent's task now.
    NoTask,
    /// The tower knows no agent by what the asker gave.
    UnknownSender,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn to(agent: &str) -> Destination {
        Destination { pair: "p1".into(), to: Address { computer: "pc".into(), agent: agent.into() } }
    }

    #[test]
    fn an_approval_lets_one_file_go_once_to_where_it_named_and_only_once_he_allowed_it() {
        let mut g = Grants::default();
        let expires = g.asked("a1", "hash", to("web one"), 1_000);
        assert_eq!(expires, 1_000 + APPROVAL_FOR_SECS * 1000);
        // asked is not allowed: nothing goes before his answer
        assert_eq!(g.take("a1", "hash", &to("web one"), 2_000), Err(NotGranted::NotAllowed));
        g.allow("a1");
        // never other bytes, nor somewhere else
        assert_eq!(g.take("a1", "other", &to("web one"), 2_000), Err(NotGranted::OtherFile));
        assert_eq!(g.take("a1", "hash", &to("shop one"), 2_000), Err(NotGranted::OtherDestination));
        assert_eq!(g.take("a1", "hash", &Destination { pair: "p2".into(), ..to("web one") }, 2_000), Err(NotGranted::OtherDestination));
        // a file refused for being the wrong one does not use it up
        assert_eq!(g.take("a1", "hash", &to("web one"), 2_000), Ok(()));
        // once
        assert_eq!(g.take("a1", "hash", &to("web one"), 2_001), Err(NotGranted::Used));
        assert_eq!(g.take("nobody", "hash", &to("web one"), 2_000), Err(NotGranted::Unknown));
    }

    #[test]
    fn an_approval_is_over_when_its_time_is() {
        let mut g = Grants::default();
        let expires = g.asked("a1", "hash", to("web one"), 0);
        g.allow("a1");
        assert_eq!(g.take("a1", "hash", &to("web one"), expires), Err(NotGranted::Expired));
        g.prune(expires + APPROVAL_FOR_SECS * 1000);
        assert_eq!(g.take("a1", "hash", &to("web one"), 0), Err(NotGranted::Unknown));
    }

    #[test]
    fn the_records_read_as_written() {
        let file = PeerFile { id: "ab12".into(), name: "build.log".into(), bytes: 12, sha256: "00".into(), kind: FileKind::File, secret: false, approval: None };
        let json = serde_json::to_value(Attached { files: vec![file.clone()] }).unwrap();
        assert_eq!(json, serde_json::json!({ "files": [{ "id": "ab12", "name": "build.log", "bytes": 12, "sha256": "00", "kind": "file" }] }));
        let secret = PeerFile { secret: true, approval: Some("ap1".into()), kind: FileKind::File, ..file };
        assert_eq!(serde_json::to_value(&secret).unwrap()["secret"], true);
        assert_eq!(TransferFile::of(&secret), TransferFile { name: "build.log".into(), bytes: 12, kind: FileKind::File, secret: true });
    }
}
