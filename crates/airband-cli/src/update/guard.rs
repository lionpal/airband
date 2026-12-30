//! The guard: a small process apart from the tower that sees it goes on answering. A tower that ends is started
//! again by the system; one that hangs is not, and reaches nobody and takes no fix. The guard asks it a question
//! that needs the tower's state every few seconds. When it is there and does not answer, the guard keeps a trace of
//! what it was doing (on a Mac), and has it started again. One that hangs twice within a day of an update has the
//! version before it put back, and is never tried again (docs/compatibility.md).
//!
//! The tower starts it and sees it stays there ([`start`]); each outlives the other. One runs for a home at a time,
//! by a lock it holds as long as it runs. It is told nothing by the tower: a tower that hangs could not.
use super::*;

/// How often the tower is asked, and how long each answer may take.
const ASK_EVERY: Duration = Duration::from_secs(5);
const ASK_WITHIN: Duration = Duration::from_secs(5);
/// How many times in a row it may leave the question unanswered before it is asked for the last time, with
/// [`LAST_WITHIN`] to answer. Counted in asks, not in time: a computer that slept has asked nothing.
const UNANSWERED_MOST: u32 = 3;
const LAST_WITHIN: Duration = Duration::from_secs(15);
/// How many asks a tower that has not answered since it started may leave unanswered: one with many agents on a
/// busy computer takes minutes to come up (as [`WATCH_FOR`] and [`STARTING_FOR`] give a new version).
const STARTING_MOST: u32 = ((WATCH_FOR.as_secs() + STARTING_FOR.as_secs()) / (ASK_EVERY.as_secs() + ASK_WITHIN.as_secs())) as u32;
/// How many asks in a row find no tower before the guard ends: it was stopped, or airband was removed. The next
/// tower to start starts a guard.
const GONE_MOST: u32 = 120;
/// How many traces of a hang are kept.
const TRACES_KEPT: usize = 5;

/// What the tower says when asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Said {
    /// It answers. Its version and process, from one that says them (a tower from before the guard does not).
    Here(Option<crate::tower::Alive>),
    /// Something is there, and did not answer in time.
    Silent,
    /// Nothing is there.
    Gone,
    /// It could not be asked: the guard is out of ports or files, or the connection broke. Counted as neither.
    Unclear,
}

/// What the guard asks of the world; a test answers itself.
pub(crate) trait World {
    fn ask(&self, within: Duration) -> Said;
    /// Keep a trace of what this process is doing: where it is, if one was made.
    fn trace(&self, pid: u32) -> Option<PathBuf>;
    /// End the tower that hangs, and have it started from what is in place now.
    fn restart(&self, pid: Option<u32>);
    /// The process the tower said it is when it started, if that one still runs: for one that has not answered.
    fn started(&self) -> Option<u32>;
    /// Does the program kept from before the last update run, as this version?
    fn kept(&self, version: &str) -> bool;
    fn now(&self) -> u64 {
        airband_core::clock::now_secs()
    }
    fn wait(&self, d: Duration) {
        std::thread::sleep(d);
    }
}

/// The lock a guard holds as long as it runs.
fn lock_path(dir: &Path) -> PathBuf {
    dir.join("guard.lock")
}

/// The process a tower runs as, and when it started, in seconds since 1970: once a process ends its number is given
/// to another, and that one is never ended for it.
#[derive(serde::Serialize, serde::Deserialize)]
struct Ran {
    pid: u32,
    started: u64,
}

/// Where the tower says which process it is, for one that hangs before it ever answers.
fn ran_path(dir: &Path) -> PathBuf {
    dir.join("guard.tower.json")
}

