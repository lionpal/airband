//! Starting an agent the tower runs: its holder started apart from the tower, waited for until the agent is
//! there, and started again when it has gone.
use super::*;

/// An agent that is there: what its tool calls its session, and what it said a session can be set to.
pub(super) struct Started {
    pub(super) pid: Option<u32>,
    pub(super) session: Option<String>,
    pub(super) offers: airband_core::tools::Offers,
}

/// Remember what one of a launcher's agents said it can be set to as it opened, when it is the agent that says:
/// the models and efforts it named are added to those known, and none is let go. What it is on now is not taken
/// for what a new one opens with: a chat started on a model, or carried on from one, says that model. What a
/// new one opens with, and the whole list, are what the launcher says when asked with none running ([`ask_menu`]).
pub(super) fn learn(app: &App, inner: &mut Inner, launcher: &str, offers: airband_core::tools::Offers) {
    if app.cfg().launchers.get(launcher).is_some_and(config::Launcher::says_its_settings) {
        let known = inner.menus.entry(launcher.to_string()).or_default();
        for (have, said) in [(&mut known.models, offers.models), (&mut known.efforts, offers.efforts)] {
            for choice in said {
                if !have.iter().any(|h| h.id == choice.id) {
                    have.push(choice);
                }
            }
        }
        for (category, said) in offers.other {
            let have = known.other.entry(category).or_default();
            for choice in said {
                if !have.iter().any(|h| h.id == choice.id) {
                    have.push(choice);
                }
            }
        }
    }
}

/// Remember what a launcher said a new agent can be set to when asked with none running ([`ask_menu`]): all of it,
/// in place of what was known.
pub(super) fn learn_asked(app: &App, inner: &mut Inner, launcher: &str, offers: airband_core::tools::Offers) {
    if app.cfg().launchers.get(launcher).is_some_and(config::Launcher::says_its_settings) {
        inner.menus.insert(launcher.to_string(), offers);
    }
}

/// The variables a held program is given for the programs installed on this computer ([`config::Held::Acp`]'s
/// `installed`): each set to where its program is, and left out where it is not found.
pub(super) fn installed_here(installed: &std::collections::BTreeMap<String, String>) -> Vec<(String, String)> {
    let path = crate::programs::own_path();
    installed.iter().filter_map(|(var, program)| crate::programs::found(program, &path).map(|at| (var.clone(), at.display().to_string()))).collect()
}

/// Ask a launcher whose agents say their own settings what a new one can be set to, with none of its agents
/// running: its program opens a session in an empty folder of airband's own, says what it lists, and ends
/// (`airband hold --menu`). What it says is kept in place of what was known ([`learn_asked`]). Nothing for any
/// other launcher.
pub(in crate::tower) async fn ask_menu(app: &Arc<App>, name: &str) -> Result<(), String> {
    let launcher = app.cfg().launchers.get(name).cloned().ok_or_else(|| format!("no launcher called {name} is configured"))?;
    let Some(config::Held::Acp { program, installed, .. }) = &launcher.held else { return Ok(()) };
    let me = std::env::current_exe().map_err(|e| e.to_string())?;
    let folder = crate::config::dir().join("menu");
    airband_io::files::make_folder(&folder).map_err(|e| e.to_string())?;
    let mut run = edges::procs::Run { program: me, ..Default::default() };
    run.set.extend(crate::adapters::own_env(&launcher.harness));
    run.set.extend(installed_here(installed));
    run.arg("hold").arg("--menu").arg("--cwd").arg(&folder).arg("--id").arg("menu").arg("--harness").arg(&launcher.harness).arg("--by").arg("acp").arg("--");
    for a in program {
        run.arg(a);
    }
    run.unset = vec![crate::vars::HELD_ID.into(), crate::vars::HELD.into()];
    (run.folder, run.reads_out, run.ends_with_job) = (Some(folder), true, true);
    let out = tokio::time::timeout(STARTS_WITHIN, app.procs.run(run)).await.map_err(|_| "it did not answer in time".to_string())?.map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).lines().last().unwrap_or("it ended without saying").to_string());
    }
    let menu: crate::hold::Menu = String::from_utf8_lossy(&out.stdout).lines().rev().find_map(|l| serde_json::from_str(l).ok()).ok_or("it said nothing that reads")?;
    learn_asked(app, &mut app.change(), name, menu.offers);
    Ok(())
}

