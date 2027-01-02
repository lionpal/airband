//! What the tower keeps on disk: one SQLite file, `~/.airband/airband.db`.
//!
//! - `messages`: the chat log, every message in either direction, for good (pictures by id; the copies are files).
//!   Memory holds only the newest thousand. Its `grp` column is the id of the team a line was written under.
//! - `events`: every `airband.agent/1` event as it arrived, understood or not (minus any delivery token), for good.
//!   This is the raw record: what the judge is tested against, and what an adapter's tests should replay.
//! - `receipts`: every utterance id the tower has taken, with the answer it gave. A retry of the same id gets the
//!   same answer and is never delivered twice, across restarts. With it (`trail`), how it came and how long it
//!   took to answer: what `/v1/status` lists of what was answered lately, across restarts too.
//! - `deliveries`: each attempt to hand his words to an agent, and how it went, by the agent's id (and what it was
//!   called then, for reading the record).
//! - `replays`: the id of every sealed request a radio sent the tower, with when, for as long as one counts as
//!   fresh: a copy played back is dropped, after a restart too.
//! - `tower_here`: the id this computer pulls from the relay under, kept with a digest of the machine it was made
//!   on: its own pull from before a restart is never taken for another computer's, and a copy of `~/.airband` on
//!   another machine (Migration Assistant, a backup) makes an id of its own there rather than pull as this one.
//! - `state`: who is on the radio, his teams, the agents the tower holds, and (apart) where each phone can be
//!   woken. Small, rewritten on change.
//!
//! The file says which shape it is in (`pragma user_version`, [`DATABASE`]). One from before that was said (0, with
//! tables in it) is the shape version 1 has, and is stamped 1. One a newer build made is not opened at all: the
//! tower does not start on it, and says why, rather than start with an empty chat while every write fails.
//!
//! Intent is written before anything is done about it: an utterance has a receipt before it is routed, and the
//! agents it is for before it is handed to any; an event is in `events` before it is acted on, and one that cannot
//! be written down is not acted on.
use super::*;
use rusqlite::{Connection, OptionalExtension, params};

/// Read the phone's existing selection for an install without opening or migrating a running tower's store.
pub(crate) fn installed_tools(path: &std::path::Path) -> Result<Vec<String>, String> {
    if !path.try_exists().map_err(|e| e.to_string())? {
        return Ok(Vec::new());
    }
    let db = Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(|e| e.to_string())?;
    let value = db.query_row("select value from state where key = 'tools'", [], |r| r.get::<_, String>(0)).optional().map_err(|e| e.to_string())?;
    value.map(|s| serde_json::from_str(&s)).transpose().map(Option::unwrap_or_default).map_err(|e| e.to_string())
}

/// The most the log beside the database keeps of its size on the disk once it begins again, in bytes.
const LOG_LARGEST: u32 = 16 * 1024 * 1024;
/// How many pages the log may hold before writes are made to wait for the last of it to be copied
/// ([`Store::settle_log`]), and the most that may be left for them to wait on.
const LOG_LONG: i64 = 4096;

pub(crate) struct Store {
    db: access::Database,
    /// A connection of its own that copies the log beside the database into it ([`Store::settle_log`]).
    settling: Mutex<Connection>,
    /// Beside the database: what could not be written to it, kept until it can be ([`Store::unwritten`]).
    spool: std::path::PathBuf,
    /// What that file held when the tower started and could not be written then either: the writer starts with it.
    pending: Mutex<Option<Batch>>,
    /// When expired rows in `replays` were last pruned (milliseconds since 1970).
    replays_pruned_at: std::sync::atomic::AtomicU64,
}

/// What `-unwritten.json` holds: a change to the state the database refused, as the writer last held it.
#[derive(Serialize, Deserialize)]
struct Unwritten {
    tables: Vec<(String, String)>,
    messages: Vec<Entry>,
    receipts: Vec<(String, airband_core::radio::Reply)>,
}

/// The shapes of the database this build reads and writes, as `pragma user_version`. 0 is a file from before the
/// version was kept, which has the shape of 1.
pub(super) const DATABASE: airband_core::schema::Speaks = airband_core::schema::Speaks { name: "airband.kept.database", oldest: 0, newest: 1 };

/// Why the database is not opened: a newer build made it.
fn newer(path: &std::path::Path, version: u32) -> String {
    format!(
        "{} was written by a newer airband (database version {version}; this one reads up to {}). It is left as it is and the tower does not start on it: run the newer airband, or update this one.",
        path.display(),
        DATABASE.newest
    )
}

pub(super) enum Receipt {
    /// Nobody has answered this id: it is now ours to answer.
    Begun,
    /// Already answered: this is what was said.
    Done(Reply),
    /// The tower stopped part way through handing it over, after it reached at least one agent: what it had done
    /// by then. Nothing of it is handed over again; what to tell him of it is the router's to say.
    Interrupted(Handed),
    /// Whether it was answered could not be read just now, so it is not answered now: it could be a second time.
    Unknown(String),
}

/// What the tower had done with an utterance when it stopped part way through handing it over.
#[derive(Debug, Default, PartialEq)]
pub(super) struct Handed {
    /// The agents it was for, each by id with what it was called then; nothing when that was not written down
    /// (an older build's record).
    pub(super) intended: Option<Vec<(String, String)>>,
    /// Each agent it reached, by id with what it was called then. An older build's record has no id.
    pub(super) reached: Vec<(Option<String>, String)>,
    /// The agents, by id, it was tried with and did not reach.
    pub(super) failed: Vec<String>,
}

impl Handed {
    /// The agents it was for with nothing on record of how handing it to them went: reached or not, unknown.
    pub(super) fn untold(&self) -> impl Iterator<Item = &str> {
        let told = |id: &str| self.failed.iter().any(|f| f == id) || self.reached.iter().any(|(r, _)| r.as_deref() == Some(id));
        self.intended.iter().flatten().map(|(id, _)| id.as_str()).filter(move |id| !told(id))
    }
}

/// How many of the newest messages the database keeps (`Store::prune_some`).
const MESSAGES_KEPT: u32 = 5000;

/// The tables whose rows go by age: each with how long a row is kept, and how many milliseconds its `at` counts in.
const AGED: [(&str, Duration, i64); 6] = [
    ("bus", Duration::from_secs(airband_core::engine::EVENTS_KEPT_SECS), 1000),
    ("deliveries", KEPT_FOR, 1),
    ("receipts", KEPT_FOR, 1),
    ("runs", KEPT_FOR, 1),
    ("questions", KEPT_FOR, 1),
    ("events", KEPT_FOR, 1),
];
/// How many rows are looked at with the database held once, at most, and about how long it is held.
const PRUNE_LOT: u32 = 100;
const PRUNE_HOLD: Duration = Duration::from_millis(25);
/// How many rows of one table are looked at in one round: what is left waits for the next hour's.
const PRUNE_MOST: usize = 50_000;

/// How far dropping old records has come ([`Store::prune_some`]).
#[derive(Debug, Clone)]
pub(super) struct Pruning {
    /// When the round began, in milliseconds since 1970: what is too old is too old by this.
    now: u64,
    /// Which of [`AGED`] is being looked through; the messages after them.
    table: usize,
    /// The last of its rows that was looked at, and how many have been.
    after: i64,
    looked: usize,
    pub(super) dropped: u64,
    /// The longest the database was held at once.
    pub(super) longest: Duration,
}

impl Pruning {
    /// From the start, at `now` in milliseconds since 1970.
    pub(super) fn from(now: u64) -> Pruning {
        Pruning { now, table: 0, after: i64::MIN, looked: 0, dropped: 0, longest: Duration::ZERO }
    }
}

/// A value kept under its key in the state table, in place of what was there.
const KEEP_UNDER: &str = "insert into state (key, value) values (?1, ?2) on conflict (key) do update set value = excluded.value";

/// Whether a column of `messages` is written again when its line changes.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Written {
    /// It says which line the row is: written once, never over.
    Once,
    /// It is written again whenever the line changes.
    Always,
}

/// The columns of `messages`, each with how the table declares it and whether it is written again. The table is
/// made, written and read from this one list.
const MESSAGE_COLUMNS: [(&str, &str, Written); 30] = [
    ("seq", "integer primary key", Written::Once),
    ("id", "text not null unique", Written::Once),
    ("at", "integer not null", Written::Always),
    ("sender", "text not null", Written::Always),
    ("grp", "text not null", Written::Always),
    ("recipients", "text not null", Written::Always),
    ("kind", "text", Written::Always),
    ("short", "text", Written::Always),
    ("full", "text not null", Written::Always),
    ("detail", "text", Written::Always),
    ("options", "text", Written::Always),
    ("recommended", "integer", Written::Always),
    ("pictures", "text", Written::Always),
    ("agent", "text", Written::Always),
    ("to_agents", "text", Written::Always),
    ("rev", "integer", Written::Always),
    ("read", "text", Written::Always),
    ("waiting", "text", Written::Always),
    ("own_session", "integer", Written::Always),
    ("seen", "integer", Written::Always),
    ("aloud", "text", Written::Always),
    ("notice", "integer", Written::Always),
    ("request", "text", Written::Always),
    ("note", "text", Written::Always),
    ("his", "integer", Written::Always),
    ("more", "integer", Written::Always),
    ("background", "integer", Written::Always),
    ("files", "text", Written::Always),
    ("whole", "integer", Written::Always),
    ("account", "text", Written::Always),
];

/// The `messages` table, made from its columns.
static CREATE_MESSAGES: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| format!("create table if not exists messages ({})", MESSAGE_COLUMNS.map(|(name, decl, _)| format!("{name} {decl}")).join(", ")));

/// The newest messages first, every column by its name.
/// The newest `?1` messages, and with them the newest `?2` of each agent (what it said, and what he said to it),
/// plus his queued lines, newest first. A queued line can still be withdrawn or receive its receipt.
static SELECT_MESSAGES: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| {
    format!(
        "with own as (select seq, agent as a from messages where agent is not null \
         union all select m.seq, j.value from messages m, json_each(m.to_agents) j where json_valid(m.to_agents)), \
         ranked as (select seq, row_number() over (partition by a order by seq desc) as n from own) \
         select {} from messages where seq in (select seq from messages order by seq desc limit ?1) \
         or seq in (select seq from ranked where n <= ?2) or ({own} = 1 and waiting = 'queued') order by seq desc",
        MESSAGE_COLUMNS.map(|(name, ..)| name).join(", "),
        // the column that says the user wrote the line, by its name alone
        own = "his"
    )
});

/// One message written: added, or written over by its number in every column written [`Written::Always`]. One under
/// another line's id is not written.
static PUT_MESSAGE: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| {
    let names = MESSAGE_COLUMNS.map(|(name, ..)| name);
    let changed: Vec<String> = MESSAGE_COLUMNS.iter().filter(|(.., written)| *written == Written::Always).map(|(name, ..)| format!("{name} = excluded.{name}")).collect();
    format!(
        "insert into messages ({}) values ({}) on conflict (seq) do update set {} on conflict do nothing",
        names.join(", "),
        names.map(|name| format!(":{name}")).join(", "),
        changed.join(", ")
    )
});

