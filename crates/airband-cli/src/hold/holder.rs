//! The holder itself: the program it keeps, the socket it listens on, and the two drivers (see `hold.rs`).
use super::{Answer, By, HeldSetting, Line, NotSet, NotStarted, State, Tell, ToHolder, version_of};
use airband_core::tools::LinesSettings;
use serde_json::Value;
use std::io::{BufRead, Read, Write};
use std::process::{ChildStdin, Stdio};
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

/// Why the holder could not read a line the tower told it, said by where and of what kind, never by the
/// parser's own words: those quote what was in the line, which can be his words, and this reason is logged.
fn unreadable(e: &serde_json::Error) -> String {
    format!("its holder could not read what it was told ({:?}, at column {})", e.classify(), e.column())
}

impl Answer {
    fn line(&self) -> String {
        Line::written(self.clone())
    }
}

fn resume_matches(tool: &str, expected: &str, identity: &airband_core::identity::AccountIdentity) -> bool {
    matches!(identity, airband_core::identity::AccountIdentity::Id { org: Some(_), .. })
        && crate::adapters::login_fingerprint(tool, identity).as_deref() == Some(expected)
}

pub(crate) enum Msg {
    Tell(Tell),
    /// A line the program printed (only passed on to a driver that reads them).
    Out(String),
    /// The program has ended.
    Gone,
    /// A file in a folder the driver watches has changed: where the agent's tool keeps a record the driver
    /// reads (`acp.rs`).
    Changed,
    /// Change one of the agent's settings, by id, to a value: the driver answers on the sender once its program
    /// has.
    Set(String, String, mpsc::Sender<Answer>),
}

/// What a driver is given.
pub(crate) struct Held {
    pub(crate) id: String,
    pub(crate) harness: String,
    pub(crate) login: Option<String>,
    pub(crate) cwd: String,
    pub(crate) rx: mpsc::Receiver<Msg>,
    /// Where something the driver itself watches says it has changed ([`Msg::Changed`]).
    pub(crate) tx: mpsc::Sender<Msg>,
    pub(crate) to_program: Arc<Mutex<Option<ChildStdin>>>,
    pub(crate) state: Arc<Mutex<State>>,
    /// The last of what the program printed as an error.
    pub(crate) errors: Arc<Mutex<String>>,
}

impl Held {
    pub(crate) fn write(&self, line: &str) {
        if let Some(to) = crate::lock::held(&self.to_program).as_mut() {
            writeln!(to, "{line}").and_then(|()| to.flush()).ok();
        }
    }
    pub(crate) fn close_input(&self) {
        *crate::lock::held(&self.to_program) = None;
    }
    pub(crate) fn ready(&self, session: Option<String>, offers: airband_core::tools::Offers) {
        *crate::lock::held(&self.state) = State::Ready { session, login: self.login.clone(), launch: None, offers, settings: Vec::new() };
    }
    /// Its settings as its program now says them.
    pub(crate) fn settings(&self, now: Vec<HeldSetting>) {
        if let State::Ready { settings, .. } = &mut *crate::lock::held(&self.state) {
            *settings = now;
        }
    }
    /// Its settings as they were last said.
    pub(crate) fn settings_now(&self) -> Vec<HeldSetting> {
        match &*crate::lock::held(&self.state) {
            State::Ready { settings, .. } => settings.clone(),
            _ => Vec::new(),
        }
    }
    /// Why it failed, with what the program itself had to say.
    pub(crate) fn why(&self, what: &str) -> String {
        let said = crate::lock::held(&self.errors).trim().to_string();
        if said.is_empty() { what.to_string() } else { format!("{what}: {said}") }
    }
}