/// How long a new agent is given to be there. One that speaks the Agent Client Protocol through a program
/// fetched on first use takes a while the first time.
pub(super) const STARTS_WITHIN: Duration = Duration::from_secs(150);
/// How often a starting holder is asked where it has got to.
const ASKED_EVERY: Duration = Duration::from_millis(150);

/// Start the program for `kept`, new or carried on, in a holder of its own (`airband hold`): a process apart
/// from the tower, so the agent goes on when the tower is restarted. Returns once the agent is there (the
/// holder says so), with what its tool calls its session; or with why it is not.
pub(super) async fn spawn(app: &Arc<App>, kept: &Kept, fresh: bool) -> Result<Started, NotStarted> {
    spawn_with(app, app.procs.clone(), kept, fresh).await
}

/// Why an agent is not carried on in a permission mode its launcher does not list.
pub(super) fn not_in_mode(unknown: &airband_core::tools::UnknownMode) -> String {
    format!("airband cannot carry it on in the permission mode it ran in ({})", unknown.0)
}

/// What starts a held agent's holder: this program's `hold`, told the socket, the folder, the program and how
/// its turns are given. Nothing is started here.
pub(super) fn holder_run(cfg: &config::Config, me: std::path::PathBuf, sock: &std::path::Path, kept: &Kept, fresh: bool) -> Result<(edges::procs::Run, Vec<String>), String> {
    let launcher = cfg.launchers.get(&kept.launcher).ok_or_else(|| format!("no launcher called {} is configured", kept.launcher))?;
    let held = launcher.held.as_ref().ok_or_else(|| format!("the launcher {} does not hold its agents", kept.launcher))?;
    let mut holder = edges::procs::Run { program: me, ..Default::default() };
    // what the tool's row has airband set for a program of it airband starts: the holder's program has it
    holder.set.extend(crate::adapters::own_env(&launcher.harness));
    holder.arg("hold").arg("--sock").arg(sock).arg("--cwd").arg(&kept.cwd).arg("--id").arg(&kept.id).arg("--harness").arg(&launcher.harness);
    holder.arg("--by").arg(crate::hold::By::of(held).word());
    let mut program: Vec<String> = match held {
        config::Held::Lines { fresh: new, resume, line, stop, settings } => {
            holder.arg("--line").arg(line);
            if let Some(stop) = stop {
                holder.arg("--stop").arg(stop);
            }
            if !settings.is_empty() {
                holder.arg("--settings").arg(serde_json::to_string(settings).map_err(|e| e.to_string())?);
            }
            let mut fill = |a: &String| {
                airband_core::template::filled(a, &[("cwd", &kept.cwd), ("id", &kept.id)])
            };
            // The holder keeps his choices if it outlives its record in the tower.
            if kept.launcher == "claude-held" && launcher.harness == crate::adapters::tools::claude_code::HARNESS {
                let launch = crate::hold::ClaudeLaunch {
                    id: kept.id.clone(), cwd: kept.cwd.clone(), child: 0,
                    mode: kept.mode.clone(), model: kept.model.clone(), effort: kept.effort.clone(), deny: kept.deny.clone(),
                };
                holder.arg("--saved-launch").arg(serde_json::to_string(&launch).map_err(|e| e.to_string())?);
            }
            let mode = match &kept.mode {
                Some(mode) => launcher.in_mode(mode).map_err(|unknown| not_in_mode(&unknown))?,
                None => &[],
            };
            let mode: Vec<String> = mode.iter().cloned().chain(launcher.deny_args(&kept.deny)).collect();
            let argv = launcher.command_in(kept.model.as_deref(), kept.effort.as_deref(), &mode, &mut fill);
            let session: Vec<String> = if fresh { new } else { resume }.iter().map(&mut fill).collect();
            argv.into_iter().chain(session).collect()
        }
        config::Held::Acp { program, mode, with_mode, with_mode_env, installed } => {
            holder.set.extend(installed_here(installed));
            // the mode it ran in when he took it over, else the one its launcher opens its agents in: one its program
            // takes only as it starts is passed so, on its command line or in its environment, and never asked of
            // the agent
            let mode = kept.mode.as_ref().or(mode.as_ref());
            let starts_with = mode.and_then(|m| with_mode.get(m));
            let starts_in = mode.and_then(|m| with_mode_env.get(m));
            if let Some(env) = starts_in {
                holder.set.extend(env.iter().map(|(k, v)| (k.clone(), v.clone())));
            }
            if let (Some(mode), None, None) = (mode, starts_with, starts_in) {
                holder.arg("--mode").arg(mode);
            }
            // set by its holder from what the agent itself lists, or it does not start
            if let Some(m) = &kept.model {
                holder.arg("--model").arg(m);
            }
            if let Some(e) = &kept.effort {
                holder.arg("--effort").arg(e);
            }
            if !fresh {
                // carried on by what the agent's own tool calls its session, or not at all
                holder.arg("--session").arg(kept.session.as_ref().ok_or("the tower does not know what its session was called")?);
            }
            program.iter().chain(starts_with.into_iter().flatten()).cloned().collect()
        }
    };
    // A line-driven agent resumes with the native id substituted above.
    // A fresh launch never inherits permission from a previous session.
    if !fresh && matches!(held, config::Held::Lines { .. }) {
        if let Some(grant) = cfg.account_resumes.get(&kept.id)
            && grant.launcher == kept.launcher
        {
            if grant.cwd != kept.cwd || kept.cwd.is_empty() || kept.id.is_empty()
                || grant.account.trim().is_empty() || grant.organization.trim().is_empty()
            {
                return Err(crate::hold::CHECK_ACCOUNT.into());
            }
            let option = crate::adapters::account_resume_option(&launcher.harness, &kept.launcher, &program, &kept.id)
                .ok_or(crate::hold::CHECK_ACCOUNT)?;
            let target = airband_core::identity::AccountIdentity::Id { id: grant.account.clone(), org: Some(grant.organization.clone()) };
            // Only a fingerprint goes to the holder. It checks the local sign-in
            // immediately before starting the tool, even after a slow process start.
            holder.arg("--resume-account").arg(crate::adapters::login_fingerprint(&launcher.harness, &target).ok_or(crate::hold::CHECK_ACCOUNT)?);
            program.push(option.into());
        } else if cfg.auto_switch_accounts
            && let Some(option) = crate::adapters::account_resume_option(&launcher.harness, &kept.launcher, &program, &kept.id)
        {
            // When experimental auto-switch accounts is enabled, allow held print-mode sessions to resume
            // under the newly switched account.
            program.push(option.into());
        }
    }
    holder.arg("--");
    for a in &program {
        holder.arg(a);
    }
    // AIRBAND_INTERNAL must not leak in: the agent has to report to the tower. AIRBAND_HELD tells its adapter
    // that this tower holds it, so it says so when it reports in.
    holder.unset = vec![crate::vars::INTERNAL.into(), crate::vars::HELD_ID.into()];
    holder.set.push((crate::vars::HELD.into(), "1".into()));
    // The tool may receive the same ID as an argument, but its child commands and MCP server
    // need the environment value to identify their own agent to the tower.
    holder.set.push((crate::vars::HELD_ID.into(), kept.id.clone()));
    Ok((holder, program))
}

