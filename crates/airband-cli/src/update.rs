//! The tower updating itself, and `airband update`. The rules of whether to (`airband_core::update`) are core's;
//! here is what touches the disk and the network: `latest.json` read, the release's signed list checked with the
//! key built in, the file checked against it, the new binary tried, put in place with the one before kept beside
//! it, and the tower started again. A watcher, the binary before it run apart from the tower, sees that the new one
//! comes up and answers, and if it does not in time, puts the one before back, starts that, and keeps the version
//! as one never to try again (docs/compatibility.md).
//!
//! The tower is started again by exiting with [`RESTART`]: the service the installer set up (launchd's KeepAlive,
//! systemd's Restart=always, `airbandw` on Windows, which starts it again after any exit but a clean one) starts it
//! again from the same path, which now holds the new binary. The installer's own way, stopping the service and
//! starting it, is not one a service can do to itself: it would be ended part way through.
use airband_core::release;
use airband_core::update::{self as rules, Decision, Latest, State, Trying};
use std::path::{Path, PathBuf};
use std::time::Duration;

pub(crate) mod guard;

/// Where releases are published.
pub(crate) const SITE: &str = "https://airband.dev/releases";
/// What the tower exits with to be started again from the binary now in its place: not 0, which `airbandw` takes
/// as stopped on purpose.
pub(crate) const RESTART: i32 = 75;
/// How long the new version has to come up and answer before the one before it is put back.
pub(crate) const WATCH_FOR: Duration = Duration::from_secs(3 * 60);
/// How much longer a new version that has started, and is still running, has to answer: a tower with many agents
/// on a busy computer takes minutes to come up, and one put back while it was still starting was left running
/// beside the old binary, marked bad.
pub(crate) const STARTING_FOR: Duration = Duration::from_secs(7 * 60);

/// The system this build is for, as a release names its files.
#[cfg(all(target_arch = "aarch64", target_os = "macos"))]
const TARGET: &str = "aarch64-apple-darwin";
#[cfg(all(not(target_arch = "aarch64"), target_os = "macos"))]
const TARGET: &str = "x86_64-apple-darwin";
#[cfg(all(target_arch = "aarch64", windows))]
const TARGET: &str = "aarch64-pc-windows-msvc";
#[cfg(all(not(target_arch = "aarch64"), windows))]
const TARGET: &str = "x86_64-pc-windows-msvc";
#[cfg(all(target_arch = "aarch64", not(any(target_os = "macos", windows))))]
const TARGET: &str = "aarch64-unknown-linux-gnu";
#[cfg(all(not(target_arch = "aarch64"), not(any(target_os = "macos", windows))))]
const TARGET: &str = "x86_64-unknown-linux-gnu";

/// The tower's binary, and on Windows the program that starts it with no window, as each is named in `bin`.
fn programs() -> &'static [&'static str] {
    if cfg!(windows) { &["airband.exe", "airbandw.exe"] } else { &["airband"] }
}

/// The name of the copy kept of a program as it was before an update: `airband.previous`, `airbandw.previous.exe`.
fn previous(name: &str) -> String {
    match name.strip_suffix(".exe") {
        Some(stem) => format!("{stem}.previous.exe"),
        None => format!("{name}.previous"),
    }
}

/// The release's file for this system.
pub(crate) fn archive(version: &str) -> String {
    format!("airband-{version}-{TARGET}.{}", if cfg!(windows) { "zip" } else { "tar.gz" })
}

// ---- what is kept: ~/.airband/update.json ----

fn state_path(dir: &Path) -> PathBuf {
    dir.join("update.json")
}

