//! One run of a trigger: its gate, its words (the agent's charter when its session has not had it, what the
//! trigger says, the events it waited on, what its gate printed), and getting them to its agent.
use super::*;
use airband_core::engine::{ASKED, Event};
use airband_core::schedule::Gate;

/// How long a run waits for its agent to be between turns before it is skipped (seconds in tests).
#[cfg(not(test))]
pub(super) const BUSY_WAIT: Duration = Duration::from_secs(30 * 60);
#[cfg(test)]
pub(super) const BUSY_WAIT: Duration = Duration::from_secs(2);
/// How soon a trigger runs again when what its gate printed could not reach its agent.
pub(super) const RETRY: Duration = Duration::from_secs(2 * 60);
/// How often it looks meanwhile.
#[cfg(not(test))]
pub(super) const BUSY_LOOK: Duration = Duration::from_secs(5);
#[cfg(test)]
pub(super) const BUSY_LOOK: Duration = Duration::from_millis(50);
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
    // in a group of its own, so a check that runs out of time is stopped with everything it started, not only
    // its shell
    #[cfg(unix)]
    cmd.process_group(0);
    let child = match cmd.spawn() {
        Ok(child) => child,
        Err(e) => return Gated::Failed(format!("its check could not be started ({e})")),
    };
    #[cfg(unix)]
    let group = child.id();
    let within = Duration::from_secs(u64::from(gate.within_seconds.max(1)));
    match tokio::time::timeout(within, child.wait_with_output()).await {
        Err(_) => {
            #[cfg(unix)]
            if let Some(group) = group.and_then(|g| i32::try_from(g).ok()) {
                // SAFETY: a signal to the group this check was started as the leader of
                unsafe {
                    libc::killpg(group, libc::SIGKILL);
                }
            }
            Gated::Failed(format!("its check had not finished after {} seconds", within.as_secs()))
        }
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

/// How many of the events a run waited on are told, newest last, and how much of each.
const EVENTS_TOLD: usize = 30;
const EVENT_TOLD: usize = 600;

/// What the agent is told: what run this is; its charter, when given, and how it keeps memory (a worker, by the
/// lead it reports to, does not: `lead`, with the memory folder); what the trigger says; the events it waited on; and what its gate printed.
pub(super) fn words(s: &Schedule, run: &str, charter: Option<&str>, events: &[Event], let_go: usize, gated: Option<&str>, (memory, lead): (&str, Option<&str>)) -> String {
    let name = s.name.split(" · ").next().unwrap_or(&s.name);
    let mut out = format!("[airband: a run of {name}, {}; run {run}]", s.when.said());
    if let Some(charter) = charter.map(str::trim).filter(|c| !c.is_empty()) {
        out.push_str(&format!("\n\nYou are {name}. Your charter, from your file in airband's memory ({}):\n{charter}", s.agent_file.as_deref().unwrap_or_default()));
        out.push_str(&format!("\n\n{}", memory_told(name, memory, lead)));
    }
    if !s.prompt.trim().is_empty() {
        out.push_str("\n\n");
        out.push_str(s.prompt.trim());
    }
    for e in events.iter().filter(|e| e.topic == ASKED && !e.text.trim().is_empty()) {
        out.push_str("\n\n");
        if e.author.is_some() { out.push_str(&format!("{} asks you:\n", e.from)); }
        out.push_str(e.text.trim());
    }
    let events: Vec<&Event> = events.iter().filter(|e| e.topic != ASKED).collect();
    if !events.is_empty() {
        let skipped = let_go + events.len().saturating_sub(EVENTS_TOLD);
        out.push_str("\n\nEvents since your last run:");
        if skipped > 0 {
            out.push_str(&format!(" ({skipped} older ones are not shown)"));
        }
        for e in events.iter().skip(events.len().saturating_sub(EVENTS_TOLD)) {
            out.push_str(&format!("\n- {} from {}: {}", e.topic, e.from, airband_core::prose::clip(e.text.trim(), EVENT_TOLD)));
        }
    }
    if let Some(g) = gated.filter(|g| !g.is_empty()) {
        out.push_str("\n\nWhat its check printed:\n");
        out.push_str(g);
    }
    out
}

/// What an agent defined in memory is told of its memory, with its charter: what it keeps is in airband's memory,
/// which every computer that may run it has and any coding tool reads, never in its tool's own memory, which
/// stays on one computer and one tool. Its session may end and another carry on from that folder.
pub(super) fn memory_told(name: &str, memory: &str, lead: Option<&str>) -> String {
    if let Some(lead) = lead {
        return format!(
            "Your memory is airband's memory, the folder {memory}: read what you need there, but don't write it. You \
             work for {lead}, so say what you did and learned in your answer (or with publish_event), and {lead} decides \
             what is kept. Your coding tool's own memory stays on this computer and with this tool, so never keep \
             anything only there."
        );
    }
    format!(
        "Your memory is airband's memory, the folder {memory}: keep everything you need to carry on there (your notes, \
         what you decided and why, what you promised, the lessons you learned), in the folder named for you ({name}/) \
         unless your charter names another, and read it at the start of a run. Keep it easy to pick up: a short brief \
         that says what matters now and where the rest is, and a file for each subject it points to, each rewritten \
         to what still holds rather than added to at its end. airband copies it to every computer that \
         may run you, and any session that takes over from you reads it: concise Markdown notes and decisions only, \
         up to 10 MB and 50 files a folder — rewrite existing topic files instead of creating dated or numbered per-run \
         files, and never keep scripts, scratch files, logs, patches, build outputs, or bulk captures in memory (keep \
         those in your project repo or a scratch folder outside memory). Never write a secret there (a key, token or \
         password): a file holding one is not copied anywhere, so keep only where to find it (a keychain item, a vault \
         entry, an environment variable's name). Your coding tool's own memory stays on this computer and with this \
         tool, so never keep anything only there."
    )
}

/// How many of an agent's files not copied are told in a run.
const NOT_COPIED_TOLD: usize = 10;

/// The files in an agent's memory that are not copied to his other computers, told on each of its runs until
/// they are: in the folder named for it, or one its charter names. Nothing when there are none.
fn not_copied(app: &App, name: &str, charter: Option<&str>) -> String {
    let skipped = app.engine.with(|k| k.skipped.clone());
    let its: Vec<_> = skipped
        .iter()
        .filter(|f| {
            let top = f.path.split_once('/').map_or("", |(t, _)| t);
            !top.is_empty() && (top == name || charter.is_some_and(|c| c.contains(&format!("{top}/"))))
        })
        .collect();
    if its.is_empty() {
        return String::new();
    }
    let mut out = String::from("\n\nFiles in your memory that airband does not copy to the user's other computers, so a session there would not have them (make them smaller, move them, or keep them out of memory):");
    for f in its.iter().take(NOT_COPIED_TOLD) {
        out.push_str(&format!("\n- {}: {}", f.path, f.why));
    }
    if its.len() > NOT_COPIED_TOLD {
        out.push_str(&format!("\n- and {} more", its.len() - NOT_COPIED_TOLD));
    }
    out
}

/// A queued run belongs to one trigger and recipient. Pick up approved edits to
/// its words after a wait, but never move a waiting turn to a different session.
fn current(app: &App, queued: &Schedule) -> Option<Schedule> {
    app.schedules.with(|k| {
        let s = k.schedules.get(&queued.id)?;
        (s.agent_file == queued.agent_file && s.callsign == queued.callsign && s.agent == queued.agent
            && s.fresh == queued.fresh && s.cwd == queued.cwd && s.harness == queued.harness
            && s.state == queued.state && s.when == queued.when && s.gate == queued.gate).then(|| s.clone())
    })
}

/// Run it: the gate, then the words to its agent, which is started new, or carried on first if its session has
/// ended. The run is open from here until the turn it starts ends ([`turn_ended`]); one that cannot start fails.
pub(super) async fn fire(app: &Arc<App>, s: Schedule, mut run: Run, mut events: Vec<Event>, let_go: usize) {
    let end = |mut run: Run, state: RunState, why: Option<String>| {
        run.state = state;
        run.ended = Some(now_secs());
        run.why = why;
        run
    };
    // one the computer's restart ended is not started by its schedule: it misses this run, and its events go
    // with the next once he has started it
    if let Some(agent) = s.agent.as_deref().filter(|a| !s.fresh && crate::tower::held::waits_for_him(app, a)) {
        if !events.is_empty() {
            app.schedules.with(|k| {
                let (list, gone) = k.pending.entry(s.id.clone()).or_default();
                list.splice(0..0, events.drain(..));
                *gone += let_go;
            });
        }
        log(format!("trigger {}: skipped ({} {})", short_id(&s.id), short_id(agent), crate::tower::held::WAITS_FOR_HIM));
        return save_run(app, end(run, RunState::Skipped, Some(crate::tower::held::WAITS_FOR_HIM.into()))).await;
    }
    // an agent busy with other work is waited for before its gate looks, so what the gate prints is what holds
    // when the agent reads it; one still busy after that misses this run, which is not a failure: the events it
    // waited on go with the next
    if let Some(agent) = s.agent.as_deref().filter(|_| !s.fresh)
        && let Err(why) = free(app, agent).await
    {
        if !events.is_empty() {
            app.schedules.with(|k| {
                let (list, gone) = k.pending.entry(s.id.clone()).or_default();
                list.splice(0..0, events.drain(..));
                *gone += let_go;
            });
        }
        log(format!("trigger {}: skipped ({why})", short_id(&s.id)));
        return save_run(app, end(run, RunState::Skipped, Some(why))).await;
    }
    let skipped = || Some("The trigger or its recipient changed while waiting.".into());
    let Some(s) = current(app, &s) else {
        return save_run(app, end(run, RunState::Skipped, skipped())).await;
    };
    // what its gate printed for earlier runs that could not reach its agent
    let carried = app.schedules.with(|k| k.carried.remove(&s.id)).unwrap_or_default();
    let keep = |printed: Vec<String>| app.schedules.with(|k| k.carried.insert(s.id.clone(), printed));
    let gated = match &s.gate {
        None => None,
        Some(g) => match gate(g, &s.cwd).await {
            Gated::Wake(said) => Some(said),
            Gated::Quiet if carried.is_empty() => {
                log(format!("trigger {}: nothing to do", short_id(&s.id)));
                return save_run(app, end(run, RunState::Quiet, None)).await;
            }
            Gated::Quiet => None,
            Gated::Failed(why) => {
                if !carried.is_empty() {
                    keep(carried);
                }
                let run = end(run, RunState::Failed, Some(why));
                failed(app, &run).await;
                return save_run(app, run).await;
            }
        },
    };
    let printed: Vec<String> = carried.into_iter().chain(gated).filter(|p| !p.trim().is_empty()).collect();
    let gated = (!printed.is_empty()).then(|| printed.join("\n\n"));
    // The gate can take minutes and the agent may be busy again afterwards.
    // Refresh the words without repeating the gate or creating a second run.
    let got = loop {
        // The approval and the derived triggers are published in separate steps.
        let definitions = app.engine.definitions.read().await;
        let Some(s) = current(app, &s) else {
            drop(definitions);
            return save_run(app, end(run, RunState::Skipped, skipped())).await;
        };
        // the charter goes to a session that has not had it, or not as it is now
        let new_session = s.fresh || s.agent.is_none();
        let agent = if new_session { held::new_id() } else { s.agent.clone().expect("existing session") };
        let prepared = engine::ownership::prepare(app, &s, &agent).await;
        drop(definitions);
        let charter = match prepared {
            Ok(charter) => charter,
            Err(why) => {
                let run = end(run, RunState::Failed, Some(why));
                failed(app, &run).await;
                return save_run(app, run).await;
            }
        };
        // The gate or a report riding along may have waited while its recipient changed.
        let family = peers::family(&app.read(), &agent);
        events.retain(|e| bus::may_deliver(app, e, Some(&family)));
        if events.is_empty() && matches!(s.when, When::On { .. }) {
            return save_run(app, end(run, RunState::Skipped, Some("The event no longer addresses this agent.".into()))).await;
        }
        let recovering = app.read().find(&agent).is_some_and(|a| a.scheduled_recovery);
        let tell = charter.as_ref().filter(|(_, digest)| new_session || recovering || app.schedules.with(|k| s.agent_file.as_ref().and_then(|f| k.told.get(f)) != Some(digest)));
        // a worker's memory is kept by the lead it reports to
        let lead = app.read().reporting.get(&agent).map(|r| r.lead.clone());
        let mut words = words(&s, &run.id, tell.map(|(c, _)| c.as_str()), &events, let_go, gated.as_deref(), (&app.engine.dir().to_string_lossy(), lead.as_deref()));
        if s.agent_file.is_some() && lead.is_none() {
            let charter = charter.as_ref().map(|(c, _)| c.as_str());
            words.push_str(&not_copied(app, &s.callsign, charter));
        }
        let got = if new_session {
            start_fresh(app, &s, agent, &mut run, &words).await
        } else {
            match to_its_agent(app, &s, &mut run, &words).await {
                Ok(Delivery::Changed) => continue,
                Ok(Delivery::Ended) => return,
                Ok(Delivery::StartFresh) => {
                    let fresh_agent = held::new_id();
                    let fresh_charter = match engine::ownership::prepare(app, &s, &fresh_agent).await {
                        Ok(c) => c,
                        Err(why) => {
                            let run = end(run, RunState::Failed, Some(why));
                            failed(app, &run).await;
                            return save_run(app, run).await;
                        }
                    };
                    let lead = app.read().reporting.get(&fresh_agent).map(|r| r.lead.clone());
                    let mut fresh_words = self::words(&s, &run.id, fresh_charter.as_ref().map(|(c, _)| c.as_str()), &events, let_go, gated.as_deref(), (&app.engine.dir().to_string_lossy(), lead.as_deref()));
                    if s.agent_file.is_some() && lead.is_none() {
                        fresh_words.push_str(&not_copied(app, &s.callsign, fresh_charter.as_ref().map(|(c, _)| c.as_str())));
                    }
                    start_fresh(app, &s, fresh_agent, &mut run, &fresh_words).await
                }
                result => result.map(|_| ()),
            }
        };
        if got.is_ok()
            && let (Some(file), Some((_, digest))) = (&s.agent_file, &charter)
        {
            app.schedules.with(|k| k.told.insert(file.clone(), digest.clone()));
        }
        break got;
    };
    if let Err(why) = got {
        // what its gate printed is not lost: it goes with a run of this trigger soon
        if let Some(p) = &gated {
            keep(vec![p.clone()]);
            app.schedules.with(|k| k.next.insert(s.id.clone(), Some(now_secs() + RETRY.as_secs())));
            log(format!("trigger {}: what its check printed is kept for a run in {} minutes", short_id(&s.id), RETRY.as_secs() / 60));
        }
        let run = end(run, RunState::Failed, Some(why));
        failed_with(app, &run, gated.as_deref()).await;
        save_run(app, run).await;
    }
}

/// The line in his chat for what a run told its agent: quiet, in the agent's team.
fn line(app: &App, s: &Schedule, team: Option<TeamId>, agent: Option<&str>, words: &str) -> String {
    let id = config::random_hex(8);
    let mut inner = app.change();
    inner.record(Entry { id: id.clone(), from: s.callsign.clone(), team, kind: Some(Kind::Fyi), short: Some(format!("{}: {}", s.callsign, s.when.said())), more: true, full: words.to_string(), to_agents: agent.map(|a| vec![a.to_string()]).unwrap_or_default(), ..Entry::default() });
    crate::tower::engine::reporting::remember(&mut inner.run_lines, &id);
    inner.tell();
    id
}

/// A new agent in its folder, by the launcher that holds agents of the tool of the agent that made it.
async fn start_fresh(app: &Arc<App>, s: &Schedule, agent: String, run: &mut Run, words: &str) -> Result<(), String> {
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
        crate::tower::defaults::for_launcher(app, launcher.as_str(), &l, &s.settings.iter().map(|(k, v)| (k.clone(), Some(v.clone()))).collect())?
    };
    let new = held::New { deny: s.deny.clone(), ..new };
    let agent = held::start_as(app, agent, launcher.as_str(), &s.cwd, new, words, &line).await.map_err(|e| e.to_string())?;
    // called by its name in memory, as he named it, unless another agent of his has that name
    if s.agent_file.is_some() {
        let named = app.change().rename_agent(&agent, &s.callsign);
        if let Err(why) = named {
            log(format!("trigger {}: its new agent keeps its own name ({why})", short_id(&s.id)));
        }
    }
    // an agent in memory that keeps its session runs in this one from now on
    if !s.fresh {
        if s.agent_file.is_some() && let Some(a) = app.change().session(&agent)
            && !a.waiting && a.turn_ends == 0 && a.scheduled.is_none() {
            a.scheduled = Some(Watch::new(&s.id, &run.id, now_ms()));
        }
        if let Some(file) = s.agent_file.as_deref() {
            let listed = app.engine.resolve_listed(None, file);
            let cid = listed
                .as_ref()
                .and_then(|a| a.id.clone())
                .unwrap_or_else(|| airband_core::engine::path_charter_id(file));
            crate::tower::engine::agents::bind_charter(app, &cid, &s.callsign, None, &agent).await;
        } else {
            crate::tower::engine::agents::bind(app, &s.callsign, &agent).await;
        }
        let file = s.agent_file.clone();
        app.schedules.with(|k| {
            for t in k.schedules.values_mut().filter(|t| t.agent_file.is_some() && t.agent_file == file) {
                t.agent = Some(agent.clone());
            }
        });
    }
    run.agent = Some(agent);
    run.state = RunState::Running;
    save_run(app, run.clone()).await;
    Ok(())
}

