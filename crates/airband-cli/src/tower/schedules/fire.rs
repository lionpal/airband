//! One run of a schedule: its gate, its words, and getting them to its agent.
use super::*;
use airband_core::schedule::Gate;

/// How long a run waits for its agent to be between turns before it fails.
pub(super) const BUSY_WAIT: Duration = Duration::from_secs(30 * 60);
/// How often it looks meanwhile.
const BUSY_LOOK: Duration = Duration::from_secs(5);
/// How much of what a gate printed goes to the agent.
const GATE_SAID: usize = 6000;
/// How much of what a failed gate wrote is kept as the reason.
const GATE_WHY: usize = 300;

/// What a gate came to.
pub(super) enum Gated {
    /// There is work: what it printed.
    Wake(String),
    /// Nothing to do.
    Quiet,
    Failed(String),
}

/// Run a schedule's gate in its folder: by the system's shell, with its own time.
pub(super) async fn gate(gate: &Gate, cwd: &str) -> Gated {
    #[cfg(windows)]
    let (shell, flag) = ("cmd", "/C");
    #[cfg(not(windows))]
    let (shell, flag) = ("sh", "-c");
    let mut cmd = tokio::process::Command::from(airband_io::child::command(shell));
    cmd.arg(flag).arg(&gate.command).current_dir(cwd).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).kill_on_drop(true);
    let child = match cmd.spawn() {
        Ok(child) => child,
        Err(e) => return Gated::Failed(format!("its check could not be started ({e})")),
    };
    let within = Duration::from_secs(u64::from(gate.within_seconds.max(1)));
    match tokio::time::timeout(within, child.wait_with_output()).await {
        Err(_) => Gated::Failed(format!("its check had not finished after {} seconds", within.as_secs())),
        Ok(Err(e)) => Gated::Failed(format!("its check could not be run ({e})")),
        Ok(Ok(out)) => match out.status.code() {
            Some(0) => Gated::Wake(airband_core::prose::clip(String::from_utf8_lossy(&out.stdout).trim(), GATE_SAID)),
            Some(1) => Gated::Quiet,
            code => {
                let wrote = String::from_utf8_lossy(&out.stderr);
                let last = wrote.trim().lines().last().unwrap_or_default();
                let code = code.map_or_else(|| "was stopped".to_string(), |c| format!("exited with {c}"));
                Gated::Failed(if last.is_empty() { format!("its check {code}") } else { format!("its check {code}: {}", airband_core::prose::clip(last, GATE_WHY)) })
            }
        },
    }
}

/// What the agent is told: what run this is, the schedule's words, its file's words, and what its gate printed.
pub(super) fn words(s: &Schedule, run: &str, file: Option<&str>, gated: Option<&str>) -> String {
    let mut out = format!("[airband: scheduled run of \"{}\", {}; run {run}]", s.name, s.when.said());
    for part in [Some(s.prompt.trim()), file.map(str::trim)].into_iter().flatten().filter(|p| !p.is_empty()) {
        out.push_str("\n\n");
        out.push_str(part);
    }
    if let Some(g) = gated.filter(|g| !g.is_empty()) {
        out.push_str("\n\nWhat its check printed:\n");
        out.push_str(g);
    }
    out
}

/// The file a schedule's words are kept in, read now: a path from its folder, or whole.
async fn prompt_file(s: &Schedule) -> Result<Option<String>, String> {
    let Some(name) = s.prompt_file.clone() else { return Ok(None) };
    let path = std::path::Path::new(&s.cwd).join(&name);
    let read = tasks::blocking("reading a schedule's file", move || airband_io::files::read_text(&path)).await;
    match read {
        Some(Ok(Some(text))) => Ok(Some(text)),
        Some(Ok(None)) => Err(format!("its file {name} is not there")),
        Some(Err(e)) => Err(format!("its file {name} could not be read ({e})")),
        None => Err("the tower is stopping".into()),
    }
}

/// Run it: the gate, then the words to its agent, which is started new, or carried on first if its session has
/// ended. The run is open from here until the turn it starts ends ([`turn_ended`]); one that cannot start fails.
pub(super) async fn fire(app: &Arc<App>, s: Schedule, mut run: Run) {
    let end = |mut run: Run, state: RunState, why: Option<String>| {
        run.state = state;
        run.ended = Some(now_secs());
        run.why = why;
        run
    };
    let gated = match &s.gate {
        None => None,
        Some(g) => match gate(g, &s.cwd).await {
            Gated::Wake(said) => Some(said),
            Gated::Quiet => {
                log(format!("schedule {}: nothing to do", short_id(&s.id)));
                return save_run(app, end(run, RunState::Quiet, None)).await;
            }
            Gated::Failed(why) => {
                let run = end(run, RunState::Failed, Some(why));
                failed(app, &run).await;
                return save_run(app, run).await;
            }
        },
    };
    let file = match prompt_file(&s).await {
        Ok(file) => file,
        Err(why) => {
            let run = end(run, RunState::Failed, Some(why));
            failed(app, &run).await;
            return save_run(app, run).await;
        }
    };
    let words = words(&s, &run.id, file.as_deref(), gated.as_deref());
    let got = if s.fresh { start_fresh(app, &s, &mut run, &words).await } else { to_its_agent(app, &s, &mut run, &words).await };
    if let Err(why) = got {
        let run = end(run, RunState::Failed, Some(why));
        failed(app, &run).await;
        save_run(app, run).await;
    }
}

