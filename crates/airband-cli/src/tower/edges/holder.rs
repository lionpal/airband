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

/// How long a holder has to answer one line.
const ANSWERS_WITHIN: Duration = Duration::from_secs(5);
/// How many times, and how far apart, a pipe busy with another connection is tried again: a second in all.
#[cfg(windows)]
const BUSY_TRIES: u32 = 40;
#[cfg(windows)]
const BUSY_WAIT: Duration = Duration::from_millis(25);

/// Say one line to a held agent's holder and read the line it answers. Fails when there is none listening: it
/// has ended, or was never started.
pub(in crate::tower) async fn say(id: &str, line: &[u8]) -> Result<String, String> {
    use tokio::io::AsyncBufReadExt;
    let mut to = tokio::io::BufReader::new(connect(id).await?);
    to.get_mut().write_all(line).await.map_err(|e| e.to_string())?;
    // the end of what is said, for a holder from before one line was all it read
    to.get_mut().shutdown().await.map_err(|e| e.to_string())?;
    let mut answer = String::new();
    tokio::time::timeout(ANSWERS_WITHIN, to.read_line(&mut answer)).await.map_err(|_| "its holder did not answer".to_string())?.map_err(|e| e.to_string())?;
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
            Err(e) if e.raw_os_error() == Some(windows_sys::Win32::Foundation::ERROR_PIPE_BUSY as i32) && busy < BUSY_TRIES => {
                busy += 1;
                tokio::time::sleep(BUSY_WAIT).await;
            }
            Err(e) => return Err(format!("it is not running: {e}")),
        }
    };
    if !crate::win::owned_by_me(pipe.as_raw_handle()) {
        return Err("the pipe at its holder's name is not this account's, so nothing was said to it".into());
    }
    Ok(pipe)
}

/// Why a holder gave no state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::tower) enum Unanswered {
    /// None listens: it has ended, or has not started (yet). Why, for the log.
    NotThere(String),
    /// It and this tower speak no version of `airband.hold` in common, and this side is the older:
    /// [`Older::Asker`](airband_core::schema::Older::Asker) when it is this tower.
    OtherVersion(airband_core::schema::Older),
    /// What it answered does not read. Why, for the log.
    Unreadable(String),
}

impl std::fmt::Display for Unanswered {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Unanswered::NotThere(why) | Unanswered::Unreadable(why) => f.write_str(why),
            Unanswered::OtherVersion(older) => f.write_str(crate::hold::Answer::whose_older(*older)),
        }
    }
}

/// Where a held agent's holder has got to.
pub(in crate::tower) async fn status(id: &str) -> Result<crate::hold::State, Unanswered> {
    let answer = say(id, format!("{}\n", crate::hold::status_line()).as_bytes()).await.map_err(Unanswered::NotThere)?;
    state(&answer)
}
/// A holder's answer to a status ask: a [`crate::hold::State`], in a version this tower reads (one from a holder
/// from before versions says none, and is read as 1); or that the two speak no version in common.
pub(in crate::tower) fn state(answer: &str) -> Result<crate::hold::State, Unanswered> {
    use crate::hold::{Answer, Line, State};
    readable(answer)?;
    match serde_json::from_str::<Line<State>>(answer.trim()) {
        Ok(line) => Ok(line.said),
        Err(e) => match serde_json::from_str::<Line<Answer>>(answer.trim()).map(|l| l.said) {
            Ok(Answer::OtherVersion { older, .. }) => Err(Unanswered::OtherVersion(older)),
            _ => Err(Unanswered::Unreadable(format!("its holder's answer does not read: {e}"))),
        },
    }
}
/// Whether a holder's answer is in a version this tower reads: an answer in a newer one is from a holder newer
/// than this tower, in an older one from an older holder.
fn readable(answer: &str) -> Result<(), Unanswered> {
    use airband_core::schema::{Older, Said};
    match crate::hold::version_of(answer.trim()) {
        Said::Speaks(_) => Ok(()),
        Said::Newer(_) => Err(Unanswered::OtherVersion(Older::Asker)),
        Said::Older(_) => Err(Unanswered::OtherVersion(Older::Answerer)),
        Said::Other => Err(Unanswered::Unreadable("its holder's answer does not say a version of airband.hold".into())),
    }
}

/// Tell a held agent's holder something.
pub(in crate::tower) async fn tell(id: &str, tell: crate::hold::Tell) -> Result<(), String> {
    let answer = say(id, format!("{}\n", tell.line()).as_bytes()).await?;
    taken(&answer)
}
/// Whether a holder's answer says it took what it was told: only a typed `taken` counts.
pub(in crate::tower) fn taken(answer: &str) -> Result<(), String> {
    use crate::hold::{Answer, Line};
    readable(answer).map_err(|e| e.to_string())?;
    match serde_json::from_str::<Line<Answer>>(answer.trim()).map(|l| l.said) {
        Ok(Answer::Taken) => Ok(()),
        Ok(Answer::Refused { why }) => Err(why),
        Ok(Answer::OtherVersion { speaks, older }) => Err(Answer::why_other_version(speaks, older)),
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

    #[test]
    fn a_holder_from_before_versions_is_read_and_one_of_a_version_this_tower_does_not_read_is_not() {
        use crate::hold::State;
        use airband_core::schema::Older;
        // a holder the tower before this one started says no version: its answers are read as 1
        assert!(taken(r#"{"answer":"taken"}"#).is_ok());
        assert_eq!(state(r#"{"state":"ready","offers":{}}"#), Ok(State::Ready { session: None, offers: Default::default() }));
        assert_eq!(state(r#"{"state":"starting"}"#), Ok(State::Starting));
        // one of this build says its version
        assert_eq!(state(r#"{"schema":"airband.hold/1","state":"starting"}"#), Ok(State::Starting));
        // a newer holder's answer, or one saying this tower's line was in a version it does not read, is not taken
        assert!(taken(r#"{"schema":"airband.hold/2","answer":"taken"}"#).is_err());
        // which side is older, typed: a holder newer than this tower, or one that says this tower is the older
        assert_eq!(state(r#"{"schema":"airband.hold/2","state":"starting"}"#), Err(Unanswered::OtherVersion(Older::Asker)));
        let other = r#"{"schema":"airband.hold/1","answer":"other-version","speaks":{"oldest":2,"newest":3},"older":"asker"}"#;
        assert!(taken(other).is_err());
        assert_eq!(state(other), Err(Unanswered::OtherVersion(Older::Asker)));
        let older = r#"{"schema":"airband.hold/1","answer":"other-version","speaks":{"oldest":0,"newest":0},"older":"answerer"}"#;
        assert_eq!(state(older), Err(Unanswered::OtherVersion(Older::Answerer)));
        assert!(matches!(state("{}"), Err(Unanswered::Unreadable(_))));
    }
}