/// The agent as the tower has it, or none when it has ended: one the tower held whose holder it no longer keeps,
/// and which was not taken back as running ([`held::take_back`]), is ended too, though it is still listed, and is
/// carried on like one that signed off. Otherwise every run after would fail, and nothing would bring it back.
fn gone_or(app: &App, agent: &str) -> Option<Session> {
    let inner = app.read();
    inner.find(agent).filter(|a| a.agent.deliver != Some(Deliver::Held) || inner.kept_held(agent).is_some()).cloned()
}

/// Wait for an agent here that is working to be between turns, as long as a run waits on a busy agent. Ready at
/// once for one that is not here (its session ended, and is carried on when the run reaches it).
async fn free(app: &Arc<App>, agent: &str) -> Result<(), String> {
    held::take_back(app, agent).await;
    let until = Instant::now() + BUSY_WAIT;
    while gone_or(app, agent).is_some() && !app.read().free_for_turn(agent) {
        if Instant::now() >= until {
            return Err(format!("its agent was busy for {} minutes", BUSY_WAIT.as_secs() / 60));
        }
        tokio::time::sleep(BUSY_LOOK).await;
    }
    Ok(())
}

/// A second trigger must see the holder the first started and the turn it claimed.
/// Release the lock before sleeping or delivering, since delivery needs it too.
async fn reserve(app: &Arc<App>, agent: &str, carry: impl std::future::Future<Output = Result<(), String>>) -> Result<Option<Deliver>, String> {
    let lock = app.reviving.one_at_a_time(agent);
    let _one = lock.lock().await;
    if app.schedules.with(|k| k.open.values().any(|r| r.state == RunState::Running && r.agent.as_deref() == Some(agent))) {
        return Ok(None);
    }
    held::take_back(app, agent).await;
    if gone_or(app, agent).is_none() {
        carry.await?;
    }
    let mut inner = app.change();
    let how = inner.find(agent).and_then(|a| a.agent.deliver.clone()).ok_or("its agent cannot be sent words")?;
    Ok(inner.claim_turn(agent).then_some(how))
}

