//! The work in a moving session's folder, as git has it. On the computer it leaves: its branch, its commit, and a
//! commit of the folder as it is now, made with an index of its own so his branch, index and files are never
//! touched, packed as a bundle of what his remotes do not have already. On the computer it moves to: those
//! commits fetched into the copy of the project there, and checked out where nothing of his is in the way: in
//! that copy when it is clean and on the same branch, a fast-forward from where it is; otherwise in a new
//! worktree beside it. Either way what was not yet committed is not committed here either.
//!
//! Git is run as his user and never stops to ask him anything (`new_project::git`). No hook of his runs: nothing
//! here commits or checks out through a command that runs one.
use super::*;
use airband_core::peer::moving::{NoWorkspace, Packed, Workspace, branch_fits, commit_fits};
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};

/// How long one run of git is given.
const GIT_WITHIN: Duration = Duration::from_secs(120);
/// The name the commit of a folder's unfinished work is written under.
const WHO: &str = "airband";

/// One run of git in `dir`, its standard output as text when it ended well.
async fn git_in(app: &Arc<App>, dir: &Path, args: &[&OsStr], set: &[(&str, &OsStr)]) -> Result<String, Ran> {
    let mut all: Vec<&OsStr> = vec![OsStr::new("-C"), dir.as_os_str()];
    all.extend_from_slice(args);
    let ssh = new_project::his_ssh(app).await.unwrap_or_else(|_| "ssh".into());
    let mut run = new_project::git(&all, &ssh);
    run.reads_out = true;
    run.set.extend(set.iter().map(|(k, v)| (k.to_string(), v.to_string_lossy().into_owned())));
    match tokio::time::timeout(GIT_WITHIN, app.procs.run(run)).await {
        Ok(Ok(out)) if out.status.success() => Ok(String::from_utf8_lossy(&out.stdout).trim().to_string()),
        // what git wrote names his files and branches: the log has its length only
        Ok(Ok(out)) => Err(Ran::Failed(out.stderr.len())),
        Ok(Err(e)) if e.kind() == std::io::ErrorKind::NotFound => Err(Ran::NoGit),
        Ok(Err(_)) | Err(_) => Err(Ran::Failed(0)),
    }
}

/// Why a run of git did not end well.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ran {
    NoGit,
    Failed(usize),
}

fn os(s: &str) -> &OsStr {
    OsStr::new(s)
}

// ---- leaving ----

/// The work in the folder a session works in, packed: what is said of it, and the bundle's bytes when there is
/// one. Nothing of his is changed: a reference made for the bundle and the index made for the commit are taken
/// away again however it ends.
pub(super) async fn pack(app: &Arc<App>, cwd: &str, ticket: &str) -> Result<(Workspace, Option<Vec<u8>>), NoWorkspace> {
    let cwd = Path::new(cwd);
    let no = |r: Ran| match r {
        Ran::NoGit => NoWorkspace::NoGit,
        Ran::Failed(_) => NoWorkspace::Failed,
    };
    let top = match git_in(app, cwd, &[os("rev-parse"), os("--show-toplevel")], &[]).await {
        Ok(top) if !top.is_empty() => PathBuf::from(top),
        Ok(_) | Err(Ran::Failed(_)) => return Err(NoWorkspace::NotGit),
        Err(Ran::NoGit) => return Err(NoWorkspace::NoGit),
    };
    let head = git_in(app, &top, &[os("rev-parse"), os("--verify"), os("HEAD^{commit}")], &[]).await.map_err(no)?;
    if !commit_fits(&head) {
        return Err(NoWorkspace::Failed);
    }
    let branch = git_in(app, &top, &[os("symbolic-ref"), os("-q"), os("--short"), os("HEAD")], &[]).await.ok().filter(|b| branch_fits(b));
    let remote = git_in(app, &top, &[os("remote"), os("get-url"), os("origin")], &[]).await.ok().filter(|r| !r.is_empty());
    let index = std::env::temp_dir().join(format!("airband-move-{ticket}.index"));
    let worked = worked_commit(app, &top, &head, &index).await;
    airband_io::files::remove(&index).ok();
    let worked = worked.map_err(no)?;
    let reference = format!("refs/airband/move/{ticket}");
    git_in(app, &top, &[os("update-ref"), os(&reference), os(&worked)], &[]).await.map_err(no)?;
    let file = std::env::temp_dir().join(format!("airband-move-{ticket}.bundle"));
    // only what his remotes do not have: the copy it goes to fetches the rest from there. Git refuses to make
    // a bundle with nothing in it, which is when they have it all already
    let bundled = git_in(app, &top, &[os("bundle"), os("create"), file.as_os_str(), os(&reference), os("--not"), os("--remotes")], &[]).await;
    git_in(app, &top, &[os("update-ref"), os("-d"), os(&reference)], &[]).await.ok();
    let bytes = match bundled {
        Ok(_) => {
            let read = airband_io::files::read_bytes(&file);
            airband_io::files::remove(&file).ok();
            Some(read.ok().flatten().ok_or(NoWorkspace::Failed)?)
        }
        Err(Ran::NoGit) => return Err(NoWorkspace::NoGit),
        Err(Ran::Failed(_)) => {
            airband_io::files::remove(&file).ok();
            // with no remote at all, a bundle with nothing in it is not why it failed
            if remote.is_none() {
                return Err(NoWorkspace::Failed);
            }
            None
        }
    };
    let bundle = bytes.as_deref().map(|b| Packed::of(BUNDLE, b));
    Ok((Workspace { remote, branch, head, worked, bundle }, bytes))
}

