//! Memory: the markdown files in `~/.airband/memory`, the same on every one of his computers. The folder is what
//! agents and he read and write, with any tool; the database holds each file's newest version, numbered in this
//! computer's log so another computer can be given what it has not taken. A look at the folder (`scan`) turns
//! what changed in it into versions written here; a version taken from another computer (`take`) is written into
//! the folder, so the next look sees nothing new. The newest version of a file wins everywhere
//! ([`Doc::newer_than`]); a removed file is a version too, so a removal reaches every computer.
use super::*;
use std::path::{Path, PathBuf};
use airband_core::engine::{DOC_LARGEST, Doc, FOLDER_BUDGET, Found, Numbered, Skipped, path_reads};
use rusqlite::{OptionalExtension, params};

/// Why a file is not copied that holds what looks like a secret: memory goes to every computer and to the user's
/// backup, so it never carries one.
pub(in crate::tower) const SECRET: &str = "it holds what looks like a secret (a key, token or password): memory never carries one. Keep only where to find it (a keychain item, a vault entry, an environment variable's name)";

/// How deep the folder is looked into, and how many non-reserved files at most: memory is notes, not a disk.
/// Agent definitions (`agents/`), pictures (`avatars/`), and team org rules (`org/`) are always scanned first
/// and never count against this cap.
const DEEPEST: usize = 8;
const MOST_FILES: usize = 20_000;
/// Maximum files synced from any single non-reserved top-level folder so one runaway folder of scratch scripts
/// or captures can never starve other agents or bloat the database and relay sync.
const FOLDER_MOST_FILES: usize = 50;
const RESERVED_DIRS: &[&str] = &["agents", "avatars", "org"];

/// The memory folder on this computer.
pub(in crate::tower) fn dir() -> PathBuf {
    config::dir().join("memory")
}

pub(in crate::tower) fn digest(body: &str) -> String {
    use sha2::Digest;
    airband_core::encode::hex(&sha2::Sha256::digest(body.as_bytes()))
}

/// Where a path in memory is on this computer's disk.
fn on_disk(dir: &Path, path: &str) -> PathBuf {
    path.split('/').fold(dir.to_path_buf(), |p, part| p.join(part))
}

/// Search, once the table for it is there. A build of SQLite without full-text search leaves it off, and recall
/// looks through the words plainly instead.
fn searchable(db: &rusqlite::Connection) -> bool {
    db.execute_batch("create virtual table if not exists memory_search using fts5(path unindexed, body)").is_ok()
}

/// The version of a file kept here, if any.
pub(in crate::tower) fn get(store: &Store, path: &str) -> Option<Doc> {
    store
        .conn()
        .query_row("select path, body, at, by, gone, coalesce(binary, 0) from memory where path = ?1", params![path], |r| {
            Ok(doc_of(r.get(0)?, r.get(1)?, r.get::<_, i64>(2)? as u64, r.get(3)?, r.get::<_, i64>(4)? != 0, r.get::<_, i64>(5)? != 0))
        })
        .optional()
        .ok()
        .flatten()
}

/// Every file kept under a folder of memory (`agents/`), not removed.
pub(in crate::tower) fn under(store: &Store, folder: &str) -> Vec<Doc> {
    let db = store.conn();
    let Ok(mut q) = db.prepare("select path, body, at, by, coalesce(binary, 0) from memory where gone = 0 and path like ?1 order by path") else { return Vec::new() };
    q.query_map(params![format!("{folder}/%")], |r| Ok(doc_of(r.get(0)?, r.get(1)?, r.get::<_, i64>(2)? as u64, r.get(3)?, false, r.get::<_, i64>(4)? != 0)))
        .map(|rows| rows.flatten().collect())
        .unwrap_or_default()
}

/// A version as kept: a file that is not text has its bytes, in base64, where a text file has its words.
fn doc_of(path: String, body: String, at: u64, by: String, gone: bool, binary: bool) -> Doc {
    if binary {
        Doc { path, body: String::new(), bytes: Some(body), at, by, gone }
    } else {
        Doc { path, body, bytes: None, at, by, gone }
    }
}

/// What is kept of a version, and what its digest is taken over: its words, or its bytes in base64.
fn kept_text(doc: &Doc) -> &str {
    doc.bytes.as_deref().unwrap_or(&doc.body)
}

