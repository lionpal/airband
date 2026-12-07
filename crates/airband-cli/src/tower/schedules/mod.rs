//! Schedules, and questions agents put to him on purpose (docs/design/schedules.md).
//!
//! An agent asks for a schedule (`make`); nothing runs until he allows it on a card. The tower looks every few
//! seconds for one whose time has come (`tick`) and runs it (`fire`): its gate first, then its words to its
//! agent, carried on first if its session has ended. A run is a record from the moment it fires to the end of
//! the turn it started ([`turn_ended`]); one that fails is a line in his chat that notifies him. A question an
//! agent puts to him (`ask`) is a card whose answer goes back to that agent under the question's id, and is kept.
//!
//! Kept in the tower's database (`schedules`, `runs`, `questions`), so all of it outlives the sessions, the tower
//! and the computer. Nothing runs while schedules are off here (`schedules_on`); they are kept all the same.
use super::*;
use airband_core::schedule::{Act, Listed, Run, RunState, Schedule, ScheduleState, Schedules, When};

mod ask;
mod fire;
mod make;
pub(super) use ask::{ask, asked};
pub(super) use make::make;

/// How often the tower looks for a schedule whose time has come, and at runs that have gone on too long.
pub(super) const LOOK_EVERY: Duration = Duration::from_secs(15);
/// How many of a schedule's newest runs the list shows.
const RUNS_LISTED: usize = 5;
/// How much of what an agent said at the end of a run is kept with the run.
const SAID_KEPT: usize = 280;

/// What the tower keeps of the schedules while it runs: read from the database once, and written back on every
/// change. Held only for short sections, never while the tower's own state is held.
#[derive(Default)]
pub(super) struct Book {
    kept: Mutex<Kept>,
}

#[derive(Default)]
struct Kept {
    loaded: bool,
    schedules: BTreeMap<String, Schedule>,
    /// When each runs next, as last worked out: worked out again when it runs or changes.
    next: HashMap<String, Option<u64>>,
    /// Runs that have not ended, by their id.
    open: HashMap<String, Run>,
}

