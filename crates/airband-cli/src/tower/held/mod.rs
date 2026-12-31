//! Agents the tower runs itself. An agent he starts in a terminal belongs to that terminal: the tower can only
//! leave it a message from outside, which the agent treats as such. One started here is a process whose input
//! the tower holds, so what he says is written there as his own turn, with nothing around it, and waits its
//! turn in the agent's own queue.
//!
//! Nothing here knows which agent tool it is. The launcher (a tool's row, or one of his own in the settings)
//! says what program to run and which of the two kinds of driver its holder uses (`held.by`): a program that
//! reads a message a line and reports by itself, or one that speaks the Agent Client Protocol. The tower says
//! the same few things to either holder (`hold::Tell`).
//!
//! Each runs in a holder of its own (`airband hold`), a process apart from the tower that keeps the program
//! and its input open and listens on a socket. The tower writes there. So an agent goes on working while the
//! tower is restarted or updated; the tower that starts finds the socket again. Every one is also remembered,
//! so one whose holder has gone (the computer was restarted) is carried on from where its session was.
use super::*;
use edges::holder::{say, socket, status};

mod back;
mod carry;
mod keyboard;
pub(super) mod mail;
pub(super) mod history;
pub(super) mod handoff;
pub(super) mod recorded;
mod sleep;
mod starting;
#[cfg(test)]
use carry::*;
use starting::*;
pub(super) use carry::{being_taken_over, can_take_over, carried_as, carried_on, carry_on, carry_on_ended_by_restart, carry_on_moved, holder_for, kept_for_take_over, take_over};
pub(in crate::tower) use sleep::{retire_wedged, sleep_idle};
pub(super) use starting::{New, ask_menu, start_as};
#[cfg(test)]
pub(super) use starting::start;
pub(super) use keyboard::{after_keyboard, kept_at_keyboard};
pub(super) use back::{Report, end_copies, give_back, gives_back, pass_on, say_back, sorted};
pub(super) use crate::hold::NotStarted;

/// One held agent, as remembered across restarts.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Kept {
    /// Its session's id, which is also its agent id.
    pub(super) id: String,
    pub(super) cwd: String,
    /// The launcher that started it, by name.
    pub(super) launcher: String,
    /// The model and effort he asked for when he started it, if he did, or those it ran with when he took it
    /// over from his terminal: what it is set to again each time it is carried on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(in crate::tower) model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(in crate::tower) effort: Option<String>,
    /// What the agent's own tool calls its session, when that is not `id`: what carries it on, and how the
    /// tower knows a session it sees elsewhere (a tool's own server) is this agent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) session: Option<String>,
    /// The permission mode it ran in when he took it over from his terminal, by its held launcher's id for it:
    /// it is carried on in that mode every time (`Launcher::with_mode`, or the mode an agent of the Agent Client
    /// Protocol is set to). Nothing for one started here, which runs in whatever its tool starts in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(in crate::tower) mode: Option<String>,
    /// He has taken its session back to a terminal of his own: its held copy is only waited for to end, and
    /// takes none of his words (`back`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(in crate::tower) back: Option<back::Back>,
    /// The tools it is kept from, by its tool's own names, whatever its mode: an agent in memory's `never`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(in crate::tower) deny: Vec<String>,
    /// Its holder was closed while idle: the chat stays on the radio and revives on the next turn.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(in crate::tower) sleeping: bool,
    /// Other settings kept across sleep and restart (such as Plan or Speed), keyed by the holder's setting id.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(in crate::tower) extra: BTreeMap<String, String>,
}

/// Is this session, as its own tool calls it, an agent the tower holds? Asked by a watcher that sees every
/// session of its tool, so that one the tower runs is reported by its driver and by nothing else.
pub(super) fn holds(inner: &Inner, session: &str) -> bool {
    inner.held.iter().any(|k| k.session.as_deref() == Some(session) && k.back.is_none())
}

/// Resolve a transcript-only roster entry to the unique held session that owns it.
pub(super) fn delivery_owner<'a>(inner: &'a Inner, target: &Session) -> Option<&'a Session> {
    if target.agent.deliver.is_some() { return None; }
    let mut owners = inner.held.iter()
        .filter(|k| k.back.is_none() && k.session.as_deref() == Some(target.agent.id.as_str()))
        .filter_map(|k| inner.find(&k.id))
        .filter(|s| s.agent.harness == target.agent.harness && s.agent.deliver == Some(Deliver::Held));
    let owner = owners.next()?;
    owners.next().is_none().then_some(owner)
}

/// What a new agent of this launcher can be started on. A program started with arguments takes what its row
/// lists. One that speaks the Agent Client Protocol says for itself each time a session of its opens, and what
/// it last said is what is offered; until the first of its agents has said, nothing is (what he names goes to
/// the agent as he said it, and one it does not have is refused when it starts).
/// How often the launchers whose agents say their own settings are asked what a new one can be set to, so a new
/// agent is offered the tool's own list after a restart, on a computer none of its agents has run on, and when
/// the tool adds a model.
pub(super) const ASK_MENUS_EVERY: Duration = Duration::from_secs(12 * 3600);

/// Keep what a launcher said a new agent can be set to, as if it had just been asked.
#[cfg(test)]
pub(super) fn learn_menu(app: &App, name: &str, offers: airband_core::tools::Offers) {
    learn_asked(app, &mut app.change(), name, offers);
}

/// Keep what one of a launcher's agents said as it opened.
#[cfg(test)]
pub(super) fn learn_from_chat(app: &App, name: &str, offers: airband_core::tools::Offers) {
    learn(app, &mut app.change(), name, offers);
}

/// Ask every launcher whose agents say their own settings what a new one can be set to, when its tool is on this
/// computer (its row's program is found): nothing is fetched for a tool he does not have.
pub(super) async fn ask_menus(app: &Arc<App>) {
    let path = crate::programs::own_path();
    let names: Vec<String> = app
        .cfg()
        .launchers
        .iter()
        .filter(|(_, l)| l.says_its_settings() && crate::programs::found(&crate::adapters::row_says(&l.harness, airband_core::catalog::ToolKey::Program), &path).is_some())
        .map(|(n, _)| n.clone())
        .collect();
    for name in names {
        if let Err(why) = ask_menu(app, &name).await {
            log(format!("{name}: could not ask what its agents can be set to: {why}"));
        }
    }
}

pub(super) fn offers(inner: &Inner, name: &str, launcher: &config::Launcher) -> airband_core::tools::Offers {
    if launcher.says_its_settings() { inner.menus.get(name).cloned().unwrap_or_default() } else { launcher.offers() }
}

/// Tell a held agent's holder something.
async fn tell_holder(kept: &Kept, tell: crate::hold::Tell) -> Result<(), String> {
    edges::holder::tell(&kept.id, tell).await
}

/// A session id of the usual shape, made here so the agent is known by it before it has said a word.
pub(super) fn new_id() -> String {
    airband_core::encode::uuid_v4()
}

/// Whether this agent is one the computer's restart ended that only he starts again: nothing a schedule or
/// another agent sends it starts it. So unless he has turned on bringing chats back after a restart
/// (`airband resume on`): a computer that restarted because it was overloaded would otherwise start every chat
/// a schedule or another agent has words for, at once, and go down again.
pub(in crate::tower) fn waits_for_him(app: &App, id: &str) -> bool {
    !app.cfg().resume_terminal_chats && app.read().find(id).is_some_and(|s| s.unstarted && s.agent.deliver == Some(Deliver::Held))
}
/// What is said of one that [`waits_for_him`], to whatever had words for it.
pub(in crate::tower) const WAITS_FOR_HIM: &str = "its chat has not been started since its computer restarted, and only the user starts it";

/// Give a held agent one message of his as its next turn. One whose process has gone (the computer restarted,
/// or it crashed) is carried on first.
pub(super) async fn tell(app: &Arc<App>, id: &str, text: &str, lines: &[String]) -> Result<(), String> {
    let receipt = deliver::receipt();
    // A fast holder can report that it took the message before its socket answers.
    if !lines.is_empty() {
        app.change().receipts.insert(receipt.clone(), lines.to_vec());
    }
    let result = told_under(app, id, text, &receipt).await;
    if result.is_err() {
        app.change().receipts.remove(&receipt);
    }
    result
}
async fn told_under(app: &Arc<App>, id: &str, text: &str, receipt: &str) -> Result<(), String> {
    // Replacing or reviving its holder and delivering a turn are one at a time.
    let reviving = app.reviving.one_at_a_time(id);
    let _one = reviving.lock().await;
    take_back(app, id).await;
    let kept = app.read().kept_held(id).ok_or_else(|| Say::NoLongerHeld.said())?;
    refresh_login(app, &kept, false, false).await?;
    let missing = app.read().find(id)
        .filter(|s| s.scheduled_recovery && s.scheduled.is_some() && s.agent.harness == crate::adapters::tools::claude_code::HARNESS)
        .and_then(|s| s.holder_pid).map(|pid| crate::hold::missing_resume(id, pid))
        .filter(|file| airband_io::files::read_bytes(file).is_ok_and(|v| v.as_deref() == Some(b"missing".as_slice())));
    if let Some(file) = &missing {
        if !can_reopen(app, &kept).await {
            return Err("Cannot confirm that the previous scheduled session ended.".into());
        }
        // No native conversation to resume. Use the same Airband id, launcher
        // and settings, supplying the recorded history without a summary turn.
        starting::reopen(app, &kept, true).await?;
        airband_io::files::remove(file).ok();
    }
    let context = app.read().find(id).and_then(|s| s.recorded.as_ref()).and_then(|r| r.first_message(text));
    let words = || crate::hold::Tell::Say(context.as_deref().unwrap_or(text).to_owned(), receipt.to_owned());
    // Once a byte may have reached the tool, a missing answer is not
    // permission to start another copy and send the same task again.
    let result = match edges::holder::queued(id, words(), || true).await {
        Err(_) if missing.is_none() && can_reopen(app, &kept).await => {
            revive(app, &kept).await?;
            edges::holder::queued(id, words(), || true).await?
        }
        result => result?,
    };
    if result.is_none() {
        return Err("The handoff was not confirmed. Check the conversation before retrying.".into());
    }
    if context.is_some() && let Some(recorded) = app.change().session(id).and_then(|s| s.recorded.as_mut()) {
        recorded.delivered();
    }
    Ok(())
}

/// Under the session's launch lock. A slow connection, a pending stop,
/// or a live recorded process is never a reason to start another holder.
async fn can_reopen(app: &Arc<App>, kept: &Kept) -> bool {
    if !edges::holder::absent(&kept.id).await { return false; }
    let inner = app.read();
    inner.held.contains(kept) && !inner.restarting.contains(&kept.id)
        && inner.find(&kept.id).is_some_and(|s| {
            !s.interrupting && s.agent.deliver == Some(Deliver::Held)
                && (kept.sleeping || s.processes_gone(app))
        })
}

/// The tower has reserved this turn and holds the same lock as a manual restart.
/// Finish a login change here, before sending any words, so an active turn can
/// finish and a queued one goes to the new account exactly once.
async fn refresh_login(app: &Arc<App>, kept: &Kept, after_limit: bool, auto_switched: bool) -> Result<bool, String> {
    let cfg = app.cfg();
    let Some(launcher) = cfg.launchers.get(&kept.launcher) else { return Ok(false) };
    match &launcher.held {
        Some(config::Held::Acp { .. }) => {
            let Some(session) = kept.session.as_deref() else { return Ok(false) };
            let Some(current) = crate::adapters::launch_login(&launcher.harness) else { return Ok(false) };
            match status(&kept.id).await {
                Ok(crate::hold::State::Ready { session: Some(open), login, .. }) if open == session => {
                    // An older holder is replaced on the next delivery. Only a known
                    // change of account (or a just-completed auto-switch) can resume a turn without a new message.
                    if login.as_ref() == Some(&current) || (after_limit && !auto_switched && login.is_none()) {
                        return Ok(false);
                    }
                    close_holder(kept).await?;
                    revive(app, kept).await?;
                    Ok(true)
                }
                // The normal delivery path already carries on a missing holder.
                Err(edges::holder::Unanswered::NotThere(_)) if auto_switched && can_reopen(app, kept).await => {
                    revive(app, kept).await?;
                    Ok(true)
                }
                Err(edges::holder::Unanswered::NotThere(_)) => Ok(false),
                Err(e) => Err(e.to_string()),
                _ => Err("Could not confirm the open conversation before sending.".into()),
            }
        }
        Some(config::Held::Lines { .. }) if auto_switched && cfg.auto_switch_accounts => {
            let current = crate::adapters::current_login(&launcher.harness);
            match status(&kept.id).await {
                Ok(crate::hold::State::Ready { login, .. }) => {
                    if current.is_some() && login == current {
                        return Ok(false);
                    }
                    close_holder(kept).await?;
                    revive(app, kept).await?;
                    Ok(true)
                }
                Err(edges::holder::Unanswered::NotThere(_)) if can_reopen(app, kept).await => {
                    revive(app, kept).await?;
                    Ok(true)
                }
                Err(edges::holder::Unanswered::NotThere(_)) => Ok(false),
                Err(e) => Err(e.to_string()),
                _ => Ok(false),
            }
        }
        _ => Ok(false),
    }
}

/// A missing process by itself is inconclusive: an older tower may have recorded
/// a different process. Ask the holder too. For a stop under way or a scheduled turn this only changes what is
/// shown, never the queue, the pending stop, the reservation or the process itself. An ordinary turn whose
/// process and holder are both gone is closed: nothing is left to end it, and until it ends everything he sends
/// waits behind it. What he sent that was never given to the agent then reopens the saved conversation; what
/// was given and not confirmed is not sent again.
pub(super) async fn check_holders(app: &Arc<App>) {
    let candidates: Vec<_> = app.read().sessions.iter()
        .filter(|s| !s.waiting && s.agent.deliver == Some(Deliver::Held))
        .filter_map(|s| Some((s.agent.id.clone(), s.agent.pid.or(s.holder_pid)?, s.observed_pid(), s.turn_ends, s.holder_missing))).collect();
    for (id, pid, observed, ends, missing) in candidates {
        if !missing && app.procs.alive_since(pid, observed) { continue; }
        let lock = app.reviving.one_at_a_time(&id);
        let Ok(_one) = lock.try_lock() else { continue };
        let gone = match edges::holder::reconnected(&id).await {
            Ok(_) => false,
            Err(edges::holder::Unanswered::NotThere(_)) if !app.procs.alive_since(pid, observed) && edges::holder::absent(&id).await => true,
            Err(_) => continue,
        };
        if missing == gone { continue; }
        let mut abandoned = false;
        let mut inner = app.change();
        if let Some(s) = inner.session(&id)
            && !s.waiting && s.agent.deliver == Some(Deliver::Held)
            && s.agent.pid.or(s.holder_pid) == Some(pid) && s.observed_pid() == observed && s.turn_ends == ends
            && (!gone || s.processes_gone(app))
        {
            s.holder_missing = gone;
            if gone {
                let why = if s.interrupting {
                    "The agent disappeared while stopping. The stop stands. Check pending messages before restarting."
                } else if s.scheduled.is_some() {
                    "The scheduled agent disappeared before reporting a result. After pending work is settled, the next scheduled turn can reopen it and check local history."
                } else {
                    abandoned = true;
                    "The agent process and its connection are gone, so its turn is closed. Message it to reopen the saved conversation. Check which messages were received."
                };
                intake::enqueue(&mut inner, &id, true, why.into(), Some(Kind::Fyi), Vec::new(), None);
            }
            inner.tell();
        }
        drop(inner);
        if abandoned && carry::turn_cut_short(app, &id) {
            log(format!("{}: its process and holder are gone, so the turn they left is closed", short_id(&id)));
            if let Some(s) = app.change().session(&id) {
                s.holder_missing = false;
            }
            release(app, &id);
        }
    }
}

