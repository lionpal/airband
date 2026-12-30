//! Agents defined in memory: each a file under `agents/`, its settings (TOML between `+++` lines) and then its
//! charter in his words. Every look (`settle`) reads them all and, for each:
//! - a file that does not read is listed as broken, with why;
//! - a version he has not allowed is put to him on a card, by its home computer, once; only his Allow, kept by
//!   its digest and passed to every computer, lets that version run;
//! - an allowed one is held by one computer at a time: its home, or while that one is away the next in its
//!   list that is there (a lease, renewed every minute and passed on with the rest); it goes back to an earlier
//!   one that is there again once it is between runs;
//! - the computer that holds it runs its triggers (`schedules::set_derived`).
use super::*;
use std::path::{Path, PathBuf};
use airband_core::engine::{AGENTS_FOLDER, AVATAR, AgentHead, AgentListed, AgentState, Allowed, Lease, NeverListed, Trigger, split_agent_file, topic_reads};
use airband_core::schedule::{Gate, Schedule, ScheduleState, When};
use rusqlite::params;

/// How long a lease lasts unrenewed, and how long a computer not heard from still counts as there.
const LEASE_SECS: u64 = 180;
const ALIVE_SECS: u64 = 180;
/// How long after a card went unanswered it is put to him again.
const ASK_AGAIN_SECS: u64 = 6 * 3600;
/// How long a card stays open.
const CARD_SECS: u64 = 3 * 24 * 3600;
/// How long a released lease is still passed on, so the others hear of it.
const RELEASED_TOLD_SECS: u64 = 600;
/// How much of a file the card shows before "more".
const SHOWN: usize = 200;
/// The tool an agent's runs use when its file names none: the catalogue's first coding tool (its rows are
/// numbered in the order to prefer them).
pub(super) fn usual_harness() -> String {
    airband_core::catalog::built().tools.first().map(|t| t.id.clone()).unwrap_or_default()
}

/// An agent's file read: its head and charter, or why it does not read.
pub(in crate::tower) fn read(body: &str) -> Result<(AgentHead, String), String> {
    let (head, charter) = split_agent_file(body)?;
    let head: AgentHead = toml_edit::de::from_str(head).map_err(|e| format!("its settings do not read: {}", e.to_string().lines().next().unwrap_or_default()))?;
    let name = head.name.trim();
    if name.is_empty() || name.chars().count() > 60 {
        return Err("give it a name of 1 to 60 characters".into());
    }
    for t in &head.when {
        when_of(t)?;
        if t.within.is_some_and(|w| w == 0 || w > 24 * 60) {
            return Err("within is 1 to 1440 minutes".into());
        }
        if t.gate.as_deref().is_some_and(|g| g.trim().is_empty()) {
            return Err("a gate needs a command".into());
        }
    }
    Ok((head, charter.to_string()))
}

/// When a trigger fires: exactly one of `cron`, `every`, `at` and `on`.
pub(in crate::tower) fn when_of(t: &Trigger) -> Result<When, String> {
    let set = [t.cron.is_some(), t.every.is_some(), t.at.is_some(), t.on.is_some()].iter().filter(|s| **s).count();
    if set != 1 {
        return Err("each trigger has one of cron, every, at or on".into());
    }
    let when = if let Some(cron) = &t.cron {
        When::Cron { cron: cron.clone() }
    } else if let Some(minutes) = t.every {
        When::Every { minutes }
    } else if let Some(at) = &t.at {
        When::Once { at: moment(at)? }
    } else {
        let topic = t.on.clone().unwrap_or_default();
        if topic != "*" && !topic_reads(topic.strip_suffix(".*").unwrap_or(&topic)) {
            return Err(format!("{topic} is not an event's topic: words joined by dots, ending .* for all under it"));
        }
        When::On { topic }
    };
    when.check()?;
    Ok(when)
}

/// A moment, exact (`2026-12-08T09:00:00Z`) or in his computer's local time (`2026-12-08 09:00`).
pub(in crate::tower) fn moment(at: &str) -> Result<u64, String> {
    let at = at.trim();
    let exact = at.parse::<jiff::Timestamp>().ok().or_else(|| at.parse::<jiff::civil::DateTime>().ok().and_then(|d| d.to_zoned_datetime(jiff::tz::TimeZone::system()).ok()).map(|z| z.timestamp()));
    let t = exact.ok_or_else(|| format!("{at} is not a time: 2026-12-08 09:00, in this computer's time, or with a zone"))?;
    u64::try_from(t.as_second()).map_err(|_| format!("{at} is before 1970"))
}

/// Where an agent works on this computer: the memory folder, a team's folder, or a folder.
pub(super) fn folder_of(app: &App, folder: Option<&str>) -> Result<String, String> {
    let Some(folder) = folder.map(str::trim).filter(|f| !f.is_empty()) else { return Ok(app.engine.dir().to_string_lossy().into_owned()) };
    let path = if let Some(rest) = folder.strip_prefix("~/").or_else(|| folder.strip_prefix("~\\").filter(|_| cfg!(windows))) { Some(config::home().join(rest)) } else { Path::new(folder).is_absolute().then(|| PathBuf::from(folder)) };
    if let Some(path) = path {
        return if airband_io::files::metadata(&path).is_ok_and(|m| m.is_dir()) { Ok(path.to_string_lossy().into_owned()) } else { Err(format!("the folder {folder} is not on this computer")) };
    }
    let inner = app.read();
    inner.team_called(folder).and_then(|id| inner.teams.get(&id).and_then(|t| t.folder.clone())).ok_or_else(|| format!("no team called {folder} has a folder on this computer"))
}

/// A cron keeps its place in the schedule when only its words change. A different
/// time, gate or position still starts a new schedule.
pub(super) fn trigger_id(path: &str, i: usize, t: &Trigger) -> String {
    if t.cron.is_some() && t.prompt.is_some() {
        return original_id(path, i, &Trigger { prompt: None, ..t.clone() });
    }
    original_id(path, i, t)
}

