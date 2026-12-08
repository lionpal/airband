//! airband's MCP server (`airband mcp`) in each coding tool's own user-level settings, so its agents can send him
//! files and, while messages between computers are on, ask agents on his other computers (the server lists
//! those tools only then). Put there by `airband install` and as the tower starts, taken out by `airband
//! uninstall`. The same rules as hooks (`hooks.rs`): his file is
//! read before it is written and never written over when it cannot be read (`airband_io::foreign`), only an
//! entry carrying airband's mark is ever changed or taken out, and everything else in the file stays as it was.
//!
//! Where each tool keeps the list, and its shape, is the tool's row (`with.mcp_servers`, [`Form`]); the folder
//! the file is under is the tool's own code's to say (`Harness::mcp`), and nothing when the tool is not here.
#![expect(clippy::disallowed_macros, reason = "writes an entry in each tool's own settings shape")]
use super::hooks::OURS;
use airband_io::foreign::{Foreign, ForeignText};
use serde::Deserialize;
use serde_json::{Map, Value, json};
use std::path::{Path, PathBuf};

/// What airband's server is called in every tool's list.
pub(crate) const NAME: &str = "airband";
/// What the server's command is given after the program: the command, and the mark that says airband put it.
const ARGS: [&str; 2] = ["mcp", OURS];

/// How a tool's own settings list its MCP servers, as its row says (`with.mcp_servers`).
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Form {
    /// The settings file, under the folder the tool's code names.
    pub(crate) file: String,
    /// Its grammar.
    pub(crate) grammar: Grammar,
    /// The keys, from the top of the file, of the table that holds one entry per server by name.
    pub(crate) at: Vec<String>,
    /// How an entry names the program and its arguments.
    pub(crate) command: CommandShape,
    /// What else an entry carries, as the tool writes it (`"type": "stdio"`).
    #[serde(default)]
    pub(crate) with: Map<String, Value>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Grammar {
    Json,
    Toml,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum CommandShape {
    /// `"command": "<program>", "args": [...]`.
    Split,
    /// `"command": ["<program>", ...]`.
    Joined,
}

/// What putting airband's server in, or taking it out, came to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Done {
    Changed,
    AsItWas,
    /// An entry by airband's name is there that airband did not put there: his, so left alone.
    HisOwn,
}

/// One tool's settings file and the shape its list of servers takes there.
pub(crate) struct File {
    pub(crate) path: PathBuf,
    pub(crate) form: Form,
}

impl Form {
    /// Airband's entry for this program, as this tool writes one.
    fn entry(&self, exe: &Path) -> Value {
        let mut entry = self.with.clone();
        let program = exe.display().to_string();
        match self.command {
            CommandShape::Split => {
                entry.insert("command".into(), program.into());
                entry.insert("args".into(), json!(ARGS));
            }
            CommandShape::Joined => {
                entry.insert("command".into(), json!([program, ARGS[0], ARGS[1]]));
            }
        }
        Value::Object(entry)
    }
    /// Whether an entry carries airband's mark: its arguments are airband's, whatever program runs them.
    fn is_ours(&self, entry: &Value) -> bool {
        let args: Option<Vec<&str>> = match self.command {
            CommandShape::Split => entry.get("args").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_str).collect()),
            CommandShape::Joined => entry.get("command").and_then(Value::as_array).map(|a| a.iter().skip(1).filter_map(Value::as_str).collect()),
        };
        args.is_some_and(|a| a == ARGS)
    }
}