/// Guard the tower until there has been none for a while, or, once the last update is a day old, until a tower of
/// another version than this guard's answers, which then starts a guard of its own. Until that day is over the guard
/// from before the update stays: the one known to work watches the one that is not.
pub(crate) fn guard(dir: &Path, world: &dyn World) -> Result<(), String> {
    // what the tower that runs now said of itself, once it has answered
    let mut here: Option<Option<crate::tower::Alive>> = None;
    let (mut silent, mut gone) = (0u32, 0u32);
    loop {
        match world.ask(ASK_WITHIN) {
            Said::Here(alive) => {
                (silent, gone) = (0, 0);
                let other = alive.as_ref().is_some_and(|a| a.version != env!("CARGO_PKG_VERSION"));
                if other && !state(dir).new_here(world.now()) {
                    return Ok(());
                }
                here = Some(alive);
            }
            Said::Gone => {
                (silent, here) = (0, None);
                gone += 1;
                if gone >= GONE_MOST {
                    return Ok(());
                }
            }
            Said::Unclear => {}
            // an update being tried has a watcher of its own, which puts it back
            Said::Silent if state(dir).trying.is_some() => (silent, gone) = (0, 0),
            Said::Silent => {
                gone = 0;
                silent += 1;
                let most = if here.is_some() { UNANSWERED_MOST } else { STARTING_MOST };
                if silent >= most {
                    silent = 0;
                    match world.ask(LAST_WITHIN) {
                        Said::Silent => hung(dir, world, here.take().flatten()),
                        Said::Here(alive) => here = Some(alive),
                        Said::Gone => here = None,
                        Said::Unclear => {}
                    }
                }
            }
        }
        world.wait(ASK_EVERY);
    }
}

/// The tower hangs: a trace is kept, the version before it is put back when this one has hung before, and it is
/// started again.
fn hung(dir: &Path, world: &dyn World, was: Option<crate::tower::Alive>) {
    let now = world.now();
    say(dir, "the tower is running and does not answer: starting it again");
    let pid = was.as_ref().map(|a| a.pid).or_else(|| world.started());
    if let Some(at) = pid.and_then(|pid| world.trace(pid)) {
        say(dir, &format!("what it was doing is kept in {}", at.display()));
    }
    // starting it again comes before keeping a record of it: a disk that is full must not leave it hung
    let back = change_state(dir, |s| s.hung(was.as_ref().map(|a| a.version.as_str()), now)).unwrap_or_else(|why| {
        say(dir, &format!("that it hung could not be kept: {why}"));
        None
    });
    if let Some(last) = back {
        if world.kept(&last.from) {
            match put_back(&dir.join("bin")) {
                Ok(()) => {
                    change_state(dir, |s| s.given_up(&last, now)).map_err(|why| say(dir, &format!("that {} was put back could not be kept: {why}", last.from))).ok();
                    say(dir, &format!("airband {} hung again: {} is put back, and {} will not be tried again", last.to, last.from, last.to));
                }
                Err(why) => say(dir, &format!("airband {} hung again, and {} could not be put back: {why}", last.to, last.from)),
            }
        } else {
            say(dir, &format!("airband {} hung again, and {} is not here to put back", last.to, last.from));
        }
    }
    world.restart(pid);
}

/// The real world.
struct Tower {
    dir: PathBuf,
}

impl World for Tower {
    fn ask(&self, within: Duration) -> Said {
        // the port and token as they are now: he may have changed them
        let Ok(Some(reach)) = crate::config::reach() else { return Said::Gone };
        let at = std::net::SocketAddr::from(([127, 0, 0, 1], reach.port));
        match std::net::TcpStream::connect_timeout(&at, within) {
            Err(e) if e.kind() == std::io::ErrorKind::ConnectionRefused => return Said::Gone,
            // one that hangs long enough no longer takes connections: silent, not gone
            Err(e) if matches!(e.kind(), std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock) => return Said::Silent,
            Err(_) => return Said::Unclear,
            Ok(_) => {}
        }
        crate::adapters::TowerHere::reached(&reach, within).alive()
    }
    fn trace(&self, pid: u32) -> Option<PathBuf> {
        trace(&self.dir, pid)
    }
    fn restart(&self, pid: Option<u32>) {
        // it cannot stop in good order: ended at once, where systemd would wait a minute and a half for it to
        #[cfg(any(target_os = "linux", all(unix, feature = "stand-ins")))]
        if let Some(pid) = pid {
            // SAFETY: a signal to the process that said it is the tower
            unsafe { libc::kill(pid as libc::pid_t, libc::SIGKILL) };
        }
        // a suite's tower is started again by the suite: the service here is his own tower's
        if cfg!(feature = "stand-ins") {
            return;
        }
        System { exe: self.dir.join("bin").join(programs()[0]) }.restart(pid);
    }
    fn started(&self) -> Option<u32> {
        let ran: Ran = serde_json::from_slice(&airband_io::files::read_bytes(&ran_path(&self.dir)).ok()??).ok()?;
        // the system can say it a second apart from one time to the next
        (crate::platform::started(ran.pid)?.abs_diff(ran.started) <= 2).then_some(ran.pid)
    }
    fn kept(&self, version: &str) -> bool {
        programs().iter().all(|name| self.dir.join("bin").join(previous(name)).is_file()) && runs(&self.dir.join("bin").join(previous(programs()[0])), version).is_ok()
    }
}