pub(super) fn original_id(path: &str, i: usize, t: &Trigger) -> String {
    memory::digest(&format!("{path}#{i}#{}", serde_json::to_string(t).unwrap_or_default()))[..16].to_string()
}

/// What `settle` reads from the database at once.
struct Read {
    docs: Vec<airband_core::engine::Doc>,
    /// Each allowed version (path, digest), with when he allowed it; and each he refused.
    allowed: HashMap<(String, String), u64>,
    refused: HashSet<(String, String)>,
    bound: HashMap<String, String>,
    /// The Agent Builder chats that have not yet become the agent they made ([`becomes`]).
    builders: HashSet<String>,
    /// When each Agent Builder chat was created (seconds since 1970), when recorded.
    builders_at: HashMap<String, u64>,
    /// Open Agent Builder chats started from another chat: builder agent id -> source chat id.
    builders_from: HashMap<String, String>,
    /// The body of the version of each agent's file allowed last, by path: (digest, body).
    last_allowed: HashMap<String, (String, String)>,
    /// Each agent's picture in memory (`<name>/avatar.jpg`), and its version.
    avatars: HashMap<String, String>,
    purposes: HashMap<String, String>,
}

fn read_all(store: &Store) -> Read {
    let db_rows = |sql: &str| -> Vec<(String, String, i64, i64)> {
        let db = store.conn();
        let Ok(mut q) = db.prepare(sql) else { return Vec::new() };
        q.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).map(|rows| rows.flatten().collect()).unwrap_or_default()
    };
    let mut allowed = HashMap::new();
    let mut refused = HashSet::new();
    for (path, digest, at, no) in db_rows("select path, digest, at, refused from allowed") {
        if no != 0 {
            refused.insert((path, digest));
        } else {
            allowed.insert((path, digest), at as u64);
        }
    }
    let bound = {
        let db = store.conn();
        db.prepare("select name, agent from bound").ok().map(|mut q| q.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))).map(|rows| rows.flatten().collect()).unwrap_or_default()).unwrap_or_default()
    };
    // each agent's picture, by its path in memory (`avatars/<id>.jpg` or legacy `<name>/avatar.jpg`), and its version
    let avatars = {
        let db = store.conn();
        db.prepare("select path, digest from memory where gone = 0 and (path like ?1 or path like ?2)")
            .ok()
            .map(|mut q| {
                q.query_map(params![format!("{}/%.jpg", airband_core::engine::AVATARS_FOLDER), format!("%/{AVATAR}")], |r| {
                    Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?.chars().take(16).collect::<String>()))
                })
                .map(|rows| rows.flatten().collect())
                .unwrap_or_default()
            })
            .unwrap_or_default()
    };
    let last_allowed = {
        let db = store.conn();
        db.prepare("select path, digest, body from allowed_body").ok().map(|mut q| q.query_map([], |r| Ok((r.get::<_, String>(0)?, (r.get::<_, String>(1)?, r.get::<_, String>(2)?)))).map(|rows| rows.flatten().collect()).unwrap_or_default()).unwrap_or_default()
    };
    let purposes = store.conn().prepare("select digest, sentence from agent_purposes").ok()
        .and_then(|mut q| q.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).ok().map(|rows| rows.flatten().collect())).unwrap_or_default();
    let (builders, builders_at) = store.conn().prepare("select agent, coalesce(created_at, 0) from builders").ok()
        .and_then(|mut q| q.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?.max(0) as u64))).ok().map(|rows| {
            let mut set = HashSet::new();
            let mut at = HashMap::new();
            for (id, t) in rows.flatten() {
                set.insert(id.clone());
                at.insert(id, t);
            }
            (set, at)
        }))
        .unwrap_or_default();
    let builders_from = store.conn().prepare("select agent, source from builders where source is not null and source != ''").ok()
        .and_then(|mut q| q.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).ok().map(|rows| rows.flatten().collect())).unwrap_or_default();
    Read { purposes, docs: memory::under(store, AGENTS_FOLDER), allowed, refused, bound, builders, builders_at, builders_from, avatars, last_allowed }
}

/// The version of an agent's file allowed last, kept here: what runs while a change to it waits on his Allow.
async fn keep_allowed_body(app: &Arc<App>, path: &str, digest: &str, body: &str) {
    let (path, digest, body) = (path.to_string(), digest.to_string(), body.to_string());
    app.db(move |store| drop(store.conn().execute(
        "insert or replace into allowed_body(path,digest,body) select path,digest,body from memory where path=?1 and digest=?2 and body=?3 and gone=0",
        params![path, digest, body]))).await;
}

/// An Agent Builder chat becomes the agent it made, once he allows that agent's file and the file names the chat
/// as its session: the chat is called by the agent's name, and the agent runs in it from then on. An agent whose
/// work is in another folder (a project) carries the whole conversation on in a session that works there, which
/// joins that folder's team; the old chat is archived. Done once, as soon as the chat has finished its turn.
async fn becomes(app: &Arc<App>, chat: &str, name: &str, key: &str, folder: Option<&str>) {
    let (app2, chat, name, key) = (app.clone(), chat.to_string(), name.to_string(), key.to_string());
    let folder = folder.map(String::from);
    // off the list first, so the next look does not start this again
    let done = chat.clone();
    {
        let mut inner = app.change();
        if inner.builder_for.remove(&done).is_some() {
            inner.tell();
        }
    }
    app.db(move |store| drop(store.conn().execute("delete from builders where agent = ?1", [done]))).await;
    app.tasks.now("an Agent Builder chat becomes its agent", async move {
        let app = app2;
        let cwd = folder.as_deref().map(|f| folder_of(&app, Some(f))).transpose().unwrap_or(None);
        let here = app.read().find(&chat).and_then(|s| s.agent.cwd.clone());
        let same = |a: &str, b: &str| airband_io::files::real_path(Path::new(a)).ok() == airband_io::files::real_path(Path::new(b)).ok() || a.trim_end_matches('/') == b.trim_end_matches('/');
        let id = match (cwd, here) {
            (Some(cwd), Some(here)) if !same(&cwd, &here) => {
                let mut moved = Err(String::new());
                // it is usually still telling him the agent is ready: moved once that turn is over
                for _ in 0..BECOME_TRIES {
                    moved = crate::tower::held::history::relocate(&app, &chat, &cwd).await;
                    if !moved.as_ref().is_err_and(|why| why.starts_with(BUSY)) {
                        break;
                    }
                    tokio::time::sleep(Duration::from_secs(BECOME_WAIT_SECS)).await;
                }
                match moved {
                    Ok(new) => {
                        bind(&app, &key, &new).await;
                        new
                    }
                    Err(why) => {
                        log(format!("{name} runs in its Agent Builder chat, which could not move to {cwd}: {why}"));
                        chat
                    }
                }
            }
            _ => chat,
        };
        {
            let mut inner = app.change();
            if let Err(why) = inner.rename_agent(&id, &name) {
                log(format!("the chat that made {name} keeps its name: {why}"));
            }
            inner.tell();
        }
        changed(&app);
    });
}