/// An account reached its usage limit during a turn. When experimental auto-switch is on, switch the provider
/// once per exhaustion (deduplicated across concurrent agents) and stagger holder revivals onto the new account.
/// Also handles a manual switch made while a turn was running. Keeps the original owner of the turn and never
/// sends the original request a second time.
pub(super) async fn resume_after_limit(app: &Arc<App>, agent: &Agent, resets: Option<&airband_core::failure::Resets>) -> bool {
    let id = &agent.id;
    let eligible = || {
        let inner = app.read();
        let s = inner.find(id)?;
        if s.waiting || s.interrupting || s.agent.pid != agent.pid || !s.queue.is_empty() || inner.restarting.contains(id) {
            return None;
        }
        restartable(&inner, &app.cfg(), id)
    };
    if eligible().is_none() {
        return false;
    }
    let holder_login = match status(id).await {
        Ok(crate::hold::State::Ready { login, .. }) => login,
        _ => None,
    };
    let switched = accounts::auto_switch_on_limit(app, &agent.harness, holder_login.as_deref(), resets).await;
    if switched == accounts::AutoSwitch::NoneAvailable {
        return false;
    }
    let auto_switched = matches!(switched, accounts::AutoSwitch::Switched | accounts::AutoSwitch::AlreadySwitched);
    if !auto_switched && crate::adapters::launch_login(&agent.harness).is_none() {
        return false;
    }
    let slots = accounts::resume_slots(app, &agent.harness);
    let Ok(_permit) = slots.acquire_owned().await else { return false };
    let lock = app.reviving.one_at_a_time(id);
    let _one = lock.lock().await;
    let Some(kept) = eligible() else { return false };
    if !matches!(refresh_login(app, &kept, true, auto_switched).await, Ok(true)) {
        return false;
    }
    let words = "The previous account reached its usage limit. Continue the interrupted task from this conversation. Check progress first and do not repeat completed actions.";
    tell_holder(&kept, crate::hold::Tell::Say(words.into(), deliver::receipt())).await.is_ok()
}

/// Only offer a manual check for a listed, scheduled Claude chat missing its saved holder.
/// Never take over a terminal or a chat that is being stopped, retired or replaced.
fn recheckable(inner: &Inner, id: &str) -> bool {
    inner.find(id).is_some_and(|s| s.agent.deliver == Some(Deliver::Held)
        && s.agent.harness == crate::adapters::tools::claude_code::HARNESS
        && !s.archived && !s.interrupting && s.observed_pid() != 0 && s.agent.pid.is_some_and(|pid| pid > 1))
        && !inner.is_archived(Some(id)) && !inner.is_hidden(Some(id)) && !inner.restarting.contains(id) && !being_taken_over(inner, id)
        && !inner.held.iter().any(|k| k.id == id)
}

fn scheduled_here(app: &App, id: &str) -> bool {
    app.schedules.with(|k| k.schedules.values().any(|s| !s.fresh && s.agent.as_deref() == Some(id)
        && s.harness == crate::adapters::tools::claude_code::HARNESS
        && s.state == airband_core::schedule::ScheduleState::On))
}

pub(super) fn offers_recheck(app: &App, id: &str) -> bool {
    let listed = recheckable(&app.read(), id);
    listed && scheduled_here(app, id)
}

pub(super) async fn recheck(app: &Arc<App>, id: &str) -> Result<(), String> {
    let lock = app.reviving.one_at_a_time(id);
    let Ok(_one) = lock.try_lock() else { return Err("This chat is changing. Check again shortly.".into()) };
    if !offers_recheck(app, id) { return Err("The chat changed. Open it again.".into()); }
    if !recover_holder(app, id, true).await {
        return Err("airband still can’t verify this chat. Check the running process on its computer. No second copy was started.".into());
    }
    Ok(())
}

/// A held agent the tower still lists but no longer keeps, taken back while its holder still answers: its record was
/// let go though its program ran on (its tool said its session was over, as at a usage limit, and went on). Kept
/// again under the launcher that holds its tool, carried on as its own session. True when the tower holds it now;
/// one whose holder has gone is not taken back, and is carried on as any ended agent is.
pub(in crate::tower) async fn take_back(app: &Arc<App>, id: &str) -> bool {
    recover_holder(app, id, false).await
}

async fn recover_holder(app: &Arc<App>, id: &str, manual: bool) -> bool {
    let listed = |inner: &Inner| inner.find(id).filter(|s| s.agent.deliver == Some(Deliver::Held) && (!manual || recheckable(inner, id)))
        .map(|s| (s.agent.cwd.clone().unwrap_or_default(), s.agent.harness.clone(), s.agent.pid, s.holder_pid, s.observed_pid()));
    let before = {
        let inner = app.read();
        if inner.kept_held(id).is_some() { return true; }
        listed(&inner)
    };
    let Some((cwd, harness, child, holder, observed)) = &before else { return false };
    let Ok((state, pid)) = edges::holder::identified(id).await else { return false };
    let launch::Starts::This(launcher) = holder_for(&app.cfg(), harness) else { return false };
    let mut kept = Kept { id: id.to_string(), cwd: cwd.clone(), launcher: launcher.as_str().to_string(), session: Some(id.to_string()), ..Kept::default() };
    if harness == crate::adapters::tools::claude_code::HARNESS && !matches!(state, crate::hold::State::Ready { .. }) {
        return false;
    }
    if manual && !matches!(state, crate::hold::State::Ready { launch: Some(_), .. }) { return false; }
    if let crate::hold::State::Ready { launch: Some(launch), .. } = state {
        // Never infer access from a transcript, a previous process or another chat.
        let Some(pid) = pid else { return false };
        let tool = launch.child;
        if holder.is_some_and(|old| old != pid) || !restore_launch(&mut kept, harness, *child, *launch)
            || !edges::procs::same_launch(app.procs.as_ref(), pid, tool, *observed).await
        {
            return false;
        }
    }
    if manual && !scheduled_here(app, id) { return false; }
    let mut inner = app.change();
    if inner.kept_held(id).is_some() { return true; }
    if listed(&inner) != before || inner.held.iter().any(|k| k.id == id) { return false; }
    if let Some(s) = inner.session(id) {
        s.holder_pid = pid.or(s.holder_pid);
        s.holder_missing = false;
        s.settings_rev.next();
    }
    inner.held.push(kept);
    inner.tell();
    log(format!("{}: its holder was still running, so it is held again", short_id(id)));
    true
}

fn restore_launch(kept: &mut Kept, harness: &str, child: Option<u32>, launch: crate::hold::ClaudeLaunch) -> bool {
    if harness != crate::adapters::tools::claude_code::HARNESS || kept.launcher != "claude-held"
        || launch.child <= 1 || Some(launch.child) != child || launch.id != kept.id
        || launch.cwd.is_empty() || launch.cwd != kept.cwd
    {
        return false;
    }
    kept.mode = launch.mode;
    kept.model = launch.model;
    kept.effort = launch.effort;
    kept.deny = launch.deny;
    true
}

/// How many of what waits go to the agent as its next turn: a command alone, or the words before the next one.
fn next_turn(queue: &[Queued]) -> usize {
    let command = |q: &Queued| q.words.starts_with('/');
    match queue.first() {
        Some(first) if command(first) => 1,
        _ => queue.iter().position(command).unwrap_or(queue.len()),
    }
}

impl Inner {
    /// Waiting for a permission is different from waiting for the next turn.
    pub(super) fn free_for_turn(&self, id: &str) -> bool {
        self.find(id).is_some_and(|s| s.waiting && !s.interrupting && s.queue.is_empty())
            && !self.mail.sending(id)
            && !self.restarting.contains(id)
            && !self.permits.values().any(|p| p.agent_id == id && p.decided.is_none() && p.question != Some(airband_core::agent::QuestionBehavior::Nonblocking))
    }

    /// Reserve before unlocking. A phone, a peer and a schedule can all see
    /// the same idle agent before the holder reports that work has started.
    pub(super) fn claim_turn(&mut self, id: &str) -> bool {
        if !self.free_for_turn(id) { return false }
        let Some(s) = self.session(id) else { return false };
        s.scheduled = None;
        s.waiting = false;
        self.no_longer_waiting(id);
        true
    }
}

/// The previous owner has settled its answer, or could not start. Phone lines
/// go first. Only an empty phone queue lets the next peer take a turn.
pub(super) fn release(app: &Arc<App>, id: &str) {
    let queued = {
        let mut inner = app.change();
        inner.end_mail(id);
        let Some(s) = inner.session(id).filter(|s| s.agent.deliver == Some(Deliver::Held)) else { return };
        s.waiting = true;
        let queued = !s.queue.is_empty();
        inner.tell();
        queued
    };
    if queued {
        let (app2, id) = (app.clone(), id.to_string());
        app.tasks.now("words kept for a held agent", async move { flush(&app2, &id).await });
    }
}

/// Persist a queued delivery before entering the holder. Only the session's
/// record of the receipt acknowledges it. The test transport can acknowledge
/// synchronously as well.
pub(in crate::tower) async fn send_queued(app: &Arc<App>, id: &str, words: &str, receipt: &str, lines: &[String]) -> Result<bool, String> {
    if app.deliverer.is_some() {
        return deliver::deliver(app, &Deliver::Held, id, words, lines).await.map(|r| r == deliver::Took::Has);
    }
    let lock = app.reviving.one_at_a_time(id);
    let _one = lock.lock().await;
    take_back(app, id).await;
    let kept = app.read().kept_held(id).ok_or_else(|| Say::NoLongerHeld.said())?;
    refresh_login(app, &kept, false, false).await?;
    let context = app.read().find(id).and_then(|s| s.recorded.as_ref()).and_then(|r| r.first_message(words));
    let tell = || crate::hold::Tell::Say(context.as_deref().unwrap_or(words).to_owned(), receipt.to_owned());
    let current = || {
        let phone = app.read().mail.matches(id, receipt);
        phone || peers::awaiting(app, id, receipt)
    };
    let result = match edges::holder::queued(&kept.id, tell(), current).await {
        Err(_) if current() && can_reopen(app, &kept).await => {
            revive(app, &kept).await?;
            edges::holder::queued(&kept.id, tell(), current).await?
        }
        result => result?,
    };
    match result {
        Some(()) => {
            if context.is_some() && let Some(recorded) = app.change().session(id).and_then(|s| s.recorded.as_mut()) {
                recorded.delivered();
            }
        }
        None => log(format!("{}: uncertain handoff, waiting for the original receipt", short_id(id))),
    }
    Ok(false)
}

/// Save the claim separately from the replaceable session before the first
/// possible handoff. A failed write leaves the original batch in front.
pub(super) async fn flush(app: &Arc<App>, id: &str) {
    let receipt = deliver::receipt();
    let Some((words, lines)) = app.change().reserve_mail(id, &receipt) else { return };
    let tower = app.clone();
    let saved = tokio::task::spawn_blocking(move || tower.saver.flush()).await.unwrap_or(false);
    let result = if saved {
        send_queued(app, id, &words, &receipt, &lines).await
    } else {
        Err("the queue could not be saved".into())
    };
    let mut inner = app.change();
    match result {
        Ok(true) => { inner.accept_mail(id, &receipt, now_ms()); }
        Ok(false) => {}
        Err(why) => {
            log(format!("{}: could not pass on queued words: {why}", short_id(id)));
            inner.return_mail(id, &receipt);
        }
    }
    inner.tell();
}

/// What this computer's settings say of the agents the tower runs or could run: the tools a launcher here carries
/// on (for taking one over, [`carried_on`]), and the launchers with a way to stop what their agent is doing.
/// Read from the settings once for each answer that needs them.
#[derive(Debug, Clone, Default)]
pub(in crate::tower) struct Holding {
    pub(in crate::tower) carried: Vec<String>,
    pub(in crate::tower) stoppable: Vec<String>,
    /// Every launcher here, by name: how each carries a session on in a terminal of his own.
    pub(in crate::tower) launchers: BTreeMap<String, config::Launcher>,
}

impl Holding {
    pub(in crate::tower) fn of(cfg: &config::Config) -> Holding {
        // a program that reads lines can be stopped only if its launcher says what line stops it
        let stoppable = cfg.launchers.iter().filter(|(_, l)| !matches!(l.held.as_ref(), None | Some(config::Held::Lines { stop: None, .. }))).map(|(name, _)| name.clone()).collect();
        Holding { carried: carried_on(cfg), stoppable, launchers: cfg.launchers.clone() }
    }
}

/// Whether he can stop what this agent is doing from a radio, and why not: the one rule
/// ([`airband_core::radio::rules::stops`]), which the roster says of every agent and [`stop`] keeps to.
pub(in crate::tower) fn stops(inner: &Inner, s: &Session, holding: &Holding) -> Result<(), airband_core::radio::rules::CannotStop> {
    let kept = if s.agent.deliver == Some(Deliver::Held) { inner.kept_held(&s.agent.id) } else { None };
    let has_a_stop = kept.as_ref().is_some_and(|k| holding.stoppable.contains(&k.launcher));
    airband_core::radio::rules::stops(kept.is_some(), has_a_stop, !s.waiting)
}

/// Stop what a held agent is doing, now. What he said to it meanwhile is then read together as its next turn.
pub(super) async fn stop(app: &Arc<App>, id: &str, queued: Option<&str>) -> Result<(), String> {
    // every asking is logged with how it came out: a stop that did nothing was not told from one never asked
    let started = std::time::Instant::now();
    let (how, result) = match queued {
        Some(line) => match say_within_turn(app, id, line).await {
            Some(said) => ("within its turn", said),
            // asked again for a line already given within its turn and not yet read: it is on a long step, and
            // he will not wait for it. The turn is stopped, and the tool reads what it was given next.
            None if app.read().mail.given(id, line) => ("stopping its turn for a line it has not read", stop_turn(app, id, None, None).await),
            None => ("stopping its turn", stop_turn(app, id, queued, None).await),
        },
        None => ("stop", stop_turn(app, id, queued, None).await),
    };
    let line = queued.map(|l| format!(" for line {}", short_id(l))).unwrap_or_default();
    let came = match &result {
        Ok(()) => "taken".to_string(),
        Err(why) => format!("refused ({why})"),
    };
    log(format!("{}: stop asked{line}, {how}: {came}, {} ms", short_id(id), started.elapsed().as_millis()));
    result
}

/// Send now, for an agent whose tool reads what it is given between the steps of a turn: his message goes into
/// the turn it is in, and nothing it is running is stopped. None for any other agent, and for a message that
/// cannot go this way: its turn is then stopped for it, as before.
async fn say_within_turn(app: &Arc<App>, id: &str, line: &str) -> Option<Result<(), String>> {
    let receipt = deliver::receipt();
    let (words, claimed) = {
        let mut inner = app.change();
        let reads = inner.find(id).is_some_and(|s| s.agent.harness == crate::adapters::tools::claude_code::HARNESS)
            && inner.kept_held(id).is_some_and(|k| matches!(app.cfg().launchers.get(&k.launcher).and_then(|l| l.held.as_ref()), Some(config::Held::Lines { .. })));
        // within another agent's turn his words would be answered to that agent: that turn is stopped instead
        if !reads || peers::owns_turn(app, id) { return None }
        inner.reserve_within_turn(id, line, &receipt)?
    };
    let lines: Vec<String> = claimed.iter().map(|q| q.line.clone()).collect();
    let tower = app.clone();
    let saved = tokio::task::spawn_blocking(move || tower.saver.flush()).await.unwrap_or(false);
    let result = if saved { send_queued(app, id, &words, &receipt, &lines).await } else { Err("the queue could not be saved".into()) };
    let said = {
        let mut inner = app.change();
        let said = match result {
            // written, or perhaps written: the claim stands under its receipt until the tool says it read it
            Ok(taken) => {
                if taken { inner.accept_mail(id, &receipt, now_ms()); }
                log(format!("{}: send now, {} lines given within its turn", short_id(id), lines.len()));
                Ok(())
            }
            // an error is said only of what was not written
            Err(why) => {
                log(format!("{}: could not give queued words within its turn: {why}", short_id(id)));
                inner.put_back(id, &receipt, claimed);
                Err("The message is still queued. Try again.".into())
            }
        };
        inner.tell();
        said
    };
    // its turn ended meanwhile: what was put back goes as its next
    if said.is_err() && app.read().find(id).is_some_and(|s| s.waiting && !s.queue.is_empty()) {
        flush(app, id).await;
    }
    Some(said)
}

