//! Agents the tower runs, carried on when it starts, and agents started in a terminal taken over.
use super::*;
use airband_core::radio::{TakeOverFailed, TakingOver};

/// The tower has started: find the holder of every agent it was holding. One whose holder still runs is there to
/// be spoken to; one whose holder has gone is kept and started when it is next spoken to.
pub(in crate::tower) async fn carry_on(app: &Arc<App>) {
    // only the ones still on the radio, or whose holder still runs: one that signed off and whose holder has
    // gone is finished, and nothing of it is kept
    let off: Vec<String> = app.read().held_off_the_radio();
    for id in off {
        if edges::holder::reconnected(&id).await.is_err() && edges::holder::absent(&id).await {
            let mut inner = app.change();
            if inner.find(&id).is_none() {
                inner.held.retain(|k| k.id != id);
            }
        }
    }
    let kept: Vec<Kept> = app.read().held.clone();
    let disk = app.read().disk.clone();
    // the ones found in the middle of a turn with nothing left to run it
    let mut cut: Vec<String> = Vec::new();
    for k in to_carry_on(kept, &*disk) {
        // one at a time with a delivery that may be starting it too
        let reviving = app.reviving.one_at_a_time(&k.id);
        let _one = reviving.lock().await;
        // its holder outlived the last tower, or a delivery started it: it is running, and there is nothing to do
        let holder = edges::holder::reconnected(&k.id).await;
        // A local request may have ended or replaced it while another holder was starting.
        if !app.read().held.contains(&k) {
            continue;
        }
        // one he took back to his terminal is never carried on here: a copy still running is ended once it is
        // between turns, and one gone is let go
        if k.back.is_some() {
            if holder.is_ok() {
                if let Some(back) = app.change().held.iter_mut().find(|h| h.id == k.id).and_then(|h| h.back.as_mut()) {
                    back.ending = false;
                }
            } else {
                app.change().held.retain(|h| h.id != k.id);
            }
            continue;
        }
        if k.sleeping {
            if let Ok(pid) = holder {
                if let Some(h) = app.change().held.iter_mut().find(|h| h.id == k.id) {
                    h.sleeping = false;
                }
                if let Some(pid) = pid
                    && let Some(s) = app.change().session(&k.id)
                    && s.agent.deliver == Some(Deliver::Held) {
                    s.holder_pid = Some(pid);
                }
            }
            continue;
        }
        if let Ok(pid) = holder {
            // Older holders did not supply an id to child tools or report their PID.
            if let Some(pid) = pid
                && let Some(s) = app.change().session(&k.id)
                && s.agent.deliver == Some(Deliver::Held) {
                s.holder_pid = Some(pid);
            }
            // A tower before 0.9.127 started every agent again after the computer restarted and left the ones
            // that had been at work marked as still in that turn. A holder started after its agent was last
            // heard at work cannot be running that turn: it is ended, so his words reach the agent again.
            let heard = app.read().find(&k.id).filter(|s| !s.waiting && s.agent.deliver == Some(Deliver::Held)).map(|s| s.active_at.max(s.helper_at));
            if let (Some(heard), Some(pid)) = (heard, pid)
                && let Some(started) = app.procs.started_ms(pid)
                && (started > heard.saturating_add(2_000) || old_startup_write(app, &k.id, pid, started, heard).await)
                && turn_cut_short(app, &k.id)
            {
                log(format!("{}: its holder started after it last worked, so the turn it was left in is over", short_id(&k.id)));
            }
            continue;
        }
        // Its holder has gone, with the computer's restart or a crash. Nothing is started for it here: it is kept
        // with its chat, and started when it is next spoken to (`tell`), so a restart never starts every agent he
        // has at once.
        // Only when nothing is left of it: a holder that is slow to answer is still there.
        if !edges::holder::absent(&k.id).await {
            continue;
        }
        let cut_short = turn_cut_short(app, &k.id);
        if let Some(s) = app.change().session(&k.id).filter(|s| s.agent.deliver == Some(Deliver::Held)) {
            s.unstarted = true;
            s.cut_short |= cut_short;
            if cut_short && !s.archived {
                cut.push(k.id.clone());
            }
        }
    }
    say_cut_short(app, &cut);
    end_copies(app).await;
}