/// Creating a process can block under load. Keep serving other requests, but never
/// abandon or retry the launch: the original process may yet appear.
async fn start_process(launch: impl FnOnce() -> Result<(), String> + Send + 'static, id: &str) -> Result<(), String> {
    let mut started = tokio::task::spawn_blocking(launch);
    let result = tokio::select! {
        done = &mut started => done,
        _ = tokio::time::sleep(Duration::from_secs(10)) => {
            log(format!("agent {id}: still waiting for the system to start its holder"));
            started.await
        }
    };
    result.map_err(|_| "holder launch interrupted".to_string())?.map_err(|e| format!("its holder did not start: {e}"))
}

#[tokio::test]
async fn startup_blocked_process_keeps_runtime_responsive() {
    let (send, recv) = std::sync::mpsc::channel();
    let launch = start_process(move || recv.recv_timeout(Duration::from_secs(4)).map_err(|e| e.to_string()), "test");
    let resume = async { tokio::task::yield_now().await; send.send(()).unwrap(); };
    let (result, ()) = tokio::join!(launch, resume);
    result.unwrap();
    let failed = start_process(|| Err("unavailable".into()), "test").await.unwrap_err();
    assert!(failed.contains("unavailable"));
}

pub(super) fn start_failure(why: String) -> NotStarted {
    match why.as_str() {
        crate::hold::CHECK_ACCOUNT | crate::hold::SIGN_IN | crate::hold::WRONG_SESSION => NotStarted::Told(why),
        _ => NotStarted::Failed(why),
    }
}