/// A peer has a separate queue. It can ask for the same stop as Send Now,
/// but it cannot take the place of the user's own messages.
pub(super) async fn stop_for_peer(app: &Arc<App>, id: &str, turn_ends: u64, queued: impl Fn() -> bool + Sync) -> Result<(), String> {
    stop_turn(app, id, None, Some((turn_ends, &queued))).await
}

async fn stop_turn(app: &Arc<App>, id: &str, queued: Option<&str>, peer: Option<(u64, &(dyn Fn() -> bool + Sync))>) -> Result<(), String> {
    // Serialize the check and stop with handing the next turn to this holder. A late
    // request for a line already sent or taken back must never stop the next turn.
    let started = std::time::Instant::now();
    let lock = app.reviving.one_at_a_time(id);
    let turn = lock.lock().await;
    if peer.is_some_and(|(_, still_queued)| !still_queued()) { return Ok(()) }
    let (kept, questions, reports_end, stopping) = {
        let mut inner = app.change();
        let s = inner.find(id).cloned().ok_or_else(|| Say::NotRunning.said())?;
        if let Some((ends, _)) = peer && (s.turn_ends != ends || s.waiting || s.interrupting || !s.queue.is_empty() || inner.restarting.contains(id)) {
            return Ok(());
        }
        if let Some(line) = queued {
            let Some(position) = s.queue.iter().position(|q| q.line == line) else {
                log(format!("{}: send now did nothing: line {} is no longer in its queue", short_id(id), short_id(line)));
                return Ok(());
            };
            if position >= next_turn(&s.queue) {
                return Err("A command ahead of this message needs its own turn.".into());
            }
        }
        if s.agent.deliver == Some(Deliver::Held) && inner.kept_held(id).is_none() {
            return Err(Say::NoLongerHeld.said());
        }
        stops(&inner, &s, &Holding::of(&app.cfg())).map_err(|why| why.said().to_string())?;
        let kept = inner.kept_held(id).ok_or_else(|| Say::NoLongerHeld.said())?;
        // A question accepted by an older adapter may still await an answer after this turn is interrupted.
        // Snapshot only the requests that already existed before sending Stop.
        let questions = inner.permits.iter().filter(|(_, p)| p.agent_id == id && p.question.is_some() && p.decided.is_none()).map(|(key, _)| key.clone()).collect::<Vec<_>>();
        // Claude Code's line driver acknowledges writing the interrupt.
        // Its Interrupt hook, like ACP's turn end, arrives later. Releasing
        // the phone queue now would let that late stop release the next turn.
        let reports_end = s.agent.harness == crate::adapters::tools::claude_code::HARNESS
            || matches!(app.cfg().launchers.get(&kept.launcher).and_then(|l| l.held.as_ref()), Some(config::Held::Acp { .. }));
        if reports_end && let Some(s) = inner.session(id) {
            if s.interrupting {
                log(format!("{}: stop did nothing: one is already under way", short_id(id)));
                return Err("It is already stopping.".into());
            }
            s.interrupting = true;
        }
        // Claude Code gets an 8 s retry and 20 s overdue timeout. ACP handles its own 8 s / 20 s cancel
        // watchdog inside the holder; the tower keeps a 45 s safety net so `interrupting` can never stay
        // stuck forever if the holder itself hangs.
        let claude_stop = reports_end && s.agent.harness == crate::adapters::tools::claude_code::HARNESS;
        let stop_watch = reports_end.then_some((s.turn_ends, claude_stop));
        (kept, questions, reports_end, stop_watch)
    };
    let stop = if queued.is_some() || peer.is_some() { crate::hold::Tell::SendNow } else { crate::hold::Tell::Stop };
    if tell_holder(&kept, stop).await.is_err() {
        if let Some(s) = app.change().session(id) {
            s.interrupting = false;
        }
        return Err("Its process has gone.".into());
    }
    log(format!("stop requested for {}", short_id(id)));
    // A line-based tool need not report a stop.
    {
        let mut inner = app.change();
        for key in questions {
            if let Some(request) = inner.permits.get_mut(&key) {
                request.question = Some(airband_core::agent::QuestionBehavior::Nonblocking);
            }
        }
        if !reports_end && let Some(s) = inner.session(id) {
            s.scheduled = None;
            s.turn_ends += 1;
            s.waiting = true;
            s.doing = None;
            s.subagents = 0;
        }
    }
    app.kick.notify_one();
    // its holder has written the stop to it (it said `taken`), and writes what comes next behind it: the program
    // reads the stop first, so what he said meanwhile can go at once
    drop(turn);
    if let Some((ends, claude_stop)) = stopping {
        let (app, id, kept) = (app.clone(), id.to_string(), kept.clone());
        tokio::spawn(async move {
            if claude_stop {
                tokio::time::sleep(STOP_AGAIN).await;
                if !still_stopping(&app, &id, ends) { return }
                log(format!("{}: its tool has not reported the stop: asked again", short_id(&id)));
                tell_holder(&kept, crate::hold::Tell::Stop).await.ok();
                tokio::time::sleep(STOP_OVERDUE.saturating_sub(STOP_AGAIN)).await;
                stop_overdue(&app, &id, ends);
            } else {
                tokio::time::sleep(ACP_STOP_OVERDUE).await;
                stop_overdue(&app, &id, ends);
            }
        });
    }
    if reports_end { return Ok(()) }
    if peer.is_some() {
        peers::turn_ended(app, id, peers::TurnEnd::Stopped { failed: true });
    }
    let stopped = started.elapsed();
    flush(app, id).await;
    if let Some(line) = queued {
        let waiting = app.read().find(id).is_some_and(|s| s.queue.iter().any(|q| q.line == line));
        log(format!("{}: send now, stop {} ms, flush {} ms, still queued {waiting}", short_id(id), stopped.as_millis(), started.elapsed().saturating_sub(stopped).as_millis()));
        if waiting { return Err("The message is still queued. Try again.".into()) }
    }
    Ok(())
}

/// How long after a stop its tool is asked again, and how long until the stop is taken as done without its word.
const STOP_AGAIN: std::time::Duration = std::time::Duration::from_secs(8);
const STOP_OVERDUE: std::time::Duration = std::time::Duration::from_secs(20);
/// Tower-side safety net for ACP stops (past the holder's own 20 s cancel timeout and busy-retry window).
const ACP_STOP_OVERDUE: std::time::Duration = std::time::Duration::from_secs(45);

/// Whether the stop asked of this turn is still waiting for its tool to say the turn ended.
fn still_stopping(app: &Arc<App>, id: &str, ends: u64) -> bool {
    app.read().find(id).is_some_and(|s| s.interrupting && !s.waiting && s.turn_ends == ends)
}

/// A tool that reports the end of a stopped turn did not: the stop was written to it twice and nothing came
/// back. The turn is taken as stopped, as it is at once for a tool that never reports, so what he said
/// meanwhile goes to it. Left waiting on that word, the agent stayed at work for good, everything he sent it
/// stayed queued, and every later Stop and Send now did nothing.
fn stop_overdue(app: &Arc<App>, id: &str, ends: u64) {
    if !still_stopping(app, id, ends) { return }
    let Some(agent) = app.read().find(id).map(|s| s.agent.clone()) else { return };
    log(format!("{}: its tool did not report the stop in {} s: its turn is taken as stopped", short_id(id), STOP_OVERDUE.as_secs()));
    let stopped = Event::Stopped { why: None, ended: Some(airband_core::agent::TurnEnded::Interrupted), failure: None, resets: None };
    if let Err(e) = intake::take(app, AgentEvent::new(agent, stopped)) {
        log(format!("{}: its overdue stop was not taken: {e:?}", short_id(id)));
    }
}

/// He took back something he said that had not been delivered yet.
pub(super) fn unsend(app: &Arc<App>, line: &str) -> Result<(), String> {
    let mut inner = app.change();
    let mut held_by: Vec<String> = Vec::new();
    for s in inner.sessions.iter_mut() {
        let before = s.queue.len();
        s.queue.retain(|q| q.line != line);
        if s.queue.len() != before {
            held_by.push(s.agent.id.clone());
        }
    }
    inner.mail.withdraw(line, &mut held_by);
    if held_by.is_empty() {
        return Err("This line is no longer waiting in the queue.".into());
    }
    // taken back from the ones still waiting for it; one said to others too stands as said to them
    if let Some(e) = inner.log.iter_mut().find(|e| e.id == line) {
        let reached_others = e.to_agents.iter().any(|a| !held_by.contains(a));
        e.held = if reached_others { None } else { Some(Held::Cancelled) };
    }
    inner.touch(line);
    inner.tell();
    drop(inner);
    for id in held_by { peers::wake(app, &id); }
    Ok(())
}

impl Inner {
    /// What is kept about an agent the tower runs, by its id. Not one he has taken back to his terminal, whose
    /// held copy is only waited for to end.
    pub(super) fn kept_held(&self, id: &str) -> Option<Kept> {
        self.held.iter().find(|k| k.id == id && k.back.is_none()).cloned()
    }
}

impl Inner {
    /// The held agents kept that are no longer on the radio.
    pub(super) fn held_off_the_radio(&self) -> Vec<String> {
        let on: HashSet<&str> = self.sessions.iter().map(|s| s.agent.id.as_str()).collect();
        self.held.iter().filter(|k| !on.contains(k.id.as_str())).map(|k| k.id.clone()).collect()
    }
}

/// Whether a team could hold an agent working in this folder: the one there, or one the folder could name.
pub(super) fn a_team_can_hold(inner: &Inner, cwd: &str) -> bool {
    inner.team_at(cwd).is_some() || inner.name_for_folder(cwd).is_some()
}

pub(super) fn restartable(inner: &Inner, cfg: &config::Config, id: &str) -> Option<Kept> {
    let target = inner.find(id)?;
    let kept = inner.kept_held(id)?;
    let held = cfg.launchers.get(&kept.launcher)?.held.as_ref()?;
    let named = inner.defined_id.contains_key(id) || inner.defined_as.contains_key(id);
    let resumes = match held {
        config::Held::Lines { fresh, resume, .. } => [fresh, resume].iter().all(|args| args.iter().any(|arg| arg.contains("{id}"))),
        config::Held::Acp { .. } => kept.session.is_some(),
    };
    ((resumes || named) && target.agent.deliver == Some(Deliver::Held) && !being_taken_over(inner, id)).then_some(kept)
}

/// Replace one holder and resume the saved native conversation.
pub(super) async fn restart(app: &Arc<App>, id: &str) -> Result<(), String> {
    let app = app.clone();
    let id = id.to_string();
    // Once confirmed, finish replacing the holder even if the requesting radio disconnects.
    tokio::spawn(async move {
        let expected = {
            let mut inner = app.change();
            let kept = restartable(&inner, &app.cfg(), &id).ok_or("This chat cannot be resumed.")?;
            let owner = inner.find(&id).map(|s| (s.agent.pid, s.turn_ends));
            if !inner.restarting.insert(id.clone()) { return Err("The chat is already restarting.".into()); }
            (kept, owner)
        };
        let lock = app.reviving.one_at_a_time(&id);
        let one = lock.lock().await;
        let kept = {
            let inner = app.read();
            let owner = inner.find(&id).map(|s| (s.agent.pid, s.turn_ends));
            restartable(&inner, &app.cfg(), &id).filter(|k| k == &expected.0 && owner == expected.1)
        };
        let result = match kept {
            Some(kept) => replace_holder(&app, &kept).await,
            None => Err("The chat changed while waiting to restart. Check the current turn.".into()),
        };
        {
            let mut inner = app.change();
            inner.restarting.remove(&id);
            inner.tell();
        }
        drop(one); // delivering queued words takes this lock too
        if result.is_ok() {
            flush(&app, &id).await;
            peers::wake(&app, &id);
        }
        result
    }).await.map_err(|_| "The chat could not be restarted.".to_string())?
}

