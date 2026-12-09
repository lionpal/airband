//! A model the tower runs itself, on this computer, for a provider whose row says so (the `on-this-computer`
//! interface).
//! Nothing a message says leaves the machine.
//!
//! The model is run by a server program a row of `catalog/servers/` names, a separate program the tower fetches once (a pinned build, checked
//! against its hash: a row of `catalog/servers/`) and starts beside itself. The server fetches the model the first time it is asked for
//! it. The tower then speaks to it over the loopback address by the same chat interface as any other service,
//! held to the shape of the answer it wants, so everything else in the tower is unchanged.
//!
//! One server, for one model, for as long as that model is what reads. It holds the model in memory the whole
//! time: about as much as the model's download.
use super::*;
use std::path::PathBuf;
use std::process::Child;
use std::sync::OnceLock;

/// The model's server listens this many ports up from the tower's own.
const PORT_ABOVE_TOWER: u16 = 10;
/// How long the fetch of the program that runs a model has to reach its host, and to start coming.
const FETCH_CONNECT: Duration = Duration::from_secs(15);
const FETCH_FIRST: Duration = Duration::from_secs(30);
/// How long the model's server has to say it is healthy when asked.
const HEALTH_WITHIN: Duration = Duration::from_secs(2);
/// How long a caller that waits ([`Patience::Long`]) waits for the server to be ready: a first start fetches
/// the model, which takes minutes. Any other caller waits a moment, then is told it is getting ready.
const READY_WITHIN_LONG: Duration = Duration::from_secs(45 * 60);
const READY_WITHIN_MOMENT: Duration = Duration::from_secs(2);
/// How often a server not yet ready is asked again.
const READY_ASKED_EVERY: Duration = Duration::from_millis(500);

/// The model run on this computer for one set of settings ([`Settings`]): where its server listens, the server
/// this run started, and the fetch of its program.
#[derive(Default)]
pub(crate) struct Local {
    /// Where the server listens: ten ports up from the tower's own, on the loopback address only. Set once, as
    /// the tower (or `airband setup`) starts.
    port: OnceLock<u16>,
    /// The server this run started, and the model it has.
    running: Mutex<Option<(String, Child)>>,
    /// Held while the program that runs a model is fetched, apart from `running`: a fetch takes minutes, and
    /// what only asks whether the model is ready is not kept waiting through it.
    fetching: Mutex<()>,
}

impl Local {
    /// `fetch`, one at a time. A [`Patience::Long`] caller waits for one already under way; any other is told the
    /// program is still being fetched.
    fn fetched_apart<T>(&self, patience: Patience, fetch: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
        let _one = match patience {
            Patience::Long => crate::lock::held(&self.fetching),
            Patience::Moment => match self.fetching.try_lock() {
                Ok(one) => one,
                Err(std::sync::TryLockError::Poisoned(p)) => p.into_inner(),
                Err(std::sync::TryLockError::WouldBlock) => return Err("the program that runs the model is still being fetched".into()),
            },
        };
        fetch()
    }

    pub(crate) fn listen_after(&self, tower_port: u16) {
        self.port.set(tower_port.saturating_add(PORT_ABOVE_TOWER)).ok();
    }

    /// The port the model's server listens on: set from the tower's own when it starts ([`Local::listen_after`]). Never
    /// one made up here: a server on a port nobody set could be another tower's.
    fn port(&self) -> Result<u16, String> {
        self.port.get().copied().ok_or_else(|| "airband has not said where its local model listens".to_string())
    }

    fn address(&self) -> Result<String, String> {
        Ok(format!("http://127.0.0.1:{}", self.port()?))
    }
}

fn dir() -> PathBuf {
    config::dir().join("local")
}
/// The program that runs a model, by the name a provider's row gives it: a row of the catalogue
/// (`catalog/servers/`), always as compiled into this build. Which build of it, where its archive is and what
/// that hashes to are the row's.
fn server_row(id: &str) -> Result<&'static airband_core::catalog::Server, String> {
    airband_core::catalog::built().servers.iter().find(|s| s.id == id).ok_or_else(|| format!("This version of airband has no program called \"{id}\" to run a model with."))
}
/// The archive of the server program published for this kind of computer.
fn archive(server: &airband_core::catalog::Server) -> Result<&airband_core::catalog::Archive, String> {
    server.archive_for(std::env::consts::OS, std::env::consts::ARCH).ok_or_else(|| "A model cannot be run on this kind of computer yet. Choose another way to read.".to_string())
}
/// Where its program is once unpacked: under the folder it was unpacked into, as its archive says.
fn program(server: &airband_core::catalog::Server, archive: &airband_core::catalog::Archive) -> PathBuf {
    server.program_in(archive).split('/').fold(dir(), |at, part| at.join(part))
}

