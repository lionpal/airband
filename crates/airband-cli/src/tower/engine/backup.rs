//! Memory backed up to git, when he names a remote (`airband engine git <remote>`; off unless he does): the whole
//! of memory as one repo, pushed from this computer a little after it changes. What is pushed is what memory
//! holds, the same on every computer, so it is built afresh each time in a folder of its own beside memory and
//! never from the memory folder itself: a file memory does not carry (one holding a secret, a hidden one, one too
//! big) is never in it, and a file that came to hold a secret is checked again here before anything goes.
//!
//! git runs as he is, with his own sign-in (ssh or a credential helper), and never stops to ask for one: a remote
//! it cannot reach fails, and his chat says so once, until it works again.
use super::*;
use crate::tower::new_project::{git, his_ssh};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

/// How often memory is looked at for something to push, and how soon after the tower starts.
const EVERY: Duration = Duration::from_secs(5 * 60);
const FIRST_AFTER: Duration = Duration::from_secs(60);

/// The folder the backup is built in: beside memory, never in it.
pub(in crate::tower) fn folder() -> PathBuf {
    config::dir().join("memory-backup")
}

pub(in crate::tower) async fn backup_loop(app: Arc<App>) {
    tokio::time::sleep(FIRST_AFTER).await;
    let mut failing = false;
    loop {
        if let Some(remote) = app.cfg().memory_git.clone().filter(|r| !r.trim().is_empty()) {
            match push(&app, &folder(), remote.trim()).await {
                Ok(_) => failing = false,
                Err(why) => {
                    log(format!("memory backup: {why}"));
                    // said once, not every few minutes
                    if !failing {
                        say(&app, format!("Memory could not be backed up to git: {}", airband_core::prose::clip(&why.to_string(), 80)));
                    }
                    failing = true;
                }
            }
        }
        tokio::time::sleep(EVERY).await;
    }
}

fn say(app: &Arc<App>, words: String) {
    let mut inner = app.change();
    inner.record(Entry { id: config::random_hex(8), from: "airband".into(), kind: Some(Kind::Fyi), short: Some(words.clone()), full: words, ..Entry::default() });
    inner.tell();
}

/// What a push came to: how many files went, and whether there was anything new.
#[derive(Debug, PartialEq, Eq)]
pub(in crate::tower) struct Pushed {
    pub(in crate::tower) files: usize,
    pub(in crate::tower) new: bool,
}

/// Build memory as it is in `at` and push it to `remote`, on top of what is there: one commit when anything
/// changed, none when nothing did.
pub(in crate::tower) async fn push(app: &Arc<App>, at: &Path, remote: &str) -> Result<Pushed, String> {
    let ssh = his_ssh(app).await?;
    let run = |args: Vec<&OsStr>| {
        let mut all: Vec<&OsStr> = vec![OsStr::new("-C"), at.as_os_str()];
        all.extend(args);
        let mut r = git(&all, &ssh);
        r.reads_out = true;
        r
    };
    let ok = |out: std::io::Result<std::process::Output>, what: &str| -> Result<std::process::Output, String> {
        match out {
            Ok(o) if o.status.success() => Ok(o),
            Ok(o) => Err(format!("{what} failed: {}", String::from_utf8_lossy(&o.stderr).lines().last().unwrap_or("").trim())),
            Err(e) => Err(format!("{what} could not run: {e}")),
        }
    };
    airband_io::files::make_folder(at).map_err(|e| e.to_string())?;
    if airband_io::files::metadata(&at.join(".git")).is_err() {
        ok(app.procs.run(run(vec!["init".as_ref(), "-q".as_ref(), "-b".as_ref(), "main".as_ref()])).await, "git init")?;
    }
    // the remote he named, whatever it was before
    drop(app.procs.run(run(vec!["remote".as_ref(), "remove".as_ref(), "origin".as_ref()])).await);
    ok(app.procs.run(run(vec!["remote".as_ref(), "add".as_ref(), "origin".as_ref(), remote.as_ref()])).await, "naming the remote")?;
    // on top of what the remote has, if it has anything yet
    ok(app.procs.run(run(vec!["fetch".as_ref(), "-q".as_ref(), "origin".as_ref()])).await, "reaching the remote")?;
    let has_main = app.procs.run(run(vec!["rev-parse".as_ref(), "-q".as_ref(), "--verify".as_ref(), "origin/main".as_ref()])).await.is_ok_and(|o| o.status.success());
    if has_main {
        ok(app.procs.run(run(vec!["reset".as_ref(), "-q".as_ref(), "--mixed".as_ref(), "origin/main".as_ref()])).await, "taking the remote's history")?;
    }
    let files = rebuild(app, at).await?;
    ok(app.procs.run(run(vec!["add".as_ref(), "-A".as_ref()])).await, "git add")?;
    let same = app.procs.run(run(vec!["diff".as_ref(), "--cached".as_ref(), "--quiet".as_ref()])).await.is_ok_and(|o| o.status.success());
    if same && has_main {
        return Ok(Pushed { files, new: false });
    }
    let station = config::station(&app.cfg());
    let message = format!("memory, from {station}");
    ok(
        app.procs.run(run(vec!["-c".as_ref(), "user.name=airband".as_ref(), "-c".as_ref(), "user.email=airband@localhost".as_ref(), "commit".as_ref(), "-q".as_ref(), "--allow-empty".as_ref(), "-m".as_ref(), message.as_ref()])).await,
        "git commit",
    )?;
    ok(app.procs.run(run(vec!["push".as_ref(), "-q".as_ref(), "origin".as_ref(), "HEAD:main".as_ref()])).await, "pushing")?;
    log(format!("memory backup: {files} files pushed to {remote}"));
    Ok(Pushed { files, new: true })
}

/// The folder made to hold exactly what memory holds now (its `.git` kept): every file in memory but those removed,
/// and none holding what looks like a secret. How many files.
async fn rebuild(app: &Arc<App>, at: &Path) -> Result<usize, String> {
    for entry in airband_io::files::entries(at).map_err(|e| e.to_string())? {
        if entry.file_name().is_some_and(|n| n == ".git") {
            continue;
        }
        let gone = if airband_io::files::metadata(&entry).is_ok_and(|m| m.is_dir()) { airband_io::files::remove_folder(&entry) } else { airband_io::files::remove(&entry) };
        gone.map_err(|e| format!("the backup folder could not be cleared: {e}"))?;
    }
    let docs = app.db(memory::all).await;
    let mut n = 0;
    for doc in docs {
        let raw = match &doc.bytes {
            Some(b64) => match airband_core::encode::unbase64(b64) {
                Some(raw) => raw,
                None => continue,
            },
            None if airband_core::redact::holds_secret(&doc.body) => continue,
            None => doc.body.into_bytes(),
        };
        if !airband_core::engine::path_reads(&doc.path) {
            continue;
        }
        let file = doc.path.split('/').fold(at.to_path_buf(), |p, part| p.join(part));
        if let Some(dir) = file.parent() {
            airband_io::files::make_folder(dir).map_err(|e| e.to_string())?;
        }
        airband_io::files::write_atomic(&file, &raw).map_err(|e| e.to_string())?;
        n += 1;
    }
    Ok(n)
}
