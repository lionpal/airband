//! A new project for a new agent he asked for: a repo cloned into the projects folder, or a folder of the name
//! he gave made there (`crate::projects`). The tower makes it, as his user with his own git sign-ins, and the
//! agent is then started inside it, where its tool's settings for that folder apply.
//!
//! What he named (a repo's address, a project's name) is his: none of it is written in the log.
use super::*;
use std::path::{Path, PathBuf};

/// How long a clone is given before it is stopped.
const CLONE_WITHIN: Duration = Duration::from_secs(300);
/// How long the projects folder is given to be made and written in: a disk that hangs (a network one) is told
/// to him, not waited on.
const READY_WITHIN: Duration = Duration::from_secs(5);

/// What he is told when git is not there to clone with.
const NO_GIT: &str = "Git isn't installed on this computer. Install it, then ask again.";

/// A repo as the routing model heard it named, made into what git is given and the folder it is cloned to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Repo {
    pub(super) url: String,
    pub(super) name: String,
}

/// The repo an address names: a whole address git takes (`https://…`, `ssh://…`, `file://…`, `git@host:owner/name`),
/// one written without its scheme (`github.com/owner/name`), or GitHub's own `owner/name`. Its folder is called
/// as the repo is, without `.git`. Nothing when it names none.
pub(super) fn repo(named: &str) -> Option<Repo> {
    let named = named.trim().trim_end_matches('/');
    let scp = |s: &str| s.split_once(':').filter(|(host, _)| host.contains('@') && !host.contains('/')).map(|(_, path)| path.to_string());
    let (url, path) = if let Some((_, rest)) = named.split_once("://") {
        (named.to_string(), rest.split_once('/').map(|(_, p)| p.to_string()).unwrap_or_default())
    } else if let Some(path) = scp(named) {
        (named.to_string(), path)
    } else {
        let parts: Vec<&str> = named.split('/').collect();
        match parts.as_slice() {
            [owner, name] if !owner.is_empty() && !name.is_empty() && !owner.contains('.') => (format!("https://github.com/{owner}/{name}"), name.to_string()),
            [host, _, _, ..] if host.contains('.') && !host.contains(char::is_whitespace) => (format!("https://{named}"), named.split_once('/').map(|(_, p)| p.to_string()).unwrap_or_default()),
            _ => return None,
        }
    };
    let last = path.rsplit('/').next().unwrap_or_default();
    let name = last.strip_suffix(".git").unwrap_or(last);
    let fits = !name.is_empty() && !name.starts_with('.') && name.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c));
    (fits && !url.contains(char::is_whitespace)).then(|| Repo { url, name: name.to_string() })
}

/// One repo's address however it is written: without its scheme, the user before its host, `.git` or a
/// trailing slash, and with `host:path` written `host/path`. Two addresses of one repo come out the same.
fn same_repo(address: &str) -> String {
    let a = address.trim().trim_end_matches('/');
    let a = a.strip_suffix(".git").unwrap_or(a);
    let (a, scp) = match a.split_once("://") {
        Some((_, rest)) => (rest.to_string(), false),
        None => (a.to_string(), true),
    };
    let a = match a.split_once('@') {
        Some((user, rest)) if !user.contains('/') => rest.to_string(),
        _ => a,
    };
    let a = if scp { a.replacen(':', "/", 1) } else { a };
    a.to_lowercase()
}

/// The projects folder, made and written in, once the tower can: else what he is told of why not.
pub(super) async fn projects_ready(app: &Arc<App>) -> Result<PathBuf, String> {
    let at = crate::projects::folder(&app.cfg());
    let shown = app.read().disk.shown(&at);
    let tried = { let at = at.clone(); tokio::task::spawn_blocking(move || crate::projects::usable(&at)) };
    match tokio::time::timeout(READY_WITHIN, tried).await {
        Ok(Ok(Ok(()))) => Ok(at),
        Ok(Ok(Err(why))) => {
            log(format!("the projects folder cannot be used ({why:?})"));
            Err(why.words(&shown))
        }
        Ok(Err(_)) => Err(crate::projects::Unusable::Other.words(&shown)),
        Err(_) => {
            log("the projects folder did not open in time");
            Err(format!("{shown} didn't open within five seconds. Check its disk, then try again."))
        }
    }
}