pub(super) async fn spawn_with(app: &Arc<App>, procs: Arc<dyn edges::procs::Procs + Send>, kept: &Kept, fresh: bool) -> Result<Started, NotStarted> {
    let me = std::env::current_exe().map_err(|e| e.to_string())?;
    let sock = socket(&kept.id);
    let (holder, program) = holder_run(&app.cfg(), me, &sock, kept, fresh).map_err(start_failure)?;
    #[cfg(unix)]
    {
        if let Some(dir) = sock.parent() {
            airband_io::files::private_folder(dir).map_err(|e| format!("cannot make {} private: {e}", dir.display()))?;
        }
        airband_io::files::remove(&sock).ok();
    }
    let id = short_id(&kept.id);
    log(format!("agent {id}: starting its holder"));
    start_process(move || procs.start_apart(holder), id).await?;
    log(format!("agent {id}: holder started, waiting for check-in"));
    let called = program.first().cloned().unwrap_or_default();
    // Allow the Windows ACP opening window plus time to start the holder.
    let slow_start = app.cfg().launchers.get(&kept.launcher).is_some_and(|l| crate::adapters::slow_opening(&l.harness));
    let within = if slow_start { Duration::from_secs(300) } else { STARTS_WITHIN };
    let until = Instant::now() + within;
    let mut listening = false;
    while Instant::now() < until {
        match edges::holder::identified(&kept.id).await {
            Ok((crate::hold::State::Ready { session, offers, .. }, pid)) => return Ok(Started { session, offers, pid }),
            Ok((crate::hold::State::Failed { why }, _)) => return Err(start_failure(why)),
            Ok((crate::hold::State::NoSuch(no), _)) => return Err(NotStarted::NoSuch(no)),
            Ok(_) => listening = true,
            // it is there and reads no version this tower speaks: it never will, and he is told which to update
            Err(edges::holder::Unanswered::OtherVersion(older)) => return Err(NotStarted::OtherVersion(older)),
            // its holder has gone again without a word: the program could not be started at all
            Err(_) if listening => return Err(format!("{called} did not start").into()),
            Err(_) => {}
        }
        tokio::time::sleep(ASKED_EVERY).await;
    }
    // not there in time: it is not left to turn up later as an agent nobody was told about
    // a holder that turns up late and cannot be told to end is said: it may run on with nobody told of it
    if let Err(e) = say(&kept.id, format!("{}\n", crate::hold::Tell::End.line()).as_bytes()).await {
        log(format!("{called} was late and could not be told to end ({e}); it may still start"));
    }
    Err(format!("{called} had not started after {} seconds", within.as_secs()).into())
}

/// Carry on a held agent whose holder has gone, and remember what its session is called now.
pub(super) async fn revive(app: &Arc<App>, kept: &Kept) -> Result<(), String> {
    reopen(app, kept, false).await
}

/// Re-apply saved extra settings (such as Plan or Speed) to a newly started holder. One its tool no longer
/// accepts is logged and left at the tool's default so revival never fails.
pub(super) async fn apply_extra(id: &str, extra: &BTreeMap<String, String>) {
    for (setting, value) in extra {
        let answer = edges::holder::set(id, setting, value).await;
        if !matches!(answer, edges::holder::SetAnswer::Taken) {
            log(format!("agent {}: {setting} was not restored ({answer:?})", short_id(id)));
        }
    }
}

pub(super) async fn reopen(app: &Arc<App>, kept: &Kept, fresh: bool) -> Result<(), String> {
    let started = spawn(app, kept, fresh).await.map_err(|e| e.to_string())?;
    apply_extra(&kept.id, &kept.extra).await;
    let mut inner = app.change();
    if let Some(k) = inner.held.iter_mut().find(|k| k.id == kept.id) {
        k.session = started.session.or(k.session.take());
        k.sleeping = false;
    }
    learn(app, &mut inner, &kept.launcher, started.offers);
    let history = fresh.then(|| recorded::Recorded::read(&inner, &kept.id).whole());
    if let Some(s) = inner.session(&kept.id) {
        if let Some(history) = history { s.recorded = Some(history); }
        if s.agent.pid.is_some_and(|pid| !app.procs.alive_since(pid, s.observed_pid())) { s.agent.pid = None; }
        s.holder_pid = started.pid;
        s.holder_missing = false;
        s.unstarted = false;
        s.cut_short = false;
        s.settings_rev.next();
    }
    inner.tell();
    Ok(())
}