/// Every file kept, not removed, in order of path.
pub(in crate::tower) fn all(store: &Store) -> Vec<Doc> {
    let db = store.conn();
    let Ok(mut q) = db.prepare("select path, body, at, by, coalesce(binary, 0) from memory where gone = 0 order by path") else { return Vec::new() };
    q.query_map([], |r| Ok(doc_of(r.get(0)?, r.get(1)?, r.get::<_, i64>(2)? as u64, r.get(3)?, false, r.get::<_, i64>(4)? != 0))).map(|rows| rows.flatten().collect()).unwrap_or_default()
}

/// Keep a version, numbered next in this computer's log, and keep search up with it.
fn put(store: &Store, doc: &Doc) {
    let db = store.conn();
    let n: i64 = db.query_row("select coalesce(max(n), 0) + 1 from memory", [], |r| r.get(0)).unwrap_or(1);
    let kept = db.execute(
        "insert or replace into memory (path, body, digest, at, by, gone, n, binary) values (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![doc.path, kept_text(doc), digest(kept_text(doc)), doc.at as i64, doc.by, i64::from(doc.gone), n, i64::from(doc.bytes.is_some())],
    );
    if let Err(e) = kept {
        log(format!("memory: {} could not be kept ({e})", doc.path));
        return;
    }
    if searchable(&db) {
        drop(db.execute("delete from memory_search where path = ?1", params![doc.path]));
        if !doc.gone && doc.bytes.is_none() {
            drop(db.execute("insert into memory_search (path, body) values (?1, ?2)", params![doc.path, doc.body]));
        }
    }
}

/// The files in the folder, by their path in memory: markdown and text, not hidden, not too deep or many.
/// `agents/` and `avatars/` are always collected first and never dropped by `limit` so named agents and their
/// pictures cannot be starved or falsely marked deleted when agent note folders grow large.
fn files_within(dir: &Path, limit: usize, per_folder_limit: usize) -> (Vec<(String, PathBuf)>, Vec<Skipped>) {
    use std::collections::VecDeque;
    let mut found = Vec::new();
    let mut skipped = Vec::new();
    let collect_subtree = |root: PathBuf, prefix: String, start_depth: usize, cap: Option<usize>, out: &mut Vec<(String, PathBuf)>| {
        let mut folders = VecDeque::from([(root, prefix, start_depth)]);
        let mut added = 0usize;
        while let Some((folder, prefix, depth)) = folders.pop_front() {
            let Ok(mut entries) = airband_io::files::entries(&folder) else { continue };
            entries.sort();
            for entry in entries {
                let Some(name) = entry.file_name().and_then(|n| n.to_str()).map(str::to_string) else { continue };
                if name.starts_with('.') {
                    continue;
                }
                let path = if prefix.is_empty() { name.clone() } else { format!("{prefix}/{name}") };
                let Ok(meta) = airband_io::files::link_metadata(&entry) else { continue };
                if meta.is_dir() {
                    if depth < DEEPEST {
                        folders.push_back((entry, path, depth + 1));
                    }
                } else if meta.is_file() && path_reads(&path) {
                    if cap.is_some_and(|max| added >= max) {
                        continue;
                    }
                    out.push((path, entry));
                    added += 1;
                }
            }
        }
    };

    for reserved in RESERVED_DIRS {
        let sub = dir.join(reserved);
        if airband_io::files::link_metadata(&sub).is_ok_and(|m| m.is_dir()) {
            collect_subtree(sub, (*reserved).to_string(), 1, None, &mut found);
        }
    }

    let mut folders = VecDeque::from([(dir.to_path_buf(), String::new(), 0usize)]);
    let mut non_reserved = 0usize;
    let mut per_folder: HashMap<String, usize> = HashMap::new();
    let mut overflowed: HashSet<String> = HashSet::new();
    while let Some((folder, prefix, depth)) = folders.pop_front() {
        let Ok(mut entries) = airband_io::files::entries(&folder) else { continue };
        entries.sort();
        for entry in entries {
            let Some(name) = entry.file_name().and_then(|n| n.to_str()).map(str::to_string) else { continue };
            if name.starts_with('.') {
                continue;
            }
            if depth == 0 && RESERVED_DIRS.contains(&name.as_str()) {
                continue;
            }
            let path = if prefix.is_empty() { name.clone() } else { format!("{prefix}/{name}") };
            let top = path.split_once('/').map_or("", |(t, _)| t);
            let Ok(meta) = airband_io::files::link_metadata(&entry) else { continue };
            if meta.is_dir() {
                if depth < DEEPEST && (top.is_empty() || !overflowed.contains(top)) {
                    folders.push_back((entry, path, depth + 1));
                }
            } else if meta.is_file() && path_reads(&path) && non_reserved < limit {
                if !top.is_empty() {
                    let count = per_folder.entry(top.to_string()).or_default();
                    if *count >= per_folder_limit {
                        if overflowed.insert(top.to_string()) {
                            skipped.push(Skipped {
                                path: format!("{top}/"),
                                why: format!("{top}/ has more than {per_folder_limit} files; keep only active notes and briefs in memory"),
                            });
                        }
                        continue;
                    }
                    *count += 1;
                }
                found.push((path, entry));
                non_reserved += 1;
            }
        }
    }
    (found, skipped)
}

