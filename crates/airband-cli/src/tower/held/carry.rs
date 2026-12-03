//! Agents the tower runs, carried on when it starts, and agents started in a terminal taken over.
use super::*;
use airband_core::radio::{TakeOverFailed, TakingOver};

/// The tower has started: carry on every agent it was holding, so each is there to be spoken to. One whose
/// session cannot be carried on is let go.
pub(in crate::tower) async fn carry_on(app: &Arc<App>) {
    // only the ones still on the radio: one that signed off is finished, and nothing of it is kept
    let kept: Vec<Kept> = {
        let mut inner = app.change();
        inner.drop_held_off_the_radio();
        inner.held.clone()
    };
    let disk = app.read().disk.clone();
    for k in to_carry_on(kept, &*disk) {
        // one at a time with a delivery that may be starting it too
        let reviving = app.reviving.one_at_a_time(&k.id);
        let _one = reviving.lock().await;
        // its holder outlived the last tower, or a delivery started it: it is running, and there is nothing to do
        if status(&k.id).await.is_ok() {
            continue;
        }
        if let Err(e) = revive(app, &k).await {
            log(format!("could not carry on held agent {}: {e}", short_id(&k.id)));
        }
    }
}

/// The held agents worth carrying on: the ones whose folder is still there. One whose folder has gone could
/// not be started in it, and is said and left.
pub(super) fn to_carry_on(kept: Vec<Kept>, folders: &dyn edges::folders::Folders) -> Vec<Kept> {
    kept.into_iter()
        .filter(|k| {
            let there = folders.exists(&k.cwd);
            if !there {
                log(format!("did not carry on held agent {}: its folder is gone", short_id(&k.id)));
            }
            there
        })
        .collect()
}

/// The launcher that carries on an agent of `harness` the tower holds: of the launchers of that harness that
/// hold their agents, by the one rule (`launch::which_launcher`): his usual launcher when it is one of them,
/// else the only one, else he is asked.
pub(super) fn holder_for(cfg: &config::Config, harness: &str) -> launch::Starts {
    let holding: Vec<LauncherId> = cfg.launchers.iter().filter(|(_, l)| l.harness == harness && l.held.is_some()).map(|(name, _)| LauncherId::new(name.as_str())).collect();
    launch::which_launcher(cfg.launcher.as_ref(), &holding)
}

/// The coding tools whose agents a launcher here would carry on, by the one rule (`holder_for`): what a
/// take-over needs of this computer's settings.
pub(in crate::tower) fn carried_on(cfg: &config::Config) -> Vec<String> {
    let mut tools: Vec<String> = cfg.launchers.values().filter(|l| l.held.is_some()).map(|l| l.harness.clone()).filter(|h| matches!(holder_for(cfg, h), launch::Starts::This(_))).collect();
    tools.sort();
    tools.dedup();
    tools
}

/// Whether the tower can take this agent over as things are: it does not run it already, a launcher here
/// carries on its tool's agents (`carried`, from [`carried_on`]), and it knows the agent's folder, its process
/// and a team to put it in. Whether it is in the middle of something is asked at the moment he taps.
pub(in crate::tower) fn can_take_over(inner: &Inner, s: &Session, carried: &[String]) -> bool {
    s.agent.deliver != Some(Deliver::Held) && carried.contains(&s.agent.harness) && s.agent.pid.is_some() && s.agent.cwd.as_deref().is_some_and(|cwd| a_team_can_hold(inner, cwd))
}

/// How an agent he ran in a terminal is carried on by `launcher`, as he ran it: in the permission mode its tool
/// says it runs in, and at the effort it ran at. Its tool keeps the model itself when the session is carried on.
/// `Err`, in words for him, when its launcher cannot carry that mode, or carries modes and its tool has not said
/// which it runs in: it is never carried on in one airband picks.
pub(super) fn carried_as(cfg: &config::Config, launcher: &str, s: &Session) -> Result<(Option<String>, Option<String>), String> {
    let l = cfg.launchers.get(launcher).ok_or_else(|| format!("no launcher called {launcher} is configured"))?;
    let mode = match crate::adapters::mode(&s.agent) {
        Some(mode) => match l.in_mode(&mode) {
            Ok(_) => Some(mode),
            Err(unknown) => return Err(format!("{}, so it was left running in its terminal.", super::starting::not_in_mode(&unknown))),
        },
        None if !l.with_mode.is_empty() => return Err("airband cannot tell which permission mode it runs in, so it was left running in its terminal.".into()),
        None => None,
    };
    // the effort it ran at, as its tool takes it: one its launcher does not list is left to the tool
    let effort = s.effort.clone().filter(|e| l.efforts.contains(e));
    Ok((mode, effort))
}

