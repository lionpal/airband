//! Running triggers, and questions agents put to him on purpose (docs/design/agents.md).
//!
//! The engine reads the agents in memory and hands this the triggers of those held here ([`set_derived`]). The
//! tower looks every few seconds for one whose time has come, or whose events have arrived (`tick`), and runs it
//! (`fire`): its gate first, then its words to its agent, carried on first if its session has ended, or started
//! when it has none. A run is a record from the moment it fires to the end of the turn it started
//! ([`turn_ended`]); one that ends is an event (`run.done`, `run.failed`), and one that fails is a line in his chat
//! that notifies him. A question an agent puts to him (`ask`) is a card whose answer goes back to that agent under
//! the question's id, and is kept.
//!
//! Kept in the tower's database (`schedules`, `runs`, `questions`), so all of it outlives the sessions, the tower
//! and the computer.
use super::*;
use airband_core::engine::{ASKED, Event};
use super::engine::bus;
use airband_core::schedule::{Listed, Run, RunState, Schedule, ScheduleState, When};

mod ask;
mod fire;
mod watch;
pub(super) use watch::Watch;
pub(super) use ask::{ask, asked};

/// How often the tower looks for a schedule whose time has come, and at runs that have gone on too long.
pub(super) const LOOK_EVERY: Duration = Duration::from_secs(15);
/// How many of a schedule's newest runs the list shows.
const RUNS_LISTED: usize = 5;
/// How much of what an agent said at the end of a run is kept with the run.
const SAID_KEPT: usize = 280;
/// How many events wait for a trigger at most: older ones beyond these are let go, and the run told how many.
const EVENTS_WAITING: usize = 50;

/// What the tower keeps of the schedules while it runs: read from the database once, and written back on every
/// change. Held only for short sections, never while the tower's own state is held.
#[derive(Default)]
pub(super) struct Book {
    kept: Mutex<Kept>,
}

#[derive(Default)]
pub(super) struct Kept {
    loaded: bool,
    pub(super) schedules: BTreeMap<String, Schedule>,
    /// When each runs next, as last worked out: worked out again when it runs or changes.
    next: HashMap<String, Option<u64>>,
    /// Runs that have not ended, by their id.
    pub(super) open: HashMap<String, Run>,
    /// Events each trigger waits on that have arrived and not yet been told, by the trigger's id, and how many
    /// more were let go.
    pending: HashMap<String, (Vec<Event>, usize)>,
    /// The digest of the charter each agent in memory was last told, by its file: told again only when it changes
    /// or its session is new.
    told: HashMap<String, String>,
    /// What a trigger's gate printed for runs that could not reach its agent (busy, or gone), by the trigger's
    /// id: told with its next run, which comes soon (`fire::RETRY`), whatever its gate then prints. A gate that
    /// hands its items over as it prints them loses none.
    pub(super) carried: HashMap<String, Vec<String>>,
    /// Consecutive identical failure reason per schedule: `(why, count)`. Cleared on success or schedule update
    /// so a broken trigger (such as a removed session) notifies once and backs off instead of spamming every run.
    failures: HashMap<String, (String, u32)>,
}

impl Book {
    pub(super) fn with<R>(&self, f: impl FnOnce(&mut Kept) -> R) -> R {
        f(&mut crate::lock::held(&self.kept))
    }
}

impl Kept {
    /// The open run of this schedule, if one has not ended.
    fn open_run(&self, schedule: &str) -> Option<&Run> {
        self.open.values().find(|r| r.schedule == schedule)
    }
    /// When this one runs next, from now: nothing while it is not on, or has no time left to run.
    fn next_of(&mut self, id: &str, now: u64) -> Option<u64> {
        if let Some(known) = self.next.get(id) {
            return *known;
        }
        let s = self.schedules.get(id)?;
        let running = self.open_run(id).is_some();
        let waiting = self.pending.get(id).is_some_and(|(events, _)| !events.is_empty());
        let next = match &s.when {
            // events that arrived run it, once its last run has ended
            // reports to a lead run nothing by themselves: they go with its next run
            When::On { topic } if airband_core::engine::rides_along(topic) => None,
            When::On { .. } => (s.state == ScheduleState::On && waiting && !running).then_some(now),
            _ if s.state == ScheduleState::On => {
                let mut t = next_time(s, running, now);
                // Back off repeating `every` schedules that keep failing with the exact same error.
                if matches!(s.when, When::Every { .. }) && self.carried.get(id).is_none_or(Vec::is_empty)
                    && let Some((_, count)) = self.failures.get(id)
                    && *count >= 2
                {
                    let backoff: u64 = if *count == 2 { 3600 } else { 6 * 3600 };
                    let base = s.last_ended.or(s.last_run).unwrap_or(now);
                    t = t.map(|due| due.max(base.saturating_add(backoff)));
                }
                t
            }
            _ => None,
        };
        self.next.insert(id.to_string(), next);
        next
    }
}