/// What the bundle is called among a move's files: no tool's session has a file of this name.
pub(super) const BUNDLE: &str = "airband-work.bundle";

/// The commit of the folder as it is now: `head` with every change and every new file git does not ignore,
/// written through an index of its own (`GIT_INDEX_FILE`). `head` itself when nothing has changed.
async fn worked_commit(app: &Arc<App>, top: &Path, head: &str, index: &Path) -> Result<String, Ran> {
    let set: &[(&str, &OsStr)] = &[("GIT_INDEX_FILE", index.as_os_str())];
    git_in(app, top, &[os("read-tree"), os(head)], set).await?;
    git_in(app, top, &[os("add"), os("-A"), os("--"), os(".")], set).await?;
    let tree = git_in(app, top, &[os("write-tree")], set).await?;
    let was = git_in(app, top, &[os("rev-parse"), os(&format!("{head}^{{tree}}"))], &[]).await?;
    if tree == was {
        return Ok(head.to_string());
    }
    let who: &[(&str, &OsStr)] = &[("GIT_AUTHOR_NAME", os(WHO)), ("GIT_AUTHOR_EMAIL", os("airband@localhost")), ("GIT_COMMITTER_NAME", os(WHO)), ("GIT_COMMITTER_EMAIL", os("airband@localhost"))];
    let worked = git_in(app, top, &[os("commit-tree"), os(&tree), os("-p"), os(head), os("-m"), os("Work not yet committed, moved by airband")], who).await?;
    if commit_fits(&worked) { Ok(worked) } else { Err(Ran::Failed(0)) }
}

// ---- arriving ----

/// Where its work was put, and what he is told of it.
pub(super) struct Put {
    /// The top folder of the copy it was checked out in.
    pub(super) top: PathBuf,
    pub(super) said: String,
}

/// Bring the work into the copy of its project at `top`: its commits, from the bundle and from his remote, then
/// checked out where nothing of his is in the way, with what was not yet committed left uncommitted.
pub(super) async fn put(app: &Arc<App>, top: &Path, w: &Workspace, bundle: Option<&[u8]>, ticket: &str, from: &str) -> Result<Put, String> {
    let shown = app.read().disk.shown(top);
    let failed = |what: &str| format!("Git couldn't {what} in {shown}, so it stayed on {from}.");
    // what his remotes have: a bundle leaves that out
    git_in(app, top, &[os("fetch"), os("--quiet"), os("origin")], &[]).await.ok();
    let reference = format!("refs/airband/moved/{ticket}");
    if let Some(bytes) = bundle {
        let file = std::env::temp_dir().join(format!("airband-moved-{ticket}.bundle"));
        airband_io::files::write_private(&file, bytes).map_err(|_| failed("take its work"))?;
        let verified = git_in(app, top, &[os("bundle"), os("verify"), os("-q"), file.as_os_str()], &[]).await;
        let fetched = match verified {
            Ok(_) => git_in(app, top, &[os("fetch"), os("--quiet"), file.as_os_str(), os(&format!("+refs/airband/move/{ticket}:{reference}"))], &[]).await,
            Err(e) => Err(e),
        };
        airband_io::files::remove(&file).ok();
        if fetched.is_err() {
            return Err(format!("The copy in {shown} is missing commits its work needs. Push them on {from}, then ask again."));
        }
    }
    let (head, worked) = (format!("{}^{{commit}}", w.head), format!("{}^{{commit}}", w.worked));
    let has_head = git_in(app, top, &[os("cat-file"), os("-e"), os(&head)], &[]).await.is_ok();
    let has_worked = git_in(app, top, &[os("cat-file"), os("-e"), os(&worked)], &[]).await.is_ok();
    if !has_head || !has_worked {
        git_in(app, top, &[os("update-ref"), os("-d"), os(&reference)], &[]).await.ok();
        return Err(format!("The copy in {shown} doesn't have its commits. Push them on {from}, then ask again."));
    }
    let put = check_out(app, top, w, from).await;
    git_in(app, top, &[os("update-ref"), os("-d"), os(&reference)], &[]).await.ok();
    put.map_err(|what| failed(&what))
}

