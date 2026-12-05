//! A session moving to another of his computers: its transcript, and the folder beside it named for the session
//! (its helpers' transcripts, its tools' long answers, the title he gave it). On the computer it moves to they go
//! in the folder Claude Code keeps for the folder it works in there, and each line that says which folder the
//! session worked in says that one.
use super::*;
use crate::adapters::{Moving, Placing};
use airband_core::peer::moving::name_fits;
use std::path::{Path, PathBuf};

/// How deep the session's own folder is read.
const DEPTH_MOST: usize = 6;
/// The longest name Claude Code gives a project's folder by its rule alone; one longer has a digest of its own
/// at its end, which is not made here.
const PROJECT_NAME_LONGEST: usize = 200;

/// The files of an agent's session: its transcript, where its last hook said it is or found by the session's id.
pub(super) fn files(agent: &Agent) -> Result<Moving, String> {
    let said = agent.meta.get("transcript").and_then(Value::as_str).map(PathBuf::from).filter(|p| p.is_file());
    let transcript = said.or_else(|| transcript_of(&claude_home(), &agent.id).map(PathBuf::from)).ok_or("its transcript is not there")?;
    files_of(&transcript)
}

fn files_of(transcript: &Path) -> Result<Moving, String> {
    let session = transcript.file_stem().and_then(|s| s.to_str()).filter(|s| file_safe(s)).ok_or("its transcript is not named for a session")?.to_string();
    let main = airband_io::files::read_bytes(transcript).map_err(|e| format!("its transcript could not be read ({:?})", e.kind()))?.ok_or("its transcript is not there")?;
    let mut files = vec![(format!("{session}.jsonl"), main)];
    let own = transcript.with_file_name(&session);
    if own.is_dir() {
        gather(&own, &session, 0, &mut files)?;
    }
    Ok(Moving { session, files })
}

/// Every file in `dir`, named below `name`. A link is not followed, and a name another system could not take is
/// left out.
fn gather(dir: &Path, name: &str, depth: usize, files: &mut Vec<(String, Vec<u8>)>) -> Result<(), String> {
    if depth >= DEPTH_MOST {
        return Ok(());
    }
    for entry in airband_io::files::entries(dir).map_err(|e| format!("its folder could not be read ({:?})", e.kind()))? {
        let Some(leaf) = entry.file_name().and_then(|n| n.to_str()) else { continue };
        let named = format!("{name}/{leaf}");
        let Ok(meta) = airband_io::files::link_metadata(&entry) else { continue };
        if !name_fits(&named) {
            continue;
        }
        if meta.is_dir() {
            gather(&entry, &named, depth + 1, files)?;
        } else if meta.is_file() {
            if files.len() >= airband_core::peer::moving::FILES_MOST {
                return Err("it has more files than a move carries".into());
            }
            if let Ok(Some(bytes)) = airband_io::files::read_bytes(&entry) {
                files.push((named, bytes));
            }
        }
    }
    Ok(())
}

/// Put a session's files in the folder Claude Code keeps for `cwd`.
pub(super) fn place(p: &Placing) -> Result<(), String> {
    place_in(&claude_home(), p)
}

fn place_in(claude: &Path, p: &Placing) -> Result<(), String> {
    if !file_safe(p.session) {
        return Err("its session's id is not one".into());
    }
    let folder = project_folder(&claude.join(crate::adapters::row_says(HARNESS, Row::Projects)), p.cwd).ok_or("the folder it moves to has too long a path for airband to place it")?;
    let main = format!("{}.jsonl", p.session);
    let own = format!("{}/", p.session);
    // every name is checked before anything is written: one that is not the session's own writes nothing
    if p.files.iter().any(|(name, _)| !name_fits(name) || !(*name == main || name.starts_with(&own))) {
        return Err("it came with a file that is not its session's".into());
    }
    if !p.files.iter().any(|(name, _)| *name == main) {
        return Err("it came without its transcript".into());
    }
    for (name, bytes) in p.files {
        let to = name.split('/').fold(folder.clone(), |at, part| at.join(part));
        if let Some(parent) = to.parent() {
            airband_io::files::make_folder(parent).map_err(|e| format!("its folder could not be made ({:?})", e.kind()))?;
        }
        let bytes = if name.ends_with(".jsonl") { moved_lines(bytes, p.was, p.cwd) } else { bytes.clone() };
        airband_io::files::write_keeping(&to, bytes).map_err(|e| format!("its files could not be written ({:?})", e.kind()))?;
    }
    Ok(())
}

