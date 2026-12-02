//! Sockets of the tower's own, on which a session that took a message through its socket says what came of it
//! (`airband_core::agent::SocketNews`): held at his computer, let in, or turned away. One for each folder a
//! session asks for one in (`Deliver::Socket::replies`), opened when the first message goes there and kept while
//! the tower runs. What is heard is applied by the state (`handed`); nothing here decides anything.
//!
//! On unix the socket is a file in that folder. On Windows it is a named pipe, and the folder is where Claude Code
//! keeps its session records: a session there sends news only to a pipe a running process vouches for, by a key
//! file of that process's in the folder (`<process>.<sha256 of the pipe's name>.key`, holding the token the
//! session shows first and when the process started). The tower writes one for each pipe of its own and takes it
//! away when it stops; ones left by a tower that did not stop cleanly are taken away when the next starts.
use super::super::*;
use airband_core::agent::{SocketControl, SocketNews};
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncReadExt};

/// What the tower's socket in a folder is called.
#[cfg(unix)]
const NAME: &str = "airband.sock";
/// The most one connection may say: a few lines of news.
const MOST: u64 = 64 * 1024;
/// How long a connection has to say it and close.
const SAID_WITHIN: Duration = Duration::from_secs(10);

/// The tower's sockets, by folder.
#[derive(Default)]
pub(in crate::tower) struct Replies(tokio::sync::Mutex<HashMap<String, Listening>>);

/// One socket, and what listens on it.
struct Listening {
    /// The socket's path, as a message names it.
    path: String,
    /// The key file that vouches for it, on Windows.
    #[cfg(windows)]
    key: std::path::PathBuf,
    task: tokio::task::AbortHandle,
}

impl Listening {
    /// Whether it still listens where it says: a socket file can be taken away under it, and so can a key file.
    fn alive(&self) -> bool {
        #[cfg(unix)]
        let there = is_socket(std::path::Path::new(&self.path));
        #[cfg(windows)]
        let there = self.key.is_file();
        there && !self.task.is_finished()
    }
}

impl Drop for Listening {
    fn drop(&mut self) {
        self.task.abort();
        #[cfg(windows)]
        airband_io::files::remove(&self.key).ok();
    }
}

impl Replies {
    /// The tower's socket in `folder`, as a message names it: opened now when it is not open, or when what was
    /// opened there is gone.
    pub(in crate::tower) async fn open(&self, app: &Arc<App>, folder: &str) -> Result<String, String> {
        let mut open = self.0.lock().await;
        if let Some(l) = open.get(folder)
            && l.alive()
        {
            return Ok(l.path.clone());
        }
        open.remove(folder);
        let l = listen(app, std::path::Path::new(folder))?;
        let path = l.path.clone();
        open.insert(folder.to_string(), l);
        Ok(path)
    }
    /// Close every socket, and on Windows take away the key files that vouch for them.
    pub(in crate::tower) async fn close(&self) {
        self.0.lock().await.clear();
    }
}

#[cfg(unix)]
fn is_socket(path: &std::path::Path) -> bool {
    use std::os::unix::fs::FileTypeExt;
    airband_io::files::link_metadata(path).is_ok_and(|m| m.file_type().is_socket())
}

#[cfg(unix)]
fn listen(app: &Arc<App>, folder: &std::path::Path) -> Result<Listening, String> {
    let path = folder.join(NAME);
    // one the tower left there before it last stopped is no use to anyone: a session answers only the process
    // that sent it the message
    match airband_io::files::link_metadata(&path) {
        Ok(_) if is_socket(&path) => airband_io::files::remove(&path).map_err(|e| format!("cannot clear its old socket at {}: {e}", path.display()))?,
        Ok(_) => return Err(format!("something that is not a socket is at {}", path.display())),
        Err(_) => {}
    }
    let listener = tokio::net::UnixListener::bind(&path).map_err(|e| format!("cannot listen at {}: {e}", path.display()))?;
    airband_io::files::set_mode(&path, 0o600).map_err(|e| format!("cannot make {} private: {e}", path.display()))?;
    let app = Arc::downgrade(app);
    let task = tokio::spawn(async move {
        while let Ok((stream, _)) = listener.accept().await {
            let Some(app) = app.upgrade() else { break };
            tokio::spawn(heard(app, stream, None));
        }
    });
    Ok(Listening { path: path.display().to_string(), task: task.abort_handle() })
}

/// The list of key files the tower has written, in its own folder, so that one it could not take away is taken
/// away by the next tower.
#[cfg(windows)]
fn keys_written() -> std::path::PathBuf {
    config::dir().join("claude-keys.json")
}