/// Fetch the server program, if it is not here yet. Blocks while it downloads (some tens of MB).
fn fetch(server: &airband_core::catalog::Server) -> Result<PathBuf, String> {
    let archive = archive(server)?;
    let program = program(server, archive);
    if program.is_file() {
        return Ok(program);
    }
    airband_io::files::make_folder(&dir()).map_err(|e| e.to_string())?;
    let url = format!("{}/{}", server.base, archive.file);
    log(format!("local model: fetching the program that runs it ({})", archive.file));
    let client = airband_io::http::Client::download(FETCH_CONNECT, FETCH_FIRST);
    let mut res = client.send(airband_io::http::Ask::get(&url)).map_err(|e| format!("the program that runs the model could not be fetched: {e}"))?;
    if res.status().as_u16() != 200 {
        return Err(format!("the program that runs the model could not be fetched (status {})", res.status().as_u16()));
    }
    let mut bytes = Vec::new();
    std::io::Read::read_to_end(&mut res.body_mut().as_reader(), &mut bytes).map_err(|e| format!("the download stopped part way: {e}"))?;
    let got: String = airband_core::encode::hex(&<sha2::Sha256 as sha2::Digest>::digest(&bytes));
    if got != archive.sha256 {
        return Err("what came down was not the program that runs the model; nothing was kept".into());
    }
    let packed = dir().join(&archive.file);
    airband_io::files::write_atomic(&packed, &bytes).map_err(|e| e.to_string())?;
    // into a folder of its own where it has none; `tar -xf` reads how it is packed (gzip, or a zip on Windows)
    let into = archive.into.split('/').filter(|p| !p.is_empty()).fold(dir(), |at, part| at.join(part));
    airband_io::files::make_folder(&into).map_err(|e| e.to_string())?;
    let unpacked = edges::procs::Procs::run_here(&edges::procs::SystemProcs, edges::procs::Run::of(crate::platform::tar(), [std::ffi::OsString::from("-xf"), packed.clone().into(), "-C".into(), into.into()]));
    airband_io::files::remove(&packed).ok();
    if !unpacked || !program.is_file() {
        return Err("the program that runs the model could not be unpacked".into());
    }
    Ok(program)
}

/// Whether the model's program has ended. One that cannot be asked is taken as still running: it is asked again.
fn ended(child: &mut Child) -> bool {
    child.try_wait().is_ok_and(|done| done.is_some())
}

impl Local {
    fn healthy(&self) -> bool {
        let client = airband_io::http::Client::new(HEALTH_WITHIN);
        self.address().is_ok_and(|at| crate::adapters::taken(client.send(airband_io::http::Ask::get(format!("{at}/health")))).is_some())
    }

    /// A server left by a tower that was stopped: only the one this tower recorded starting (its process and
    /// the moment that process started, on two lines), and only if a process with that number still started at
    /// that moment. Its number alone could have been given to another program since.
    fn end_the_last_one(&self) {
        let note = dir().join("server.pid");
        let noted = airband_io::files::read_text(&note).ok().flatten().unwrap_or_default();
        let mut lines = noted.lines();
        // the moment is kept in seconds
        let at = |t: &str| t.trim().parse::<u64>().ok();
        if let (Some(pid), Some(was)) = (lines.next().and_then(|p| p.trim().parse::<u32>().ok()), lines.next().and_then(at))
            && crate::platform::started(pid) == Some(was)
        {
            // gone, by looking: then its port is free for the one started next
            if edges::procs::end_and_wait_here(&edges::procs::SystemProcs, pid).is_err() {
                log("local model: the server a tower before this one started did not end when asked");
            }
        }
        airband_io::files::remove(&note).ok();
        if let Ok(port) = self.port()
            && !port_free(port)
        {
            log(format!("local model: another program holds port {port}, so the server cannot listen there"));
        }
    }
}

/// Whether nothing holds the server's port: what a server starting there needs.
fn port_free(port: u16) -> bool {
    std::net::TcpListener::bind(("127.0.0.1", port)).is_ok()
}

/// Ask the server's keeper to end it, and wait until it has: asked, not killed, so the keeper can pass it on.
fn end(keeper: &mut Child) {
    edges::procs::end_child(&edges::procs::SystemProcs, keeper);
}

impl Local {
    /// Stop the server, when something else reads from now on.
    pub(crate) fn stop(&self) {
        if let Some((_, mut child)) = crate::lock::held(&self.running).take() {
            end(&mut child);
        }
        airband_io::files::remove(&dir().join("server.pid")).ok();
    }
}

/// How long a caller waits for a model run on this computer to be ready.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Patience {
    /// Through fetching the program and the model, which takes minutes the first time.
    Long,
    /// A moment: one not ready is told so, and asks again later.
    Moment,
}