/// What a message writes under each of [`MESSAGE_COLUMNS`], by the column's name.
fn message_values(e: &Entry) -> [(&'static str, rusqlite::types::Value); 30] {
    use rusqlite::types::Value;
    let text = |t: Option<String>| t.map_or(Value::Null, Value::Text);
    let json = |v: String| Value::Text(v);
    let number = |n: Option<i64>| n.map_or(Value::Null, Value::Integer);
    let flag = |b: bool| Value::Integer(b as i64);
    [
        ("seq", Value::Integer(e.seq as i64)),
        ("id", Value::Text(e.id.clone())),
        ("at", Value::Integer(e.at as i64)),
        ("sender", Value::Text(e.from.clone())),
        ("grp", Value::Text(e.team.as_ref().map_or("", |t| t.as_str()).to_string())),
        ("recipients", json(serde_json::to_string(&e.to).unwrap())),
        ("kind", text(e.kind.as_ref().and_then(word))),
        ("short", text(e.short.clone())),
        ("full", Value::Text(e.full.clone())),
        ("detail", text(e.detail.clone())),
        ("options", json(serde_json::to_string(&e.options).unwrap())),
        ("recommended", number(e.recommended.map(i64::from))),
        ("pictures", json(serde_json::to_string(&e.pictures).unwrap())),
        ("agent", text(e.agent.clone())),
        ("to_agents", json(serde_json::to_string(&e.to_agents).unwrap())),
        ("rev", Value::Integer(e.rev as i64)),
        ("read", text(e.read.clone())),
        ("waiting", text(e.held.as_ref().and_then(word))),
        ("own_session", flag(e.own_session)),
        ("seen", number(e.seen.map(|t| t as i64))),
        ("aloud", json(serde_json::to_string(&e.aloud).unwrap())),
        ("notice", flag(e.notice)),
        ("request", text(e.leave.as_ref().map(|r| serde_json::to_string(r).unwrap()))),
        ("note", text(e.note.as_ref().and_then(word))),
        ("his", flag(e.his)),
        ("more", flag(e.more)),
        ("background", flag(e.background)),
        ("files", if e.files.is_empty() { Value::Null } else { json(serde_json::to_string(&e.files).unwrap()) }),
        ("whole", flag(e.whole)),
        ("account", text(e.account.as_ref().and_then(word))),
    ]
}

/// Offline and older towers: check only the local session PIDs for a terminal command. Open the
/// database read-only so checking a caller cannot create a database, migrate it or change any state.
pub(crate) fn saved_caller(path: &std::path::Path, ancestors: &[u32]) -> Result<bool, String> {
    if !path.try_exists().map_err(|e| e.to_string())? {
        return Ok(false);
    }
    let db = rusqlite::Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(|e| e.to_string())?;
    let ancestors = serde_json::to_string(ancestors).expect("process ids serialize");
    db.query_row("select exists(select 1 from state, json_each(state.value) as session
        where state.key='sessions' and json_extract(session.value,'$.agent.pid') in (select value from json_each(?1)))",
        [ancestors], |r| r.get(0)).map_err(|e| format!("Could not identify this command from the saved sessions: {e}"))
}

impl Store {
    /// The database file, and the log and index the database keeps beside it (`-wal`, `-shm`), readable by him
    /// alone. Each that is not there yet is made so when it is; the database makes them on its first write.
    #[cfg(unix)]
    fn private(path: &std::path::Path) -> Result<(), String> {
        for file in [path.to_path_buf(), airband_io::files::beside(path, "-wal"), airband_io::files::beside(path, "-shm")] {
            match airband_io::files::set_mode(&file, 0o600) {
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                other => other.map_err(|e| format!("cannot make {} private: {e}", file.display()))?,
            }
        }
        Ok(())
    }
    /// Elsewhere a file's mode is not how it is kept private.
    #[cfg(not(unix))]
    fn private(_: &std::path::Path) -> Result<(), String> {
        Ok(())
    }
    pub(super) fn open(path: &std::path::Path) -> Result<Store, String> {
        let db = Connection::open(path).map_err(|e| format!("cannot open {}: {e}", path.display()))?;
        // the database and the two files the database writes beside it, which hold the same lines
        Store::private(path)?;
        // a newer build's file is not written to at all, not even to make a table it lacks
        let version: i64 = db.query_row("pragma user_version", [], |r| r.get(0)).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
        let version = u32::try_from(version).unwrap_or(u32::MAX);
        if version > DATABASE.newest {
            return Err(newer(path, version));
        }
        db.execute_batch(&format!(
            "pragma journal_mode = wal;
             pragma synchronous = normal;
             pragma busy_timeout = 5000;
             pragma cache_size = -16384;
             pragma wal_autocheckpoint = 0;
             pragma journal_size_limit = {LOG_LARGEST};
             {messages};
             create table if not exists events (n integer primary key autoincrement, at integer not null, agent text not null, harness text not null, event text not null, agent_doc text);
             create table if not exists receipts (id text primary key, at integer not null, reply text, intended text);
             create table if not exists deliveries (n integer primary key autoincrement, at integer not null, message text not null, callsign text not null, ok integer not null, error text, utterance text, agent text);
             create table if not exists state (key text primary key, value text not null);
             create table if not exists replays (id text primary key, at integer not null);
             create index if not exists replays_at on replays (at);
             create table if not exists tower_here (one integer primary key check (one = 1), id text not null, machine text not null);
             create table if not exists schedules (id text primary key, doc text not null);
             create table if not exists runs (id text primary key, schedule text not null, at integer not null, doc text not null);
             create table if not exists questions (id text primary key, at integer not null, doc text not null);
             create table if not exists memory (path text primary key, body text not null, digest text not null, at integer not null, by text not null, gone integer not null, n integer not null);
             create index if not exists memory_n on memory (n);
             create table if not exists bus (n integer primary key autoincrement, id text not null unique, topic text not null, text text not null, src text not null, at integer not null);
             create table if not exists allowed (path text not null, digest text not null, at integer not null, by text not null, refused integer not null default 0, primary key (path, digest));
             create table if not exists synced (station text primary key, events_taken integer not null default 0, docs_taken integer not null default 0, events_told integer not null default 0, docs_told integer not null default 0);
             create table if not exists engine_sessions (agent text primary key, path text not null, name text not null, lead text);
             create table if not exists engine_done (step text primary key);
             create table if not exists bound (name text primary key, agent text not null);
             create table if not exists builders (agent text primary key);
             create table if not exists agent_purposes (digest text primary key, sentence text not null);
             create table if not exists allowed_body (path text primary key, digest text not null, body text not null);",
            messages = *CREATE_MESSAGES
        ))
        .map_err(|e| format!("cannot prepare {}: {e}", path.display()))?;
        // a file an older build made has the columns added since
        // (an added column keeps the version: an older build reads past it)
        for (table, column, decl) in [("receipts", "intended", "text"), ("deliveries", "agent", "text"), ("receipts", "trail", "text"), ("memory", "binary", "integer default 0"), ("bus", "author", "text"), ("builders", "source", "text"), ("builders", "created_at", "integer default 0")] {
            Store::add_column(&db, table, column, decl).map_err(|e| format!("cannot prepare {}: {e}", path.display()))?;
        }
        // every column of `messages` that can be added later, from the one list the table is made, written and read
        // from: a column added to that list is added to an older build's file by itself (0.9.32 added `account`
        // there and not here, and a tower upgraded from 0.9.31 could neither read nor write its chat)
        for (column, decl, _) in MESSAGE_COLUMNS.iter().filter(|(_, decl, _)| Store::addable(decl)) {
            Store::add_column(&db, "messages", column, decl).map_err(|e| format!("cannot prepare {}: {e}", path.display()))?;
        }
        // made now, or from before the version was kept (which has this shape): stamped with the shape it has
        if version < DATABASE.newest {
            db.execute_batch(&format!("pragma user_version = {}", DATABASE.newest)).map_err(|e| format!("cannot prepare {}: {e}", path.display()))?;
        }
        // its log and index are there now that it has been written to
        Store::private(path)?;
        let settling = Connection::open(path).and_then(|c| c.execute_batch("pragma synchronous = normal; pragma wal_autocheckpoint = 0;").map(|()| c)).map_err(|e| format!("cannot open {}: {e}", path.display()))?;
        let store = Store { db: access::Database::new(db), settling: Mutex::new(settling), spool: airband_io::files::beside(path, "-unwritten.json"), pending: Mutex::new(None), replays_pruned_at: std::sync::atomic::AtomicU64::new(0) };
        store.recover();
        Ok(store)
    }

    /// What could not be written to the database, kept in a file beside it, so a line a phone was shown is never
    /// lost with the tower's memory: when a change is refused (0.9.32 could not write a chat its own build had
    /// read, and every line from then on lived only in memory until the tower restarted), and gone once it is
    /// written. The whole of what waits, each time, in place of what the file held.
    pub(super) fn unwritten(&self, batch: &Batch) {
        let kept = Unwritten {
            tables: batch.tables.iter().map(|(k, v)| (k.to_string(), v.clone())).collect(),
            messages: batch.messages.clone(),
            receipts: batch.receipts.iter().map(|a| (a.id.clone(), a.reply.clone())).collect(),
        };
        let written = serde_json::to_vec(&kept).map_err(|e| e.to_string()).and_then(|text| airband_io::files::write_private(&self.spool, text).map_err(|e| e.to_string()));
        if let Err(e) = written {
            log(format!("database: what could not be written could not be kept beside it either ({e})"));
        }
    }

    /// What waited is written now: the file beside the database goes.
    pub(super) fn written_all(&self) {
        if airband_io::files::read_bytes(&self.spool).ok().flatten().is_some() {
            airband_io::files::remove(&self.spool).ok();
        }
    }

    /// What the file beside the database holds, written as the tower opens it, before anything is read, so its
    /// lines and their numbers are the chat's again. What still cannot be written is left for the writer.
    fn recover(&self) {
        let Ok(Some(bytes)) = airband_io::files::read_bytes(&self.spool) else { return };
        let kept: Unwritten = match serde_json::from_slice(&bytes) {
            Ok(kept) => kept,
            Err(e) => {
                // never thrown away: set aside under another name, for someone to look at
                let aside = airband_io::files::beside(&self.spool, &format!(".{}", now_ms()));
                airband_io::files::move_to(&self.spool, &aside).ok();
                return log(format!("database: what was kept unwritten does not read ({e}); it is set aside as {}", aside.display()));
            }
        };
        let lines = kept.messages.len();
        let batch = Batch {
            // a table's name lives as long as the tower: these few are made once, as it starts
            tables: kept.tables.into_iter().map(|(k, v)| (&*Box::leak(k.into_boxed_str()), v)).collect(),
            messages: kept.messages,
            receipts: kept.receipts.into_iter().map(|(id, reply)| super::state::Answered { id, reply }).collect(),
        };
        match self.write(&batch) {
            Ok(()) => {
                self.written_all();
                log(format!("database: what could not be written before is written now ({lines} message{})", if lines == 1 { "" } else { "s" }));
            }
            Err(e) => {
                log(format!("database: what was kept unwritten still cannot be written ({e}); it is kept and tried again"));
                *crate::lock::held(&self.pending) = Some(batch);
            }
        }
    }

    #[cfg(test)]
    pub(super) fn spooled(&self) -> bool {
        self.spool.exists()
    }

    /// What the file beside the database held and could not be written as the tower started: for the writer.
    pub(super) fn pending(&self) -> Option<Batch> {
        crate::lock::held(&self.pending).take()
    }

    /// Whether a column so declared can be added to a table that has rows: SQLite adds none that is a key, unique,
    /// or not null with no default.
    fn addable(decl: &str) -> bool {
        !["primary", "unique", "not null"].iter().any(|c| decl.contains(c))
    }

    /// Add a column, declared `decl`, to a table that does not have it yet.
    fn add_column(db: &Connection, table: &str, column: &str, decl: &str) -> rusqlite::Result<()> {
        let has = db.prepare(&format!("select 1 from pragma_table_info('{table}') where name = ?1"))?.exists(params![column])?;
        if !has {
            db.execute(&format!("alter table {table} add column {column} {decl}"), [])?;
        }
        Ok(())
    }

    fn warn<T>(what: &str, r: rusqlite::Result<T>) -> Option<T> {
        r.map_err(|e| log(format!("database: {what}: {e}"))).ok()
    }

    /// A value kept under `key` in the state table, read as `T`; the default when none is kept. One this build
    /// cannot read is set aside under `<key>.unreadable`, not written over, and the default is used: what was
    /// there may matter to whoever looks into why. A database that cannot be read at all is an error, and nothing
    /// is started on top of it.
    fn kept<T: serde::de::DeserializeOwned + Default>(db: &rusqlite::Connection, key: &str) -> Result<T, String> {
        let text = db.query_row("select value from state where key = ?1", params![key], |r| r.get::<_, String>(0)).optional().map_err(|e| format!("the database could not be read ({e})"))?;
        match text.as_deref().map(serde_json::from_str::<T>) {
            None => Ok(T::default()),
            Some(Ok(value)) => Ok(value),
            Some(Err(e)) => {
                log(format!("database: what was kept as '{key}' could not be read ({}); kept as '{key}.unreadable', starting without it", unread(&e)));
                Self::warn("setting state aside", db.execute(KEEP_UNDER, params![format!("{key}.unreadable"), text]));
                Ok(T::default())
            }
        }
    }