/// The driver for a program that reads one message a line and reports by itself. Such a program gives no sign
/// of its own that it is ready (one that speaks the Agent Client Protocol does, and is waited for: `acp`), so it
/// is said to be there as soon as it runs with its input open, which is all that is known: what is written to
/// it waits in its input until it reads it. One that ends before it was given anything did not start, and why
/// is said in its own words.
fn lines(held: &Held, line: &str, stop: Option<&str>, settings: &LinesSettings, launch: Option<Box<super::ClaudeLaunch>>) -> Result<(), String> {
    *crate::lock::held(&held.state) = State::Ready { session: None, login: held.login.clone(), offers: Default::default(), settings: Vec::new(), launch };
    held.settings(settings.set.keys().chain(settings.reads.keys()).collect::<std::collections::BTreeSet<_>>().into_iter().map(|id| HeldSetting { id: id.clone(), now: None, choices: Vec::new() }).collect());
    let mut given = false;
    // changes written and not yet answered, by the id of the request
    let mut asked: Vec<(String, String, String, mpsc::Sender<Answer>)> = Vec::new();
    let mut made = 0usize;
    loop {
        match held.rx.recv() {
            // End owns this child. Leave the driver so end() can enforce its
            // grace period even if the tool ignores EOF.
            Ok(Msg::Tell(Tell::End)) => {
                held.close_input();
                return Ok(());
            }
            Ok(Msg::Tell(tell)) => {
                given = true;
                told(held, tell, line, stop);
            }
            Ok(Msg::Set(setting, value, reply)) => match settings.set.get(&setting) {
                None => {
                    reply.send(Answer::NotSet { why: NotSet::NoSuchSetting }).ok();
                }
                Some(template) => {
                    // its own id for each request: the answer is the one that carries it
                    let id = format!("airband-set-{made}");
                    made += 1;
                    held.write(&airband_core::template::filled(template, &[("id", &id), ("value", &Value::String(value.clone()).to_string())]));
                    asked.push((id, setting, value, reply));
                }
            },
            Ok(Msg::Out(out)) => {
                if held.harness == crate::adapters::tools::claude_code::HARNESS {
                    if crate::adapters::tools::claude_code::missing_target(&out, &held.id) {
                        // Keep only the classification. Never write provider output or credentials.
                        airband_io::files::write_private(&super::missing_resume(&held.id, std::process::id()), b"missing").ok();
                    }
                    crate::adapters::tools::claude_code::usage::record_passive_line(&out);
                }
                read_out(held, settings, &out, &mut asked);
            }
            Ok(Msg::Changed) => {}
            Ok(Msg::Gone) | Err(_) if !given => return Err(held.why("it ended before it was given anything")),
            Ok(Msg::Gone) | Err(_) => return Ok(()),
        }
    }
}
/// A line the program printed, read for what its row says to read: the answer to a change it was asked, or a
/// setting's value. Nothing else of it is kept.
fn read_out(held: &Held, settings: &LinesSettings, out: &str, asked: &mut Vec<(String, String, String, mpsc::Sender<Answer>)>) {
    if settings.is_empty() {
        return;
    }
    let Ok(v) = serde_json::from_str::<Value>(out) else { return };
    let at = |path: &[String]| path.iter().try_fold(&v, |v, k| v.get(k)).and_then(Value::as_str).map(String::from);
    let mut now = held.settings_now();
    let mut moved = false;
    if let Some(answer) = &settings.answer
        && let Some(id) = at(&answer.id)
        && let Some(i) = asked.iter().position(|a| a.0 == id)
    {
        let (_, setting, value, reply) = asked.remove(i);
        if at(&answer.ok).as_deref() == Some(answer.ok_is.as_str()) {
            if let Some(s) = now.iter_mut().find(|s| s.id == setting) {
                if let State::Ready { launch: Some(launch), .. } = &mut *crate::lock::held(&held.state) {
                    match setting.as_str() {
                        "mode" => launch.mode = Some(value.clone()),
                        "model" => launch.model = Some(value.clone()),
                        "effort" => launch.effort = Some(value.clone()),
                        _ => {}
                    }
                }
                s.now = Some(value);
                moved = true;
            }
            reply.send(Answer::Taken).ok();
        } else {
            reply.send(Answer::NotSet { why: NotSet::ToolRefused }).ok();
        }
    }
    for (id, read) in &settings.reads {
        let matches = read.when.iter().all(|(field, value)| v.get(field).and_then(Value::as_str) == Some(value.as_str()));
        if let (true, Some(value)) = (matches, at(&read.at))
            && let Some(s) = now.iter_mut().find(|s| s.id == *id)
            && s.now.as_ref() != Some(&value)
        {
            s.now = Some(value);
            moved = true;
        }
    }
    if moved {
        held.settings(now);
    }
}

/// The row's line for his words, his words and the receipt each put in once, as JSON strings: words of his that
/// read like a place (`{receipt}`) stay his words.
fn said_line(line: &str, text: &str, receipt: &str) -> String {
    airband_core::template::filled(line, &[("text", &Value::String(text.to_string()).to_string()), ("receipt", &Value::String(receipt.to_string()).to_string())])
}

fn told(held: &Held, tell: Tell, line: &str, stop: Option<&str>) {
    match tell {
        Tell::Say(text, receipt) => held.write(&said_line(line, &text, &receipt)),
        Tell::Stop | Tell::SendNow => {
            if let Some(stop) = stop {
                held.write(&airband_core::template::filled(stop, &[("id", &crate::config::random_hex(8))]));
            }
        }
        Tell::End => held.close_input(),
        // a change comes as `Msg::Set`, with somewhere to answer
        Tell::Set { .. } => {}
    }
}

impl By {
    fn read(word: &str) -> Option<By> {
        [By::Lines, By::Acp].into_iter().find(|by| by.word() == word)
    }
}