/// What this computer keeps of its updates. One that cannot be read is as none: it holds nothing that matters
/// beyond the versions that did not come up.
pub(crate) fn state(dir: &Path) -> State {
    airband_io::files::read_text(&state_path(dir)).ok().flatten().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

/// Change what is kept, one process at a time (the tower and its watcher both write it).
pub(crate) fn change_state<R>(dir: &Path, f: impl FnOnce(&mut State) -> R) -> Result<R, String> {
    airband_io::files::make_folder(dir).map_err(|e| e.to_string())?;
    let _held = crate::lock::take(&dir.join("update.lock"))?;
    let mut s = state(dir);
    let r = f(&mut s);
    let text = serde_json::to_string_pretty(&s).map_err(|e| e.to_string())?;
    airband_io::files::write_atomic(&state_path(dir), text).map_err(|e| format!("{} could not be written: {e}", state_path(dir).display()))?;
    Ok(r)
}

/// This computer's number from 0 to 99, chosen the first time it is asked for.
fn bucket(dir: &Path) -> Result<u8, String> {
    change_state(dir, |s| *s.bucket.get_or_insert_with(|| (random() % 100) as u8))
}

fn random() -> u64 {
    u64::from_str_radix(&crate::config::random_hex(8), 16).unwrap_or(0)
}

/// A line of the update's in the tower's log: the tower's own, or, from the watcher, which runs apart from it, added
/// to the same file.
pub(crate) fn say(dir: &Path, line: &str) {
    let s = airband_core::clock::now_secs();
    let text = format!("{:02}:{:02}:{:02}Z update: {line}\n", s / 3600 % 24, s / 60 % 60, s % 60);
    #[cfg(test)]
    {
        let _ = dir;
        said::push(&text);
    }
    #[cfg(not(test))]
    {
        use std::io::Write;
        if let Ok(mut log) = airband_io::files::log_to(&dir.join("airband.log")) {
            log.write_all(text.as_bytes()).ok();
        }
    }
}

/// What [`say`] wrote, for a test to read.
#[cfg(test)]
pub(crate) mod said {
    static LINES: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
    pub(super) fn push(line: &str) {
        crate::lock::held(&LINES).push(line.to_string());
    }
    pub(crate) fn any(part: &str) -> bool {
        crate::lock::held(&LINES).iter().any(|l| l.contains(part))
    }
}

// ---- airband.dev ----

/// Where releases are read from: airband.dev, or a test's own server.
pub(crate) struct Site {
    base: String,
    client: airband_io::http::Client,
}

impl Site {
    pub(crate) fn new(base: &str) -> Site {
        Site { base: base.trim_end_matches('/').to_string(), client: airband_io::http::Client::download(Duration::from_secs(15), Duration::from_secs(60)) }
    }
    fn get(&self, path: &str) -> Result<Vec<u8>, String> {
        self.get_if_there(path)?.ok_or_else(|| format!("{}/{path} answered 404", self.base))
    }
    /// The file, or None when airband.dev has no such file.
    fn get_if_there(&self, path: &str) -> Result<Option<Vec<u8>>, String> {
        let url = format!("{}/{path}", self.base);
        let mut res = self.client.send(airband_io::http::Ask::get(&url)).map_err(|e| format!("{url} could not be read: {e}"))?;
        if matches!(res.status().as_u16(), 403 | 404) {
            // S3 behind CloudFront answers 403 for a file it does not hold
            return Ok(None);
        }
        if res.status().as_u16() != 200 {
            return Err(format!("{url} answered {}", res.status().as_u16()));
        }
        // Stream via `as_reader` up to 100 MiB (ureq's `read_to_vec` caps at 10 MiB, which release archives can exceed).
        const MAX_DOWNLOAD: u64 = 100 * 1024 * 1024;
        use std::io::Read as _;
        let mut bytes = Vec::new();
        res.body_mut()
            .as_reader()
            .take(MAX_DOWNLOAD + 1)
            .read_to_end(&mut bytes)
            .map_err(|e| format!("{url} could not be read: {e}"))?;
        if bytes.len() as u64 > MAX_DOWNLOAD {
            return Err(format!("{url} could not be read: response larger than {MAX_DOWNLOAD} bytes"));
        }
        Ok(Some(bytes))
    }
    /// What `latest.json` says.
    pub(crate) fn latest(&self) -> Result<Latest, String> {
        serde_json::from_slice(&self.get("latest.json")?).map_err(|e| format!("latest.json does not read: {e}"))
    }
    /// The versions taken back, as `pulled.json` says once its signature by `key` holds: none when there is no
    /// such file, and an error, so nothing is taken back, when it is not signed so.
    pub(crate) fn pulled(&self, key: Option<[u8; 32]>) -> Result<Vec<String>, String> {
        let Some(doc) = self.get_if_there("pulled.json")? else { return Ok(Vec::new()) };
        let key = key.ok_or_else(|| release::Refused::NoKey.to_string())?;
        let sig = self.get_if_there("pulled.json.sig")?.ok_or("pulled.json is there without its signature")?;
        let sig = String::from_utf8(sig).map_err(|_| release::Refused::NotSigned.to_string())?;
        rules::open_pulled(&key, &doc, sig.trim()).map_err(|e| format!("pulled.json: {e}"))
    }
}

/// A release downloaded, checked and unpacked, ready to be put in place: each program by its name in `bin`.
#[derive(Debug)]
pub(crate) struct Staged {
    pub(crate) version: String,
    pub(crate) folder: PathBuf,
}

impl Staged {
    fn program(&self, name: &str) -> PathBuf {
        self.folder.join(name)
    }
}

/// Download this version's file for this system into `into`, and take it only when the release's list is signed
/// by `key` (the one built in: none, and nothing is ever taken), names this version, and gives the file's SHA-256;
/// then unpack it. Otherwise why not, with nothing left behind.
pub(crate) fn fetch(site: &Site, key: Option<[u8; 32]>, version: &str, into: &Path) -> Result<Staged, String> {
    let key = key.ok_or_else(|| release::Refused::NoKey.to_string())?;
    airband_io::files::remove_folder(into).ok();
    airband_io::files::make_folder(into).map_err(|e| e.to_string())?;
    let at = |name: &str| format!("{version}/{name}");
    let taken = (|| {
        let list = site.get(&at("release.json"))?;
        let sig = String::from_utf8(site.get(&at("release.json.sig"))?).map_err(|_| release::Refused::NotSigned.to_string())?;
        let r = release::open_with(&key, &list, sig.trim(), release::TOWER, version).map_err(|e| e.to_string())?;
        let name = archive(version);
        let bytes = site.get(&at(&name))?;
        let sum = {
            use sha2::Digest;
            airband_core::encode::hex(&sha2::Sha256::digest(&bytes))
        };
        r.check(&name, &sum).map_err(|e| e.to_string())?;
        let file = into.join(&name);
        airband_io::files::write_atomic(&file, &bytes).map_err(|e| e.to_string())?;
        unpack(&file, into)?;
        for name in programs() {
            if !into.join(name).is_file() {
                return Err(format!("{} has no {name} in it", archive(version)));
            }
        }
        Ok(Staged { version: version.to_string(), folder: into.to_path_buf() })
    })();
    if taken.is_err() {
        airband_io::files::remove_folder(into).ok();
    }
    taken
}

/// Take the programs out of a release's file, with the system's own tar (on Windows it reads a .zip too).
fn unpack(file: &Path, into: &Path) -> Result<(), String> {
    let out = airband_io::child::command(crate::platform::tar()).arg("-xf").arg(file).arg("-C").arg(into).args(programs()).output().map_err(|e| format!("tar could not be run: {e}"))?;
    if out.status.success() { Ok(()) } else { Err(format!("{} could not be unpacked: {}", file.display(), String::from_utf8_lossy(&out.stderr).trim())) }
}

/// Does this binary run, and say it is this version? Tried before it is put in place, so one that cannot start
/// here at all (another system's, one the system will not run) never takes the tower's place.
pub(crate) fn runs(exe: &Path, version: &str) -> Result<(), String> {
    /// Long enough for a cold start of a program the system has not seen, short of one that hangs. On a busy
    /// Windows computer the first run of a new binary took 51 seconds, while the system looked it over.
    const WITHIN: Duration = Duration::from_secs(120);
    let mut child = airband_io::child::command(exe).args(["version", "--json"]).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::null()).spawn().map_err(|e| format!("it does not start here: {e}"))?;
    let until = std::time::Instant::now() + WITHIN;
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if std::time::Instant::now() < until => std::thread::sleep(Duration::from_millis(100)),
            _ => {
                child.kill().ok();
                child.wait().ok();
                return Err(format!("it did not answer within {} seconds", WITHIN.as_secs()));
            }
        }
    }
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    #[derive(serde::Deserialize)]
    struct Build {
        version: String,
    }
    let said: Build = serde_json::from_slice(&out.stdout).map_err(|_| "it did not say which version it is".to_string())?;
    if said.version != version { Err(format!("it says it is {}", said.version)) } else { Ok(()) }
}