/// The line in his chat for what a run told its agent: quiet, in the agent's team.
fn line(app: &App, s: &Schedule, team: Option<TeamId>, agent: Option<&str>, words: &str) -> String {
    let id = config::random_hex(8);
    let mut inner = app.change();
    inner.record(Entry { id: id.clone(), from: format!("Schedule · {}", s.name), team, kind: Some(Kind::Fyi), short: Some(format!("{}: {}", s.name, s.when.said())), more: true, full: words.to_string(), to_agents: agent.map(|a| vec![a.to_string()]).unwrap_or_default(), ..Entry::default() });
    inner.tell();
    id
}

/// A new agent in its folder, by the launcher that holds agents of the tool of the agent that made it.
async fn start_fresh(app: &Arc<App>, s: &Schedule, run: &mut Run, words: &str) -> Result<(), String> {
    let launcher = match held::holder_for(&app.cfg(), &s.harness) {
        launch::Starts::This(l) => l,
        _ => return Err(format!("no launcher here holds a new {} agent", s.harness)),
    };
    let team = app.read().team_at(&s.cwd);
    let line = line(app, s, team, None, words);
    // started with his defaults for new agents, as one he starts from his phone is
    let new = {
        let cfg = app.cfg();
        let l = cfg.launchers.get(launcher.as_str()).cloned().ok_or_else(|| format!("no launcher called {} is configured", launcher.as_str()))?;
        crate::tower::defaults::for_launcher(app, launcher.as_str(), &l, &Default::default())?
    };
    let agent = held::start(app, launcher.as_str(), &s.cwd, new, words, &line).await.map_err(|e| e.to_string())?;
    run.agent = Some(agent);
    run.state = RunState::Running;
    save_run(app, run.clone()).await;
    Ok(())
}

/// Its agent, once it is between turns: carried on first, held, when its session has ended.
async fn to_its_agent(app: &Arc<App>, s: &Schedule, run: &mut Run, words: &str) -> Result<(), String> {
    let agent = s.agent.clone().ok_or("it names no agent")?;
    let until = Instant::now() + BUSY_WAIT;
    let how = loop {
        let found = app.read().find(&agent).map(|a| (a.waiting, a.agent.deliver.clone()));
        match found {
            Some((true, Some(how))) => break how,
            Some((_, None)) => return Err("its agent cannot be sent words".into()),
            Some((false, _)) if Instant::now() < until => tokio::time::sleep(BUSY_LOOK).await,
            Some((false, _)) => return Err(format!("its agent was busy for {} minutes", BUSY_WAIT.as_secs() / 60)),
            None => {
                carry_on(app, s, &agent).await?;
                // on the radio now, between turns
                continue;
            }
        }
    };
    if app.schedules.with(|k| !k.schedules.contains_key(&s.id)) {
        return Err("it was removed".into());
    }
    let team = app.read().find(&agent).map(|a| a.team.clone());
    let line = line(app, s, team, Some(&agent), words);
    // the run is the agent's turn before its words go: one quick enough ends it before delivery returns
    run.state = RunState::Running;
    save_run(app, run.clone()).await;
    match deliver::deliver(app, &how, &agent, words, std::slice::from_ref(&line)).await {
        Ok(_) => {
            // between turns no longer: what it says next ends this run
            if let Some(a) = app.change().session(&agent) {
                a.waiting = false;
            }
            log(format!("schedule {}: delivered to {} ({} characters)", short_id(&s.id), short_id(&agent), words.chars().count()));
            Ok(())
        }
        Err(e) => Err(format!("its words could not be delivered ({})", airband_core::prose::clip(&e, 160))),
    }
}

/// Carry on a schedule's agent whose session has ended: held, by the launcher that holds its tool's agents, as a
/// take-over carries one on, so it has its whole conversation.
async fn carry_on(app: &Arc<App>, s: &Schedule, agent: &str) -> Result<(), String> {
    if s.harness.is_empty() {
        return Err("its agent has ended, and airband does not know its tool to carry it on".into());
    }
    let launcher = match held::holder_for(&app.cfg(), &s.harness) {
        launch::Starts::This(l) => l,
        _ => return Err(format!("its agent has ended, and no launcher here carries on {} sessions", s.harness)),
    };
    log(format!("schedule {}: its agent {} has ended; carried on, held", short_id(&s.id), short_id(agent)));
    let kept = held::Kept { id: agent.to_string(), cwd: s.cwd.clone(), launcher: launcher.as_str().to_string(), ..held::Kept::default() };
    held::carry_on_moved(app, kept, &s.harness).await.map_err(|e| format!("its agent has ended and could not be carried on: {e}"))
}
