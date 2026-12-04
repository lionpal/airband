//! A JSON file of another tool's (its settings, where airband's hooks go). It is his, and may hold far more than
//! airband's part, so it is never set aside, never taken for empty when it cannot be read, and never written over
//! then: only a file that is not there, or that holds nothing but blanks (Antigravity CLI leaves its
//! `mcp_config.json` with no bytes in it), starts empty. It can be written only once it has been read, which the
//! type makes sure of. A write keeps the permissions it had; a new one can be read only by its owner.
use crate::files::{write_keeping, write_new_keeping};
use serde::{Serialize, de::DeserializeOwned};
use std::path::{Path, PathBuf};

pub struct Foreign<T> {
    path: PathBuf,
    /// What the file held when it was read (none: it was not there), so a write never lands on a change the tool
    /// made since.
    read: Option<Vec<u8>>,
    /// What it holds, to change.
    pub value: T,
}

impl<T: Serialize + DeserializeOwned + Default> Foreign<T> {
    /// Read it. Err, saying why, when it is there and cannot be read or is not JSON of that shape: then there is
    /// nothing to write it with. One that is there with nothing but blanks in it has nothing to lose: empty.
    pub fn open(path: &Path) -> Result<Foreign<T>, String> {
        let read = now(path)?;
        let value = match &read {
            None => T::default(),
            Some(bytes) if bytes.iter().all(u8::is_ascii_whitespace) => T::default(),
            Some(bytes) => serde_json::from_slice(bytes).map_err(|e| format!("{} is not valid JSON; fix it first ({e})", path.display()))?,
        };
        Ok(Foreign { path: path.to_path_buf(), read, value })
    }
    /// Write it back whole, laid out for a person to read, as tools' own files are. Another airband process
    /// changing the same file waits: the file there is held while it is looked at and replaced (the system's own
    /// lock on it, which every airband process asks for). One that was not there is written only while it is still
    /// not there.
    pub fn write(&self) -> Result<(), String> {
        let text = serde_json::to_string_pretty(&self.value).map_err(|e| e.to_string())?;
        put(&self.path, self.read.as_deref(), ended_as_it_was(text, self.read.as_deref()))
    }
    pub fn path(&self) -> &Path {
        &self.path
    }
}

/// A text file of another tool's that is not JSON (Codex's `config.toml`), kept by the same rules: never written
/// over when it cannot be read or when it changed since it was read, and a new one is written only while it is
/// still not there. What it holds is changed by the caller, by the file's own grammar.
pub struct ForeignText {
    path: PathBuf,
    read: Option<Vec<u8>>,
    /// What it holds, to change: empty when it is not there.
    pub text: String,
}

impl ForeignText {
    /// Read it. Err, saying why, when it is there and cannot be read or is not text.
    pub fn open(path: &Path) -> Result<ForeignText, String> {
        let read = now(path)?;
        let text = match &read {
            None => String::new(),
            Some(bytes) => String::from_utf8(bytes.clone()).map_err(|_| format!("{} is not text; fix it first", path.display()))?,
        };
        Ok(ForeignText { path: path.to_path_buf(), read, text })
    }
    /// Whether it was there when it was read.
    pub fn was_there(&self) -> bool {
        self.read.is_some()
    }
    /// Write it back as it now stands, by the rules [`Foreign::write`] keeps.
    pub fn write(&self) -> Result<(), String> {
        put(&self.path, self.read.as_deref(), self.text.clone())
    }
    pub fn path(&self) -> &Path {
        &self.path
    }
}

/// JSON laid out for a person, ending as the file did: one that ended with no line break is written without
/// one, so putting something in and taking it out again leaves the file as it was.
fn ended_as_it_was(text: String, read: Option<&[u8]>) -> String {
    match read {
        Some(bytes) if !bytes.is_empty() && !bytes.ends_with(b"\n") => text,
        _ => format!("{text}\n"),
    }
}

/// Write `text` to `path`, which held `read` when it was read (none: it was not there). Another airband process
/// changing the same file waits: the file there is held while it is looked at and replaced (the system's own
/// lock on it, which every airband process asks for). One that was not there is written only while it is still
/// not there.
fn put(path: &Path, read: Option<&[u8]>, text: String) -> Result<(), String> {
    let changed = || format!("{} changed while airband was changing it, so nothing was written; try again", path.display());
    let failed = |e: std::io::Error| format!("{} could not be written ({e})", path.display());
    let Some(read) = read else {
        return write_new_keeping(path, text).map_err(|e| if e.kind() == std::io::ErrorKind::AlreadyExists { changed() } else { failed(e) });
    };
    let _held = held(path)?;
    if now(path)?.as_deref() != Some(read) {
        return Err(changed());
    }
    write_keeping(path, text).map_err(failed)
}