/// The old activity time can be the tool's bookkeeping just after a restart.
/// Only correct that exact write on a quiet chat. Keep the delivery lock and
/// recheck the same turn after reading its history outside the tower lock.
async fn old_startup_write(app: &Arc<App>, id: &str, pid: u32, started: u64, active: u64) -> bool {
    use crate::adapters::tools::claude_code;
    if active < started || active - started > 3 * 60_000 || airband_core::clock::now_ms().saturating_sub(active) < 60 * 60_000 {
        return false;
    }
    let candidate = || {
        let inner = app.read();
        let s = inner.find(id)?;
        (s.agent.harness == claude_code::HARNESS && s.holder_pid == Some(pid) && s.active_at == active
            && s.helper_at < started && s.helpers == 0 && s.subagents == 0 && !s.calling && !s.archived
            && s.scheduled.is_none() && !s.scheduled_recovery && s.handed_at == 0
            && inner.mail.unconfirmed_since(id).is_none()
            && !inner.permits.values().any(|p| p.agent_id == id && p.decided.is_none())
            && inner.quiet_turn(s, &inner.open_ids(), airband_core::clock::now_ms()))
            .then(|| (s.agent.clone(), s.turn_ends))
    };
    let Some((agent, ends)) = candidate() else { return false };
    let child = agent.pid;
    tokio::task::spawn_blocking(move || claude_code::startup_write(&agent, active, started)).await.unwrap_or(false)
        && !peers::unconfirmed_since(app).contains_key(id)
        && app.procs.started_ms(pid) == Some(started)
        && candidate().is_some_and(|(now, turns)| now.pid == child && turns == ends)
}

/// Work stopped without a word when the computer restarted: he is told once, by the agent among them that
/// worked latest, in a line that reaches his phone as a notification. Agents that were idle are not news.
fn say_cut_short(app: &Arc<App>, cut: &[String]) {
    let mut inner = app.change();
    let Some(latest) = cut.iter().filter_map(|id| inner.find(id).filter(|_| !inner.is_hidden(Some(id))).map(|s| (s.active_at, id))).max().map(|(_, id)| id.clone()) else { return };
    let others = cut.len() - 1;
    let station = config::station(&app.cfg());
    let said = match others {
        0 => format!("{station} restarted while this chat was working. It is stopped. Message it, or choose what to start in airband."),
        1 => format!("{station} restarted while this chat and 1 other were working. They are stopped. Choose which to start in airband."),
        n => format!("{station} restarted while this chat and {n} others were working. They are stopped. Choose which to start in airband."),
    };
    if let Some(line) = intake::enqueue_with(&mut inner, &latest, true, said, Some(Kind::Report), Vec::new(), Vec::new(), None) {
        push::consider(app, &mut inner, &line);
    }
    inner.tell();
}

/// The process that ran a held agent's turn is gone, or was replaced: the turn is over, what it asked him is
/// closed, and a stop he asked for has nothing left to stop. Whether it was in a turn. Without this it stays
/// marked as at work for good, and everything he sends it waits behind a turn that never ends.
pub(super) fn turn_cut_short(app: &Arc<App>, id: &str) -> bool {
    let interrupted = {
        let mut inner = app.change();
        if !inner.find(id).is_some_and(|s| s.agent.deliver == Some(Deliver::Held)) {
            return false;
        }
        inner.close_permits_of(id);
        inner.drop_asks(id, Dropped::AgentGone);
        inner.session(id).and_then(|s| {
            s.at_keyboard = None;
            s.interrupting = false;
            (!s.waiting).then(|| s.agent.clone())
        })
    };
    let Some(agent) = interrupted else { return false };
    let event = Event::Stopped { why: None, ended: Some(airband_core::agent::TurnEnded::Interrupted), failure: None, resets: None };
    if intake::take(app, AgentEvent::new(agent, event)).is_err() {
        log(format!("{}: the turn its process left could not be closed", short_id(id)));
    }
    schedules::session_ended(app, id);
    if let Some(s) = app.change().session(id) {
        s.waiting = true;
    }
    true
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
pub(in crate::tower) fn holder_for(cfg: &config::Config, harness: &str) -> launch::Starts {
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
/// or its server can release just that session, and a team can hold it. Whether it is busy is checked when he taps.
pub(in crate::tower) fn can_take_over(inner: &Inner, s: &Session, carried: &[String]) -> bool {
    s.agent.deliver != Some(Deliver::Held) && carried.contains(&s.agent.harness) && Source::live(&s.agent).is_some() && s.agent.cwd.as_deref().is_some_and(|cwd| a_team_can_hold(inner, cwd))
}

/// What an agent he ran in a terminal is carried on with by a held launcher: its model, effort and permission
/// mode, each its tool's own id, or none where none was set.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(in crate::tower) struct Carried {
    pub(in crate::tower) model: Option<String>,
    pub(in crate::tower) effort: Option<String>,
    pub(in crate::tower) mode: Option<String>,
}

/// Why an agent he ran in a terminal is left running there rather than carried on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::tower) enum NotCarried {
    /// No launcher of that name is configured.
    NoLauncher(String),
    /// Its tool's records do not say this setting of it.
    Unsaid(Setting),
    /// They say it, and it is none its held launcher has.
    Unlisted(Setting),
    /// Its launcher has no way to give a session this setting.
    NoWay(Setting),
    /// Its launcher does not list this value of the setting.
    NotListed(Setting, String),
}
use airband_core::tools::Setting;