/// When a schedule runs next. A cron's next minute after it last ran (or was allowed); an `every`'s minutes after
/// its last run ended, and nothing while one has not; a one-off's moment, until it has run.
pub(super) fn next_time(s: &Schedule, running: bool, now: u64) -> Option<u64> {
    let from = s.last_run.or(s.allowed_at).unwrap_or(s.made_at);
    match &s.when {
        When::Once { at } => s.last_run.is_none().then_some(*at),
        When::On { .. } => None,
        // A cron tick during a run can still be useful when it ends. Leave
        // last_run alone and consider one catch-up within the allowed window.
        When::Every { .. } | When::Cron { .. } if running => None,
        When::Every { minutes } => Some(s.last_ended.or(s.last_run).or(s.allowed_at).unwrap_or(now) + u64::from(*minutes) * 60),
        When::Cron { cron } => {
            let cron = airband_core::schedule::Cron::parse(cron).ok()?;
            let earliest = s.last_ended.unwrap_or(0).saturating_sub(u64::from(s.within_minutes) * 60 + 1);
            next_minute(&cron, from.max(earliest), &jiff::tz::TimeZone::system())
        }
    }
}

/// The first whole minute after `after` (seconds since 1970) whose time in `tz` the cron matches, within a year.
pub(super) fn next_minute(cron: &airband_core::schedule::Cron, after: u64, tz: &jiff::tz::TimeZone) -> Option<u64> {
    const YEAR: u64 = 366 * 24 * 3600;
    let mut t = (after / 60 + 1) * 60;
    let end = t + YEAR;
    while t < end {
        let at = jiff::Timestamp::from_second(i64::try_from(t).ok()?).ok()?.to_zoned_datetime(tz.clone());
        let moment = airband_core::schedule::Moment { minute: at.minute() as u8, hour: at.hour() as u8, day: at.day() as u8, month: at.month() as u8, weekday: at.weekday().to_sunday_zero_offset() as u8 };
        if cron.matches(moment) {
            return Some(t);
        }
        // an hour that cannot match is passed in one step
        let hour_could = (0..60).any(|minute| cron.matches(airband_core::schedule::Moment { minute, ..moment }));
        t += if hour_could { 60 } else { 60 * (60 - u64::from(moment.minute)) };
    }
    None
}

/// The database's side: each schedule and run is a JSON document under its id.
mod kept {
    use super::*;
    use rusqlite::{OptionalExtension, params};