/// How many times, and how far apart, an Agent Builder chat still in its turn is tried again ([`becomes`]).
const BECOME_TRIES: u32 = 120;
const BECOME_WAIT_SECS: u64 = 5;
/// How a held agent refuses to move while it is in the middle of a turn.
const BUSY: &str = "Wait for this agent to finish its turn";

/// The agent on the radio an agent defined in memory runs in, from now on.
pub(in crate::tower) async fn bind(app: &Arc<App>, name: &str, agent: &str) {
    let (name, agent) = (name.to_string(), agent.to_string());
    app.db(move |store| drop(store.conn().execute("insert or replace into bound (name, agent) values (?1, ?2)", params![name, agent]))).await;
}

/// Bind a defined agent to its active session by both its immutable charter id and its legacy name key.
pub(in crate::tower) async fn bind_charter(app: &Arc<App>, id: &str, name: &str, session: Option<&str>, agent: &str) {
    let id_key = bound_id_key(id, session);
    let legacy_key = bound_key(name, session);
    let agent = agent.to_string();
    app.db(move |store| {
        drop(store.conn().execute("insert or replace into bound (name, agent) values (?1, ?2)", params![id_key, agent]));
        drop(store.conn().execute("insert or replace into bound (name, agent) values (?1, ?2)", params![legacy_key, agent]));
    }).await;
}

/// An agent defined in memory was handed off to a new session: it runs in that one from now on, and its file
/// says the tool and settings it now runs with (and the computer, when it came here from another), so its next
/// run starts the same way. He asked for this himself, so the changed file is allowed as he allowed the last.
/// Err is words for him: the session carries the work on all the same.
pub(in crate::tower) async fn runs_in(app: &Arc<App>, name: &str, agent: &str, tool: Option<&str>, settings: &BTreeMap<String, Option<String>>, home: Option<&str>) -> Result<(), String> {
    let name = name.trim();
    let listed = app.engine.resolve_listed(None, name).ok_or_else(|| format!("there's no agent called {name} in memory on this computer"))?;
    let file = app.engine.dir().join(&listed.path);
    let body = airband_io::files::read_text(&file).map_err(|e| e.to_string())?.ok_or_else(|| format!("{} is not in memory on this computer", listed.path))?;
    let (head, _) = read(&body)?;
    let (cid, with_id) = airband_core::engine::ensure_charter_id(&listed.path, &body)?;
    let changed_body = handed_off_as(&with_id, tool, settings, home)?;
    if changed_body != body {
        airband_io::files::write_atomic(&file, changed_body.as_bytes()).map_err(|e| format!("its file could not be saved: {}", airband_core::prose::clip(&e.to_string(), 80)))?;
        let allowed = Allowed { path: listed.path.clone(), digest: memory::digest(&changed_body), at: now_secs(), by: format!("{}, handed off by the user", config::station(&app.cfg())) };
        app.db(move |store| sync::keep_allowed(store, &allowed, false)).await;
        sync::share_later(app);
    }
    bind_charter(app, &cid, &listed.name, head.session.as_deref(), agent).await;
    changed(app);
    Ok(())
}

/// An agent's file with its tool, settings and computer set as a handoff left them, and the rest exactly as
/// written. A change of tool lets go of the settings written for the old one: they are that tool's own.
pub(in crate::tower) fn handed_off_as(body: &str, tool: Option<&str>, settings: &BTreeMap<String, Option<String>>, home: Option<&str>) -> Result<String, String> {
    let (head, charter) = airband_core::engine::split_agent_file(body)?;
    let mut doc: toml_edit::DocumentMut = head.parse().map_err(|e: toml_edit::TomlError| format!("its settings could not be read: {}", airband_core::prose::clip(e.to_string().lines().next().unwrap_or_default(), 80)))?;
    let was = doc.get("harness").and_then(|h| h.as_str()).map(String::from).unwrap_or_else(|| usual_harness().to_string());
    if let Some(tool) = tool.filter(|t| *t != was) {
        doc["harness"] = toml_edit::value(tool);
        doc.remove("settings");
    }
    for (id, value) in settings {
        match value {
            Some(value) => doc["settings"][id.as_str()] = toml_edit::value(value.as_str()),
            None => {
                if let Some(table) = doc.get_mut("settings").and_then(|s| s.as_table_like_mut()) {
                    table.remove(id);
                }
            }
        }
    }
    if doc.get("settings").and_then(|s| s.as_table_like()).is_some_and(|t| t.is_empty()) {
        doc.remove("settings");
    }
    if let Some(home) = home {
        doc["home"] = toml_edit::value(home);
    }
    let mut head = doc.to_string();
    if !head.ends_with('\n') {
        head.push('\n');
    }
    Ok(format!("+++\n{head}+++\n{charter}"))
}

/// Under which key the session an agent runs in is kept: its name, for the session the engine keeps for it
/// (`keep`); its name and the session its file names, for one it names. So a file that comes to name another
/// session never reaches one it ran in before.
pub(in crate::tower) fn bound_key(name: &str, session: Option<&str>) -> String {
    match session.map(str::trim) {
        None | Some("" | "keep" | "fresh") => name.to_string(),
        Some(named) => format!("{name} @ {named}"),
    }
}