impl NotCarried {
    /// Why, in words for him: it is left running in its terminal.
    pub(in crate::tower) fn said(&self) -> String {
        let name = |s: &Setting| match s {
            Setting::Model => "model",
            Setting::Effort => "effort",
            Setting::Mode => "permission mode",
        };
        match self {
            NotCarried::NoLauncher(l) => format!("no launcher called {l} is configured"),
            NotCarried::Unsaid(s) => format!("airband cannot tell its {}, so it stays in its terminal.", name(s)),
            NotCarried::Unlisted(s) => format!("airband cannot run it with its {}, so it stays in its terminal.", name(s)),
            NotCarried::NoWay(s) => format!("airband has no way to give it its {}, so it stays in its terminal.", name(s)),
            NotCarried::NotListed(s, v) => format!("airband cannot run it with its {} ({v}), so it stays in its terminal.", name(s)),
        }
    }
}

/// How an agent he ran in a terminal is carried on by `launcher`: with every setting it ran with, as its tool's
/// records say (`ran`), or not at all. One that cannot be read, or that its launcher cannot give, leaves it in
/// its terminal: it is never carried on with one airband picks, wider or narrower. A program started with
/// arguments is held to what its launcher lists; one that speaks the Agent Client Protocol to what the agent
/// lists as it opens (`hold::NoSuch`).
pub(in crate::tower) fn carried_as(launchers: &BTreeMap<String, config::Launcher>, launcher: &str, ran: &crate::adapters::Ran) -> Result<Carried, NotCarried> {
    use crate::adapters::Said;
    let l = launchers.get(launcher).ok_or_else(|| NotCarried::NoLauncher(launcher.to_string()))?;
    let own = !l.says_its_settings();
    let one = |setting: Setting, said: &Said| -> Result<Option<String>, NotCarried> {
        let value = match said {
            Said::Is(value) => value.clone(),
            Said::Unset => return Ok(None),
            Said::Unsaid => return Err(NotCarried::Unsaid(setting)),
            Said::Unlisted => return Err(NotCarried::Unlisted(setting)),
        };
        if own {
            let (way, listed) = match setting {
                Setting::Model => (!l.with_model.is_empty(), true),
                Setting::Effort => (!l.with_effort.is_empty(), l.efforts.contains(&value)),
                Setting::Mode => (true, l.in_mode(&value).is_ok()),
            };
            if !way {
                return Err(NotCarried::NoWay(setting));
            }
            if !listed {
                return Err(NotCarried::NotListed(setting, value));
            }
        }
        Ok(Some(value))
    };
    Ok(Carried { model: one(Setting::Model, &ran.model)?, effort: one(Setting::Effort, &ran.effort)?, mode: one(Setting::Mode, &ran.mode)? })
}

