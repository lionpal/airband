//! Moving a session from one of his computers to another: the conversation, and when he asks for it, the work in
//! its folder. The computer it goes to pulls it; the one it leaves only answers.
//!
//! The computer it goes to asks for it by name on the pair's channel ([`at`]): `POST /v1/peer/move` ([`Ask`]).
//! The computer it leaves answers only while he has let it give sessions away (`airband peers move on`, off on
//! every new install), and only for one of its agents that is between turns. It answers with an [`Offer`]: a
//! ticket, what the session is (its tool, its id, where it works, what it runs with) and the files that make it,
//! each with its size and digest, read whole as the offer is made, so what is pulled is what was offered. The
//! files are then pulled a part at a time (`POST /v1/peer/move/part`), each no more than [`PART_MOST`], as a
//! relay message holds no more than [`crate::relay::MAX_MESSAGE`]. Last, `POST /v1/peer/move/end` says whether
//! the session is carried on there: only then is it ended here, and only if it did nothing since the offer.
//! Until then nothing here has changed, so a move that fails at any step leaves it where it was.
//!
//! What a file is called is the computer it leaves's to say, and the receiving computer's to check
//! ([`name_fits`]): a name is a path below the place its tool keeps its sessions, and never leaves it. Where those
//! files go, and what in them names the folder the session worked in, is each tool's own (its adapter's).
use crate::routing::TeamKey;
use serde::{Deserialize, Serialize};

/// The most bytes of one file one part carries: with base64 and its sealing it stays inside a relay message.
pub const PART_MOST: usize = 128 * 1024;
/// The most bytes one move carries, every file together: a session's record and a bundle of its work.
pub const MOVE_MOST: u64 = 96 * 1024 * 1024;
/// The most files one move carries.
pub const FILES_MOST: usize = 4000;
/// The longest a file's name may be.
pub const NAME_LONGEST: usize = 400;
/// How long an offer stands: past this its ticket is let go, and the session stays.
pub const TICKET_FOR_MS: u64 = 15 * 60 * 1000;

/// The routes of a move, opened only by a peer key ([`super::at`]).
pub mod at {
    crate::wire::endpoints! {
        /// Offer one of this computer's agents to the one asking.
        Move: Post "/v1/peer/move", Nothing, super::Ask => super::Offer;
        /// One part of one file of an offer.
        Part: Post "/v1/peer/move/part", Nothing, super::PartAsk => super::PartAnswer;
        /// The session is carried on there, or the offer let go.
        End: Post "/v1/peer/move/end", Nothing, super::EndAsk => super::Ended;
        /// An agent's work handed off from the computer calling: carried on here in a new session.
        Handoff: Post "/v1/peer/handoff", Nothing, super::Arriving => super::Arrived;
    }
    use crate::wire::Nothing;
}

/// The most of a conversation's text that goes with a handoff to another computer: its newest turns. One call
/// carries it, and a call fits in a relay message.
pub const CONVERSATION_MOST: usize = 64 * 1024;

/// `POST /v1/peer/handoff`: an agent of the calling computer is handed off to a new session here, of the tool,
/// account and settings he chose. Unlike a move, the session itself does not come: the new one is any tool's,
/// and starts from the old one's note (or, when it could write none, the conversation as the tower recorded
/// it). Added after `move`: a computer whose airband is older has no such route and refuses it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Arriving {
    /// Where it worked and which project that is, as an offer of a move says it, with its work when that
    /// comes: `files` is empty and `session` names nothing here. The work's bundle is pulled by `ticket`.
    pub offered: Offered,
    /// The coding tool to start; none, his usual one here.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool: Option<String>,
    /// The account of that tool to start it as; none, the one in use.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account: Option<String>,
    /// What he chose for it in place of his defaults here, by each setting's id.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub settings: std::collections::BTreeMap<String, Option<String>>,
    /// What he said to the old session, each message exactly as he wrote it, oldest first: given to the new one
    /// beside the note.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub said: Vec<String>,
    /// What the old session wrote for the one that takes over.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// The conversation so far, as the calling tower recorded it, when there is no note: opaque to the wire.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conversation: Option<serde_json::Value>,
    /// The agent in memory it is, by name, when it is one: it runs in the new session from now on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub defined: Option<String>,
}

/// What came of a handoff to this computer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum Arrived {
    /// It carries on here: the new session's id, what it is called, and the folder it works in.
    Here { agent: String, callsign: String, folder: String },
    /// It did not: why, in words for him. The old session is as it was.
    NotHere { why: String },
}