impl File {
    /// Put airband's server in, running `exe`, or bring one of airband's up to date.
    pub(crate) fn register(&self, exe: &Path) -> Result<Done, String> {
        match self.form.grammar {
            Grammar::Json => self.json(|form, file| put_json(form, file, Some(exe))),
            Grammar::Toml => self.toml(|form, doc| put_toml(form, doc, Some(exe))),
        }
    }
    /// The names of the servers listed there, but airband's own: what an agent of this tool can reach beyond its
    /// built-in tools. Only read, never written; nothing when the file is not there or does not read.
    pub(crate) fn names(&self) -> Vec<String> {
        let Ok(Some(text)) = airband_io::files::read_text(&self.path) else { return Vec::new() };
        let top: Value = match self.form.grammar {
            Grammar::Json => serde_json::from_str(&text).unwrap_or(Value::Null),
            Grammar::Toml => text.parse::<toml_edit::DocumentMut>().map(|d| toml_to_json(d.as_item())).unwrap_or(Value::Null),
        };
        let table = self.form.at.iter().try_fold(&top, |v, key| v.get(key));
        let mut names: Vec<String> = table.and_then(Value::as_object).map(|t| t.keys().filter(|k| k.as_str() != NAME).cloned().collect()).unwrap_or_default();
        names.sort();
        names
    }
    /// Take airband's server out, if airband put it there.
    pub(crate) fn unregister(&self) -> Result<Done, String> {
        if !self.path.is_file() {
            return Ok(Done::AsItWas);
        }
        match self.form.grammar {
            Grammar::Json => self.json(|form, file| put_json(form, file, None)),
            Grammar::Toml => self.toml(|form, doc| put_toml(form, doc, None)),
        }
    }
    fn json(&self, change: impl FnOnce(&Form, &mut Value) -> Result<Done, String>) -> Result<Done, String> {
        let mut kept = Foreign::<Value>::open(&self.path)?;
        if kept.value.is_null() {
            kept.value = json!({});
        }
        let done = change(&self.form, &mut kept.value).map_err(|e| format!("{e} in {}", self.path.display()))?;
        if done == Done::Changed {
            kept.write()?;
        }
        Ok(done)
    }
    fn toml(&self, change: impl FnOnce(&Form, &mut toml_edit::DocumentMut) -> Result<Done, String>) -> Result<Done, String> {
        let mut kept = ForeignText::open(&self.path)?;
        let mut doc: toml_edit::DocumentMut = kept.text.parse().map_err(|e| format!("{} is not valid TOML; fix it first ({e})", self.path.display()))?;
        let done = change(&self.form, &mut doc).map_err(|e| format!("{e} in {}", self.path.display()))?;
        if done == Done::Changed {
            kept.text = doc.to_string();
            kept.write()?;
        }
        Ok(done)
    }
}

/// Put airband's entry in a JSON settings file (`exe`), or take it out (nothing).
fn put_json(form: &Form, file: &mut Value, exe: Option<&Path>) -> Result<Done, String> {
    if form.at.is_empty() {
        return Err("the row names no table of servers".into());
    }
    // the table of servers: made on the way in, and on the way out only looked for
    let mut table = &mut *file;
    for key in &form.at {
        let here = table.as_object_mut().ok_or_else(|| format!("\"{key}\"'s parent is not an object"))?;
        if exe.is_none() && !here.contains_key(key) {
            return Ok(Done::AsItWas);
        }
        table = here.entry(key.clone()).or_insert_with(|| json!({}));
    }
    let servers = table.as_object_mut().ok_or_else(|| format!("\"{}\" is not an object", form.at.join(".")))?;
    let done = match (servers.get(NAME), exe) {
        (Some(there), _) if !form.is_ours(there) => return Ok(Done::HisOwn),
        (Some(there), Some(exe)) if *there == form.entry(exe) => Done::AsItWas,
        (_, Some(exe)) => {
            servers.insert(NAME.into(), form.entry(exe));
            Done::Changed
        }
        (Some(_), None) => {
            servers.shift_remove(NAME);
            Done::Changed
        }
        (None, None) => Done::AsItWas,
    };
    if exe.is_none() && done == Done::Changed {
        prune_empty_json(file, &form.at);
    }
    Ok(done)
}

/// Take out the tables on the row's path that taking airband's entry out left empty, deepest first: what the
/// way in made. A table with anything else in it stays.
fn prune_empty_json(file: &mut Value, at: &[String]) {
    let Some((first, rest)) = at.split_first() else { return };
    let Some(here) = file.as_object_mut() else { return };
    if let Some(next) = here.get_mut(first) {
        prune_empty_json(next, rest);
        if next.as_object().is_some_and(Map::is_empty) {
            here.shift_remove(first);
        }
    }
}