/// Where each thread of the process is, as the system's own `sample` tells it: names of functions, none of what
/// they hold. Only a Mac has it.
#[cfg(target_os = "macos")]
fn trace(dir: &Path, pid: u32) -> Option<PathBuf> {
    const WITHIN: Duration = Duration::from_secs(20);
    let folder = dir.join("hangs");
    airband_io::files::make_folder(&folder).ok()?;
    let mut old: Vec<PathBuf> = airband_io::files::entries(&folder).unwrap_or_default();
    // named by when they were made, so the oldest is first
    old.sort();
    for gone in old.iter().take((old.len() + 1).saturating_sub(TRACES_KEPT)) {
        airband_io::files::remove(gone).ok();
    }
    let file = folder.join(format!("{}.txt", airband_core::clock::now_secs()));
    let mut child = airband_io::child::command("/usr/bin/sample").arg(pid.to_string()).args(["1", "-file"]).arg(&file).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn().ok()?;
    let until = std::time::Instant::now() + WITHIN;
    while let Ok(None) = child.try_wait() {
        if std::time::Instant::now() >= until {
            child.kill().ok();
            child.wait().ok();
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    file.is_file().then_some(file)
}
#[cfg(not(target_os = "macos"))]
fn trace(_dir: &Path, _pid: u32) -> Option<PathBuf> {
    let _ = TRACES_KEPT;
    None
}

/// `airband update guard`: guard the tower of this home, unless a guard already does.
pub(super) fn run(dir: &Path) -> Result<(), String> {
    let Some(_held) = airband_io::files::lock_now(&lock_path(dir)).map_err(|e| e.to_string())? else { return Ok(()) };
    guard(dir, &Tower { dir: dir.to_path_buf() })
}

/// This process is the tower: kept for the guard.
pub(crate) fn say_which(dir: &Path) -> Result<(), String> {
    let pid = std::process::id();
    let started = crate::platform::started(pid).ok_or("the system does not say when it started")?;
    let ran = serde_json::to_vec(&Ran { pid, started }).map_err(|e| e.to_string())?;
    airband_io::files::write_atomic(&ran_path(dir), ran).map_err(|e| e.to_string())
}

/// Start a guard, apart from the tower, unless one runs. The tower asks this every minute.
pub(crate) fn start(dir: &Path) -> Result<(), String> {
    if airband_io::files::locked(&lock_path(dir)).map_err(|e| e.to_string())? == Some(true) {
        return Ok(());
    }
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    start_apart(&exe, "guard")
}

/// Is this tower one the system starts again when it ends? Only then is it guarded: one run by hand, or by a
/// test, is left to whoever runs it.
pub(crate) fn started_by_the_system(dir: &Path) -> bool {
    if cfg!(feature = "stand-ins") {
        return false;
    }
    #[cfg(target_os = "macos")]
    {
        let _ = dir;
        std::os::unix::process::parent_id() == 1
    }
    #[cfg(target_os = "linux")]
    {
        let _ = dir;
        // what systemd sets is passed on to what a service starts, a terminal's shell too. Since 248 it also says
        // which process it started
        std::env::var_os("INVOCATION_ID").is_some() && std::env::var("SYSTEMD_EXEC_PID").map_or(true, |pid| pid == std::process::id().to_string())
    }
    #[cfg(windows)]
    {
        let real = |p: PathBuf| airband_io::files::real_path(&p).ok();
        let me = std::env::current_exe().ok().and_then(real);
        me.is_some() && me == real(dir.join("bin").join(programs()[0]))
    }
}

#[cfg(test)]
mod tests;
