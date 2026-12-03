//! The holder of an agent the tower runs itself (`airband hold`), as the tower reaches it: the one socket (a named
//! pipe on Windows) each listens on, and the lines said there and answered. What is said is `hold`'s protocol;
//! when to say it is `held`'s.
use crate::config;
use std::time::Duration;
use tokio::io::AsyncWriteExt;

/// Where a held agent's holder listens: a short path (a socket's may not be long), of this user's own, that is
/// the same for the same agent of the same tower every time. On Windows, a named pipe with this account's
/// security id in its name.
pub(in crate::tower) fn socket(id: &str) -> std::path::PathBuf {
    use sha2::{Digest, Sha256};
    let name: String = airband_core::encode::hex(&Sha256::digest(format!("{}|{id}", config::dir().display()).as_bytes())[..8]);
    #[cfg(unix)]
    let at = format!("/tmp/airband-{}/h-{name}.sock", unsafe { libc::getuid() });
    #[cfg(windows)]
    let at = format!(r"\\.\pipe\airband-{}-h-{name}", crate::win::user_sid().unwrap_or_default());
    std::path::PathBuf::from(at)
}

/// Say one line to a held agent's holder and read the line it answers. Fails when there is none listening: it
/// has ended, or was never started.
pub(in crate::tower) async fn say(id: &str, line: &[u8]) -> Result<String, String> {
    use tokio::io::AsyncBufReadExt;
    let mut to = tokio::io::BufReader::new(connect(id).await?);
    to.get_mut().write_all(line).await.map_err(|e| e.to_string())?;
    // the end of what is said, for a holder from before one line was all it read
    to.get_mut().shutdown().await.map_err(|e| e.to_string())?;
    let mut answer = String::new();
    tokio::time::timeout(Duration::from_secs(5), to.read_line(&mut answer)).await.map_err(|_| "its holder did not answer".to_string())?.map_err(|e| e.to_string())?;
    Ok(answer)
}
#[cfg(unix)]
async fn connect(id: &str) -> Result<tokio::net::UnixStream, String> {
    tokio::net::UnixStream::connect(socket(id)).await.map_err(|e| format!("it is not running: {e}"))
}
/// The holder's pipe, once it is free to take a connection, and only if this account's.
#[cfg(windows)]
async fn connect(id: &str) -> Result<tokio::net::windows::named_pipe::NamedPipeClient, String> {
    use std::os::windows::io::AsRawHandle;
    let name = socket(id);
    let mut busy = 0;
    let pipe = loop {
        match tokio::net::windows::named_pipe::ClientOptions::new().open(&name) {
            Ok(pipe) => break pipe,
            // another connection has the one waiting instance: the next is there in a moment
            Err(e) if e.raw_os_error() == Some(windows_sys::Win32::Foundation::ERROR_PIPE_BUSY as i32) && busy < 40 => {
                busy += 1;
                tokio::time::sleep(Duration::from_millis(25)).await;
            }
            Err(e) => return Err(format!("it is not running: {e}")),
        }
    };
    if !crate::win::owned_by_me(pipe.as_raw_handle()) {
        return Err("the pipe at its holder's name is not this account's, so nothing was said to it".into());
    }
    Ok(pipe)
}

/// Where a held agent's holder has got to.
pub(in crate::tower) async fn status(id: &str) -> Result<crate::hold::State, String> {
    let answer = say(id, format!("{}\n", crate::hold::status_line()).as_bytes()).await?;
    serde_json::from_str(answer.trim()).map_err(|e| format!("its holder's answer does not read: {e}"))
}

/// Tell a held agent's holder something.
pub(in crate::tower) async fn tell(id: &str, tell: crate::hold::Tell) -> Result<(), String> {
    let answer = say(id, format!("{}\n", tell.line()).as_bytes()).await?;
    taken(&answer)
}
/// Whether a holder's answer says it took what it was told: only a typed `taken` counts.
pub(in crate::tower) fn taken(answer: &str) -> Result<(), String> {
    match serde_json::from_str::<crate::hold::Answer>(answer.trim()) {
        Ok(crate::hold::Answer::Taken) => Ok(()),
        Ok(crate::hold::Answer::Refused { why }) => Err(why),
        Err(e) => Err(format!("its holder's answer does not read: {e}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_count_as_given_only_when_the_holder_says_it_took_them() {
        assert!(taken(r#"{"answer":"taken"}"#).is_ok());
        assert_eq!(taken(r#"{"answer":"refused","why":"it has ended"}"#), Err("it has ended".to_string()));
        assert!(taken("").is_err(), "a holder that answers nothing took nothing");
    }
}