/// The git program: the one on the tower's PATH. A test can name another (`tests_git`).
pub(super) fn git_program() -> PathBuf {
    #[cfg(test)]
    if let Some(other) = tests_git::GIT.with(|g| g.borrow().clone()) {
        return other;
    }
    PathBuf::from("git")
}

#[cfg(test)]
pub(super) mod tests_git {
    thread_local!(pub(super) static GIT: std::cell::RefCell<Option<std::path::PathBuf>> = const { std::cell::RefCell::new(None) });
}

/// A run of git, as his user, that never stops to ask him anything: no password prompt from git or its
/// credential manager, and ssh in batch mode with his own ssh command kept. A repo it cannot sign in to fails
/// at once.
pub(in crate::tower) fn git(args: &[&std::ffi::OsStr], ssh: &str) -> edges::procs::Run {
    let mut run = edges::procs::Run::of(git_program(), args.iter().copied());
    run.set = vec![("GIT_TERMINAL_PROMPT".into(), "0".into()), ("GCM_INTERACTIVE".into(), "never".into()), ("GIT_SSH_COMMAND".into(), format!("{ssh} -o BatchMode=yes"))];
    run.ends_with_job = true;
    run
}

/// The ssh command git would use: his own `GIT_SSH_COMMAND`, else the one his git settings name, else `ssh`.
pub(in crate::tower) async fn his_ssh(app: &Arc<App>) -> Result<String, String> {
    if let Some(own) = std::env::var("GIT_SSH_COMMAND").ok().filter(|s| !s.trim().is_empty()) {
        return Ok(own);
    }
    let mut run = edges::procs::Run::of(git_program(), ["config", "--get", "core.sshCommand"]);
    run.reads_out = true;
    match app.procs.run(run).await {
        Ok(out) => Ok(Some(String::from_utf8_lossy(&out.stdout).trim().to_string()).filter(|s| out.status.success() && !s.is_empty()).unwrap_or_else(|| "ssh".into())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Err(NO_GIT.into()),
        Err(_) => Ok("ssh".into()),
    }
}

/// The address the clone in this folder came from, when it is a clone.
async fn cloned_from(app: &Arc<App>, folder: &Path) -> Option<String> {
    if airband_io::files::metadata(&folder.join(".git")).is_err() {
        return None;
    }
    let mut run = edges::procs::Run::of(git_program(), [std::ffi::OsStr::new("-C"), folder.as_os_str(), "remote".as_ref(), "get-url".as_ref(), "origin".as_ref()]);
    run.reads_out = true;
    let out = app.procs.run(run).await.ok().filter(|o| o.status.success())?;
    Some(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// Clone the repo he named into the projects folder, or find the clone of it already there, and make it a
/// team. Its place, for the agent to start in; else, in one sentence, why nothing was cloned. Nothing is left
/// of a clone that did not finish.
pub(super) async fn cloned(app: &Arc<App>, named: &str) -> Result<Place, String> {
    let Some(repo) = repo(named) else { return Err("That doesn't look like a repo address. Say it like github.com/owner/name.".into()) };
    let projects = projects_ready(app).await?;
    let to = projects.join(&repo.name);
    let shown = app.read().disk.shown(&to);
    if airband_io::files::metadata(&to).is_ok() {
        // the same repo cloned before is used again; anything else there is his, and left alone
        return match cloned_from(app, &to).await {
            Some(from) if same_repo(&from) == same_repo(&repo.url) => {
                log("a repo already cloned in the projects folder is used again");
                placed(app, &to)
            }
            _ => Err(format!("{shown} already holds something else. Move it, then ask again.")),
        };
    }
    let ssh = his_ssh(app).await?;
    let run = git(&["clone".as_ref(), "--quiet".as_ref(), "--".as_ref(), repo.url.as_ref(), to.as_os_str()], &ssh);
    let ran = tokio::time::timeout(CLONE_WITHIN, app.procs.run(run)).await;
    let failed = match ran {
        Ok(Ok(out)) if out.status.success() => None,
        // what git wrote names the address: the log has its length only
        Ok(Ok(out)) => Some((format!("a clone into the projects folder failed: git ended with {} after writing {} bytes of errors", out.status, out.stderr.len()), format!("I couldn't clone {}. Check the address, and that this computer can sign in to it.", repo.name))),
        Ok(Err(e)) if e.kind() == std::io::ErrorKind::NotFound => Some(("git is not installed".into(), NO_GIT.into())),
        Ok(Err(e)) => Some((format!("git did not start ({:?})", e.kind()), format!("I couldn't clone {}: git didn't start.", repo.name))),
        Err(_) => Some(("a clone into the projects folder did not finish in time, and was stopped".into(), format!("Cloning {} took over five minutes, so I stopped it.", repo.name))),
    };
    if let Some((logged, said)) = failed {
        log(logged);
        // what git left of it, so asking again starts clean
        if let Err(e) = airband_io::files::remove_folder(&to) {
            log(format!("what was left of a clone could not be taken away ({:?})", e.kind()));
        }
        return Err(said);
    }
    log("a repo was cloned into the projects folder");
    placed(app, &to)
}

/// Make a folder of this name in the projects folder, or find it there, and the team that works in it.
pub(super) async fn made(app: &Arc<App>, name: &str) -> Result<Place, String> {
    let projects = projects_ready(app).await?;
    let (_, called, folder) = walk::team_for(app, &airband_core::radio::NewProject { name: name.to_string(), folder: projects.display().to_string(), make: true, tool: None, settings: Default::default(), account: None })?;
    Ok(Place { name: called, folder: folder.display().to_string() })
}

/// The team for a folder in the projects folder, named as the folder is.
fn placed(app: &Arc<App>, folder: &Path) -> Result<Place, String> {
    let at = folder.display().to_string();
    let mut inner = app.change();
    let team = inner.folder_team(&at).ok_or("That folder has no name a team can have. Rename it, then ask again.")?;
    let name = inner.team_name(&team).unwrap_or_default().to_string();
    Ok(Place { name, folder: at })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_repo_is_read_from_any_way_its_address_is_written() {
        let r = |s: &str| repo(s).map(|r| (r.url, r.name));
        assert_eq!(r("github.com/you/app"), Some(("https://github.com/you/app".into(), "app".into())));
        assert_eq!(r("you/app"), Some(("https://github.com/you/app".into(), "app".into())));
        assert_eq!(r("https://github.com/you/app.git/"), Some(("https://github.com/you/app.git".into(), "app".into())));
        assert_eq!(r("git@github.com:you/app.git"), Some(("git@github.com:you/app.git".into(), "app".into())));
        assert_eq!(r("file:///tmp/x/shop.git"), Some(("file:///tmp/x/shop.git".into(), "shop".into())));
        assert_eq!(r("ssh://git@host:22/team/shop"), Some(("ssh://git@host:22/team/shop".into(), "shop".into())));
        for none in ["", "app", "the shop", "github.com/you/.hidden", "https://host/a/b c"] {
            assert_eq!(repo(none), None, "{none}");
        }
        assert_eq!(same_repo("git@github.com:You/App.git"), same_repo("https://github.com/you/app/"));
        assert_ne!(same_repo("https://github.com/you/app"), same_repo("https://github.com/you/other"));
    }

    /// A throwaway home for this test, and a tower in it whose launcher writes the folder it was started in to
    /// `started`, with `reads` answering for the routing model when given.
    #[cfg(unix)]
    struct Here {
        home: PathBuf,
        started: PathBuf,
        app: Arc<App>,
    }

    #[cfg(unix)]
    fn here(name: &str, reads: Option<&str>) -> Here {
        let home = std::env::temp_dir().join(format!("airband-newproj-{name}-{}", config::random_hex(4)));
        airband_io::files::make_folder(&home).unwrap();
        let home = airband_io::files::real_path(&home).unwrap();
        config::tests_home::set(home.clone());
        let started = home.join("started");
        let mut settings = serde_json::json!({ "launcher": "mine", "launchers": {
            "mine": { "harness": "his-own-tool", "argv": ["sh", "-c", "pwd > \"$1\"", "sh", started.display().to_string()] },
        } });
        if let Some(answer) = reads {
            settings["summarizer"] = serde_json::json!({ "kind": "command", "offer": "own", "argv": ["sh", "-c", format!("cat >/dev/null; echo '{answer}'")] });
        }
        let app = crate::tower::http::tests::app_with(name, settings);
        Here { home, started, app }
    }

    /// A repo of one commit, served from a bare copy at `<home>/remote/<name>.git`: its address as git takes it.
    #[cfg(unix)]
    fn remote(home: &Path, name: &str) -> String {
        let work = home.join("remote-work").join(name);
        let bare = home.join("remote").join(format!("{name}.git"));
        airband_io::files::make_folder(&work).unwrap();
        let git = |args: &[&str], at: &Path| {
            let ok = std::process::Command::new("git").args(["-c", "user.name=t", "-c", "user.email=t@t", "-c", "init.defaultBranch=main"]).args(args).current_dir(at).output().unwrap();
            assert!(ok.status.success(), "{args:?}: {}", String::from_utf8_lossy(&ok.stderr));
        };
        git(&["init", "-q"], &work);
        airband_io::files::write_atomic(&work.join("README"), b"hello").unwrap();
        git(&["add", "README"], &work);
        git(&["commit", "-q", "-m", "first"], &work);
        git(&["clone", "-q", "--bare", work.to_str().unwrap(), bare.to_str().unwrap()], home);
        format!("file://{}", bare.display())
    }

    #[cfg(unix)]
    fn started_in(h: &Here) -> Option<PathBuf> {
        airband_io::files::read_text(&h.started).unwrap().map(|t| PathBuf::from(t.trim()))
    }

    #[cfg(unix)]
    fn launched(reply: &Reply) -> bool {
        matches!(reply.effect.as_deref(), Some(Effect::Launching(_)))
    }

    #[cfg(unix)]
    #[tokio::test(flavor = "current_thread")]
    async fn a_repo_he_names_is_cloned_into_the_projects_folder_and_the_agent_starts_inside_it_and_nothing_of_it_is_logged() {
        let h = here("clone", None);
        let url = remote(&h.home, "orchard");
        crate::tower::logged::take();
        let idea = Idea { repo: Some(url.clone()), task: "fix the secret sign-in".into(), ..Idea::default() };
        let reply = route::start_for_tests(&h.app, idea.clone(), &[]).await;
        assert!(launched(&reply), "{}", reply.say);
        let clone = h.home.join("airband").join("orchard");
        assert!(clone.join("README").is_file(), "cloned into the projects folder, made for it");
        assert_eq!(started_in(&h), Some(clone.clone()), "the agent starts inside the clone");
        let team = h.app.read().team_at(&clone.display().to_string()).expect("a team works in the clone");
        assert_eq!(h.app.read().team_name(&team), Some("orchard"));
        // asked again: the clone there is used, not cloned over
        airband_io::files::write_atomic(&clone.join("mine"), b"his work").unwrap();
        airband_io::files::remove(&h.started).unwrap();
        let again = route::start_for_tests(&h.app, idea, &[]).await;
        assert!(launched(&again), "{}", again.say);
        assert!(clone.join("mine").is_file() && started_in(&h) == Some(clone));
        let lines = crate::tower::logged::take();
        // other tests log, and take what is logged, at the same time: what is looked for is only what this one would
        // have said (its throwaway home is in the repo's address and the clone's, and its names and task are its own)
        let home = h.home.to_string_lossy().to_string();
        assert!(lines.iter().all(|l| !l.contains("orchard") && !l.contains(&url) && !l.contains(&home) && !l.contains("secret sign-in")), "{lines:?}");
    }

    #[cfg(unix)]
    #[tokio::test(flavor = "current_thread")]
    async fn clone_github_and_fix_the_sign_in_said_with_nothing_running_and_no_folders_clones_and_starts_with_that_task() {
        // the routing model's typed answer for "clone <repo> and fix the sign-in": the repo, and the task after "and"
        let h0 = here("said-clone-setup", None);
        let url = remote(&h0.home, "app");
        let answer = format!(r#"{{"to":[],"all":false,"sure":true,"new":{{"tool":null,"tool_said":null,"project":null,"project_said":null,"model":[],"model_said":null,"effort":[],"effort_said":null,"task":"fix the sign-in","repo":"{url}","name":null}}}}"#);
        let h = here("said-clone", Some(&answer));
        // the task reaches the agent: the launcher writes it beside where it started
        h.app.settings.change(|cfg| {
            cfg.launchers.get_mut("mine").unwrap().argv = vec!["sh".into(), "-c".into(), "pwd > \"$1\"; printf %s \"$2\" > \"$1.task\"".into(), "sh".into(), h.started.display().to_string(), "{task}".into()];
        }).unwrap();
        let said = airband_core::radio::Utterance { text: "clone it and fix the sign-in".into(), id: "u1".into(), ..Default::default() };
        let reply = route::on_utterance(&h.app, "radio", "clone it and fix the sign-in", &said).await;
        assert!(launched(&reply), "{}", reply.say);
        assert_eq!(started_in(&h), Some(h.home.join("airband").join("app")));
        assert_eq!(airband_io::files::read_text(&airband_io::files::beside(&h.started, ".task")).unwrap().as_deref(), Some("fix the sign-in"));
    }

    #[cfg(unix)]
    #[tokio::test(flavor = "current_thread")]
    async fn a_clone_that_fails_says_why_in_a_sentence_leaves_nothing_and_starts_nothing() {
        let h = here("clone-fails", None);
        let start = |repo: &str| route::start_for_tests(&h.app, Idea { repo: Some(repo.into()), task: "fix it".into(), ..Idea::default() }, &[]);
        crate::tower::logged::take();
        // nothing at that address
        let missing = start(&format!("file://{}/nowhere/ghost.git", h.home.display())).await;
        assert_eq!(missing.say, "I couldn't clone ghost. Check the address, and that this computer can sign in to it.");
        // somewhere it cannot sign in: it fails at once, never waiting on a password
        let began = std::time::Instant::now();
        let locked = start("ssh://git@127.0.0.1:1/team/locked.git").await;
        assert_eq!(locked.say, "I couldn't clone locked. Check the address, and that this computer can sign in to it.");
        assert!(began.elapsed() < Duration::from_secs(60));
        assert!(!h.home.join("airband").join("ghost").exists() && !h.home.join("airband").join("locked").exists(), "nothing left of either");
        assert_eq!(started_in(&h), None);
        assert!(missing.effect.is_none() && !launched(&locked));
        // something of his already where it would go
        airband_io::files::make_folder(&h.home.join("airband").join("orchard")).unwrap();
        let url = remote(&h.home, "orchard");
        assert_eq!(start(&url).await.say, "~/airband/orchard already holds something else. Move it, then ask again.");
        // no git here
        tests_git::GIT.with(|g| *g.borrow_mut() = Some(h.home.join("no-such-git")));
        let other = remote(&h.home, "pear");
        assert_eq!(start(&other).await.say, NO_GIT);
        tests_git::GIT.with(|g| *g.borrow_mut() = None);
        assert_eq!(start("not a repo").await.say, "That doesn't look like a repo address. Say it like github.com/owner/name.");
        let lines = crate::tower::logged::take();
        // other tests log at the same time: what is looked for is only what this one said (its throwaway home is
        // in every address it gave, and its names)
        let home = h.home.to_string_lossy().to_string();
        assert!(lines.iter().all(|l| !l.contains(&home) && !l.contains("ghost") && !l.contains("orchard")), "{lines:?}");
        assert_eq!(started_in(&h), None);
    }

    #[cfg(unix)]
    #[tokio::test(flavor = "current_thread")]
    async fn a_projects_folder_the_tower_cannot_write_in_is_told_and_nothing_is_cloned_or_started() {
        use std::os::unix::fs::PermissionsExt;
        if unsafe { libc::geteuid() } == 0 {
            return;
        }
        let h = here("projects-shut", None);
        let shut = h.home.join("shut");
        airband_io::files::make_folder(&shut).unwrap();
        std::fs::set_permissions(&shut, std::fs::Permissions::from_mode(0o555)).unwrap();
        h.app.settings.change(|cfg| { cfg.projects_folder = Some(shut.join("projects").display().to_string()); }).unwrap();
        let url = remote(&h.home, "orchard");
        let reply = route::start_for_tests(&h.app, Idea { repo: Some(url), task: "fix it".into(), ..Idea::default() }, &[]).await;
        let named = route::start_for_tests(&h.app, Idea { name: Some("garden".into()), task: "fix it".into(), ..Idea::default() }, &[]).await;
        std::fs::set_permissions(&shut, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(reply.say, "airband can't write in ~/shut/projects. Pick a folder you own, such as ~/airband.");
        assert_eq!(named.say, reply.say);
        assert_eq!(started_in(&h), None);
        // a disk that is not there now: it worked before, and he is told
        h.app.settings.change(|cfg| { cfg.projects_folder = Some(if cfg!(target_os = "macos") { "/Volumes/airband-no-such-disk-7f3a/p".into() } else { "/mnt/airband-no-such-disk-7f3a/p".into() }); }).unwrap();
        let gone = route::start_for_tests(&h.app, Idea { name: Some("garden".into()), task: "fix it".into(), ..Idea::default() }, &[]).await;
        assert!(gone.say.ends_with("isn't there now. Plug its disk back in, or pick another folder, such as ~/airband."), "{}", gone.say);
        assert_eq!(started_in(&h), None);
    }

    #[cfg(unix)]
    #[tokio::test(flavor = "current_thread")]
    async fn with_no_folder_known_a_named_project_is_made_in_the_projects_folder_and_with_no_name_he_is_asked_for_one() {
        let h = here("named", None);
        let reply = route::start_for_tests(&h.app, Idea { name: Some("garden".into()), task: "plant it".into(), ..Idea::default() }, &[]).await;
        assert!(launched(&reply), "{}", reply.say);
        assert_eq!(started_in(&h), Some(h.home.join("airband").join("garden")));
        // nothing named and nowhere to start: he is asked, and the idea waits for his answer
        let asked = route::start_for_tests(&h.app, Idea { task: "plant it".into(), ..Idea::default() }, &[]).await;
        assert_eq!((asked.say.as_str(), asked.listen), ("What should I call the new project?", true));
        let question = asked.question.expect("a question he can answer");
        assert_eq!(h.app.change().call("radio").unnamed_for(Some(question.as_str())).map(|u| u.idea.task), Some("plant it".into()));
    }

    #[cfg(unix)]
    #[tokio::test(flavor = "current_thread")]
    async fn his_answer_to_what_the_new_project_is_called_makes_it_and_starts_the_agent_there() {
        let h = here("answered-name", Some(r#"{"name":"herb-garden"}"#));
        let asked = route::start_for_tests(&h.app, Idea { task: "plant it".into(), ..Idea::default() }, &[]).await;
        let question = asked.question.expect("asked what to call it");
        let said = airband_core::radio::Utterance { text: "call it herb garden".into(), id: "u2".into(), answers: Some(question.clone()), ..Default::default() };
        let reply = route::on_utterance(&h.app, "radio", "call it herb garden", &said).await;
        assert!(launched(&reply), "{}", reply.say);
        assert_eq!(started_in(&h), Some(h.home.join("airband").join("herb-garden")));
        assert!(h.app.change().call("radio").unnamed_for(Some(question.as_str())).is_none(), "settled");
    }
}