    pub(super) fn schedules(store: &Store) -> Vec<Schedule> {
        let db = store.conn();
        let Ok(mut q) = db.prepare("select doc from schedules") else { return Vec::new() };
        let rows = q.query_map([], |r| r.get::<_, String>(0)).map(|rows| rows.flatten().collect::<Vec<_>>()).unwrap_or_default();
        rows.iter()
            .filter_map(|doc| serde_json::from_str(doc).map_err(|e| log(format!("schedules: one could not be read ({e}); it is left as it is"))).ok())
            .collect()
    }
    pub(super) fn put_schedule(store: &Store, s: &Schedule) {
        let doc = serde_json::to_string(s).expect("a schedule writes");
        if let Err(e) = store.conn().execute("insert or replace into schedules (id, doc) values (?1, ?2)", params![s.id, doc]) {
            log(format!("schedules: {} could not be written ({e})", short_id(&s.id)));
        }
    }
    pub(super) fn remove_schedule(store: &Store, id: &str) {
        let db = store.conn();
        drop(db.execute("delete from schedules where id = ?1", params![id]));
        drop(db.execute("delete from runs where schedule = ?1", params![id]));
    }
    pub(super) fn put_run(store: &Store, r: &Run) {
        let doc = serde_json::to_string(r).expect("a run writes");
        // A fast stop or answer can reach the database before the write
        // marking its run as started. Never reopen a finished run.
        let sql = "insert into runs (id, schedule, at, doc) values (?1, ?2, ?3, ?4)
            on conflict(id) do update set doc = excluded.doc
            where json_extract(runs.doc, '$.ended') is null";
        if let Err(e) = store.conn().execute(sql, params![r.id, r.schedule, (r.at * 1000) as i64, doc]) {
            log(format!("schedules: run {} could not be written ({e})", short_id(&r.id)));
        }
    }
    /// The newest runs of a schedule, newest first.
    pub(super) fn runs(store: &Store, schedule: &str, most: usize) -> Vec<Run> {
        let db = store.conn();
        let Ok(mut q) = db.prepare("select doc from runs where schedule = ?1 order by at desc limit ?2") else { return Vec::new() };
        q.query_map(params![schedule, most as i64], |r| r.get::<_, String>(0)).map(|rows| rows.flatten().filter_map(|d: String| serde_json::from_str(&d).ok()).collect()).unwrap_or_default()
    }
    /// Runs that had not ended when the tower last stopped.
    pub(super) fn unended(store: &Store) -> Vec<Run> {
        let db = store.conn();
        let Ok(mut q) = db.prepare("select doc from runs order by at desc limit 500") else { return Vec::new() };
        q.query_map([], |r| r.get::<_, String>(0)).map(|rows| rows.flatten().filter_map(|d: String| serde_json::from_str::<Run>(&d).ok()).filter(|r| !r.state.ended()).collect()).unwrap_or_default()
    }
    pub(super) fn put_question(store: &Store, q: &airband_core::schedule::Question) {
        let doc = serde_json::to_string(q).expect("a question writes");
        if let Err(e) = store.conn().execute("insert or replace into questions (id, at, doc) values (?1, ?2, ?3)", params![q.id, (q.asked * 1000) as i64, doc]) {
            log(format!("questions: {} could not be written ({e})", short_id(&q.id)));
        }
    }
    pub(super) fn question(store: &Store, id: &str) -> Option<airband_core::schedule::Question> {
        let doc: Option<String> = store.conn().query_row("select doc from questions where id = ?1", params![id], |r| r.get(0)).optional().ok().flatten();
        doc.and_then(|d: String| serde_json::from_str(&d).ok())
    }
    pub(super) fn waiting_questions(store: &Store) -> Vec<airband_core::schedule::Question> {
        let db = store.conn();
        let Ok(mut q) = db.prepare("select doc from questions order by at desc limit 500") else { return Vec::new() };
        q.query_map([], |r| r.get::<_, String>(0)).map(|rows| rows.flatten().filter_map(|d: String| serde_json::from_str::<airband_core::schedule::Question>(&d).ok()).filter(|q| q.state == airband_core::schedule::Asked::Waiting).collect()).unwrap_or_default()
    }
}

/// Read what was kept, once. A run that had not ended when the tower stopped is over: nobody heard how it ended,
/// so it is failed, and its schedule runs again at its next time. A question still open is over too: its card
/// went with the tower.
async fn load(app: &Arc<App>) {
    if app.schedules.with(|k| k.loaded) {
        return;
    }
    let (schedules, unended, questions) = app.db(|store| (kept::schedules(store), kept::unended(store), kept::waiting_questions(store))).await;
    let now = now_secs();
    let ended: Vec<Run> = unended.into_iter().map(|mut r| {
        r.state = RunState::Failed;
        r.ended = Some(now);
        r.why = Some("the tower stopped before it ended".into());
        r
    }).collect();
    let questions: Vec<airband_core::schedule::Question> = questions.into_iter().map(|mut q| {
        q.state = airband_core::schedule::Asked::Unanswered;
        q.why = Some("the tower stopped before it was answered".into());
        q
    }).collect();
    if !ended.is_empty() || !questions.is_empty() {
        log(format!("schedules: {} runs and {} questions open when the tower stopped are over", ended.len(), questions.len()));
        app.db(move |store| {
            ended.iter().for_each(|r| kept::put_run(store, r));
            questions.iter().for_each(|q| kept::put_question(store, q));
        })
        .await;
    }
    let count = schedules.len();
    app.schedules.with(|k| {
        if k.loaded {
            return;
        }
        k.schedules = schedules.into_iter().map(|s| (s.id.clone(), s)).collect();
        k.loaded = true;
    });
    if count > 0 {
        log(format!("schedules: {count} kept"));
    }
}