async fn close_holder(kept: &Kept) -> Result<(), String> {
    let id = &kept.id;
    tell_holder(kept, crate::hold::Tell::End).await?;
    let until = Instant::now() + Duration::from_secs(15);
    loop {
        if edges::holder::absent(id).await { break; }
        if Instant::now() >= until { return Err("The chat is still closing.".into()); }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    Ok(())
}

/// A crashed holder cannot acknowledge Stop or End. A slow one may still
/// own the conversation, so never start a second copy on a timeout.
async fn close_for_restart(app: &Arc<App>, kept: &Kept) -> Result<(), String> {
    let id = &kept.id;
    if kept.sleeping && edges::holder::absent(id).await {
        return Ok(());
    }
    let can_stop = {
        let inner = app.read();
        inner.find(id).is_some_and(|s| stops(&inner, s, &Holding::of(&app.cfg())).is_ok())
    };
    if can_stop { tell_holder(kept, crate::hold::Tell::Stop).await.ok(); }
    if let Err(why) = close_holder(kept).await {
        let gone = app.read().find(id).is_some_and(|s| s.processes_gone(app));
        if !gone || !edges::holder::absent(id).await {
            return Err(why);
        }
    }
    Ok(())
}

async fn replace_holder(app: &Arc<App>, kept: &Kept) -> Result<(), String> {
    let id = &kept.id;
    close_for_restart(app, kept).await?;
    // The interrupted process cannot finish its turn or answer its outstanding requests.
    let interrupted = {
        let mut inner = app.change();
        inner.close_permits_of(id);
        inner.drop_asks(id, Dropped::AgentGone);
        inner.session(id).and_then(|s| {
            s.at_keyboard = None;
            (!s.waiting).then(|| s.agent.clone())
        })
    };
    if let Some(agent) = interrupted {
        let event = Event::Stopped { why: None, ended: Some(airband_core::agent::TurnEnded::Interrupted), failure: None, resets: None };
        intake::take(app, AgentEvent::new(agent, event)).map_err(|_| "The interrupted turn could not be closed.")?;
    }
    // An older tower could attach multiple runs to one dead process.
    // Only the confirmed end closes those runs. Waiting triggers stay queued.
    schedules::session_ended(app, id);
    let named = {
        let inner = app.read();
        inner.defined_id.contains_key(id) || inner.defined_as.contains_key(id)
    };
    if let Err(why) = revive(app, kept).await {
        if named {
            log(format!("{}: native resume failed ({why}); reopening a fresh session for this named agent", short_id(id)));
            reopen(app, kept, true).await?;
        } else {
            return Err(why);
        }
    }
    if let Some(s) = app.change().session(id) { s.waiting = true; }
    Ok(())
}

/// Let a held agent go: its input is closed, and it ends by itself and signs off.
pub(super) async fn end(app: &Arc<App>, id: &str) -> bool {
    let kept = app.read().kept_held(id);
    let was = match &kept {
        Some(kept) => tell_holder(kept, crate::hold::Tell::End).await.is_ok(),
        None => false,
    };
    let mut inner = app.change();
    let before = inner.held.len();
    inner.held.retain(|k| k.id != id);
    was || inner.held.len() != before
}

/// He ended an agent: one the tower runs is ended by its holder; a session of a tool's own is put away by that
/// tool, and the tower then sees it is no longer open. Err is what he is told.
pub(super) async fn end_agent(app: &Arc<App>, id: &str) -> Result<(), String> {
    let owner = |s: &Session| (s.agent.pid, s.holder_pid);
    let (reached, before) = {
        let inner = app.read();
        if being_taken_over(&inner, id) { return Err("The session is being taken over. Wait for the handoff to finish.".into()); }
        (inner.find(id).map(|s| s.agent.deliver.clone()), inner.find(id).map(owner))
    };
    match reached {
        None => Err(Say::NotRunning.said()),
        Some(Some(Deliver::Held)) => {
            let lock = app.reviving.one_at_a_time(id);
            let _one = lock.lock().await;
            let same = |inner: &Inner| !being_taken_over(inner, id)
                && inner.find(id).filter(|s| s.agent.deliver == Some(Deliver::Held)).map(owner) == before;
            let kept = {
                let inner = app.read();
                if !same(&inner) { return Err("The chat changed while waiting to end it.".into()); }
                inner.kept_held(id)
            };
            // A holder can accept End, then close its child before a final
            // signoff gets through. Wait for its pipe to go away as on Restart.
            let reached = match &kept {
                Some(kept) => close_holder(kept).await.is_ok(),
                None => false,
            };
            if !reached && (!edges::holder::absent(id).await
                || (!kept.as_ref().is_some_and(|k| k.sleeping)
                    && app.read().find(id).is_some_and(|s| s.agent.pid.into_iter().chain(s.holder_pid).any(|pid| app.procs.alive(pid)))))
            {
                return Err("The agent did not confirm it ended. Its saved chat has been kept.".into());
            }
            if !same(&app.read()) { return Err("The chat changed while ending it.".into()); }
            let cleanup = kept.as_ref().and_then(|k| {
                let cfg = app.cfg();
                let launcher = cfg.launchers.get(&k.launcher)?;
                Some((crate::adapters::after_held_end(&launcher.harness)?, k.session.clone()?))
            });
            if let Some((finish, session)) = cleanup {
                tokio::task::spawn_blocking(move || finish(&session)).await.map_err(|_| "The native session could not be put away.".to_string())??;
            }
            {
                let mut inner = app.change();
                if !same(&inner) { return Err("The chat changed while ending it.".into()); }
                inner.held.retain(|k| k.id != id);
                inner.remove(id);
                inner.tell();
            }
            schedules::session_ended(app, id);
            peers::turn_ended(app, id, peers::TurnEnd::Stopped { failed: true });
            Ok(())
        }
        Some(Some(Deliver::Harness { name, session })) => {
            let ended = tokio::task::spawn_blocking(move || {
                crate::adapters::put_away(&name, &session)?;
                Ok::<_, String>(Deliver::Harness { name, session })
            }).await.map_err(|_| "That could not be done.".to_string())??;
            native_ended(app, id, &ended);
            Ok(())
        },
        Some(_) => Err("Only an agent airband runs can be ended from here.".into()),
    }
}

/// The tool confirmed it put the session away. Its next list may be only a page, so absence from
/// that list alone could never sign it off. Leave a replacement or a handoff in progress alone.
fn native_ended(app: &App, id: &str, ended: &Deliver) {
    let mut inner = app.change();
    if !being_taken_over(&inner, id) && inner.find(id).and_then(|s| s.agent.deliver.as_ref()) == Some(ended) {
        inner.remove(id);
        inner.tell();
    }
}

/// He put an agent away, or brought it back. One the tower runs is ended first, between its turns: while it
/// is working it is not put away. One in a terminal of his is only put away, and goes on running there.
pub(super) async fn archive(app: &Arc<App>, id: &str, archived: bool) -> Result<(), String> {
    shelve(app, id, archived, |inner| inner.archive(id, archived)).await
}

/// An agent whose work another session carries on is put away the same way; the named agent it ran is not.
async fn archive_replaced(app: &Arc<App>, id: &str) -> Result<(), String> {
    shelve(app, id, true, |inner| inner.archive_replaced(id)).await
}

async fn shelve(app: &Arc<App>, id: &str, archived: bool, change: impl FnOnce(&mut Inner) -> bool) -> Result<(), String> {
    let (held, working) = {
        let inner = app.read();
        match inner.find(id) {
            // one whose holder is gone has ended, whatever it was doing: it is not working
            Some(s) => (s.agent.deliver == Some(Deliver::Held), inner.kept_held(id).is_some() && inner.state_of(s, &inner.open_ids()) == airband_core::radio::AgentState::Working),
            None => (false, false),
        }
    };
    if archived && held && working {
        return Err("It is working. Archive it once it has finished, or stop it first.".into());
    }
    {
        let mut inner = app.change();
        if !change(&mut inner) {
            return Err(Say::NotRunning.said());
        }
        inner.tell();
    }
    log(format!("{}: {}", short_id(id), if archived { "archived" } else { "unarchived" }));
    if archived && held {
        end(app, id).await;
    }
    Ok(())
}

/// He removed agents he put away or hid, for good. One the tower runs is ended first; one at work is refused.
pub(super) async fn remove(app: &Arc<App>, ids: &[String]) -> Result<(), String> {
    let working: Vec<String> = {
        let inner = app.read();
        let open = inner.open_ids();
        ids.iter().filter(|id| inner.find(id).is_some_and(|s| s.agent.deliver == Some(Deliver::Held) && inner.kept_held(id).is_some() && inner.state_of(s, &open) == airband_core::radio::AgentState::Working)).cloned().collect()
    };
    if !working.is_empty() && working.len() == ids.len() {
        return Err("It is working. Remove it once it has finished, or stop it first.".into());
    }
    let ids: Vec<String> = ids.iter().filter(|id| !working.contains(id)).cloned().collect();
    let (known, held) = {
        let mut inner = app.change();
        let got = inner.remove_put_away(&ids);
        inner.tell();
        got
    };
    if known == 0 {
        return Err(Say::NotRunning.said());
    }
    for id in &held {
        end(app, id).await;
        let mut inner = app.change();
        inner.remove(id);
        inner.tell();
    }
    log(format!("{known} archived or hidden removed"));
    Ok(())
}

/// He stopped following an agent, or followed it again. Nothing about the agent changes: it is never ended, and
/// goes on running wherever it runs; only what reaches his radio does.
pub(super) fn hide(app: &Arc<App>, id: &str, hidden: bool) -> Result<(), String> {
    {
        let mut inner = app.change();
        if !inner.hide(id, hidden) {
            return Err(Say::NotRunning.said());
        }
        inner.tell();
    }
    log(format!("{}: {}", short_id(id), if hidden { "hidden" } else { "followed again" }));
    Ok(())
}

/// How long a holder whose agent signed off is given to end, before whether it still runs is asked.
const HOLDER_ENDS_WITHIN: Duration = Duration::from_secs(if cfg!(test) { 0 } else { 5 });

/// A held agent has signed off. Its tool does that when a session ends and the holder may carry on under the
/// same id (a new login, a cleared chat): while its holder still answers, it is held still, and it is let go once
/// its holder has gone.
pub(in crate::tower) async fn signed_off(app: &Arc<App>, id: &str) {
    tokio::time::sleep(HOLDER_ENDS_WITHIN).await;
    let reviving = app.reviving.one_at_a_time(id);
    let _one = reviving.lock().await;
    match edges::holder::reconnected(id).await {
        Err(edges::holder::Unanswered::NotThere(_)) if edges::holder::absent(id).await => {}
        Ok(_) => {
            log(format!("{}: signed off, but its holder runs on, so it is held still", short_id(id)));
            return;
        }
        Err(_) => return,
    }
    let mut inner = app.change();
    if inner.kept_held(id).is_some_and(|k| k.sleeping) { return; }
    if inner.find(id).is_some_and(|s| s.scheduled.is_some() || s.scheduled_recovery) { return; }
    inner.held.retain(|k| k.id != id);
    if inner.find(id).is_some_and(|s| s.agent.deliver == Some(Deliver::Held)) {
        inner.remove(id);
        inner.tell();
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_held_agents_off_the_radio_are_the_ones_not_checked_in() {
        let mut inner = Inner::default();
        let kept = |id: &str| Kept { id: id.into(), cwd: "/w".into(), launcher: "l".into(), ..Kept::default() };
        inner.held = vec![kept("on"), kept("off")];
        let on = airband_core::agent::Agent { cwd: Some("/w/shop".into()), ..crate::adapters::agent_with("on", "test") };
        inner.check_in(&on).expect("taken in");
        assert_eq!(inner.held_off_the_radio(), ["off"]);
    }
    use super::*;

    #[tokio::test]
    async fn only_a_confirmed_native_end_takes_the_same_session_off_the_roster() {
        let app = crate::tower::http::tests::app("end-native");
        let native = |session: &str| Deliver::Harness { name: "no-such-tool".into(), session: session.into() };
        let agent = airband_core::agent::Agent { cwd: Some("/w/shop".into()), deliver: Some(native("current")), ..crate::adapters::agent_with("a", "test") };
        app.change().check_in(&agent).unwrap();
        assert!(end_agent(&app, "a").await.is_err());
        assert!(app.read().find("a").is_some());
        native_ended(&app, "a", &native("earlier"));
        assert!(app.read().find("a").is_some());
        native_ended(&app, "a", &native("current"));
        assert!(app.read().find("a").is_none());
    }

    #[test]
    fn an_archived_agent_is_kept_for_him_after_it_ends_and_comes_back_when_it_asks_him_something() {
        let mut inner = Inner::default();
        let watched = airband_core::agent::Agent { cwd: Some("/w/shop".into()), ..crate::adapters::agent_with("t1", "test") };
        let held = airband_core::agent::Agent { cwd: Some("/w/shop".into()), deliver: Some(Deliver::Held), ..crate::adapters::agent_with("h1", "test") };
        inner.check_in(&watched).expect("taken in");
        inner.check_in(&held).expect("taken in");
        let roster = |inner: &Inner| inner.roster_entries(&Holding::default()).into_iter().map(|e| (e.id.to_string(), e.archived)).collect::<Vec<_>>();
        // one in his terminal is only marked: it is still on the radio, as it runs
        assert!(inner.archive("t1", true));
        assert!(inner.find("t1").is_some());
        assert_eq!(roster(&inner), [("t1".to_string(), true), ("h1".to_string(), false)]);
        // one that ended after he put it away is still listed for him, archived
        assert!(inner.archive("h1", true));
        inner.sessions.retain(|s| s.agent.id != "h1");
        assert_eq!(roster(&inner), [("t1".to_string(), true), ("h1".to_string(), true)]);
        // a report from it wakes nothing; a question brings it back, so nothing waiting on him is hidden
        assert!(inner.is_archived(Some("t1")));
        let s = inner.find("t1").cloned().unwrap();
        inner.record(Entry::said("r1".into(), &s, Some(airband_core::radio::Kind::Report), "done".into()));
        assert!(inner.find("t1").unwrap().archived);
        inner.record(Entry::said("q1".into(), &s, Some(airband_core::radio::Kind::NeedsYou), "which one?".into()));
        assert!(!inner.find("t1").unwrap().archived && !inner.is_archived(Some("t1")));
        // brought back, an ended one leaves the list
        assert!(inner.archive("h1", false));
        assert_eq!(roster(&inner), [("t1".to_string(), false)]);
        assert!(!inner.archive("nobody", true));
    }

    #[test]
    fn a_hidden_agent_runs_on_unfollowed_and_its_questions_never_bring_it_back() {
        let mut inner = Inner::default();
        let held = airband_core::agent::Agent { cwd: Some("/w/shop".into()), deliver: Some(Deliver::Held), ..crate::adapters::agent_with("h1", "test") };
        inner.check_in(&held).expect("taken in");
        let roster = |inner: &Inner| inner.roster_entries(&Holding::default()).into_iter().map(|e| (e.id.to_string(), e.hidden, e.archived)).collect::<Vec<_>>();
        assert!(inner.hide("h1", true));
        // still on the radio, as it runs: nothing about it was ended
        assert!(inner.find("h1").is_some());
        assert_eq!(roster(&inner), [("h1".to_string(), true, false)]);
        // what it says is not read out, and a question from it keeps it hidden and is not counted as waiting on him
        let s = inner.find("h1").cloned().unwrap();
        inner.record(Entry { aloud: crate::tower::aloud::Aloud::Waiting, ..Entry::said("q1".into(), &s, Some(airband_core::radio::Kind::NeedsYou), "which one?".into()) });
        assert!(inner.is_hidden(Some("h1")) && !inner.log.iter().any(|e| e.aloud.unheard()));
        assert!(inner.asking().is_empty());
        // once it has ended it is still listed, hidden, until he follows it again
        inner.sessions.retain(|s| s.agent.id != "h1");
        assert_eq!(roster(&inner), [("h1".to_string(), true, false)]);
        assert!(inner.hide("h1", false));
        assert!(roster(&inner).is_empty());
        assert!(!inner.hide("nobody", true));
    }

    #[test]
    fn a_native_roster_entry_routes_only_to_its_recorded_holder() {
        let app = crate::tower::http::tests::app("native-delivery");
        let mut inner = app.change();
        let agent = |id, deliver| airband_core::agent::Agent {
            cwd: Some("/w/shop".into()), deliver, ..crate::adapters::agent_with(id, "antigravity-cli")
        };
        inner.check_in(&agent("native", None)).unwrap();
        inner.check_in(&agent("holder", Some(Deliver::Held))).unwrap();
        let target = inner.find("native").unwrap().clone();
        assert!(delivery_owner(&inner, &target).is_none());
        inner.held.push(Kept { id: "holder".into(), session: Some("native".into()), ..Kept::default() });
        assert_eq!(delivery_owner(&inner, &target).unwrap().agent.id, "holder");
        inner.held.last_mut().unwrap().back = Some(back::Back::default());
        assert!(delivery_owner(&inner, &target).is_none());
    }

    #[test]
    fn a_command_that_waited_goes_as_a_turn_of_its_own() {
        let q = |texts: &[&str]| texts.iter().enumerate().map(|(i, t)| Queued { line: format!("l{i}"), words: t.to_string() }).collect::<Vec<_>>();
        assert_eq!(next_turn(&q(&["words", "more"])), 2, "words go together");
        assert_eq!(next_turn(&q(&["words", "/review main", "more"])), 1, "the words before the command");
        assert_eq!(next_turn(&q(&["/review main", "more"])), 1, "the command alone");
        assert_eq!(next_turn(&q(&["/compact", "/review"])), 1);
    }

    #[test]
    fn a_take_over_is_carried_on_by_a_launcher_that_holds_its_agents_though_the_usual_one_does_not() {
        let held = serde_json::json!({ "by": "lines", "fresh": [], "resume": [], "line": "{text}", "stop": "{id}" });
        let cfg = |usual: &str, launchers: serde_json::Value| crate::tower::http::tests::app_with("holder", serde_json::json!({ "launcher": usual, "launchers": launchers })).cfg();
        // his usual hands its agents off: the one that holds them carries it on
        let one = cfg("mine", serde_json::json!({ "mine": { "harness": "tool-one", "argv": ["true"] }, "held-one": { "harness": "tool-one", "argv": ["true"], "held": held } }));
        assert_eq!(holder_for(&one, "tool-one"), launch::Starts::This(LauncherId::new("held-one")));
        // his usual holds them: that one, whichever others do
        let usual = cfg("b", serde_json::json!({ "a": { "harness": "tool-one", "argv": ["true"], "held": held }, "b": { "harness": "tool-one", "argv": ["true"], "held": held } }));
        assert_eq!(holder_for(&usual, "tool-one"), launch::Starts::This(LauncherId::new("b")));
        // several hold them and none is usual: he is asked
        let several = cfg("other", serde_json::json!({ "other": { "harness": "tool-two", "argv": ["true"] }, "a": { "harness": "tool-one", "argv": ["true"], "held": held }, "b": { "harness": "tool-one", "argv": ["true"], "held": held } }));
        assert_eq!(holder_for(&several, "tool-one"), launch::Starts::Which(vec![LauncherId::new("a"), LauncherId::new("b")]));
        // none of another tool's launchers, however they are held
        assert_eq!(holder_for(&several, "tool-three"), launch::Starts::Nobody);
    }

    /// A held agent is started with what its tool's row has airband set for a program of it airband starts (Claude
    /// Code's `CLAUDE_CODE_ENTRYPOINT`, which tells its own runs from his, and the switch that keeps its runs from
    /// stopping at a question when the account Claude Code is signed in to changes).
    #[test]
    fn a_held_agent_is_started_with_what_its_tools_row_has_airband_set() {
        let held = airband_core::tools::Held::Lines { fresh: Vec::new(), resume: Vec::new(), line: "{text}".into(), stop: None, settings: Default::default() };
        let launcher = airband_core::tools::Launcher { name: "l".into(), harness: "claude-code".into(), argv: vec!["claude".into()], held: Some(held), ..Default::default() };
        let mut cfg: config::Config = serde_json::from_str(r#"{"token":"own","radio_token":"radio"}"#).unwrap();
        cfg.launchers = [("l".to_string(), launcher)].into();
        let (run, _) = holder_run(&cfg, "/bin/airband".into(), std::path::Path::new("/s/a.sock"), &kept("a", "/work/shop"), true).unwrap();
        assert!(run.set.contains(&("CLAUDE_CODE_ENTRYPOINT".into(), "airband".into())), "{:?}", run.set);
        assert!(run.set.contains(&("CLAUDE_CODE_DISABLE_ACCOUNT_DIALOG".into(), "1".into())), "{:?}", run.set);
    }

    #[test]
    fn restart_requires_the_same_native_conversation() {
        let check = |launcher: serde_json::Value, session: Option<&str>| {
            let app = crate::tower::http::tests::app_with("restart-mode", serde_json::json!({ "launchers": {"l": {"argv": ["fixture"], "harness": "fixture", "held": launcher}} }));
            let mut inner = app.change();
            let agent = Agent { cwd: Some("/w/shop".into()), deliver: Some(Deliver::Held), ..crate::adapters::agent_with("a", "fixture") };
            inner.check_in(&agent).unwrap();
            inner.held.push(Kept { session: session.map(String::from), ..kept("a", "/w/shop") });
            restartable(&inner, &app.cfg(), "a").is_some()
        };
        let lines = |resume: &[&str]| serde_json::json!({"by":"lines","fresh":["--session-id","{id}"],"resume":resume,"line":"{text}"});
        assert!(check(lines(&["--resume", "{id}"]), None));
        assert!(!check(lines(&[]), None));
        let acp = serde_json::json!({"by":"acp","program":["fixture"]});
        assert!(!check(acp.clone(), None));
        assert!(check(acp.clone(), Some("native")));
        // Named agents are always restartable even when an ACP session id was not recorded yet (reopens fresh).
        let app = crate::tower::http::tests::app_with("restart-named-acp", serde_json::json!({ "launchers": {"l": {"argv": ["fixture"], "harness": "fixture", "held": acp}} }));
        let mut inner = app.change();
        let agent = Agent { cwd: Some("/w/shop".into()), deliver: Some(Deliver::Held), ..crate::adapters::agent_with("a", "fixture") };
        inner.check_in(&agent).unwrap();
        inner.held.push(Kept { session: None, ..kept("a", "/w/shop") });
        inner.defined_id.insert("a".into(), "1122334455667788".into());
        assert!(restartable(&inner, &app.cfg(), "a").is_some());
    }

    #[tokio::test]
    async fn restarting_after_a_crash_needs_both_the_process_and_its_socket_gone() {
        let app = crate::tower::http::tests::app("restart-gone");
        let id = new_id();
        let agent = Agent { cwd: Some("/w/shop".into()), deliver: Some(Deliver::Held), pid: None, ..crate::adapters::agent_with(&id, "fixture") };
        app.change().check_in(&agent).unwrap();
        let saved = kept(&id, "/w/shop");
        assert!(close_for_restart(&app, &saved).await.is_err(), "unknown process");
        app.change().session(&id).unwrap().agent.pid = Some(std::process::id());
        assert!(close_for_restart(&app, &saved).await.is_err(), "still running");
        app.change().session(&id).unwrap().agent.pid = Some(4_000_001);
        close_for_restart(&app, &saved).await.unwrap();
    }

    // The holder takes End and exits. Its tool never sends a signoff.
    #[cfg(any(unix, windows))]
    #[tokio::test]
    async fn end_removes_a_confirmed_closed_holder_even_without_signoff() {
        use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
        let app = crate::tower::http::tests::app("end-no-signoff");
        let id = new_id();
        let agent = airband_core::agent::Agent { cwd: Some("/w/shop".into()), deliver: Some(Deliver::Held), ..crate::adapters::agent_with(&id, "test") };
        app.change().check_in(&agent).unwrap();
        app.change().held.push(kept(&id, "/w/shop"));
        let path = socket(&id);
        #[cfg(unix)]
        let listener = {
            airband_io::files::private_folder(path.parent().unwrap()).unwrap();
            tokio::net::UnixListener::bind(&path).unwrap()
        };
        #[cfg(windows)]
        let listener = tokio::net::windows::named_pipe::ServerOptions::new().first_pipe_instance(true).create(&path).unwrap();
        let holder = async move {
            #[cfg(unix)]
            let mut stream = listener.accept().await.unwrap().0;
            #[cfg(windows)]
            let mut stream = {
                listener.connect().await.unwrap();
                listener
            };
            let mut command = String::new();
            BufReader::new(&mut stream).read_line(&mut command).await.unwrap();
            assert_eq!(command.trim(), crate::hold::Tell::End.line());
            stream.write_all(b"{\"answer\":\"taken\"}\n").await.unwrap();
            tokio::time::sleep(Duration::from_millis(100)).await;
        };
        let ((), result) = tokio::join!(holder, end_agent(&app, &id));
        #[cfg(unix)]
        std::fs::remove_file(path).unwrap();
        result.unwrap();
        assert!(app.read().find(&id).is_none());
        assert!(app.read().kept_held(&id).is_none());
    }

    /// He ended a held agent whose process had already gone: nothing would ever sign it off, so it is taken off
    /// at once, and not left on his radio as one he cannot end.
    #[tokio::test]
    async fn terminal_record_ending_an_agent_whose_process_has_gone_takes_it_off() {
        let app = crate::tower::http::tests::app("end-gone");
        let agent = airband_core::agent::Agent { cwd: Some("/w/shop".into()), deliver: Some(Deliver::Held), ..crate::adapters::agent_with("h-gone", "test") };
        app.change().check_in(&agent).expect("taken in");
        app.change().held.push(Kept { id: "h-gone".into(), cwd: "/w/shop".into(), launcher: "l".into(), ..Kept::default() });
        use airband_core::schedule::{Run, RunState};
        app.schedules.with(|k| {
            for (id, state) in [("active", RunState::Running), ("duplicate", RunState::Running), ("pending", RunState::Waiting)] {
                k.open.insert(id.into(), Run { id: id.into(), schedule: id.into(), at: 1, state, ended: None, agent: Some("h-gone".into()), said: None, why: None });
            }
        });
        assert_eq!(end_agent(&app, "h-gone").await, Ok(()));
        assert!(app.schedules.with(|k| k.open.len() == 1 && k.open.contains_key("pending")));
        assert!(app.read().find("h-gone").is_none());
        assert!(app.read().kept_held("h-gone").is_none());
        // and one that is not there is said as that
        assert!(end_agent(&app, "h-gone").await.is_err());
    }

    /// A take-over he asked for is said on the roster while it is under way, and what came of it after: a
    /// failure with its typed reason, until the next one is asked.
    #[tokio::test]
    async fn a_take_over_says_on_the_roster_how_it_ended() {
        use airband_core::radio::{TakeOverFailed, TakingOver};
        let app = crate::tower::http::tests::app("take-over");
        app.change().check_in(&airband_core::agent::Agent { cwd: Some("/w/shop".into()), ..crate::adapters::agent_with("a", "no-such-tool") }).unwrap();
        let roster = |app: &Arc<App>| app.read().roster_entries(&Holding::default()).into_iter().find(|r| r.id.as_str() == "a").and_then(|r| r.taking_over);
        assert_eq!(roster(&app), None);
        // no launcher here runs this tool's agents
        assert_eq!(take_over(&app, "a"), Err(TakeOverFailed::NoLauncher { tool: "no-such-tool".into() }));
        assert_eq!(roster(&app), Some(TakingOver::Failed { why: TakeOverFailed::NoLauncher { tool: "no-such-tool".into() } }));
        // one that is not running is said as that
        assert_eq!(take_over(&app, "gone"), Err(TakeOverFailed::NotRunning));
        // under way, it says so
        app.change().taking_over.insert("a".into(), TakingOver::Taking);
        assert_eq!(roster(&app), Some(TakingOver::Taking));
        app.change().session("a").unwrap().agent.deliver = Some(Deliver::Held);
        let row = || app.read().roster_entries(&Holding::default()).into_iter().find(|r| r.id.as_str() == "a").unwrap();
        let pending = row();
        assert!(!pending.held && !pending.ends);
        said_how_it_ended(&app, "a", &Ok(()));
        let ready = row();
        assert!(ready.held && ready.ends);
    }

    /// What a take-over reads and starts, stood in for: it ran with nothing set, and its holder is there at once,
    /// or never (`fails`).
    struct StandIn {
        fails: Option<String>,
    }

    impl Carrier for StandIn {
        fn ran(&self, _agent: &Agent) -> crate::adapters::Ran {
            use crate::adapters::Said;
            crate::adapters::Ran { model: Said::Unset, effort: Said::Unset, mode: Said::Unset }
        }
        fn start<'a>(&'a self, _app: &'a Arc<App>, _kept: &'a Kept) -> edges::Boxed<'a, Result<Started, NotStarted>> {
            Box::pin(async move {
                match &self.fails {
                    Some(why) => Err(why.clone().into()),
                    None => Ok(Started { pid: None, session: None, offers: Default::default() }),
                }
            })
        }
    }

    fn stand_in() -> Arc<dyn Carrier> {
        Arc::new(StandIn { fails: None })
    }

    /// A process that takes as long as the test likes to end once asked: alive until `gone`.
    #[derive(Default)]
    struct Slow {
        asked: std::sync::atomic::AtomicBool,
        gone: std::sync::atomic::AtomicBool,
    }

    impl edges::procs::Procs for Slow {
        fn alive(&self, _pid: u32) -> bool {
            !self.gone.load(std::sync::atomic::Ordering::SeqCst)
        }
        fn terminate(&self, _pid: u32) {
            self.asked.store(true, std::sync::atomic::Ordering::SeqCst);
        }
        fn start_apart(&self, _run: edges::procs::Run) -> Result<(), String> {
            Ok(())
        }
        fn run(&self, run: edges::procs::Run) -> edges::Boxed<'static, std::io::Result<std::process::Output>> {
            edges::procs::FakeProcs::ending_after(Some(0)).run(run)
        }
        fn run_here(&self, _run: edges::procs::Run) -> bool {
            true
        }
    }

    #[tokio::test]
    async fn an_ordinary_turn_whose_process_and_holder_are_gone_is_closed_so_what_he_sends_is_not_left_waiting() {
        use std::sync::atomic::Ordering;
        let procs = Arc::new(Slow::default());
        let app = terminal_agent("missing-holder-turn", procs.clone(), None);
        let id = config::random_hex(16);
        let old = Agent { cwd: Some("/w/shop".into()), pid: Some(42), deliver: Some(Deliver::Held), ..crate::adapters::agent_with(&id, "test") };
        app.change().check_in(&old).unwrap();
        app.change().session(&id).unwrap().waiting = false;
        check_holders(&app).await;
        assert!(!app.read().find(&id).unwrap().waiting, "while its process is there, the turn is its own");
        procs.gone.store(true, Ordering::SeqCst);
        check_holders(&app).await;
        let inner = app.read();
        let s = inner.find(&id).unwrap();
        assert!(s.waiting && !s.holder_missing && !s.interrupting);
        assert_eq!(inner.log.iter().filter(|e| e.notice && e.full.contains("its turn is closed")).count(), 1);
    }

    #[tokio::test]
    async fn a_stop_its_tool_never_reports_is_taken_as_done_so_later_words_and_stops_are_not_left_waiting() {
        let app = terminal_agent("overdue-stop", Arc::new(Slow::default()), None);
        let id = config::random_hex(16);
        let agent = Agent { cwd: Some("/w/shop".into()), pid: Some(42), deliver: Some(Deliver::Held), ..crate::adapters::agent_with(&id, "test") };
        app.change().check_in(&agent).unwrap();
        let ends = {
            let mut inner = app.change();
            let s = inner.session(&id).unwrap();
            (s.waiting, s.interrupting) = (false, true);
            s.turn_ends
        };
        // a stop for a turn that has ended since is not this one's
        stop_overdue(&app, &id, ends + 1);
        assert!(app.read().find(&id).unwrap().interrupting);
        stop_overdue(&app, &id, ends);
        let inner = app.read();
        let s = inner.find(&id).unwrap();
        assert!(s.waiting && !s.interrupting && s.turn_ends == ends + 1);
    }

    #[tokio::test]
    async fn terminal_record_missing_holder_is_stalled_without_replaying_a_stop() {
        use std::sync::atomic::Ordering;
        let procs = Arc::new(Slow::default());
        let app = terminal_agent("missing-holder-state", procs.clone(), None);
        let id = config::random_hex(16);
        let old = Agent { cwd: Some("/w/shop".into()), pid: Some(42), deliver: Some(Deliver::Held), ..crate::adapters::agent_with(&id, "test") };
        app.change().check_in(&old).unwrap();
        {
            let mut inner = app.change();
            let s = inner.session(&id).unwrap();
            s.waiting = false;
            s.interrupting = true;
        }
        let state = || {
            let inner = app.read();
            inner.state_of(inner.find(&id).unwrap(), &inner.open_ids())
        };
        check_holders(&app).await;
        assert_eq!(state(), AgentState::Working);
        procs.gone.store(true, Ordering::SeqCst);
        check_holders(&app).await;
        assert_eq!(state(), AgentState::Stalled);
        check_holders(&app).await;
        assert_eq!(app.read().log.iter().filter(|e| e.notice && e.full.contains("stop stands")).count(), 1);
        assert!(!app.read().free_for_turn(&id));
        assert!(!procs.asked.load(Ordering::SeqCst));

        let saved = kept(&id, "/w/shop");
        app.change().held.push(saved.clone());
        assert!(!can_reopen(&app, &saved).await);
        app.change().session(&id).unwrap().interrupting = false;
        assert!(can_reopen(&app, &saved).await);

        let replacement = Agent { pid: Some(43), ..old.clone() };
        intake::take(&app, AgentEvent::new(replacement, Event::Working)).unwrap();
        intake::take(&app, AgentEvent::new(old, Event::Stopped { why: None, ended: Some(airband_core::agent::TurnEnded::Interrupted), failure: None, resets: None })).unwrap();
        assert_eq!(state(), AgentState::Working);
        assert_eq!(app.read().find(&id).unwrap().agent.pid, Some(43));
    }

    /// A tower whose launcher "held" carries on agents of the test tool, with these processes and ways in, and
    /// agent "a" running in a terminal of his in /w/shop, between turns.
    fn terminal_agent(name: &str, procs: Arc<dyn edges::procs::Procs + Send>, ways: Option<Arc<dyn edges::deliver::Deliverer + Send>>) -> Arc<App> {
        let held = serde_json::json!({ "harness": "test", "argv": ["true"], "held": { "by": "lines", "fresh": [], "resume": [], "line": "{text}", "stop": "{id}" } });
        let app = crate::tower::http::tests::app_on(name, serde_json::json!({ "launchers": { "held": held } }), procs, ways);
        let agent = airband_core::agent::Agent { cwd: Some("/w/shop".into()), pid: Some(42), deliver: Some(Deliver::Command { argv: vec!["never-run".into()] }), ..crate::adapters::agent_with("a", "test") };
        app.change().check_in(&agent).unwrap();
        app.change().session("a").unwrap().waiting = true;
        app
    }

    fn taking(app: &Arc<App>) -> Option<airband_core::radio::TakingOver> {
        app.read().roster_entries(&Holding::default()).into_iter().find(|r| r.id.as_str() == "a").and_then(|r| r.taking_over)
    }

    fn held_now(app: &Arc<App>) -> bool {
        app.read().find("a").is_some_and(|s| s.agent.deliver == Some(Deliver::Held))
    }

    async fn until(what: impl Fn() -> bool) -> bool {
        for _ in 0..500 {
            if what() {
                return true;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        false
    }

    /// The case on his PC: a take-over whose terminal process is slow to end. He is answered as soon as it is
    /// under way, and the roster says so before anything is ended, not once it is all over, by which time his
    /// radio had stopped waiting. Once it has ended and is carried on, the roster says it is done.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_take_over_is_answered_before_a_slow_process_ends_and_the_roster_says_it_was_done() {
        use airband_core::radio::TakingOver;
        let procs = Arc::new(Slow::default());
        let app = terminal_agent("take-over-slow", procs.clone(), None);
        // what was said to the radios before this is let go of
        drop(tokio::time::timeout(Duration::from_millis(10), app.kick.notified()).await);
        let began = Instant::now();
        assert_eq!(take_over_by(&app, "a", stand_in()), Ok(()));
        assert!(began.elapsed() < Duration::from_secs(1), "answered at once");
        // the roster says it is under way, and the radios are told, from the moment he asked: set before the
        // slow part is set going
        assert_eq!(taking(&app), Some(TakingOver::Taking));
        assert!(tokio::time::timeout(Duration::from_secs(1), app.kick.notified()).await.is_ok(), "the radios were told");
        assert!(until(|| procs.asked.load(std::sync::atomic::Ordering::SeqCst)).await, "asked to end");
        assert_eq!(taking(&app), Some(TakingOver::Taking), "under way while it has not ended");
        assert!(!held_now(&app));
        // asked again meanwhile, it is still the one under way
        assert_eq!(take_over_by(&app, "a", stand_in()), Ok(()));
        procs.gone.store(true, std::sync::atomic::Ordering::SeqCst);
        assert!(until(|| taking(&app).is_none() && held_now(&app)).await, "done: held, and the roster says nothing more of it");
        assert!(app.read().log.iter().any(|e| e.full == ON_AIRBAND), "the chat says it is on airband now");
    }

    /// What can be told at once is answered at once, with its reason, and on the roster too; what fails later
    /// is said on the roster, with its reason.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_take_over_that_fails_says_why_at_once_or_on_the_roster() {
        use airband_core::radio::{TakeOverFailed, TakingOver};
        let app = terminal_agent("take-over-fails", Arc::new(edges::procs::FakeProcs::ending_after(Some(0))), None);
        // in the middle of its work: not ended under it
        app.change().session("a").unwrap().waiting = false;
        app.change().session("a").unwrap().active_at = airband_core::clock::now_ms();
        assert_eq!(take_over_by(&app, "a", stand_in()), Err(TakeOverFailed::Busy));
        assert_eq!(taking(&app), Some(TakingOver::Failed { why: TakeOverFailed::Busy }));
        // between turns, and its holder does not start: it ended, and could not be carried on. What the program
        // said goes to the log, never to him
        app.change().session("a").unwrap().waiting = true;
        assert_eq!(take_over_by(&app, "a", Arc::new(StandIn { fails: Some("the program would not start".into()) })), Ok(()));
        let failed = TakingOver::Failed { why: TakeOverFailed::NotCarriedOn { why: "airband's log here says why".into() } };
        assert!(until(|| taking(&app) == Some(failed.clone())).await, "{:?}", taking(&app));
        assert!(!held_now(&app));
    }

    /// The case on his PC: the computer restarted, and every agent in his terminals ended with it. Once the tower
    /// is up, each is carried on, held, with the same session and name, even one that was in the middle of its
    /// work; one he put away is let go, and one he opened again himself meanwhile is left as it is.
    #[tokio::test(flavor = "multi_thread")]
    async fn agents_in_his_terminals_that_the_restart_ended_are_carried_on_held_with_their_names() {
        let app = terminal_agent("restart-carry", Arc::new(edges::procs::FakeProcs::ending_after(Some(0))), None);
        let terminal = |id: &str| airband_core::agent::Agent { cwd: Some("/w/shop".into()), pid: Some(43), deliver: Some(Deliver::Command { argv: vec!["never-run".into()] }), ..crate::adapters::agent_with(id, "test") };
        app.change().check_in(&terminal("away")).unwrap();
        app.change().session("away").unwrap().archived = true;
        app.change().check_in(&terminal("again")).unwrap();
        // "a" was at work when the computer went down
        app.change().session("a").unwrap().waiting = false;
        let named = app.read().find("a").unwrap().callsign.clone();
        // with it off (as it is unless he turns it on), each is taken off the radio and nothing is kept to carry on
        let off = terminal_agent("restart-off", Arc::new(edges::procs::FakeProcs::ending_after(Some(0))), None);
        off.change().ended_by_the_restart(false);
        assert!(off.read().find("a").is_none() && off.read().ended_by_restart.is_empty());
        app.change().ended_by_the_restart(true);
        assert!(app.read().find("a").is_none() && app.read().find("away").is_none(), "off the radio as the tower starts");
        let kept: Vec<String> = app.read().ended_by_restart.iter().map(|s| s.agent.id.clone()).collect();
        assert_eq!(kept, ["a", "again"], "the one he put away is let go");
        // he opened "again" in a terminal himself before the tower got to it
        app.change().check_in(&terminal("again")).unwrap();
        carry_on_ended_by_restart_with(&app, stand_in()).await;
        assert!(held_now(&app), "carried on, held");
        assert_eq!(app.read().find("a").unwrap().callsign, named, "with the name it had");
        assert_eq!(app.read().kept_held("a").and_then(|k| k.session), Some("a".to_string()), "the same session");
        assert_eq!(taking(&app), None);
        assert!(app.read().find("again").is_some_and(|s| s.agent.deliver != Some(Deliver::Held)), "his own is left as it is");
        assert!(app.read().kept_held("again").is_none() && app.read().ended_by_restart.is_empty());
    }

    #[test]
    fn the_tower_starts_after_a_restart_only_when_the_computer_started_after_it_last_wrote() {
        use crate::tower::serve::restarted_since;
        assert!(restarted_since(Some(2_000), Some(1_000)));
        assert!(!restarted_since(Some(1_000), Some(2_000)), "the tower alone restarted");
        assert!(!restarted_since(None, Some(1_000)) && !restarted_since(Some(2_000), None));
        let booted = crate::platform::booted_at().expect("this computer says when it started");
        assert!(booted > 1_600_000_000 && booted <= airband_core::clock::now_secs());
    }

    /// One whose process will not end is not waited for without end: past the bound it did not end, and that is
    /// its reason on the roster.
    #[tokio::test(start_paused = true)]
    async fn a_process_that_will_not_end_is_a_take_over_that_did_not_end() {
        use airband_core::radio::{TakeOverFailed, TakingOver};
        let app = terminal_agent("take-over-hung", Arc::new(edges::procs::FakeProcs::ending_after(None)), None);
        let Ok(plan) = checked(&app.read(), &app.cfg(), "a") else { panic!("it can be taken over") };
        let began = tokio::time::Instant::now();
        let done = carry_over(&app, &plan, stand_in()).await;
        assert_eq!(done, Err(TakeOverFailed::DidNotEnd));
        assert!(began.elapsed() >= Duration::from_secs(20) && began.elapsed() < Duration::from_secs(25), "{:?}", began.elapsed());
        said_how_it_ended(&app, "a", &done);
        assert_eq!(taking(&app), Some(TakingOver::Failed { why: TakeOverFailed::DidNotEnd }));
        assert!(!held_now(&app));
    }

    /// Asking him something is a place to stop it, as much as between turns: what take over and answer is for.
    /// It is taken over, and his yes to what it asked in its terminal reaches it, in its turn, carried on here.
    #[tokio::test(flavor = "multi_thread")]
    async fn an_agent_asking_in_its_terminal_is_taken_over_and_his_answer_reaches_it() {
        let ways = Arc::new(edges::deliver::FakeWays::default());
        let app = terminal_agent("take-over-asking", Arc::new(edges::procs::FakeProcs::ending_after(Some(0))), Some(ways.clone()));
        {
            let mut inner = app.change();
            let s = inner.session("a").unwrap();
            s.waiting = false;
            let s = s.clone();
            inner.record(Entry { own_session: true, ..Entry::said("q1".into(), &s, Some(Kind::NeedsYou), "Can I delete the old build?".into()) });
            // stopped at its keyboard to ask, in the middle of its turn
            assert!(inner.open_ids().contains("q1"));
        }
        assert_eq!(take_over_by(&app, "a", stand_in()), Ok(()));
        assert!(until(|| held_now(&app) && taking(&app).is_none()).await);
        let said = airband_core::radio::Utterance { text: airband_core::radio::ALLOW.into(), id: "u1".into(), re: Some("q1".into()), act: Some(airband_core::radio::Act::Verdict { allow: true, always: false }), ..Default::default() };
        let reply = crate::tower::route::on_utterance(&app, "phone", airband_core::radio::ALLOW, &said).await;
        assert!(until(|| crate::lock::held(&ways.0).iter().any(|(a, w)| a == "a" && w.contains("Yes, go ahead."))).await, "{reply:?}: {:?}", crate::lock::held(&ways.0));
    }

    /// A phone from before a take-over was answered while under way reads that answer as done, and sends his
    /// answer at once, while the terminal session is still ending. It is kept, reaches nobody meanwhile, and
    /// goes to the session carried on here once it is there: once.
    #[tokio::test(flavor = "multi_thread")]
    async fn an_answer_sent_while_a_take_over_is_under_way_reaches_the_new_session_once() {
        let procs = Arc::new(Slow::default());
        let ways = Arc::new(edges::deliver::FakeWays::default());
        let app = terminal_agent("take-over-answer-early", procs.clone(), Some(ways.clone()));
        {
            let mut inner = app.change();
            let s = inner.find("a").unwrap().clone();
            inner.record(Entry { own_session: true, ..Entry::said("q1".into(), &s, Some(Kind::NeedsYou), "Can I delete the old build?".into()) });
        }
        assert_eq!(take_over_by(&app, "a", stand_in()), Ok(()));
        assert!(until(|| procs.asked.load(std::sync::atomic::Ordering::SeqCst)).await);
        let said = airband_core::radio::Utterance { text: airband_core::radio::ALLOW.into(), id: "u1".into(), re: Some("q1".into()), act: Some(airband_core::radio::Act::Verdict { allow: true, always: false }), ..Default::default() };
        let reply = crate::tower::route::on_utterance(&app, "phone", airband_core::radio::ALLOW, &said).await;
        assert_ne!(reply.came, airband_core::radio::Came::RequestOver, "{reply:?}");
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert!(crate::lock::held(&ways.0).is_empty(), "nothing goes to the terminal session that is ending");
        assert_eq!(app.read().find("a").unwrap().queue.len(), 1, "kept, where he can still take it back");
        procs.gone.store(true, std::sync::atomic::Ordering::SeqCst);
        let reached = || crate::lock::held(&ways.0).iter().filter(|(a, w)| a == "a" && w.contains("Yes, go ahead.")).count();
        assert!(until(|| reached() == 1).await, "{:?}", crate::lock::held(&ways.0));
        assert!(held_now(&app));
        tokio::time::sleep(Duration::from_millis(200)).await;
        assert_eq!(reached(), 1, "once");
        assert!(app.read().find("a").unwrap().queue.is_empty());
    }

    /// Words sent while a take-over is under way that then fails go the way they would have gone without it: to
    /// its terminal session, once.
    #[tokio::test(flavor = "multi_thread")]
    async fn words_sent_while_a_take_over_is_under_way_that_fails_go_to_its_terminal() {
        let procs = Arc::new(Slow::default());
        let ways = Arc::new(edges::deliver::FakeWays::default());
        let app = terminal_agent("take-over-words-failed", procs.clone(), Some(ways.clone()));
        assert_eq!(take_over_by(&app, "a", Arc::new(StandIn { fails: Some("no".into()) })), Ok(()));
        let said = airband_core::radio::Utterance { text: "and the tests".into(), id: "u1".into(), to: vec!["a".into()], ..Default::default() };
        crate::tower::route::on_utterance(&app, "phone", "and the tests", &said).await;
        assert!(crate::lock::held(&ways.0).is_empty());
        procs.gone.store(true, std::sync::atomic::Ordering::SeqCst);
        let reached = || crate::lock::held(&ways.0).iter().filter(|(a, w)| a == "a" && w.contains("and the tests")).count();
        assert!(until(|| reached() == 1).await, "{:?}", crate::lock::held(&ways.0));
        assert!(!held_now(&app));
        tokio::time::sleep(Duration::from_millis(200)).await;
        assert_eq!(reached(), 1);
    }

    #[test]
    fn a_line_taken_back_from_one_agent_still_stands_for_another_it_reached() {
        let app = crate::tower::http::tests::app("unsend-some");
        {
            let mut inner = app.change();
            for id in ["a", "b"] {
                inner.check_in(&airband_core::agent::Agent { cwd: Some("/w/shop".into()), ..crate::adapters::agent_with(id, "test") }).unwrap();
            }
            inner.session("a").unwrap().queue = vec![Queued { line: "l1".into(), words: "words".into() }, Queued { line: "l2".into(), words: "more".into() }];
            inner.log.push(Entry { id: "l1".into(), his: true, to_agents: vec!["a".into(), "b".into()], held: Some(Held::Queued), ..Entry::default() });
            inner.log.push(Entry { id: "l2".into(), his: true, to_agents: vec!["a".into()], held: Some(Held::Queued), ..Entry::default() });
        }
        unsend(&app, "l1").unwrap();
        unsend(&app, "l2").unwrap();
        let inner = app.read();
        let held = |id: &str| inner.log.iter().find(|e| e.id == id).unwrap().held;
        assert_eq!(held("l1"), None, "b has it: it stands as said to b");
        assert_eq!(held("l2"), Some(Held::Cancelled));
        assert!(inner.find("a").unwrap().queue.is_empty());
    }

    /// Whom he can stop from his phone is one rule: the roster says it of every agent, and a stop asked of one
    /// it says no of is refused for the same reason.
    #[tokio::test(flavor = "current_thread")]
    async fn the_roster_says_whom_he_can_stop_by_the_rule_a_stop_keeps_to() {
        let held = |stop: bool| {
            let mut h = serde_json::json!({ "by": "lines", "fresh": [], "resume": [], "line": "{text}" });
            if stop {
                h["stop"] = "{id}".into();
            }
            serde_json::json!({ "harness": "test", "argv": ["true"], "held": h })
        };
        let app = crate::tower::http::tests::app_with("stops", serde_json::json!({ "launchers": { "stops": held(true), "no-stop": held(false) } }));
        {
            let mut inner = app.change();
            for (id, launcher) in [("a", Some("stops")), ("b", Some("no-stop")), ("c", None)] {
                let deliver = launcher.map(|_| Deliver::Held);
                inner.check_in(&airband_core::agent::Agent { cwd: Some("/w/shop".into()), deliver, ..crate::adapters::agent_with(id, "test") }).unwrap();
                if let Some(launcher) = launcher {
                    inner.held.push(Kept { id: id.into(), cwd: "/w/shop".into(), launcher: launcher.into(), ..Kept::default() });
                }
            }
        }
        let says = |app: &Arc<App>| app.read().roster_entries(&Holding::of(&app.cfg())).into_iter().map(|r| (r.id, r.stops)).collect::<Vec<_>>();
        assert_eq!(says(&app), [("a".into(), Some(true)), ("b".into(), Some(false)), ("c".into(), Some(false))]);
        use airband_core::radio::rules::CannotStop;
        app.change().session("b").unwrap().queue.push(Queued { line: "new".into(), words: "next".into() });
        assert_eq!(stop(&app, "b", Some("old")).await, Ok(()));
        assert_eq!(stop(&app, "b", Some("new")).await, Err(CannotStop::NoWayToStop.said().to_string()));
        assert_eq!(stop(&app, "b", None).await, Err(CannotStop::NoWayToStop.said().to_string()));
        assert_eq!(stop(&app, "c", None).await, Err(CannotStop::NotRunHere.said().to_string()));
        // A late retry of Send now must not even contact the holder for the new turn.
        app.change().session("a").unwrap().queue = vec![
            Queued { line: "first".into(), words: "/review".into() },
            Queued { line: "later".into(), words: "what happened?".into() },
        ];
        stop(&app, "a", Some("already-sent")).await.unwrap();
        assert!(stop(&app, "a", Some("later")).await.unwrap_err().contains("own turn"));
        assert_eq!(app.read().find("a").unwrap().queue.len(), 2);
        assert!(!app.read().find("a").unwrap().waiting);
        // one that has finished its turn is doing nothing to stop
        app.change().session("a").unwrap().waiting = true;
        assert_eq!(says(&app)[0], ("a".into(), Some(false)));
        assert_eq!(stop(&app, "a", None).await, Err(CannotStop::NotWorking.said().to_string()));
    }

    use edges::folders::FakeFolders;

    fn kept(id: &str, cwd: &str) -> Kept {
        Kept { id: id.into(), cwd: cwd.into(), launcher: "l".into(), ..Kept::default() }
    }

    #[test]
    fn a_reattached_claude_holder_resumes_only_its_own_saved_choices() {
        let mut cfg: config::Config = serde_json::from_str(r#"{"token":"own","radio_token":"radio"}"#).unwrap();
        let launcher = airband_core::catalog::built().tools.iter().flat_map(|t| &t.launchers).find(|l| l.name == "claude-held").unwrap().clone();
        cfg.launchers.insert(launcher.name.clone(), launcher);
        let start = |k: &Kept, fresh| holder_run(&cfg, "/bin/airband".into(), std::path::Path::new("/s/a.sock"), k, fresh).unwrap();
        for mode in [Some("bypassPermissions"), Some("default"), Some("plan"), None] {
            let original = Kept {
                launcher: "claude-held".into(), mode: mode.map(String::from), model: Some("opus".into()),
                effort: Some("medium".into()), deny: vec!["Bash(git push:*)".into()], ..kept("native", "/work/shop")
            };
            let (holder, _) = start(&original, true);
            let words = holder.words();
            let value = &words.windows(2).find(|a| a[0] == "--saved-launch").unwrap()[1];
            let mut launch: crate::hold::ClaudeLaunch = serde_json::from_str(value).unwrap();
            launch.child = 42;
            let mut recovered = Kept { launcher: original.launcher.clone(), session: Some("native".into()), ..kept("native", "/work/shop") };
            for (id, cwd, pid) in [("other", "/work/shop", 42), ("native", "/work/elsewhere", 42), ("native", "/work/shop", 43)] {
                let wrong = crate::hold::ClaudeLaunch { id: id.into(), cwd: cwd.into(), child: pid, ..launch.clone() };
                assert!(!restore_launch(&mut recovered, "claude-code", Some(42), wrong));
                assert!(recovered.mode.is_none());
            }
            assert!(restore_launch(&mut recovered, "claude-code", Some(42), launch));
            let restored: Kept = serde_json::from_slice(&serde_json::to_vec(&recovered).unwrap()).unwrap();
            assert_eq!(restored.mode, original.mode);
            let (_, argv) = start(&restored, false);
            assert_eq!(argv, start(&original, false).1);
            assert!(argv.ends_with(&["--resume".to_string(), "native".to_string()]));
            assert_eq!(argv.windows(2).any(|w| w == ["--permission-mode", "bypassPermissions"]), mode == Some("bypassPermissions"));
        }
    }

    #[test]
    fn only_the_approved_print_resume_receives_the_account_option() {
        let mut cfg: config::Config = serde_json::from_str(r#"{"token":"own","radio_token":"radio",
            "account_resumes":{"native":{"launcher":"claude-held","cwd":"/work/shop","account":"person-1","organization":"org-1"}}}"#).unwrap();
        let launcher = airband_core::catalog::built().tools.iter().flat_map(|t| &t.launchers).find(|l| l.name == "claude-held").unwrap().clone();
        cfg.launchers.insert(launcher.name.clone(), launcher);
        let agent = Kept { launcher: "claude-held".into(), ..kept("native", "/work/shop") };
        let start = |agent: &Kept, fresh| holder_run(&cfg, "/bin/airband".into(), std::path::Path::new("/s/a.sock"), agent, fresh);
        let (holder, argv) = start(&agent, false).unwrap();
        assert_eq!(&argv[..2], ["claude", "-p"]);
        assert_eq!(&argv[argv.len() - 3..], ["--resume", "native", "--allow-account-switch"]);
        assert!(holder.words().iter().any(|w| w == "--resume-account"));
        assert!(!holder.words().iter().any(|w| w.contains("person-1") || w.contains("org-1")));
        assert!(holder.set.contains(&("AIRBAND_HELD_ID".into(), "native".into())));
        let (_, fresh) = start(&agent, true).unwrap();
        assert_eq!(&fresh[fresh.len() - 2..], ["--session-id", "native"]);
        assert!(!fresh.iter().any(|a| a == "--allow-account-switch" || a == "--resume"));
        let other = Kept { id: "unrelated".into(), ..agent.clone() };
        assert!(!start(&other, false).unwrap().1.iter().any(|a| a == "--allow-account-switch"));
        let elsewhere = Kept { cwd: "/work/other".into(), ..agent.clone() };
        assert!(matches!(start(&elsewhere, false), Err(why) if why == crate::hold::CHECK_ACCOUNT));
        let terminal = back::in_terminal(&cfg.launchers, &agent).unwrap();
        assert_eq!(terminal.argv, ["claude", "--resume", "native"]);
        assert_eq!(start_failure(crate::hold::SIGN_IN.into()).said(), crate::hold::SIGN_IN);
        // When experimental auto_switch_accounts is on, held print resumes get --allow-account-switch without
        // needing a per-session grant, while fresh launches and terminal resumes stay unchanged.
        cfg.auto_switch_accounts = true;
        let (_, auto_resume) = holder_run(&cfg, "/bin/airband".into(), std::path::Path::new("/s/a.sock"), &other, false).unwrap();
        assert_eq!(&auto_resume[auto_resume.len() - 3..], ["--resume", "unrelated", "--allow-account-switch"]);
        let (_, auto_fresh) = holder_run(&cfg, "/bin/airband".into(), std::path::Path::new("/s/a.sock"), &other, true).unwrap();
        assert!(!auto_fresh.iter().any(|a| a == "--allow-account-switch"));
    }

    #[test]
    fn only_held_agents_whose_folder_is_still_there_are_carried_on() {
        let disk = FakeFolders(vec!["/work/shop".into()]);
        let carried = to_carry_on(vec![kept("a", "/work/shop"), kept("b", "/work/gone")], &disk);
        assert_eq!(carried.iter().map(|k| k.id.as_str()).collect::<Vec<_>>(), ["a"]);
    }

    /// An agent its holder reports for (the Agent Client Protocol) is given its id as well: airband's MCP server,
    /// which its tool runs, says by it which agent sends a message, or the message is refused as from nobody.
    #[test]
    fn an_agent_its_holder_reports_for_is_given_its_id_for_what_it_runs() {
        let held = airband_core::tools::Held::Acp { program: vec!["acp".into()], mode: None, with_mode: Default::default(), with_mode_env: Default::default(), installed: Default::default() };
        let launcher = airband_core::tools::Launcher { name: "l".into(), harness: "tool".into(), held: Some(held), ..Default::default() };
        let mut cfg: config::Config = serde_json::from_str(r#"{"token":"own","radio_token":"radio"}"#).unwrap();
        cfg.launchers = [("l".to_string(), launcher)].into();
        let (run, _) = holder_run(&cfg, "/bin/airband".into(), std::path::Path::new("/s/a.sock"), &kept("a", "/work/shop"), true).unwrap();
        assert!(run.set.contains(&("AIRBAND_HELD_ID".into(), "a".into())), "{:?}", run.set);
    }

    /// A mode its program takes only as it starts (Antigravity's skip-permissions) is passed on its command line,
    /// carried on in it too, and never asked of the agent through the protocol; any other is asked of it.
    #[test]
    fn a_mode_taken_only_at_the_start_is_given_on_the_command_line_and_never_asked_of_the_agent() {
        let with_mode = [("skip".to_string(), vec!["--skip-asking".to_string()])].into();
        let held = airband_core::tools::Held::Acp { program: vec!["tool".into(), "acp".into()], mode: None, with_mode, with_mode_env: Default::default(), installed: Default::default() };
        let launcher = airband_core::tools::Launcher { name: "l".into(), harness: "tool".into(), held: Some(held), ..Default::default() };
        let mut cfg: config::Config = serde_json::from_str(r#"{"token":"own","radio_token":"radio"}"#).unwrap();
        cfg.launchers = [("l".to_string(), launcher)].into();
        let mut agent = kept("a", "/work/shop");
        agent.mode = Some("skip".into());
        for fresh in [true, false] {
            agent.session = Some("s1".into());
            let (run, program) = holder_run(&cfg, "/bin/airband".into(), std::path::Path::new("/s/a.sock"), &agent, fresh).unwrap();
            assert_eq!(program, ["tool", "acp", "--skip-asking"]);
            assert!(!run.words().contains(&"--mode".to_string()), "{:?}", run.words());
        }
        agent.mode = Some("plan".into());
        let (run, program) = holder_run(&cfg, "/bin/airband".into(), std::path::Path::new("/s/a.sock"), &agent, true).unwrap();
        assert_eq!(program, ["tool", "acp"]);
        assert!(run.words().windows(2).any(|w| w == ["--mode", "plan"]), "{:?}", run.words());
        // one its program takes from its environment
        let with_mode_env = [("allow".to_string(), [("TOOL_CONFIG".to_string(), "{\"permission\":\"allow\"}".to_string())].into())].into();
        let held = airband_core::tools::Held::Acp { program: vec!["tool".into(), "acp".into()], mode: None, with_mode: Default::default(), with_mode_env, installed: Default::default() };
        cfg.launchers.get_mut("l").unwrap().held = Some(held);
        agent.mode = Some("allow".into());
        let (run, program) = holder_run(&cfg, "/bin/airband".into(), std::path::Path::new("/s/a.sock"), &agent, true).unwrap();
        assert_eq!(program, ["tool", "acp"]);
        assert!(run.set.contains(&("TOOL_CONFIG".into(), "{\"permission\":\"allow\"}".into())), "{:?}", run.set);
        assert!(!run.words().contains(&"--mode".to_string()), "{:?}", run.words());
    }

    /// An adapter that brings its own copy of its tool is told where the tool is installed here, so it runs that
    /// one; nothing is said of a program that is not installed.
    #[cfg(unix)]
    #[test]
    fn an_adapter_is_given_the_tool_installed_here_and_nothing_for_one_that_is_not() {
        let installed = [("TOOL_PATH".to_string(), "/bin/sh".to_string()), ("GONE_PATH".to_string(), "/no/such/program".to_string())].into();
        let held = airband_core::tools::Held::Acp { program: vec!["tool-acp".into()], mode: None, with_mode: Default::default(), with_mode_env: Default::default(), installed };
        let launcher = airband_core::tools::Launcher { name: "l".into(), harness: "tool".into(), held: Some(held), ..Default::default() };
        let mut cfg: config::Config = serde_json::from_str(r#"{"token":"own","radio_token":"radio"}"#).unwrap();
        cfg.launchers = [("l".to_string(), launcher)].into();
        let (run, _) = holder_run(&cfg, "/bin/airband".into(), std::path::Path::new("/s/a.sock"), &kept("a", "/work/shop"), true).unwrap();
        assert!(run.set.contains(&("TOOL_PATH".into(), "/bin/sh".into())), "{:?}", run.set);
        assert!(!run.set.iter().any(|(k, _)| k == "GONE_PATH"), "{:?}", run.set);
    }

    #[test]
    fn a_launcher_given_the_id_on_its_command_line_also_gives_it_to_its_tools() {
        let held = config::Held::Lines { fresh: vec!["{id}".into()], resume: vec![], line: "{text}".into(), stop: None, settings: Default::default() };
        let launcher = airband_core::tools::Launcher { name: "l".into(), argv: vec!["tool".into()], harness: "tool".into(), held: Some(held), ..Default::default() };
        let mut cfg: config::Config = serde_json::from_str(r#"{"token":"own","radio_token":"radio"}"#).unwrap();
        cfg.launchers.insert("l".into(), launcher);
        let (run, program) = holder_run(&cfg, "/bin/airband".into(), std::path::Path::new("/s/a.sock"), &kept("a", "/work/shop"), true).unwrap();
        assert!(program.contains(&"a".into()));
        assert!(run.set.contains(&(crate::vars::HELD_ID.into(), "a".into())));
    }
    #[test]
    fn a_holder_is_told_its_socket_folder_and_program_and_the_agent_its_id_when_the_program_does_not_know_it() {
        let held = airband_core::tools::Held::Lines { fresh: vec!["--new".into()], resume: vec!["--again".into()], line: "{text}".into(), stop: None, settings: Default::default() };
        let launcher = airband_core::tools::Launcher { name: "l".into(), harness: "tool".into(), argv: vec!["tool".into(), "--in".into(), "{cwd}".into()], held: Some(held), ..Default::default() };
        let mut cfg: config::Config = serde_json::from_str(r#"{"token":"own","radio_token":"radio"}"#).unwrap();
        cfg.launchers = [("l".to_string(), launcher)].into();
        let (run, program) = holder_run(&cfg, "/bin/airband".into(), std::path::Path::new("/s/a.sock"), &kept("a", "/work/shop"), true).unwrap();
        assert_eq!(program, ["tool", "--in", "/work/shop", "--new"]);
        let words = run.words();
        assert_eq!(&words[..9], ["hold", "--sock", "/s/a.sock", "--cwd", "/work/shop", "--id", "a", "--harness", "tool"]);
        assert_eq!(words[words.len() - 5..], ["--", "tool", "--in", "/work/shop", "--new"]);
        assert!(run.set.contains(&("AIRBAND_HELD_ID".into(), "a".into())), "the program was not given the id");
        assert!(run.unset.contains(&INTERNAL_ENV.into()));
        let procs = edges::procs::FakeProcs::ending_after(None);
        edges::procs::Procs::start_apart(&procs, run.clone()).unwrap();
        assert_eq!(crate::lock::held(&procs.started).as_slice(), [run]);
        // carried on, a program with no launcher of that name is never started
        let unknown = Kept { launcher: "gone".into(), ..kept("b", "/work/shop") };
        assert!(holder_run(&cfg, "/bin/airband".into(), std::path::Path::new("/s/b.sock"), &unknown, false).is_err());
    }

    /// A Claude Code session he ran in a terminal is carried on with everything it ran with, as its own records
    /// say: its permission mode (its transcript, or its last hook after it), and the model and effort of its
    /// latest answer, passed on the command line (`-p --resume` brings none of them back). One in the usual mode
    /// gets no mode flag; one with a setting not known, or not listed, is never carried on with one airband picks.
    #[test]
    fn a_session_taken_over_is_carried_on_with_the_mode_model_and_effort_it_ran_with() {
        let mut cfg: config::Config = serde_json::from_str(r#"{"token":"own","radio_token":"radio"}"#).unwrap();
        // the launchers that come with airband, as a tower reads them
        cfg.launchers = airband_core::catalog::built().tools.iter().flat_map(|t| t.launchers.iter()).map(|l| (l.name.clone(), l.clone())).collect();
        let launcher = cfg.launchers.values().find(|l| l.harness == "claude-code" && l.held.is_some()).unwrap().name.clone();
        let agent = |meta: Vec<(&str, &str)>| {
            let meta = meta.into_iter().map(|(k, v)| (k.to_string(), serde_json::Value::String(v.into()))).collect();
            airband_core::agent::Agent { cwd: Some("/w/shop".into()), meta, ..crate::adapters::agent_with("s1", "claude-code") }
        };
        let program = |c: &Carried| {
            let kept = Kept { launcher: launcher.clone(), model: c.model.clone(), mode: c.mode.clone(), effort: c.effort.clone(), ..kept("s1", "/w/shop") };
            holder_run(&cfg, "/bin/airband".into(), std::path::Path::new("/s/a.sock"), &kept, false).map(|(_, program)| program)
        };
        let fixture = |name: &str| std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/adapters/tools/claude_code/fixtures").join(name).display().to_string();
        let (bypass, transcript) = (fixture("modes/bypass.jsonl"), fixture("transcript.jsonl"));
        // its transcript says it ran with no prompts, on Opus 4.7 with no effort set: carried on so
        let c = carried_as(&cfg.launchers, &launcher, &crate::adapters::ran(&agent(vec![("transcript", &bypass)]))).unwrap();
        assert_eq!(c, Carried { model: Some("claude-opus-4-7".into()), effort: None, mode: Some("bypassPermissions".into()) });
        let argv = program(&c).unwrap();
        let has = |pair: [&str; 2]| argv.windows(2).any(|w| w == pair);
        assert!(has(["--permission-mode", "bypassPermissions"]) && has(["--model", "claude-opus-4-7"]) && !argv.iter().any(|a| a == "--effort"), "{argv:?}");
        // its last hook says the usual mode, and its latest answer was made by Opus with no effort, past a line
        // the harness wrote itself
        let c = carried_as(&cfg.launchers, &launcher, &crate::adapters::ran(&agent(vec![("transcript", &transcript), ("permission_mode", "default")]))).unwrap();
        assert_eq!(c, Carried { model: Some("claude-opus-4-7".into()), effort: None, mode: Some("default".into()) });
        // one whose latest answer was made by Fable at high effort, past a subagent's line on another model
        let high = std::env::temp_dir().join(format!("airband-ran-{}.jsonl", config::random_hex(6)));
        std::fs::write(&high, concat!(
            r#"{"type":"assistant","isSidechain":false,"effort":"high","message":{"model":"claude-fable-5-2","content":[]}}"#, "\n",
            r#"{"type":"assistant","isSidechain":true,"effort":"low","message":{"model":"claude-haiku-4-5-20251001","content":[]}}"#, "\n",
        )).unwrap();
        let c = carried_as(&cfg.launchers, &launcher, &crate::adapters::ran(&agent(vec![("transcript", &high.display().to_string()), ("permission_mode", "default")]))).unwrap();
        std::fs::remove_file(&high).ok();
        assert_eq!(c, Carried { model: Some("claude-fable-5-2".into()), effort: Some("high".into()), mode: Some("default".into()) });
        let argv = program(&c).unwrap();
        assert!(!argv.iter().any(|a| a == "--permission-mode") && argv.windows(2).any(|w| w == ["--effort", "high"]), "{argv:?}");
        // an agent in memory kept from tools: in bypass, and kept from them all the same, by Claude Code's own deny
        let denied = Kept { launcher: launcher.clone(), mode: Some("bypassPermissions".into()), deny: vec!["mcp__gmail".into(), "Bash(git push:*)".into()], ..kept("s1", "/w/shop") };
        let (_, argv) = holder_run(&cfg, "/bin/airband".into(), std::path::Path::new("/s/a.sock"), &denied, false).unwrap();
        let settings = argv.windows(2).find(|w| w[0] == "--settings").map(|w| w[1].clone()).unwrap_or_else(|| panic!("{argv:?}"));
        assert_eq!(serde_json::from_str::<serde_json::Value>(&settings).unwrap(), serde_json::json!({ "permissions": { "deny": ["mcp__gmail", "Bash(git push:*)"] } }));
        assert!(argv.windows(2).any(|w| w == ["--permission-mode", "bypassPermissions"]), "{argv:?}");
        // and nothing of the kind for one kept from nothing
        let (_, argv) = holder_run(&cfg, "/bin/airband".into(), std::path::Path::new("/s/a.sock"), &Kept { launcher: launcher.clone(), ..kept("s1", "/w/shop") }, false).unwrap();
        assert!(!argv.iter().any(|a| a == "--settings"), "{argv:?}");
        // a mode its launcher does not carry, or none known, or no answer yet: left running in its terminal
        use airband_core::tools::Setting;
        let not = |meta| carried_as(&cfg.launchers, &launcher, &crate::adapters::ran(&agent(meta))).unwrap_err();
        assert_eq!(not(vec![("transcript", &transcript), ("permission_mode", "someday")]), NotCarried::NotListed(Setting::Mode, "someday".into()));
        assert_eq!(not(vec![("permission_mode", "default")]), NotCarried::Unsaid(Setting::Model));
        assert_eq!(not(vec![]), NotCarried::Unsaid(Setting::Model));
        assert!(program(&Carried { mode: Some("someday".into()), ..Carried::default() }).is_err(), "a kept mode no longer listed is not carried on in another");
    }

    /// An agent of a tool held through the Agent Client Protocol is carried on with what its records say, each
    /// set by the agent itself as it opens; one whose records say nothing of a setting is left where it is.
    #[test]
    fn a_session_of_a_tool_held_through_the_agent_client_protocol_is_carried_on_with_what_it_ran_with() {
        use crate::adapters::{Ran, Said};
        use airband_core::tools::Setting;
        let mut cfg: config::Config = serde_json::from_str(r#"{"token":"own","radio_token":"radio"}"#).unwrap();
        cfg.launchers = airband_core::catalog::built().tools.iter().flat_map(|t| t.launchers.iter()).map(|l| (l.name.clone(), l.clone())).collect();
        let launcher = cfg.launchers.values().find(|l| l.says_its_settings()).unwrap().name.clone();
        let ran = Ran { model: Said::Is("m-1".into()), effort: Said::Unset, mode: Said::Is("agent-full-access".into()) };
        let c = carried_as(&cfg.launchers, &launcher, &ran).unwrap();
        let kept = Kept { launcher: launcher.clone(), model: c.model, effort: c.effort, mode: c.mode, session: Some("t-9".into()), ..kept("s1", "/w/shop") };
        let (run, _) = holder_run(&cfg, "/bin/airband".into(), std::path::Path::new("/s/a.sock"), &kept, false).unwrap();
        let args: Vec<String> = run.args.iter().map(|a| a.to_string_lossy().into_owned()).collect();
        let has = |pair: [&str; 2]| args.windows(2).any(|w| w == pair);
        assert!(has(["--mode", "agent-full-access"]) && has(["--model", "m-1"]) && has(["--session", "t-9"]) && !args.iter().any(|a| a == "--effort"), "{args:?}");
        assert_eq!(carried_as(&cfg.launchers, &launcher, &Ran { mode: Said::Unlisted, ..ran.clone() }), Err(NotCarried::Unlisted(Setting::Mode)));
        assert_eq!(carried_as(&cfg.launchers, &launcher, &Ran { effort: Said::Unsaid, ..ran }), Err(NotCarried::Unsaid(Setting::Effort)));
    }

    /// A holder that is started, and answers in a version of `airband.hold` newer than this tower reads.
    #[cfg(unix)]
    struct NewerHolder(edges::procs::FakeProcs);

    #[cfg(unix)]
    impl edges::procs::Procs for NewerHolder {
        fn alive(&self, pid: u32) -> bool {
            self.0.alive(pid)
        }
        fn terminate(&self, pid: u32) {
            self.0.terminate(pid)
        }
        fn start_apart(&self, run: edges::procs::Run) -> Result<(), String> {
            use std::io::{Read, Write};
            let words = run.words();
            let at = words.iter().position(|w| w == "--sock").map(|n| words[n + 1].clone()).ok_or("no socket given")?;
            let listener = std::os::unix::net::UnixListener::bind(at).map_err(|e| e.to_string())?;
            std::thread::spawn(move || {
                for mut stream in listener.incoming().flatten() {
                    let mut asked = String::new();
                    drop(stream.read_to_string(&mut asked));
                    drop(stream.write_all(b"{\"schema\":\"airband.hold/99\",\"state\":\"starting\"}\n"));
                }
            });
            self.0.start_apart(run)
        }
        fn run(&self, run: edges::procs::Run) -> edges::Boxed<'static, std::io::Result<std::process::Output>> {
            self.0.run(run)
        }
        fn run_here(&self, run: edges::procs::Run) -> bool {
            self.0.run_here(run)
        }
    }

    /// A holder that speaks no version of the tower's is told as that, with which side is older, at once: never
    /// waited out and said to have not started.
    #[cfg(unix)]
    #[tokio::test(flavor = "multi_thread")]
    async fn a_holder_of_another_version_is_told_as_which_side_is_older_at_once() {
        let held = serde_json::json!({ "by": "lines", "fresh": [], "resume": [], "line": "{text}" });
        let app = crate::tower::http::tests::app_with("holder-newer", serde_json::json!({ "launchers": { "l": { "harness": "tool-one", "argv": ["true"], "held": held } } }));
        let procs = NewerHolder(edges::procs::FakeProcs::ending_after(None));
        let began = Instant::now();
        let started = spawn_with(&app, Arc::new(procs), &kept(&new_id(), "/work/shop"), true).await;
        assert_eq!(started.err(), Some(NotStarted::OtherVersion(airband_core::schema::Older::Asker)));
        assert!(began.elapsed() < Duration::from_secs(10), "told at once, not after {} seconds", STARTS_WITHIN.as_secs());
    }

    /// A held agent whose record the tower let go while its program ran on (watchdog, after a usage limit) is taken
    /// back while its holder answers, so his words and its runs reach it again; one whose holder has gone is not.
    #[cfg(unix)]
    #[tokio::test(flavor = "multi_thread")]
    async fn a_held_agent_let_go_while_its_holder_ran_on_is_taken_back_and_one_whose_holder_went_is_not() {
        use std::io::{Read, Write};
        let held = serde_json::json!({ "by": "lines", "fresh": [], "resume": [], "line": "{text}" });
        let app = crate::tower::http::tests::app_with("holder-taken-back", serde_json::json!({ "launchers": { "l": { "harness": "tool-one", "argv": ["true"], "held": held } } }));
        let listed = |id: &str| {
            let mut inner = app.change();
            inner.check_in(&airband_core::agent::Agent { cwd: Some("/work/shop".into()), deliver: Some(Deliver::Held), ..crate::adapters::agent_with(id, "tool-one") }).unwrap();
        };
        let (running, gone) = (new_id(), new_id());
        listed(&running);
        listed(&gone);
        let at = socket(&running);
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        drop(std::fs::remove_file(&at));
        let listener = std::os::unix::net::UnixListener::bind(&at).unwrap();
        std::thread::spawn(move || {
            for mut stream in listener.incoming().flatten() {
                let mut asked = [0u8; 4096];
                drop(stream.read(&mut asked));
                let ready = crate::hold::Line::written(crate::hold::State::Ready { session: None, login: None, launch: None, offers: Default::default(), settings: Vec::new() });
                drop(stream.write_all(format!("{ready}\n").as_bytes()));
            }
        });
        assert!(take_back(&app, &running).await, "its holder answers");
        let kept = app.read().kept_held(&running).expect("held again");
        assert_eq!((kept.launcher.as_str(), kept.cwd.as_str(), kept.session.as_deref()), ("l", "/work/shop", Some(running.as_str())));
        assert!(!take_back(&app, &gone).await && app.read().kept_held(&gone).is_none(), "nothing answers for it");
        drop(std::fs::remove_file(&at));
    }

    /// A held agent its tool signed off while its holder ran on (a new login) is held still, after a restart too;
    /// one whose holder has gone is let go.
    #[cfg(unix)]
    #[tokio::test(flavor = "multi_thread")]
    async fn a_held_agent_that_signs_off_while_its_holder_runs_on_is_held_still_and_one_whose_holder_went_is_let_go() {
        use std::io::{Read, Write};
        let held = serde_json::json!({ "by": "lines", "fresh": [], "resume": [], "line": "{text}" });
        let app = crate::tower::http::tests::app_with("holder-signed-off", serde_json::json!({ "launchers": { "l": { "harness": "tool-one", "argv": ["true"], "held": held } } }));
        let (running, gone) = (new_id(), new_id());
        for id in [&running, &gone] {
            let mut inner = app.change();
            inner.check_in(&airband_core::agent::Agent { cwd: Some("/work/shop".into()), deliver: Some(Deliver::Held), ..crate::adapters::agent_with(id, "tool-one") }).unwrap();
            inner.held.push(Kept { id: id.to_string(), cwd: "/work/shop".into(), launcher: "l".into(), session: Some(id.to_string()), ..Kept::default() });
        }
        let at = socket(&running);
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        drop(std::fs::remove_file(&at));
        let listener = std::os::unix::net::UnixListener::bind(&at).unwrap();
        std::thread::spawn(move || {
            for mut stream in listener.incoming().flatten() {
                let mut asked = [0u8; 4096];
                drop(stream.read(&mut asked));
                let ready = crate::hold::Line::written(crate::hold::State::Ready { session: None, login: None, launch: None, offers: Default::default(), settings: Vec::new() });
                drop(stream.write_all(format!("{ready}\n").as_bytes()));
            }
        });
        let signoff = |id: &str| -> airband_core::agent::AgentEvent {
            let agent = airband_core::agent::Agent { cwd: Some("/work/shop".into()), ..crate::adapters::agent_with(id, "tool-one") };
            serde_json::from_value(serde_json::json!({ "schema": airband_core::agent::SCHEMA, "agent": agent, "event": { "type": "signoff" } })).unwrap()
        };
        // its tool signs it off when a session ends (a new login): it stays, with what waits for it, until its
        // holder is looked at, since a replacement may check in under the same id
        for id in [&running, &gone] {
            crate::tower::intake::on_event(&app, signoff(id)).unwrap();
            assert!(app.read().kept_held(id).is_some(), "kept");
        }
        // a tower started meanwhile (with no one on its radio yet) keeps the one whose holder runs on, and lets the
        // other go
        for id in [&running, &gone] { app.change().remove(id); }
        carry_on(&app).await;
        assert!(app.read().kept_held(&running).is_some(), "its holder answers");
        assert!(app.read().kept_held(&gone).is_none(), "nothing answers for it");
        // and so does the look after a sign-off
        app.change().held.push(Kept { id: gone.clone(), cwd: "/work/shop".into(), launcher: "l".into(), ..Kept::default() });
        signed_off(&app, &running).await;
        signed_off(&app, &gone).await;
        assert!(app.read().kept_held(&running).is_some() && app.read().kept_held(&gone).is_none());
        drop(std::fs::remove_file(&at));
    }

    /// What he asked for: after his computer restarted the tower started every chat it ran, dozens at once.
    #[tokio::test]
    async fn an_agent_whose_holder_is_gone_when_the_tower_starts_is_kept_and_not_started() {
        let held = serde_json::json!({ "by": "lines", "fresh": [], "resume": [], "line": "{text}" });
        let app = crate::tower::http::tests::app_with("left-unstarted", serde_json::json!({ "launchers": { "l": { "harness": "tool-one", "argv": ["true"], "held": held } } }));
        let id = new_id();
        // a folder that is there: one whose folder has gone is never carried on
        let folder = std::env::temp_dir().to_string_lossy().into_owned();
        {
            let mut inner = app.change();
            inner.check_in(&airband_core::agent::Agent { cwd: Some(folder.clone()), deliver: Some(Deliver::Held), ..crate::adapters::agent_with(&id, "tool-one") }).unwrap();
            inner.held.push(Kept { id: id.to_string(), cwd: folder.clone(), launcher: "l".into(), session: Some(id.to_string()), ..Kept::default() });
        }
        // it was in the middle of a turn, and he had asked it to stop: the case that left it stuck, since every
        // word he sent waited for the end of a turn its process was no longer there to end
        {
            let mut inner = app.change();
            let s = inner.session(&id).unwrap();
            (s.waiting, s.interrupting) = (false, true);
        }
        carry_on(&app).await;
        let inner = app.read();
        assert!(inner.kept_held(&id).is_some(), "kept, with its chat");
        let s = inner.find(&id).unwrap();
        assert!(s.unstarted && s.holder_pid.is_none(), "and nothing was started for it");
        assert!(s.waiting && !s.interrupting, "the turn its process left is over, so his words reach it");
        let said = inner.roster_entries(&Holding::of(&app.cfg()));
        assert!(said.iter().any(|r| r.id.as_str() == id && r.unstarted && r.was_working), "a radio is told it is not started, and that it was working");
        // and he is told once that work stopped, in a line that deserves a notification
        let told: Vec<&Entry> = inner.log.iter().filter(|e| e.agent.as_deref() == Some(id.as_str()) && e.kind == Some(Kind::Report) && e.full.contains("restarted while this chat was working")).collect();
        assert_eq!(told.len(), 1, "{:?}", inner.log.iter().map(|e| &e.full).collect::<Vec<_>>());
        drop(inner);
        // and nothing but him starts it: a schedule or another agent with words for it is turned away, unless
        // he has turned on bringing chats back after a restart
        assert!(waits_for_him(&app, &id));
        app.settings.change(|cfg| cfg.resume_terminal_chats = true).unwrap();
        assert!(!waits_for_him(&app, &id));
        app.settings.change(|cfg| cfg.resume_terminal_chats = false).unwrap();
        app.change().session(&id).unwrap().unstarted = false;
        assert!(!waits_for_him(&app, &id), "one he has started is spoken to by anything, as before");
    }

    #[test]
    fn a_folder_no_team_could_hold_is_never_one_an_agent_is_started_or_taken_over_in() {
        let inner = Inner::default();
        assert!(!a_team_can_hold(&inner, "/"));
    }
}
