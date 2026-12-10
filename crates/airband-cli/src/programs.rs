//! The programs the tower starts by name on this computer, and whether each can be found where the tower looks
//! for it: on its PATH, as the system finds a program to start (`execvp`), which is how every program the tower
//! starts by name is found (`airband_io::child::command`).
//!
//! The tower started at login has the PATH `airband install` wrote for it, and that PATH is his login shell's
//! (`login_path`): never the PATH of whatever ran `airband install`, which over ssh or from a script leaves out
//! the folders his own shell adds.
use crate::config::{self, Config};
use serde::{Deserialize, Serialize};
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};

/// What a program is run for.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum Use {
    /// A coding tool's agents, by the tool's id: its launchers start them, and its adapter runs its program.
    Tool { tool: String },
    /// Summaries: the command of the model he chose to read his agents' messages.
    Summaries,
}

impl Use {
    /// As he is told it.
    fn words(&self) -> String {
        match self {
            Use::Tool { tool } => Some(crate::adapters::called(tool).0).filter(|n| !n.is_empty()).unwrap_or_else(|| tool.clone()),
            Use::Summaries => "summaries".into(),
        }
    }
}

/// A program the tower is set up to run, by the name it is started by, and what it is run for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Program {
    pub(crate) program: String,
    pub(crate) uses: Vec<Use>,
}