pub(super) enum Delivery {
    Sent,
    Changed,
    Ended,
    /// The old session could not be resumed; start a fresh session for this named agent instead.
    StartFresh,
}

/// Its agent, once it is between turns: carried on first, held, when its session has ended.
pub(super) async fn to_its_agent(app: &Arc<App>, s: &Schedule, run: &mut Run, words: &str) -> Result<Delivery, String> {
    let agent = s.agent.clone().ok_or("it names no agent")?;
    let until = Instant::now() + BUSY_WAIT;
    let how = loop {
        if current(app, s).is_none() { return Ok(Delivery::Changed); }
        let carry = async {
            if current(app, s).is_none() { return Err("The scheduled session changed before startup.".into()); }
            carry_on(app, s, &agent).await
        };
        match reserve(app, &agent, carry).await {
            Ok(Some(how)) => break how,
            Ok(None) => {}
            Err(why) if s.agent_file.is_some() && !s.fresh && why.contains("could not be carried on:") && gone_or(app, &agent).is_none() => {
                log(format!("trigger {}: could not resume {} ({why}); falling back to a fresh session", short_id(&s.id), short_id(&agent)));
                return Ok(Delivery::StartFresh);
            }
            Err(why) => return Err(why),
        }
        if Instant::now() >= until {
            return Err(format!("its agent was busy for {} minutes", BUSY_WAIT.as_secs() / 60));
        }
        tokio::time::sleep(BUSY_LOOK).await;
    };
    if app.schedules.with(|k| k.schedules.get(&s.id) != Some(s)) {
        release_failed(app, &agent);
        return Ok(Delivery::Changed);
    }
    // the tools its file now keeps it from, for the next time its session is started or carried on
    if let Some(k) = app.change().held.iter_mut().find(|k| k.id == agent && k.deny != s.deny) {
        k.deny = s.deny.clone();
    }
    let team = app.read().find(&agent).map(|a| a.team.clone());
    let recovery = if how == Deliver::Held && s.agent_file.is_some() && !s.fresh {
        let mut inner = app.change();
        let a = inner.session(&agent).ok_or("the scheduled agent left")?;
        a.scheduled = Some(Watch::new(&s.id, &run.id, now_ms()));
        a.scheduled_recovery
    } else { false };
    let recovering;
    let words = if recovery {
        recovering = format!("The previous scheduled session stopped without confirming completion. Check local chat history, memory, recent files and running jobs for missed work. Verify existing results and avoid repeating completed or active work.\n\n{words}");
        &recovering
    } else { words };
    let line = line(app, s, team, Some(&agent), words);
    // the run is the agent's turn before its words go: one quick enough ends it before delivery returns
    run.state = RunState::Running;
    save_run(app, run.clone()).await;
    // Stop may have closed this turn while the database write waited.
    if !app.schedules.with(|k| k.open.contains_key(&run.id)) {
        return Ok(Delivery::Ended);
    }
    match deliver::deliver(app, &how, &agent, words, std::slice::from_ref(&line)).await {
        Ok(_) => {
            if recovery && let Some(a) = app.change().session(&agent)
                && a.scheduled.as_ref().is_some_and(|w| w.run == run.id) {
                a.scheduled_recovery = false;
            }
            log(format!("trigger {}: delivered to {} ({} characters)", short_id(&s.id), short_id(&agent), words.chars().count()));
            Ok(Delivery::Sent)
        }
        Err(e) => {
            if let Some(a) = app.change().session(&agent)
                && a.scheduled.as_ref().is_some_and(|w| w.run == run.id) {
                a.scheduled = None;
            }
            app.schedules.with(|k| k.open.remove(&run.id));
            release_failed(app, &agent);
            Err(format!("its words could not be delivered ({})", airband_core::prose::clip(&e, 160)))
        }
    }
}