/// Canonical binding key using the charter's immutable id so renames never lose the bound session.
pub(in crate::tower) fn bound_id_key(id: &str, session: Option<&str>) -> String {
    match session.map(str::trim) {
        None | Some("" | "keep" | "fresh") => format!("id:{id}"),
        Some(named) => format!("id:{id} @ {named}"),
    }
}

/// Something it reads changed (memory, his allows from another computer): looked at again soon.
pub(in crate::tower) fn changed(app: &Arc<App>) {
    let app2 = app.clone();
    app.tasks.now("agents in memory looked at again", async move { settle(&app2).await });
}

/// The leases this computer holds, and those it gave back a little while ago, to pass on.
pub(in crate::tower) fn leases_held(app: &App) -> Vec<Lease> {
    let now = now_secs();
    app.engine.with(|k| k.mine.values().filter(|l| if l.released { l.until + RELEASED_TOLD_SECS > now } else { l.until > now }).cloned().collect())
}

/// Does this computer hold the agent now, and which computer does, as far as it knows? Taking, renewing and
/// giving back its lease as it goes.
fn holds(app: &App, name: &str, list: &[String], me: &str, now: u64, running: bool) -> (bool, Option<String>) {
    let Some(rank) = list.iter().position(|s| s == me) else {
        let known = app.engine.with(|k| k.leases.get(name).filter(|l| !l.released && l.until > now).map(|l| l.station.clone()));
        return (false, known.or_else(|| list.first().cloned()));
    };
    if list.len() == 1 {
        return (true, Some(me.to_string()));
    }
    if !app.cfg().peers_on {
        return (rank == 0, list.first().cloned());
    }
    app.engine.with(|k| {
        let started = *k.started.get_or_insert(now);
        let alive: Vec<bool> = list.iter().map(|s| s == me || k.heard.get(s).is_some_and(|t| now.saturating_sub(*t) < ALIVE_SECS)).collect();
        let earlier_alive = alive[..rank].iter().any(|a| *a);
        let first_alive = |upto: usize| list[..upto].iter().zip(&alive).find(|(_, a)| **a).map(|(s, _)| s.clone());
        let rank_of = |s: &str| list.iter().position(|x| x == s).unwrap_or(usize::MAX);
        let theirs = k.leases.get(name).filter(|l| l.station != me && !l.released && l.until > now && rank_of(&l.station) != usize::MAX).cloned();
        let mine = k.mine.get(name).is_some_and(|l| !l.released && l.until > now);
        let lease = |until: u64, released: bool| Lease { agent: name.to_string(), station: me.to_string(), until, released };
        if mine {
            // another holds it that comes earlier in its list: that one keeps it
            if let Some(t) = theirs.filter(|t| rank_of(&t.station) < rank) {
                k.mine.insert(name.to_string(), lease(now, true));
                return (false, Some(t.station));
            }
            if earlier_alive && !running {
                log(format!("engine: {name} goes back to a computer earlier in its list"));
                k.mine.insert(name.to_string(), lease(now, true));
                return (false, first_alive(rank));
            }
            k.mine.insert(name.to_string(), lease(now + LEASE_SECS, false));
            return (true, Some(me.to_string()));
        }
        if let Some(t) = theirs {
            return (false, Some(t.station));
        }
        // one taking over waits until it has had the time to hear from the others
        let settled = rank == 0 || now.saturating_sub(started) >= ALIVE_SECS;
        if !earlier_alive && settled {
            if rank > 0 {
                log(format!("engine: {name} taken over here; the computers before this one in its list are away"));
            }
            k.mine.insert(name.to_string(), lease(now + LEASE_SECS, false));
            return (true, Some(me.to_string()));
        }
        (false, first_alive(list.len()))
    })
}

fn computers(head: &AgentHead, author: &str) -> Vec<String> {
    let mut list = vec![head.home.clone().filter(|h| !h.trim().is_empty()).unwrap_or_else(|| author.to_string())];
    for also in &head.also {
        if !list.contains(also) { list.push(also.clone()); }
    }
    list
}

/// Team/folder display name derived from an agent's configured `folder` (resolved through this computer's team
/// names when possible, else the folder's final path segment so cross-OS paths like `/Users/.../ff` or
/// `C:\Users\...\arcady` still group under `ff` / `arcady`).
pub(super) fn team_for_folder(app: &App, folder: Option<&str>) -> Option<String> {
    let raw = folder.map(str::trim).filter(|f| !f.is_empty())?;
    // the state is let go before `folder_of`, which reads it too: held twice by one thread, it stops the tower
    {
        let inner = app.read();
        if let Some(id) = inner.team_called(raw)
            && let Some(name) = inner.team_name(&id)
        {
            return Some(name.to_string());
        }
    }
    if let Ok(resolved) = folder_of(app, Some(raw)) {
        let called = app.read().folder_called(&resolved).0;
        if called.is_some() {
            return called;
        }
    }
    raw.trim_end_matches(['/', '\\'])
        .rsplit(['/', '\\'])
        .find(|part| !part.is_empty())
        .map(str::to_string)
}