/// Put airband's entry in Codex's TOML (`exe`), or take it out (nothing), with every other line as it was.
fn put_toml(form: &Form, doc: &mut toml_edit::DocumentMut, exe: Option<&Path>) -> Result<Done, String> {
    use toml_edit::{Item, Table};
    let mut table: &mut dyn toml_edit::TableLike = doc.as_table_mut();
    for key in &form.at {
        if exe.is_none() && !table.contains_key(key) {
            return Ok(Done::AsItWas);
        }
        let item = table.entry(key).or_insert_with(|| {
            let mut t = Table::new();
            // only its entries get headers (`[mcp_servers.airband]`), as Codex writes it
            t.set_implicit(true);
            Item::Table(t)
        });
        table = item.as_table_like_mut().ok_or_else(|| format!("\"{key}\" is not a table"))?;
    }
    let there = table.get(NAME).map(toml_to_json);
    let done = match (there, exe) {
        (Some(there), _) if !form.is_ours(&there) => return Ok(Done::HisOwn),
        (Some(there), Some(exe)) if there == form.entry(exe) => Done::AsItWas,
        (_, Some(exe)) => {
            table.insert(NAME, Item::Table(json_to_toml_table(&form.entry(exe))));
            Done::Changed
        }
        (Some(_), None) => {
            table.remove(NAME);
            Done::Changed
        }
        (None, None) => Done::AsItWas,
    };
    if exe.is_none() && done == Done::Changed {
        prune_empty_toml(doc.as_table_mut(), &form.at);
    }
    Ok(done)
}

/// The TOML side of [`prune_empty_json`].
fn prune_empty_toml(table: &mut dyn toml_edit::TableLike, at: &[String]) {
    let Some((first, rest)) = at.split_first() else { return };
    let emptied = match table.get_mut(first).and_then(toml_edit::Item::as_table_like_mut) {
        Some(next) => {
            prune_empty_toml(next, rest);
            next.is_empty()
        }
        None => false,
    };
    if emptied {
        table.remove(first);
    }
}

/// An entry as JSON, to compare it with airband's: strings, arrays of strings and tables are all an entry of
/// airband's holds; anything else reads as nothing, so an entry with it is never taken for airband's.
fn toml_to_json(item: &toml_edit::Item) -> Value {
    fn value(v: &toml_edit::Value) -> Value {
        match v {
            toml_edit::Value::String(s) => Value::String(s.value().clone()),
            toml_edit::Value::Array(a) => Value::Array(a.iter().map(value).collect()),
            toml_edit::Value::InlineTable(t) => Value::Object(t.iter().map(|(k, v)| (k.to_string(), value(v))).collect()),
            toml_edit::Value::Boolean(b) => Value::Bool(*b.value()),
            toml_edit::Value::Integer(i) => json!(*i.value()),
            _ => Value::Null,
        }
    }
    match item {
        toml_edit::Item::Value(v) => value(v),
        toml_edit::Item::Table(t) => Value::Object(t.iter().map(|(k, v)| (k.to_string(), toml_to_json(v))).collect()),
        _ => Value::Null,
    }
}

/// Airband's entry as a TOML table.
fn json_to_toml_table(entry: &Value) -> toml_edit::Table {
    fn value(v: &Value) -> toml_edit::Value {
        match v {
            Value::String(s) => s.as_str().into(),
            Value::Bool(b) => (*b).into(),
            Value::Number(n) => n.as_i64().unwrap_or_default().into(),
            Value::Array(a) => toml_edit::Value::Array(a.iter().map(value).collect()),
            Value::Object(o) => toml_edit::Value::InlineTable(o.iter().map(|(k, v)| (k.as_str(), value(v))).collect()),
            Value::Null => "".into(),
        }
    }
    let mut t = toml_edit::Table::new();
    for (k, v) in entry.as_object().into_iter().flatten() {
        t.insert(k, toml_edit::Item::Value(value(v)));
    }
    t
}

