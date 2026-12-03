//! Sockets of the tower's own, on which a session that took a message through its socket says what came of it:
//! held at his computer, let in, or turned away. One for each folder a session asks for one in
//! (`Deliver::Socket::replies`), opened when the first message goes there and kept while the tower runs. What
//! is said on one is read by the session's tool's adapter (`adapters::socket::SocketWay`) and applied by the
//! state (`handed`); nothing here decides anything.
//!
//! On unix the socket is a file in that folder. On Windows it is a named pipe, named as the tool says and
//! vouched for in that folder as it says, by a file the tower takes away when it stops.
use super::super::*;
use crate::adapters::socket::SocketWay;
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
    /// The file that vouches for it, on Windows.
    #[cfg(windows)]
    key: std::path::PathBuf,
    task: tokio::task::AbortHandle,
}

impl Listening {
    /// Whether it still listens where it says: a socket file can be taken away under it, and so can the file
    /// that vouches for a pipe.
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
    /// The tower's socket in `folder`, for sessions written to `way`, as a message names it: opened now when it
    /// is not open, or when what was opened there is gone.
    pub(in crate::tower) async fn open(&self, app: &Arc<App>, way: &'static SocketWay, folder: &str) -> Result<String, String> {
        let mut open = self.0.lock().await;
        if let Some(l) = open.get(folder)
            && l.alive()
        {
            return Ok(l.path.clone());
        }
        open.remove(folder);
        let l = listen(app, way, std::path::Path::new(folder))?;
        let path = l.path.clone();
        open.insert(folder.to_string(), l);
        Ok(path)
    }
    /// Close every socket, and on Windows take away the files that vouch for them.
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
fn listen(app: &Arc<App>, way: &'static SocketWay, folder: &std::path::Path) -> Result<Listening, String> {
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
            tokio::spawn(heard(app, way, stream, None));
        }
    });
    Ok(Listening { path: path.display().to_string(), task: task.abort_handle() })
}

#[cfg(windows)]
fn listen(app: &Arc<App>, way: &'static SocketWay, folder: &std::path::Path) -> Result<Listening, String> {
    let path = (way.pipe.name)();
    let token = airband_core::encode::random_hex(16);
    let (pipes, mut waiting) = crate::win::Pipes::open(&path)?;
    let pid = std::process::id();
    let started = crate::win::started(pid).ok_or("cannot tell when the tower started")?;
    let key = (way.pipe.vouch)(folder, &path, &token, pid, started)?;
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
            tokio::spawn(heard(app, way, connected, Some(token.clone())));
        }
    });
    Ok(Listening { path, key, task: task.abort_handle() })
}

/// One connection: each whole line it says, applied. When the socket asks for a token, the first line must show
/// it, or nothing the connection says is taken. A line that is no news of a message is refused and logged by
/// kind, never by what it says.
async fn heard(app: Arc<App>, way: &'static SocketWay, stream: impl AsyncRead + Unpin, token: Option<String>) {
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
    if let Some(token) = token
        && !lines.next().is_some_and(|l| (way.shows)(l, &token))
    {
        log("a connection to the tower's own pipe did not show its token: nothing it said is taken");
        return;
    }
    for line in lines {
        match (way.news)(line) {
            Ok(news) => {
                let about = app.change().news(&news);
                log(format!("a session says {:?} of {} message(s), {about} of them ours", news.came, news.ids.len()));
            }
            Err(kind) => log(format!("a line on the tower's own socket that is no news of a message ({kind:?}): refused")),
        }
    }
}