/// Read every agent in memory, and set what runs here.
pub(in crate::tower) async fn settle(app: &Arc<App>) {
    let _definitions = app.engine.definitions.write().await;
    let cfg = app.cfg();
    let me = config::station(&cfg);
    let known: HashSet<String> = cfg.peers.iter().map(|p| p.name.clone()).chain([me.clone()]).collect();
    let mut seen = app.db(read_all).await;
    let docs = seen.docs.clone();
    // Builders explicitly named in an approved charter's `session` field belong to that charter and must never
    // be adopted as a fallback by another `session = "keep"` charter in the same pass.
    let mut explicit_builders: HashSet<String> = HashSet::new();
    for doc in docs.iter().filter(|d| d.path.ends_with(".md")) {
        let digest = memory::digest(&doc.body);
        let body = if seen.allowed.contains_key(&(doc.path.clone(), digest)) {
            Some(doc.body.as_str())
        } else {
            seen.last_allowed.get(&doc.path)
                .filter(|(d, _)| seen.allowed.contains_key(&(doc.path.clone(), d.clone())))
                .map(|(_, b)| b.as_str())
        };
        if let Some(body) = body
            && let Ok((head, _)) = read(body)
            && !head.paused
            && let Some(sess) = head.session.as_deref().map(str::trim)
            && seen.builders.contains(sess)
        {
            explicit_builders.insert(sess.to_string());
        }
    }
    let now = now_secs();
    let mut listed = Vec::new();
    let mut derived = Vec::new();
    let mut names = HashSet::new();
    let mut held = HashSet::new();
    for doc in docs.iter().filter(|d| d.path.ends_with(".md")) {
        let digest = memory::digest(&doc.body);
        let cid = airband_core::engine::charter_id(&doc.path, &doc.body);
        let stem = doc.path.rsplit('/').next().unwrap_or(&doc.path).trim_end_matches(".md").to_string();
        let mut entry = AgentListed { id: Some(cid.clone()), name: stem, path: doc.path.clone(), team: None, state: AgentState::Broken, why: None, holder: None, agent: None, reports_to: None, manages: false, purpose: None, card: None, triggers: Vec::new(), harness: None, model: None, computers: Vec::new(), avatar: None, may: Vec::new(), asks: Vec::new(), never: Vec::new() };
        let (head, charter) = match read(&doc.body) {
            Ok(read) => read,
            Err(why) => {
                entry.why = Some(why);
                listed.push(entry);
                continue;
            }
        };
        entry.name = head.name.trim().to_string();
        entry.team = team_for_folder(app, head.folder.as_deref());
        entry.reports_to = head.reports_to.as_deref().map(str::trim).filter(|l| !l.is_empty()).map(String::from);
        entry.manages = head.manages;
        entry.purpose = purpose::for_card(app, &head.name, &charter, &seen.purposes);
        entry.avatar = seen
            .avatars
            .get(&airband_core::engine::avatar_path_for_id(&cid))
            .or_else(|| seen.avatars.get(&format!("{}/{AVATAR}", head.name.trim())))
            .cloned();
        entry.harness = head.harness.clone();
        entry.model = head.settings.get("model").cloned();
        entry.may = head.may.clone();
        entry.asks = head.asks.clone();
        let can_deny = can_deny(&cfg, &head);
        entry.never = head.never.iter().map(|n| NeverListed { says: n.says().to_string(), kept: can_deny && !n.deny().is_empty() }).collect();
        let list = computers(&head, &doc.by);
        entry.computers = list.clone();
        let key = (doc.path.clone(), digest.clone());
        let (doc, head, allowed_at) = match seen.allowed.get(&key).copied() {
            Some(at) => {
                // kept, so that a change waiting on his Allow leaves this version running
                if seen.last_allowed.get(&doc.path).is_none_or(|(d, _)| *d != digest) {
                    keep_allowed_body(app, &doc.path, &digest, &doc.body).await;
                }
                (doc.clone(), head, at)
            }
            None => {
                let refused = seen.refused.contains(&key);
                if refused {
                    entry.state = AgentState::Refused;
                    entry.why = Some("the user refused this version of its file".into());
                } else {
                    entry.state = AgentState::Asking;
                    entry.why = Some("this version of its file waits on the user's Allow".into());
                    let asks_here = list[0] == me || (!known.contains(&list[0]) && doc.by == me);
                    if asks_here {
                        ask(app, doc, &head, &list, &digest, &seen, &explicit_builders);
                        entry.card = app.engine.with(|k| k.cards.get(&doc.path).filter(|(d, _)| *d == digest).map(|(_, card)| card.clone()));
                    }
                }
                // the version he allowed last runs on meanwhile: a change waiting, or one he refused, stops nothing
                let before = seen.last_allowed.get(&doc.path).and_then(|(d, body)| seen.allowed.get(&(doc.path.clone(), d.clone())).map(|at| (body.clone(), *at)));
                let Some((body, at)) = before else {
                    listed.push(entry);
                    continue;
                };
                let Ok((old, _)) = read(&body) else {
                    listed.push(entry);
                    continue;
                };
                entry.why = Some(if refused { "the user refused a change to its file: it runs as it was" } else { "a change to its file waits on the user's Allow: it runs as it was meanwhile" }.into());
                (airband_core::engine::Doc { body, ..doc.clone() }, old, at)
            }
        };
        let doc = &doc;
        let cid = airband_core::engine::charter_id(&doc.path, &doc.body);
        // A proposed edit is displayed on the card; only the approved file identifies the session.
        entry.id = Some(cid.clone());
        entry.name = head.name.trim().to_string();
        entry.team = team_for_folder(app, head.folder.as_deref());
        entry.reports_to = ownership::lead(&head);
        entry.manages = head.manages;
        entry.avatar = seen
            .avatars
            .get(&airband_core::engine::avatar_path_for_id(&cid))
            .or_else(|| seen.avatars.get(&format!("{}/{AVATAR}", entry.name)))
            .cloned();
        let list = computers(&head, &doc.by);
        entry.computers = list.clone();
        if !names.insert(entry.name.clone()) {
            entry.why = Some("another agent's file has this name".into());
            listed.push(entry);
            continue;
        }
        if head.paused {
            entry.state = AgentState::Paused;
            listed.push(entry);
            continue;
        }
        let running = schedules::running(app, &doc.path);
        let (here, holder) = holds(app, &entry.name, &list, &me, now, running);
        entry.holder = holder;
        if !here {
            entry.state = AgentState::Elsewhere;
            listed.push(entry);
            continue;
        }
        match triggers(app, doc, &cid, &head, &seen, &explicit_builders, allowed_at) {
            Ok((triggers, agent)) => {
                // the session it runs in is kept, so it is carried on once it has ended
                if let Some(id) = &agent
                    && let Err(why) = ownership::attach(app, id, &doc.path, &doc.body, &head, false).await
                {
                    entry.why = Some(why);
                    listed.push(entry);
                    continue;
                }
                let id_key = bound_id_key(&cid, head.session.as_deref());
                let key = bound_key(&entry.name, head.session.as_deref());
                if let Some(a) = agent.as_deref() {
                    if seen.bound.get(&id_key).map(String::as_str) != Some(a) || seen.bound.get(&key).map(String::as_str) != Some(a) {
                        bind_charter(app, &cid, &entry.name, head.session.as_deref(), a).await;
                    }
                    seen.bound.insert(id_key.clone(), a.to_string());
                    seen.bound.insert(key.clone(), a.to_string());
                    if seen.builders.remove(a) {
                        becomes(app, a, &entry.name, &id_key, head.folder.as_deref()).await;
                    }
                }
                held.insert(entry.name.clone());
                entry.state = AgentState::Here;
                entry.agent = agent;
                derived.extend(triggers);
            }
            Err(why) => entry.why = Some(why),
        }
        listed.push(entry);
    }
    let engine_names: HashMap<String, String> = listed.iter().filter(|a| a.state == AgentState::Here).filter_map(|a| Some((a.name.to_lowercase(), a.agent.clone()?))).collect();
    {
        let mut inner = app.change();
        inner.engine_names = engine_names;
        for (builder, source) in seen.builders_from {
            inner.builder_for.entry(builder).or_insert(source);
        }
        inner.builder_for.retain(|builder, _| seen.builders.contains(builder));
    }
    app.engine.with(|k| {
        // a lease of an agent no longer held here (removed, refused, paused, broken) is given up
        for (name, lease) in k.mine.iter_mut() {
            if !held.contains(name) && !lease.released {
                lease.released = true;
                lease.until = now;
            }
        }
        k.listed = listed;
    });
    schedules::set_derived(app, derived).await;
}