/// Run a coding tool's program held for the tower (`airband hold --sock … --by … -- program args`), driving it
/// as `--by` says until it ends.
pub(crate) fn run(args: &[String]) -> Result<(), String> {
    let read = crate::words("hold", args, &["--sock", "--cwd", "--id", "--harness", "--by", "--line", "--stop", "--session", "--mode", "--model", "--effort", "--settings", "--resume-account", "--saved-launch"], &["--menu"])?;
    let (named, argv) = (|flag: &str| read.flag(flag).map(String::from), &read.after);
    if let Some(word) = read.rest.first() {
        return Err(format!("airband hold does not take \"{word}\""));
    }
    // only what a session can be set to, printed: no socket, no agent
    let menu = read.is_on("menu");
    let sock = if menu { String::new() } else { named("sock").ok_or("airband hold needs --sock")? };
    let (program, rest) = argv.split_first().ok_or("airband hold needs a program after --")?;
    // which of the two drivers: the tower always says, and nothing is assumed when it does not
    let by = read.flag("by").ok_or("airband hold needs --by")?;
    let by = By::read(by).ok_or_else(|| format!("this version of airband does not drive a program by \"{by}\""))?;
    // a terminal closing, or the tower that started this going away, must not take the agent with it
    #[cfg(unix)]
    unsafe {
        libc::signal(libc::SIGHUP, libc::SIG_IGN);
        libc::signal(libc::SIGPIPE, libc::SIG_IGN);
    }
    // where it works, and who it is: the tower always says, and nothing is made up when it does not
    let cwd = named("cwd").ok_or("airband hold needs --cwd")?;
    let (id, harness) = (named("id").ok_or("airband hold needs --id")?, named("harness").ok_or("airband hold needs --harness")?);
    // all it needs is known before the program starts: one started and then given up on would be left running
    let settings: LinesSettings = match read.flag("settings") {
        Some(json) => serde_json::from_str(json).map_err(|e| format!("airband hold could not read --settings: {e}"))?,
        None => LinesSettings::default(),
    };
    let mut launch: Option<Box<super::ClaudeLaunch>> = read.flag("saved-launch")
        .map(serde_json::from_str).transpose().map_err(|_| "invalid saved launch")?;
    if launch.as_ref().is_some_and(|l| l.id != id || l.cwd != cwd || by != By::Lines || harness != crate::adapters::tools::claude_code::HARNESS) {
        return Err("the saved launch belongs to another chat".into());
    }
    let line = match by {
        By::Lines => Some(named("line").ok_or("airband hold --by lines needs --line")?),
        By::Acp => None,
    };
    // the socket is opened only once every argument has been read: one opened for a holder that then gives up
    // would sit there with nobody answering, and no state to say why
    let state = Arc::new(Mutex::new(State::Starting));
    let (tx, rx) = mpsc::channel::<Msg>();
    if !menu {
        listen(&sock, state.clone(), tx.clone())?;
    }
    // what the program starts goes with it: on Windows by a job this holder is in, which ends all of it when the
    // holder ends (on unix the holder leads a group of its own, ended at the end: `end_group`)
    #[cfg(windows)]
    crate::win::end_with_me()?;
    // When launching a pinned npm package via `npx -y pkg@ver`, run its already-cached bin directly via `node`
    // so we skip the extra `npx`/`cmd`/`node` wrapper chain (~160 MB RAM on Windows) once cached.
    let (launch_program, launch_args): (String, Vec<String>) = resolve_cached_npx(program, rest, &npx_cache_roots()).unwrap_or_else(|| (program.clone(), rest.to_vec()));
    let spawn_with = |prog: &str, args: &[String]| {
        let mut command = airband_io::child::command(prog);
        command.args(args).current_dir(&cwd).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        // A program whose holder reports for it stays quiet itself, hooks and all: two reports of the same thing
        // would be read to him twice.
        if by == By::Acp {
            command.env(crate::vars::INTERNAL, "1");
        crate::adapters::prepare_acp(&harness, &mut command);
        }
        command.spawn()
    };
    let errors = Arc::new(Mutex::new(String::new()));
    let login = crate::adapters::current_login(&harness);
    let spawned = if read.flag("resume-account").is_some_and(|expected| !resume_matches(&harness, expected, &crate::adapters::local_identity(&harness))) {
        Err(NotStarted::Told(super::CHECK_ACCOUNT.into()))
    } else {
        match spawn_with(&launch_program, &launch_args) {
            Err(_) if launch_program != *program => spawn_with(program, rest),
            result => result,
        }.map_err(|e| NotStarted::Failed(format!("{program} did not start: {e}")))
    };
    let outcome = match spawned {
        Err(why) => Err(why),
        Ok(mut child) => {
            if harness == crate::adapters::tools::claude_code::HARNESS {
                airband_io::files::remove(&super::missing_resume(&id, std::process::id())).ok();
            }
            if let Some(l) = &mut launch { l.child = child.id(); }
            pass_output(&mut child, tx.clone(), by == By::Acp || !settings.is_empty() || harness == crate::adapters::tools::claude_code::HARNESS);
            keep_errors(&mut child, errors.clone());
            let held = Held { id, harness, login, cwd, rx, tx, to_program: Arc::new(Mutex::new(child.stdin.take())), state: state.clone(), errors };
            // a line to write is what a program driven by lines has, and only that
            let done = match &line {
                Some(line) => lines(&held, line, read.flag("stop"), &settings, launch).map_err(NotStarted::Failed),
                None if menu => crate::acp::menu(&held).map_err(NotStarted::Failed),
                None => crate::acp::run(&held, named("session"), read.flag("mode"), crate::acp::Asked { model: named("model"), effort: named("effort") }, &child),
            };
            held.close_input();
            end(&mut child);
            done
        }
    };
    if menu {
        return outcome.map_err(|e| e.to_string());
    }
    if let Err(why) = &outcome {
        // it never became an agent: say why to whoever asks, for long enough that the tower has asked
        *crate::lock::held(&state) = match why {
            NotStarted::NoSuch(no) => State::NoSuch(no.clone()),
            other => State::Failed { why: other.to_string() },
        };
        std::thread::sleep(FAILED_SAID_FOR);
    }
    #[cfg(unix)]
    {
        airband_io::files::remove(std::path::Path::new(&sock)).ok();
        end_group();
    }
    outcome.map_err(|e| e.to_string())
}