/// Write one run as it is now; an ended one is no longer open, and its schedule's end is set by it.
async fn save_run(app: &Arc<App>, r: Run) {
    let ended_schedule = app.schedules.with(|k| {
        if r.state.ended() {
            k.open.remove(&r.id);
            k.next.remove(&r.schedule);
            if matches!(r.state, RunState::Done | RunState::Quiet) {
                k.failures.remove(&r.schedule);
            }
            let s = k.schedules.get_mut(&r.schedule)?;
            s.last_ended = r.ended;
            Some(s.clone())
        } else {
            k.open.insert(r.id.clone(), r.clone());
            None
        }
    });
    app.db(move |store| {
        kept::put_run(store, &r);
        if let Some(s) = ended_schedule {
            kept::put_schedule(store, &s);
        }
    })
    .await;
}

/// A waiting trigger checks for a free turn every few seconds. Peer replies
/// wake on the turn boundary itself and can otherwise take every free turn.
/// Give a trigger that already waited one poll two chances to claim it.
pub(super) fn peer_grace(app: &App, agent: &str) -> Option<Duration> {
    let now = now_secs();
    app.schedules.with(|k| k.open.values().any(|r| {
        r.state == RunState::Waiting && r.agent.as_deref() == Some(agent)
            && now.saturating_sub(r.at) >= fire::BUSY_LOOK.as_secs().max(1)
            && k.schedules.get(&r.schedule).is_some_and(|s| !s.fresh && s.state == ScheduleState::On
                && s.agent.as_deref() == Some(agent))
    })).then_some(fire::BUSY_LOOK * 2)
}

/// One look: each schedule whose time has come is run, and a run that has gone on past its time fails.
pub(super) async fn tick(app: &Arc<App>) {
    load(app).await;
    reconcile_runs(app).await;
    watch::supervise(app).await;
    let now = now_secs();
    let due: Vec<(Schedule, u64)> = app.schedules.with(|k| {
        let ids: Vec<String> = k.schedules.keys().cloned().collect();
        ids.into_iter().filter_map(|id| k.next_of(&id, now).filter(|t| *t <= now).map(|t| (k.schedules[&id].clone(), t))).collect()
    });
    for (s, due_at) in due {
        drop(start_run(app, s, due_at, now).await);
    }
    let overdue: Vec<Run> = app.schedules.with(|k| {
        k.open.values().filter(|r| {
            let within = k.schedules.get(&r.schedule).map_or(Schedule::USUAL_WITHIN, |s| s.within_minutes);
            // waiting on a busy agent counts too: a run that cannot start in its time has failed
            now.saturating_sub(r.at) > u64::from(within) * 60 + fire::BUSY_WAIT.as_secs()
        }).cloned().collect()
    });
    for mut r in overdue {
        let within = app.schedules.with(|k| k.schedules.get(&r.schedule).map_or(Schedule::USUAL_WITHIN, |s| s.within_minutes));
        r.state = RunState::Failed;
        r.ended = Some(now);
        r.why = Some(format!("its agent's turn had not ended after {within} minutes"));
        failed(app, &r).await;
        save_run(app, r).await;
    }
}