/// Take over an agent he started in a terminal of his own, as he asked from a radio. What can be told at once
/// is: a take-over that cannot happen is Err, with why, and the roster says it too. One that can is under way
/// when this returns, and the rest (ending its terminal session, starting it here) goes on by itself: that takes
/// seconds, longer than a radio waits for an answer, so what came of it is said only on the roster
/// ([`airband_core::radio::TakingOver`]): gone once it is done (the agent is held, and the chat says it is on
/// airband now), or why it failed. Asked again while one is under way, it is still under way.
pub(in crate::tower) fn take_over(app: &Arc<App>, id: &str) -> Result<(), TakeOverFailed> {
    take_over_by(app, id, Arc::new(Here))
}

/// [`take_over`], with what it reads and starts on this computer coming from `carrier`.
pub(super) fn take_over_by(app: &Arc<App>, id: &str, carrier: Arc<dyn Carrier>) -> Result<(), TakeOverFailed> {
    let cfg = app.cfg();
    let mut inner = app.change();
    if inner.taking_over.get(id) == Some(&TakingOver::Taking) {
        return Ok(());
    }
    let plan = match checked(&inner, &cfg, id) {
        Ok(plan) => plan,
        Err(why) => {
            log(format!("did not take over {}: {}", short_id(id), why.said()));
            inner.taking_over.insert(id.to_string(), TakingOver::Failed { why: why.clone() });
            inner.tell();
            return Err(why);
        }
    };
    // said to every radio before anything is ended: from his tap on, the agent says it is being taken over
    inner.taking_over.insert(id.to_string(), TakingOver::Taking);
    inner.tell();
    drop(inner);
    log(format!("taking over {}", short_id(id)));
    let app = app.clone();
    tokio::spawn(async move {
        let done = carry_over(&app, &plan, carrier).await;
        said_how_it_ended(&app, &plan.session.agent.id, &done);
    });
    Ok(())
}

/// What came of a take-over, on the roster and in the log.
pub(super) fn said_how_it_ended(app: &Arc<App>, id: &str, done: &Result<(), TakeOverFailed>) {
    let mut inner = app.change();
    match done {
        Ok(()) => {
            log(format!("took over {}", short_id(id)));
            inner.taking_over.remove(id);
            if let Some(s) = inner.find(id).cloned() {
                inner.record(Entry { short: Some(ON_AIRBAND.into()), ..Entry::said(config::random_hex(8), &s, Some(Kind::Fyi), ON_AIRBAND.into()) });
            }
        }
        Err(why) => {
            log(format!("could not take over {}: {}", short_id(id), why.said()));
            inner.taking_over.insert(id.to_string(), TakingOver::Failed { why: why.clone() });
        }
    }
    inner.tell();
    // what he said to it meanwhile goes now, once: to the session carried on here, as its next turn; or, when it
    // was not taken over, the way it would have gone to it in its terminal
    if inner.find(id).is_none_or(|s| s.queue.is_empty()) {
        return;
    }
    drop(inner);
    let (app2, id) = (app.clone(), id.to_string());
    if done.is_ok() {
        app.tasks.now("words kept for an agent taken over", async move { super::flush(&app2, &id).await });
    } else {
        app.tasks.now("words kept for an agent not taken over", async move { super::pass_on(&app2, &id).await });
    }
}

/// Keep words of his for an agent while it is being taken over, to go once that is over
/// ([`said_how_it_ended`]). Whether it is being taken over, and so they were kept.
pub(in crate::tower) fn kept_for_take_over(app: &Arc<App>, id: &str, line: &str, words: &str) -> bool {
    let mut inner = app.change();
    if inner.taking_over.get(id) != Some(&TakingOver::Taking) {
        return false;
    }
    let Some(s) = inner.session(id) else { return false };
    s.queue.push(Queued { line: line.to_string(), words: words.to_string() });
    true
}

/// Whether an agent is being taken over now.
pub(in crate::tower) fn being_taken_over(inner: &Inner, id: &str) -> bool {
    inner.taking_over.get(id) == Some(&TakingOver::Taking)
}

/// The line the chat gets from an agent once it has been taken over.
pub(super) const ON_AIRBAND: &str = "On airband now.";

/// How long the process of an agent being taken over is given to end once asked. Past that it is said not to
/// have ended, and is left running in its terminal: a take-over never hangs on one that will not go.
const TAKEN_OVER_ENDS_WITHIN: Duration = Duration::from_secs(20);
/// How long its tool is given to say what a session being taken over runs with.
const RAN_READ_WITHIN: Duration = Duration::from_secs(30);