/// What an agent is told when one that reports to it had something for him.
const NEEDS_PROMPT: &str = "An agent that reports to you had something for the user, which came to you instead (below, with who said it). Decide: deal with it yourself (answer that agent with send_to_agent), put it to the user if only they can decide or must know now (ask_user, or a short message), or keep it for your next update. Don't pass on what the user doesn't need.";

/// Each explicit trigger followed by the engine’s three implicit triggers. Their positions are part of their saved ids.
pub(super) fn triggers_of(head: &AgentHead) -> Vec<Trigger> {
    let name = head.name.trim();
    let asked = Trigger { on: Some(airband_core::engine::ASKED.into()), ..Trigger::default() };
    let needs = Trigger { on: Some(airband_core::engine::needs_topic(name)), prompt: Some(NEEDS_PROMPT.into()), ..Trigger::default() };
    let reports = Trigger { on: Some(airband_core::engine::reports_topic(name)), ..Trigger::default() };
    head.when.iter().cloned().chain([asked, needs, reports]).collect()
}

/// True when `value` looks like an airband/UUID session identifier (36-char hex UUID) rather than a human callsign.
fn looks_like_session_id(value: &str) -> bool {
    let b = value.as_bytes();
    b.len() == 36
        && b[8] == b'-'
        && b[13] == b'-'
        && b[18] == b'-'
        && b[23] == b'-'
        && b.iter().enumerate().all(|(i, c)| matches!(i, 8 | 13 | 18 | 23) || c.is_ascii_hexdigit())
}

/// Find the chat without attaching, renaming or moving it. Only an allowed file can do those.
fn session_for(app: &App, cid: &str, head: &AgentHead, seen: &Read, explicit_builders: &HashSet<String>, cwd: &str, allowed_at: u64) -> Result<Option<String>, String> {
    let name = head.name.trim();
    let session = head.session.as_deref().map(str::trim).unwrap_or("keep");
    let id_keep = bound_id_key(cid, None);
    Ok(match session {
        "fresh" => None,
        "keep" | "" => seen
            .bound
            .get(&id_keep)
            .or_else(|| seen.bound.get(name))
            .cloned()
            .or_else(|| matching_builder(app, seen, explicit_builders, cwd, name, allowed_at)),
        callsign => {
            // the session it already runs in under this charter id/name while that is on the radio (renamed since,
            // as an Agent Builder chat that became it is), else the session the file names, or, once that has ended,
            // the same session carried on: never another one this agent ran in before (under `keep`, or another name)
            let id_key = bound_id_key(cid, Some(callsign));
            let key = bound_key(name, Some(callsign));
            let bound_lookup = || seen.bound.get(&id_key).or_else(|| seen.bound.get(&key));
            let inner = app.read();
            let kept = bound_lookup().filter(|id| inner.find(id).is_some_and(|s| !s.archived)).cloned();
            let found = || inner.sessions.iter().find(|s| s.callsign.text() == callsign || s.agent.id.as_str() == callsign).map(|s| s.agent.id.clone());
            match kept.or_else(found).or_else(|| bound_lookup().cloned()) {
                Some(id) => Some(id),
                // If an old bound session UUID ended and is gone, allow starting a fresh session when woken
                // instead of permanently marking the agent broken.
                None if looks_like_session_id(callsign) => None,
                None => return Err(format!("no agent called {callsign} is on the radio here")),
            }
        }
    })
}

fn triggers(app: &App, doc: &airband_core::engine::Doc, cid: &str, head: &AgentHead, seen: &Read, explicit_builders: &HashSet<String>, allowed_at: u64) -> Result<(Vec<Schedule>, Option<String>), String> {
    let cwd = folder_of(app, head.folder.as_deref())?;
    let name = head.name.trim().to_string();
    let fresh = head.session.as_deref().map(str::trim) == Some("fresh");
    let agent = session_for(app, cid, head, seen, explicit_builders, &cwd, allowed_at)?;
    let harness = head.harness.clone().filter(|h| !h.trim().is_empty()).unwrap_or_else(usual_harness);
    let mut out = Vec::new();
    for (i, t) in triggers_of(head).iter().enumerate() {
        let when = match t.on.as_deref() {
            Some(topic) if i >= head.when.len() => When::On { topic: topic.to_string() },
            _ => when_of(t)?,
        };
        out.push(Schedule {
            id: trigger_id(&doc.path, i, t),
            name: format!("{name} · {}", when.said()),
            when,
            prompt: t.prompt.clone().unwrap_or_default(),
            prompt_file: None,
            gate: t.gate.clone().map(|command| Gate { command, within_seconds: t.gate_seconds.unwrap_or(Gate::USUAL_WITHIN) }),
            agent: agent.clone(),
            callsign: name.clone(),
            harness: harness.clone(),
            cwd: cwd.clone(),
            fresh,
            within_minutes: t.within.unwrap_or(Schedule::USUAL_WITHIN),
            state: ScheduleState::On,
            made_by: doc.by.clone(),
            asker: None,
            made_at: allowed_at,
            allowed_at: Some(allowed_at),
            last_run: None,
            last_ended: None,
            agent_file: Some(doc.path.clone()),
            settings: head.settings.clone(),
            deny: head.never.iter().flat_map(|n| n.deny().iter().cloned()).collect(),
        });
    }
    Ok((out, agent))
}

