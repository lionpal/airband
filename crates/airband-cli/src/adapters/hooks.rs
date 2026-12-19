//! For a tool that reports through hooks of the common shape: a JSON file of the tool's own
//! in which each event has a list of commands, each run with the event as JSON on its standard input, and for
//! a permission request the decision read as JSON from its standard output. An adapter for such a tool says
//! where the file is and which events it wants ([`File`]); putting them there and taking them out is here.
#![expect(clippy::disallowed_macros, reason = "writes hook entries in each tool's own settings shape")]
use airband_core::agent::{Agent, AgentEvent, Event};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use airband_io::foreign::Foreign;

/// A field of an event as text: trimmed, and nothing when it is absent, not text, or empty.
pub(crate) fn text(v: &Value, key: &str) -> Option<String> {
    v[key].as_str().map(str::trim).filter(|t| !t.is_empty()).map(String::from)
}

/// What one of the events every tool of this kind sends alike is: a session starting and ending, his prompt
/// going in, a turn ending with what was said, a permission prompt about to be shown.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Common {
    Start,
    Prompt,
    Stop,
    End,
    Permission,
}

/// A tool's own events, as its adapter reads them: which, if any, is one every tool of this kind sends alike.
pub(crate) trait Kind: Copy + 'static {
    fn common(self) -> Option<Common>;
}

/// Which of the events a tool is asked to run its hook on a notification is, by the name the tool gave it
/// (`name`): one of those in its list, or nothing. Each event's name is written once, in that list.
pub(crate) fn which<K: Kind>(list: &[(K, On)], name: Option<&str>) -> Option<K> {
    let name = name?;
    list.iter().find(|(_, on)| on.event == name).map(|(kind, _)| *kind)
}

/// The name a notification of the common shape gives its event.
pub(crate) fn named(hook: &Value) -> Option<&str> {
    hook["hook_event_name"].as_str()
}

/// What the events every tool of this kind sends alike come to: a session starting and ending, his prompt
/// going in, a turn ending with what was said. Nothing for an event that is the tool's own to read. A tool
/// that names its turns says which turn ended (`turn_id`).
pub(crate) fn session_events<K: Kind>(list: &[(K, On)], hook: &Value) -> Option<Vec<Event>> {
    Some(match which(list, named(hook))?.common()? {
        Common::Start => vec![Event::Checkin],
        Common::Prompt => vec![Event::Working],
        Common::Stop => text(hook, "last_assistant_message").map(|said| Event::Said { text: said, kind: None, turn: text(hook, "turn_id") }).into_iter().collect(),
        Common::End => vec![Event::Signoff],
        Common::Permission => return None,
    })
}

/// Events as the tower takes them, each from this agent. None of them when the hook did not say who it is.
pub(crate) fn from_agent(agent: Option<Agent>, events: Vec<Event>) -> Vec<AgentEvent> {
    let Some(agent) = agent else { return Vec::new() };
    events.into_iter().map(|event| AgentEvent::new(agent.clone(), event).via(airband_core::agent::Via::Hook)).collect()
}

/// A tool's hook for a permission prompt: the tool it asks for, and what that tool is given. Nothing for any
/// other hook, and nothing for one that does not name its tool: no name is made up for it.
pub(crate) fn permission_hook<'a, K: Kind>(list: &[(K, On)], hook: &'a Value) -> Option<(&'a str, &'a Value)> {
    (which(list, named(hook))?.common()? == Common::Permission).then_some(())?;
    Some((hook["tool_name"].as_str()?, &hook["tool_input"]))
}

/// The mark on a hook airband put in a tool's settings: an argument the hook command passes over.
pub(crate) const OURS: &str = "--put-there-by-airband";

/// One event a tool is asked to run `airband hook <name>` on, by the name the tool gives it. A tool lists each
/// with what it is to its own reading (`[(K, On)]`), and that list is the one place the name is written.
pub(crate) struct On {
    pub(crate) event: &'static str,
    /// How long the tool waits for the hook, in seconds.
    pub(crate) timeout: u32,
    /// Only for the tools this names, in the tool's own pattern language, made from its row.
    pub(crate) only: Option<fn() -> String>,
}
/// How long, in seconds, a tool is asked to wait on a hook whose loss costs him something: the one that carries
/// what a turn said, why it failed, that it was stopped, or that the tool wants him at its keyboard. The hook is
/// done in well under a second, and gives the tower a second and a half before it keeps the event for later; on a
/// computer too busy to run it, a tool that waits five seconds ends it before it has said anything.
pub(crate) const NOT_TO_LOSE: u32 = 30;

