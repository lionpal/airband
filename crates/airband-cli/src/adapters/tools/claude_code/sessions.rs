//! The sessions Claude Code keeps a record of: which are open now, where their transcripts are, and the folders
//! it has worked in.
use super::*;

/// When a session's process started, as Claude Code writes it in the session's record and in its key file:
/// what tells that process from a later one given the same number.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Began {
    /// `procStart` in the form `ps -o lstart=` gives, in English at UTC, read as seconds since 1970 (a Mac,
    /// Linux).
    Seconds(u64),
    /// `procStartFt`: the process's creation time as Windows keeps it (a FILETIME), written as a number.
    FileTime(u64),
    /// `procStart` on Windows when Claude Code could not ask for the FILETIME: .NET ticks of the moment at the
    /// computer's own time zone.
    Ticks(u64),
}

impl Began {
    /// What a record or key file says of when its process started. One that says it in no form known here is
    /// None: never read as some other moment.
    pub(super) fn of(v: &Value) -> Option<Began> {
        let number = |v: &Value| v.as_u64().or_else(|| v.as_str().and_then(|t| t.trim().parse().ok()));
        if let Some(at) = number(&v["procStartFt"]) {
            return Some(Began::FileTime(at));
        }
        let text = v["procStart"].as_str()?;
        crate::platform::lstart(text).map(Began::Seconds).or_else(|| text.trim().parse().ok().map(Began::Ticks))
    }
}

/// Which of the processes sessions' records name are still those sessions, asked once for all of them. A
/// process's number alone could have been given to another program since; the moment it started could not.
pub(super) fn running(named: &[(u32, Began)]) -> std::collections::HashSet<u32> {
    #[cfg(unix)]
    {
        let started = crate::platform::started_all(&named.iter().map(|(pid, _)| *pid).collect::<Vec<_>>());
        named.iter().filter(|(pid, began)| matches!(began, Began::Seconds(at) if started.get(pid) == Some(at))).map(|(pid, _)| *pid).collect()
    }
    #[cfg(windows)]
    {
        named.iter().filter(|(pid, began)| crate::win::started(*pid).is_some_and(|created| same_start(*began, created))).map(|(pid, _)| *pid).collect()
    }
}

/// Whether a start Claude Code wrote down on Windows is the moment Windows says the process was created.
#[cfg_attr(not(windows), allow(dead_code, reason = "Windows' own forms"))]
fn same_start(began: Began, created: u64) -> bool {
    /// .NET counts its ticks (the same tenths of a microsecond) from the year 1, Windows from 1601.
    const TICKS_AT_1601: u64 = 504_911_232_000_000_000;
    const SECOND: i128 = 10_000_000;
    /// A time zone is a whole number of quarter hours from Windows' own time, at most 14 hours (56 quarters)
    /// either way; the two ways of asking when a process began can be up to two seconds apart.
    const QUARTER: i128 = 15 * 60 * SECOND;
    const QUARTERS_MOST: i128 = 56;
    const ASKED_APART: i128 = 2 * SECOND;
    match began {
        Began::FileTime(at) => at == created,
        // the moment at the computer's time zone: the same as Windows' own to within the two seconds the two ways
        // of asking can differ by, once the zone's offset (a whole number of quarter hours, at most 14 hours
        // either way) is taken away
        Began::Ticks(ticks) => {
            let off = i128::from(ticks) - i128::from(TICKS_AT_1601) - i128::from(created);
            let zone = (off + QUARTER / 2).div_euclid(QUARTER);
            zone.abs() <= QUARTERS_MOST && (off - zone * QUARTER).abs() <= ASKED_APART
        }
        Began::Seconds(_) => false,
    }
}

/// What Claude Code's row says, under `what`.
fn said(what: impl airband_core::catalog::Key) -> String {
    crate::adapters::row_says(super::HARNESS, what)
}