/// The system's lock on the file at `path` as it is now, held until dropped ([`crate::files::hold`]).
fn held(path: &Path) -> Result<Option<crate::files::Lock>, String> {
    crate::files::hold(path).map_err(|e| format!("{} cannot be held while it is changed ({e}), so nothing was changed", path.display()))
}

/// What the file holds now: none when it is not there.
fn now(path: &Path) -> Result<Option<Vec<u8>>, String> {
    crate::files::read_bytes(path).map_err(|e| format!("{} cannot be read ({e}), so nothing was changed", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::folder;
    use serde_json::{Value, json};

    #[test]
    fn only_a_file_that_is_not_there_starts_empty_and_an_unreadable_one_cannot_be_written() {
        let dir = folder();
        let none = Foreign::<Value>::open(&dir.join("settings.json")).unwrap();
        assert_eq!(none.value, Value::Null);
        let bad = dir.join("bad.json");
        std::fs::write(&bad, "{ his, half").unwrap();
        assert!(Foreign::<Value>::open(&bad).is_err());
        assert_eq!(std::fs::read_to_string(&bad).unwrap(), "{ his, half");
        assert!(!std::fs::read_dir(&dir).unwrap().flatten().any(|e| e.file_name().to_string_lossy().contains("unreadable")));
        let mut good = Foreign::<Value>::open(&dir.join("good.json")).unwrap();
        good.value = json!({"a": 1});
        good.write().unwrap();
        assert_eq!(Foreign::<Value>::open(&dir.join("good.json")).unwrap().value, json!({"a": 1}));
        // one that is there with nothing in it starts empty, and is still not written over once changed meanwhile
        let blank = dir.join("blank.json");
        std::fs::write(&blank, "").unwrap();
        let mut empty = Foreign::<Value>::open(&blank).unwrap();
        assert_eq!(empty.value, Value::Null);
        std::fs::write(&blank, r#"{"his":1}"#).unwrap();
        empty.value = json!({"ours": 1});
        assert!(empty.write().is_err());
        assert_eq!(std::fs::read_to_string(&blank).unwrap(), r#"{"his":1}"#);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_file_with_no_line_break_at_its_end_is_written_without_one_and_a_text_file_keeps_the_same_rules() {
        let dir = folder();
        let file = dir.join("tool.json");
        std::fs::write(&file, "{\n  \"a\": 1\n}").unwrap();
        Foreign::<Value>::open(&file).unwrap().write().unwrap();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "{\n  \"a\": 1\n}");
        let toml = dir.join("config.toml");
        let mut none = ForeignText::open(&toml).unwrap();
        assert!(!none.was_there() && none.text.is_empty());
        std::fs::write(&toml, "model = \"x\"\n").unwrap();
        none.text = "mine = 1\n".into();
        assert!(none.write().is_err(), "made meanwhile: not written over");
        let mut there = ForeignText::open(&toml).unwrap();
        there.text.push_str("ours = 2\n");
        there.write().unwrap();
        assert_eq!(std::fs::read_to_string(&toml).unwrap(), "model = \"x\"\nours = 2\n");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_file_the_tool_changed_since_it_was_read_is_not_written_over() {
        let dir = folder();
        let file = dir.join("settings.json");
        std::fs::write(&file, r#"{"a":1}"#).unwrap();
        let mut ours = Foreign::<Value>::open(&file).unwrap();
        std::fs::write(&file, r#"{"a":1,"his":2}"#).unwrap();
        ours.value = json!({"a": 1, "ours": 3});
        assert!(ours.write().is_err());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), r#"{"a":1,"his":2}"#);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_file_another_airband_made_while_this_one_was_not_there_is_not_written_over() {
        let dir = folder();
        let file = dir.join("settings.json");
        let mut ours = Foreign::<Value>::open(&file).unwrap();
        crate::files::write_atomic(&file, r#"{"theirs":1}"#).unwrap();
        ours.value = json!({"ours": 1});
        assert!(ours.write().is_err());
        assert_eq!(crate::files::read_text(&file).unwrap().as_deref(), Some(r#"{"theirs":1}"#));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_second_airband_changing_the_same_file_waits_for_the_first_and_then_finds_it_changed() {
        let dir = folder();
        let file = dir.join("settings.json");
        crate::files::write_atomic(&file, r#"{"a":1}"#).unwrap();
        let mut second = Foreign::<Value>::open(&file).unwrap();
        // the first holds the file while it changes it
        let first = crate::files::hold(&file).unwrap();
        second.value = json!({"a": 2});
        let writing = std::thread::spawn(move || second.write());
        std::thread::sleep(std::time::Duration::from_millis(100));
        assert!(!writing.is_finished(), "the second waits while the first holds the file");
        crate::files::write_atomic(&file, r#"{"a":1,"first":true}"#).unwrap();
        drop(first);
        assert!(writing.join().unwrap().is_err());
        assert_eq!(crate::files::read_text(&file).unwrap().as_deref(), Some(r#"{"a":1,"first":true}"#));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