/// A trigger's time has come: it is written down as run now, so it is never run twice for one time, and its
/// run goes on apart, with the events it waited on. Skipped, and written down so, when its last run has not
/// ended, or when its time was missed (the computer was off or asleep) by longer than a run may take: a cron's
/// work at the wrong time of day is not its work. A run of `every` that was missed runs at once. The run, when
/// one started.
async fn start_run(app: &Arc<App>, due: Schedule, due_at: u64, now: u64) -> Option<Run> {
    // Another due schedule may have waited on a write. Never put an old
    // definition back over an edit or a pause that arrived in the meantime.
    let (s, still_open) = app.schedules.with(|k| {
        let still_open = k.open_run(&due.id).is_some();
        let s = k.schedules.get_mut(&due.id)?;
        if *s != due {
            return None;
        }
        s.last_run = Some(now);
        if let When::Once { .. } = s.when {
            s.state = ScheduleState::Over;
        }
        k.next.remove(&s.id);
        Some((s.clone(), still_open))
    })?;
    let saved = s.clone();
    app.db(move |store| kept::put_schedule(store, &saved)).await;
    let mut run = Run { id: config::random_hex(8), schedule: s.id.clone(), at: now, state: RunState::Waiting, ended: None, agent: s.agent.clone(), said: None, why: None };
    let late = now.saturating_sub(due_at);
    let missed = matches!(s.when, When::Cron { .. } | When::Once { .. }) && late > u64::from(s.within_minutes) * 60;
    if still_open || missed {
        run.state = RunState::Skipped;
        run.ended = Some(now);
        run.why = Some(if still_open { "its last run had not ended".into() } else { format!("missed by {} minutes: the computer was off or asleep", late / 60) });
        log(format!("trigger {}: skipped ({})", short_id(&s.id), run.why.as_deref().unwrap_or_default()));
        // a skipped run is not the open one, which still ends by itself
        app.db(move |store| kept::put_run(store, &run)).await;
        return None;
    }
    let (events, let_go) = app.schedules.with(|k| {
        k.next.remove(&s.id);
        let (mut events, mut let_go) = k.pending.remove(&s.id).unwrap_or_default();
        // and the reports waiting for this agent, whatever runs it
        let along: Vec<String> = k.schedules.values().filter(|o| o.id != s.id && o.agent_file.is_some() && o.agent_file == s.agent_file && matches!(&o.when, When::On { topic } if airband_core::engine::rides_along(topic))).map(|o| o.id.clone()).collect();
        for id in along {
            if let Some((more, gone)) = k.pending.remove(&id) {
                events.extend(more);
                let_go += gone;
            }
        }
        events.sort_by_key(|e| e.at);
        (events, let_go)
    });
    log(format!("trigger {}: runs{}", short_id(&s.id), if events.is_empty() { String::new() } else { format!(" with {} events", events.len()) }));
    save_run(app, run.clone()).await;
    let (app2, run2) = (app.clone(), run.clone());
    app.tasks.now("a trigger's run", async move { fire::fire(&app2, s, run2, events, let_go).await });
    Some(run)
}

/// The triggers of the agents in memory this computer holds, as the engine read them: each kept with when it
/// last ran, and those no longer among them dropped (a run of one still open ends by itself).
pub(super) async fn set_derived(app: &Arc<App>, derived: Vec<Schedule>) {
    load(app).await;
    let (changed, gone) = app.schedules.with(|k| {
        let ids: HashSet<String> = derived.iter().map(|s| s.id.clone()).collect();
        let gone: Vec<String> = k.schedules.keys().filter(|id| !ids.contains(*id)).cloned().collect();
        for id in &gone {
            k.schedules.remove(id);
            k.next.remove(id);
            k.pending.remove(id);
            k.failures.remove(id);
        }
        let mut changed = Vec::new();
        for mut s in derived {
            if let Some(old) = k.schedules.get(&s.id) {
                s.last_run = old.last_run;
                s.last_ended = old.last_ended;
                if old.state == ScheduleState::Over {
                    s.state = ScheduleState::Over;
                }
                if *old == s {
                    continue;
                }
            }
            k.next.remove(&s.id);
            k.failures.remove(&s.id);
            k.schedules.insert(s.id.clone(), s.clone());
            changed.push(s);
        }
        (changed, gone)
    });
    if changed.is_empty() && gone.is_empty() {
        return;
    }
    app.db(move |store| {
        changed.iter().for_each(|s| kept::put_schedule(store, s));
        gone.iter().for_each(|id| kept::remove_schedule(store, id));
    })
    .await;
}

/// Has an agent in memory a run here that has not ended?
pub(super) fn running(app: &App, file: &str) -> bool {
    app.schedules.with(|k| k.open.values().any(|r| k.schedules.get(&r.schedule).is_some_and(|s| s.agent_file.as_deref() == Some(file))))
}