/// The record Claude Code keeps of one running session, by its process: `sessions/<process>.json` in its folder.
pub(super) fn record(claude: &std::path::Path, pid: &str) -> Option<Value> {
    if !pid.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    airband_io::files::read_bytes(&claude.join(said(crate::adapters::tools::claude_code::Row::Sessions)).join(format!("{pid}.json"))).ok().flatten().and_then(|b| first_object(&b))
}

/// A session record or key file as Claude Code left it: the one JSON object it starts with. Claude Code rewrites
/// these in place, and a rewrite shorter than the one before can leave the old file's last bytes after the object
/// (seen: one stray `}`). Those bytes are no part of the record; a record that is not one whole object is no record.
fn first_object(bytes: &[u8]) -> Option<Value> {
    serde_json::Deserializer::from_slice(bytes).into_iter::<Value>().next()?.ok().filter(Value::is_object)
}

/// The file Claude Code keeps beside a session's record with the token its socket asks for first.
#[derive(serde::Deserialize)]
struct KeyFile {
    #[serde(rename = "peerToken")]
    peer_token: String,
}

/// What a file in Claude Code's folder of session records holds, as JSON reads it.
enum Held {
    /// A whole object: a record, or the token for a session's socket.
    Object(Value),
    /// Not yet whole (the start of a value and no more, or nothing yet), or it could not be read: it may be a
    /// record being written.
    Unfinished,
    /// No JSON object at all, or gone: no record of Claude Code's.
    Not,
}

fn held(path: &std::path::Path) -> Held {
    let bytes = match airband_io::files::read_bytes(path) {
        Ok(Some(bytes)) => bytes,
        Ok(None) => return Held::Not,
        Err(_) => return Held::Unfinished,
    };
    match serde_json::Deserializer::from_slice(&bytes).into_iter::<Value>().next() {
        None => Held::Unfinished,
        Some(Ok(v)) if v.is_object() => Held::Object(v),
        Some(Ok(_)) => Held::Not,
        Some(Err(e)) if e.classify() == serde_json::error::Category::Eof => Held::Unfinished,
        Some(Err(_)) => Held::Not,
    }
}

/// Which of the sessions named, by process id and start, are running now.
pub(super) type Running = dyn Fn(&[(u32, Began)]) -> std::collections::HashSet<u32>;