pub(crate) const fn on(event: &'static str, timeout: u32) -> On {
    On { event, timeout, only: None }
}

/// How a tool's hooks file holds its hooks.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Shape {
    /// `{"hooks": {<event>: [{"matcher"?, "hooks": [<command>…]}…]}}`, everyone's hooks side by side in each
    /// event's list.
    Common,
    /// `{<name>: {<event>: [<command>…]}}`: each named entry a set of hooks of its own, ours under this name,
    /// an event's commands listed flat, or in a group with its `matcher` for an event that names tools.
    Named(&'static str),
}

/// What a tool runs a hook's command in.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Shell {
    /// Its usual shell, which runs a program named in double quotes: `sh` on a Mac and on Linux, `cmd.exe` or
    /// Git Bash on Windows.
    Own,
    /// None: the tool starts the program itself, with its arguments listed (`"args"`). For a tool whose usual
    /// shell on Windows is not always there (Claude Code falls back to PowerShell, which does not run a program
    /// named in quotes), and so that no shell is started for each hook.
    Direct,
}

/// The program in a hook's command line, as every shell its tool may run it in takes it. In double quotes on a Mac
/// and on Linux. On Windows a tool runs the line in cmd, Git Bash or PowerShell, whichever its session has (Codex
/// in a PowerShell terminal uses PowerShell), and PowerShell takes a quoted program as a string with stray words
/// after it, so every hook failed there before airband was started. All three take a path of letters, digits and
/// `/ : . _ -` as it is, so a path is written that way, with forward slashes; one with a space or another mark is
/// written by its short (8.3) name when it has one, and in double quotes, as before, when it has none.
fn program(exe: &Path, short: impl Fn(&Path) -> Option<std::path::PathBuf>) -> String {
    if !cfg!(windows) {
        return format!("\"{}\"", exe.display());
    }
    let plain = |p: &Path| {
        let line = p.display().to_string().replace('\\', "/");
        line.chars().all(|c| c.is_ascii_alphanumeric() || "/:._-~".contains(c)).then_some(line)
    };
    plain(exe).or_else(|| short(exe).as_deref().and_then(plain)).unwrap_or_else(|| format!("\"{}\"", exe.display()))
}

/// A path's short (8.3) name on Windows, when its volume keeps them.
#[cfg(windows)]
fn short_path(path: &Path) -> Option<std::path::PathBuf> {
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    let mut out = vec![0u16; 1024];
    // SAFETY: both buffers are ours and alive for the call, the first ends in a nul, and the second's length is given
    let n = unsafe { windows_sys::Win32::Storage::FileSystem::GetShortPathNameW(wide.as_ptr(), out.as_mut_ptr(), out.len() as u32) } as usize;
    (n > 0 && n < out.len()).then(|| std::ffi::OsString::from_wide(&out[..n]).into())
}
#[cfg(not(windows))]
fn short_path(_: &Path) -> Option<std::path::PathBuf> {
    None
}

/// A tool's hooks file, and what of ours goes in it.
pub(crate) struct File {
    /// The adapter's name: the hook is `airband hook <name>`.
    pub(crate) name: &'static str,
    pub(crate) path: PathBuf,
    pub(crate) events: Vec<&'static On>,
    pub(crate) shape: Shape,
    pub(crate) shell: Shell,
}