/// `POST /v1/peer/move`: which agent, and whether the work in its folder goes too.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ask {
    /// The agent, as the asking computer named it: its callsign, or its id.
    pub agent: String,
    /// The work in its folder goes too: its branch and what is not yet committed ([`Workspace`]).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub workspace: bool,
}

/// The answer to an [`Ask`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "offer", rename_all = "snake_case")]
pub enum Offer {
    Offered(Box<Offered>),
    Refused { why: Refused },
}

/// A session offered: what it is, and the files that make it.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Offered {
    /// What the pulls and the end name.
    pub ticket: String,
    /// The agent's id on the radio.
    pub agent: String,
    /// What its tool calls its session: what carries it on.
    pub session: String,
    /// Its tool, by its row's id in the catalogue.
    pub harness: String,
    pub callsign: String,
    /// The folder it works in, as the computer it leaves writes it.
    pub cwd: String,
    /// Which project that folder is, the same on every computer of his ([`TeamKey`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<TeamKey>,
    /// Where in its git project the folder is: its path below the project's top folder, `/` between names, and
    /// empty at the top. Nothing for a folder in no git project.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub within: Option<String>,
    /// What it runs with, as its tool's records say: what it is carried on with there.
    pub ran: Ran,
    /// The files of its session, by its tool's own names for them.
    pub files: Vec<Packed>,
    /// The work in its folder, when it was asked for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workspace: Option<Workspace>,
}

impl std::fmt::Debug for Offered {
    // its folder and project name his work: only how much is said
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Offered").field("harness", &self.harness).field("files", &self.files.len()).field("bytes", &self.bytes()).field("workspace", &self.workspace.is_some()).finish_non_exhaustive()
    }
}

impl Offered {
    /// How many bytes it carries, every file together.
    pub fn bytes(&self) -> u64 {
        self.files.iter().chain(self.workspace.as_ref().and_then(|w| w.bundle.as_ref())).map(|p| p.size).fold(0, u64::saturating_add)
    }
    /// Whether what it says can be taken as it is: every name fits and is said once, every digest is one, and
    /// it is no larger than a move may be. A receiving computer reads nothing of an offer that does not fit.
    pub fn fits(&self) -> Result<(), Unfit> {
        if self.files.is_empty() {
            return Err(Unfit::NoFiles);
        }
        if self.files.len() > FILES_MOST {
            return Err(Unfit::TooMany);
        }
        if self.bytes() > MOVE_MOST {
            return Err(Unfit::TooLarge);
        }
        let mut seen = std::collections::HashSet::new();
        for p in self.files.iter().chain(self.workspace.as_ref().and_then(|w| w.bundle.as_ref())) {
            if !name_fits(&p.name) || !seen.insert(p.name.to_lowercase()) {
                return Err(Unfit::Name);
            }
            if !digest_fits(&p.sha256) {
                return Err(Unfit::Digest);
            }
        }
        if self.within.as_deref().is_some_and(|w| !w.is_empty() && !name_fits(w)) {
            return Err(Unfit::Name);
        }
        if let Some(w) = &self.workspace
            && (!commit_fits(&w.head) || !commit_fits(&w.worked) || w.branch.as_deref().is_some_and(|b| !branch_fits(b)))
        {
            return Err(Unfit::Workspace);
        }
        if [&self.ticket, &self.agent, &self.session, &self.harness].iter().any(|s| s.is_empty() || s.len() > NAME_LONGEST) {
            return Err(Unfit::Name);
        }
        Ok(())
    }
}

/// Why an offer cannot be taken as it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unfit {
    NoFiles,
    TooMany,
    TooLarge,
    Name,
    Digest,
    Workspace,
}

/// One file of a move: its name, its size and its SHA-256, as hex.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Packed {
    pub name: String,
    pub size: u64,
    pub sha256: String,
}

impl Packed {
    /// A file of these bytes under this name.
    pub fn of(name: &str, bytes: &[u8]) -> Packed {
        Packed { name: name.into(), size: bytes.len() as u64, sha256: sha256(bytes) }
    }
    /// Whether these bytes are this file's.
    pub fn is(&self, bytes: &[u8]) -> bool {
        bytes.len() as u64 == self.size && sha256(bytes) == self.sha256
    }
    /// How many parts it is pulled in: one at least, so an empty file is asked for too.
    pub fn parts(&self) -> u64 {
        self.size.div_ceil(PART_MOST as u64).max(1)
    }
}