impl Book {
    fn with<R>(&self, f: impl FnOnce(&mut Kept) -> R) -> R {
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
        let next = if s.state == ScheduleState::On { next_time(s, running, now) } else { None };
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
        When::Every { .. } if running => None,
        When::Every { minutes } => Some(s.last_ended.or(s.last_run).or(s.allowed_at).unwrap_or(now) + u64::from(*minutes) * 60),
        When::Cron { cron } => {
            let cron = airband_core::schedule::Cron::parse(cron).ok()?;
            next_minute(&cron, from, &jiff::tz::TimeZone::system())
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
        if let Err(e) = store.conn().execute("insert or replace into runs (id, schedule, at, doc) values (?1, ?2, ?3, ?4)", params![r.id, r.schedule, (r.at * 1000) as i64, doc]) {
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

/// Write one schedule as it is now, and work out again when it runs next.
async fn save(app: &Arc<App>, s: Schedule) {
    app.schedules.with(|k| {
        k.next.remove(&s.id);
        k.schedules.insert(s.id.clone(), s.clone());
    });
    app.db(move |store| kept::put_schedule(store, &s)).await;
}

/// Write one run as it is now; an ended one is no longer open, and its schedule's end is set by it.
async fn save_run(app: &Arc<App>, r: Run) {
    let ended_schedule = app.schedules.with(|k| {
        if r.state.ended() {
            k.open.remove(&r.id);
            k.next.remove(&r.schedule);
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

/// One look: each schedule whose time has come is run, and a run that has gone on past its time fails.
pub(super) async fn tick(app: &Arc<App>) {
    if !app.cfg().schedules_on {
        return;
    }
    load(app).await;
    let now = now_secs();
    let due: Vec<(Schedule, u64)> = app.schedules.with(|k| {
        let ids: Vec<String> = k.schedules.keys().cloned().collect();
        ids.into_iter().filter_map(|id| k.next_of(&id, now).filter(|t| *t <= now).map(|t| (k.schedules[&id].clone(), t))).collect()
    });
    for (s, due_at) in due {
        start_run(app, s, due_at, now).await;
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

/// A schedule's time has come: it is written down as run now, so it is never run twice for one time, and its
/// run goes on apart. Skipped, and written down so, when its last run has not ended, or when its time was missed
/// (the computer was off or asleep) by longer than a run may take: a cron's work at the wrong time of day is not
/// its work. A run of `every` that was missed runs at once.
async fn start_run(app: &Arc<App>, mut s: Schedule, due_at: u64, now: u64) {
    let still_open = app.schedules.with(|k| k.open_run(&s.id).is_some());
    s.last_run = Some(now);
    if let When::Once { .. } = s.when {
        s.state = ScheduleState::Over;
    }
    save(app, s.clone()).await;
    let mut run = Run { id: config::random_hex(8), schedule: s.id.clone(), at: now, state: RunState::Waiting, ended: None, agent: s.agent.clone(), said: None, why: None };
    let late = now.saturating_sub(due_at);
    let missed = matches!(s.when, When::Cron { .. } | When::Once { .. }) && late > u64::from(s.within_minutes) * 60;
    if still_open || missed {
        run.state = RunState::Skipped;
        run.ended = Some(now);
        run.why = Some(if still_open { "its last run had not ended".into() } else { format!("missed by {} minutes: the computer was off or asleep", late / 60) });
        log(format!("schedule {}: skipped ({})", short_id(&s.id), run.why.as_deref().unwrap_or_default()));
        // a skipped run is not the open one, which still ends by itself
        app.db(move |store| kept::put_run(store, &run)).await;
        return;
    }
    log(format!("schedule {}: runs", short_id(&s.id)));
    save_run(app, run.clone()).await;
    let app2 = app.clone();
    app.tasks.now("a schedule's run", async move { fire::fire(&app2, s, run).await });
}

/// An agent here ended a turn: a run that is its turn is over, done, or failed with the reason its tool gave.
pub(super) fn turn_ended(app: &Arc<App>, agent: &str, said: Option<&str>, failed_why: Option<&str>) {
    let run = app.schedules.with(|k| k.open.values().find(|r| r.state == RunState::Running && r.agent.as_deref() == Some(agent)).cloned());
    let Some(mut run) = run else { return };
    run.ended = Some(now_secs());
    run.said = said.map(|s| airband_core::prose::clip(s.trim(), SAID_KEPT)).filter(|s| !s.is_empty());
    match failed_why {
        Some(why) => {
            run.state = RunState::Failed;
            run.why = Some(airband_core::prose::clip(why, SAID_KEPT));
        }
        None => run.state = RunState::Done,
    }
    log(format!("schedule {}: run {} {:?}", short_id(&run.schedule), short_id(&run.id), run.state));
    let app2 = app.clone();
    app.tasks.now("a schedule's run ended", async move {
        if run.state == RunState::Failed {
            failed(&app2, &run).await;
        }
        save_run(&app2, run).await;
    });
}

/// A run failed: a line in his chat that notifies him, in the team of the agent it was for.
async fn failed(app: &Arc<App>, r: &Run) {
    let (name, team) = {
        let s = app.schedules.with(|k| k.schedules.get(&r.schedule).cloned());
        let inner = app.read();
        let team = s.as_ref().and_then(|s| s.agent.as_deref()).and_then(|a| inner.find(a)).map(|s| s.team.clone());
        (s.map(|s| s.name).unwrap_or_default(), team)
    };
    let why = r.why.clone().unwrap_or_else(|| "no reason was given".into());
    let said = format!("Schedule \"{name}\" failed: {why}");
    let mut inner = app.change();
    let id = config::random_hex(8);
    inner.record(Entry { id: id.clone(), from: format!("Schedule · {name}"), team, kind: Some(Kind::Report), short: Some(said.clone()), full: said, ..Entry::default() });
    push::consider(app, &mut inner, &id);
    inner.tell();
}

/// Every schedule, with its newest runs and when it runs next.
pub(super) async fn list(app: &Arc<App>) -> Schedules {
    load(app).await;
    let now = now_secs();
    let all: Vec<(Schedule, Option<u64>)> = app.schedules.with(|k| {
        let ids: Vec<String> = k.schedules.keys().cloned().collect();
        ids.into_iter().map(|id| {
            let next = k.next_of(&id, now);
            (k.schedules[&id].clone(), next)
        }).collect()
    });
    let schedules = app
        .db(move |store| {
            all.into_iter().map(|(schedule, next)| {
                let runs = kept::runs(store, &schedule.id, RUNS_LISTED);
                Listed { schedule, next, runs }
            }).collect()
        })
        .await;
    Schedules { on: app.cfg().schedules_on, schedules }
}

/// Pause, resume, run now or remove one. An agent may do these to the schedules it made, and he to any (from his
/// own command line, which names no agent). Err is what the asker is told.
pub(super) async fn act(app: &Arc<App>, id: &str, act: Act, from: Option<&airband_core::peer::local::Sender>) -> Result<Listed, String> {
    load(app).await;
    let s = app.schedules.with(|k| k.schedules.get(id).cloned()).ok_or("there is no schedule with that id")?;
    if let Some(from) = from {
        let asker = peers::sender(&app.read(), from).map(|(id, _, _)| id);
        if asker.is_none() || (asker != s.agent && asker != s.asker) {
            return Err("an agent can change only the schedules it made".into());
        }
    }
    let mut s = s;
    match act {
        Act::Pause if s.state == ScheduleState::On => s.state = ScheduleState::Paused,
        Act::Resume if s.state == ScheduleState::Paused => s.state = ScheduleState::On,
        Act::Pause | Act::Resume => return Err(format!("it is {:?}, so it cannot be {}", s.state, if act == Act::Pause { "paused" } else { "resumed" }).to_lowercase()),
        Act::Run if s.state == ScheduleState::On || s.state == ScheduleState::Paused => {
            if !app.cfg().schedules_on {
                return Err(make::OFF.into());
            }
            let now = now_secs();
            start_run(app, s.clone(), now, now).await;
            s = app.schedules.with(|k| k.schedules.get(id).cloned()).unwrap_or(s);
        }
        Act::Run => return Err("only a schedule the user allowed can be run".into()),
        Act::Remove => {
            app.schedules.with(|k| {
                k.schedules.remove(id);
                k.next.remove(id);
                k.open.retain(|_, r| r.schedule != id);
            });
            let id2 = id.to_string();
            app.db(move |store| kept::remove_schedule(store, &id2)).await;
            log(format!("schedule {}: removed", short_id(id)));
            return Ok(Listed { schedule: s, next: None, runs: Vec::new() });
        }
    }
    if act != Act::Run {
        save(app, s.clone()).await;
        log(format!("schedule {}: {act:?}", short_id(id)));
    }
    let next = app.schedules.with(|k| k.next_of(id, now_secs()));
    let id2 = id.to_string();
    let runs = app.db(move |store| kept::runs(store, &id2, RUNS_LISTED)).await;
    Ok(Listed { schedule: s, next, runs })
}

#[cfg(test)]
mod tests;