    /// Everything needed to carry on after a restart: the kept tables and the newest messages, oldest first.
    /// Each table is read on its own, so one this build cannot read is set aside alone. Agents check in again
    /// by themselves, so a table of them that cannot be read starts with nobody on the radio.
    pub(super) fn load(&self, keep: usize) -> Result<(Saved, Vec<Entry>), String> {
        let db = self.db.held();
        let saved = Saved {
            sessions: Self::kept(&db, "sessions")?,
            mail: Self::kept(&db, "queued_mail")?,
            teams: Self::kept(&db, "teams")?,
            held: Self::kept(&db, "held")?,
            menus: Self::kept(&db, "menus")?,
            tools: Self::kept(&db, "tools")?,
            placed: Self::kept(&db, "placed")?,
            links: Self::kept(&db, "links")?,
            archived: Self::kept(&db, "archived")?,
            hidden: Self::kept(&db, "hidden")?,
            hidden_ids: Self::kept(&db, "hidden_ids")?,
            archived_ids: Self::kept(&db, "archived_ids")?,
            given: Self::kept(&db, "given")?,
            team_choices: Self::kept(&db, "team_choices")?,
            elsewhere: Self::kept(&db, "elsewhere")?,
            session_commands: Self::kept(&db, "session_commands")?,
        };
        Ok((saved, Self::messages(&db, keep)))
    }

    /// One row of the messages table as a chat line.
    fn entry(r: &rusqlite::Row) -> rusqlite::Result<Entry> {
        let seq = r.get::<_, i64>("seq")? as u64;
        let column = |name: &str| r.get::<_, Option<String>>(name);
        let flag = |name: &str| r.get::<_, Option<i64>>(name).map(|n| n.is_some_and(|n| n != 0));
        Ok(Entry {
            seq,
            id: r.get("id")?,
            at: r.get::<_, i64>("at")? as u64,
            from: r.get("sender")?,
            team: Some(r.get::<_, String>("grp")?).filter(|t| !t.is_empty()).map(TeamId::new),
            to: read_json(seq, "recipients", column("recipients")?).unwrap_or_default(),
            kind: read_word(seq, "kind", column("kind")?),
            short: r.get("short")?,
            full: r.get("full")?,
            detail: r.get("detail")?,
            options: read_json(seq, "options", column("options")?).unwrap_or_default(),
            recommended: r.get::<_, Option<i64>>("recommended")?.map(|n| n as u32),
            pictures: read_json(seq, "pictures", column("pictures")?).unwrap_or_default(),
            agent: r.get("agent")?,
            his: flag("his")?,
            more: flag("more")?,
            whole: flag("whole")?,
            to_agents: read_json(seq, "to_agents", column("to_agents")?).unwrap_or_default(),
            rev: r.get::<_, Option<i64>>("rev")?.unwrap_or(0) as u64,
            read: r.get("read")?,
            own_session: flag("own_session")?,
            background: flag("background")?,
            held: read_word(seq, "waiting", column("waiting")?),
            seen: r.get::<_, Option<i64>>("seen")?.map(|t| t as u64),
            permit: None,
            leave: read_json(seq, "request", column("request")?),
            aloud: read_json(seq, "aloud", column("aloud")?).unwrap_or_default(),
            notice: flag("notice")?,
            note: read_word(seq, "note", column("note")?),
            account: read_word(seq, "account", column("account")?),
            files: read_json(seq, "files", column("files")?).unwrap_or_default(),
            // a conversation between computers is kept only while the tower runs
            peer: None,
            transfer: None,
            secret_send: None,
            peer_turn: None,
            retired_helper: false,
        })
    }

    /// The newest `keep` messages and each agent's own newest, oldest first. A row this build cannot read, or a column of one that does not
    /// read as what it should be, is said in the log with the message's number, never passed over in silence.
    fn messages(db: &Connection, keep: usize) -> Vec<Entry> {
        let Some(mut q) = Self::warn("reading messages", db.prepare(&SELECT_MESSAGES)) else { return Vec::new() };
        let rows = q.query_map(params![keep as i64, airband_core::radio::rules::EACH_KEEPS as i64], Self::entry);
        let Some(rows) = Self::warn("reading messages", rows) else { return Vec::new() };
        let mut entries = Vec::new();
        for row in rows {
            match row {
                Ok(e) => entries.push(e),
                Err(e) => log(format!("database: a message could not be read and is left out ({e})")),
            }
        }
        entries.reverse();
        // in the order they were said: something he typed at a keyboard is added after the fact, with the
        // time he typed it
        entries.sort_by_key(|e: &Entry| (e.at, e.seq));
        entries
    }

    /// Rows read by `sql` as chat lines, in the order it gives them. One that cannot be read is said in the log
    /// and left out.
    fn lines(&self, what: &str, sql: &str, with: &[&dyn rusqlite::ToSql]) -> Vec<Entry> {
        let db = self.db.held();
        let Some(mut q) = Self::warn(what, db.prepare(sql)) else { return Vec::new() };
        let Some(rows) = Self::warn(what, q.query_map(with, Self::entry)) else { return Vec::new() };
        rows.filter_map(|row| row.map_err(|e| log(format!("database: a message could not be read and is left out ({e})"))).ok()).collect()
    }