fn release_failed(app: &Arc<App>, agent: &str) {
    if let Some(s) = app.change().session(agent).filter(|s| s.agent.deliver != Some(Deliver::Held)) {
        s.waiting = true;
    }
    held::release(app, agent);
    peers::wake(app, agent);
}

/// Carry on a schedule's agent whose session has ended: held, by the launcher that holds its tool's agents, as a
/// take-over carries one on, so it has its whole conversation.
async fn carry_on(app: &Arc<App>, s: &Schedule, agent: &str) -> Result<(), String> {
    if s.harness.is_empty() {
        return Err("its agent has ended, and airband does not know its tool to carry it on".into());
    }
    // A surviving holder whose launch settings could not be verified still owns this session.
    if s.harness == crate::adapters::tools::claude_code::HARNESS && !crate::tower::edges::holder::absent(agent).await {
        if held::offers_recheck(app, agent) {
            let mut inner = app.change();
            if let Some(chat) = inner.session(agent) { chat.settings_rev.next(); }
            inner.tell();
            return Err("airband couldn’t verify this chat. In the chat menu, choose Connection, then Check again. No second copy was started.".into());
        }
        return Err("airband couldn’t verify this chat. Check the process on its computer. No second copy was started.".into());
    }
    let launcher = match held::holder_for(&app.cfg(), &s.harness) {
        launch::Starts::This(l) => l,
        _ => return Err(format!("its agent has ended, and no launcher here carries on {} sessions", s.harness)),
    };
    log(format!("trigger {}: its agent {} has ended; carried on, held", short_id(&s.id), short_id(agent)));
    // carried on with his defaults for new agents and its file's settings, as a fresh one is started: never in
    // whatever its tool starts in (a mode that asks him what he lets every new agent do)
    let new = {
        let cfg = app.cfg();
        let l = cfg.launchers.get(launcher.as_str()).cloned().ok_or_else(|| format!("no launcher called {} is configured", launcher.as_str()))?;
        crate::tower::defaults::for_launcher(app, launcher.as_str(), &l, &s.settings.iter().map(|(k, v)| (k.clone(), Some(v.clone()))).collect())?
    };
    let kept = held::Kept { id: agent.to_string(), cwd: s.cwd.clone(), launcher: launcher.as_str().to_string(), model: new.model, effort: new.effort, mode: new.mode, deny: s.deny.clone(), extra: new.set.into_iter().collect(), ..held::Kept::default() };
    held::carry_on_moved(app, kept, &s.harness).await.map_err(|e| format!("its agent has ended and could not be carried on: {e}"))
}

