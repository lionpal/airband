//! A Claude Code session's inbox: the socket each running session takes messages on (`messagingSocketPath` in
//! its record), the lines written to it, and what the session says back of each message on a socket the
//! sender names (`peer_message_status`). On Windows its socket is a named pipe, and a session there says what
//! came of a message only to a pipe of the sender's whose name has the shape it expects and that a key file in
//! its folder of session records vouches for (`<process>.<sha256 of the pipe's name>.key`, holding the token the
//! session shows first and when the process that listens started). The tower writes one for each pipe of its
//! own and takes it away when it stops; ones left by a tower that did not stop cleanly are taken away when the
//! next starts.
use super::*;
use crate::adapters::socket::{News, NotNews, SocketWay};
use airband_core::agent::{Came, TurnedAway};
use serde::Serialize;

/// The lines a session's inbox takes, one JSON object to a line. Its debug form shows neither the token nor his
/// words, only how long they are.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub(super) enum Line {
    /// Shown first, when the socket asks for a token.
    Auth { token: String },
    /// His words, as a turn; `uuid` is the id the session writes on its record of it, which marks it read.
    /// `back`, when the session can say what came of it, is where to and under which id.
    User {
        uuid: String,
        message: Turn,
        #[serde(flatten, default, skip_serializing_if = "Option::is_none")]
        back: Option<Back>,
    },
}

impl std::fmt::Debug for Line {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Line::Auth { token } => f.debug_struct("Auth").field("token", &airband_core::redact::Shown(token)).finish(),
            Line::User { uuid, message, back } => f.debug_struct("User").field("uuid", uuid).field("role", &message.role).field("characters", &message.content.chars().count()).field("back", back).finish(),
        }
    }
}

/// Where a session that took a message says what came of it ([`Said`]), and the id it says it under. Nothing
/// here says what the sender may do in the session: no permission is claimed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Back {
    /// The sender's own socket, as an address ([`address`]).
    pub(super) from: String,
    /// The message's id, which every word about it comes back under.
    pub(super) msg_id: String,
    /// The version of these fields.
    #[serde(rename = "msgV")]
    pub(super) msg_v: u32,
}

/// The version of [`Back`] this build writes.
const BACK_VERSION: u32 = 1;

/// A turn on a [`Line::User`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Turn {
    pub(super) role: Role,
    pub(super) content: String,
}

/// Who a [`Turn`] is from: always him.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Role {
    User,
}

/// The lines to write for `words`, under the id `uuid`, with the token first when there is one. With
/// `answer_to` (a socket of the sender's own), the session is asked to say there what came of them, under the
/// same id.
fn lines(token: Option<&str>, uuid: &str, words: &str, answer_to: Option<&str>) -> Vec<u8> {
    let auth = token.map(|t| Line::Auth { token: t.to_string() });
    let back = answer_to.map(|path| Back { from: address(path), msg_id: uuid.to_string(), msg_v: BACK_VERSION });
    let user = Line::User { uuid: uuid.to_string(), message: Turn { role: Role::User, content: words.to_string() }, back };
    auth.into_iter().chain([user]).map(|l| serde_json::to_string(&l).unwrap_or_default() + "\n").collect::<String>().into_bytes()
}

/// The address a socket at `path` goes by, on what is sent and said back: its row's scheme and the path.
fn address(path: &str) -> String {
    format!("{}{path}", crate::adapters::row_says(HARNESS, crate::adapters::tools::claude_code::Row::InboxScheme))
}

/// Whether `line` shows `token`, as the first line on a pipe of the tower's own must.
fn shows(line: &[u8], token: &str) -> bool {
    matches!(serde_json::from_slice::<Line>(line), Ok(Line::Auth { token: t }) if t == token)
}

/// What a session sends back to the socket a message named ([`Back`]), one JSON object to a line. A line of
/// another kind is refused, never skipped.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub(super) enum Said {
    Control(Control),
}

/// A [`Said::Control`], by what it does.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub(super) enum Control {
    /// What came of messages sent to it.
    PeerMessageStatus(MessageStatus),
}

/// What came of one message (`orig_msg_id`), or of several the session's inbox dropped at once
/// (`dropped_msg_ids`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct MessageStatus {
    pub(super) status: Status,
    /// Said with `status` [`Status::Expired`] when the session in fact refused the message.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) status_detail: Option<StatusDetail>,
    /// The address of the session that says it ([`address`]).
    pub(super) from: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) orig_msg_id: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(super) dropped_msg_ids: Vec<String>,
}

