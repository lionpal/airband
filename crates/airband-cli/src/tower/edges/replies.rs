//! Sockets of the tower's own, on which a session that took a message through its socket says what came of it
//! (`airband_core::agent::SocketNews`): held at his computer, let in, or turned away. One in each folder a
//! session asks for one in (`Deliver::Socket::replies`), opened when the first message goes there and kept while
//! the tower runs. What is heard is applied by the state (`handed`); nothing here decides anything.
use super::super::*;
#[cfg(unix)]
use airband_core::agent::{SocketControl, SocketNews};
#[cfg(unix)]
use std::time::Duration;
#[cfg(unix)]
use tokio::io::AsyncReadExt;

/// What the tower's socket in a folder is called.
#[cfg(unix)]
const NAME: &str = "airband.sock";
/// The most one connection may say: a few lines of news.
#[cfg(unix)]
const MOST: u64 = 64 * 1024;
/// How long a connection has to say it and close.
#[cfg(unix)]
const SAID_WITHIN: Duration = Duration::from_secs(10);

/// The tower's sockets, by folder.
#[derive(Default)]
pub(in crate::tower) struct Replies(tokio::sync::Mutex<HashMap<String, Listening>>);

/// One socket, and what listens on it.
struct Listening {
    path: std::path::PathBuf,
    task: tokio::task::AbortHandle,
}

impl Replies {
    /// The tower's socket in `folder`, as a message names it: opened now when it is not open, or when what was
    /// opened there is gone (a socket file can be taken away under it).
    pub(in crate::tower) async fn open(&self, app: &Arc<App>, folder: &str) -> Result<String, String> {
        let mut open = self.0.lock().await;
        if let Some(l) = open.get(folder) {
            if is_socket(&l.path) && !l.task.is_finished() {
                return Ok(l.path.display().to_string());
            }
            l.task.abort();
        }
        let l = listen(app, std::path::Path::new(folder))?;
        let path = l.path.display().to_string();
        open.insert(folder.to_string(), l);
        Ok(path)
    }
}

fn is_socket(path: &std::path::Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::FileTypeExt;
        airband_io::files::link_metadata(path).is_ok_and(|m| m.file_type().is_socket())
    }
    #[cfg(not(unix))]
    {
        let _ = path;
        false
    }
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
            tokio::spawn(heard(app, stream));
        }
    });
    Ok(Listening { path, task: task.abort_handle() })
}

#[cfg(not(unix))]
fn listen(_app: &Arc<App>, _folder: &std::path::Path) -> Result<Listening, String> {
    Err("airband cannot yet hear back from it on this system, so it would not know if the message were held".into())
}

/// One connection: each whole line it says, applied. A line that is no news of a message is refused and
/// logged by kind, never by what it says.
#[cfg(unix)]
async fn heard(app: Arc<App>, stream: tokio::net::UnixStream) {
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
    for line in lines.into_iter().filter(|l| !l.iter().all(u8::is_ascii_whitespace)) {
        match serde_json::from_slice::<SocketNews>(line) {
            Ok(SocketNews::Control(SocketControl::PeerMessageStatus(status))) => {
                let about = app.change().news(&status);
                log(format!("a session says {:?} of {} message(s), {about} of them ours", status.came(), status.ids().len()));
            }
            Err(e) => log(format!("a line on the tower's own socket that is no news of a message ({:?}): refused", e.classify())),
        }
    }
}