/// What a take-over reads and starts on this computer: apart, so a test can stand in for both.
pub(super) trait Carrier: Send + Sync + 'static {
    /// What its session runs with, as its tool's records say. May ask the tool: called off the runtime.
    fn ran(&self, agent: &Agent) -> crate::adapters::Ran;
    /// Start `kept` in a holder of the tower's, carrying its session on.
    fn start<'a>(&'a self, app: &'a Arc<App>, kept: &'a Kept) -> edges::Boxed<'a, Result<Started, NotStarted>>;
}

/// This computer's own: its tool's records, and a holder started here.
struct Here;

impl Carrier for Here {
    fn ran(&self, agent: &Agent) -> crate::adapters::Ran {
        crate::adapters::ran(agent)
    }
    fn start<'a>(&'a self, app: &'a Arc<App>, kept: &'a Kept) -> edges::Boxed<'a, Result<Started, NotStarted>> {
        Box::pin(spawn(app, kept, false))
    }
}

/// A take-over that can go ahead, as it was found when he asked.
pub(super) struct Plan {
    session: Session,
    launcher: String,
    cwd: String,
    source: Source,
}

#[derive(Clone, Copy)]
enum Source {
    Process(u32),
    Session(crate::adapters::ReleaseSession),
    Ended,
}

impl Source {
    fn live(agent: &Agent) -> Option<Self> {
        crate::adapters::session_release(agent).map(Self::Session).or_else(|| agent.pid.map(Self::Process))
    }
}

/// Whether an agent can be taken over as things are now: everything that can be told at once, before anything is
/// read or ended. Only for an agent whose process the tower knows, so that two never run one session.
pub(super) fn checked(inner: &Inner, cfg: &config::Config, id: &str) -> Result<Plan, TakeOverFailed> {
    let session = inner.find(id).cloned().ok_or(TakeOverFailed::NotRunning)?;
    if session.agent.deliver == Some(Deliver::Held) {
        return Err(TakeOverFailed::AlreadyHeld);
    }
    // carried on by a launcher that runs this agent's own harness: never one tool's session under another
    let launcher = match holder_for(cfg, &session.agent.harness) {
        launch::Starts::This(launcher) => launcher.to_string(),
        launch::Starts::Nobody => return Err(TakeOverFailed::NoLauncher { tool: session.agent.harness.clone() }),
        // the take-over is a button, which carries no answer back: he is told the names to choose between
        launch::Starts::Which(several) => {
            let named: Vec<String> = launch::sayable(cfg, &several).into_iter().map(|(_, n)| n).collect();
            return Err(TakeOverFailed::SeveralLaunchers { launchers: named });
        }
    };
    let cwd = session.agent.cwd.clone().ok_or(TakeOverFailed::NoFolder)?;
    let source = Source::live(&session.agent).ok_or(TakeOverFailed::NoProcess)?;
    // between turns, or stopped to ask him something: either is a place to stop it. Asking is what take over and
    // answer is for, and his answer is given once it is carried on. One stopped at its keyboard to ask leave for
    // a tool call is still in its turn, so asking is its question being open, not its turn being over. Only one
    // in the middle of its work is not ended under it.
    let asking = inner.last_said(id).is_some_and(|e| e.kind == Some(Kind::NeedsYou) && inner.open_ids().contains(&e.id));
    if !session.waiting && !asking {
        return Err(TakeOverFailed::Busy);
    }
    // nothing is ended that the tower could not then hold: a team must be there for it before its terminal
    // session goes
    if !a_team_can_hold(inner, &cwd) {
        return Err(TakeOverFailed::NoTeam);
    }
    Ok(Plan { session, launcher, cwd, source })
}

/// How long after the tower starts the agents the computer's restart ended are carried on: time for its network
/// and his tools' sign-ins to be there, and for him to open one in a terminal again himself.
const AFTER_RESTART: Duration = Duration::from_secs(if cfg!(test) { 0 } else if cfg!(feature = "stand-ins") { 1 } else { 30 });