/// Where a message stands with the session it was sent to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Status {
    /// Held at his computer until he lets it in there.
    Held,
    /// He said no to it at his computer.
    Denied,
    /// Nobody let it in in time.
    Expired,
    /// It was held, and has been let in.
    Delivered,
    /// The session takes no messages from outside.
    Refused,
    /// The session's inbox dropped it.
    Dropped,
}

/// More about a [`Status`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum StatusDetail {
    Refused,
}

impl MessageStatus {
    /// What it means.
    fn came(&self) -> Came {
        match (self.status, self.status_detail) {
            (Status::Held, _) => Came::Held,
            (Status::Delivered, _) => Came::Delivered,
            (Status::Denied, _) => Came::TurnedAway(TurnedAway::Denied),
            (Status::Expired, Some(StatusDetail::Refused)) | (Status::Refused, _) => Came::TurnedAway(TurnedAway::Refused),
            (Status::Expired, None) => Came::TurnedAway(TurnedAway::Expired),
            (Status::Dropped, _) => Came::TurnedAway(TurnedAway::Dropped),
        }
    }
    /// The ids of the messages it is about, each once.
    fn ids(&self) -> Vec<String> {
        let mut ids: Vec<String> = self.orig_msg_id.iter().cloned().collect();
        for id in &self.dropped_msg_ids {
            if !ids.contains(id) {
                ids.push(id.clone());
            }
        }
        ids
    }
}

/// One line a session said on a socket of the tower's own, read.
fn news(line: &[u8]) -> Result<News, NotNews> {
    match serde_json::from_slice::<Said>(line).map_err(|e| e.classify())? {
        Said::Control(Control::PeerMessageStatus(status)) => Ok(News { came: status.came(), ids: status.ids(), from: status.from }),
    }
}

/// How the tower writes to a session's inbox and hears back from it.
pub(super) static WAY: SocketWay = SocketWay {
    lines,
    address,
    news,
    shows,
    #[cfg(windows)]
    pipe: &PIPE,
};

/// How a session's socket is written to. Claude Code says what came of a message from outside (held at his
/// computer for him to let in, which it does when the sender names no permission mode and the session bypasses
/// permission prompts; let in; turned away) only to a socket in the same folder as the session's own, named on
/// the message. On Windows its socket is a named pipe, and it says it to a pipe of the sender's that a key file
/// in its folder of session records (under `claude`, the session's own Claude Code folder) vouches for.
pub(super) fn inbox(path: String, token: Option<String>, claude: &std::path::Path) -> Deliver {
    #[cfg(unix)]
    let replies = {
        let _ = claude;
        std::path::Path::new(&path).parent().map(|f| f.display().to_string())
    };
    #[cfg(windows)]
    let replies = Some(claude.join(crate::adapters::row_says(HARNESS, crate::adapters::tools::claude_code::Row::Sessions)).display().to_string());
    Deliver::Socket { path, token, replies }
}

// ---- on Windows: the tower's own pipes, and the key files that vouch for them ----

/// What a key file says: the token a session shows first, and when the process that listens started (a
/// FILETIME, in decimal), so that a key left by a process that has gone vouches for nothing.
#[cfg(any(windows, test))]
#[derive(Serialize, Deserialize)]
struct Vouch {
    #[serde(rename = "peerToken")]
    peer_token: String,
    #[serde(rename = "procStartFt")]
    started: String,
}

#[cfg(windows)]
static PIPE: crate::adapters::socket::Pipe = crate::adapters::socket::Pipe { name: pipe_name, vouch, clear: clear_old_vouches };

/// The only shape of name a session there sends news to.
#[cfg(any(windows, test))]
fn pipe_name() -> String {
    format!(r"\\.\pipe\LOCAL\cc-msg-{}", airband_core::encode::random_hex(16))
}

/// The name of the key file that vouches for `pipe`, for process `pid`: the hash is of the pipe's name with its
/// letters A to Z made small, as Claude Code hashes it.
#[cfg(any(windows, test))]
fn key_name(pid: u32, pipe: &str) -> String {
    use sha2::{Digest, Sha256};
    format!("{pid}.{}.key", airband_core::encode::hex(&Sha256::digest(pipe.to_ascii_lowercase().as_bytes())))
}

/// The list of key files the tower has written, in its own folder, so that one it could not take away is taken
/// away by the next tower.
#[cfg(any(windows, test))]
fn keys_written() -> std::path::PathBuf {
    crate::config::dir().join("claude-keys.json")
}