/// Look at the folder: each file new or changed since its kept version is a version written here, now; each kept
/// file no longer on disk is removed. What changed, by path.
pub(in crate::tower) fn scan(store: &Store, dir: &Path, me: &str) -> (Vec<String>, Vec<Skipped>) {
    scan_within(store, dir, me, MOST_FILES, FOLDER_MOST_FILES)
}

fn scan_within(store: &Store, dir: &Path, me: &str, limit: usize, per_folder_limit: usize) -> (Vec<String>, Vec<Skipped>) {
    if let Err(e) = airband_io::files::make_folder(dir) {
        log(format!("memory: its folder could not be made ({e})"));
        return (Vec::new(), Vec::new());
    }
    let kept: HashMap<String, (String, bool)> = {
        let db = store.conn();
        let Ok(mut q) = db.prepare("select path, digest, gone from memory") else { return (Vec::new(), Vec::new()) };
        q.query_map([], |r| Ok((r.get::<_, String>(0)?, (r.get::<_, String>(1)?, r.get::<_, i64>(2)? != 0)))).map(|rows| rows.flatten().collect()).unwrap_or_default()
    };
    let now = now_ms();
    let mut changed = Vec::new();
    let mut seen = HashSet::new();
    // what each folder at the top holds so far, in bytes: in the order of their paths, so every look counts alike
    let mut used: HashMap<String, usize> = HashMap::new();
    let (mut found, mut skipped) = files_within(dir, limit, per_folder_limit);
    found.sort();
    for (path, file) in found {
        // one not copied is never taken as removed: it stays wherever it is
        seen.insert(path.clone());
        let mb = |n: usize| format!("{:.1} MB", n as f64 / (1024.0 * 1024.0));
        // Skip oversized files by metadata before reading or base64-encoding megabytes on every tick.
        if let Ok(meta) = airband_io::files::link_metadata(&file)
            && meta.len() > DOC_LARGEST as u64
        {
            skipped.push(Skipped { path, why: format!("{} is more than one file may be ({})", mb(meta.len() as usize), mb(DOC_LARGEST)) });
            continue;
        }
        // text as its words; anything else (a picture) as its bytes, in base64
        let (body, bytes, size) = match airband_io::files::read_text(&file) {
            Ok(Some(body)) => {
                let size = body.len();
                (body, None, size)
            }
            Ok(None) => continue,
            Err(e) if e.kind() == std::io::ErrorKind::InvalidData => match airband_io::files::read_bytes(&file) {
                Ok(Some(raw)) => (String::new(), Some(airband_core::encode::base64(&raw)), raw.len()),
                Ok(None) => continue,
                Err(e) => {
                    skipped.push(Skipped { path, why: format!("it could not be read ({e})") });
                    continue;
                }
            },
            Err(e) => {
                skipped.push(Skipped { path, why: format!("it could not be read ({e})") });
                continue;
            }
        };
        if bytes.is_none() && airband_core::redact::holds_secret(&body) {
            skipped.push(Skipped { path, why: SECRET.into() });
            continue;
        }
        if size > DOC_LARGEST {
            skipped.push(Skipped { path, why: format!("{} is more than one file may be ({})", mb(size), mb(DOC_LARGEST)) });
            continue;
        }
        let top = path.split_once('/').map_or("", |(t, _)| t).to_string();
        let total = used.entry(top.clone()).or_default();
        if *total + size > FOLDER_BUDGET {
            let folder = if top.is_empty() { "the top of memory".to_string() } else { format!("{top}/") };
            skipped.push(Skipped { path, why: format!("{folder} is past the {} a folder may hold", mb(FOLDER_BUDGET)) });
            continue;
        }
        *total += size;
        let doc = Doc { path: path.clone(), body, bytes, at: now, by: me.to_string(), gone: false };
        let same = kept.get(&path).is_some_and(|(d, gone)| !gone && *d == digest(kept_text(&doc)));
        if !same {
            put(store, &doc);
            changed.push(path);
        }
    }
    for (path, (_, gone)) in &kept {
        // Never mark a file gone while it still exists on disk (for example, if a large memory folder hit the cap).
        if !gone && !seen.contains(path) && !on_disk(dir, path).exists() {
            put(store, &Doc { path: path.clone(), body: String::new(), bytes: None, at: now, by: me.to_string(), gone: true });
            changed.push(path.clone());
        }
    }
    (changed, skipped)
}