/// The sessions he has open in a terminal, from the record Claude Code keeps of each while it runs
/// (`sessions/<process>.json` in its folder: the session, its folder, the socket it takes messages on) and
/// the token for that socket beside it. A one-off run (`claude -p`) and a session another program drives
/// have a record too, with another `entrypoint`: those are not his to talk to and are left out. A file that
/// holds the start of a JSON value and no more (Claude Code was writing it just then), or that could not be
/// read, makes the listing less than whole: no session is taken to have ended on that look. A file that is no
/// JSON at all (the system's own, an editor's) is no record of Claude Code's, and is passed over.
pub(super) fn open_in(claude: &std::path::Path, running: &Running) -> Option<crate::adapters::Listing> {
    let dir = claude.join(said(crate::adapters::tools::claude_code::Row::Sessions));
    // no folder of records at all: Claude Code cannot say what is open
    if !dir.is_dir() {
        return None;
    }
    // what each file is, by what it holds, never by how its name ends: a session's record says its kind, and the
    // token for its socket is the one that holds a peer token
    let read: Vec<(std::path::PathBuf, Held)> = airband_io::files::entries(&dir).ok()?.into_iter().map(|p| { let v = held(&p); (p, v) }).collect();
    let whole = !read.iter().any(|(_, v)| matches!(v, Held::Unfinished));
    let files: Vec<(std::path::PathBuf, Value)> = read.into_iter().filter_map(|(p, v)| match v { Held::Object(v) => Some((p, v)), _ => None }).collect();
    // the kinds of session that are his: one in a terminal, and one he started in the background (`claude --bg`),
    // which takes messages on its socket the same way. A row from before the list names the first only.
    let row = crate::adapters::tool_row(super::HARNESS);
    let kinds: Vec<String> = row
        .and_then(|t| t.said(crate::adapters::tools::claude_code::Row::SessionKinds))
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(Value::as_str).map(str::to_string).collect())
        .unwrap_or_else(|| vec![said(crate::adapters::tools::claude_code::Row::SessionKind)]);
    let his = |v: &Value| v["kind"].as_str().is_some_and(|k| kinds.iter().any(|w| w == k)) && v["entrypoint"].as_str() == Some(said(crate::adapters::tools::claude_code::Row::SessionEntry).as_str());
    // whether each named process still runs, asked once for all of them
    let named: Vec<(u32, Began)> = files.iter().filter(|(_, v)| his(v)).filter_map(|(_, v)| Some((v["pid"].as_u64()? as u32, Began::of(v)?))).collect();
    let runs = running(&named);
    let mut open = Vec::new();
    for (_, v) in &files {
        let field = |k: &str| text(v, k);
        if !his(v) {
            continue;
        }
        let (Some(pid), Some(id), Some(socket), Some(began)) = (v["pid"].as_u64().map(|p| p as u32), field("sessionId"), field("messagingSocketPath"), Began::of(v)) else { continue };
        if !runs.contains(&pid) {
            continue;
        }
        // the token its socket asks for: in a file of that process's, written when the same process started
        let token = files
            .iter()
            .filter(|(p, _)| p.file_name().is_some_and(|n| n.to_string_lossy().split('.').next() == Some(pid.to_string().as_str())))
            .filter(|(_, k)| Began::of(k) == Some(began))
            .find_map(|(_, k)| KeyFile::deserialize(k).ok())
            .map(|k| k.peer_token)
            .filter(|t| !t.is_empty());
        let transcript = transcript_of(claude, &id);
        open.push((began, crate::adapters::Open {
            agent: Agent {
                harness: HARNESS.into(),
                cwd: field("cwd"),
                name: None,
                title: named_by_him(v),
                pid: Some(pid),
                deliver: Some(super::inbox(socket, token, claude)),
                meta: [("transcript", transcript), (airband_core::agent::MADE_TITLE, made_by_it(v))].into_iter().filter_map(|(k, t)| Some((k.to_string(), Value::String(t?)))).collect(),
                id,
            },
            idle: v["status"] == "idle",
        }));
    }
    // A session resumed in a second process while the first still runs has a record in each, each with its own
    // name and way in. It is listed once, as the process started last, so every look says the same of it.
    open.sort_by_key(|(began, o)| std::cmp::Reverse((*began, o.agent.pid)));
    let mut listed = std::collections::HashSet::new();
    let open = open.into_iter().filter(|(_, o)| listed.insert(o.agent.id.clone())).map(|(_, o)| o).collect();
    Some(crate::adapters::Listing { open, whole })
}

/// Where a session's transcript is: the file named for the session, in one of the folders Claude Code keeps
/// per project.
pub(super) fn transcript_of(claude: &std::path::Path, session: &str) -> Option<String> {
    if !super::file_safe(session) {
        return None;
    }
    airband_io::files::entries(&claude.join(said(crate::adapters::tools::claude_code::Row::Projects))).ok()?.into_iter().map(|d| d.join(format!("{session}.jsonl"))).find(|p| p.is_file()).map(|p| p.display().to_string())
}

/// How many of a transcript's first lines are read for the folder its session was in.
const FIRST_LINES: usize = 40;