impl Program {
    /// "<program> (for <tool> and summaries)".
    pub(crate) fn words(&self) -> String {
        let uses: Vec<String> = self.uses.iter().map(Use::words).collect();
        let uses = match uses.as_slice() {
            [] => String::new(),
            [one] => one.clone(),
            [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
        };
        format!("{} (for {uses})", self.program)
    }
}

/// Every program the tower is set up to run on this computer, each once:
/// - for each coding tool used here (its own folder is on this computer, as its row places it) and each tool
///   one of his own launchers starts: its row's program, which its adapter runs, and what its launchers start.
///   Of a tool's launchers, his usual one alone when it is one of them, as only that one is then ever picked
///   (`launch::which_launcher`); else each of them, as he may be asked to pick any.
/// - the command of the model that reads his agents' messages, when it is one that runs a program here.
pub(crate) fn needed(cfg: &Config) -> Vec<Program> {
    let built = airband_core::catalog::built();
    let built_in = |name: &str| built.tools.iter().any(|t| t.launchers.iter().any(|l| l.name == name));
    let mut tools: Vec<String> = built.tools.iter().filter(|t| used_here(t)).map(|t| t.id.clone()).collect();
    for (_, l) in cfg.launchers.iter().filter(|(name, _)| !built_in(name)) {
        if !tools.contains(&l.harness) {
            tools.push(l.harness.clone());
        }
    }
    let mut wanted: Vec<(String, Use)> = Vec::new();
    for tool in &tools {
        let by = Use::Tool { tool: tool.clone() };
        if let Some(row) = crate::adapters::tool_row(tool).map(|row| row.told(airband_core::catalog::ToolKey::Program)).filter(|p| !p.is_empty()) {
            wanted.push((row.to_string(), by.clone()));
        }
        let its: Vec<(&String, &config::Launcher)> = cfg.launchers.iter().filter(|(_, l)| l.harness == *tool).collect();
        let usual: Vec<&config::Launcher> = its.iter().filter(|(name, _)| cfg.launcher.as_ref().is_some_and(|u| u.as_str() == name.as_str())).map(|(_, l)| *l).collect();
        let picked = if usual.is_empty() { its.iter().map(|(_, l)| *l).collect() } else { usual };
        wanted.extend(picked.into_iter().filter_map(starts).map(|p| (p.to_string(), by.clone())));
    }
    if let Some(program) = crate::tower::judge::summary_program(&cfg.summarizer) {
        wanted.push((program, Use::Summaries));
    }
    let mut out: Vec<Program> = Vec::new();
    for (program, by) in wanted {
        match out.iter_mut().find(|p| p.program == program) {
            Some(p) if !p.uses.contains(&by) => p.uses.push(by),
            Some(_) => {}
            None => out.push(Program { program, uses: vec![by] }),
        }
    }
    out
}

/// Whether a reader can run on this computer as it is: the coding tool whose sign-in it uses (its offer's
/// `login`), when it uses one, is used here, and the program it starts by name, when it starts one, is found on
/// `path`. A reader that is a service is always here.
pub(crate) fn reader_here(reader: &config::Summarizer, path: &OsStr) -> bool {
    let Some((_, offer)) = reader.offer(airband_core::providers::Job::Summary) else { return false };
    let signed_in_here = offer.login.is_empty() || crate::adapters::tool_row(&offer.login).is_some_and(used_here);
    signed_in_here && crate::tower::judge::summary_program(reader).is_none_or(|program| found(&program, path).is_some())
}

/// The PATH a reader's program is looked for on: the one the tower starts programs with ([`own_path`]). A test
/// never looks on his: it gets the one it put in place (`tests_path::set`), else none.
pub(crate) fn reader_path() -> OsString {
    #[cfg(test)]
    return tests_path::get();
    #[cfg(not(test))]
    own_path()
}

#[cfg(test)]
pub(crate) mod tests_path {
    use std::ffi::OsString;
    thread_local!(static PATH: std::cell::RefCell<OsString> = const { std::cell::RefCell::new(OsString::new()) });
    /// Give this test thread a PATH of its own.
    pub(crate) fn set(path: OsString) {
        PATH.with(|p| *p.borrow_mut() = path);
    }
    pub(crate) fn get() -> OsString {
        PATH.with(|p| p.borrow().clone())
    }
}

/// A coding tool is used on this computer when the folder it keeps its own files in is here, as its row places
/// it: its home (moved or usual), and the folder in it its row names, when it names one.
fn used_here(tool: &airband_core::catalog::Tool) -> bool {
    let home = crate::adapters::tool_home(&tool.id);
    match tool.told(airband_core::catalog::ToolKey::State) {
        "" => home.is_dir(),
        state => home.join(state).is_dir(),
    }
}

/// The program a launcher starts: the one its Agent Client Protocol server is, or the first word of its command.
fn starts(l: &config::Launcher) -> Option<&str> {
    match &l.held {
        Some(config::Held::Acp { program, .. }) => program.first(),
        _ => l.argv.first(),
    }
    .map(String::as_str)
}

/// Whether a coding tool can be started on this computer by what is on `path`: its row's program, or a program
/// one of his launchers of it starts, is found there.
pub(crate) fn tool_found(cfg: &Config, tool: &str, path: &OsStr) -> bool {
    let row = crate::adapters::tool_row(tool).map(|row| row.told(airband_core::catalog::ToolKey::Program).to_string()).filter(|p| !p.is_empty());
    let launched = cfg.launchers.values().filter(|l| l.harness == tool).filter_map(starts).map(str::to_string);
    row.into_iter().chain(launched).any(|program| found(&program, path).is_some())
}

/// Of the programs the tower is set up to run, the ones `path` does not lead to.
pub(crate) fn unfound(cfg: &Config, path: &OsStr) -> Vec<Program> {
    needed(cfg).into_iter().filter(|p| found(&p.program, path).is_none()).collect()
}

/// Where the system finds `program` to start it, given this PATH: a name with a `/` in it is that file; any
/// other is looked for in each folder of the PATH in turn (an empty one is the current folder), and the first
/// file there that may be run is it. As `execvp` does.
#[cfg(unix)]
pub(crate) fn found(program: &str, path: &OsStr) -> Option<PathBuf> {
    let runs = |p: &Path| {
        let Ok(c) = std::ffi::CString::new(std::os::unix::ffi::OsStrExt::as_bytes(p.as_os_str())) else { return false };
        // SAFETY: the path ends in a nul, and access only reads it
        airband_io::files::metadata(p).is_ok_and(|m| m.is_file()) && unsafe { libc::access(c.as_ptr(), libc::X_OK) } == 0
    };
    if program.contains('/') {
        return Some(PathBuf::from(program)).filter(|p| runs(p));
    }
    if program.is_empty() {
        return None;
    }
    std::env::split_paths(path).map(|dir| if dir.as_os_str().is_empty() { PathBuf::from(".") } else { dir }).map(|dir| dir.join(program)).find(|p| runs(p))
}

/// The same on Windows: a name with a folder in it is that file; any other is looked for in each folder of the
/// PATH, as it is and with each ending the system runs (PATHEXT).
#[cfg(windows)]
pub(crate) fn found(program: &str, path: &OsStr) -> Option<PathBuf> {
    let endings: Vec<String> = std::env::var("PATHEXT").map(|e| e.split(';').filter(|x| !x.is_empty()).map(String::from).collect()).unwrap_or_default();
    // as it is named only when the name has an ending of its own: npm puts a shell script called just `name`
    // beside `name.cmd`, which Windows cannot run
    let tries = |p: PathBuf| p.extension().is_some().then(|| p.clone()).into_iter().chain(endings.iter().map(move |e| PathBuf::from(format!("{}{e}", p.display()))));
    if program.contains(['/', '\\']) {
        return tries(PathBuf::from(program)).find(|p| p.is_file());
    }
    std::env::split_paths(path).flat_map(|dir| tries(dir.join(program))).find(|p| p.is_file())
}

/// The PATH this process finds programs on: its own, or with none set, the one the system then uses. On Windows
/// the tower gives every program it starts the one the system has now (`airband_io::child::fresh_path`), so that
/// is the one it looks on.
pub(crate) fn own_path() -> OsString {
    #[cfg(windows)]
    if let Some(path) = airband_io::child::system_path() {
        return path;
    }
    std::env::var_os("PATH").unwrap_or_else(system_path)
}

/// The PATH the system gives a program that is given none (`_CS_PATH`), which a fresh login starts from.
#[cfg(unix)]
fn system_path() -> OsString {
    let mut buf = vec![0u8; 1024];
    // SAFETY: confstr writes at most the length it is given, and says how long the whole value is
    let len = unsafe { libc::confstr(libc::_CS_PATH, buf.as_mut_ptr().cast(), buf.len()) };
    buf.truncate(len.saturating_sub(1).min(buf.len()));
    std::os::unix::ffi::OsStringExt::from_vec(buf)
}
/// On Windows, the computer's folders and then this account's, as the registry has them now.
#[cfg(windows)]
fn system_path() -> OsString {
    airband_io::child::system_path().unwrap_or_default()
}

/// His login shell, as this computer's record of his account has it.
#[cfg_attr(not(unix), allow(dead_code))] // only a Mac's and a Linux computer's install sets the tower's PATH
#[cfg(unix)]
pub(crate) fn login_shell() -> Result<PathBuf, String> {
    // SAFETY: getpwuid returns this process's user's record or null, and it is read at once
    let shell = unsafe {
        let me = libc::getpwuid(libc::getuid());
        if me.is_null() || (*me).pw_shell.is_null() {
            return Err("airband could not find your login shell in this computer's record of your account.".into());
        }
        std::ffi::CStr::from_ptr((*me).pw_shell).to_bytes().to_vec()
    };
    let shell = PathBuf::from(<OsString as std::os::unix::ffi::OsStringExt>::from_vec(shell));
    if shell.as_os_str().is_empty() {
        return Err("Your account has no login shell set, so airband cannot learn your PATH.".into());
    }
    Ok(shell)
}

/// How long his shell has to start and say its PATH: some startup files take a few seconds.
#[cfg_attr(not(unix), allow(dead_code))] // only a Mac's and a Linux computer's install sets the tower's PATH
const SHELL_SAYS_WITHIN: std::time::Duration = std::time::Duration::from_secs(30);

/// The PATH his login shell sets up, as a new terminal of his has it: the shell started as a login shell and an
/// interactive one, so every startup file of his it reads is read (for zsh, .zprofile and .zshrc both), from
/// what a fresh login is given (his home and name, and the system's PATH), not from whatever runs this.
///
/// What his startup files print is no part of it: the PATH is printed between two markers made new for this
/// run, which no startup file can print, and each is printed in two parts, so a startup file that echoes the
/// commands it runs does not print it either. Standard input is empty and what goes to standard error is not read.
#[cfg_attr(not(unix), allow(dead_code))] // only a Mac's and a Linux computer's install sets the tower's PATH
#[cfg(unix)]
pub(crate) fn login_path(shell: &Path, home: &Path) -> Result<OsString, String> {
    use std::io::Read;
    let tag = config::random_hex(16);
    let (open, close) = (format!("airband-path-start-{tag}"), format!("airband-path-end-{tag}"));
    let script = format!("printf '%s%s%s%s%s' 'airband-path-start-' '{tag}' \"$PATH\" 'airband-path-end-' '{tag}'");
    let user = std::env::var_os("USER").or_else(|| std::env::var_os("LOGNAME"));
    let mut cmd = airband_io::child::command(shell);
    cmd.args(["-l", "-i", "-c", &script]).env_clear().env("HOME", home).env("SHELL", shell).env("PATH", system_path()).current_dir(home);
    if let Some(user) = user {
        cmd.env("USER", &user).env("LOGNAME", &user);
    }
    let shown = shell.display();
    let mut child = cmd
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|e| format!("airband could not start your login shell ({shown}) to learn your PATH: {e}"))?;
    let mut out = child.stdout.take().expect("its output was asked for");
    let (said, heard) = std::sync::mpsc::channel();
    // read until the closing marker, never to the end: something a startup file started in the background
    // can hold the output open after the shell has gone
    std::thread::spawn(move || {
        let mut got: Vec<u8> = Vec::new();
        let mut chunk = [0u8; 4096];
        loop {
            match out.read(&mut chunk) {
                Ok(0) | Err(_) => break,
                Ok(n) => got.extend_from_slice(&chunk[..n]),
            }
            if framed(&got, &open, &close).is_some() {
                break;
            }
        }
        said.send(framed(&got, &open, &close)).ok();
    });
    let path = heard.recv_timeout(SHELL_SAYS_WITHIN);
    // the shell is this process's own child: once it has said its PATH, or failed to in time, it is ended
    if !matches!(child.try_wait(), Ok(Some(_))) {
        child.kill().ok();
    }
    let status = child.wait().map_err(|e| e.to_string())?;
    match path {
        Ok(Some(path)) if !path.is_empty() => Ok(std::os::unix::ffi::OsStringExt::from_vec(path)),
        Ok(Some(_)) => Err(format!("Your login shell ({shown}) has no PATH set.")),
        Ok(None) => Err(format!("Your login shell ({shown}) stopped ({status}) before it said its PATH.")),
        Err(_) => Err(format!("Your login shell ({shown}) did not say its PATH within {} seconds.", SHELL_SAYS_WITHIN.as_secs())),
    }
}