/// Carry on, held, the agents in his terminals that ended when the computer restarted ([`Inner::ended_by_restart`]):
/// each with the same session, name and chat, idle until he speaks to it. One he started again himself meanwhile,
/// or that cannot be carried on, is left as it is, and said in the log.
pub(in crate::tower) async fn carry_on_ended_by_restart(app: &Arc<App>) {
    carry_on_ended_by_restart_with(app, Arc::new(Here)).await;
}

/// [`carry_on_ended_by_restart`], with what it reads and starts on this computer coming from `carrier`.
pub(super) async fn carry_on_ended_by_restart_with(app: &Arc<App>, carrier: Arc<dyn Carrier>) {
    let ended = std::mem::take(&mut app.change().ended_by_restart);
    if ended.is_empty() {
        return;
    }
    tokio::time::sleep(AFTER_RESTART).await;
    for session in ended {
        let id = session.agent.id.clone();
        // one at a time with a delivery or a sign-off that may be starting it too
        let reviving = app.reviving.one_at_a_time(&id);
        let _one = reviving.lock().await;
        let plan = {
            let inner = app.read();
            if inner.find(&id).is_some() {
                // he opened it again himself
                continue;
            }
            resumable(&inner, &app.cfg(), session)
        };
        let plan = match plan {
            Ok(plan) => plan,
            Err(why) => {
                log(format!("did not carry on {} after the computer restarted: {}", short_id(&id), why.said()));
                continue;
            }
        };
        log(format!("carrying on {}, which the computer's restart ended", short_id(&id)));
        {
            let mut inner = app.change();
            inner.taking_over.insert(id.clone(), TakingOver::Taking);
            inner.tell();
        }
        let done = carry_over(app, &plan, carrier.clone()).await;
        said_how_it_ended(app, &id, &done);
    }
}

/// Whether an agent the computer's restart ended can be carried on, held: a launcher here runs its tool, and a
/// team can hold it in its folder. One whose folder has gone does not start, and is said in the log.
fn resumable(inner: &Inner, cfg: &config::Config, session: Session) -> Result<Plan, TakeOverFailed> {
    let launcher = match holder_for(cfg, &session.agent.harness) {
        launch::Starts::This(launcher) => launcher.to_string(),
        launch::Starts::Nobody => return Err(TakeOverFailed::NoLauncher { tool: session.agent.harness.clone() }),
        launch::Starts::Which(several) => {
            let named: Vec<String> = launch::sayable(cfg, &several).into_iter().map(|(_, n)| n).collect();
            return Err(TakeOverFailed::SeveralLaunchers { launchers: named });
        }
    };
    let cwd = session.agent.cwd.clone().ok_or(TakeOverFailed::NoFolder)?;
    if !a_team_can_hold(inner, &cwd) {
        return Err(TakeOverFailed::NoTeam);
    }
    Ok(Plan { session, launcher, cwd, source: Source::Ended })
}