/// The folders Claude Code has had sessions in: it keeps a folder of transcripts for each, and a transcript
/// says on its lines which folder the session was in. The newest transcript of each is asked, and only its
/// first lines are read.
pub(super) fn worked_in(claude: &std::path::Path) -> Vec<crate::adapters::Worked> {
    let Ok(projects) = airband_io::files::entries(&claude.join(said(crate::adapters::tools::claude_code::Row::Projects))) else { return Vec::new() };
    let found = projects.into_iter().filter_map(|project| {
        // newest first by when each was last written, read as a time: one whose time cannot be read is not it.
        // A transcript is known by what its lines say (the folder the session was in), never by its name's ending
        let mut files: Vec<(u64, std::path::PathBuf)> = airband_io::files::entries(&project).ok()?.into_iter().filter_map(|p| Some((crate::adapters::written(&p)?, p))).collect();
        files.sort_by_key(|(at, _)| std::cmp::Reverse(*at));
        files.into_iter().find_map(|(at, file)| {
            let lines = airband_io::files::first_lines(&file, FIRST_LINES).ok()?;
            let folder = lines.iter().find_map(|line| serde_json::from_str::<Value>(line).ok()?["cwd"].as_str().filter(|c| !c.is_empty()).map(String::from))?;
            Some(crate::adapters::Worked { folder, at })
        })
    });
    crate::adapters::newest(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_that_is_no_json_at_all_leaves_the_listing_whole_and_one_being_written_does_not() {
        let claude = std::env::temp_dir().join(format!("airband-claude-{}", crate::config::random_hex(6)));
        let sessions = claude.join(said(crate::adapters::tools::claude_code::Row::Sessions));
        std::fs::create_dir_all(&sessions).unwrap();
        let never = |_: &[(u32, Began)]| std::collections::HashSet::new();
        // the system's own file, and an editor's: no record of Claude Code's
        std::fs::write(sessions.join(".DS_Store"), [0u8, 0, 0, 1, b'B', b'u', b'd', b'1']).unwrap();
        std::fs::write(sessions.join("notes.txt"), "not a record").unwrap();
        std::fs::write(sessions.join("list.json"), "[1, 2]").unwrap();
        assert!(open_in(&claude, &never).unwrap().whole);
        // a record Claude Code is writing just then: the start of an object, or nothing yet
        std::fs::write(sessions.join("21.json"), r#"{"pid": 21, "sessionId": "s"#).unwrap();
        assert!(!open_in(&claude, &never).unwrap().whole);
        std::fs::write(sessions.join("21.json"), "").unwrap();
        assert!(!open_in(&claude, &never).unwrap().whole);
        let _ = std::fs::remove_dir_all(&claude);
    }

    #[test]
    fn a_start_written_on_windows_is_read_in_either_form_and_matched_to_the_moment() {
        assert_eq!(Began::of(&serde_json::json!({ "procStartFt": "133800000000000000", "procStart": "x" })), Some(Began::FileTime(133_800_000_000_000_000)));
        assert_eq!(Began::of(&serde_json::json!({ "procStart": "638700000000000000" })), Some(Began::Ticks(638_700_000_000_000_000)));
        assert_eq!(Began::of(&serde_json::json!({ "procStart": "Sun Nov 22 10:00:11 2026" })), crate::platform::lstart("Sun Nov 22 10:00:11 2026").map(Began::Seconds));
        assert_eq!(Began::of(&serde_json::json!({ "procStart": "soon" })), None);
        let created = 133_800_000_000_000_000u64;
        assert!(same_start(Began::FileTime(created), created));
        assert!(!same_start(Began::FileTime(created + 1), created));
        let ticks = |hours_ahead: i64, off_by: i64| Began::Ticks((i128::from(created) + 504_911_232_000_000_000 + i128::from(hours_ahead) * 36_000_000_000 + i128::from(off_by)) as u64);
        assert!(same_start(ticks(0, 0), created));
        assert!(same_start(ticks(-8, 5_000_000), created), "eight hours behind, half a second apart");
        assert!(same_start(ticks(5, -15_000_000), created));
        assert!(!same_start(ticks(0, 100_000_000), created), "ten seconds apart is another process");
        assert!(!same_start(ticks(20, 0), created), "no time zone is twenty hours off");
    }
}