/// Where npm caches packages fetched by `npx` on this system.
fn npx_cache_roots() -> Vec<std::path::PathBuf> {
    let mut roots = Vec::new();
    if let Some(cache) = std::env::var_os("npm_config_cache").filter(|v| !v.is_empty()) {
        roots.push(std::path::PathBuf::from(cache).join("_npx"));
    }
    #[cfg(windows)]
    {
        for var in ["LOCALAPPDATA", "APPDATA"] {
            if let Some(base) = std::env::var_os(var).filter(|v| !v.is_empty()) {
                roots.push(std::path::PathBuf::from(base).join("npm-cache").join("_npx"));
            }
        }
    }
    #[cfg(not(windows))]
    if let Some(home) = std::env::var_os("HOME").filter(|v| !v.is_empty()) {
        roots.push(std::path::PathBuf::from(home).join(".npm").join("_npx"));
    }
    roots
}

/// Split a pinned npm spec (`@scope/pkg@1.2.3` or `pkg@1.2.3`) into `(name, version)`.
fn split_pinned_npm_spec(spec: &str) -> Option<(&str, &str)> {
    if spec.is_empty() || spec.starts_with('-') {
        return None;
    }
    let at = spec.rfind('@')?;
    if at == 0 {
        return None;
    }
    let (name, version) = (&spec[..at], &spec[at + 1..]);
    if name.is_empty() || version.is_empty() || !version.bytes().next().is_some_and(|b| b.is_ascii_digit()) {
        return None;
    }
    Some((name, version))
}

#[derive(serde::Deserialize)]
struct NpmPackageJson {
    #[serde(default)]
    name: String,
    #[serde(default)]
    version: String,
    #[serde(default)]
    bin: Option<NpmBin>,
}

#[derive(serde::Deserialize)]
#[serde(untagged)]
enum NpmBin {
    One(String),
    Map(std::collections::BTreeMap<String, String>),
}

/// If `program` is `npx` launching a pinned `pkg@version` that is already present in npm's `_npx` cache, return
/// `("node", [cached_entry_js, extra_args...])` so the holder runs Node directly without `npx`/`cmd` wrappers.
fn resolve_cached_npx(program: &str, rest: &[String], roots: &[std::path::PathBuf]) -> Option<(String, Vec<String>)> {
    if !program.eq_ignore_ascii_case("npx") && !program.eq_ignore_ascii_case("npx.cmd") {
        return None;
    }
    let mut idx = 0usize;
    while let Some(arg) = rest.get(idx) {
        if matches!(arg.as_str(), "-y" | "--yes") {
            idx += 1;
        } else {
            break;
        }
    }
    let spec = rest.get(idx)?;
    let (pkg_name, pkg_version) = split_pinned_npm_spec(spec)?;
    let unscoped = pkg_name.rsplit('/').next().unwrap_or(pkg_name);
    let tail = &rest[idx + 1..];
    for root in roots {
        let Ok(dirs) = airband_io::files::entries(root) else { continue };
        for dir in dirs {
            let mut pkg_dir = dir.join("node_modules");
            for part in pkg_name.split('/') {
                pkg_dir.push(part);
            }
            let manifest = pkg_dir.join("package.json");
            let Ok(Some(bytes)) = airband_io::files::read_bytes(&manifest) else { continue };
            let Ok(pkg) = serde_json::from_slice::<NpmPackageJson>(&bytes) else { continue };
            if pkg.name != pkg_name || pkg.version != pkg_version {
                continue;
            }
            let rel = match pkg.bin {
                Some(NpmBin::One(p)) => p,
                Some(NpmBin::Map(map)) => map.get(unscoped).or_else(|| map.values().next())?.clone(),
                None => continue,
            };
            let mut entry = pkg_dir;
            let mut safe = true;
            for part in rel.split(['/', '\\']).filter(|p| !p.is_empty() && *p != ".") {
                if part == ".." {
                    safe = false;
                    break;
                }
                entry.push(part);
            }
            if safe && entry.is_file() {
                let mut args = Vec::with_capacity(1 + tail.len());
                args.push(entry.to_string_lossy().into_owned());
                args.extend_from_slice(tail);
                return Some(("node".to_string(), args));
            }
        }
    }
    None
}

/// The socket the tower talks to it through, open to this user only: asked how it stands, it says; told
/// something for the agent, it passes it on. One line a connection, and one line back.
fn listen(sock: &str, state: Arc<Mutex<State>>, tx: mpsc::Sender<Msg>) -> Result<(), String> {
    let mut listener = Listener::open(sock)?;
    std::thread::spawn(move || {
        loop {
            match listener.accept() {
                Ok(conn) => answer(conn, &state, &tx),
                // a connection that failed as it came is no reason to stop listening; one failing over and over
                // is not looked at in a tight loop
                Err(_) => std::thread::sleep(FAILED_ACCEPT_PAUSE),
            }
        }
    });
    Ok(())
}