/// End the process of an agent he started in a terminal of his own and carry the same session on in one the
/// tower holds.
pub(super) async fn carry_over(app: &Arc<App>, plan: &Plan, carrier: Arc<dyn Carrier>) -> Result<(), TakeOverFailed> {
    let Plan { session, launcher, cwd, source } = plan;
    let id = session.agent.id.as_str();
    // carried on as he ran it, or not at all: nothing is ended before that is known. What it ran with is read
    // from its tool's own records, which may mean asking the tool: bounded, so a tool that never answers leaves
    // it in its terminal, said, and never a take-over under way for ever
    let (reader, agent) = (carrier.clone(), session.agent.clone());
    let unread = || TakeOverFailed::NotInMode { why: "airband could not read its settings, so it stays in its terminal.".into() };
    let ran = tokio::time::timeout(RAN_READ_WITHIN, tokio::task::spawn_blocking(move || reader.ran(&agent))).await.map_err(|_| unread())?.map_err(|_| unread())?;
    // one whose process has ended already (with the computer) is carried on with his defaults for what its
    // records do not say: never left ended for want of them
    let ran = if matches!(source, Source::Ended) { ran.unsaid_as_unset() } else { ran };
    let carried = carried_as(&app.cfg().launchers, launcher, &ran).map_err(|why| TakeOverFailed::NotInMode { why: why.said() })?;
    if !matches!(source, Source::Ended) {
        let current = checked(&app.read(), &app.cfg(), id)?;
        if current.session.agent.harness != session.agent.harness || current.cwd != *cwd || current.session.agent.pid != session.agent.pid {
            return Err(TakeOverFailed::NoProcess);
        }
    }
    #[cfg(windows)]
    if session.agent.harness == crate::adapters::AGY_HARNESS && let Source::Process(pid) = source {
        if crate::adapters::agy_owner(id) != Some(*pid) {
            return Err(TakeOverFailed::NoProcess);
        }
        if !app.read().find(id).is_some_and(|s| s.waiting) {
            return Err(TakeOverFailed::Busy);
        }
    }
    // ending it signs it off: written down first is the team it goes back to, by whoever put it there
    app.change().put(id, &session.team, session.moved.unwrap_or(Mover::Tower));
    // ask it to end, and wait for it to be gone: two processes must never run one session, so the one the
    // tower holds can only start once this one has ended
    let restore = if let Source::Session(release) = *source {
        let id = id.to_string();
        tokio::task::spawn_blocking(move || release(&id)).await
            .map_err(|_| TakeOverFailed::DidNotEnd)?
            .map_err(|why| TakeOverFailed::NotInMode { why })?
    } else { None };
    if let Source::Process(pid) = source
        && edges::procs::end_and_wait_within(&*app.procs, *pid, TAKEN_OVER_ENDS_WITHIN).await.is_err()
    {
        return Err(TakeOverFailed::DidNotEnd);
    }
    // kept with it, so it is carried on with the same each time, after a restart too
    let mut kept = Kept { id: id.to_string(), cwd: cwd.clone(), launcher: launcher.clone(), model: carried.model, effort: carried.effort, session: Some(id.to_string()), mode: carried.mode, back: None, deny: Vec::new(), sleeping: false, extra: BTreeMap::new() };
    // ending it signed it off; it reports in again from the new process, under the same id
    let started = match carrier.start(app, &kept).await {
        Ok(started) => started,
        Err(e) => {
            log(format!("{} could not be carried on: {e}", short_id(id)));
            if let Some(restore) = restore && matches!(tokio::task::spawn_blocking(restore).await, Ok(Ok(()))) {
                return Err(TakeOverFailed::NotInMode { why: format!("Its original session was reopened. {}", e.said()) });
            }
            return Err(TakeOverFailed::NotCarriedOn { why: e.said() });
        }
    };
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
                s.holder_pid = started.pid;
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
    Ok(())
}

/// Carry on here, held, a session that moved from another of his computers: its tool's files for it are in place
/// already, under the id it had there. Started as a take-over carries one on (`kept` says with what), and on the
/// radio from the moment it is there, before it reports in. Err is what he is told.
pub(in crate::tower) async fn carry_on_moved(app: &Arc<App>, mut kept: Kept, harness: &str) -> Result<(), String> {
    if !a_team_can_hold(&app.read(), &kept.cwd) {
        return Err(Say::NoTeam(Unteamed::NotStarted).said());
    }
    let started = spawn(app, &kept, false).await.map_err(|e| {
        log(format!("{} could not be carried on: {e}", short_id(&kept.id)));
        e.said()
    })?;
    kept.session = started.session.or(kept.session);
    starting::apply_extra(&kept.id, &kept.extra).await;
    let taken = {
        let mut inner = app.change();
        learn(app, &mut inner, &kept.launcher, started.offers);
        inner.held.retain(|k| k.id != kept.id);
        inner.held.push(kept.clone());
        let agent = Agent { id: kept.id.clone(), harness: harness.into(), cwd: Some(kept.cwd.clone()), name: None, title: None, pid: None, deliver: Some(Deliver::Held), meta: Default::default() };
        let taken = inner.check_in(&agent).is_some();
        if let Some(s) = inner.session(&kept.id) {
            s.holder_pid = started.pid;
            s.waiting = true;
        }
        inner.tell();
        taken
    };
    if !taken {
        end(app, &kept.id).await;
        return Err(Say::NoTeam(Unteamed::NotStarted).said());
    }
    log(format!("carried on {}, moved from another computer", short_id(&kept.id)));
    Ok(())
}