// ---- putting it in place, and back ----

/// Put the staged programs in place in `bin`, each one there kept beside it as `<name>.previous` first. A program
/// running (the tower itself on Windows) is moved aside rather than written over (`install::put_in_place`).
pub(crate) fn put_in(bin: &Path, staged: &Staged) -> Result<(), String> {
    for name in programs() {
        let (now, kept) = (bin.join(name), bin.join(previous(name)));
        if now.is_file() {
            let tmp = kept.with_extension("tmp");
            airband_io::files::copy(&now, &tmp).map_err(|e| format!("{} could not be kept: {e}", now.display()))?;
            crate::install::put_in_place(&tmp, &kept)?;
        }
    }
    for name in programs() {
        let tmp = bin.join(format!("{name}.new"));
        airband_io::files::copy(&staged.program(name), &tmp).map_err(|e| format!("the new {name} could not be put in {}: {e}", bin.display()))?;
        crate::install::put_in_place(&tmp, &bin.join(name))?;
    }
    Ok(())
}

/// Put back each program as it was before the last update.
pub(crate) fn put_back(bin: &Path) -> Result<(), String> {
    for name in programs() {
        let kept = bin.join(previous(name));
        if !kept.is_file() {
            continue;
        }
        let tmp = bin.join(format!("{name}.new"));
        airband_io::files::copy(&kept, &tmp).map_err(|e| format!("{} could not be copied back: {e}", kept.display()))?;
        crate::install::put_in_place(&tmp, &bin.join(name))?;
    }
    Ok(())
}