/// If a newly allowed agent file wrote `session = "keep"` (or omitted `session`) with no session bound yet,
/// adopt an unclaimed Agent Builder chat started before (or at) that approval — preferring one in the same
/// folder, or the sole open Agent Builder — so the builder chat still becomes the agent without letting
/// pre-existing unbound charters hijack a newly opened builder.
fn matching_builder(app: &App, seen: &Read, explicit_builders: &HashSet<String>, cwd: &str, name: &str, allowed_at: u64) -> Option<String> {
    if seen.builders.is_empty() {
        return None;
    }
    let inner = app.read();
    // If a live non-builder session already has this charter's name, never hijack an Agent Builder for it.
    if inner.sessions.iter().any(|s| !s.archived && !seen.builders.contains(s.agent.id.as_str()) && s.callsign.text().eq_ignore_ascii_case(name)) {
        return None;
    }
    let same = |a: &str, b: &str| airband_io::files::real_path(Path::new(a)).ok() == airband_io::files::real_path(Path::new(b)).ok() || a.trim_end_matches(['/', '\\']) == b.trim_end_matches(['/', '\\']);
    let eligible = |s: &&crate::tower::sessions::Session| {
        let id = s.agent.id.as_str();
        if s.archived || !seen.builders.contains(id) || explicit_builders.contains(id) {
            return false;
        }
        if inner.defined_as.contains_key(id) || seen.bound.values().any(|bound| bound == id) {
            return false;
        }
        let started = seen.builders_at.get(id).copied().filter(|&t| t > 0)
            .or_else(|| inner.given.get(&AgentId::new(id)).map(|g| g.at / 1000))
            .unwrap_or(0);
        allowed_at >= started
    };
    let live: Vec<&crate::tower::sessions::Session> = inner.sessions.iter().filter(eligible).collect();
    let in_folder: Vec<String> = live.iter()
        .filter(|s| s.agent.cwd.as_deref().is_some_and(|dir| same(dir, cwd)))
        .map(|s| s.agent.id.clone())
        .collect();
    if in_folder.len() == 1 {
        return in_folder.into_iter().next();
    }
    (live.len() == 1).then(|| live[0].agent.id.clone())
}

/// Put a version he has not allowed to him on a card, once (again only after one went unanswered a while).
/// Whether its coding tool, as this computer starts it, can be kept from tools (`Launcher::with_deny`): only then is
/// a `never` that names tools kept by airband.
fn can_deny(cfg: &config::Config, head: &AgentHead) -> bool {
    match crate::tower::held::holder_for(cfg, &head.harness.clone().unwrap_or_else(usual_harness)) {
        crate::tower::launch::Starts::This(l) => cfg.launchers.get(l.as_str()).is_some_and(|l| !l.with_deny.is_empty()),
        _ => false,
    }
}