/// A version from another computer: kept, and written into the folder, when it is newer than the one here.
/// Whether it was.
pub(in crate::tower) fn take(store: &Store, dir: &Path, doc: Doc) -> bool {
    let raw = match &doc.bytes {
        Some(b64) => match airband_core::encode::unbase64(b64) {
            Some(raw) => raw,
            None => return false,
        },
        None => doc.body.as_bytes().to_vec(),
    };
    if !path_reads(&doc.path) || raw.len() > DOC_LARGEST || (doc.bytes.is_none() && airband_core::redact::holds_secret(&doc.body)) {
        return false;
    }
    if get(store, &doc.path).is_some_and(|here| !doc.newer_than(&here)) {
        return false;
    }
    let file = on_disk(dir, &doc.path);
    let written = if doc.gone {
        match airband_io::files::remove(&file) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    } else {
        file.parent().map_or(Ok(()), airband_io::files::make_folder).and_then(|()| airband_io::files::write_atomic(&file, &raw))
    };
    if let Err(e) = written {
        log(format!("memory: {} from {} could not be written ({e})", doc.path, doc.by));
        return false;
    }
    put(store, &doc);
    true
}

/// Byte caps for one sync batch of memory docs so a single call stays under `airband_core::relay::MAX_MESSAGE`
/// (256 KiB) and a single large binary file in an agent's notes folder can never wedge sync for charters and removals.
const SYNC_DOC_BYTES: usize = 120 * 1024;
const SYNC_DOC_SINGLE: usize = 140 * 1024;

/// The versions in this computer's log after `n`, oldest first, leaving out those written by the computer being
/// told (it has them, or newer); how far into the log they reach; and whether there are more.
pub(in crate::tower) fn since(store: &Store, n: u64, not_by: &str, most: usize) -> (Vec<Numbered<Doc>>, u64, bool) {
    since_budget(store, n, not_by, most, SYNC_DOC_BYTES, Some(SYNC_DOC_SINGLE))
}

fn since_budget(store: &Store, n: u64, not_by: &str, most: usize, max_bytes: usize, max_single: Option<usize>) -> (Vec<Numbered<Doc>>, u64, bool) {
    let db = store.conn();
    let Ok(mut q) = db.prepare("select n, path, body, at, by, gone, coalesce(binary, 0) from memory where n > ?1 order by n limit ?2") else { return (Vec::new(), n, false) };
    let rows: Vec<Numbered<Doc>> = q
        .query_map(params![n as i64, (most + 1) as i64], |r| {
            Ok(Numbered { n: r.get::<_, i64>(0)? as u64, item: doc_of(r.get(1)?, r.get(2)?, r.get::<_, i64>(3)? as u64, r.get(4)?, r.get::<_, i64>(5)? != 0, r.get::<_, i64>(6)? != 0) })
        })
        .map(|rows| rows.flatten().collect())
        .unwrap_or_default();
    let mut more = rows.len() > most;
    let mut out = Vec::new();
    let mut upto = n;
    let mut used = 0usize;
    for row in rows.into_iter().take(most) {
        if row.item.by == not_by {
            upto = row.n;
            continue;
        }
        let est = kept_text(&row.item).len() + row.item.path.len() + 128;
        if max_single.is_some_and(|cap| est > cap) {
            // Skip oversized single docs (e.g., large binary artifacts in agent note folders) so they never
            // exceed the relay payload limit and stall sync for charters, org rules, and deletions behind them.
            upto = row.n;
            continue;
        }
        if !out.is_empty() && used + est > max_bytes {
            more = true;
            break;
        }
        used += est;
        upto = row.n;
        out.push(row);
    }
    (out, upto, more)
}