    /// The kept lines that have `words` in them, newest first, `most` at the most: in what was said in full, or
    /// in its short version, in any case. Agents that have gone since are among them: the table keeps their lines.
    /// Only what he said and what agents said to him: a line between agents, and one not worth his attention,
    /// is left out (there are many of them, and they are not what he looks for).
    pub(super) fn search(&self, words: &str, most: u32) -> Vec<Entry> {
        let words = words.trim();
        if words.is_empty() {
            return Vec::new();
        }
        // what he typed is looked for as it is written: the marks `like` reads as "anything" are escaped
        let like = format!("%{}%", words.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_"));
        // the column that says the user wrote the line, by its name alone
        let own = "his";
        let sql = format!(
            "select {} from messages where (full like ?1 escape '\\' or short like ?1 escape '\\') and ({own} = 1 or ((kind is null or kind != 'fyi') and (to_agents is null or to_agents = '[]'))) order by seq desc limit ?2",
            MESSAGE_COLUMNS.map(|(name, ..)| name).join(", ")
        );
        self.lines("searching messages", &sql, &[&like, &(most as i64)])
    }

    /// The line with this id and the lines of its agent's chat on either side of it, `each` at the most before
    /// and after, oldest first. Its agent is who said it, or the first agent he said it to; a line of no agent
    /// comes with the lines said just before and after it. Nothing when no line has the id.
    pub(super) fn around(&self, id: &str, each: u32) -> Vec<Entry> {
        let columns = MESSAGE_COLUMNS.map(|(name, ..)| name).join(", ");
        let Some(line) = self.lines("reading a message", &format!("select {columns} from messages where id = ?1"), &[&id]).pop() else { return Vec::new() };
        let seq = line.seq as i64;
        let agent = line.agents().into_iter().next();
        let of = if agent.is_some() { "(agent = ?2 or (json_valid(to_agents) and exists (select 1 from json_each(to_agents) where value = ?2)))" } else { "?2 is null" };
        let before = format!("select {columns} from messages where {of} and seq < ?1 order by seq desc limit ?3");
        let after = format!("select {columns} from messages where {of} and seq > ?1 order by seq asc limit ?3");
        let mut lines = self.lines("reading messages", &before, &[&seq, &agent, &(each as i64)]);
        lines.reverse();
        lines.push(line);
        lines.extend(self.lines("reading messages", &after, &[&seq, &agent, &(each as i64)]));
        lines
    }

    /// Messages in one agent's chat that carry pictures, videos, or files, newest first (at most `most`).
    pub(super) fn media_for(&self, agent: &str, most: u32) -> Vec<Entry> {
        let agent = agent.trim();
        if agent.is_empty() {
            return Vec::new();
        }
        let columns = MESSAGE_COLUMNS.map(|(name, ..)| name).join(", ");
        let sql = format!(
            "select {columns} from messages \
             where (agent = ?1 or (json_valid(to_agents) and exists (select 1 from json_each(to_agents) where value = ?1))) \
             and ((pictures is not null and pictures != '' and pictures != '[]') \
                  or (files is not null and files != '' and files != '[]')) \
             order by seq desc limit ?2"
        );
        self.lines("reading agent media", &sql, &[&agent, &(most as i64)])
    }

    /// Write what changed in the state: each kept table under its own key, and the messages, in one go. All of it
    /// is written or none of it is, and an error says so: the caller keeps the batch and tries again.
    pub(super) fn write(&self, batch: &Batch) -> rusqlite::Result<()> {
        let mut db = self.db.held();
        let tx = db.transaction()?;
        for (key, text) in &batch.tables {
            tx.execute(KEEP_UNDER, params![key, text])?;
        }
        for e in &batch.messages {
            // one under another line's id is left out and said, never let stop every later write
            if Self::put_one(&tx, e)? == 0 {
                log(format!("database: message {} has the id of another and is not written", e.seq));
            }
        }
        for a in &batch.receipts {
            Self::set_reply(&tx, &a.id, &a.reply)?;
        }
        tx.commit()
    }

    /// Where each paired radio can be woken with a notification, by the radio's name. Kept apart from the rest
    /// of the state: it changes rarely, and it is not something a status page should ever show. Written by the
    /// saver ([`super::saver::Keeper`]), under `push`.
    pub(super) fn push_targets(&self) -> Result<BTreeMap<String, Vec<airband_core::radio::PushTarget>>, String> {
        Self::kept(&self.db.held(), "push")
    }

    /// The lines whose notification is on a phone, with the radios woken for each: written by the saver, under
    /// `notified`.
    pub(super) fn notified(&self) -> Result<BTreeMap<String, super::push::Woken>, String> {
        Self::kept(&self.db.held(), "notified")
    }

    /// The radios that have reached this tower, by their channel: written by the saver, under `reached`.
    pub(super) fn reached(&self) -> Result<std::collections::BTreeSet<String>, String> {
        Self::kept(&self.db.held(), "reached")
    }
    /// The version of the radio protocol each radio last spoke, by its channel.
    pub(super) fn spoken(&self) -> Result<std::collections::BTreeMap<String, u32>, String> {
        Self::kept(&self.db.held(), "spoken")
    }
    /// The same, read from the database at `path` without writing to it, while the tower that keeps it may be
    /// running: for another copy of airband to check before it takes the tower's place. Nothing when there is no
    /// database yet.
    pub(crate) fn spoken_in(path: &std::path::Path) -> Result<std::collections::BTreeMap<String, u32>, String> {
        if !path.exists() {
            return Ok(Default::default());
        }
        let db = Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(|e| format!("cannot open {}: {e}", path.display()))?;
        let text = db.query_row("select value from state where key = 'spoken'", [], |r| r.get::<_, String>(0)).optional().map_err(|e| format!("the database could not be read ({e})"))?;
        text.map_or(Ok(Default::default()), |t| serde_json::from_str(&t).map_err(|e| format!("what the database keeps as 'spoken' could not be read ({e})")))
    }

    /// Write new messages, and messages whose short or fuller version has just been made.
    #[cfg(test)]
    pub(super) fn put_messages(&self, entries: &[Entry]) {
        self.write(&Batch { messages: entries.to_vec(), ..Batch::default() }).unwrap();
    }

    /// Write one message: a new line, or every column of one already there but what says which line it is.
    fn put_one(db: &Connection, e: &Entry) -> rusqlite::Result<usize> {
        let values = message_values(e);
        let named: Vec<(String, &dyn rusqlite::ToSql)> = values.iter().map(|(name, value)| (format!(":{name}"), value as &dyn rusqlite::ToSql)).collect();
        let named: Vec<(&str, &dyn rusqlite::ToSql)> = named.iter().map(|(name, value)| (name.as_str(), *value)).collect();
        db.execute(&PUT_MESSAGE, named.as_slice())
    }

    /// The highest message number and change count ever used, so both carry on after a restart even past what
    /// memory holds. A database that cannot say is an error: counting again from nothing would write new lines
    /// over old ones.
    pub(super) fn last_counts(&self) -> Result<(u64, u64), String> {
        self.db.held().query_row("select coalesce(max(seq), 0), coalesce(max(rev), 0) from messages", [], |r| Ok((r.get::<_, i64>(0)? as u64, r.get::<_, i64>(1)? as u64))).map_err(|e| format!("the database could not say how many messages it holds ({e})"))
    }

    /// Drop a few of the records too old to be wanted, so the file does not grow for ever: the record of raw events
    /// and of deliveries after a month, the ids of what he said after a month (the relay holds a message for a week
    /// at most, so none can come again later than that), the agents' own events after three days, and all but the
    /// newest [`MESSAGES_KEPT`] messages.
    ///
    /// Everything the tower does waits while the database is held, so one call holds it for about [`PRUNE_HOLD`]
    /// and gives back where it came to; the caller lets others in before the next. Nothing when all of it is done.
    ///
    /// Rows are looked at from the oldest written, and a table is done at the first lot with nothing old in it: no
    /// call reads the whole of a table, which for a month of events is more than a gigabyte.
    pub(super) fn prune_some(&self, mut at: Pruning) -> Option<Pruning> {
        let db = self.db.held();
        let held = Instant::now();
        let more = match AGED.get(at.table) {
            Some((table, kept, unit)) => {
                let before = at.now.saturating_sub(kept.as_millis() as u64) as i64 / unit;
                Self::drop_aged(&db, table, before, &mut at, held)
            }
            None if at.table == AGED.len() => Self::drop_messages(&db, &mut at),
            None => return None,
        };
        let more = Self::warn("dropping old records", more).unwrap_or(false);
        at.longest = at.longest.max(held.elapsed());
        if !more || at.looked >= PRUNE_MOST {
            at = Pruning { table: at.table + 1, after: i64::MIN, looked: 0, ..at };
        }
        Some(at)
    }

    /// The next of `table`'s rows from before `before`, dropped. Whether there may be more of them.
    fn drop_aged(db: &Connection, table: &str, before: i64, at: &mut Pruning, held: Instant) -> rusqlite::Result<bool> {
        let rows: Vec<(i64, i64)> = db.prepare(&format!("select rowid, at from {table} where rowid > ?1 order by rowid limit {PRUNE_LOT}"))?.query_map(params![at.after], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
        if !rows.iter().any(|(_, when)| *when < before) {
            return Ok(false);
        }
        let tx = db.unchecked_transaction()?;
        {
            let mut drop_one = tx.prepare(&format!("delete from {table} where rowid = ?1"))?;
            for (row, when) in rows {
                if when < before {
                    at.dropped += drop_one.execute(params![row])? as u64;
                }
                at.after = row;
                at.looked += 1;
                if held.elapsed() >= PRUNE_HOLD {
                    break;
                }
            }
        }
        tx.commit()?;
        Ok(true)
    }

    /// The next of the messages past the newest [`MESSAGES_KEPT`], dropped, but for those something still waits on:
    /// asked again for each lot, since a line can begin or cease to be waited on between two.
    fn drop_messages(db: &Connection, at: &mut Pruning) -> rusqlite::Result<bool> {
        let lot: Vec<i64> = db
            .prepare(&format!("select seq from messages where seq > ?1 and seq <= (select max(seq) from messages) - {MESSAGES_KEPT} order by seq limit {PRUNE_LOT}"))?
            .query_map(params![at.after], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        let Some(last) = lot.last().copied() else { return Ok(false) };
        // The chat is the only copy of a waiting peer message's body. A queued phone line keeps
        // its words separately but needs the chat row for status and cancellation. Protect only
        // IDs still held by a session, parked for restart, or waiting for the tool's receipt.
        at.dropped += db.execute(
            "delete from messages where seq > ?1 and seq <= ?2
            and id not in (
                select json_extract(q.value, '$[0]') from state s, json_each(s.value) a, json_each(a.value, '$.queue') q
                where s.key = 'sessions' and json_valid(s.value) and q.type = 'array' and json_type(q.value, '$[0]') = 'text'
                union select json_extract(q.value, '$[0]') from state s, json_each(s.value, '$.parked') a, json_each(a.value) q
                where s.key = 'queued_mail' and json_valid(s.value) and q.type = 'array' and json_type(q.value, '$[0]') = 'text'
                union select json_extract(q.value, '$[0]') from state s, json_each(s.value, '$.sending') a, json_each(a.value, '$.lines') q
                where s.key = 'queued_mail' and json_valid(s.value) and q.type = 'array' and json_type(q.value, '$[0]') = 'text'
                union select json_extract(p.value, '$.line') from state s, json_each(s.value, '$.waiting') p
                where s.key = 'peer_tasks' and json_valid(s.value) and json_extract(p.value, '$.line') is not null
                union select json_extract(p.value, '$.line') from state s, json_each(s.value, '$.awaiting') p
                where s.key = 'peer_tasks' and json_valid(s.value) and json_extract(p.value, '$.line') is not null)",
            params![at.after, last],
        )? as u64;
        at.after = last;
        at.looked += lot.len();
        Ok(true)
    }

    /// All of it at once, for a test.
    #[cfg(test)]
    pub(super) fn prune(&self) {
        let mut at = Some(Pruning::from(now_ms()));
        while let Some(next) = at {
            at = self.prune_some(next);
        }
    }

    /// The record of what an agent's harness reported, as it arrived: the event and what the agent said of
    /// itself, whether or not this build understands them, each with any secret in it masked. The one thing left
    /// out is a token for reaching the agent, which is not this file's to keep. An error says it is not on record,
    /// and then nothing is to be made of it.
    pub(super) fn event(&self, raw: &Value) -> Result<(), String> {
        let mut about = raw["agent"].clone();
        if let Some(deliver) = about.get_mut("deliver").and_then(Value::as_object_mut) {
            deliver.remove("token");
        }
        let redact = airband_core::redact::redact;
        let db = self.db.held();
        db.execute("insert into events (at, agent, harness, event, agent_doc) values (?1, ?2, ?3, ?4, ?5)", params![now_ms() as i64, raw["agent"]["id"].as_str().unwrap_or(""), raw["agent"]["harness"].as_str().unwrap_or(""), redact(&raw["event"].to_string()), redact(&about.to_string())])
            .map(|_| ())
            .map_err(|e| {
                log(format!("database: recording an event: {e}"));
                format!("the event could not be written down ({e})")
            })
    }

    /// Take an utterance id before doing anything about it. The caller knows which ids this tower is answering
    /// right now and does not ask about those: a receipt found here with no answer was left by a tower that
    /// stopped part way.
    pub(super) fn begin_receipt(&self, id: &str) -> Receipt {
        let db = self.db.held();
        let found = match db.query_row("select reply from receipts where id = ?1", params![id], |r| r.get::<_, Option<String>>(0)).optional() {
            Ok(found) => found,
            Err(e) => return Receipt::Unknown(e.to_string()),
        };
        match found {
            Some(Some(reply)) => match serde_json::from_str(&reply) {
                Ok(reply) => Receipt::Done(reply),
                // answered, but the answer cannot be read: it is never answered a second time
                // what the reader said is for this computer's log; he is told it was answered
                Err(e) => {
                    log(format!("database: the answer kept for utterance {id} could not be read ({e})"));
                    Receipt::Done(Reply { say: "This was already answered; the answer could not be read.".into(), listen: false, came: airband_core::radio::Came::Done, ..Reply::default() })
                }
            },
            // A receipt with no answer: the tower stopped part way. If the words had already reached an agent, or
            // may have (one they were for has no outcome on record: the tower can stop after handing them over and
            // before writing that down), nothing is handed over again (a message arriving twice can be acted on
            // twice), and what had been done is given back for him to be told, each it may not have reached among
            // them. Only words that reached none, each try written down as failed, are taken up again. If who they
            // reached cannot be read, nothing is done now: doing it again could deliver them twice.
            Some(None) => match Self::handed(&db, id) {
                Err(e) => Receipt::Unknown(e),
                Ok(handed) if !handed.reached.is_empty() || handed.untold().next().is_some() => Receipt::Interrupted(handed),
                Ok(_) => Self::take(&db, id),
            },
            None => Self::take(&db, id),
        }
    }

    /// An utterance id taken: from now on it is this tower's to answer.
    /// What came of an utterance, written to its receipt: the one place a receipt is closed.
    fn set_reply(db: &Connection, id: &str, reply: &Reply) -> rusqlite::Result<usize> {
        let reply = serde_json::to_string(reply).map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?;
        db.execute("update receipts set reply = ?2 where id = ?1", params![id, reply])
    }

    fn take(db: &Connection, id: &str) -> Receipt {
        match db.execute("insert into receipts (id, at) values (?1, ?2) on conflict (id) do update set at = excluded.at", params![id, now_ms() as i64]) {
            Ok(_) => Receipt::Begun,
            Err(e) => Receipt::Unknown(e.to_string()),
        }
    }

    /// How something he said came and how long it took to answer, written to its receipt: kept and let go with it.
    pub(super) fn note_answered(&self, answered: &status::Answered) -> Result<(), String> {
        let text = serde_json::to_string(answered).map_err(|e| e.to_string())?;
        let db = self.db.held();
        db.execute("update receipts set trail = ?2 where id = ?1", params![answered.id, text]).map(drop).map_err(|e| e.to_string())
    }

    /// The last `n` things he said that were answered, in the order they were taken, oldest first. One whose record
    /// does not read is left out, and said in the log.
    pub(super) fn answered_lately(&self, n: usize) -> Result<VecDeque<status::Answered>, String> {
        let db = self.db.held();
        let mut asked = db.prepare("select id, trail from receipts where trail is not null order by at desc, rowid desc limit ?1").map_err(|e| e.to_string())?;
        let rows = asked.query_map(params![n as i64], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))).map_err(|e| e.to_string())?;
        let mut lately = VecDeque::new();
        for row in rows {
            let (id, text) = row.map_err(|e| e.to_string())?;
            match serde_json::from_str(&text) {
                Ok(one) => lately.push_front(one),
                Err(e) => log(format!("database: what is kept of how utterance {id} was answered could not be read ({})", unread(&e))),
            }
        }
        Ok(lately)
    }

    /// Is this the first time a sealed request of this id has come? Ids are kept for `keep_ms` after they came,
    /// across restarts, so a recorded request played back after the tower started again is still dropped. An
    /// error says it could not be checked: the request is not run, since it could be a second time.
    pub(super) fn first_time(&self, id: &str, now: u64, keep_ms: u64) -> Result<bool, String> {
        let cutoff = now.saturating_sub(keep_ms) as i64;
        let db = self.db.held();
        let first = db
            .execute(
                "insert into replays (id, at) values (?1, ?2) on conflict (id) do update set at = excluded.at where replays.at < ?3",
                params![id, now as i64, cutoff],
            )
            .map(|n| n == 1)
            .map_err(|e| e.to_string())?;
        let last = self.replays_pruned_at.load(std::sync::atomic::Ordering::Relaxed);
        if now.saturating_sub(last) >= 60_000 {
            self.replays_pruned_at.store(now, std::sync::atomic::Ordering::Relaxed);
            Self::warn("pruning replays", db.execute("delete from replays where at < ?1", params![cutoff]));
        }
        Ok(first)
    }

    /// Verify the database connection is unlocked and answering (for `/v1/alive`).
    pub(super) fn ping(&self) -> Result<(), String> {
        self.db.held().query_row("select 1", [], |_| Ok(())).map_err(|e| e.to_string())
    }

    /// The id this computer pulls from the relay under: the one kept, when it was made on this machine
    /// (`machine`, a digest of the machine's own id, [`crate::vault::machine_digest`]); else a new one, kept from
    /// then on. Two computers with one copy of the database never pull under one id.
    pub(super) fn tower_id(&self, machine: &str) -> Result<String, String> {
        let db = self.db.held();
        let kept = db.query_row("select id, machine from tower_here where one = 1", [], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))).optional().map_err(|e| e.to_string())?;
        if let Some((id, _)) = kept.filter(|(_, made_on)| made_on == machine) {
            return Ok(id);
        }
        let id = airband_core::encode::random_hex(8);
        db.execute("insert into tower_here (one, id, machine) values (1, ?1, ?2) on conflict (one) do update set id = excluded.id, machine = excluded.machine", params![id, machine]).map_err(|e| e.to_string())?;
        Ok(id)
    }

    /// The id of the chat this file keeps, made the first time it is asked and kept in it: said to radios in each
    /// feed (`log`), so one that holds lines of another chat (this file was made again, or replaced) starts over.
    pub(super) fn log_id(&self) -> Result<String, String> {
        let db = self.db.held();
        let kept: Option<String> = db.query_row("select value from state where key = 'log'", [], |r| r.get(0)).optional().map_err(|e| format!("the database could not say which chat it keeps ({e})"))?;
        match kept {
            Some(id) if id.len() == 16 && id.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)) => return Ok(id),
            // one damaged is set aside, as any kept value this build cannot read is, and the chat is taken as
            // another: a phone that followed it starts again from the beginning, which is never wrong
            Some(damaged) => {
                log("database: what was kept as 'log' is not a chat's id; kept as 'log.unreadable', starting with a new one");
                Self::warn("setting state aside", db.execute(KEEP_UNDER, params!["log.unreadable", damaged]));
            }
            None => {}
        }
        let id = airband_core::encode::random_hex(8);
        db.execute(KEEP_UNDER, params!["log", id]).map_err(|e| format!("the database could not keep which chat it keeps ({e})"))?;
        Ok(id)
    }

    /// The agents an utterance is for, each by id with what it is called, written to its receipt before it is
    /// handed to any of them. An error says it could not be written, and then it is handed to none.
    pub(super) fn intend(&self, utterance: &str, agents: &[(String, String)]) -> Result<(), String> {
        let db = self.db.held();
        db.execute("update receipts set intended = ?2 where id = ?1", params![utterance, serde_json::to_string(agents).unwrap()]).map(|_| ()).map_err(|e| {
            log(format!("database: writing who an utterance is for: {e}"));
            e.to_string()
        })
    }

    /// One attempt to hand his words to an agent: the line they are, the id the radio gave what he said (when it
    /// gave one), the agent by id with what it is called, and how it went.
    pub(super) fn delivery(&self, message: &str, utterance: Option<&str>, agent: &str, called: &str, outcome: &Result<(), String>) {
        let db = self.db.held();
        Self::warn("recording a delivery", db.execute("insert into deliveries (at, message, agent, callsign, ok, error, utterance) values (?1, ?2, ?3, ?4, ?5, ?6, ?7)", params![now_ms() as i64, message, agent, called, outcome.is_ok() as i64, outcome.as_ref().err(), utterance]));
    }

    /// What an utterance had been handed to and who it was for, or why that cannot be read.
    fn handed(db: &Connection, utterance: &str) -> Result<Handed, String> {
        let text = |e: rusqlite::Error| e.to_string();
        let intended: Option<String> = db.query_row("select intended from receipts where id = ?1", params![utterance], |r| r.get(0)).optional().map_err(text)?.flatten();
        let intended = intended.map(|t| serde_json::from_str::<Vec<(String, String)>>(&t).map_err(|e| format!("who it was for cannot be read ({})", unread(&e)))).transpose()?;
        let mut q = db.prepare("select agent, callsign, ok from deliveries where utterance = ?1 order by n").map_err(text)?;
        let rows = q.query_map(params![utterance], |r| Ok((r.get::<_, Option<String>>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)? != 0))).map_err(text)?;
        let mut handed = Handed { intended, ..Handed::default() };
        for row in rows {
            match row.map_err(text)? {
                (agent, called, true) => handed.reached.push((agent, called)),
                (Some(agent), _, false) => handed.failed.push(agent),
                (None, _, false) => {}
            }
        }
        Ok(handed)
    }

    /// Recover a queued peer message even when it has left the in-memory feed.
    pub(super) fn peer_body(&self, line: &str) -> Option<String> {
        let db = self.db.held();
        Self::warn("reading queued peer message", db.query_row("select full from messages where id = ?1", [line], |r| r.get(0)).optional()).flatten()
    }

    /// The database held, as another writer would hold it: for tests of what does not wait on it.
    #[cfg(test)]
    #[track_caller]
    pub(super) fn hold(&self) -> access::HeldDatabase<'_> {
        self.db.held()
    }

    /// A value of a part of the tower that keeps its own (`peers::kept`), under `key` in the state table.
    pub(super) fn kept_value<T: serde::de::DeserializeOwned + Default>(&self, key: &str) -> Result<T, String> {
        Self::kept(&self.db.held(), key)
    }

    /// The exact text kept, for tests that carry it from one run to the next.
    #[cfg(test)]
    pub(super) fn kept_text(&self, key: &str) -> Option<String> {
        let db = self.db.held();
        Self::warn("reading state", db.query_row("select value from state where key = ?1", params![key], |r| r.get::<_, String>(0)).optional()).flatten()
    }

    /// Write the serialized value under its key.
    pub(super) fn keep_text(&self, key: &str, text: &str) -> bool {
        Self::warn("writing state", self.db.held().execute(KEEP_UNDER, params![key, text])).is_some()
    }

    /// The database, for a part of the tower that keeps tables of its own (`schedules`): held only for one
    /// statement or two, off the runtime's threads (`App::db`).
    #[track_caller]
    pub(super) fn conn(&self) -> access::HeldDatabase<'_> {
        self.db.held()
    }

    /// Copy what the log beside the database holds into the database itself. SQLite does this as part of a write
    /// that finds the log long, and one write then holds the database for as long as all of it takes: seconds,
    /// or most of a minute on a busy computer, when a reader had kept it from being done for a while. Done here on
    /// a connection of its own, whose work neither a write nor a read waits on.
    ///
    /// The log begins again from its start at the first write that finds all of it copied. One that is written to
    /// without a pause never is: past [`LOG_LONG`] pages the last few are copied with writes held back.
    pub(super) fn settle_log(&self) {
        let copied = |settling: &Connection| {
            let pages = settling.query_row("pragma wal_checkpoint(passive)", [], |r| Ok((r.get::<_, i64>(1)?, r.get::<_, i64>(2)?)));
            Self::warn("copying the log into the database", pages)
        };
        let settling = crate::lock::held(&self.settling);
        let Some((pages, done)) = copied(&settling) else { return };
        if pages > LOG_LONG && done < pages && pages - done <= LOG_LONG {
            let _writes_wait = self.db.held();
            copied(&settling);
        }
    }

    /// What has held the database longer than it ever should, said once for each hold: for the log, while it is
    /// still held. A hold that never ends is otherwise never named, since the tower is ended before it is let go.
    pub(super) fn held_too_long(&self) -> Option<String> {
        self.db.held_too_long()
    }

    /// Counts, for `airband status`. The raw events are more than a million rows on a computer with many agents,
    /// and counting them reads every page of the file with the database held: they are numbered in order and go
    /// from the oldest, so how many there are is told by the first and the last.
    pub(super) fn counts(&self) -> Option<(u64, u64)> {
        let db = self.db.held();
        let n = |sql: &str| db.query_row(sql, [], |r| r.get::<_, i64>(0)).ok().map(|n| n as u64);
        Some((n("select count(*) from messages")?, n("select coalesce((select max(n) from events) - (select min(n) from events) + 1, 0)")?))
    }
}