/// The folder Claude Code keeps a project's sessions in: the project's folder with every character that is not
/// a letter or a digit written `-`. One whose name would be too long for that rule alone is the folder that
/// already holds a session of that project, when one does.
fn project_folder(projects: &Path, cwd: &str) -> Option<PathBuf> {
    let named: String = cwd.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
    if named.len() <= PROJECT_NAME_LONGEST {
        return Some(projects.join(named));
    }
    let prefix = &named[..PROJECT_NAME_LONGEST];
    airband_io::files::entries(projects).ok()?.into_iter().filter(|d| d.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with(prefix))).find(|d| {
        airband_io::files::entries(d).ok().into_iter().flatten().filter(|f| f.extension().is_some_and(|e| e == "jsonl")).any(|f| {
            airband_io::files::first_lines(&f, 40).ok().into_iter().flatten().any(|l| serde_json::from_str::<Value>(&l).ok().and_then(|v| v["cwd"].as_str().map(|c| c == cwd)).unwrap_or(false))
        })
    })
}

/// A transcript's lines with the folder each says the session was in moved from `was` to `cwd`: that folder, or
/// one inside it, written with this system's separator. Every other line, and every other part of a line, is
/// left as it was written.
fn moved_lines(bytes: &[u8], was: &str, cwd: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len() + 64);
    for (n, line) in bytes.split(|b| *b == b'\n').enumerate() {
        if n > 0 {
            out.push(b'\n');
        }
        match moved_line(line, was, cwd) {
            Some(moved) => out.extend_from_slice(moved.as_bytes()),
            None => out.extend_from_slice(line),
        }
    }
    out
}

fn moved_line(line: &[u8], was: &str, cwd: &str) -> Option<String> {
    let mut entry: Value = serde_json::from_slice(line).ok()?;
    let said = entry.get("cwd")?.as_str()?;
    let moved = moved_folder(said, was, cwd)?;
    entry["cwd"] = Value::String(moved);
    serde_json::to_string(&entry).ok()
}