/// Events that arrived: each kept for the triggers here that wait on its topic, unless it is of the agent the
/// trigger is for (its own runs, what it published).
pub(super) fn events_arrived(app: &Arc<App>, events: &[Event]) {
    let waiting = app.schedules.with(|k| k.schedules.values().filter_map(|s| match &s.when {
        When::On { topic } if topic != ASKED && s.state == ScheduleState::On => Some((s.clone(), topic.clone())),
        _ => None,
    }).collect::<Vec<_>>());
    for (s, topic) in waiting {
        let family = bus::schedule_family(app, &s);
        let incoming: Vec<_> = events.iter().filter(|e| {
            let addressed = e.author.is_some() && (e.topic.starts_with(airband_core::engine::REPORTS) || e.topic.starts_with(airband_core::engine::NEEDS));
            (!addressed || topic == e.topic) && airband_core::engine::topic_matches(&topic, &e.topic) && bus::may_deliver(app, e, family.as_ref())
        }).collect();
        if incoming.is_empty() { continue; }
        app.schedules.with(|k| {
            let (list, let_go) = k.pending.entry(s.id.clone()).or_default();
            list.extend(incoming.into_iter().cloned());
            let excess = list.len().saturating_sub(EVENTS_WAITING);
            list.drain(..excess);
            *let_go += excess;
            k.next.remove(&s.id);
        });
    }
}

/// Run an agent in memory held here now, as asked: its trigger for being asked, with these words.
pub(super) async fn run_agent(app: &Arc<App>, file: &str, prompt: String, sender: Option<&airband_core::peer::local::Sender>) -> Result<Run, String> {
    load(app).await;
    let s = app.schedules.with(|k| k.schedules.values().find(|s| s.agent_file.as_deref() == Some(file) && matches!(&s.when, When::On { topic } if topic == ASKED)).cloned());
    let s = s.ok_or("it has no trigger here to run")?;
    let (from, author) = bus::publisher(app, sender)?;
    let asked = Event { id: config::random_hex(12), topic: ASKED.into(), text: prompt, from, author, at: now_secs() };
    if !bus::may_deliver(app, &asked, bus::schedule_family(app, &s).as_ref()) {
        return Err("Only a worker and its direct parent can exchange requests.".into());
    }
    reconcile_runs(app).await;
    if running(app, file) {
        return Err("its last run has not ended".into());
    }
    app.schedules.with(|k| k.pending.insert(s.id.clone(), (vec![asked], 0)));
    let now = now_secs();
    start_run(app, s, now, now).await.ok_or_else(|| "it could not be run".to_string())
}

/// A session can disappear while a run still owns its trigger. Release only
/// that run. The next due turn uses the current binding and the normal launch
/// lock. Never send the interrupted prompt again.
async fn reconcile_runs(app: &Arc<App>) {
    let now = now_secs();
    // Clear orphaned runs that never attached to a session after startup timeout.
    let unattached: Vec<Run> = app.schedules.with(|k| {
        let ids: Vec<String> = k.open.values()
            .filter(|r| r.state == RunState::Running && r.agent.is_none() && now.saturating_sub(r.at) > 180)
            .map(|r| r.id.clone())
            .collect();
        ids.into_iter().filter_map(|id| k.open.remove(&id)).collect()
    });
    for orphaned in unattached {
        finish_turn(app, orphaned, None, Some("The scheduled run did not finish starting."), true);
    }
    let candidates: Vec<_> = app.schedules.with(|k| k.open.values().filter_map(|r| {
        let s = k.schedules.get(&r.schedule)?;
        if r.state != RunState::Running || s.fresh || s.state != ScheduleState::On || s.agent_file.is_none() {
            return None;
        }
        Some((r.id.clone(), r.agent.clone()?, s.agent.clone()))
    }).collect());
    for (run, old, owner) in candidates {
        let lock = app.reviving.one_at_a_time(&old);
        let Ok(_one) = lock.try_lock() else { continue };
        let same_owner = owner.as_deref() == Some(old.as_str());
        let eligible = |inner: &Inner| {
            if inner.restarting.contains(&old) || held::being_taken_over(inner, &old) { return false; }
            if !same_owner {
                // A handoff chose a successor (or cleared the dead binding). A matching name alone
                // cannot authorize a transfer or a second writer.
                return inner.find(&old).is_none() && inner.kept_held(&old).is_none()
                    && owner.as_deref().is_none_or(|o| inner.find(o).is_some_and(|s| !s.archived));
            }
            watch::gone(app, inner, &old)
        };
        if !eligible(&app.read()) || !edges::holder::absent(&old).await { continue; }
        if same_owner && peers::has_turn_or_delivery(app, &old) { continue; }
        if !eligible(&app.read()) { continue; }
        let removed = app.schedules.with(|k| {
            let r = k.open.get(&run)?;
            let s = k.schedules.get(&r.schedule)?;
            if r.state != RunState::Running || r.agent.as_ref() != Some(&old)
                || s.agent != owner || s.fresh || s.state != ScheduleState::On { return None; }
            k.next.remove(&r.schedule);
            k.open.remove(&run)
        });
        let Some(interrupted) = removed else { continue };
        if same_owner && !app.schedules.with(|k| k.open.values().any(|r|
            r.state == RunState::Running && r.agent.as_ref() == Some(&old))) {
            let mut inner = app.change();
            if eligible(&inner) && let Some(s) = inner.session(&old) {
                s.waiting = true;
                s.holder_missing = false;
                s.scheduled = None;
                s.scheduled_recovery = true;
                inner.tell();
            }
        }
        finish_turn(app, interrupted, None, Some("The scheduled session ended without a result."), true);
    }
}