// ---- the watcher ----

/// What the watcher asks of the world: whether the new version answers, and to start the tower again. The real
/// one asks the tower and the system's service manager; a test answers itself.
pub(crate) trait Outside {
    /// Is the tower running and answering as this version, and does the binary in place run as it?
    fn answers(&self, version: &str) -> bool;
    /// Start the tower again from what is in place now, ending this process if it is still running.
    fn restart(&self, pid: Option<u32>);
    /// Is this process still running?
    fn running(&self, pid: u32) -> bool;
    fn wait(&self, d: Duration) {
        std::thread::sleep(d);
    }
}

/// Watch an update put in place: the new version has `within` ([`WATCH_FOR`]) to come up and answer, and
/// `starting` more ([`STARTING_FOR`]) while its process has started and is still running. If it does not, the
/// one before is put back and started, and the new one kept as bad. What came of it, in a word.
pub(crate) fn watch(dir: &Path, outside: &dyn Outside, within: Duration, starting: Duration) -> Result<rules::Turned, String> {
    let Some(trying) = state(dir).trying else { return Err("no update is being tried".into()) };
    let began = std::time::Instant::now();
    let until = began + within;
    let mut told = false;
    say(dir, &format!("watching airband {} come up in the place of {}", trying.to, trying.from));
    loop {
        if outside.answers(&trying.to) {
            change_state(dir, |s| s.came_up(airband_core::clock::now_secs()))?;
            say(dir, &format!("updated from {} to {}: it is running and answering", trying.from, trying.to));
            airband_io::files::remove_folder(&dir.join("update").join(&trying.to)).ok();
            return Ok(rules::Turned::Up);
        }
        let now = std::time::Instant::now();
        if now >= until {
            // the new version says which process it is when it starts ([`settle`]): one that started and still
            // runs is on its way up
            let on_its_way = now < until + starting && state(dir).trying.and_then(|t| t.pid).is_some_and(|pid| outside.running(pid));
            if !on_its_way {
                break;
            }
            if !told {
                told = true;
                say(dir, &format!("airband {} has started and is not answering yet after {} seconds: given {} more", trying.to, within.as_secs(), starting.as_secs()));
            }
        }
        outside.wait(Duration::from_secs(2));
    }
    say(dir, &format!("airband {} did not come up and answer within {} seconds: putting {} back, and {} will not be tried again", trying.to, began.elapsed().as_secs().max(within.as_secs()), trying.from, trying.to));
    put_back(&dir.join("bin"))?;
    let pid = change_state(dir, |s| {
        let pid = s.trying.as_ref().and_then(|t| t.pid);
        s.turned_back(airband_core::clock::now_secs());
        pid
    })?;
    outside.restart(pid);
    say(dir, &format!("{} is back in place and started again", trying.from));
    Ok(rules::Turned::Back)
}

/// The real world, for the watcher.
struct System {
    exe: PathBuf,
}