/// The one line a connection says, answered.
fn answer(conn: impl Read + Write, state: &Mutex<State>, tx: &mpsc::Sender<Msg>) {
    let mut conn = std::io::BufReader::new(conn);
    let mut line = String::new();
    // the line ends at its line ending, or where the connection ends (a tower that closes its side after it)
    if conn.by_ref().take(MOST).read_line(&mut line).is_err() {
        return;
    }
    // a line in a version this holder does not read is not read further: what it says may be shaped otherwise
    if let Some(other) = Answer::other_version(&version_of(line.trim_end())) {
        return said(conn.get_mut(), &other.line());
    }
    // answered in the version it was asked in
    let asked_in = match version_of(line.trim_end()) {
        airband_core::schema::Said::Speaks(v) => v,
        _ => 1,
    };
    let tell = match serde_json::from_str::<Line<ToHolder>>(line.trim_end()).map(|l| l.said) {
        Ok(ToHolder::Status) => return said(conn.get_mut(), &Line::written_in(asked_in, crate::lock::held(state).clone())),
        Ok(ToHolder::Set { setting, value }) => {
            let (reply, answered) = mpsc::channel();
            let answer = match tx.send(Msg::Set(setting, value, reply)) {
                Ok(()) => answered.recv_timeout(SET_WAIT).unwrap_or(Answer::NotSet { why: NotSet::NotNow }),
                Err(_) => Answer::Refused { why: "it has ended".into() },
            };
            return said(conn.get_mut(), &Line::written_in(asked_in, answer));
        }
        Ok(ToHolder::Say { text, receipt }) => Tell::Say(text, receipt),
        Ok(ToHolder::Stop { send_now }) => if send_now { Tell::SendNow } else { Tell::Stop },
        Ok(ToHolder::End) => Tell::End,
        Err(e) => return said(conn.get_mut(), &Answer::Refused { why: unreadable(&e) }.line()),
    };
    // its program has gone and nothing reads this any more: not taken
    let answer = match tx.send(Msg::Tell(tell)) {
        Ok(()) => Answer::Taken,
        Err(_) => Answer::Refused { why: "it has ended".into() },
    };
    said(conn.get_mut(), &answer.line());
}
/// The answer, as one line.
fn said(conn: &mut impl Write, answer: &str) {
    writeln!(conn, "{answer}").and_then(|()| conn.flush()).ok();
}

/// How long a change of a setting is waited for: its program answers at once, or it is not taken now.
pub(crate) const SET_WAIT: Duration = Duration::from_secs(8);

/// The most one line to a holder may be: his words, however long, are well within it.
const MOST: u64 = 16 * 1024 * 1024;
/// A program that never became an agent says why for this long, so the tower, which asks every moment while it
/// starts one, has asked.
const FAILED_SAID_FOR: Duration = Duration::from_secs(15);
/// The pause after a connection that failed as it came, so one failing over and over is not looked at in a
/// tight loop.
const FAILED_ACCEPT_PAUSE: Duration = Duration::from_millis(100);
/// How much of the end of what the program writes as errors is kept: the last of it says why it failed.
const ERRORS_KEPT: usize = 600;
/// A program asked to finish is looked at this often, this many times (three seconds in all), before it is ended.
const ENDING_LOOKED_AT: Duration = Duration::from_millis(20);
const ENDING_LOOKS: u32 = 150;

/// Where the holder listens: a socket file of mode 600 on unix.
#[cfg(unix)]
struct Listener(std::os::unix::net::UnixListener);
#[cfg(unix)]
impl Listener {
    fn open(sock: &str) -> Result<Listener, String> {
        airband_io::files::remove(std::path::Path::new(sock)).ok();
        let listener = std::os::unix::net::UnixListener::bind(sock).map_err(|e| format!("cannot open {sock}: {e}"))?;
        // only he may talk to the agent: a socket others could reach is not opened at all
        airband_io::files::set_mode(std::path::Path::new(sock), 0o600).map_err(|e| format!("cannot make {sock} private: {e}"))?;
        Ok(Listener(listener))
    }
    fn accept(&mut self) -> std::io::Result<std::os::unix::net::UnixStream> {
        self.0.accept().map(|(conn, _)| conn)
    }
}
/// Where the holder listens: a named pipe only this account can open, on Windows.
#[cfg(windows)]
struct Listener(crate::win::PipeListener);
#[cfg(windows)]
impl Listener {
    fn open(sock: &str) -> Result<Listener, String> {
        crate::win::PipeListener::open(sock).map(Listener)
    }
    fn accept(&mut self) -> std::io::Result<std::fs::File> {
        self.0.accept()
    }
}

/// What the program writes, line by line, for a driver that reads it; and that it has ended.
fn pass_output(child: &mut std::process::Child, tx: mpsc::Sender<Msg>, wanted: bool) {
    if let Some(out) = child.stdout.take() {
        std::thread::spawn(move || {
            for line in std::io::BufReader::new(out).split(b'\n').map_while(Result::ok) {
                if wanted {
                    tx.send(Msg::Out(String::from_utf8_lossy(&line).into_owned())).ok();
                }
            }
            tx.send(Msg::Gone).ok();
        });
    }
}

/// The last of what the program writes as errors, which is what says why it failed.
fn keep_errors(child: &mut std::process::Child, errors: Arc<Mutex<String>>) {
    if let Some(err) = child.stderr.take() {
        std::thread::spawn(move || {
            for line in std::io::BufReader::new(err).lines().map_while(Result::ok) {
                let mut kept = crate::lock::held(&errors);
                kept.push_str(&line);
                kept.push('\n');
                // the last of it is what says why
                let over = kept.chars().count().saturating_sub(ERRORS_KEPT);
                if over > 0 {
                    *kept = kept.chars().skip(over).collect();
                }
            }
        });
    }
}

/// Asked to finish, it is given a moment to; then it is ended.
fn end(child: &mut std::process::Child) {
    for _ in 0..ENDING_LOOKS {
        if child.try_wait().is_ok_and(|ended| ended.is_some()) {
            break;
        }
        std::thread::sleep(ENDING_LOOKED_AT);
    }
    child.kill().ok();
    child.wait().ok();
}