#[cfg(windows)]
fn written() -> Vec<std::path::PathBuf> {
    airband_io::files::read_bytes(&keys_written()).ok().flatten().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

/// Take away the key files an earlier tower wrote and did not take away. Only files on the tower's own list are
/// touched, and only ones that hold a key of the shape it writes.
#[cfg(windows)]
pub(in crate::tower) fn clear_old_keys() {
    for key in written() {
        let ours = airband_io::files::read_bytes(&key).ok().flatten().and_then(|b| serde_json::from_slice::<Vouch>(&b).ok()).is_some();
        if ours {
            airband_io::files::remove(&key).ok();
        }
    }
    airband_io::files::remove(&keys_written()).ok();
}

/// What a key file says: the token a session shows first, and when the process that listens started (a
/// FILETIME, in decimal), so that a key left by a process that has gone vouches for nothing.
#[cfg(windows)]
#[derive(Serialize, Deserialize)]
struct Vouch {
    #[serde(rename = "peerToken")]
    peer_token: String,
    #[serde(rename = "procStartFt")]
    started: String,
}

/// The name of the key file that vouches for `pipe`, for process `pid`: the hash is of the pipe's name with its
/// letters A to Z made small, as Claude Code hashes it.
#[cfg(any(windows, test))]
fn key_name(pid: u32, pipe: &str) -> String {
    use sha2::{Digest, Sha256};
    format!("{pid}.{}.key", airband_core::encode::hex(&Sha256::digest(pipe.to_ascii_lowercase().as_bytes())))
}

#[cfg(windows)]
fn listen(app: &Arc<App>, folder: &std::path::Path) -> Result<Listening, String> {
    // the only shape of name a session there sends news to
    let path = format!(r"\\.\pipe\LOCAL\cc-msg-{}", airband_core::encode::random_hex(16));
    let token = airband_core::encode::random_hex(16);
    let (pipes, mut waiting) = crate::win::Pipes::open(&path)?;
    let pid = std::process::id();
    let started = crate::win::started(pid).ok_or("cannot tell when the tower started")?;
    let key = folder.join(key_name(pid, &path));
    // on the list before it is written: a tower that stops between the two leaves nothing unlisted
    let mut keys = written();
    keys.push(key.clone());
    airband_io::files::write_atomic(&keys_written(), serde_json::to_vec(&keys).map_err(|e| e.to_string())?).map_err(|e| format!("cannot keep the list of its key files: {e}"))?;
    let vouch = serde_json::to_vec(&Vouch { peer_token: token.clone(), started: started.to_string() }).map_err(|e| e.to_string())?;
    airband_io::files::write_private(&key, vouch).map_err(|e| format!("cannot write its key file in {}: {e}", folder.display()))?;
    let app = Arc::downgrade(app);
    let task = tokio::spawn(async move {
        loop {
            if waiting.connect().await.is_err() {
                break;
            }
            // the next one waits before this one is handed on: the name is never free
            let Ok(next) = pipes.next() else { break };
            let connected = std::mem::replace(&mut waiting, next);
            let Some(app) = app.upgrade() else { break };
            tokio::spawn(heard(app, connected, Some(token.clone())));
        }
    });
    Ok(Listening { path, key, task: task.abort_handle() })
}

/// One connection: each whole line it says, applied. When the socket asks for a token, the first line must show
/// it, or nothing the connection says is taken. A line that is no news of a message is refused and logged by
/// kind, never by what it says.
async fn heard(app: Arc<App>, stream: impl AsyncRead + Unpin, token: Option<String>) {
    let mut bytes = Vec::new();
    let read = tokio::time::timeout(SAID_WITHIN, stream.take(MOST).read_to_end(&mut bytes)).await;
    if !matches!(read, Ok(Ok(_))) {
        log("a session's news did not end in time or could not be read: what came whole is taken");
    }
    let mut lines: Vec<&[u8]> = bytes.split(|b| *b == b'\n').collect();
    // the part after the last line ending is a line cut off part way, unless the connection ended there
    if !matches!(read, Ok(Ok(_))) {
        lines.pop();
    }
    let mut lines = lines.into_iter().filter(|l| !l.iter().all(u8::is_ascii_whitespace));
    if let Some(token) = token {
        let shown = lines.next().and_then(|l| serde_json::from_slice::<airband_core::agent::SocketLine>(l).ok());
        if !matches!(shown, Some(airband_core::agent::SocketLine::Auth { token: t }) if t == token) {
            log("a connection to the tower's own pipe did not show its token: nothing it said is taken");
            return;
        }
    }
    for line in lines {
        match serde_json::from_slice::<SocketNews>(line) {
            Ok(SocketNews::Control(SocketControl::PeerMessageStatus(status))) => {
                let about = app.change().news(&status);
                log(format!("a session says {:?} of {} message(s), {about} of them ours", status.came(), status.ids().len()));
            }
            Err(e) => log(format!("a line on the tower's own socket that is no news of a message ({:?}): refused", e.classify())),
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_key_file_for_a_pipe_is_named_by_the_hash_of_its_name_made_small() {
        // the sha256 of `\\.\pipe\local\cc-msg-00112233445566778899aabbccddeeff`
        assert_eq!(super::key_name(42, r"\\.\pipe\LOCAL\cc-msg-00112233445566778899AABBCCDDEEFF"), "42.7f34ad3c72551749cd69365fc92f2bb4029f8724394dea463127a48442f5f67a.key");
    }
}