/// Take over an agent he started in a terminal of his own, as he asked from a radio: while it is under way the
/// roster says so, and what came of it is said there too ([`airband_core::radio::TakingOver`]): gone once it
/// is done (the agent is held, and the chat says it is on airband now), or why it failed.
pub(in crate::tower) async fn take_over(app: &Arc<App>, id: &str) -> Result<(), TakeOverFailed> {
    {
        let mut inner = app.change();
        inner.taking_over.insert(id.to_string(), TakingOver::Taking);
        inner.tell();
    }
    let done = take_over_now(app, id).await;
    let mut inner = app.change();
    match &done {
        Ok(()) => {
            inner.taking_over.remove(id);
            if let Some(s) = inner.find(id).cloned() {
                inner.record(Entry { short: Some(ON_AIRBAND.into()), ..Entry::said(config::random_hex(8), &s, Some(Kind::Fyi), ON_AIRBAND.into()) });
            }
        }
        Err(why) => {
            inner.taking_over.insert(id.to_string(), TakingOver::Failed { why: why.clone() });
        }
    }
    inner.tell();
    done
}

/// The line the chat gets from an agent once it has been taken over.
const ON_AIRBAND: &str = "On airband now.";

/// End the process of an agent he started in a terminal of his own and carry the same session on in one the
/// tower holds. Only for an agent whose process the tower knows, so that two never run one session.
async fn take_over_now(app: &Arc<App>, id: &str) -> Result<(), TakeOverFailed> {
    let (session, launcher) = {
        let inner = app.read();
        let s = inner.find(id).cloned().ok_or(TakeOverFailed::NotRunning)?;
        // carried on by a launcher that runs this agent's own harness: never one tool's session under another
        let launcher = holder_for(&app.cfg(), &s.agent.harness);
        (s, launcher)
    };
    if session.agent.deliver == Some(Deliver::Held) {
        return Err(TakeOverFailed::AlreadyHeld);
    }
    let launcher = match launcher {
        launch::Starts::This(launcher) => launcher.to_string(),
        launch::Starts::Nobody => return Err(TakeOverFailed::NoLauncher { tool: session.agent.harness.clone() }),
        // the take-over is a button, which carries no answer back: he is told the names to choose between
        launch::Starts::Which(several) => {
            let named: Vec<String> = launch::sayable(&app.cfg(), &several).into_iter().map(|(_, n)| n).collect();
            return Err(TakeOverFailed::SeveralLaunchers { launchers: named });
        }
    };
    let cwd = session.agent.cwd.clone().ok_or(TakeOverFailed::NoFolder)?;
    let pid = session.agent.pid.ok_or(TakeOverFailed::NoProcess)?;
    if !session.waiting {
        return Err(TakeOverFailed::Busy);
    }
    // carried on as he ran it, or not at all: nothing is ended before that is known
    let (mode, effort) = carried_as(&app.cfg(), &launcher, &session).map_err(|why| TakeOverFailed::NotInMode { why })?;
    // nothing is ended that the tower could not then hold: a team must be there for it before its terminal
    // session goes
    if !a_team_can_hold(&app.read(), &cwd) {
        return Err(TakeOverFailed::NoTeam);
    }
    // ending it signs it off: written down first is the team it goes back to, by whoever put it there
    app.change().put(id, &session.team, session.moved.unwrap_or(Mover::Tower));
    // ask it to end, and wait for it to be gone: two processes must never run one session, so the one the
    // tower holds can only start once this one has ended
    if edges::procs::end_and_wait(&*app.procs, pid).await.is_err() {
        return Err(TakeOverFailed::DidNotEnd);
    }
    let mut kept = Kept { id: id.to_string(), cwd, launcher, model: None, effort, session: Some(id.to_string()), mode };
    // ending it signed it off; it reports in again from the new process, under the same id
    let started = spawn(app, &kept, false).await.map_err(|e| TakeOverFailed::NotCarriedOn { why: e.to_string() })?;
    kept.session = started.session.or(kept.session);
    let taken = {
        let mut inner = app.change();
        learn(app, &mut inner, &kept.launcher, started.offers);
        inner.held.retain(|k| k.id != id);
        inner.held.push(kept);
        // it is on the radio from now, before it has reported in: held, and reachable
        let mut agent = session.agent.clone();
        agent.deliver = Some(Deliver::Held);
        agent.pid = None;
        let taken = inner.check_in(&agent).is_some();
        if taken {
            if !inner.keep_name(id, session.callsign.clone()) {
                log(format!("{} was taken while it moved, so it keeps the name it came back with", short_id(id)));
            }
            if let Some(s) = inner.session(id) {
                s.agent.deliver = Some(Deliver::Held);
                s.agent.pid = None;
                s.waiting = true;
            }
            inner.tell();
        }
        taken
    };
    if !taken {
        // the session goes on in the holder just started: let it go, so nothing runs that nobody can speak to
        end(app, id).await;
        return Err(TakeOverFailed::Stopped);
    }
    log(format!("took over {}", short_id(id)));
    Ok(())
}