/// Whatever the program started and left behind (a package runner's child, a server of the tool's own) goes
/// with it. The tower starts each holder as the leader of a group of its own; one that is not, is not
/// the keeper of the group it is in, and ends nothing but its own program.
#[cfg(unix)]
fn end_group() {
    unsafe {
        if libc::getpgrp() == libc::getpid() {
            libc::signal(libc::SIGTERM, libc::SIG_IGN);
            libc::kill(0, libc::SIGTERM);
        }
    }
}

#[cfg(test)]
mod by_tests {
    use super::*;

    #[test]
    fn a_holder_missing_an_argument_opens_no_socket() {
        let sock = std::env::temp_dir().join(format!("airband-hold-{}.sock", crate::config::random_hex(4)));
        let args: Vec<String> = ["--sock", sock.to_str().unwrap(), "--by", "lines", "--cwd", "/tmp", "--id", "a", "--harness", "t", "--", "true"].iter().map(|s| s.to_string()).collect();
        assert!(run(&args).unwrap_err().contains("--line"));
        assert!(!sock.exists(), "no socket is left behind");
    }

    #[test]
    fn the_holder_kind_is_read_back_as_the_row_named_it() {
        let lines = airband_core::tools::Held::Lines { fresh: Vec::new(), resume: Vec::new(), line: "{text}".into(), stop: None, settings: Default::default() };
        assert_eq!(By::read(By::of(&lines).word()), Some(By::Lines));
        assert_eq!(By::read("lines "), None);
    }

    #[test]
    fn a_line_the_holder_cannot_read_is_refused_without_quoting_it() {
        let e = serde_json::from_str::<ToHolder>(r#"{"line":"buy the blue umbrella"}"#).map(|_| ()).unwrap_err();
        assert!(e.to_string().contains("umbrella"), "the parser's own words quote the line");
        let why = unreadable(&e);
        assert!(!why.contains("umbrella") && why.contains("could not read"), "{why}");
    }
}

#[cfg(test)]
mod lines_tests {
    use super::*;

    fn held() -> (Held, mpsc::Sender<Msg>) {
        let (tx, rx) = mpsc::channel();
        let held = Held { id: "a".into(), login: None, harness: "some-tool".into(), cwd: "/x".into(), rx, tx: tx.clone(), to_program: Arc::new(Mutex::new(None)), state: Arc::new(Mutex::new(State::Starting)), errors: Arc::new(Mutex::new("not signed in\n".into())) };
        (held, tx)
    }

    #[test]
    fn a_resume_is_bound_to_the_login_and_organization_at_process_start() {
        use airband_core::identity::AccountIdentity;
        let who = |user: &str, org: &str| AccountIdentity::Id { id: user.into(), org: Some(org.into()) };
        let target = crate::adapters::login_fingerprint("tool", &who("a", "work")).unwrap();
        assert!(resume_matches("tool", &target, &who("a", "work")));
        assert!(!resume_matches("tool", &target, &who("a", "other")));
        assert!(!resume_matches("tool", &target, &who("b", "work")));
        assert!(!resume_matches("tool", &target, &AccountIdentity::None));
    }

    #[test]
    fn ending_a_line_driver_does_not_wait_for_the_child_to_exit() {
        let (held, tx) = held();
        tx.send(Msg::Tell(Tell::End)).unwrap();
        tx.send(Msg::Gone).unwrap();
        lines(&held, "", None, &Default::default(), None).unwrap();
        assert!(matches!(held.rx.try_recv(), Ok(Msg::Gone)));
    }

    #[test]
    fn an_end_while_opening_cancels_before_the_tool_finishes_loading() {
        let (held, tx) = held();
        tx.send(Msg::Tell(Tell::End)).unwrap();
        tx.send(Msg::Gone).unwrap();
        assert_eq!(crate::acp::menu(&held).unwrap_err(), "the start was cancelled");
    }

    #[test]
    fn a_program_driven_by_lines_is_there_once_it_runs_and_one_that_ends_before_it_was_given_anything_did_not_start() {
        let (h, tx) = held();
        tx.send(Msg::Gone).unwrap();
        // said to be there with no wait on a clock: what is known is that it runs and its input is open
        assert_eq!(lines(&h, "{text}", None, &LinesSettings::default(), None).unwrap_err(), "it ended before it was given anything: not signed in");
        assert!(matches!(*crate::lock::held(&h.state), State::Ready { .. }));
        let (h, tx) = held();
        tx.send(Msg::Tell(Tell::Say("hi".into(), "r1".into()))).unwrap();
        tx.send(Msg::Gone).unwrap();
        assert!(lines(&h, "{text}", None, &LinesSettings::default(), None).is_ok(), "one that took his words and then ended ended as an agent does");
    }
}

#[cfg(test)]
mod settings_tests {
    use super::*;

    /// A program driven by lines, held as the Claude Code row says, with what it prints given in order.
    fn claude_held() -> (Held, mpsc::Sender<Msg>, LinesSettings) {
        let row = airband_core::catalog::built().tools.iter().find(|t| t.id == "claude-code").unwrap().launchers.iter().find_map(|l| match &l.held {
            Some(airband_core::tools::Held::Lines { settings, .. }) if !settings.is_empty() => Some(settings.clone()),
            _ => None,
        });
        let (tx, rx) = mpsc::channel();
        let held = Held { id: "a".into(), login: None, harness: "claude-code".into(), cwd: "/x".into(), rx, tx: tx.clone(), to_program: Arc::new(Mutex::new(None)), state: Arc::new(Mutex::new(State::Starting)), errors: Arc::new(Mutex::new(String::new())) };
        (held, tx, row.expect("the held Claude Code launcher says how its settings change"))
    }