/// Stopping a run to send another message is a skip. Keep the reason in
/// its history without raising an alarm or publishing a result.
pub(super) fn turn_ended(app: &Arc<App>, agent: &str, said: Option<&str>, failed_why: Option<&str>, cancelled: bool) {
    let run = app.schedules.with(|k| {
        let id = k.open.values().find(|r| r.state == RunState::Running && r.agent.as_deref() == Some(agent))?.id.clone();
        k.open.remove(&id)
    });
    if let Some(run) = run {
        finish_turn(app, run, said, failed_why, cancelled);
    }
}

/// He ended the session explicitly and its holder is already gone. Older towers
/// could leave more than one run assigned to that same holder. None can answer.
pub(super) fn session_ended(app: &Arc<App>, agent: &str) {
    let runs = app.schedules.with(|k| {
        let ids: Vec<_> = k.open.values().filter(|r| r.state == RunState::Running && r.agent.as_deref() == Some(agent)).map(|r| r.id.clone()).collect();
        ids.into_iter().filter_map(|id| k.open.remove(&id)).collect::<Vec<_>>()
    });
    for run in runs {
        finish_turn(app, run, None, Some("The session was ended."), true);
    }
}

fn finish_turn(app: &Arc<App>, mut run: Run, said: Option<&str>, failed_why: Option<&str>, cancelled: bool) {
    run.ended = Some(now_secs());
    run.said = said.map(|s| airband_core::prose::clip(s.trim(), SAID_KEPT)).filter(|s| !s.is_empty());
    match failed_why {
        Some(why) => {
            run.state = if cancelled { RunState::Skipped } else { RunState::Failed };
            run.why = Some(airband_core::prose::clip(why, SAID_KEPT));
        }
        None => run.state = RunState::Done,
    }
    log(format!("trigger {}: run {} {:?}", short_id(&run.schedule), short_id(&run.id), run.state));
    let app2 = app.clone();
    app.tasks.now("a trigger's run ended", async move {
        if run.state == RunState::Failed {
            failed(&app2, &run).await;
        } else {
            ended(&app2, &run);
        }
        save_run(&app2, run).await;
    });
}

/// A run that ended is an event, so what waits on its agent's work can go on: `run.done`, with what its agent
/// said, or `run.failed`, with why.
fn ended(app: &Arc<App>, r: &Run) {
    ended_with(app, r, None);
}