/// The work in a session's folder, as git has it: the branch, its commit, and a commit of the folder as it is
/// now (what is not yet committed, new files among it, none git ignores), made without touching his own branch,
/// index or files. It comes as a git bundle of those commits that leaves out what his remotes have already.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Workspace {
    /// The address the project's `origin` has, when it has one: where the rest of it can be fetched from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote: Option<String>,
    /// The branch it was on; nothing when it was on none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    /// The commit it was on.
    pub head: String,
    /// The commit of the folder as it was: `head` with what was not yet committed on top. `head` itself when
    /// nothing was.
    pub worked: String,
    /// The bundle: a file of the move. Nothing when his remotes have every commit of it already: they are
    /// fetched from there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bundle: Option<Packed>,
}

/// What a session runs with, as its tool's records say on the computer it leaves.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ran {
    pub model: Setting,
    pub effort: Setting,
    pub mode: Setting,
}

/// One setting a session runs with, as its tool's records say.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "said", content = "value", rename_all = "snake_case")]
pub enum Setting {
    /// This one, by its tool's own id for it.
    Is(String),
    /// None is set.
    Unset,
    /// Its records do not say.
    #[default]
    Unsaid,
    /// They say, and it is none its tool's held launcher has.
    Unlisted,
}

/// Why a session is not offered, or a part not given, or a move not ended. Each is told him in his words
/// ([`Refused::said`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "refused", rename_all = "snake_case")]
pub enum Refused {
    /// He has not let this computer give sessions away (`airband peers move on`), or messages between his
    /// computers are off here.
    Off,
    /// No agent here answers to that name.
    NoSuchAgent { names: Vec<String> },
    /// Several agents here answer to that name.
    Several { names: Vec<String> },
    /// It is in the middle of a turn: it moves once it is between turns.
    Busy,
    /// Its tool has no way to move a session.
    CannotMove { harness: String },
    /// This computer could not end it: it runs nowhere the tower can end.
    CannotEnd,
    /// Its files could not be read.
    Unreadable,
    /// More than a move carries ([`MOVE_MOST`], [`FILES_MOST`]).
    TooLarge { bytes: u64 },
    /// Its work could not go with it.
    NoWorkspace { why: NoWorkspace },
    /// No offer stands under that ticket: it was ended, let go, or is past [`TICKET_FOR_MS`].
    NoTicket,
    /// It took another turn, or changed otherwise, since it was offered: offered again, it moves as it is now.
    Changed,
    /// It is being moved already.
    Moving,
}

/// Why the work in a session's folder could not go with it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NoWorkspace {
    /// Its folder is in no git project.
    NotGit,
    /// Git is not on this computer.
    NoGit,
    /// Git could not make the bundle.
    Failed,
}

impl Refused {
    /// What he is told, about the computer the session is on.
    pub fn said(&self, computer: &str) -> String {
        match self {
            Refused::Off => format!("{computer} doesn't give sessions away. Turn on \"Computers can take sessions from each other\" in airband's Settings on your phone, under Experimental (or run airband peers move on there)."),
            Refused::NoSuchAgent { names } if names.is_empty() => format!("{computer} has no agents."),
            Refused::NoSuchAgent { names } => format!("{computer} has no agent by that name. It has: {}.", names.join(", ")),
            Refused::Several { names } => format!("Several agents on {computer} answer to that: {}.", names.join(", ")),
            Refused::Busy => format!("It's in the middle of a turn on {computer}. Ask again once it's done."),
            Refused::CannotMove { harness } => format!("airband can't move a {harness} session yet."),
            Refused::CannotEnd => format!("airband on {computer} has no way to end it there, so it can't move it. Take it over on airband first."),
            Refused::Unreadable => format!("airband on {computer} couldn't read its session."),
            Refused::TooLarge { bytes } => format!("It's {} MB, more than a move carries ({} MB).", bytes / (1024 * 1024), MOVE_MOST / (1024 * 1024)),
            Refused::NoWorkspace { why: NoWorkspace::NotGit } => format!("Its folder on {computer} isn't in a git project, so only the conversation can move."),
            Refused::NoWorkspace { why: NoWorkspace::NoGit } => format!("Git isn't installed on {computer}, so only the conversation can move."),
            Refused::NoWorkspace { why: NoWorkspace::Failed } => format!("Git on {computer} couldn't pack up its work, so only the conversation can move."),
            Refused::NoTicket => "The offer ran out. Ask again.".into(),
            Refused::Changed => format!("It took another turn on {computer} while it moved, so it stayed there. Ask again."),
            Refused::Moving => format!("It's already moving from {computer}."),
        }
    }
}