    #[test]
    fn a_change_is_taken_when_the_program_answers_its_request_by_id_and_values_are_read_from_its_own_fields() {
        let (h, tx, settings) = claude_held();
        let (yes, answered) = mpsc::channel();
        let (no, refused) = mpsc::channel();
        let (none, nothing) = mpsc::channel();
        // it says the mode it opens in, and the model
        tx.send(Msg::Out(r#"{"type":"system","subtype":"init","model":"claude-opus-5-5","permissionMode":"default","cwd":"/x"}"#.into())).unwrap();
        tx.send(Msg::Set("model".into(), "sonnet".into(), yes)).unwrap();
        // an answer to another request is not this one's
        tx.send(Msg::Out(r#"{"type":"control_response","response":{"subtype":"success","request_id":"someone-else"}}"#.into())).unwrap();
        tx.send(Msg::Out(r#"{"type":"control_response","response":{"subtype":"success","request_id":"airband-set-0"}}"#.into())).unwrap();
        tx.send(Msg::Set("mode".into(), "bypassPermissions".into(), no)).unwrap();
        tx.send(Msg::Out(r#"{"type":"control_response","response":{"subtype":"error","request_id":"airband-set-1","error":"not allowed"}}"#.into())).unwrap();
        tx.send(Msg::Set("colour".into(), "blue".into(), none)).unwrap();
        // a mode changed by the program itself is read from its status line
        tx.send(Msg::Out(r#"{"type":"system","subtype":"status","permissionMode":"plan"}"#.into())).unwrap();
        tx.send(Msg::Tell(Tell::Say("hi".into(), "r".into()))).unwrap();
        tx.send(Msg::Gone).unwrap();
        let launch = super::super::ClaudeLaunch { id: h.id.clone(), cwd: h.cwd.clone(), child: 42, mode: Some("default".into()), model: None, effort: None, deny: vec![] };
        lines(&h, "{text}", None, &settings, Some(Box::new(launch))).unwrap();
        let State::Ready { launch: Some(saved), .. } = crate::lock::held(&h.state).clone() else { panic!() };
        assert_eq!(saved.mode.as_deref(), Some("default"), "neither a refusal nor status output grants access");
        assert_eq!(saved.model.as_deref(), Some("sonnet"));
        assert_eq!(answered.try_recv().unwrap(), Answer::Taken);
        assert_eq!(refused.try_recv().unwrap(), Answer::NotSet { why: NotSet::ToolRefused });
        assert_eq!(nothing.try_recv().unwrap(), Answer::NotSet { why: NotSet::NoSuchSetting });
        let now: std::collections::BTreeMap<String, Option<String>> = h.settings_now().into_iter().map(|s| (s.id, s.now)).collect();
        assert_eq!(now["model"].as_deref(), Some("sonnet"));
        assert_eq!(now["mode"].as_deref(), Some("plan"));
        assert_eq!(now["effort"], None, "an effort it never said is not known");
    }
}

#[cfg(test)]
mod said_line_tests {
    #[test]
    fn his_words_go_into_the_line_once_and_are_never_read_again_as_a_place() {
        assert_eq!(super::said_line(r#"{"say":{text},"r":{receipt}}"#, "keep {receipt} as is", "r1"), r#"{"say":"keep {receipt} as is","r":"r1"}"#);
    }
}

#[cfg(test)]
mod version_tests {
    use super::*;
    use airband_core::schema::Older;

    /// One connection to a holder: what the tower says, and what the holder answers.
    struct Conn {
        said: std::io::Cursor<Vec<u8>>,
        answered: Vec<u8>,
    }
    impl Read for Conn {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            self.said.read(buf)
        }
    }
    impl Write for Conn {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.answered.write(buf)
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    /// What the holder answers `line`, and what it passed on to its program.
    fn asked(line: &str) -> (Value, Option<Msg>) {
        let (tx, rx) = mpsc::channel();
        let state = Mutex::new(State::Starting);
        let mut conn = Conn { said: std::io::Cursor::new(format!("{line}\n").into_bytes()), answered: Vec::new() };
        answer(&mut conn, &state, &tx);
        (serde_json::from_slice(&conn.answered).unwrap(), rx.try_recv().ok())
    }

    #[test]
    fn a_holder_answers_a_tower_from_before_versions_and_this_one_in_version_1() {
        // the tower before this one says no version
        let (answered, passed) = asked(r#"{"line":"say","text":"hi","receipt":"r1"}"#);
        assert_eq!((answered["schema"].as_str(), answered["answer"].as_str()), (Some("airband.hold/1"), Some("taken")));
        assert!(matches!(passed, Some(Msg::Tell(Tell::Say(..)))));
        let (answered, _) = asked(r#"{"line":"status"}"#);
        assert_eq!(answered["state"], "starting");
        // this one does
        let (answered, passed) = asked(&Tell::Stop.line());
        assert_eq!(answered["answer"], "taken");
        assert!(matches!(passed, Some(Msg::Tell(Tell::Stop))));
        let (_, passed) = asked(&Tell::SendNow.line());
        assert!(matches!(passed, Some(Msg::Tell(Tell::SendNow))));
        assert_eq!(asked(&super::super::status_line()).0["state"], "starting");
    }

    #[test]
    fn a_line_in_a_version_the_holder_does_not_read_is_answered_other_version_and_not_passed_on() {
        let (answered, passed) = asked(r#"{"schema":"airband.hold/3","line":"say","text":"hi","receipt":"r1"}"#);
        let answer: Answer = serde_json::from_value::<Line<Answer>>(answered).unwrap().said;
        assert_eq!(answer, Answer::OtherVersion { speaks: super::super::HOLD.range(), older: Older::Answerer });
        assert!(passed.is_none());
        assert_eq!(serde_json::from_value::<Line<Answer>>(asked(r#"{"schema":"another/1","line":"stop"}"#).0).unwrap().said, Answer::OtherVersion { speaks: super::super::HOLD.range(), older: Older::Asker });
    }

    #[test]
    fn a_change_of_setting_is_said_in_2_and_everything_else_still_in_1() {
        for line in [Tell::Say("hi".into(), "r1".into()).line(), Tell::Stop.line(), Tell::SendNow.line(), Tell::End.line(), super::super::status_line()] {
            assert_eq!(version_of(&line), airband_core::schema::Said::Speaks(1), "{line}");
        }
        let set = Tell::Set { setting: "mode".into(), value: "plan".into() }.line();
        assert_eq!(version_of(&set), airband_core::schema::Said::Speaks(2));
        // a status asked in 2 is answered in 2, with its settings
        let (answered, _) = asked(&super::super::status_line_with_settings());
        assert_eq!(answered["schema"], "airband.hold/2");
        // a change that its program does not answer in time is not taken now, and said so
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            if let Ok(Msg::Set(_, _, reply)) = rx.recv() {
                reply.send(Answer::NotSet { why: NotSet::NoSuchValue }).ok();
            }
        });
        let state = Mutex::new(State::Starting);
        let mut conn = Conn { said: std::io::Cursor::new(format!("{set}\n").into_bytes()), answered: Vec::new() };
        answer(&mut conn, &state, &tx);
        let back: Line<Answer> = serde_json::from_slice(&conn.answered).unwrap();
        assert_eq!(back.said, Answer::NotSet { why: NotSet::NoSuchValue });
    }

    #[test]
    fn a_holder_from_before_versions_reads_what_this_tower_says() {
        // the holder's protocol as it was before versions, which a holder the tower before this one started speaks
        #[derive(serde::Deserialize)]
        #[serde(tag = "line", rename_all = "kebab-case")]
        #[allow(dead_code, reason = "only read")]
        enum Before {
            Say { text: String, receipt: String },
            Stop,
            End,
            Status,
        }
        for line in [Tell::Say("hi".into(), "r1".into()).line(), Tell::Stop.line(), Tell::SendNow.line(), Tell::End.line(), super::super::status_line()] {
            assert!(serde_json::from_str::<Before>(&line).is_ok(), "{line}");
        }
        // and this holder's answers read as they were read before
        #[derive(serde::Deserialize)]
        #[serde(tag = "answer", rename_all = "kebab-case")]
        enum AnswerBefore {
            Taken,
        }
        assert!(matches!(serde_json::from_str::<AnswerBefore>(&Answer::Taken.line()), Ok(AnswerBefore::Taken)));
        #[derive(serde::Deserialize)]
        #[serde(tag = "state", rename_all = "kebab-case")]
        enum StateBefore {
            Starting,
        }
        assert!(matches!(serde_json::from_str::<StateBefore>(&Line::written(State::Starting)), Ok(StateBefore::Starting)));
    }

    #[test]
    fn a_cached_pinned_npx_package_resolves_directly_to_node_and_unpinned_falls_back() {
        let root = std::env::temp_dir().join(format!("airband-npx-test-{}", std::process::id()));
        let pkg = root.join("hash123").join("node_modules").join("@scope").join("tool-acp");
        let dist = pkg.join("dist");
        airband_io::files::make_folder(&dist).unwrap();
        let entry = dist.join("index.js");
        airband_io::files::write_atomic(&entry, b"console.log('ok');").unwrap();
        let manifest = br#"{"name":"@scope/tool-acp","version":"2.14.0","bin":{"tool-acp":"dist/index.js"}}"#;
        airband_io::files::write_atomic(&pkg.join("package.json"), manifest).unwrap();

        let args = vec!["-y".into(), "@scope/tool-acp@2.14.0".into(), "--flag".into()];
        let resolved = resolve_cached_npx("npx", &args, std::slice::from_ref(&root)).expect("resolves cached pinned spec");
        assert_eq!(resolved.0, "node");
        assert_eq!(resolved.1, vec![entry.to_string_lossy().into_owned(), "--flag".into()]);
        // Different version or unpinned spec falls back to npx
        assert!(resolve_cached_npx("npx", &["-y".into(), "@scope/tool-acp@2.15.0".into()], std::slice::from_ref(&root)).is_none());
        assert!(resolve_cached_npx("npx", &["-y".into(), "@scope/tool-acp@latest".into()], std::slice::from_ref(&root)).is_none());
        assert!(resolve_cached_npx("codex", &args, std::slice::from_ref(&root)).is_none());

        airband_io::files::remove_folder(&root).ok();
    }
}