#[cfg(any(windows, test))]
fn written() -> Vec<std::path::PathBuf> {
    airband_io::files::read_bytes(&keys_written()).ok().flatten().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

/// Write the key file that vouches for the pipe `pipe` of process `pid` (started at `started`), which asks for
/// `token` first, in `folder`. It goes on the tower's list before it is written: a tower that stops between the
/// two leaves nothing unlisted.
#[cfg(any(windows, test))]
fn vouch(folder: &std::path::Path, pipe: &str, token: &str, pid: u32, started: u64) -> Result<std::path::PathBuf, String> {
    let key = folder.join(key_name(pid, pipe));
    let mut keys = written();
    keys.push(key.clone());
    airband_io::files::write_atomic(&keys_written(), serde_json::to_vec(&keys).map_err(|e| e.to_string())?).map_err(|e| format!("cannot keep the list of its key files: {e}"))?;
    let vouch = serde_json::to_vec(&Vouch { peer_token: token.to_string(), started: started.to_string() }).map_err(|e| e.to_string())?;
    airband_io::files::write_private(&key, vouch).map_err(|e| format!("cannot write its key file in {}: {e}", folder.display()))?;
    Ok(key)
}

/// Take away the key files an earlier tower wrote and did not take away. Only files on the tower's own list are
/// touched, and only ones that hold a key of the shape it writes.
#[cfg(any(windows, test))]
fn clear_old_vouches() {
    for key in written() {
        let ours = airband_io::files::read_bytes(&key).ok().flatten().and_then(|b| serde_json::from_slice::<Vouch>(&b).ok()).is_some();
        if ours {
            airband_io::files::remove(&key).ok();
        }
    }
    airband_io::files::remove(&keys_written()).ok();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_turn_is_written_as_its_lines_say() {
        let text = String::from_utf8(lines(Some("t"), "u1", "hi", None)).unwrap();
        let lines_written: Vec<Value> = text.lines().map(|l| serde_json::from_str(l).unwrap()).collect();
        assert_eq!(lines_written[0], serde_json::json!({"type": "auth", "token": "t"}));
        assert_eq!(lines_written[1], serde_json::json!({"type": "user", "uuid": "u1", "message": {"role": "user", "content": "hi"}}));
        assert_eq!(String::from_utf8(lines(None, "u1", "hi", None)).unwrap().lines().count(), 1);
        assert!(shows(text.lines().next().unwrap().as_bytes(), "t") && !shows(text.lines().next().unwrap().as_bytes(), "u"));
        assert!(!shows(text.lines().nth(1).unwrap().as_bytes(), "t"));
    }

    #[test]
    fn a_turn_that_asks_to_hear_back_names_the_senders_socket_and_its_id_and_claims_no_mode() {
        let text = String::from_utf8(lines(None, "6f1c2b9e-0000-4000-8000-000000000001", "hi", Some("/tmp/cc-socks/airband.sock"))).unwrap();
        let line: Value = serde_json::from_str(text.trim_end()).unwrap();
        assert_eq!(
            line,
            serde_json::json!({"type": "user", "uuid": "6f1c2b9e-0000-4000-8000-000000000001", "message": {"role": "user", "content": "hi"}, "from": "uds:/tmp/cc-socks/airband.sock", "msg_id": "6f1c2b9e-0000-4000-8000-000000000001", "msgV": 1})
        );
        // the sender's permission mode is never put on it: the session decides what to do with a message that says none
        assert!(line.get("from_mode").is_none() && line.get("fromMode").is_none());
    }

    #[test]
    fn neither_the_token_nor_his_words_are_in_a_lines_debug_form() {
        let shown = [format!("{:?}", Line::Auth { token: "sk-live-1".into() }), format!("{:?}", Line::User { uuid: "u".into(), message: Turn { role: Role::User, content: "sk-live-2 ship it".into() }, back: None })];
        for line in &shown {
            assert!(!line.contains("sk-live"), "{line}");
        }
    }

    #[test]
    fn what_a_session_says_back_is_read_by_its_fields_and_anything_else_is_refused() {
        // as Claude Code 2.1.331 wrote them to a socket of ours, the sentence it gives with each left as it is
        let held = news(br#"{"type":"control","action":"peer_message_status","status":"held","reason":"Your message is held for the recipient user's approval before it reaches their Claude session (permission-mode parity).","from":"uds:/tmp/cc-socks/82299.sock","orig_msg_id":"9b1266a4-49a0-46d0-b599-7b4dfb8b2869","msgV":1,"msg_id":"cd3ad284-d959-4ed9-a2ac-448147d58e67"}"#).unwrap();
        assert_eq!(held, News { came: Came::Held, ids: vec!["9b1266a4-49a0-46d0-b599-7b4dfb8b2869".to_string()], from: "uds:/tmp/cc-socks/82299.sock".into() });
        assert_eq!(held.from, address("/tmp/cc-socks/82299.sock"));
        let let_in = news(br#"{"type":"control","action":"peer_message_status","status":"delivered","reason":"...","from":"uds:/s","orig_msg_id":"a","msgV":1,"msg_id":"b"}"#).unwrap();
        assert_eq!(let_in.came, Came::Delivered);
        for (status, detail, came) in [
            ("denied", "", TurnedAway::Denied),
            ("expired", "", TurnedAway::Expired),
            ("expired", r#","status_detail":"refused""#, TurnedAway::Refused),
            ("refused", "", TurnedAway::Refused),
            ("dropped", r#","drop_reason":"queue-full","dropped_msg_ids":["a","c"]"#, TurnedAway::Dropped),
        ] {
            let m = news(format!(r#"{{"type":"control","action":"peer_message_status","status":"{status}"{detail},"from":"uds:/s","orig_msg_id":"a"}}"#).as_bytes()).unwrap();
            assert_eq!(m.came, Came::TurnedAway(came), "{status}");
        }
        let dropped = news(br#"{"type":"control","action":"peer_message_status","status":"dropped","from":"uds:/s","orig_msg_id":"a","dropped_msg_ids":["a","c"]}"#).unwrap();
        assert_eq!(dropped.ids, ["a", "c"]);
        for odd in [
            r#"{"type":"control","action":"peer_message_status","status":"lost","from":"uds:/s","orig_msg_id":"a"}"#,
            r#"{"type":"control","action":"peer_idle_notice","orig_msg_id":"a"}"#,
            r#"{"type":"user","message":{"role":"user","content":"hi"}}"#,
        ] {
            assert!(news(odd.as_bytes()).is_err(), "{odd}");
        }
    }

    #[test]
    fn the_key_file_for_a_pipe_is_named_by_the_hash_of_its_name_made_small() {
        // the sha256 of `\\.\pipe\local\cc-msg-00112233445566778899aabbccddeeff`
        assert_eq!(key_name(42, r"\\.\pipe\LOCAL\cc-msg-00112233445566778899AABBCCDDEEFF"), "42.7f34ad3c72551749cd69365fc92f2bb4029f8724394dea463127a48442f5f67a.key");
        let name = pipe_name();
        assert!(name.starts_with(r"\\.\pipe\LOCAL\cc-msg-") && name.len() == r"\\.\pipe\LOCAL\cc-msg-".len() + 32, "{name}");
    }

    #[test]
    fn a_key_file_vouches_for_the_pipe_and_one_an_earlier_tower_left_is_taken_away_and_nothing_else() {
        let home = std::env::temp_dir().join(format!("airband-vouch-{}", crate::config::random_hex(4)));
        crate::config::tests_home::set(home.clone());
        let folder = home.join("records");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::create_dir_all(crate::config::dir()).unwrap();
        let pipe = r"\\.\pipe\LOCAL\cc-msg-00112233445566778899aabbccddeeff";
        let key = vouch(&folder, pipe, "tok", 42, 133_800_000_000_000_000).unwrap();
        assert_eq!(key, folder.join(key_name(42, pipe)));
        let written: Value = serde_json::from_slice(&std::fs::read(&key).unwrap()).unwrap();
        assert_eq!(written, serde_json::json!({"peerToken": "tok", "procStartFt": "133800000000000000"}));
        // a file on the list that is not a key of ours (he put something there since) is left as it is
        let his = folder.join("43.abc.key");
        std::fs::write(&his, "his own").unwrap();
        let mut listed: Vec<std::path::PathBuf> = serde_json::from_slice(&std::fs::read(keys_written()).unwrap()).unwrap();
        listed.push(his.clone());
        std::fs::write(keys_written(), serde_json::to_vec(&listed).unwrap()).unwrap();
        clear_old_vouches();
        assert!(!key.exists() && his.exists() && !keys_written().exists());
        let _ = std::fs::remove_dir_all(&home);
    }
}