/// `POST /v1/peer/move/part`: `at` is where in the file the part starts, and so a multiple of [`PART_MOST`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PartAsk {
    pub ticket: String,
    pub file: String,
    pub at: u64,
}

/// One part of a file, as base64, or why not.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "part", rename_all = "snake_case")]
pub enum PartAnswer {
    Bytes { data: String },
    Refused { why: Refused },
}

impl std::fmt::Debug for PartAnswer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PartAnswer::Bytes { data } => write!(f, "Bytes({} characters)", data.len()),
            PartAnswer::Refused { why } => write!(f, "Refused({why:?})"),
        }
    }
}

/// The part of `bytes` that starts at `at`: none past its end, and none that starts other than on a part's edge.
pub fn part_of(bytes: &[u8], at: u64) -> Option<&[u8]> {
    let at = usize::try_from(at).ok().filter(|a| a % PART_MOST == 0)?;
    (at < bytes.len() || (at == 0 && bytes.is_empty())).then(|| &bytes[at..bytes.len().min(at + PART_MOST)])
}

/// `POST /v1/peer/move/end`: `done` when the session is carried on there and is to end here; otherwise the
/// offer is let go and the session stays.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EndAsk {
    pub ticket: String,
    pub done: bool,
    /// Why it did not move, in a sentence for him, when the other computer let the offer go: said in the
    /// agent's own chat here, since he may have asked for the move from his phone and heard nothing else.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
}

/// What came of an [`EndAsk`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "ended", rename_all = "snake_case")]
pub enum Ended {
    /// Ended here: it is the other computer's now.
    Ended,
    /// Let go: it stays here.
    LetGo,
    /// Not ended, and why: it stays here.
    Refused { why: Refused },
}

/// Whether a file's name in a move is one: a relative path, its names split by `/` alone, none empty, `.` or
/// `..`, none with a character that means something else to a system (`\`, `:`, a control character). A name
/// that fits can only ever be below the folder it is put in, on every system.
pub fn name_fits(name: &str) -> bool {
    !name.is_empty() && name.len() <= NAME_LONGEST && name.split('/').all(|part| !part.is_empty() && part != "." && part != ".." && !part.ends_with(['.', ' ']) && !part.chars().any(|c| c.is_control() || "\\:*?\"<>|".contains(c)))
}

/// SHA-256 of these bytes, as hex.
pub fn sha256(bytes: &[u8]) -> String {
    use sha2::Digest;
    crate::encode::hex(&sha2::Sha256::digest(bytes))
}

fn digest_fits(hex: &str) -> bool {
    hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}

/// Whether this is a commit's whole id as git writes it: 40 or 64 hex characters, lower case.
pub fn commit_fits(id: &str) -> bool {
    matches!(id.len(), 40 | 64) && id.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}