fn ended_with(app: &Arc<App>, r: &Run, printed: Option<&str>) {
    let Some(s) = app.schedules.with(|k| k.schedules.get(&r.schedule).cloned()) else { return };
    let (topic, text) = match r.state {
        RunState::Done => ("run.done", r.said.clone().unwrap_or_default()),
        RunState::Failed => (airband_core::engine::RUN_FAILED, r.why.clone().unwrap_or_default()),
        _ => return,
    };
    let mut text = format!("{} ({}): {text}", s.callsign, s.when.said());
    if let Some(p) = printed.map(str::trim).filter(|p| !p.is_empty()) {
        text.push_str(&format!("\nIts check had printed this, which it has not been told yet (it goes with its next run, in a few minutes):\n{p}"));
    }
    let family = r.agent.as_deref().map(|id| peers::family(&app.read(), id)).filter(|f| f.name.is_some() || f.worker).or_else(|| bus::schedule_family(app, &s));
    let Some(family) = family else { return };
    let name = family.name.clone().unwrap_or(s.callsign);
    if r.state == RunState::Failed && let Some(lead) = &family.parent {
        bus::tower_says(app, &airband_core::engine::needs_topic(lead), format!("A run failed. {text}"), Some((&name, family.clone())));
    }
    bus::tower_says(app, topic, text, Some((&name, family)));
}

/// A run failed: a line in his chat that notifies him, in the team of the agent it was for.
async fn failed(app: &Arc<App>, r: &Run) {
    failed_with(app, r, None).await;
}

/// A run failed, with what its gate printed when it had printed something the run could not tell its agent:
/// that goes with `run.failed`, so whoever oversees it can act on it. One of an agent that reports to another is
/// told to that one, not to him: his chat has it quietly. Identical consecutive failures on the same trigger
/// notify once and back off instead of spamming his feed on every cadence tick.
pub(super) async fn failed_with(app: &Arc<App>, r: &Run, printed: Option<&str>) {
    let why = r.why.clone().unwrap_or_else(|| "no reason was given".into());
    let repeat = app.schedules.with(|k| {
        k.next.remove(&r.schedule);
        let entry = k.failures.entry(r.schedule.clone()).or_insert_with(|| (why.clone(), 0));
        if entry.0 == why {
            entry.1 = entry.1.saturating_add(1);
        } else {
            *entry = (why.clone(), 1);
        }
        entry.1
    });
    if repeat > 1 && printed.is_none_or(|p| p.trim().is_empty()) {
        log(format!("trigger {}: still failing with the same error ({repeat}x); suppressing repeat notice", short_id(&r.schedule)));
        return;
    }
    let s = app.schedules.with(|k| k.schedules.get(&r.schedule).cloned());
    let has_lead = s.as_ref().and_then(|s| bus::schedule_family(app, s)).is_some_and(|f| f.parent.is_some());
    let (name, team, reports) = {
        let inner = app.read();
        let agent = s.as_ref().and_then(|s| s.agent.as_deref());
        let team = agent.and_then(|a| inner.find(a)).map(|s| s.team.clone());
        let reports = has_lead || agent.is_some_and(|a| !inner.can_ping_user(a));
        (s.map(|s| s.name).unwrap_or_default(), team, reports)
    };
    let said = format!("{name} failed: {why}");
    // the line shows the start of why; the whole of it is there when he opens it
    let short = format!("{name} failed: {}", airband_core::prose::clip(&why, 80));
    {
        let mut inner = app.change();
        let id = config::random_hex(8);
        inner.record(Entry { id: id.clone(), from: name.split(" · ").next().unwrap_or(&name).to_string(), team, kind: Some(if reports { Kind::Fyi } else { Kind::Report }), more: short != said, short: Some(short), full: said, ..Entry::default() });
        if !reports {
            push::consider(app, &mut inner, &id);
        }
        inner.tell();
    }
    ended_with(app, r, printed);
}

/// Every trigger run here, with its newest runs and when it runs next.
pub(super) async fn list(app: &Arc<App>) -> Vec<Listed> {
    load(app).await;
    let now = now_secs();
    let all: Vec<(Schedule, Option<u64>)> = app.schedules.with(|k| {
        let ids: Vec<String> = k.schedules.keys().cloned().collect();
        ids.into_iter().map(|id| {
            let next = k.next_of(&id, now);
            (k.schedules[&id].clone(), next)
        }).collect()
    });
    app.db(move |store| {
        all.into_iter().map(|(schedule, next)| {
            let runs = kept::runs(store, &schedule.id, RUNS_LISTED);
            Listed { schedule, next, runs }
        }).collect()
    })
    .await
}

#[cfg(test)]
mod tests;
#[cfg(test)]
pub(super) use tests::scheduled_turn;