/// Each coding tool here whose settings can list airband's server: its id and its file. A tool not on this
/// computer (its folder is not there), or whose row says nothing of its servers, has none.
pub(crate) fn files() -> Vec<(&'static str, File)> {
    super::HARNESSES.iter().filter_map(|h| Some((h.name, file_of(h.name, (h.mcp?)()?)?))).collect()
}

/// What each coding tool here can reach beyond its built-in tools, by the names of the MCP servers in its own
/// settings (never their commands, keys or anything else of them): for an agent working out what to hand off.
pub(crate) fn reach() -> Vec<(&'static str, Vec<String>)> {
    files().into_iter().map(|(tool, file)| (tool, file.names())).filter(|(_, names)| !names.is_empty()).collect()
}

/// A tool's file under `folder`, as its row says.
fn file_of(tool: &str, folder: PathBuf) -> Option<File> {
    let said = super::tool_row(tool)?.said(airband_core::catalog::ToolKey::McpServers)?;
    let form: Form = serde_json::from_value(said.clone()).ok()?;
    Some(File { path: folder.join(&form.file), form })
}

/// What setting every tool came to: a line for each tool it changed or could not, words for him naming the tool
/// and its file; and whether any file could not be read or written (then it is worth trying again).
pub(crate) struct Set {
    pub(crate) said: Vec<String>,
    pub(crate) failed: bool,
}

/// Put airband's server in every tool here (on), running `exe`, or take it out of each (off).
pub(crate) fn set_all(on: bool, exe: &Path) -> Set {
    set_in(on, exe, files())
}