#[tokio::test]
async fn terminal_record_two_triggers_share_one_replacement_and_reserve_separate_turns() {
    let app = crate::tower::http::tests::app("two-triggers-one-resume");
    let starts = std::cell::Cell::new(0);
    let carry = async || {
        starts.set(starts.get() + 1);
        tokio::task::yield_now().await;
        let mut inner = app.change();
        let a = agent::Agent { cwd: Some("/w/shop".into()), deliver: Some(Deliver::Held), ..crate::adapters::agent_with("gone", "test") };
        inner.held.push(held::Kept { id: "gone".into(), ..held::Kept::default() });
        inner.check_in(&a).unwrap();
        inner.session("gone").unwrap().waiting = true;
        Ok(())
    };
    let (first, second) = tokio::join!(reserve(&app, "gone", carry()), reserve(&app, "gone", carry()));
    assert_ne!(first.unwrap().is_some(), second.unwrap().is_some());
    assert_eq!(starts.get(), 1);
    app.change().session("gone").unwrap().waiting = true;
    app.schedules.with(|k| {
        k.open.insert("first".into(), Run { id: "first".into(), schedule: "s1".into(), at: 1, state: RunState::Running, ended: None, agent: Some("gone".into()), said: None, why: None });
    });
    assert!(reserve(&app, "gone", carry()).await.unwrap().is_none());
    app.schedules.with(|k| { k.open.remove("first"); });
    assert_eq!(reserve(&app, "gone", carry()).await.unwrap(), Some(Deliver::Held));
    assert_eq!(starts.get(), 1);
}