impl Outside for System {
    fn answers(&self, version: &str) -> bool {
        let Ok(Some(reach)) = crate::config::reach() else { return false };
        let up = crate::adapters::TowerHere::reached(&reach, Duration::from_secs(5)).status().is_some_and(|s| s.version.as_deref() == Some(version));
        // and the hooks, which run this same binary, run
        up && runs(&self.exe, version).is_ok()
    }
    fn running(&self, pid: u32) -> bool {
        crate::platform::started(pid).is_some()
    }
    fn restart(&self, pid: Option<u32>) {
        #[cfg(target_os = "macos")]
        {
            let _ = pid;
            let uid = unsafe { libc::getuid() };
            airband_io::child::command(crate::platform::LAUNCHCTL).args(["kickstart", "-k", &format!("gui/{uid}/{}", crate::platform::MAC_NAME)]).output().ok();
        }
        #[cfg(target_os = "linux")]
        {
            let _ = pid;
            // one started again too often in a short while is given up on by systemd: let it try once more
            crate::install::systemctl(&["reset-failed", crate::install::UNIT]).ok();
            crate::install::systemctl(&["restart", crate::install::UNIT]).ok();
        }
        // airbandw starts the tower again whenever it stops with an error: the one that does not answer is ended,
        // and one that does not start at all is already being started again, from what is in place now
        #[cfg(windows)]
        if let Some(pid) = pid {
            crate::win::terminate(pid);
        }
    }
}

/// Start the watcher apart from the tower, as the binary that was running (kept as `<name>.previous`), so stopping
/// the tower does not stop it: in a session of its own on a Mac, a service of its own under systemd (which would
/// end everything in the tower's own when it stops), out of the tower's job on Windows.
pub(crate) fn start_watcher(bin: &Path) -> Result<(), String> {
    start_apart(&bin.join(previous(programs()[0])), "watch")
}

/// Start `airband update <what>` from this binary, apart from the tower, as [`start_watcher`] says.
fn start_apart(exe: &Path, what: &str) -> Result<(), String> {
    let mut cmd = airband_io::child::command(exe);
    #[cfg(target_os = "linux")]
    {
        let home = crate::config::home();
        let run = airband_io::child::command(crate::platform::SYSTEMD_RUN).args(["--user", "--collect", "--quiet"]).arg(format!("--setenv=HOME={}", home.display())).arg(exe).args(["update", what]).output();
        if run.is_ok_and(|o| o.status.success()) {
            return Ok(());
        }
    }
    cmd.args(["update", what]).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        // SAFETY: setsid alone, in the new process before it becomes the program
        unsafe {
            cmd.pre_exec(|| {
                libc::setsid();
                Ok(())
            });
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        use windows_sys::Win32::System::Threading::{CREATE_BREAKAWAY_FROM_JOB, CREATE_NEW_PROCESS_GROUP, CREATE_NO_WINDOW};
        cmd.creation_flags(CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP | CREATE_BREAKAWAY_FROM_JOB);
    }
    cmd.spawn().map(drop).map_err(|e| format!("`airband update {what}` could not be started: {e}"))
}

// ---- the tower's side ----

/// Why this tower does not update itself at all, if it does not: no key to check a release with, a copy that is
/// not the one airband installs (Homebrew's, a build), or a build with the suites' stand-ins.
pub(crate) fn never(dir: &Path, key: Option<[u8; 32]>) -> Option<String> {
    if key.is_none() {
        return Some("this build holds no release key, so it cannot check a release's signature and never updates itself".into());
    }
    if cfg!(feature = "stand-ins") {
        return Some("this is a build for the test suites, which never updates itself".into());
    }
    let me = std::env::current_exe().ok().and_then(|p| airband_io::files::real_path(&p).ok());
    let installed = airband_io::files::real_path(&dir.join("bin").join(programs()[0])).ok();
    match (me, installed) {
        (Some(me), Some(installed)) if me == installed => None,
        (me, _) => Some(format!("airband runs from {}, not from the copy airband installs, so whatever put it there updates it (Homebrew: brew upgrade airband)", me.map(|p| p.display().to_string()).unwrap_or_else(|| "a place it cannot tell".into()))),
    }
}

/// What the tower knows of itself to decide with.
pub(crate) struct Facts {
    pub(crate) version: String,
    /// Each paired radio by its name, with the version of the radio protocol it last spoke.
    pub(crate) radios: Vec<(String, u32)>,
}