/// What stands between the first `open` and the first `close` after it.
#[cfg_attr(not(unix), allow(dead_code))] // only a Mac's and a Linux computer's install sets the tower's PATH
fn framed(got: &[u8], open: &str, close: &str) -> Option<Vec<u8>> {
    let at = |hay: &[u8], needle: &[u8]| hay.windows(needle.len()).position(|w| w == needle);
    let start = at(got, open.as_bytes())? + open.len();
    let len = at(&got[start..], close.as_bytes())?;
    Some(got[start..start + len].to_vec())
}

/// What `airband install` says of the programs his login shell cannot find: each by name, and what it is for.
#[cfg_attr(not(unix), allow(dead_code))] // only a Mac's and a Linux computer's install sets the tower's PATH
pub(crate) fn missing(shell: &Path, unfound: &[Program]) -> String {
    let list: Vec<String> = unfound.iter().map(|p| format!("  {}", p.words())).collect();
    format!(
        "Your login shell ({}) cannot find:\n{}\nairband works without them. To use one, install it or add its folder to PATH in your shell's startup files, then run `airband install`.",
        shell.display(),
        list.join("\n")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn home(name: &str) -> PathBuf {
        let home = std::env::temp_dir().join(format!("airband-programs-{name}-{}-{}", std::process::id(), config::random_hex(4)));
        airband_io::files::make_folder(&home).unwrap();
        home
    }

    /// The launchers that come with airband, as the settings have them once read.
    #[cfg(unix)]
    fn built_launchers() -> std::collections::BTreeMap<String, config::Launcher> {
        airband_core::catalog::built().tools.iter().flat_map(|t| t.launchers.iter()).map(|l| (l.name.clone(), l.clone())).collect()
    }

    #[cfg(unix)]
    fn program(dir: &Path, name: &str) {
        airband_io::files::make_folder(dir).unwrap();
        let p = dir.join(name);
        airband_io::files::write_atomic(&p, "#!/bin/sh\n").unwrap();
        airband_io::files::set_mode(&p, 0o755).unwrap();
    }

    /// Startup files that print, echo what they run, and add to PATH in both the login file and the
    /// interactive one: the PATH comes back whole, with nothing they printed in it.
    #[cfg(target_os = "macos")]
    #[test]
    fn the_path_is_his_login_shells_whatever_its_startup_files_print() {
        let home = home("noisy");
        let zprofile = "echo 'Welcome back'\nprintf 'airband-path-start-0000'\nexport PATH=\"$HOME/from-zprofile:$PATH\"\n";
        let zshrc = "echo \"PATH is $PATH\"\nset -x\nexport PATH=\"$HOME/.local/bin:$PATH\"\necho done >&2\n";
        airband_io::files::write_atomic(&home.join(".zprofile"), zprofile).unwrap();
        airband_io::files::write_atomic(&home.join(".zshrc"), zshrc).unwrap();
        let path = login_path(Path::new("/bin/zsh"), &home).unwrap();
        let dirs: Vec<PathBuf> = std::env::split_paths(&path).collect();
        assert_eq!(dirs.first(), Some(&home.join(".local/bin")), "{path:?}");
        assert!(dirs.contains(&home.join("from-zprofile")), "{path:?}");
        assert!(dirs.contains(&PathBuf::from("/usr/bin")), "{path:?}");
        let text = path.to_string_lossy();
        for noise in ["Welcome", "PATH is", "airband-path", "done", "\n"] {
            assert!(!text.contains(noise), "{noise:?} in {text:?}");
        }
        airband_io::files::remove_folder(&home).ok();
    }

    /// What runs `airband install` does not give the PATH: a folder only it has is not in what comes back.
    #[cfg(target_os = "macos")]
    #[test]
    fn the_path_of_whatever_runs_install_is_not_used() {
        let home = home("caller");
        let path = login_path(Path::new("/bin/zsh"), &home).unwrap();
        let caller = std::env::var_os("PATH").unwrap_or_default();
        let only_caller: Vec<PathBuf> = std::env::split_paths(&caller).filter(|d| d.starts_with(std::env::temp_dir()) || d.ends_with("target/debug")).collect();
        assert!(std::env::split_paths(&path).all(|d| !only_caller.contains(&d)));
        airband_io::files::remove_folder(&home).ok();
    }

    #[cfg(unix)]
    fn which(name: &str) -> PathBuf {
        ["/usr/bin", "/bin"].iter().map(|d| Path::new(d).join(name)).find(|p| p.exists()).unwrap_or_else(|| panic!("no {name} here"))
    }

    #[cfg(unix)]
    #[test]
    fn a_shell_that_never_says_its_path_is_said() {
        let home = home("silent");
        // a program already on the computer: one written here can be held open by another test's starting of a
        // process, and Linux does not run what is open for writing
        let shell = which("false");
        let why = login_path(&shell, &home).unwrap_err();
        assert!(why.contains("stopped") && why.contains("before it said its PATH"), "{why}");
        airband_io::files::remove_folder(&home).ok();
    }

    #[test]
    fn the_path_is_what_stands_between_the_markers() {
        assert_eq!(framed(b"noise airband-path-start-ab/x:/yairband-path-end-ab more", "airband-path-start-ab", "airband-path-end-ab"), Some(b"/x:/y".to_vec()));
        assert_eq!(framed(b"airband-path-start-ab/x", "airband-path-start-ab", "airband-path-end-ab"), None);
        // a marker of another run is noise
        assert_eq!(framed(b"airband-path-start-cd/z airband-path-start-ab/xairband-path-end-ab", "airband-path-start-ab", "airband-path-end-ab"), Some(b"/x".to_vec()));
    }

    /// Found as the system finds a program to start: the first folder that has it as a file that may be run.
    #[cfg(unix)]
    #[test]
    fn a_program_is_found_as_the_system_finds_it() {
        let home = home("found");
        let (a, b) = (home.join("a"), home.join("b"));
        program(&b, "tool");
        airband_io::files::make_folder(&a).unwrap();
        // not one that may be run, and a folder of that name: neither is it
        airband_io::files::write_atomic(&a.join("tool"), "x").unwrap();
        airband_io::files::make_folder(&a.join("other")).unwrap();
        let path = std::env::join_paths([&a, &b]).unwrap();
        assert_eq!(found("tool", &path), Some(b.join("tool")));
        assert_eq!(found("other", &path), None);
        assert_eq!(found("tool", OsStr::new("/nowhere")), None);
        assert_eq!(found(&b.join("tool").display().to_string(), OsStr::new("")), Some(b.join("tool")));
        airband_io::files::remove_folder(&home).ok();
    }

    /// A coding tool used here whose program the PATH does not lead to is named; one not used here is not asked
    /// for; the summary command is named for summaries.
    #[cfg(unix)]
    #[test]
    fn install_names_each_program_the_path_does_not_have() {
        let home = home("refuse");
        config::tests_home::set(home.clone());
        // any tool whose row names its program
        let tool = airband_core::catalog::built().tools.iter().find(|t| !t.told(airband_core::catalog::ToolKey::Program).is_empty()).expect("a row that names its program");
        let program_of = tool.told(airband_core::catalog::ToolKey::Program);
        airband_io::files::make_folder(&crate::adapters::tool_home(&tool.id)).unwrap();
        let mut cfg: Config = serde_json::from_str("{}").unwrap();
        cfg.launchers = built_launchers();
        cfg.summarizer = crate::providers::Use::of("command", "own");
        cfg.summarizer.set.insert("argv".into(), serde_json::Value::from(vec!["my-reader", "--fast"]));
        let bin = home.join("bin");
        airband_io::files::make_folder(&bin).unwrap();
        let path = std::env::join_paths([&bin]).unwrap();
        let unfound = unfound(&cfg, &path);
        let names: Vec<&str> = unfound.iter().map(|p| p.program.as_str()).collect();
        assert!(names.contains(&program_of) && names.contains(&"my-reader"), "{names:?}");
        // no other tool's folder is here, so none of theirs is asked for
        for t in airband_core::catalog::built().tools.iter().filter(|t| t.id != tool.id) {
            assert!(unfound.iter().all(|p| p.uses.iter().all(|u| *u != Use::Tool { tool: t.id.clone() })), "{}", t.id);
        }
        let said = missing(Path::new("/bin/zsh"), &unfound);
        assert!(said.contains("works without them") && said.contains("/bin/zsh") && said.contains(&format!("{program_of} (for {})", crate::adapters::called(&tool.id).0)) && said.contains("my-reader (for summaries)"), "{said}");
        // with every one of them on the PATH, nothing is missing
        for p in &unfound {
            program(&bin, &p.program);
        }
        assert_eq!(super::unfound(&cfg, &path), Vec::new());
        airband_io::files::remove_folder(&home).ok();
    }

    /// His usual launcher, when it is one of a tool's, is the only one of that tool's whose program is needed.
    #[cfg(unix)]
    #[test]
    fn only_his_usual_launcher_of_a_tool_is_needed() {
        let home = home("usual");
        config::tests_home::set(home.clone());
        // any tool with a launcher it holds and others beside it
        let tool = airband_core::catalog::built().tools.iter().find(|t| t.launchers.len() > 1 && t.launchers.iter().any(|l| l.held.is_some())).expect("a row with a held launcher and others");
        airband_io::files::make_folder(&crate::adapters::tool_home(&tool.id)).unwrap();
        let mut cfg: Config = serde_json::from_str("{}").unwrap();
        cfg.launchers = built_launchers();
        let all: Vec<String> = needed(&cfg).into_iter().map(|p| p.program).collect();
        let (name, held) = tool.launchers.iter().find(|l| l.held.is_some()).map(|l| (l.name.clone(), l.clone())).unwrap();
        cfg.launcher = Some(airband_core::ids::LauncherId::new(name.as_str()));
        let usual: Vec<String> = needed(&cfg).into_iter().map(|p| p.program).collect();
        let others: Vec<&str> = tool.launchers.iter().filter(|l| l.name != name).filter_map(starts).filter(|p| Some(*p) != starts(&held) && *p != tool.told(airband_core::catalog::ToolKey::Program)).collect();
        for other in &others {
            assert!(all.iter().any(|p| p == other) && !usual.iter().any(|p| p == other), "{other}");
        }
        airband_io::files::remove_folder(&home).ok();
    }

    /// A program of this name in `dir` that the system runs, as the coding tool's installer leaves it: on
    /// Windows a `.cmd` shim, as npm makes, found by its ending (PATHEXT); elsewhere a file that may be run.
    fn installed(dir: &Path, name: &str) {
        airband_io::files::make_folder(dir).unwrap();
        #[cfg(windows)]
        airband_io::files::write_atomic(&dir.join(format!("{name}.cmd")), "@echo off\r\n").unwrap();
        #[cfg(not(windows))]
        {
            let p = dir.join(name);
            airband_io::files::write_atomic(&p, "#!/bin/sh\n").unwrap();
            airband_io::files::set_mode(&p, 0o755).unwrap();
        }
    }

    /// The settings as read from a file with this text.
    fn read(home: &Path, text: &str) -> config::Config {
        let file = home.join("config.json");
        airband_io::files::write_atomic(&file, text).unwrap();
        config::read_from(&file).unwrap().unwrap()
    }

    /// Until he has chosen what reads, every kind of computer with Claude Code on it reads with Claude Haiku
    /// through it, as the Macs whose settings were written while that was the default do; his own choice,
    /// "none" included, is never taken from him.
    #[test]
    fn until_he_chooses_claude_haiku_reads_where_claude_code_is_here() {
        let home = home("usual-reader");
        config::tests_home::set(home.clone());
        crate::adapters::test_env::clear();
        let bin = home.join("bin");
        let usual = config::usual_reader();
        let tool = usual.offer(airband_core::providers::Job::Summary).map(|(_, o)| o.login.clone()).expect("the usual reader is a row of this build");
        let program = crate::tower::judge::summary_program(&usual).expect("the usual reader runs a program");
        // the catalogue still has it: Claude Code's sign-in, its own program
        assert_eq!((tool.as_str(), (usual.kind.as_str(), usual.offer.as_str())), ("claude-code", ("claude", "haiku")));
        tests_path::set(std::env::join_paths([&bin]).unwrap());

        // not here: nothing reads, as before
        assert!(read(&home, "{}").summarizer.is_none(), "no Claude Code at all");
        installed(&bin, &program);
        assert!(read(&home, "{}").summarizer.is_none(), "its program, and never signed in on this computer");
        airband_io::files::remove_folder(&bin).unwrap();
        airband_io::files::make_folder(&crate::adapters::tool_home(&tool)).unwrap();
        assert!(read(&home, "{}").summarizer.is_none(), "signed in once, and its program is not on the PATH");

        // here: Claude Haiku reads, with no settings at all, and with what the Windows tower wrote before (an
        // empty provider, which no choice of his ever was)
        installed(&bin, &program);
        assert!(reader_here(&usual, &reader_path()));
        for never in ["{}", r#"{"summarizer":{"kind":""}}"#] {
            let cfg = read(&home, never);
            assert_eq!(cfg.summarizer, usual, "{never}");
            assert!(needed(&cfg).iter().any(|p| p.program == program && p.uses.contains(&Use::Summaries)), "install looks for its program");
        }

        // his "none" stays none, and is written as his
        let mut cfg = read(&home, "{}");
        cfg.choose_reader(config::Summarizer::default());
        let (doc, _) = config::secret::seal(&cfg).unwrap();
        assert_eq!((doc["summaries_off"].clone(), doc["summarizer"]["kind"].clone()), (serde_json::json!(true), serde_json::json!("")));
        let cfg = read(&home, &serde_json::json!({ "summarizer": doc["summarizer"], "summaries_off": doc["summaries_off"] }).to_string());
        assert!(cfg.summarizer.is_none() && cfg.reader_choice() == config::ReaderChoice::Nothing);
        // the end-to-end suites' way of saying none, a provider this build lacks, is a choice too
        assert!(read(&home, r#"{"summarizer":{"kind":"none"}}"#).summarizer.is_none());

        // any other choice of his is kept, and choosing one again takes back his "none"
        let other = read(&home, r#"{"summarizer":{"kind":"command","offer":"own","argv":["my-reader"]},"summaries_off":true}"#);
        assert_eq!((other.summarizer.kind.as_str(), other.summarizer.offer.as_str(), other.reader_choice()), ("command", "own", config::ReaderChoice::Provider));
        let mut cfg = read(&home, r#"{"summarizer":{"kind":""},"summaries_off":true}"#);
        cfg.choose_reader(config::Summarizer::of("command", "own"));
        assert!(!cfg.summaries_off && config::secret::seal(&cfg).unwrap().0.get("summaries_off").is_none());
        // a choice of the usual one is his too: it stays when Claude Code goes
        cfg.choose_reader(usual.clone());
        airband_io::files::remove_folder(&bin).unwrap();
        let (doc, _) = config::secret::seal(&cfg).unwrap();
        assert_eq!(read(&home, &serde_json::json!({ "summarizer": doc["summarizer"] }).to_string()).summarizer, usual);
        tests_path::set(OsString::new());
        airband_io::files::remove_folder(&home).ok();
    }
}