/// Start a new held agent in `cwd` and give it its task. It returns once the agent is there, and not before:
/// one that could not be started is an error that says why, and nothing is left on the radio. With no task it
/// is left waiting for his first word, on the radio at once so he can see it and speak to it.
/// `new` is what it is started with, as its tool takes each: what he asked for, else his defaults
/// (`defaults::for_launcher`); nothing passes nothing.
/// `line` is the chat line the task is written as, so the agent taking it in marks that line seen.
/// Why it did not start is [`NotStarted`]: what he is told, and what only the log is.
#[cfg(test)]
pub(in crate::tower) async fn start(app: &Arc<App>, launcher: &str, cwd: &str, new: New, task: &str, line: &str) -> Result<String, NotStarted> {
    start_as(app, new_id(), launcher, cwd, new, task, line).await
}

/// A session whose identity was assigned before its process can contact the tower.
pub(in crate::tower) async fn start_as(app: &Arc<App>, id: String, launcher: &str, cwd: &str, new: New, task: &str, line: &str) -> Result<String, NotStarted> {
    let New { model, effort, mode, set, deny } = new;
    let harness = app.cfg().launchers.get(launcher).map(|l| l.harness.clone()).ok_or_else(|| format!("no launcher called {launcher} is configured"))?;
    // nothing is started that no team could hold: it would run with nobody able to speak to it
    if !a_team_can_hold(&app.read(), cwd) {
        return Err(NotStarted::Told("That folder has no name a team could have.".into()));
    }
    let mut kept = Kept { id, cwd: cwd.to_string(), launcher: launcher.to_string(), model, effort, session: None, mode, back: None, deny, sleeping: false, extra: BTreeMap::new() };
    let started = spawn(app, &kept, true).await?;
    kept.session = started.session;
    // the rest of what it starts with, set through its holder before it is given anything to do; one its tool
    // will not take is left as its tool has it, and the log says which
    for (setting, value) in &set {
        let answer = edges::holder::set(&kept.id, setting, value).await;
        if matches!(answer, edges::holder::SetAnswer::Taken) {
            kept.extra.insert(setting.clone(), value.clone());
        } else {
            log(format!("a new agent's {setting} was not set ({answer:?})"));
        }
    }
    let taken = {
        let mut inner = app.change();
        learn(app, &mut inner, launcher, started.offers);
        inner.held.push(kept.clone());
        let taken = inner.find(&kept.id).is_none().then(|| inner.check_in(&Agent { id: kept.id.clone(), harness, cwd: Some(cwd.to_string()), name: None, title: None, pid: None, deliver: Some(Deliver::Held), meta: Default::default() }));
        if let Some(s) = inner.session(&kept.id) {
            s.holder_pid = started.pid;
            // A launch with a first task owns that turn before the first hook.
            s.waiting = task.is_empty();
        }
        taken
    };
    if taken == Some(None) {
        end(app, &kept.id).await;
        return Err(NotStarted::Told(Say::NoTeam(Unteamed::NotStarted).said()));
    }
    if task.is_empty() {
        app.kick.notify_one();
    } else if let Err(why) = tell(app, &kept.id, task, &[line.to_string()]).await {
        // started for this task and it could not be given: it is not left running without it
        end(app, &kept.id).await;
        return Err(NotStarted::Failed(why));
    }
    Ok(kept.id)
}

/// What a new held agent is started with, each as its tool takes it; nothing passes nothing.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(in crate::tower) struct New {
    pub(in crate::tower) model: Option<String>,
    pub(in crate::tower) effort: Option<String>,
    /// The permission mode it starts in: its launcher's `with_mode`, or for one that speaks the Agent Client
    /// Protocol the mode it asks for.
    pub(in crate::tower) mode: Option<String>,
    /// Every other setting, by the id its holder knows it by, set once it is there.
    pub(in crate::tower) set: Vec<(String, String)>,
    /// The tools it is kept from, by its tool's own names (`Kept::deny`).
    pub(in crate::tower) deny: Vec<String>,
}