/// Look at `latest.json`, decide, and when it says to, fetch and check that version and try it: the staged release,
/// or nothing with why said in the log and kept.
pub(crate) fn look(dir: &Path, site: &Site, key: Option<[u8; 32]>, facts: &Facts) -> Result<Option<Staged>, String> {
    say(dir, "looking for a newer airband");
    let latest = site.latest();
    let now = airband_core::clock::now_secs();
    let latest = match latest {
        Ok(l) => l,
        Err(why) => {
            say(dir, &format!("could not look: {why}"));
            change_state(dir, |s| {
                s.checked_at = Some(now);
                s.found = Some(format!("could not look: {why}"));
            })?;
            return Ok(None);
        }
    };
    let pulled = site.pulled(key).unwrap_or_else(|why| {
        say(dir, &format!("what was pulled is not known, so nothing is taken back: {why}"));
        Vec::new()
    });
    let s = state(dir);
    let here = rules::Here { version: &facts.version, agent_writes: airband_core::agent::SPEAKS.newest, radios: &facts.radios, bad: &s.bad, pulled: &pulled, bucket: bucket(dir)? };
    let decision = rules::decide(&here, &latest);
    let (found, staged) = match decision {
        Decision::Stay(why) => (format!("found {}; staying on {}: {why}", latest.version, facts.version), None),
        Decision::Install { version, pulled_from } => {
            say(dir, &format!("found {version}{}; downloading it", if pulled_from { format!(", in place of {} which was pulled", facts.version) } else { String::new() }));
            let into = dir.join("update").join(&version);
            match fetch(site, key, &version, &into).and_then(|staged| runs(&staged.program(programs()[0]), &version).map(|()| staged).map_err(|why| format!("the new binary was tried and refused: {why}"))) {
                Ok(staged) => (format!("found {version}; it is signed by airband's release key, its file is the one the release names, and it runs"), Some(staged)),
                Err(why) => {
                    airband_io::files::remove_folder(&into).ok();
                    (format!("found {version}; refused it: {why}"), None)
                }
            }
        }
    };
    say(dir, &found);
    change_state(dir, |s| {
        s.checked_at = Some(now);
        s.found = Some(found);
    })?;
    Ok(staged)
}

/// Put a staged release in place, keep that it is being tried, start the watcher, and ask the tower to start
/// again. `bin` is where the tower runs from.
pub(crate) fn install(dir: &Path, staged: &Staged, from: &str, start: impl FnOnce(&Path) -> Result<(), String>) -> Result<(), String> {
    let bin = dir.join("bin");
    put_in(&bin, staged)?;
    change_state(dir, |s| s.trying = Some(Trying { from: from.into(), to: staged.version.clone(), at: airband_core::clock::now_secs(), pid: None }))?;
    if let Err(why) = start(&bin) {
        // with nobody to see the new one come up, the one running stays
        put_back(&bin)?;
        change_state(dir, |s| s.trying = None)?;
        return Err(why);
    }
    say(dir, &format!("{} is in place of {}; starting it", staged.version, from));
    Ok(())
}

/// What the tower does when it starts: what an update left aside goes, and when this is the version being tried,
/// the watcher is told which process it is.
pub(crate) fn on_start(dir: &Path, version: &str) {
    crate::install::clear_aside(&dir.join("bin"));
    settle(dir, version, true);
}

/// An update being tried that no watcher saw through (the computer was restarted part way, the watcher was
/// ended) is settled by what runs: the new version running came up, the old one running means it did not. Until
/// then nothing else is tried. `starting`: this tower has just started, and is the process the watcher watches.
pub(crate) fn settle(dir: &Path, version: &str, starting: bool) {
    let now = airband_core::clock::now_secs();
    let said = change_state(dir, |s| {
        let t = s.trying.clone()?;
        let stale = t.at + WATCH_FOR.as_secs() + STARTING_FOR.as_secs() + 120 < now;
        if !stale {
            if t.to == version && starting {
                if let Some(t) = s.trying.as_mut() {
                    t.pid = Some(std::process::id());
                }
                return Some(format!("started as {version}, in the place of {}; the watcher sees it answer", t.from));
            }
            return None;
        }
        if t.to == version {
            s.came_up(now);
            Some(format!("updated from {} to {version} (no watcher saw it through)", t.from))
        } else {
            s.turned_back(now);
            Some(format!("{} did not stay in place; running {version}, and {} will not be tried again", t.to, t.to))
        }
    });
    if let Ok(Some(line)) = said {
        say(dir, &line);
    }
}