/// The events a tool's list asks for, for its hooks file.
pub(crate) fn wanted<K>(list: &'static [(K, On)]) -> Vec<&'static On> {
    list.iter().map(|(_, on)| on).collect()
}

impl File {
    /// The tool's file, to change: his, so one that cannot be read is never written over (`airband_io::foreign`).
    /// One that is not there is an empty object.
    fn open(&self) -> Result<Foreign<Value>, String> {
        let mut file = Foreign::<Value>::open(&self.path)?;
        if file.value.is_null() {
            file.value = json!({});
        }
        Ok(file)
    }
    /// The command a hook of ours runs: this program, as `hook <name>`, with the mark that says airband put it
    /// there. The mark is what knows it again, wherever the program is installed and whatever it is called.
    fn command(&self, exe: &Path) -> String {
        format!("{} {}", program(exe, short_path), self.args().join(" "))
    }
    fn args(&self) -> [&'static str; 3] {
        ["hook", self.name, OURS]
    }
    /// A hook of ours: one carrying our mark, after its program in the command or as its listed arguments.
    /// Every airband since 0.7.0 has written it; a hook from before it is not known again, and is taken out by
    /// hand. What ran it is not looked at, so one written for PowerShell (`& '<program>' hook …` with
    /// `"shell": "powershell"`) is ours too, and is replaced when ours are put in again.
    pub(super) fn is_ours(&self, hook: &Value) -> bool {
        hook["command"].as_str().is_some_and(|command| command.trim_end().ends_with(&format!(" {}", self.args().join(" "))))
            || hook["args"].as_array().is_some_and(|args| args.iter().map(Value::as_str).eq(self.args().map(Some)))
    }
    /// Take our hooks out, leaving everyone else's exactly as they were.
    pub(super) fn strip(&self, file: &mut Value) {
        if let Shape::Named(key) = self.shape {
            if file.get(key).is_some_and(|ours| self.all_ours(ours))
                && let Some(whole) = file.as_object_mut()
            {
                whole.remove(key);
            }
            return;
        }
        let Some(hooks) = file.get_mut("hooks").and_then(Value::as_object_mut) else { return };
        for groups in hooks.values_mut() {
            if let Some(list) = groups.as_array_mut() {
                for group in list.iter_mut() {
                    if let Some(inner) = group.get_mut("hooks").and_then(Value::as_array_mut) {
                        inner.retain(|h| !self.is_ours(h));
                    }
                }
                list.retain(|g| g["hooks"].as_array().is_none_or(|h| !h.is_empty()));
            }
        }
        hooks.retain(|_, groups| groups.as_array().is_none_or(|l| !l.is_empty()));
        if hooks.is_empty() {
            file.as_object_mut().unwrap().remove("hooks");
        }
    }
    /// An entry of a named file whose every command is one of ours: an entry someone else gave the same name
    /// is his, never ours to replace or take out.
    fn all_ours(&self, entry: &Value) -> bool {
        let Some(events) = entry.as_object() else { return false };
        let commands: Vec<&Value> = events.values().filter_map(Value::as_array).flatten().flat_map(|c| match c["hooks"].as_array() {
            Some(inner) => inner.iter().collect::<Vec<_>>(),
            None => vec![c],
        }).collect();
        !commands.is_empty() && commands.iter().all(|c| self.is_ours(c))
    }
    /// One command of ours, as a hooks file of this tool's holds it.
    fn ours(&self, exe: &Path, on: &On) -> Value {
        match self.shell {
            Shell::Own => json!({ "type": "command", "command": self.command(exe), "timeout": on.timeout }),
            Shell::Direct => json!({ "type": "command", "command": exe, "args": self.args(), "timeout": on.timeout }),
        }
    }
    /// Put our hooks in, replacing any from an earlier install and leaving everyone else's as they were.
    /// Returns whether the file changed: a tool that asks him to trust its hooks asks again only then.
    pub(crate) fn install(&self, exe: &Path) -> Result<bool, String> {
        let mut kept = self.open()?;
        let file = &mut kept.value;
        let before = file.clone();
        self.strip(file);
        let whole = file.as_object_mut().ok_or_else(|| format!("{} is not a JSON object", self.path.display()))?;
        if let Shape::Named(key) = self.shape {
            if whole.contains_key(key) {
                return Err(format!("{} already has hooks called \"{key}\" that airband did not put there", self.path.display()));
            }
            let events: serde_json::Map<String, Value> = self.events.iter().map(|on| {
                let command = self.ours(exe, on);
                let listed = match on.only {
                    Some(only) => json!([{ "matcher": only(), "hooks": [command] }]),
                    None => json!([command]),
                };
                (on.event.to_string(), listed)
            }).collect();
            whole.insert(key.to_string(), Value::Object(events));
            return if *file == before { Ok(false) } else { kept.write().map(|()| true) };
        }
        let hooks = whole.entry("hooks").or_insert_with(|| json!({})).as_object_mut().ok_or_else(|| format!("\"hooks\" in {} is not an object", self.path.display()))?;
        for on in &self.events {
            let command = self.ours(exe, on);
            let list = hooks.entry(on.event).or_insert_with(|| json!([])).as_array_mut().ok_or_else(|| format!("a hooks entry in {} is not a list", self.path.display()))?;
            let mut group = json!({ "hooks": [command] });
            if let Some(only) = on.only {
                group["matcher"] = only().into();
            }
            list.push(group);
        }
        if *file == before {
            return Ok(false);
        }
        kept.write().map(|()| true)
    }
    pub(crate) fn uninstall(&self) -> Result<(), String> {
        if !self.path.is_file() {
            return Ok(());
        }
        let mut kept = self.open()?;
        let before = kept.value.clone();
        self.strip(&mut kept.value);
        if kept.value == before { Ok(()) } else { kept.write() }
    }
}

/// His answer to a request, as a tool with hooks of this shape wants it printed. A refusal carries his reason.
/// `answered` is for a question of the agent's that he answered: the asking tool is not run (its own screen
/// would only ask again), and his answer goes back in its place.
/// `always`: he allowed it from now on, and these are the tool's own offers of that (`permission_suggestions`),
/// handed back as the rules it keeps.
pub(crate) fn decision(allow: bool, reason: &str, answered: bool, always: Option<&Value>) -> String {
    let decision = if answered {
        json!({ "behavior": "deny", "message": format!("The user answered this from the phone: {reason}\nTake that as the user's answer to the question and carry on. Do not ask it again.") })
    } else if let Some(kept) = always.filter(|k| allow && k.as_array().is_some_and(|a| !a.is_empty())) {
        json!({ "behavior": "allow", "updatedPermissions": kept })
    } else if allow {
        json!({ "behavior": "allow" })
    } else {
        json!({ "behavior": "deny", "message": super::leave::said_no(reason) })
    };
    json!({ "hookSpecificOutput": { "hookEventName": "PermissionRequest", "decision": decision } }).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read() -> String {
        "Read".into()
    }
    const EVENTS: &[On] = &[on("Stop", 5), On { event: "PostToolUse", timeout: 5, only: Some(read) }];
    fn file(dir: &Path) -> File {
        File { name: "some-tool", path: dir.join("settings.json"), events: EVENTS.iter().collect(), shape: Shape::Common, shell: Shell::Own }
    }

    /// A hook put there with one time allowed is put again with another: an install made before a limit was
    /// raised has the new one after `airband install`, and nothing is written when nothing differs.
    #[test]
    fn a_hook_whose_time_allowed_changed_is_put_again_with_the_new_one() {
        let dir = std::env::temp_dir().join(format!("airband-hooks-limit-{}", crate::config::random_hex(4)));
        std::fs::create_dir_all(&dir).unwrap();
        static NOW: &[On] = &[on("Stop", NOT_TO_LOSE)];
        let (was, now) = (file(&dir), File { events: NOW.iter().collect(), ..file(&dir) });
        let exe = Path::new("/x/airband");
        assert!(was.install(exe).unwrap());
        let limit = || serde_json::from_str::<Value>(&std::fs::read_to_string(&was.path).unwrap()).unwrap()["hooks"]["Stop"][0]["hooks"][0]["timeout"].as_u64();
        assert_eq!(limit(), Some(5));
        assert!(now.install(exe).unwrap());
        assert_eq!(limit(), Some(30));
        assert!(!now.install(exe).unwrap());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn strip_removes_only_ours() {
        let f = file(Path::new("/nowhere"));
        let mut s = json!({ "model": "x", "hooks": {
            "Stop": [
                { "hooks": [{ "type": "command", "command": "\"/opt/homebrew/opt/airband/bin/airband\" hook some-tool --put-there-by-airband" }] },
                { "hooks": [{ "type": "command", "command": "afplay ding.aiff" }] }
            ],
            // what this program wrote before hooks carried the mark: not known as ours by its shape, whatever it runs
            "SessionStart": [{ "hooks": [{ "type": "command", "command": "\"/x/.airband/bin/airband\" hook some-tool" }] }]
        }});
        f.strip(&mut s);
        assert_eq!(s, json!({ "model": "x", "hooks": {
            "Stop": [{ "hooks": [{ "type": "command", "command": "afplay ding.aiff" }] }],
            "SessionStart": [{ "hooks": [{ "type": "command", "command": "\"/x/.airband/bin/airband\" hook some-tool" }] }]
        } }));
        // a program that happens to take the same arguments is not ours, and neither is our hook for another tool
        let mut other = json!({ "hooks": { "Stop": [
            { "hooks": [{ "type": "command", "command": "\"/usr/local/bin/other-airband\" hook some-tool" }] },
            { "hooks": [{ "type": "command", "command": "\"/x/airband\" hook other-tool --put-there-by-airband" }] }
        ] } });
        f.strip(&mut other);
        assert_eq!(other["hooks"]["Stop"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn installing_twice_changes_nothing_the_second_time_and_keeps_his_own_hooks() {
        let dir = std::env::temp_dir().join(format!("airband-hooks-{}", crate::config::random_hex(6)));
        std::fs::create_dir_all(&dir).unwrap();
        let f = file(&dir);
        std::fs::write(&f.path, r#"{"model":"x","hooks":{"Stop":[{"hooks":[{"type":"command","command":"afplay ding.aiff"}]}]}}"#).unwrap();
        assert!(f.install(Path::new("/x/airband")).unwrap());
        assert!(!f.install(Path::new("/x/airband")).unwrap());
        let now: Value = serde_json::from_str(&std::fs::read_to_string(&f.path).unwrap()).unwrap();
        assert_eq!(now["hooks"]["Stop"].as_array().unwrap().len(), 2);
        assert_eq!(now["hooks"]["PostToolUse"][0]["matcher"], "Read");
        f.uninstall().unwrap();
        let after: Value = serde_json::from_str(&std::fs::read_to_string(&f.path).unwrap()).unwrap();
        assert_eq!(after, json!({ "model": "x", "hooks": { "Stop": [{ "hooks": [{ "type": "command", "command": "afplay ding.aiff" }] }] } }));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Codex in a PowerShell terminal ran `"C:\\…\\airband.exe" hook codex …` in PowerShell, which reads it as a string
    /// followed by stray words: every one of its hooks failed.
    #[test]
    fn a_hook_line_on_windows_names_its_program_so_cmd_powershell_and_git_bash_all_run_it() {
        let none = |_: &Path| None;
        if cfg!(windows) {
            assert_eq!(program(Path::new(r"C:\Users\jo\.airband\bin\airband.exe"), none), "C:/Users/jo/.airband/bin/airband.exe");
            let spaced = Path::new(r"C:\Users\Jo O'Neil\.airband\bin\airband.exe");
            assert_eq!(program(spaced, |_: &Path| Some(r"C:\Users\JOONEI~1\.airband\bin\airband.exe".into())), "C:/Users/JOONEI~1/.airband/bin/airband.exe");
            assert_eq!(program(spaced, none), r#""C:\Users\Jo O'Neil\.airband\bin\airband.exe""#, "no short name: quoted, as before");
        } else {
            assert_eq!(program(Path::new("/opt/homebrew/bin/airband"), none), r#""/opt/homebrew/bin/airband""#);
        }
        // and a line written either way is known again as ours
        let f = file(Path::new("/nowhere"));
        for line in ["C:/Users/jo/.airband/bin/airband.exe hook some-tool --put-there-by-airband", r#""C:\Users\jo\airband.exe" hook some-tool --put-there-by-airband"#] {
            assert!(f.is_ours(&json!({ "command": line })), "{line}");
        }
    }

    #[test]
    fn a_hook_started_with_no_shell_names_the_program_alone_and_its_arguments_apart_and_is_known_again_as_ours() {
        let f = File { shell: Shell::Direct, ..file(Path::new("/nowhere")) };
        // a space and a quote in the path are nothing to a program started with no shell
        let exe = Path::new(r"C:\Users\Jo O'Neil\.airband\bin\airband.exe");
        let hook = f.ours(exe, &EVENTS[0]);
        assert_eq!(hook, json!({ "type": "command", "command": r"C:\Users\Jo O'Neil\.airband\bin\airband.exe", "args": ["hook", "some-tool", "--put-there-by-airband"], "timeout": 5 }));
        assert!(f.is_ours(&hook));
        // the same arguments for another tool, or with more after them, are not ours
        assert!(!f.is_ours(&json!({ "command": "x.exe", "args": ["hook", "other-tool", "--put-there-by-airband"] })));
        assert!(!f.is_ours(&json!({ "command": "x.exe", "args": ["hook", "some-tool", "--put-there-by-airband", "more"] })));
    }

    #[test]
    fn a_program_whose_path_has_a_space_is_named_in_double_quotes_for_a_shell() {
        let f = file(Path::new("/nowhere"));
        let hook = f.ours(Path::new("C:/Program Files/airband/airband.exe"), &EVENTS[0]);
        assert_eq!(hook["command"], r#""C:/Program Files/airband/airband.exe" hook some-tool --put-there-by-airband"#);
        assert!(hook.get("args").is_none() && f.is_ours(&hook));
    }

    #[test]
    fn hooks_an_earlier_airband_wrote_for_powershell_or_a_shell_are_replaced_by_ones_with_no_shell() {
        let dir = std::env::temp_dir().join(format!("airband-hooks-{}", crate::config::random_hex(6)));
        std::fs::create_dir_all(&dir).unwrap();
        let f = File { shell: Shell::Direct, ..file(&dir) };
        let powershell = json!({ "type": "command", "command": r"& 'C:\Users\o''neil\.airband\bin\airband.exe' hook some-tool --put-there-by-airband", "timeout": 5, "shell": "powershell" });
        let shell = json!({ "type": "command", "command": r#""C:\Users\o'neil\.airband\bin\airband.exe" hook some-tool --put-there-by-airband"#, "timeout": 5 });
        let his = json!({ "type": "command", "command": "& 'C:\\tools\\ding.ps1'", "shell": "powershell" });
        std::fs::write(&f.path, json!({ "hooks": {
            "Stop": [{ "hooks": [powershell] }, { "hooks": [his.clone()] }],
            "PostToolUse": [{ "matcher": "Read", "hooks": [shell] }]
        } }).to_string()).unwrap();
        let exe = Path::new(r"C:\Users\o'neil\.airband\bin\airband.exe");
        assert!(f.install(exe).unwrap());
        assert!(!f.install(exe).unwrap());
        let now: Value = serde_json::from_str(&std::fs::read_to_string(&f.path).unwrap()).unwrap();
        let ours = |event: &str| now["hooks"][event].as_array().unwrap().iter().flat_map(|g| g["hooks"].as_array().unwrap()).filter(|h| f.is_ours(h)).cloned().collect::<Vec<_>>();
        assert_eq!(ours("Stop"), [f.ours(exe, &EVENTS[0])]);
        assert_eq!(ours("PostToolUse"), [f.ours(exe, &EVENTS[1])]);
        assert!(ours("Stop")[0].get("shell").is_none());
        // his own PowerShell hook stays, as it was
        assert_eq!(now["hooks"]["Stop"][0]["hooks"][0], his);
        f.uninstall().unwrap();
        let after: Value = serde_json::from_str(&std::fs::read_to_string(&f.path).unwrap()).unwrap();
        assert_eq!(after, json!({ "hooks": { "Stop": [{ "hooks": [his] }] } }));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_named_entry_of_ours_is_put_in_and_taken_out_and_one_of_his_by_that_name_is_never_touched() {
        let dir = std::env::temp_dir().join(format!("airband-hooks-{}", crate::config::random_hex(6)));
        std::fs::create_dir_all(&dir).unwrap();
        let f = File { name: "some-tool", path: dir.join("hooks.json"), events: EVENTS.iter().collect(), shape: Shape::Named("airband"), shell: Shell::Own };
        std::fs::write(&f.path, r#"{"lint":{"PostToolUse":[{"matcher":"run_command","hooks":[{"command":"./lint.sh"}]}]}}"#).unwrap();
        let exe = Path::new("/x/airband");
        assert!(f.install(exe).unwrap());
        assert!(!f.install(exe).unwrap());
        let now: Value = serde_json::from_str(&std::fs::read_to_string(&f.path).unwrap()).unwrap();
        assert_eq!(now["airband"]["Stop"][0]["command"], format!("{} hook some-tool --put-there-by-airband", program(exe, |_: &Path| None)));
        assert_eq!((now["airband"]["Stop"][0]["timeout"].as_u64(), now["airband"]["PostToolUse"][0]["matcher"].as_str()), (Some(5), Some("Read")));
        assert!(now["lint"].is_object());
        f.uninstall().unwrap();
        let after: Value = serde_json::from_str(&std::fs::read_to_string(&f.path).unwrap()).unwrap();
        assert_eq!(after, json!({ "lint": { "PostToolUse": [{ "matcher": "run_command", "hooks": [{ "command": "./lint.sh" }] }] } }));
        // his own entry that happens to have our name stays his: installing says so and changes nothing
        std::fs::write(&f.path, r#"{"airband":{"Stop":[{"command":"say done"}]}}"#).unwrap();
        assert!(f.install(exe).is_err());
        f.uninstall().unwrap();
        assert_eq!(std::fs::read_to_string(&f.path).unwrap(), r#"{"airband":{"Stop":[{"command":"say done"}]}}"#);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn his_answer_is_printed_as_the_tool_reads_it_and_a_no_carries_his_reason() {
        assert!(decision(false, "not now", false, None).contains("not now") && decision(true, "", false, None).contains("\"behavior\":\"allow\""));
    }

    #[test]
    fn an_event_is_known_only_by_a_name_in_the_tools_own_list() {
        #[derive(Clone, Copy, PartialEq, Eq, Debug)]
        enum Its {
            Begins,
            Asks,
            Own,
        }
        impl Kind for Its {
            fn common(self) -> Option<Common> {
                match self {
                    Its::Begins => Some(Common::Start),
                    Its::Asks => Some(Common::Permission),
                    Its::Own => None,
                }
            }
        }
        static LIST: &[(Its, On)] = &[(Its::Begins, on("Hello", 5)), (Its::Asks, on("MayI", 900)), (Its::Own, on("Tick", 5))];
        let hook = |name: &str| json!({ "hook_event_name": name, "tool_name": "Frob", "tool_input": { "a": 1 } });
        assert_eq!(session_events(LIST, &hook("Hello")), Some(vec![Event::Checkin]));
        // a name of another tool's, however common, is not one of this tool's
        assert_eq!(session_events(LIST, &hook("SessionStart")), None);
        assert_eq!(session_events(LIST, &hook("Tick")), None);
        assert_eq!(permission_hook(LIST, &hook("MayI")).map(|(t, _)| t), Some("Frob"));
        assert_eq!(permission_hook(LIST, &hook("PermissionRequest")), None);
        assert_eq!(wanted(LIST).iter().map(|on| on.event).collect::<Vec<_>>(), ["Hello", "MayI", "Tick"]);
    }

    // N41: a hooks file that is there and cannot be read is not taken as no file: installing says so and
    // leaves his file as it was.
    #[cfg(unix)]
    #[test]
    fn n41_a_hooks_file_that_cannot_be_read_is_never_written_over() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("airband-hooks-{}", crate::config::random_hex(6)));
        std::fs::create_dir_all(&dir).unwrap();
        let f = file(&dir);
        std::fs::write(&f.path, r#"{"model":"his own"}"#).unwrap();
        std::fs::set_permissions(&f.path, std::fs::Permissions::from_mode(0o000)).unwrap();
        let installed = f.install(Path::new("/x/airband"));
        std::fs::set_permissions(&f.path, std::fs::Permissions::from_mode(0o600)).unwrap();
        let now = std::fs::read_to_string(&f.path).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(installed.is_err(), "installing went ahead over a file it could not read");
        assert_eq!(now, r#"{"model":"his own"}"#);
    }
}