impl Local {
    /// The address to speak to `model` at, starting its server if it is not running. The first time, the
    /// program and then the model are fetched, which takes minutes: a [`Patience::Long`] caller waits through
    /// that, and any other is told it is not ready yet. Blocks.
    pub(crate) fn ensure(&self, model: &str, server: &str, patience: Patience) -> Result<String, String> {
        let server = server_row(server)?;
        let at = self.address()?;
        let port = self.port()?;
        let alive = || crate::lock::held(&self.running).as_mut().is_some_and(|(has, child)| has == model && !ended(child));
        if !alive() {
            // fetched before `running` is held: a caller asking only whether it is ready is answered meanwhile
            let program = self.fetched_apart(patience, || fetch(server))?;
            let mut running = crate::lock::held(&self.running);
            // started meanwhile by another caller
            let alive = running.as_mut().is_some_and(|(has, child)| has == model && !ended(child));
            if !alive {
                if let Some((_, mut old)) = running.take() {
                    end(&mut old);
                }
                self.end_the_last_one();
                log(format!("local model: starting {model} (the model is fetched the first time)"));
                let out = airband_io::files::for_writing(&dir().join("server.log")).map_err(|e| e.to_string())?;
                // The server ends when this tower is gone, however the tower went: a model left running by itself
                // would hold gigabytes of memory for nobody. On a Mac or Linux a small shell it is started under
                // ends it, and ends it when it is told to stop; on Windows a job it is put in ends with the tower.
                #[cfg(unix)]
                let mut run = {
                    const KEEPER: &str = "trap 'kill \"$c\" \"$w\" 2>/dev/null' TERM INT; \"$@\" & c=$!; ( while kill -0 \"$AIRBAND_TOWER_PID\" 2>/dev/null; do sleep 2; done; kill \"$c\" 2>/dev/null ) & w=$!; wait \"$c\"";
                    let mut run = edges::procs::Run::of(crate::platform::SH, ["-c", KEEPER, "sh"]);
                    run.arg(&program);
                    run
                };
                #[cfg(windows)]
                let mut run = edges::procs::Run::of(program.clone(), std::iter::empty::<&str>());
                // what it is started with and in is its row's to say
                for a in &server.args {
                    run.arg(airband_core::template::filled(a, &[("model", model), ("port", &port.to_string())]));
                }
                run.set = std::iter::once(("AIRBAND_TOWER_PID".to_string(), std::process::id().to_string()))
                    .chain(server.env.iter().map(|(name, value)| (name.clone(), airband_core::template::filled(value, &[("models", &dir().join("models").display().to_string())]))))
                    .collect();
                let child = edges::procs::start_beside(&run, out).map_err(|e| format!("the program that runs the model did not start: {e}"))?;
                #[cfg(windows)]
                if let Err(e) = crate::win::ends_with_me(child.id()) {
                    log(format!("the model program may outlive the tower: {e}"));
                }
                // with the moment it started; one whose start cannot be read is not noted, and so is never ended later
                if let Some(began) = crate::platform::started(child.id()) {
                    // a note that cannot be kept means a later start cannot end this one: said, and the model still runs
                    if let Err(e) = airband_io::files::write_atomic(&dir().join("server.pid"), format!("{}\n{began}\n", child.id())) {
                        super::log(format!("the model program's note could not be kept: {e}"));
                    }
                }
                *running = Some((model.to_string(), child));
            }
        }
        let until = Instant::now() + if patience == Patience::Long { READY_WITHIN_LONG } else { READY_WITHIN_MOMENT };
        loop {
            if self.healthy() {
                return Ok(format!("{at}/v1"));
            }
            if crate::lock::held(&self.running).as_mut().is_some_and(|(_, child)| ended(child)) {
                return Err(format!("the program that runs the model stopped. Its log is {}", dir().join("server.log").display()));
            }
            if Instant::now() >= until {
                return Err("the model on this computer is still getting ready".into());
            }
            std::thread::sleep(READY_ASKED_EVERY);
        }
    }

}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_port_is_free_only_when_nothing_listens_there() {
        // run beside tests that start programs all the time: none of them is handed the socket and keeps its
        // port held (airband_io::child)
        let held = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = held.local_addr().unwrap().port();
        assert!(!port_free(port));
        drop(held);
        // once let go, a port can be taken for a moment by another test's connection (a port the system hands
        // out, as this one was) or by a program another test starts just then, so it is free soon, not at once
        assert!((0..50).any(|_| port_free(port) || { std::thread::sleep(std::time::Duration::from_millis(20)); false }));
    }

    #[test]
    fn a_caller_asking_only_whether_the_model_is_ready_is_never_kept_waiting_through_a_fetch() {
        let (started, release) = (std::sync::mpsc::channel(), std::sync::mpsc::channel::<()>());
        let local = std::sync::Arc::new(Local::default());
        let fetching_local = local.clone();
        let fetching = std::thread::spawn(move || {
            fetching_local.fetched_apart(Patience::Long, || {
                started.0.send(()).unwrap();
                release.1.recv().ok();
                Ok(())
            })
        });
        started.1.recv().unwrap();
        // under way: told so at once, never fetched twice
        let asked = local.fetched_apart(Patience::Moment, || Ok("fetched again"));
        assert!(asked.is_err());
        release.0.send(()).unwrap();
        fetching.join().unwrap().unwrap();
        assert_eq!(local.fetched_apart(Patience::Moment, || Ok("fetched")), Ok("fetched"));
    }
}