async fn check_out(app: &Arc<App>, top: &Path, w: &Workspace, from: &str) -> Result<Put, String> {
    let clean = git_in(app, top, &[os("status"), os("--porcelain")], &[]).await.map_err(|_| "read its status".to_string())?.is_empty();
    let on = git_in(app, top, &[os("symbolic-ref"), os("-q"), os("--short"), os("HEAD")], &[]).await.ok();
    let behind = git_in(app, top, &[os("merge-base"), os("--is-ancestor"), os("HEAD"), os(&w.head)], &[]).await.is_ok();
    let changes = w.worked != w.head;
    let with = if changes { ", with the changes it hadn't committed" } else { "" };
    // in his own copy only when that loses nothing: it is clean, on the same branch, and moves forward
    if clean && w.branch.is_some() && on == w.branch && behind {
        git_in(app, top, &[os("merge"), os("--ff-only"), os("--quiet"), os(&w.head)], &[]).await.map_err(|_| "move its branch forward".to_string())?;
        unfinished(app, top, w).await?;
        let shown = app.read().disk.shown(top);
        return Ok(Put { top: top.to_path_buf(), said: format!("Its branch {} is checked out in {shown}{with}.", w.branch.as_deref().unwrap_or_default()) });
    }
    let (at, branch) = worktree_place(app, top, w).await;
    let mut args: Vec<OsString> = vec!["worktree".into(), "add".into(), "--quiet".into()];
    match &branch {
        Some(b) => args.extend(["-b".into(), b.into()]),
        None => args.push("--detach".into()),
    }
    args.extend([at.clone().into_os_string(), w.head.clone().into()]);
    let args: Vec<&OsStr> = args.iter().map(OsString::as_os_str).collect();
    git_in(app, top, &args, &[]).await.map_err(|_| "make a worktree for it".to_string())?;
    unfinished(app, &at, w).await?;
    let (shown, mine) = {
        let inner = app.read();
        (inner.disk.shown(&at), inner.disk.shown(top))
    };
    let why = if clean { "is on another branch" } else { "has changes of its own" };
    let named = branch.map(|b| format!(" on {b}")).unwrap_or_default();
    Ok(Put { top: at, said: format!("Its work from {from} is in a new worktree, {shown}{named}{with}: {mine} {why}.") })
}

/// What was not yet committed, put in the folder as changes not committed: the folder goes from `head` to
/// `worked` (`read-tree -m -u`), and the index back to `head`.
async fn unfinished(app: &Arc<App>, at: &Path, w: &Workspace) -> Result<(), String> {
    if w.worked == w.head {
        return Ok(());
    }
    git_in(app, at, &[os("read-tree"), os("-m"), os("-u"), os("HEAD"), os(&w.worked)], &[]).await.map_err(|_| "put back its unfinished changes".to_string())?;
    git_in(app, at, &[os("reset"), os("-q")], &[]).await.map_err(|_| "put back its unfinished changes".to_string())?;
    Ok(())
}

/// Where a new worktree for it goes: beside the copy, named for the copy and its branch, at a name nothing has;
/// and the branch it is made on: its own when this copy has none of that name, else that name with `-moved`.
async fn worktree_place(app: &Arc<App>, top: &Path, w: &Workspace) -> (PathBuf, Option<String>) {
    let name = top.file_name().and_then(|n| n.to_str()).unwrap_or("work").to_string();
    let tail: String = w.branch.as_deref().unwrap_or("moved").chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '-' }).collect();
    let base = top.parent().unwrap_or(top).join(format!("{name}-{tail}"));
    let at = (1..100).map(|n| if n == 1 { base.clone() } else { airband_io::files::beside(&base, &format!("-{n}")) }).find(|p| airband_io::files::metadata(p).is_err()).unwrap_or(base);
    let Some(branch) = w.branch.clone() else { return (at, None) };
    let mut tried = branch.clone();
    for n in 1..100 {
        if git_in(app, top, &[os("show-ref"), os("--verify"), os("-q"), os(&format!("refs/heads/{tried}"))], &[]).await.is_err() {
            return (at, Some(tried));
        }
        tried = if n == 1 { format!("{branch}-moved") } else { format!("{branch}-moved-{n}") };
    }
    (at, None)
}

/// The top folder of the git project a folder is in, by the `.git` in it or above it; nothing when it is in none.
pub(super) fn top_of(folder: &Path) -> Option<PathBuf> {
    folder.ancestors().find(|d| airband_io::files::metadata(&d.join(".git")).is_ok()).map(Path::to_path_buf)
}

/// Where `folder` is below `top`, `/` between names; empty at the top.
pub(super) fn within(top: &Path, folder: &Path) -> Option<String> {
    let rest = folder.strip_prefix(top).ok()?;
    let parts: Option<Vec<&str>> = rest.components().map(|c| c.as_os_str().to_str()).collect();
    Some(parts?.join("/"))
}
