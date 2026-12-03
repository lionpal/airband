//! A session that takes his words on a socket of its own (`Deliver::Socket`), and can say back on a socket of the
//! tower's own what came of each message. What is written to the session's socket and read on the tower's is
//! its tool's own ([`SocketWay`], in the tool's folder); opening the tower's sockets and listening on them is the
//! tower's (`tower/edges/replies.rs`), and what it hears is applied by its state (`tower/handed.rs`).
use airband_core::agent::Came;

/// How a tool's sessions are written to on their sockets, and how what they say back is read.
pub(crate) struct SocketWay {
    /// The bytes to write for `words`, under the id `receipt`, with `token` shown first when the socket asks for
    /// one. With `answer_to` (a socket of the tower's own), the session is asked to say there what came of them,
    /// under the same id.
    pub(crate) lines: fn(token: Option<&str>, receipt: &str, words: &str, answer_to: Option<&str>) -> Vec<u8>,
    /// The address a session whose socket is at `path` says it is, on what it says back.
    pub(crate) address: fn(path: &str) -> String,
    /// One line said on a socket of the tower's own, read. A line of any other kind is refused, never skipped.
    pub(crate) news: fn(line: &[u8]) -> Result<News, NotNews>,
    /// Whether `line` shows `token`: the first line on a socket of the tower's own that asks for one must.
    pub(crate) shows: fn(line: &[u8], token: &str) -> bool,
    /// On Windows, where a socket of the tower's own is a named pipe: what it is called, and how a session is
    /// told it may say what came of a message there.
    #[cfg(windows)]
    pub(crate) pipe: &'static Pipe,
}

/// What a session says came of messages it was sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct News {
    pub(crate) came: Came,
    /// The session that says it, by the address its tool gives it ([`SocketWay::address`]).
    pub(crate) from: String,
    /// The ids of the messages it is about, each once.
    pub(crate) ids: Vec<String>,
}

/// Why a line is no news of a message: by its kind, never by what it says.
pub(crate) type NotNews = serde_json::error::Category;

/// A pipe of the tower's own on Windows, as a tool's sessions there take one.
#[cfg(windows)]
pub(crate) struct Pipe {
    /// A new name for one.
    pub(crate) name: fn() -> String,
    /// Tell sessions in `folder` that the pipe `name`, which this process (`pid`, started at `started`, a
    /// FILETIME) listens on, asks for `token` first: the file that says so, for the tower to take away when it
    /// stops.
    pub(crate) vouch: fn(folder: &std::path::Path, name: &str, token: &str, pid: u32, started: u64) -> Result<std::path::PathBuf, String>,
    /// Take away what an earlier tower vouched with and could not take away itself.
    pub(crate) clear: fn(),
}

/// How sessions of this tool take his words on a socket, if they do.
pub(crate) fn way(harness: &str) -> Option<&'static SocketWay> {
    super::harness(harness)?.socket
}

/// Take away what an earlier tower left vouching for a pipe of its own, for every tool that vouches.
#[cfg(windows)]
pub(crate) fn clear_old_vouches() {
    for way in super::tools::HARNESSES.iter().filter_map(|h| h.socket) {
        (way.pipe.clear)();
    }
}

/// A made-up tool whose sessions take his words on a socket, in lines of its own, for shared tests: what the
/// tower writes and hears is whatever a tool's adapter says, never one tool's own lines.
#[cfg(test)]
pub(crate) mod fixture {
    use super::*;

    /// The line it takes: his words under an id, and where to say what came of them.
    #[derive(serde::Serialize, serde::Deserialize)]
    struct Taken {
        id: String,
        words: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        token: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        answer_to: Option<String>,
    }

    /// What it says back of one message.
    #[derive(serde::Serialize, serde::Deserialize)]
    struct Back {
        from: String,
        id: String,
        came: Word,
    }

    /// What it says came of a message, in its own words for it.
    #[derive(Clone, Copy, serde::Serialize, serde::Deserialize)]
    #[serde(rename_all = "snake_case")]
    enum Word {
        Held,
        Delivered,
        Denied,
    }

    /// What a session of it says came of the message `id`, as the bytes it writes. The tests that answer as a
    /// session do it on a Unix socket.
    #[cfg(unix)]
    pub(crate) fn said(from: &str, id: &str, came: Came) -> Vec<u8> {
        let came = match came {
            Came::Held => Word::Held,
            Came::Delivered => Word::Delivered,
            Came::TurnedAway(airband_core::agent::TurnedAway::Denied) => Word::Denied,
            other => panic!("the made-up tool says nothing of {other:?}"),
        };
        (serde_json::to_string(&Back { from: from.into(), id: id.into(), came }).unwrap() + "\n").into_bytes()
    }

    pub(crate) static WAY: SocketWay = SocketWay {
        lines: |token, receipt, words, answer_to| (serde_json::to_string(&Taken { id: receipt.into(), words: words.into(), token: token.map(String::from), answer_to: answer_to.map(String::from) }).unwrap() + "\n").into_bytes(),
        address: |path| format!("at:{path}"),
        news: |line| {
            let back: Back = serde_json::from_slice(line).map_err(|e| e.classify())?;
            let came = match back.came {
                Word::Held => Came::Held,
                Word::Delivered => Came::Delivered,
                Word::Denied => Came::TurnedAway(airband_core::agent::TurnedAway::Denied),
            };
            Ok(News { came, from: back.from, ids: vec![back.id] })
        },
        shows: |line, token| serde_json::from_slice::<Taken>(line).is_ok_and(|t| t.token.as_deref() == Some(token)),
        #[cfg(windows)]
        pipe: &PIPE,
    };

    #[cfg(windows)]
    static PIPE: Pipe = Pipe { name: || format!(r"\\.\pipe\LOCAL\socket-tool-{}", airband_core::encode::random_hex(8)), vouch: |folder, _, _, _, _| Ok(folder.join("vouch")), clear: || {} };

    pub(crate) static ADAPTER: crate::adapters::Harness = crate::adapters::Harness { socket: Some(&WAY), ..crate::adapters::Harness::named("socket-tool") };
}