/// The words searched for, as full-text search reads them: each word quoted, any of them.
fn query_of(query: &str) -> String {
    query.split(|c: char| !c.is_alphanumeric() && c != '-' && c != '_').filter(|w| w.chars().count() > 1).map(|w| format!("\"{w}\"")).collect::<Vec<_>>().join(" OR ")
}

/// The files that best match, each with the passage around what matched.
pub(in crate::tower) fn search(store: &Store, query: &str, most: usize) -> Vec<Found> {
    let q = query_of(query);
    if q.is_empty() {
        return Vec::new();
    }
    let db = store.conn();
    if searchable(&db)
        && let Ok(mut s) = db.prepare("select s.path, snippet(memory_search, 1, '', '', ' … ', 40), m.at from memory_search s join memory m on m.path = s.path where memory_search match ?1 order by rank limit ?2")
    {
        return s.query_map(params![q, most as i64], |r| Ok(Found { path: r.get(0)?, text: r.get(1)?, at: r.get::<_, i64>(2)? as u64 / 1000 })).map(|rows| rows.flatten().collect()).unwrap_or_default();
    }
    // no full-text search in this build: files that have any of the words, newest first
    let words: Vec<String> = query.split_whitespace().filter(|w| w.chars().count() > 1).map(str::to_lowercase).collect();
    let Ok(mut s) = db.prepare("select path, body, at from memory where gone = 0 and coalesce(binary, 0) = 0 order by at desc") else { return Vec::new() };
    s.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)? as u64)))
        .map(|rows| {
            rows.flatten()
                .filter_map(|(path, body, at)| {
                    let lower = body.to_lowercase();
                    let at_word = words.iter().filter_map(|w| lower.find(w.as_str())).min()?;
                    let start = lower[..at_word].char_indices().rev().nth(120).map_or(0, |(i, _)| i);
                    let text: String = body.get(start..).unwrap_or(&body).chars().take(300).collect();
                    Some(Found { path, text, at: at / 1000 })
                })
                .take(most)
                .collect()
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn agents_and_avatars_are_never_starved_or_tombstoned_past_file_cap() {
        let tmp = std::env::temp_dir().join(format!("airband-mem-cap-{}", config::random_hex(6)));
        let mem = tmp.join("memory");
        std::fs::create_dir_all(mem.join("agents")).unwrap();
        std::fs::create_dir_all(mem.join("avatars")).unwrap();
        std::fs::create_dir_all(mem.join("notes")).unwrap();
        std::fs::write(mem.join("agents/lead.md"), "+++\nname = \"lead\"\n+++\n").unwrap();
        std::fs::write(mem.join("avatars/lead.png"), [0x89, b'P', b'N', b'G']).unwrap();
        for i in 0..8 {
            std::fs::write(mem.join(format!("notes/n{i}.md")), format!("note {i}")).unwrap();
        }
        let store = Store::open(&tmp.join("airband.db")).unwrap();

        // First scan with generous limit indexes all 10 files.
        let (changed, _) = scan_within(&store, &mem, "pc", 100, 100);
        assert_eq!(changed.len(), 10);

        // Now scan with a tiny cap (limit = 2 non-reserved files) plus a newly added agent charter.
        std::fs::write(mem.join("agents/second.md"), "+++\nname = \"second\"\n+++\n").unwrap();
        let (changed, _) = scan_within(&store, &mem, "pc", 2, 100);
        assert!(changed.contains(&"agents/second.md".to_string()), "new agent must still be scanned past cap");
        assert!(!get(&store, "agents/lead.md").unwrap().gone, "existing agent must never be marked gone");
        assert!(!get(&store, "avatars/lead.png").unwrap().gone, "existing avatar must never be marked gone");
        // Files beyond the cap that still exist on disk must NOT be marked gone.
        for i in 0..8 {
            assert!(!get(&store, &format!("notes/n{i}.md")).unwrap().gone, "existing note n{i} must not be tombstoned");
        }

        // Removing a file on disk still marks it gone cleanly.
        std::fs::remove_file(mem.join("notes/n7.md")).unwrap();
        let (changed, _) = scan_within(&store, &mem, "pc", 2, 100);
        assert!(changed.contains(&"notes/n7.md".to_string()));
        assert!(get(&store, "notes/n7.md").unwrap().gone);

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn runaway_folder_is_capped_per_folder_without_starving_other_folders() {
        let tmp = std::env::temp_dir().join(format!("airband-mem-folder-cap-{}", config::random_hex(6)));
        let mem = tmp.join("memory");
        std::fs::create_dir_all(mem.join("agents")).unwrap();
        std::fs::create_dir_all(mem.join("alpha-noisy")).unwrap();
        std::fs::create_dir_all(mem.join("zeta-clean")).unwrap();
        std::fs::write(mem.join("agents/lead.md"), "+++\nname = \"lead\"\n+++\n").unwrap();
        for i in 0..10 {
            std::fs::write(mem.join(format!("alpha-noisy/s{i:02}.cjs")), format!("// {i}")).unwrap();
        }
        std::fs::write(mem.join("zeta-clean/brief.md"), "important brief").unwrap();

        let store = Store::open(&tmp.join("airband.db")).unwrap();
        // Global limit = 5, per-folder limit = 3: alpha-noisy takes only 3 slots so zeta-clean still fits!
        let (changed, skipped) = scan_within(&store, &mem, "pc", 5, 3);
        assert!(changed.contains(&"agents/lead.md".to_string()));
        assert!(changed.contains(&"zeta-clean/brief.md".to_string()), "clean folder must not be starved by noisy folder: {changed:?}");
        assert_eq!(changed.iter().filter(|p| p.starts_with("alpha-noisy/")).count(), 3);
        assert!(skipped.iter().any(|s| s.path == "alpha-noisy/" && s.why.contains("more than 3 files")), "{skipped:?}");

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn since_bounds_batch_size_and_skips_oversized_single_doc_without_stalling() {
        let tmp = std::env::temp_dir().join(format!("airband-mem-sync-{}", config::random_hex(6)));
        std::fs::create_dir_all(&tmp).unwrap();
        let store = Store::open(&tmp.join("airband.db")).unwrap();

        put(&store, &Doc { path: "notes/a.md".into(), body: "a".repeat(800), bytes: None, at: 1, by: "pc".into(), gone: false });
        put(&store, &Doc { path: "notes/huge.png".into(), body: String::new(), bytes: Some("B".repeat(5_000)), at: 2, by: "pc".into(), gone: false });
        put(&store, &Doc { path: "agents/lead.md".into(), body: "lead".into(), bytes: None, at: 3, by: "pc".into(), gone: false });
        put(&store, &Doc { path: "agents/old.md".into(), body: String::new(), bytes: None, at: 4, by: "pc".into(), gone: true });

        let (batch1, upto1, more1) = since_budget(&store, 0, "mac", 200, 1_000, Some(2_000));
        assert_eq!(batch1.iter().map(|d| d.item.path.as_str()).collect::<Vec<_>>(), vec!["notes/a.md"]);
        assert!(more1);

        // Next batch skips notes/huge.png (> 2_000) and delivers agents/lead.md and agents/old.md cleanly.
        let (batch2, upto2, more2) = since_budget(&store, upto1, "mac", 200, 1_000, Some(2_000));
        assert_eq!(batch2.iter().map(|d| d.item.path.as_str()).collect::<Vec<_>>(), vec!["agents/lead.md", "agents/old.md"]);
        assert!(upto2 > upto1);
        assert!(!more2);

        let _ = std::fs::remove_dir_all(&tmp);
    }
}