/// The tower asked to start again from the binary in place: the server's loop waits on this.
static RESTART_ASKED: tokio::sync::Notify = tokio::sync::Notify::const_new();

pub(crate) fn ask_restart() {
    RESTART_ASKED.notify_one();
}

pub(crate) async fn restart_asked() {
    RESTART_ASKED.notified().await
}

// ---- airband update ----

const USAGE: &str = "  airband update [status]   whether this computer updates airband by itself, and how the last look went\n  airband update on | off\n  airband update now        look now, and update within ten minutes";

/// Asked of the tower by `airband update now`: it looks at its next minute.
pub(crate) fn now_asked(dir: &Path) -> PathBuf {
    dir.join("update.now")
}

pub(crate) fn command(args: &[String]) -> Result<(), String> {
    let dir = crate::config::dir();
    match args.first().map(String::as_str) {
        None | Some("status") => {
            let cfg = crate::config::load()?;
            print!("{}", status_text(&dir, cfg.updates_off, env!("CARGO_PKG_VERSION"), never(&dir, release::key()).as_deref()));
            Ok(())
        }
        Some(word @ ("on" | "off")) => {
            let off = word == "off";
            crate::config::change(|cfg| {
                cfg.updates_off = off;
                Ok(())
            })?;
            println!("{}", if off { "airband no longer updates itself here. Turn it back on with  airband update on" } else { "airband updates itself here: it looks every quarter hour, and updates within ten minutes of finding a release." });
            Ok(())
        }
        Some("now") => {
            if crate::config::load()?.updates_off {
                return Err("updates are off here: turn them on with  airband update on".into());
            }
            if let Some(why) = never(&dir, release::key()) {
                return Err(why);
            }
            airband_io::files::write_atomic(&now_asked(&dir), "").map_err(|e| e.to_string())?;
            println!("The tower looks within a minute, and updates within ten minutes. Its log says what it does:  {}", dir.join("airband.log").display());
            Ok(())
        }
        // run by the tower, apart from it, as it starts again: see the new version come up, or put the old one back
        Some("watch") => {
            let exe = dir.join("bin").join(programs()[0]);
            watch(&dir, &System { exe }, WATCH_FOR, STARTING_FOR).map(drop)
        }
        // run by the tower, apart from it: see that it goes on answering
        Some("guard") => guard::run(&dir),
        _ => Err(format!("airband update takes:\n{USAGE}")),
    }
}

/// What `airband update status` says.
pub(crate) fn status_text(dir: &Path, off: bool, version: &str, never: Option<&str>) -> String {
    let s = state(dir);
    let mut out = format!("This is airband {version}.\n");
    out += &match (off, never) {
        (true, _) => "It does not update itself here (turned off: airband update on).\n".to_string(),
        (false, Some(why)) => format!("It does not update itself here: {why}.\n"),
        (false, None) => "It updates itself: it looks every quarter hour and updates within ten minutes of finding a release (airband update off to stop).\n".to_string(),
    };
    if let (Some(at), Some(found)) = (s.checked_at, s.found.as_deref()) {
        out += &format!("Last looked {}: {found}\n", airband_core::clock::rfc3339(at * 1000));
    }
    if let Some(t) = &s.trying {
        out += &format!("Being tried now: {} in the place of {}\n", t.to, t.from);
    }
    if let Some(l) = &s.last {
        out += &match l.turned {
            rules::Turned::Up => format!("Last update: {} to {}, {}\n", l.from, l.to, airband_core::clock::rfc3339(l.at * 1000)),
            rules::Turned::Back if s.hung.iter().any(|h| h.version.as_ref().is_none_or(|v| *v == l.to) && h.back_to.is_some()) => format!("Last update: {} to {} hung, and {} was put back, {}\n", l.from, l.to, l.from, airband_core::clock::rfc3339(l.at * 1000)),
            rules::Turned::Back => format!("Last update: {} to {} did not come up, and {} was put back, {}\n", l.from, l.to, l.from, airband_core::clock::rfc3339(l.at * 1000)),
        };
    }
    if let Some(h) = s.hung.last() {
        out += &format!("Last hung and started again: {}\n", airband_core::clock::rfc3339(h.at * 1000));
    }
    if !s.bad.is_empty() {
        out += &format!("Never tried again here: {}\n", s.bad.join(", "));
    }
    out
}

#[cfg(test)]
mod tests;