fn ask(app: &Arc<App>, doc: &airband_core::engine::Doc, head: &AgentHead, list: &[String], digest: &str, seen: &Read, explicit_builders: &HashSet<String>) {
    let now = now_secs();
    let asked = app.engine.with(|k| {
        let asked = k.asking.get(&doc.path).is_some_and(|(d, again)| d == digest && again.is_none_or(|t| now < t));
        if !asked {
            k.asking.insert(doc.path.clone(), (digest.to_string(), None));
        }
        asked
    });
    if asked {
        return;
    }
    let name = head.name.trim();
    // A proposed rename or session change cannot move its own approval. New files can
    // put a card in an open Builder chat, without claiming the chat before Allow.
    let cid = airband_core::engine::charter_id(&doc.path, &doc.body);
    let before = seen.allowed.keys().any(|(p, _)| *p == doc.path);
    let chat = if before {
        seen.last_allowed.get(&doc.path)
            .and_then(|(_, body)| read(body).ok().map(|(old, _)| (airband_core::engine::charter_id(&doc.path, body), old)))
            .and_then(|(old_id, old)| {
                seen.bound
                    .get(&bound_id_key(&old_id, old.session.as_deref()))
                    .or_else(|| seen.bound.get(&bound_key(old.name.trim(), old.session.as_deref())))
                    .cloned()
            })
    } else {
        folder_of(app, head.folder.as_deref()).ok()
            .and_then(|cwd| session_for(app, &cid, head, seen, explicit_builders, &cwd, now_secs()).ok().flatten())
            .filter(|id| seen.builders.contains(id))
    };
    let what = if before { format!("let the agent \"{name}\" run as its changed file says (until then it runs as before)") } else { format!("let a new agent, \"{name}\", run") };
    let folder = head.folder.clone().unwrap_or_else(|| "the memory folder".into());
    let triggers: Vec<String> = head
        .when
        .iter()
        .map(|t| {
            let when = when_of(t).map(|w| w.said()).unwrap_or_default();
            match &t.gate {
                Some(g) => format!("- {when}, when this check exits 0: {g}"),
                None => format!("- {when}"),
            }
        })
        .collect();
    // what it may decide, asks about and never does, as its card says them: a never kept by its tool, or its word
    let lines = |title: &str, items: Vec<String>| if items.is_empty() { String::new() } else { format!("{title}:\n{}\n", items.iter().map(|i| format!("- {i}")).collect::<Vec<_>>().join("\n")) };
    let enforced = can_deny(&app.cfg(), head);
    let never = head.never.iter().map(|n| if n.deny().is_empty() || !enforced { n.says().to_string() } else { format!("{} (airband enforces this)", n.says()) }).collect();
    let card = format!("{}{}{}", lines("May decide", head.may.clone()), lines("Asks you", head.asks.clone()), lines("Never", never));
    let full = format!(
        "Agent \"{name}\" ({} in memory)\nRuns on: {}\nWorks in: {folder}, with {}\nTriggers:\n{}\n{card}\nIts file, whole:\n{}",
        doc.path,
        list.join(", then "),
        head.harness.clone().unwrap_or_else(usual_harness),
        if triggers.is_empty() { "- none: it runs only when asked".to_string() } else { triggers.join("\n") },
        doc.body.trim()
    );
    let request = permit::Request::waiting(&what);
    let (entry, permit_id) = (config::random_hex(8), config::random_hex(8));
    {
        let mut inner = app.change();
        let short = request.line().map(|l| airband_core::prose::clip(&l, SHOWN));
        // The log links the question and answer to the chat. The permit belongs to the
        // engine, so ending a turn or closing the chat cannot decide it.
        // A chat hidden from Home must not take the approval off Home with it.
        let chat = chat.filter(|id| !inner.is_hidden(Some(id)) && inner.named_parent(id).is_none() && inner.find(id).is_some_and(|s| !s.archived));
        let team = chat.as_deref().and_then(|id| inner.find(id)).map(|s| s.team.clone());
        inner.record(Entry { id: entry.clone(), from: name.to_string(), agent: chat, team, kind: Some(Kind::NeedsYou), short, more: true, options: vec![permit::ALLOW.into(), permit::DENY.into()], permit: Some(permit_id.clone()), leave: Some(request), aloud: Aloud::Waiting, full, ..Entry::default() });
        inner.permits.insert(permit_id.clone(), Permit { always: None, agent_id: String::new(), entry: entry.clone(), decided: None, asked: Instant::now(), polled: Instant::now(), question: None, multiple: false, until: Some(now + CARD_SECS), asker: Some(name.to_string()) });
        // with his switch for allowing everything on it is allowed as it comes, and nobody is woken
        if app.cfg().approve_all {
            inner.allow_waiting();
        } else {
            push::consider(app, &mut inner, &entry);
        }
        inner.tell();
    }
    app.engine.with(|k| k.cards.insert(doc.path.clone(), (digest.to_string(), entry.clone())));
    log(format!("engine: {} waits on the user's card", doc.path));
    let (app2, path, digest, name) = (app.clone(), doc.path.clone(), digest.to_string(), name.to_string());
    app.tasks.now("an agent's file waiting on its card", async move {
        let leave = loop {
            match permit::state(&app2, &permit_id, airband_core::radio::wire::FeedQuery::WAIT_MOST as u64).await.state {
                agent::Leave::Pending => continue,
                other => break other,
            }
        };
        app2.engine.with(|k| k.cards.remove(&path));
        let me = config::station(&app2.cfg());
        let allowed = Allowed { path: path.clone(), digest: digest.clone(), at: now_secs(), by: me };
        match leave {
            agent::Leave::Allow => {
                log(format!("engine: {path} allowed"));
                app2.db(move |store| {
                    sync::keep_allowed(store, &allowed, false);
                })
                .await;
                bus::tower_says(&app2, "agent.allowed", format!("{name}: the user allowed its file"), None);
                sync::share_later(&app2);
            }
            agent::Leave::Deny => {
                log(format!("engine: {path} refused"));
                app2.db(move |store| {
                    sync::keep_allowed(store, &allowed, true);
                })
                .await;
            }
            agent::Leave::Nobody | agent::Leave::Gone | agent::Leave::Pending => {
                app2.engine.with(|k| k.asking.insert(path, (digest, Some(now_secs() + ASK_AGAIN_SECS))));
            }
        }
        settle(&app2).await;
    });
}

/// Whether this computer holds an agent with this list, at this time, between runs.
#[cfg(test)]
pub(in crate::tower) fn holds_for_test(app: &App, name: &str, list: &[String], now: u64) -> bool {
    holds(app, name, list, &config::station(&app.cfg()), now, false).0
}

#[cfg(test)]
mod handed_off {
    use super::*;

    const FILE: &str = "+++\n# what it is for\ntitle = \"Inbox\"\nharness = \"first-tool\"\nsession = \"keep\"\n\n[settings]\nmodel = \"big\"\neffort = \"high\"\n+++\nRead the inbox.\n\nAnswer what is urgent.\n";

    fn chose(pairs: &[(&str, Option<&str>)]) -> BTreeMap<String, Option<String>> {
        pairs.iter().map(|(id, value)| (id.to_string(), value.map(String::from))).collect()
    }

    #[test]
    fn another_tool_is_written_and_the_old_tools_settings_are_let_go() {
        let now = handed_off_as(FILE, Some("second-tool"), &chose(&[("model", Some("small"))]), None).unwrap();
        assert!(now.contains("harness = \"second-tool\""), "{now}");
        assert!(now.contains("model = \"small\"") && !now.contains("effort") && !now.contains("big"), "{now}");
        // the rest is as he wrote it: his comment, the other keys, and the charter
        assert!(now.contains("# what it is for\ntitle = \"Inbox\"") && now.contains("session = \"keep\""), "{now}");
        assert!(now.ends_with("+++\nRead the inbox.\n\nAnswer what is urgent.\n"), "{now}");
    }

    #[test]
    fn the_same_tool_keeps_its_settings_but_for_what_he_chose() {
        let now = handed_off_as(FILE, Some("first-tool"), &chose(&[("effort", Some("low")), ("model", None)]), Some("far")).unwrap();
        assert!(now.contains("harness = \"first-tool\"") && now.contains("effort = \"low\"") && !now.contains("model"), "{now}");
        assert!(now.contains("home = \"far\""), "{now}");
        // nothing chosen and nowhere else: the file is the same
        assert_eq!(handed_off_as(FILE, None, &BTreeMap::new(), None).unwrap(), FILE);
    }
}