impl App {
    /// Ask the database, on a thread that may wait for it: never on one of the threads that answer phones and
    /// agents, so a slow disk, or the writer holding the database, holds up only what needs the answer.
    pub(super) async fn db<T: Send + 'static>(&self, ask: impl FnOnce(&Store) -> T + Send + 'static) -> T {
        let store = self.store.clone();
        match tokio::task::spawn_blocking(move || ask(&store)).await {
            Ok(answer) => answer,
            // a failure while asking is the failure it was, passed on (`serve::stop_whole_on_failure`)
            Err(failed) if failed.is_panic() => std::panic::resume_unwind(failed.into_panic()),
            // never asked: the runtime is stopping, and nothing is left to wait on the answer
            Err(_) => std::future::pending().await,
        }
    }
}

/// A column kept as JSON, read as what it should be; one that does not read is said in the log.
fn read_json<T: serde::de::DeserializeOwned>(seq: u64, column: &str, text: Option<String>) -> Option<T> {
    let text = text?;
    serde_json::from_str(&text).map_err(|e| log(format!("database: message {seq}: its {column} could not be read ({})", unread(&e)))).ok()
}
/// A column kept as one word of a typed set, read as that type; one this build does not know is said in the log.
fn read_word<T: serde::de::DeserializeOwned>(seq: u64, column: &str, text: Option<String>) -> Option<T> {
    let text = text?;
    serde_json::from_value(Value::String(text)).map_err(|e| log(format!("database: message {seq}: its {column} could not be read ({})", unread(&e)))).ok()
}
/// Why a kept value did not read, for the log: the kind of error and where, never the error's own words, which
/// can quote what was kept (his words among it).
fn unread(e: &serde_json::Error) -> String {
    format!("{:?} error at line {} column {}", e.classify(), e.line(), e.column())
}
pub(super) use airband_core::encode::word;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_offline_caller_check_uses_the_saved_session_pid_without_creating_any_state() {
        let file = std::env::temp_dir().join(format!("airband-caller-{}", crate::config::random_hex(10)));
        assert!(!super::saved_caller(&file, &[10, 20]).unwrap());
        assert!(!file.exists());
        let db = rusqlite::Connection::open(&file).unwrap();
        db.execute_batch("create table state(key text primary key, value text not null)").unwrap();
        db.execute("insert into state values('sessions', ?1)", [r#"[{"agent":{"id":"worker","pid":20}},{"agent":{"id":"other"}}]"#]).unwrap();
        assert!(super::saved_caller(&file, &[30, 20]).unwrap());
        assert!(!super::saved_caller(&file, &[40, 1]).unwrap());
        drop(db);
        std::fs::remove_file(file).unwrap();
    }

    #[test]
    #[cfg(unix)]
    fn the_database_and_the_files_beside_it_are_his_alone() {
        use std::os::unix::fs::PermissionsExt;
        let path = std::env::temp_dir().join(format!("airband-private-{}.db", crate::config::random_hex(4)));
        let s = Store::open(&path).unwrap();
        s.put_messages(&[Entry { seq: 1, id: "a".into(), ..Entry::default() }]);
        Store::private(&path).unwrap();
        for tail in ["", "-wal", "-shm"] {
            let file = airband_io::files::beside(&path, tail);
            if let Ok(meta) = std::fs::metadata(&file) {
                assert_eq!(meta.permissions().mode() & 0o777, 0o600, "{}", file.display());
            }
        }
        assert!(airband_io::files::beside(&path, "-wal").exists());
    }

    fn store(name: &str) -> (Store, std::path::PathBuf) {
        let path = std::env::temp_dir().join(format!("airband-store-{name}-{}.db", std::process::id()));
        let _ = std::fs::remove_file(&path);
        (Store::open(&path).unwrap(), path)
    }

    #[test]
    fn a_line_kept_while_its_agent_waits_on_its_own_work_says_so_after_a_restart() {
        let (s, path) = store("background");
        s.put_messages(&[Entry { seq: 1, id: "a".into(), short: Some("Waiting on the build.".into()), background: true, ..Entry::default() }]);
        assert!(s.load(10).unwrap().1[0].background);
        let _ = std::fs::remove_file(path);
    }

    /// A line the model chose to give him whole is still given whole after a restart; a file an older build
    /// made, with no such column, is given it, and its lines read as summed up as before.
    #[test]
    fn a_line_given_whole_stays_so_after_a_restart_and_an_older_file_takes_the_column() {
        let (s, path) = store("whole");
        s.put_messages(&[Entry { seq: 1, id: "a".into(), short: Some("Done.".into()), whole: true, ..Entry::default() }]);
        assert!(s.load(10).unwrap().1[0].whole);
        s.db.held().execute_batch("alter table messages drop column whole").unwrap();
        drop(s);
        let again = Store::open(&path).unwrap();
        let lines = again.load(10).unwrap().1;
        assert_eq!((lines.len(), lines[0].whole), (1, false));
        again.put_messages(&[Entry { seq: 2, id: "b".into(), whole: true, ..Entry::default() }]);
        assert!(again.load(10).unwrap().1[1].whole);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn every_column_of_a_line_that_changed_is_kept_across_a_restart() {
        let (s, path) = store("changed");
        let picture = |id: &str| airband_core::radio::Picture { id: id.into(), width: 1, height: 1, bytes: 1, video: None };
        s.put_messages(&[Entry { seq: 1, id: "a".into(), to: vec!["Ada".into(), "Bo".into()], to_agents: vec!["ada".into(), "bo".into()], pictures: vec![picture("p1")], agent: Some("ada".into()), ..Entry::default() }]);
        // an agent turned his words away: it is no longer among those they went to, and the line is touched
        let changed = Entry { seq: 1, id: "a".into(), to: vec!["Bo".into()], to_agents: vec!["bo".into()], pictures: vec![picture("p2")], files: vec![airband_core::radio::SentFile { name: "report.pdf".into(), bytes: 3, id: Some("ab".repeat(8)) }], agent: Some("bo".into()), note: Some(airband_core::radio::Note::TurnFailed), account: Some(airband_core::failure::AccountProblem::UsageLimit), notice: true, his: true, rev: 2, ..Entry::default() };
        s.put_messages(std::slice::from_ref(&changed));
        drop(s);
        let kept = Store::open(&path).unwrap().load(10).unwrap().1.remove(0);
        assert_eq!(serde_json::to_value(&kept).unwrap(), serde_json::to_value(&changed).unwrap());
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn a_message_writes_each_of_its_columns_by_name() {
        assert_eq!(message_values(&Entry::default()).map(|(name, _)| name), MESSAGE_COLUMNS.map(|(name, ..)| name));
    }

    #[test]
    fn old_phone_lines_survive_only_while_their_queues_do() {
        let (s, path) = store("queued-phone");
        let mut lines: Vec<_> = (1..=4).map(|seq| Entry {
            seq, id: format!("q{seq}"), his: true, held: Some(Held::Queued), ..Entry::default()
        }).collect();
        lines.push(Entry { seq: 10000, id: "new".into(), ..Entry::default() });
        s.put_messages(&lines);
        s.hold().execute(KEEP_UNDER, params!["sessions", r#"[{"queue":[["q1","one"]]}]"#]).unwrap();
        s.hold().execute(KEEP_UNDER, params!["queued_mail", r#"{"parked":{"a":[["q2","two"]]},"sending":{"b":{"lines":[["q3","three"]]}}}"#]).unwrap();
        s.prune();
        let loaded = || Store::messages(&s.hold(), 1).into_iter().map(|e| e.seq).collect::<Vec<_>>();
        assert_eq!(loaded(), [1, 2, 3, 10000]);
        s.hold().execute("delete from state where key in ('sessions','queued_mail')", []).unwrap();
        s.prune();
        assert_eq!(loaded(), [10000]);
        drop(s);
        let _ = std::fs::remove_file(path);
    }

    /// Rows from a month ago and from now in every table that goes by age, and how many of each are left.
    fn aged_rows(s: &Store, old: i64, new: i64) {
        let now = now_ms() as i64;
        let long_ago = now - KEPT_FOR.as_millis() as i64 - 60_000;
        let db = s.hold();
        for (count, at) in [(old, long_ago), (new, now)] {
            for i in 0..count {
                db.execute("insert into events (at, agent, harness, event) values (?1, 'a', 'h', '{}')", params![at]).unwrap();
                db.execute("insert into deliveries (at, message, callsign, ok) values (?1, 'm', 'c', 1)", params![at]).unwrap();
                db.execute("insert into receipts (id, at) values (?1, ?2)", params![format!("r{at}-{i}"), at]).unwrap();
                db.execute("insert into runs (id, schedule, at, doc) values (?1, 's', ?2, '{}')", params![format!("r{at}-{i}"), at]).unwrap();
                db.execute("insert into questions (id, at, doc) values (?1, ?2, '{}')", params![format!("r{at}-{i}"), at]).unwrap();
                db.execute("insert into bus (id, topic, text, src, at) values (?1, 't', 'x', 's', ?2)", params![format!("r{at}-{i}"), at / 1000]).unwrap();
            }
        }
    }
    fn left(s: &Store, table: &str) -> i64 {
        s.hold().query_row(&format!("select count(*) from {table}"), [], |r| r.get(0)).unwrap()
    }

    /// A month of events was dropped in one go with the database held: nothing on the computer or the phone was
    /// answered for as long as that took.
    #[test]
    fn old_records_go_a_few_at_a_time_and_new_ones_stay() {
        let (s, path) = store("prune-lots");
        aged_rows(&s, 250, 3);
        let (mut at, mut before) = (Pruning::from(now_ms()), 0);
        while let Some(next) = s.prune_some(at.clone()) {
            assert!(next.dropped - before <= PRUNE_LOT as u64, "no more than one lot with the database held");
            (before, at) = (next.dropped, next);
        }
        assert_eq!(at.dropped, 250 * AGED.len() as u64);
        for (table, ..) in AGED {
            assert_eq!(left(&s, table), 3, "{table}");
        }
        let _ = std::fs::remove_file(path);
    }

    /// One small write copied everything a reader had kept in the log, with the database held all that time.
    #[test]
    fn a_long_log_is_copied_apart_from_any_write() {
        let (s, path) = store("long-log");
        let log_size = || std::fs::metadata(airband_io::files::beside(&path, "-wal")).unwrap().len();
        let reader = Connection::open(&path).unwrap();
        reader.execute_batch("begin; select count(*) from state;").unwrap();
        // each in other words: a page written as it already is goes in no log
        for letter in 'a'..='l' {
            assert!(s.keep_text("big", &letter.to_string().repeat(3_000_000)));
        }
        let long = log_size();
        assert!(long > 2 * u64::from(LOG_LARGEST), "the log is long: {long}");
        reader.execute_batch("commit").unwrap();
        // a write leaves the log as it is
        assert!(s.keep_text("small", "1"));
        assert!(log_size() >= long);
        // and it is copied while the database is held by someone else
        let held = s.hold();
        s.settling.lock().unwrap().query_row("pragma wal_checkpoint(passive)", [], |r| {
            assert_eq!(r.get::<_, i64>(1)?, r.get::<_, i64>(2)?, "all of it");
            Ok(())
        }).unwrap();
        drop(held);
        s.settle_log();
        assert!(s.keep_text("small", "2"));
        assert!(log_size() <= u64::from(LOG_LARGEST), "the next write begins it again");
        assert_eq!(s.hold().query_row("select value from state where key = 'small'", [], |r| r.get::<_, String>(0)).unwrap(), "2");
        let _ = std::fs::remove_file(path);
    }

    /// Told without reading them all, which took seconds on a computer with a million of them.
    #[test]
    fn the_events_are_counted_by_their_numbers() {
        let (s, path) = store("counts");
        assert_eq!(s.counts(), Some((0, 0)), "none yet");
        aged_rows(&s, 250, 3);
        assert_eq!(s.counts(), Some((0, 253)));
        s.prune();
        assert_eq!(s.counts(), Some((0, 3)), "the oldest went");
        let _ = std::fs::remove_file(path);
    }

    /// The agents' own events are kept for days, not a month.
    #[test]
    fn an_agents_events_go_after_their_own_time() {
        let (s, path) = store("prune-bus");
        let now = now_ms() / 1000;
        for (id, ago) in [("four-days", 4 * 24 * 3600), ("two-days", 2 * 24 * 3600)] {
            s.hold().execute("insert into bus (id, topic, text, src, at) values (?1, 't', 'x', 's', ?2)", params![id, (now - ago) as i64]).unwrap();
        }
        s.prune();
        assert_eq!(s.hold().query_row("select group_concat(id) from bus", [], |r| r.get::<_, String>(0)).unwrap(), "two-days");
        let _ = std::fs::remove_file(path);
    }

    /// An old message that comes to be waited on while the round is under way is kept, and one that stops being
    /// waited on goes.
    #[test]
    fn what_is_waited_on_is_asked_again_for_each_lot() {
        let (s, path) = store("prune-waited");
        let mut lines: Vec<_> = (1..=250).map(|seq| Entry { seq, id: format!("q{seq}"), ..Entry::default() }).collect();
        lines.push(Entry { seq: 10000, id: "new".into(), ..Entry::default() });
        s.put_messages(&lines);
        let mut at = Pruning::from(now_ms());
        while left(&s, "messages") == 251 {
            at = s.prune_some(at).unwrap();
        }
        s.hold().execute(KEEP_UNDER, params!["sessions", r#"[{"queue":[["q240","one"]]}]"#]).unwrap();
        while let Some(next) = s.prune_some(at.clone()) {
            at = next;
        }
        assert_eq!(s.hold().query_row("select group_concat(id) from (select id from messages order by seq)", [], |r| r.get::<_, String>(0)).unwrap(), "q240,new");
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn a_quiet_agents_last_lines_are_loaded_with_the_newest_of_everyone() {
        let (s, path) = store("each-agent");
        let line = |seq: u64, agent: Option<&str>, to: &[&str]| Entry { seq, id: format!("l{seq}"), agent: agent.map(Into::into), to_agents: to.iter().map(|a| a.to_string()).collect(), ..Entry::default() };
        // a quiet agent said two things and he answered it; then a busy one said far more than is loaded
        let mut lines = vec![line(1, Some("quiet"), &[]), line(2, Some("quiet"), &[]), line(3, None, &["quiet"])];
        lines.extend((4..=60).map(|seq| line(seq, Some("busy"), &[])));
        s.put_messages(&lines);
        let loaded: Vec<u64> = s.load(5).unwrap().1.iter().map(|e| e.seq).collect();
        let busy_from = 61 - airband_core::radio::rules::EACH_KEEPS as u64;
        assert_eq!(loaded, [1, 2, 3].into_iter().chain(busy_from..=60).collect::<Vec<_>>());
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn search_finds_words_in_any_case_newest_first_and_reads_marks_as_written() {
        let (s, path) = store("search");
        let line = |seq: u64, agent: &str, full: &str, short: Option<&str>| Entry { seq, id: format!("l{seq}"), agent: Some(agent.into()), full: full.into(), short: short.map(Into::into), ..Entry::default() };
        s.put_messages(&[
            line(1, "gone", "The Deploy finished at noon.", None),
            line(2, "here", "Nothing to say.", Some("deploy is next")),
            line(3, "here", "100% of the tests pass.", None),
            line(4, "here", "1000 of the tests pass.", None),
        ]);
        assert_eq!(s.search("deploy", 10).iter().map(|e| e.seq).collect::<Vec<_>>(), [2, 1], "in full or short, any case, newest first");
        assert_eq!(s.search("deploy", 1).iter().map(|e| e.seq).collect::<Vec<_>>(), [2]);
        assert_eq!(s.search("100%", 10).iter().map(|e| e.seq).collect::<Vec<_>>(), [3], "a percent sign is a percent sign");
        assert!(s.search("  ", 10).is_empty() && s.search("absent", 10).is_empty());
        // only his own lines and what agents said to him: not what one agent said to another, nor a line not for him
        s.put_messages(&[
            Entry { seq: 5, id: "l5".into(), his: true, to_agents: vec!["here".into()], full: "Ship the rocket.".into(), ..Entry::default() },
            Entry { seq: 6, id: "l6".into(), agent: Some("here".into()), to_agents: vec!["gone".into()], full: "The rocket is yours.".into(), ..Entry::default() },
            Entry { seq: 7, id: "l7".into(), kind: Some(Kind::Fyi), full: "Rocket talk between computers.".into(), ..Entry::default() },
            line(8, "here", "The rocket shipped.", None),
        ]);
        assert_eq!(s.search("rocket", 10).iter().map(|e| e.seq).collect::<Vec<_>>(), [8, 5]);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn the_lines_around_one_are_its_agents_on_either_side_oldest_first() {
        let (s, path) = store("around");
        let line = |seq: u64, agent: Option<&str>, to: &[&str]| Entry { seq, id: format!("l{seq}"), agent: agent.map(Into::into), to_agents: to.iter().map(|a| a.to_string()).collect(), ..Entry::default() };
        let mut lines = Vec::new();
        for seq in 1..=30u64 {
            // every third line is another agent's; line 12 is his, said to the agent
            lines.push(if seq % 3 == 0 { line(seq, Some("other"), &[]) } else if seq == 13 { line(seq, None, &["a"]) } else { line(seq, Some("a"), &[]) });
        }
        s.put_messages(&lines);
        let got: Vec<u64> = s.around("l14", 3).iter().map(|e| e.seq).collect();
        assert_eq!(got, [10, 11, 13, 14, 16, 17, 19]);
        assert!(s.around("none", 3).is_empty());
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn a_line_under_another_lines_id_never_stops_the_writes_after_it() {
        let (s, path) = store("same-id");
        s.put_messages(&[Entry { seq: 1, id: "a".into(), ..Entry::default() }]);
        // the same id under another number, with a line after it in the same batch
        s.write(&Batch { messages: vec![Entry { seq: 2, id: "a".into(), ..Entry::default() }, Entry { seq: 3, id: "b".into(), ..Entry::default() }], ..Batch::default() }).expect("written, the copy left out");
        assert_eq!(s.load(10).unwrap().1.iter().map(|e| e.seq).collect::<Vec<_>>(), [1, 3]);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn whether_a_line_is_his_is_kept_as_itself_and_never_read_from_the_sender() {
        let (s, path) = store("his");
        // an agent that calls itself what his lines are labelled, and a line of his
        s.put_messages(&[Entry { seq: 1, id: "a".into(), from: HIM.into(), team: Some(TeamId::new("/w/shop")), ..Entry::default() }, Entry { seq: 2, id: "b".into(), from: HIM.into(), his: true, ..Entry::default() }]);
        let (_, kept) = s.load(10).unwrap();
        assert_eq!(kept.iter().map(|e| (e.id.as_str(), e.his)).collect::<Vec<_>>(), [("a", false), ("b", true)]);
        // a line saved again under its team's id is kept under it
        s.put_messages(&[Entry { seq: 1, id: "a".into(), team: Some(TeamId::new("/w/garden")), ..Entry::default() }]);
        assert_eq!(s.load(10).unwrap().1[0].team, Some(TeamId::new("/w/garden")));
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn a_replayed_request_is_dropped_after_a_restart_too_and_let_go_once_it_is_stale() {
        let (s, path) = store("replays");
        assert_eq!(s.first_time("r1", 1_000, 100), Ok(true));
        assert_eq!(s.first_time("r1", 1_050, 100), Ok(false));
        drop(s);
        let s = Store::open(&path).unwrap();
        assert_eq!(s.first_time("r1", 1_060, 100), Ok(false), "the tower started again and still knows it");
        assert_eq!(s.first_time("r1", 1_200, 100), Ok(true), "too old to count as fresh: forgotten");
        let _ = std::fs::remove_file(path);
    }

    /// What `/v1/status` lists of what was answered lately is kept with the receipts: across a restart, and let go
    /// when they are.
    #[test]
    fn how_his_words_were_answered_is_kept_across_restarts_and_goes_with_its_receipt() {
        let (s, path) = store("answered-lately");
        let one = |id: &str| status::Answered { id: id.into(), radio: "r".into(), via: Some(status::Via::Relay), took_ms: 7 };
        for id in ["u1", "u2", "u3"] {
            assert!(matches!(s.begin_receipt(id), Receipt::Begun));
        }
        s.note_answered(&one("u1")).unwrap();
        s.note_answered(&one("u2")).unwrap();
        assert_eq!(s.answered_lately(5).unwrap(), [one("u1"), one("u2")], "only what was answered, oldest first");
        assert_eq!(s.answered_lately(1).unwrap(), [one("u2")], "the newest, when fewer are asked for");
        drop(s);
        let s = Store::open(&path).unwrap();
        assert_eq!(s.answered_lately(5).unwrap(), [one("u1"), one("u2")], "the tower started again and still has them");
        // a receipt old enough to go takes its record with it
        s.hold().execute("update receipts set at = 0 where id = 'u1'", []).unwrap();
        s.prune();
        assert_eq!(s.answered_lately(5).unwrap(), [one("u2")]);
        let _ = std::fs::remove_file(path);
    }

    /// A line the database refused is kept beside it and written as the tower opens it again, with its number, so
    /// a restart never loses a line a phone was shown (0.9.32 lost a morning of them). A database that still
    /// refuses keeps the file, for the writer.
    #[test]
    fn what_could_not_be_written_is_kept_beside_the_database_and_written_when_it_opens_again() {
        let (s, path) = store("unwritten");
        s.put_messages(&[Entry { seq: 1, id: "a".into(), ..Entry::default() }]);
        let spool = airband_io::files::beside(&path, "-unwritten.json");
        let lost = Batch { messages: vec![Entry { seq: 2, id: "b".into(), full: "Waiting on you.".into(), rev: 7, ..Entry::default() }], receipts: vec![super::super::state::Answered { id: "u1".into(), reply: Default::default() }], ..Batch::default() };
        s.unwritten(&lost);
        assert!(spool.exists());
        drop(s);
        let s = Store::open(&path).unwrap();
        assert!(!spool.exists(), "written, so the file goes");
        assert!(s.pending().is_none());
        let (_, lines) = s.load(10).unwrap();
        assert_eq!(lines.iter().map(|e| (e.id.as_str(), e.seq)).collect::<Vec<_>>(), [("a", 1), ("b", 2)]);
        assert_eq!(s.last_counts().unwrap(), (2, 7), "numbers carry on past the line that was kept");
        // one that cannot be written as it opens either is left for the writer, the file with it
        s.unwritten(&Batch { messages: vec![Entry { seq: 3, id: "c".into(), ..Entry::default() }], ..Batch::default() });
        drop(s);
        let held = Connection::open(&path).unwrap();
        held.execute_batch("begin exclusive").unwrap();
        let s = Store::open(&path);
        drop(held);
        if let Ok(s) = s {
            assert!(spool.exists() && s.pending().is_some(), "kept for the writer while the database refused");
        }
        // a file that does not read is set aside, never thrown away
        std::fs::write(&spool, "not json").unwrap();
        drop(Store::open(&path).unwrap());
        assert!(!spool.exists());
        let _ = std::fs::remove_file(path);
    }

    /// The chat's id is made once with the file and kept across restarts; a file made again has another.
    #[test]
    fn the_chat_keeps_one_id_for_as_long_as_its_file() {
        let (s, path) = store("log-id");
        let id = s.log_id().unwrap();
        assert_eq!(id.len(), 16);
        drop(s);
        let s = Store::open(&path).unwrap();
        assert_eq!(s.log_id().unwrap(), id);
        drop(s);
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(airband_io::files::beside(&path, "-wal"));
        let (s, _) = store("log-id");
        let again = s.log_id().unwrap();
        assert_ne!(again, id, "a chat made again is another chat");
        s.db.held().execute("update state set value = 'damaged' where key = 'log'", []).unwrap();
        let fresh = s.log_id().unwrap();
        assert!(fresh.len() == 16 && fresh != again, "a damaged id is another chat: {fresh}");
        let aside: String = s.db.held().query_row("select value from state where key = 'log.unreadable'", [], |r| r.get(0)).unwrap();
        assert_eq!(aside, "damaged", "and what was there is kept, never written over");
        assert_eq!(s.log_id().unwrap(), fresh);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn the_tower_pulls_under_one_id_kept_across_restarts() {
        let (s, path) = store("tower-id");
        let id = s.tower_id("this-mac").unwrap();
        assert_eq!(s.tower_id("this-mac").unwrap(), id);
        drop(s);
        let s = Store::open(&path).unwrap();
        assert_eq!(s.tower_id("this-mac").unwrap(), id);
        // the same database on another machine: an id of its own, kept there from then on
        let there = s.tower_id("another-mac").unwrap();
        assert_ne!(there, id);
        assert_eq!(s.tower_id("another-mac").unwrap(), there);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn an_utterance_is_taken_once() {
        let (s, path) = store("receipts");
        assert!(matches!(s.begin_receipt("u1"), Receipt::Begun));
        // the answer is written with the line that came of it, in one go
        let line = Entry { seq: 9, id: "said".into(), ..Entry::default() };
        s.write(&Batch { messages: vec![line], receipts: vec![super::state::Answered { id: "u1".into(), reply: Reply { say: "Sent to shop one.".into(), listen: false, ..Reply::default() } }], ..Batch::default() }).unwrap();
        assert!(matches!(s.begin_receipt("u1"), Receipt::Done(r) if r.say == "Sent to shop one."));
        assert_eq!(s.load(10).unwrap().1.iter().map(|e| e.id.as_str()).collect::<Vec<_>>(), ["said"]);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn a_tower_that_stopped_after_delivering_does_not_deliver_again() {
        let (s, path) = store("redeliver");
        assert!(matches!(s.begin_receipt("u2"), Receipt::Begun));
        let both = [("a1".to_string(), "backoffice one".to_string()), ("a2".to_string(), "shop one".to_string()), ("a3".to_string(), "shop two".to_string())];
        s.intend("u2", &both).unwrap();
        s.delivery("m1", Some("u2"), "a1", "backoffice one", &Ok(()));
        s.delivery("m1", Some("u2"), "a2", "shop one", &Err("refused".into()));
        // the tower stops here, before the receipt is closed and before the third was tried; the radio tries the
        // same utterance again: what had been done comes back by id, with who it was for
        let Receipt::Interrupted(handed) = s.begin_receipt("u2") else { panic!("taken as handed over part way") };
        assert_eq!(handed, Handed { intended: Some(both.to_vec()), reached: vec![(Some("a1".into()), "backoffice one".into())], failed: vec!["a2".into()] });
        // one that reached no one, each try on record as failed, is taken up again
        assert!(matches!(s.begin_receipt("u3"), Receipt::Begun));
        s.intend("u3", &[("a2".to_string(), "shop one".to_string())]).unwrap();
        s.delivery("m2", Some("u3"), "a2", "shop one", &Err("gone".into()));
        assert!(matches!(s.begin_receipt("u3"), Receipt::Begun));
        // one that stopped after handing it over and before writing down how that went may have reached it: it
        // is never handed over again, and he is told it may not have
        assert!(matches!(s.begin_receipt("u4"), Receipt::Begun));
        s.intend("u4", &[("a2".to_string(), "shop one".to_string()), ("a3".to_string(), "shop two".to_string())]).unwrap();
        s.delivery("m3", Some("u4"), "a2", "shop one", &Err("refused".into()));
        let Receipt::Interrupted(handed) = s.begin_receipt("u4") else { panic!("one with no outcome on record is not handed over again") };
        assert_eq!(handed.untold().collect::<Vec<_>>(), ["a3"]);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn a_file_an_older_build_made_gets_the_columns_added_since() {
        let path = std::env::temp_dir().join(format!("airband-store-older-{}.db", crate::config::random_hex(4)));
        {
            let db = Connection::open(&path).unwrap();
            db.execute_batch(
                "create table receipts (id text primary key, at integer not null, reply text);
                 create table deliveries (n integer primary key autoincrement, at integer not null, message text not null, callsign text not null, ok integer not null, error text, utterance text);
                 insert into receipts (id, at) values ('u1', 1);
                 insert into deliveries (at, message, callsign, ok, utterance) values (1, 'm1', 'shop one', 1, 'u1');",
            )
            .unwrap();
        }
        let s = Store::open(&path).unwrap();
        // what the older build recorded is read as it was: reached, by what it was called, with no id
        let Receipt::Interrupted(handed) = s.begin_receipt("u1") else { panic!("taken as handed over part way") };
        assert_eq!(handed, Handed { intended: None, reached: vec![(None, "shop one".into())], failed: Vec::new() });
        assert!(matches!(s.begin_receipt("u2"), Receipt::Begun));
        s.intend("u2", &[("a1".into(), "shop one".into())]).unwrap();
        s.delivery("m2", Some("u2"), "a1", "shop one", &Ok(()));
        assert!(matches!(s.begin_receipt("u2"), Receipt::Interrupted(Handed { reached, .. }) if reached == [(Some("a1".to_string()), "shop one".to_string())]));
        let _ = std::fs::remove_file(path);
    }

    /// A chat log an older build kept, with none of the columns added to `messages` since: every one is added as
    /// the tower opens it, and a line is written and read back whole. (A tower upgraded from 0.9.31 to 0.9.32 could
    /// neither, for want of `account`.)
    #[test]
    fn an_older_builds_chat_log_gets_every_column_added_since_and_is_written_and_read() {
        let path = std::env::temp_dir().join(format!("airband-store-older-messages-{}.db", crate::config::random_hex(4)));
        {
            let kept: Vec<String> = MESSAGE_COLUMNS.iter().filter(|(_, decl, _)| !Store::addable(decl)).map(|(name, decl, _)| format!("{name} {decl}")).collect();
            let db = Connection::open(&path).unwrap();
            db.execute_batch(&format!("create table messages ({}); insert into messages (seq, id, at, sender, grp, recipients, full) values (1, 'old', 1, 'shop one', '', '[]', 'from before');", kept.join(", "))).unwrap();
        }
        let s = Store::open(&path).unwrap();
        let (_, before) = s.load(10).unwrap();
        assert_eq!(before.iter().map(|e| e.full.as_str()).collect::<Vec<_>>(), ["from before"]);
        let line = Entry { seq: 2, id: "new".into(), from: "shop one".into(), full: "after".into(), account: Some(airband_core::failure::AccountProblem::UsageLimit), rev: 1, ..Entry::default() };
        s.put_messages(std::slice::from_ref(&line));
        let (_, after) = s.load(10).unwrap();
        let new = after.iter().find(|e| e.id == "new").expect("written and read back");
        assert_eq!((new.full.as_str(), new.account), ("after", line.account));
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn an_event_is_kept_as_it_came_without_the_way_to_reach_the_agent_or_any_secret() {
        let (s, path) = store("events");
        let key = format!("ghp_{}", "a".repeat(36));
        s.event(&json!({ "schema": "airband.agent/1", "agent": { "id": "a", "harness": "new-thing", "title": format!("use {key}"), "deliver": { "kind": "socket", "path": "/s", "token": "secret" } }, "event": { "type": "molting", "depth": 3 } })).unwrap();
        let (event, about): (String, String) = s.db.held().query_row("select event, agent_doc from events", [], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
        assert_eq!(serde_json::from_str::<Value>(&event).unwrap(), json!({ "type": "molting", "depth": 3 }));
        assert!(about.contains("/s") && !about.contains("secret"));
        assert!(about.contains("use ghp_") && !about.contains(&key), "{about}");
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn an_event_that_cannot_be_written_down_says_so() {
        let (s, path) = store("events-unwritten");
        s.db.held().execute("drop table events", []).unwrap();
        assert!(s.event(&json!({ "agent": { "id": "a" }, "event": { "type": "stop" } })).is_err());
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn where_phones_are_woken_that_cannot_be_read_is_set_aside_and_not_written_over() {
        let (s, path) = store("push-unreadable");
        s.db.held().execute("insert into state (key, value) values ('push', 'not json')", []).unwrap();
        assert_eq!(s.push_targets().unwrap().len(), 0);
        let aside: String = s.db.held().query_row("select value from state where key = 'push.unreadable'", [], |r| r.get(0)).unwrap();
        assert_eq!(aside, "not json");
        let _ = std::fs::remove_file(path);
    }

    /// What this build writes of every kept table, this build reads back whole: written again after a restart,
    /// each table is the same text, so no field of it is lost or read as something else on the way. (The 0.9.0
    /// upgrade set aside a whole kept state that an older build had written in another shape; nothing of the
    /// current shape may ever go that way.)
    /// The numbers agents go by are kept with them, from when each was given: a tower that starts again calls
    /// every agent what it was called, and gives a new one the lowest number nobody has, here or on his other
    /// computers as a radio last said.
    #[test]
    fn agents_are_called_the_same_after_the_tower_starts_again() {
        let (s, path) = store("numbers");
        let mut inner = Inner::default();
        let shop = |id: &str| airband_core::agent::Agent { cwd: Some("/x/shop".into()), ..crate::adapters::agent_with(id, "test") };
        for id in ["a", "b", "c", "d"] {
            inner.check_in(&shop(id)).unwrap();
        }
        inner.remove("b");
        inner.rename_agent("c", "refunds").unwrap();
        let far = Callsign { project: "shop".into(), number: "two".into(), named: false, with_team: false };
        inner.taken_elsewhere(airband_core::radio::Taken { later: vec![far], ..Default::default() });
        let before: Vec<(String, String, Option<u64>)> = inner.sessions.iter().map(|s| (s.agent.id.clone(), s.callsign.text(), s.numbered_at)).collect();
        s.write(&inner.changes()).unwrap();
        let (saved, _) = s.load(10).unwrap();
        let mut again = Inner::default();
        (again.sessions, again.teams, again.given, again.elsewhere) = (saved.sessions, saved.teams, saved.given, saved.elsewhere);
        again.numbers_from_before();
        let after: Vec<(String, String, Option<u64>)> = again.sessions.iter().map(|s| (s.agent.id.clone(), s.callsign.text(), s.numbered_at)).collect();
        assert_eq!(after, before);
        // they report in again, in another order: nothing changes
        for id in ["d", "c", "a"] {
            again.check_in(&shop(id)).unwrap();
        }
        assert_eq!(again.sessions.iter().map(|s| s.callsign.text()).collect::<Vec<_>>(), ["shop one", "shop refunds", "shop four"]);
        // a new one keeps off two, in use on another computer, though no radio has said so since
        again.check_in(&shop("e")).unwrap();
        assert_eq!(again.find("e").unwrap().callsign.text(), "shop three");
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn every_kept_table_reads_back_as_this_build_wrote_it() {
        let (s, path) = store("round-trip");
        let mut inner = Inner::default();
        let agent = |id: &str, cwd: &str, title: Option<&str>| airband_core::agent::Agent { cwd: Some(cwd.into()), title: title.map(String::from), pid: Some(4242), deliver: Some(Deliver::Command { argv: vec!["notify".into()] }), meta: [("branch".to_string(), serde_json::json!("main"))].into_iter().collect(), ..crate::adapters::agent_with(id, "test") };
        inner.check_in(&agent("a", "/x/shop", Some("refunds"))).unwrap();
        inner.check_in(&agent("b", "/x/shop", None)).unwrap();
        inner.check_in(&agent("c", "/x/garden", None)).unwrap();
        let (shop, garden) = (inner.team_at("/x/shop").unwrap(), inner.team_at("/x/garden").unwrap());
        inner.rename_team(&shop, "store front").unwrap();
        // drawn in a colour he chose: kept with the team
        inner.recolour_team(&shop, 4).unwrap();
        // placed by him in another team: the placement, the mover and the time are all kept
        inner.move_to("b", &garden, sessions::Mover::Him).unwrap();
        // named by him from a radio: the name and the title it had then are kept
        inner.rename_agent("a", "invoices").unwrap();
        let s_a = inner.session("a").unwrap();
        (s_a.waiting, s_a.last_heard, s_a.subagents, s_a.model, s_a.effort, s_a.reports, s_a.told_upto) = (true, Some("m1".into()), 2, Some("Opus 5.5".into()), Some("high".into()), 3, 77);
        (s_a.queue, s_a.listed, s_a.hooked, s_a.turn) = (vec![Queued { line: "m2".into(), words: "and the tests".into() }], true, true, Some("turn-9".into()));
        inner.held.push(held::Kept { id: "h1".into(), cwd: "/x/shop".into(), launcher: "some-launcher".into(), model: Some("haiku".into()), effort: Some("low".into()), session: Some("tool-session".into()), mode: Some("bypassPermissions".into()), back: None, deny: Vec::new(), sleeping: false, extra: [("collaboration_mode".to_string(), "plan".to_string()), ("speed".to_string(), "fast".to_string())].into() });
        inner.tools = vec!["some-tool".into()];
        inner.links.made("a", "https://example.com/preview/7", Some("A preview".into()), Some("artifact".into()));
        inner.links.said("a", "m3", "The preview is up.");
        let wrote = inner.changes();
        let mut keys: Vec<&str> = wrote.tables.iter().map(|(k, _)| *k).collect();
        keys.sort();
        let mut kept = KEPT.to_vec();
        kept.sort();
        assert_eq!(keys, kept, "every kept table is written");
        s.write(&wrote).unwrap();
        let (saved, _) = s.load(10).unwrap();
        let mut again = Inner::default();
        (again.sessions, again.teams, again.held, again.menus, again.tools, again.placed, again.links, again.archived, again.hidden, again.hidden_ids, again.archived_ids, again.given, again.team_choices, again.elsewhere) = (saved.sessions, saved.teams, saved.held, saved.menus, saved.tools, saved.placed, saved.links, saved.archived, saved.hidden, saved.hidden_ids, saved.archived_ids, saved.given, saved.team_choices, saved.elsewhere);
        let read = again.changes();
        for (key, text) in &wrote.tables {
            let back = read.tables.iter().find(|(k, _)| k == key).map(|(_, t)| t.as_str());
            assert_eq!(back, Some(text.as_str()), "the kept {key} reads back as it was written");
        }
        // a tower that starts again carries a session he took over on in the mode it ran in
        assert_eq!(again.held[0].mode.as_deref(), Some("bypassPermissions"));
        assert_eq!(again.held[0].extra.get("collaboration_mode").map(String::as_str), Some("plan"));
        assert_eq!(again.held[0].extra.get("speed").map(String::as_str), Some("fast"));
        let aside: i64 = s.db.held().query_row("select count(*) from state where key like '%.unreadable'", [], |r| r.get(0)).unwrap();
        assert_eq!(aside, 0, "nothing this build wrote is set aside as unreadable");
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn a_kept_table_that_cannot_be_read_is_set_aside_alone() {
        let (s, path) = store("one-table");
        s.write(&Batch { tables: vec![("sessions", "[]".into()), ("teams", "not json".into()), ("tools", r#"["some-tool"]"#.into())], ..Batch::default() }).unwrap();
        let (saved, _) = s.load(10).unwrap();
        assert!(saved.teams.is_empty(), "the unreadable table starts empty");
        assert_eq!(saved.tools, ["some-tool"], "the others are read");
        let aside: String = s.db.held().query_row("select value from state where key = 'teams.unreadable'", [], |r| r.get(0)).unwrap();
        assert_eq!(aside, "not json");
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn an_answer_kept_that_cannot_be_read_is_said_without_the_readers_words() {
        let (s, path) = store("receipt-unread");
        assert!(matches!(s.begin_receipt("u5"), Receipt::Begun));
        s.db.held().execute("update receipts set reply = 'not json' where id = 'u5'", []).unwrap();
        let Receipt::Done(reply) = s.begin_receipt("u5") else { panic!("an answered one is never answered again") };
        assert_eq!(reply.say, "This was already answered; the answer could not be read.");
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn a_receipt_whose_deliveries_cannot_be_read_is_not_taken_again() {
        let (s, path) = store("receipt-unknown");
        assert!(matches!(s.begin_receipt("u4"), Receipt::Begun));
        // the tower stopped part way, and who the words reached cannot be read now
        s.db.held().execute("drop table deliveries", []).unwrap();
        assert!(matches!(s.begin_receipt("u4"), Receipt::Unknown(_)), "never taken as not yet delivered");
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn a_message_row_that_cannot_be_read_is_left_out_and_the_rest_are_read() {
        let (s, path) = store("bad-row");
        s.put_messages(&[Entry { seq: 1, id: "a".into(), ..Entry::default() }, Entry { seq: 2, id: "b".into(), ..Entry::default() }]);
        s.db.held().execute("update messages set at = 'not a number' where seq = 1", []).unwrap();
        s.db.held().execute("update messages set options = 'not json' where seq = 2", []).unwrap();
        let (_, kept) = s.load(10).unwrap();
        assert_eq!(kept.iter().map(|e| e.id.as_str()).collect::<Vec<_>>(), ["b"]);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn a_database_that_cannot_count_its_messages_stops_the_start() {
        let (s, path) = store("counts");
        s.db.held().execute("drop table messages", []).unwrap();
        assert!(s.last_counts().is_err());
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn a_database_from_before_versions_is_stamped_and_a_newer_one_is_not_opened_or_written() {
        // from before versions: tables there, no version said
        let path = std::env::temp_dir().join(format!("airband-version-{}.db", crate::config::random_hex(4)));
        {
            let old = Connection::open(&path).unwrap();
            old.execute_batch("create table state (key text primary key, value text not null); insert into state values ('tools', '[\"kept\"]');").unwrap();
        }
        let s = Store::open(&path).unwrap();
        assert_eq!(s.load(10).unwrap().0.tools, ["kept"]);
        let stamped: i64 = s.db.held().query_row("pragma user_version", [], |r| r.get(0)).unwrap();
        assert_eq!(stamped, i64::from(DATABASE.newest));
        drop(s);
        // a newer build's: not opened, and nothing in it changes
        let newer = std::env::temp_dir().join(format!("airband-version-{}.db", crate::config::random_hex(4)));
        {
            let db = Connection::open(&newer).unwrap();
            db.execute_batch(&format!("create table messages (shape text); pragma user_version = {};", DATABASE.newest + 1)).unwrap();
        }
        let before = std::fs::read(&newer).unwrap();
        assert!(Store::open(&newer).is_err());
        assert_eq!(std::fs::read(&newer).unwrap(), before, "a newer database is not written");
        let tables: Vec<String> = Connection::open(&newer).unwrap().prepare("select name from sqlite_master").unwrap().query_map([], |r| r.get(0)).unwrap().flatten().collect();
        assert_eq!(tables, ["messages"]);
        for p in [&path, &newer] {
            for tail in ["", "-wal", "-shm"] {
                let _ = std::fs::remove_file(airband_io::files::beside(p, tail));
            }
        }
    }
}