/// `said` as it is under `cwd`, when it is `was` or a folder inside it.
fn moved_folder(said: &str, was: &str, cwd: &str) -> Option<String> {
    let was = was.trim_end_matches(['/', '\\']);
    let rest = said.strip_prefix(was)?;
    if !(rest.is_empty() || rest.starts_with(['/', '\\'])) {
        return None;
    }
    let rest: String = rest.chars().map(|c| if c == '/' || c == '\\' { std::path::MAIN_SEPARATOR } else { c }).collect();
    Some(format!("{}{rest}", cwd.trim_end_matches(['/', '\\'])))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp() -> PathBuf {
        let at = std::env::temp_dir().join(format!("airband-claude-move-{}", crate::config::random_hex(6)));
        std::fs::create_dir_all(&at).unwrap();
        at
    }

    #[test]
    fn a_session_is_its_transcript_and_everything_in_its_own_folder_and_nothing_else() {
        let project = temp().join("-x-shop");
        std::fs::create_dir_all(project.join("s1/subagents")).unwrap();
        std::fs::create_dir_all(project.join("s1/tool-results")).unwrap();
        std::fs::write(project.join("s1.jsonl"), "{\"cwd\":\"/x/shop\"}\n").unwrap();
        std::fs::write(project.join("s1/subagents/agent-a.jsonl"), "{}\n").unwrap();
        std::fs::write(project.join("s1/tool-results/r.txt"), "long").unwrap();
        std::fs::write(project.join("s2.jsonl"), "another session's").unwrap();
        std::fs::create_dir_all(project.join("memory")).unwrap();
        std::fs::write(project.join("memory/MEMORY.md"), "the project's, not the session's").unwrap();
        let m = files_of(&project.join("s1.jsonl")).unwrap();
        assert_eq!(m.session, "s1");
        let mut names: Vec<&str> = m.files.iter().map(|(n, _)| n.as_str()).collect();
        names.sort();
        assert_eq!(names, ["s1.jsonl", "s1/subagents/agent-a.jsonl", "s1/tool-results/r.txt"]);
    }

    #[test]
    fn it_lands_in_the_folder_claude_code_keeps_for_where_it_works_now_and_says_it_works_there() {
        let claude = temp();
        let cwd = if cfg!(windows) { r"C:\Users\him\code\shop" } else { "/home/him/code/shop" };
        let lines = "{\"type\":\"user\",\"cwd\":\"/Users/him/shop\",\"message\":\"see /Users/him/shop/a.rs\"}\n{\"type\":\"x\",\"cwd\":\"/Users/him/shop/web\"}\n{\"type\":\"y\",\"cwd\":\"/Users/him/shopping\"}\nnot json\n";
        let files = vec![("s1.jsonl".to_string(), lines.as_bytes().to_vec()), ("s1/subagents/a.jsonl".to_string(), b"{\"cwd\":\"/Users/him/shop\"}".to_vec())];
        place_in(&claude, &Placing { session: "s1", was: "/Users/him/shop/", cwd, files: &files }).unwrap();
        let folder = claude.join("projects").join(cwd.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect::<String>());
        let written = std::fs::read_to_string(folder.join("s1.jsonl")).unwrap();
        let got: Vec<&str> = written.lines().collect();
        let sep = std::path::MAIN_SEPARATOR;
        assert_eq!(serde_json::from_str::<Value>(got[0]).unwrap()["cwd"], cwd);
        // what it said in its words is as it was
        assert_eq!(serde_json::from_str::<Value>(got[0]).unwrap()["message"], "see /Users/him/shop/a.rs");
        assert!(got[0].starts_with("{\"type\":\"user\",\"cwd\""), "its fields stay in order: {}", got[0]);
        assert_eq!(serde_json::from_str::<Value>(got[1]).unwrap()["cwd"], format!("{cwd}{sep}web"));
        // a folder that only starts the same is another folder
        assert_eq!(serde_json::from_str::<Value>(got[2]).unwrap()["cwd"], "/Users/him/shopping");
        assert_eq!(got[3], "not json");
        assert!(written.ends_with('\n'));
        assert_eq!(serde_json::from_str::<Value>(&std::fs::read_to_string(folder.join("s1/subagents/a.jsonl")).unwrap()).unwrap()["cwd"], cwd);
    }

    #[test]
    fn nothing_is_written_when_one_file_is_not_the_sessions_own() {
        let claude = temp();
        for name in ["s2.jsonl", "../s1.jsonl", "memory/MEMORY.md", "s1x/a"] {
            let files = vec![("s1.jsonl".to_string(), b"{}".to_vec()), (name.to_string(), b"x".to_vec())];
            assert!(place_in(&claude, &Placing { session: "s1", was: "/a", cwd: "/b", files: &files }).is_err(), "{name}");
        }
        assert!(place_in(&claude, &Placing { session: "s1", was: "/a", cwd: "/b", files: &[("s1/a".to_string(), b"x".to_vec())] }).is_err());
        assert!(place_in(&claude, &Placing { session: "../s1", was: "/a", cwd: "/b", files: &[] }).is_err());
        assert!(!claude.join("projects").exists());
    }

    #[test]
    fn a_folder_with_a_long_path_goes_where_its_project_already_has_sessions_or_nowhere() {
        let claude = temp();
        let projects = claude.join("projects");
        let long = format!("/x/{}", "deep/".repeat(50));
        let cwd = long.trim_end_matches('/');
        assert_eq!(project_folder(&projects, cwd), None);
        let named: String = cwd.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
        let theirs = projects.join(format!("{}-abc123", &named[..PROJECT_NAME_LONGEST]));
        std::fs::create_dir_all(&theirs).unwrap();
        std::fs::write(theirs.join("old.jsonl"), format!("{{\"cwd\":\"{cwd}\"}}\n")).unwrap();
        assert_eq!(project_folder(&projects, cwd), Some(theirs));
        assert_eq!(project_folder(&projects, "/x/shop"), Some(projects.join("-x-shop")));
    }
}