/// Whether a branch's name is one git takes and no command line could read as an option: names of letters,
/// digits and `-_./`, none starting with `-` or `.`, no `..`, no `.lock` at an end, not ending in `/`.
pub fn branch_fits(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 200
        && !name.starts_with(['-', '/'])
        && !name.ends_with(['/', '.'])
        && !name.contains("..")
        && !name.contains("//")
        && name.chars().all(|c| c.is_ascii_alphanumeric() || "-_./".contains(c))
        && name.split('/').all(|p| !p.starts_with('.') && !p.ends_with(".lock"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn offered() -> Offered {
        Offered {
            ticket: "t1".into(),
            agent: "a1".into(),
            session: "s1".into(),
            harness: "claude-code".into(),
            callsign: "shop".into(),
            cwd: "/x/shop".into(),
            project: Some(TeamKey::Remote("github.com/him/shop".into())),
            within: Some(String::new()),
            ran: Ran::default(),
            files: vec![Packed::of("s1.jsonl", b"{}\n"), Packed::of("s1/subagents/agent-1.jsonl", b"{}\n")],
            workspace: None,
        }
    }

    #[test]
    fn a_name_is_only_ever_a_path_below_where_it_is_put() {
        for fits in ["s1.jsonl", "s1/subagents/agent-1.jsonl", "2026/12/05/rollout-x.jsonl", "a b/c"] {
            assert!(name_fits(fits), "{fits}");
        }
        for not in ["", "/etc/passwd", "../x", "a/../../x", "a/./b", "a//b", "a/", "C:/x", "c:x", "a\\b", "..", ".", "a\u{0}b", "a\nb", "con.", "x ", &"a".repeat(NAME_LONGEST + 1)] {
            assert!(!name_fits(not), "{not:?}");
        }
    }

    #[test]
    fn an_offer_with_a_name_said_twice_a_bad_digest_or_too_much_is_not_taken() {
        assert_eq!(offered().fits(), Ok(()));
        let mut o = offered();
        o.files.push(Packed::of("S1.jsonl", b""));
        assert_eq!(o.fits(), Err(Unfit::Name));
        let mut o = offered();
        o.files[0].sha256 = "AB".repeat(32);
        assert_eq!(o.fits(), Err(Unfit::Digest));
        let mut o = offered();
        o.files[0].size = MOVE_MOST;
        assert_eq!(o.fits(), Err(Unfit::TooLarge));
        let mut o = offered();
        o.files[1].name = "../../.bashrc".into();
        assert_eq!(o.fits(), Err(Unfit::Name));
        let mut o = offered();
        o.within = Some("../up".into());
        assert_eq!(o.fits(), Err(Unfit::Name));
        let mut o = offered();
        o.files.clear();
        assert_eq!(o.fits(), Err(Unfit::NoFiles));
        let mut o = offered();
        o.workspace = Some(Workspace { remote: None, branch: Some("--upload-pack=x".into()), head: "a".repeat(40), worked: "b".repeat(40), bundle: Some(Packed::of("work.bundle", b"x")) });
        assert_eq!(o.fits(), Err(Unfit::Workspace));
        o.workspace.as_mut().unwrap().branch = Some("feat/move".into());
        assert_eq!(o.fits(), Ok(()));
        o.workspace.as_mut().unwrap().bundle.as_mut().unwrap().name = "s1.jsonl".into();
        assert_eq!(o.fits(), Err(Unfit::Name));
    }

    #[test]
    fn a_file_is_pulled_in_parts_on_their_edges_and_an_empty_one_in_one() {
        let bytes = vec![7u8; PART_MOST * 2 + 5];
        let p = Packed::of("f", &bytes);
        assert_eq!(p.parts(), 3);
        assert_eq!(part_of(&bytes, 0).map(<[u8]>::len), Some(PART_MOST));
        assert_eq!(part_of(&bytes, (PART_MOST * 2) as u64).map(<[u8]>::len), Some(5));
        assert_eq!(part_of(&bytes, (PART_MOST * 3) as u64), None);
        assert_eq!(part_of(&bytes, 1), None);
        assert_eq!(Packed::of("e", b"").parts(), 1);
        assert_eq!(part_of(b"", 0), Some(&b""[..]));
        assert!(p.is(&bytes) && !p.is(&bytes[1..]));
    }

    #[test]
    fn a_branch_or_commit_that_a_command_line_could_misread_is_not_one() {
        assert!(branch_fits("main") && branch_fits("feat/move-sessions") && branch_fits("v1.2"));
        for not in ["-x", "--upload-pack=sh", "a..b", "a/", "/a", "a.lock", "a/.b", "a b", "a;b", "a~1", ""] {
            assert!(!branch_fits(not), "{not}");
        }
        assert!(commit_fits(&"a1".repeat(20)) && commit_fits(&"0".repeat(64)));
        assert!(!commit_fits("HEAD") && !commit_fits(&"A".repeat(40)) && !commit_fits(&"a".repeat(39)));
    }

    #[test]
    fn a_part_with_base64_and_sealing_fits_in_a_relay_message() {
        // base64 is four characters for three bytes; the rest of the call and its sealing are far under the slack
        assert!(PART_MOST.div_ceil(3) * 4 + 16 * 1024 < crate::relay::MAX_MESSAGE);
    }

    #[test]
    fn each_refusal_is_said_and_names_the_computer_where_it_helps() {
        assert!(Refused::Off.said("mac").contains("airband peers move on"));
        assert!(Refused::Busy.said("mac").contains("mac"));
        assert!(Refused::NoSuchAgent { names: vec!["shop".into()] }.said("mac").contains("shop"));
        let o = Offer::Refused { why: Refused::NoWorkspace { why: NoWorkspace::NotGit } };
        assert_eq!(serde_json::from_value::<Offer>(serde_json::to_value(&o).unwrap()).unwrap(), o);
    }
}