fn set_in(on: bool, exe: &Path, files: Vec<(&'static str, File)>) -> Set {
    let (mut said, mut failed) = (Vec::new(), false);
    for (tool, file) in files {
        let called = super::called(tool).0;
        let done = if on { file.register(exe) } else { file.unregister() };
        match done {
            Ok(Done::Changed) if on => said.push(format!("{called}\u{2019}s agents can send files to your phone (set in {}).", file.path.display())),
            Ok(Done::Changed) => said.push(format!("{called}\u{2019}s agents no longer have airband\u{2019}s tools (taken out of {}).", file.path.display())),
            Ok(Done::AsItWas) => {}
            Ok(Done::HisOwn) => said.push(format!("{} already has an MCP server called \u{201c}{NAME}\u{201d} that airband did not put there, so it was left as it is.", file.path.display())),
            Err(why) => {
                failed = true;
                said.push(why);
            }
        }
    }
    Set { said, failed }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each tool's file in a throwaway folder, by the shape its own row gives.
    fn file(tool: &str, dir: &Path) -> File {
        file_of(tool, dir.to_path_buf()).unwrap_or_else(|| panic!("{tool}'s row says how it lists MCP servers"))
    }
    fn folder() -> PathBuf {
        let dir = std::env::temp_dir().join(format!("airband-mcp-{}", crate::config::random_hex(6)));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }
    const EXE: &str = "/x/bin/airband";

    /// What each tool can reach is read from its own list by name only, airband's own left out, in JSON and TOML
    /// alike; a file not there or not readable reaches nothing.
    #[test]
    fn what_a_tool_can_reach_is_the_names_in_its_own_list_but_airbands() {
        let dir = folder();
        let claude = file("claude-code", &dir);
        assert!(claude.names().is_empty(), "no file, nothing");
        std::fs::write(&claude.path, r#"{"mcpServers":{"linear":{"command":"npx","env":{"KEY":"s3cret"}},"github":{"type":"http"}}}"#).unwrap();
        claude.register(Path::new(EXE)).unwrap();
        assert_eq!(claude.names(), ["github", "linear"]);
        let codex = file("codex", &dir);
        if let Some(parent) = codex.path.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        std::fs::write(&codex.path, "model = \"x\"\n[mcp_servers.sentry]\ncommand = \"npx\"\n").unwrap();
        assert_eq!(codex.names(), ["sentry"]);
        std::fs::write(&claude.path, "{ not json").unwrap();
        assert!(claude.names().is_empty());
    }

    #[test]
    fn claude_code_gets_a_user_level_server_beside_everything_else_and_loses_exactly_that() {
        let dir = folder();
        let f = file("claude-code", &dir);
        assert_eq!(f.path, dir.join(".claude.json"));
        // as Claude Code writes it: two spaces, no line break at the end, and servers of his own
        let his = "{\n  \"numStartups\": 3,\n  \"mcpServers\": {\n    \"his\": {\n      \"type\": \"stdio\",\n      \"command\": \"npx\",\n      \"args\": [\n        \"his-server\"\n      ],\n      \"env\": {}\n    }\n  },\n  \"projects\": {}\n}";
        std::fs::write(&f.path, his).unwrap();
        assert_eq!(f.register(Path::new(EXE)).unwrap(), Done::Changed);
        assert_eq!(f.register(Path::new(EXE)).unwrap(), Done::AsItWas, "a second time changes nothing");
        let now: Value = serde_json::from_str(&std::fs::read_to_string(&f.path).unwrap()).unwrap();
        // the shape `claude mcp add --scope user` writes
        assert_eq!(now["mcpServers"]["airband"], json!({ "type": "stdio", "env": {}, "command": EXE, "args": ["mcp", OURS] }));
        assert_eq!((now["mcpServers"]["his"]["command"].as_str(), now["numStartups"].as_u64()), (Some("npx"), Some(3)));
        // a moved program is brought up to date in place
        assert_eq!(f.register(Path::new("/y/airband")).unwrap(), Done::Changed);
        assert_eq!(f.unregister().unwrap(), Done::Changed);
        assert_eq!(std::fs::read_to_string(&f.path).unwrap(), his, "taken out, the file is as it was");
        assert_eq!(f.unregister().unwrap(), Done::AsItWas);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_table_of_servers_made_on_the_way_in_goes_on_the_way_out() {
        let dir = folder();
        let f = file("claude-code", &dir);
        let his = "{\n  \"numStartups\": 3\n}\n";
        std::fs::write(&f.path, his).unwrap();
        f.register(Path::new(EXE)).unwrap();
        f.unregister().unwrap();
        assert_eq!(std::fs::read_to_string(&f.path).unwrap(), his);
        // no file: off makes none
        let g = file("claude-code", &dir.join("nowhere"));
        assert_eq!(g.unregister().unwrap(), Done::AsItWas);
        assert!(!g.path.exists());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn codex_gets_its_own_toml_table_with_his_comments_and_layout_kept() {
        let dir = folder();
        let f = file("codex", &dir);
        assert_eq!(f.path, dir.join("config.toml"));
        let his = "# his comment\nmodel = \"x\"   # trailing\n\n[profiles.a]\nmodel = \"y\"\n\n[mcp_servers.his]\ncommand = \"npx\"\nargs = [\"his-server\"]\n";
        std::fs::write(&f.path, his).unwrap();
        assert_eq!(f.register(Path::new(EXE)).unwrap(), Done::Changed);
        assert_eq!(f.register(Path::new(EXE)).unwrap(), Done::AsItWas);
        // as `codex mcp add airband -- <program> mcp` writes it, with airband's mark, and what its row adds: the
        // variable Codex passes on to it, which names the agent it runs for
        assert_eq!(std::fs::read_to_string(&f.path).unwrap(), format!("{his}\n[mcp_servers.airband]\nenv_vars = [\"AIRBAND_HELD_ID\"]\ncommand = \"{EXE}\"\nargs = [\"mcp\", \"{OURS}\"]\n"));
        // an entry of airband's from before that is written again with it
        std::fs::write(&f.path, format!("{his}\n[mcp_servers.airband]\ncommand = \"{EXE}\"\nargs = [\"mcp\", \"{OURS}\"]\n")).unwrap();
        assert_eq!(f.register(Path::new(EXE)).unwrap(), Done::Changed);
        assert!(std::fs::read_to_string(&f.path).unwrap().contains("env_vars = [\"AIRBAND_HELD_ID\"]"));
        assert_eq!(f.unregister().unwrap(), Done::Changed);
        assert_eq!(std::fs::read_to_string(&f.path).unwrap(), his);
        // in a file with no servers of his, the table it made goes with its entry
        let plain = "model = \"x\"\n";
        std::fs::write(&f.path, plain).unwrap();
        f.register(Path::new(EXE)).unwrap();
        assert!(std::fs::read_to_string(&f.path).unwrap().contains("[mcp_servers.airband]"));
        f.unregister().unwrap();
        assert_eq!(std::fs::read_to_string(&f.path).unwrap(), plain);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn opencode_gets_a_local_server_in_its_list_as_it_writes_one() {
        let dir = folder();
        let f = file("opencode", &dir);
        assert_eq!(f.path, dir.join("opencode.json"));
        let his = "{\n  \"$schema\": \"https://opencode.ai/config.json\",\n  \"model\": \"x\"\n}\n";
        std::fs::write(&f.path, his).unwrap();
        assert_eq!(f.register(Path::new(EXE)).unwrap(), Done::Changed);
        assert_eq!(f.register(Path::new(EXE)).unwrap(), Done::AsItWas);
        let now: Value = serde_json::from_str(&std::fs::read_to_string(&f.path).unwrap()).unwrap();
        // the shape `opencode mcp add --global airband -- <program> mcp` writes
        assert_eq!(now["mcp"]["servers"]["airband"], json!({ "type": "local", "command": [EXE, "mcp", OURS] }));
        assert_eq!(now["model"], "x");
        assert_eq!(f.unregister().unwrap(), Done::Changed);
        assert_eq!(std::fs::read_to_string(&f.path).unwrap(), his);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn antigravity_cli_gets_a_server_in_its_own_mcp_config_as_agy_mcp_add_writes_one() {
        let dir = folder();
        let f = file("antigravity-cli", &dir);
        assert_eq!(f.path, dir.join("config/mcp_config.json"));
        std::fs::create_dir_all(dir.join("config")).unwrap();
        // as `agy mcp add his npx his-server` (1.5.15) writes it: keys in order, two spaces, a line break at the end
        let his = "{\n  \"mcpServers\": {\n    \"his\": {\n      \"args\": [\n        \"his-server\"\n      ],\n      \"command\": \"npx\",\n      \"disabled\": false\n    }\n  }\n}\n";
        std::fs::write(&f.path, his).unwrap();
        assert_eq!(f.register(Path::new(EXE)).unwrap(), Done::Changed);
        assert_eq!(f.register(Path::new(EXE)).unwrap(), Done::AsItWas);
        let now: Value = serde_json::from_str(&std::fs::read_to_string(&f.path).unwrap()).unwrap();
        // the shape `agy mcp add airband -- <program> mcp --put-there-by-airband` writes
        assert_eq!(now["mcpServers"]["airband"], json!({ "command": EXE, "args": ["mcp", OURS], "disabled": false }));
        assert_eq!(now["mcpServers"]["his"]["command"], "npx");
        assert_eq!(f.unregister().unwrap(), Done::Changed);
        assert_eq!(std::fs::read_to_string(&f.path).unwrap(), his, "taken out, the file is as it was");
        // the file agy leaves before any server is added is empty: on makes the list, off takes it away again
        std::fs::write(&f.path, "").unwrap();
        assert_eq!(f.register(Path::new(EXE)).unwrap(), Done::Changed);
        assert_eq!(f.unregister().unwrap(), Done::Changed);
        let left: Value = serde_json::from_str(&std::fs::read_to_string(&f.path).unwrap()).unwrap();
        assert_eq!(left, json!({}));
        // one written by agy itself, with airband's mark, is taken as airband's: nothing to change
        std::fs::write(&f.path, format!("{{\n  \"mcpServers\": {{\n    \"airband\": {{\n      \"args\": [\n        \"mcp\",\n        \"{OURS}\"\n      ],\n      \"command\": \"{EXE}\",\n      \"disabled\": false\n    }}\n  }}\n}}\n")).unwrap();
        assert_eq!(f.register(Path::new(EXE)).unwrap(), Done::AsItWas);
        // agy reads comments and trailing commas in its file; a file with them is not read here, so never written
        let commented = "{\n  // his note\n  \"mcpServers\": {},\n}\n";
        std::fs::write(&f.path, commented).unwrap();
        assert!(f.register(Path::new(EXE)).is_err());
        assert!(f.unregister().is_err());
        assert_eq!(std::fs::read_to_string(&f.path).unwrap(), commented);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_server_of_his_called_airband_is_never_replaced_or_taken_out() {
        let dir = folder();
        for (tool, his) in [
            ("claude-code", "{\"mcpServers\":{\"airband\":{\"type\":\"stdio\",\"command\":\"his-own\",\"args\":[]}}}"),
            ("codex", "[mcp_servers.airband]\ncommand = \"his-own\"\n"),
            ("opencode", "{\"mcp\":{\"servers\":{\"airband\":{\"type\":\"local\",\"command\":[\"his-own\",\"mcp\"]}}}}"),
            ("antigravity-cli", "{\"mcpServers\":{\"airband\":{\"command\":\"his-own\",\"args\":[\"mcp\"],\"disabled\":false}}}"),
        ] {
            let f = file(tool, &dir);
            std::fs::create_dir_all(f.path.parent().unwrap()).unwrap();
            std::fs::write(&f.path, his).unwrap();
            assert_eq!(f.register(Path::new(EXE)).unwrap(), Done::HisOwn, "{tool}");
            assert_eq!(f.unregister().unwrap(), Done::HisOwn, "{tool}");
            assert_eq!(std::fs::read_to_string(&f.path).unwrap(), his, "{tool}");
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_file_that_cannot_be_read_is_never_written_over() {
        let dir = folder();
        for tool in ["claude-code", "codex", "opencode", "antigravity-cli"] {
            let f = file(tool, &dir);
            std::fs::create_dir_all(f.path.parent().unwrap()).unwrap();
            std::fs::write(&f.path, "{ his, half [").unwrap();
            assert!(f.register(Path::new(EXE)).is_err(), "{tool}");
            assert!(f.unregister().is_err(), "{tool}");
            assert_eq!(std::fs::read_to_string(&f.path).unwrap(), "{ his, half [");
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn on_and_off_for_every_tool_here_in_a_throwaway_home_and_a_tool_not_here_is_left_alone() {
        let home = folder();
        crate::config::tests_home::set(home.clone());
        // Claude Code and Codex are here; OpenCode is not
        std::fs::create_dir_all(home.join(".claude")).unwrap();
        std::fs::create_dir_all(home.join(".codex")).unwrap();
        std::fs::write(home.join(".claude.json"), "{\"numStartups\":1}").unwrap();
        let tools: Vec<&str> = files().iter().map(|(t, _)| *t).collect();
        assert_eq!(tools, ["claude-code", "codex"]);
        let set = set_all(true, Path::new(EXE));
        assert!(set.said.len() == 2 && !set.failed, "{:?}", set.said);
        assert!(set_all(true, Path::new(EXE)).said.is_empty(), "nothing more to say the second time");
        let claude: Value = serde_json::from_str(&std::fs::read_to_string(home.join(".claude.json")).unwrap()).unwrap();
        assert_eq!(claude["mcpServers"]["airband"]["command"], EXE);
        assert!(std::fs::read_to_string(home.join(".codex/config.toml")).unwrap().contains("[mcp_servers.airband]"));
        assert!(!home.join(".config/opencode/opencode.json").exists());
        set_all(false, Path::new(EXE));
        assert_eq!(std::fs::read_to_string(home.join(".claude.json")).unwrap(), "{\n  \"numStartups\": 1\n}");
        assert_eq!(std::fs::read_to_string(home.join(".codex/config.toml")).unwrap(), "");
        let _ = std::fs::remove_dir_all(home);
    }
}
