//! A run can time out before its tool exits. Keep the watch on the actual
//! scheduled turn until it ends or another turn takes its place.
use super::*;

const QUIET: u64 = 60 * 60 * 1000;
const CONFIRM: u64 = 60 * 1000;

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub(in crate::tower) struct Watch {
    schedule: String,
    pub(super) run: String,
    since: u64,
    requested: bool,
    #[serde(skip)]
    observed: Option<(u32, u64, u64)>,
}

impl Watch {
    pub(super) fn new(schedule: &str, run: &str, since: u64) -> Self {
        Self { schedule: schedule.into(), run: run.into(), since, requested: false, observed: None }
    }
}

fn protected(inner: &Inner, s: &Session) -> bool {
    let id = &s.agent.id;
    s.waiting || s.interrupting || s.archived || s.calling || s.helpers != 0 || s.subagents != 0
        || s.at_keyboard.is_some() || !s.queue.is_empty() || s.agent.deliver != Some(Deliver::Held)
        || inner.restarting.contains(id) || held::being_taken_over(inner, id)
        || inner.kept_held(id).is_none() || inner.mail.sending(id)
        || inner.permits.values().any(|p| p.agent_id == *id && p.decided.is_none())
}

pub(super) fn gone(app: &App, inner: &Inner, id: &str) -> bool {
    inner.find(id).is_some_and(|s| s.holder_missing && !protected(inner, s)
        && s.agent.pid.or(s.holder_pid).is_some()
        && !s.agent.pid.into_iter().chain(s.holder_pid).any(|pid| app.procs.alive(pid))
        && inner.state_at(s, &inner.open_ids(), now_ms()) == AgentState::Stalled)
}

fn owner(app: &App, id: &str, watch: &Watch) -> bool {
    app.schedules.with(|k| k.schedules.get(&watch.schedule).is_some_and(|s|
        s.state == ScheduleState::On && !s.fresh && s.agent_file.is_some() && s.agent.as_deref() == Some(id))
        && !k.open.values().any(|r| r.state == RunState::Running && r.agent.as_deref() == Some(id) && r.id != watch.run))
}

// A quiet hour must be on this turn. An old chat's last activity could predate
// delivery by days. A prompt, helper or tool call cancels the observation.
fn quiet(inner: &Inner, id: &str, run: &str, now: u64) -> Option<(u32, u64)> {
    let s = inner.find(id)?;
    let w = s.scheduled.as_ref()?;
    let last = w.since.max(s.active_at).max(s.helper_at);
    if w.run != run || w.requested || s.holder_missing || now.saturating_sub(last) < QUIET
        || protected(inner, s) { return None }
    let open = inner.open_ids();
    if inner.state_at(s, &open, now) != AgentState::Working
        || inner.log.iter().any(|e| e.agent.as_deref() == Some(id) && open.contains(&e.id)) {
        return None;
    }
    Some((s.holder_pid?, last))
}

pub(super) fn observe(inner: &mut Inner, id: &str, run: &str, now: u64) -> Option<(u32, u64)> {
    let state = quiet(inner, id, run, now);
    let w = inner.session(id)?.scheduled.as_mut().filter(|w| w.run == run)?;
    match (state, w.observed) {
        (Some((pid, last)), Some((p, l, at))) if (pid, last) == (p, l) =>
            (now.saturating_sub(at) >= CONFIRM).then_some((pid, last)),
        _ => {
            w.observed = state.map(|(pid, last)| (pid, last, now));
            None
        }
    }
}

pub(super) async fn supervise(app: &Arc<App>) {
    let watched: Vec<_> = app.read().sessions.iter().filter_map(|s|
        Some((s.agent.id.clone(), s.scheduled.clone()?))).collect();
    for (id, w) in watched {
        let lock = app.reviving.one_at_a_time(&id);
        let Ok(_one) = lock.try_lock() else { continue };
        if !owner(app, &id, &w) || peers::has_turn_or_delivery(app, &id) { continue }
        // The ordinary run may already have been closed as overdue, including
        // by a tower restart. Only free its own abandoned reservation.
        if gone(app, &app.read(), &id) && !app.schedules.with(|k| k.open.contains_key(&w.run))
            && edges::holder::absent(&id).await && owner(app, &id, &w) && !peers::has_turn_or_delivery(app, &id) {
            let mut inner = app.change();
            if gone(app, &inner, &id) && let Some(s) = inner.session(&id)
                && s.scheduled.as_ref().is_some_and(|current| current.run == w.run) {
                s.scheduled = None;
                s.waiting = true;
                s.holder_missing = false;
                s.scheduled_recovery = true;
                inner.tell();
            }
            continue;
        }
        let now = now_ms();
        if w.requested || now.saturating_sub(w.since) < QUIET { continue }
        let Some((pid, last)) = observe(&mut app.change(), &id, &w.run, now) else { continue };
        // Verify identity on the very pipe carrying End. A lost acknowledgment
        // must never cause a second End or a speculative replacement.
        let current = || {
            if !owner(app, &id, &w) || peers::has_turn_or_delivery(app, &id) { return false }
            let mut inner = app.change();
            if quiet(&inner, &id, &w.run, now_ms()) != Some((pid, last)) { return false }
            let Some(watch) = inner.session(&id).and_then(|s| s.scheduled.as_mut()) else { return false };
            watch.requested = true;
            inner.tell();
            true
        };
        let result = edges::holder::retire(&id, pid, current).await;
        let mut inner = app.change();
        if inner.find(&id).and_then(|s| s.scheduled.as_ref()).is_some_and(|v| v.run == w.run && v.requested) {
            let why = if result.is_ok() {
                "No progress for over an hour. Asked the scheduled agent to end. The next run can resume after it exits."
            } else {
                "No progress for over an hour. The scheduled agent did not confirm shutdown. Check it before restarting."
            };
            intake::enqueue(&mut inner, &id, true, why.into(), Some(Kind::Fyi), Vec::new(), None);
            inner.tell();
        }
    }
}
