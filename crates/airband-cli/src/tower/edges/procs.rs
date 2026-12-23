//! Processes on this computer, as the tower asks after them: whether one is still running, and asking one to
//! end. A process the tower did not start as its child (an agent, a server left by a tower that stopped) is
//! never killed: it is asked, and waited for. A child the tower started for one job (a delivery's program, a
//! model's command) is its own, and ends with that job when it says so ([`Run::ends_with_job`]). Every way the
//! tower starts or ends a process is here.
use super::Boxed;
use std::time::Duration;

pub(in crate::tower) trait Procs: Sync {
    /// Whether a process with this id is running.
    fn alive(&self, pid: u32) -> bool;
    /// Whether the process observed at this time can still own that PID.
    fn alive_since(&self, pid: u32, _observed_ms: u64) -> bool { self.alive(pid) }
    /// When the process with this id started, in milliseconds since 1970, when the system says.
    fn started_ms(&self, _pid: u32) -> Option<u64> { None }
    /// Ask it to end, so it can finish what it must and pass the word on to its own.
    fn terminate(&self, pid: u32);
    /// Start a program in a session of its own, with nothing to read or write: whatever stops the tower and its
    /// children leaves it alone. It is collected when it ends, never waited for.
    fn start_apart(&self, run: Run) -> Result<(), String>;
    /// Run a program as a child of the tower's until it ends: what it writes on its standard error, and on its
    /// standard output when [`Run::reads_out`] says so, comes back with how it ended.
    fn run(&self, run: Run) -> Boxed<'static, std::io::Result<std::process::Output>>;
    /// An idle reader waiting for its first input. Test processes have none by default.
    fn standby(&self, _run: &Run) -> Option<tokio::process::Child> { None }
    /// Run a program to its end on this thread, with nothing to read and what it writes thrown away: whether it
    /// started and succeeded.
    fn run_here(&self, run: Run) -> bool;
}

/// A program to start: what, with which words, and what is set or taken out of its surroundings.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(in crate::tower) struct Run {
    pub(in crate::tower) program: std::path::PathBuf,
    pub(in crate::tower) args: Vec<std::ffi::OsString>,
    pub(in crate::tower) set: Vec<(String, String)>,
    pub(in crate::tower) unset: Vec<String>,
    /// The folder it runs in; the tower's own when none is said.
    pub(in crate::tower) folder: Option<std::path::PathBuf>,
    /// What it is given on its standard input; nothing to read when none.
    pub(in crate::tower) input: Option<String>,
    /// Its standard output is read and handed back; otherwise thrown away, so a program it hands off to that
    /// keeps running never holds the tower waiting on it.
    pub(in crate::tower) reads_out: bool,
    /// It is ended when the tower stops waiting for it. One that is not (a launcher handing an agent off) runs
    /// on to its own end however long that takes.
    pub(in crate::tower) ends_with_job: bool,
}

impl Run {
    /// `program` with `args`, run in the tower's folder with its surroundings as they are.
    pub(in crate::tower) fn of(program: impl Into<std::path::PathBuf>, args: impl IntoIterator<Item = impl Into<std::ffi::OsString>>) -> Run {
        Run { program: program.into(), args: args.into_iter().map(Into::into).collect(), ..Run::default() }
    }

    /// The command for this run, with its words, folder and surroundings: what it reads and writes is the
    /// caller's to say.
    fn command(&self) -> std::process::Command {
        let mut cmd = airband_io::child::command(&self.program);
        cmd.args(&self.args);
        if let Some(folder) = &self.folder {
            cmd.current_dir(folder);
        }
        for k in &self.unset {
            cmd.env_remove(k);
        }
        for (k, v) in &self.set {
            cmd.env(k, v);
        }
        cmd
    }

    pub(in crate::tower) fn arg(&mut self, a: impl Into<std::ffi::OsString>) -> &mut Run {
        self.args.push(a.into());
        self
    }
    /// The words as text, for tests and the log.
    #[cfg(test)]
    pub(in crate::tower) fn words(&self) -> Vec<String> {
        self.args.iter().map(|a| a.to_string_lossy().into_owned()).collect()
    }
}

/// This computer's own processes.
pub(in crate::tower) struct SystemProcs;

#[cfg(any(windows, test))]
fn could_be_same_process(observed_ms: u64, created: Option<u64>) -> bool {
    // Windows FILETIME counts tenths of a microsecond from 1601.
    const UNIX_EPOCH: u64 = 116_444_736_000_000_000;
    observed_ms == 0 || created.is_none_or(|t| t.saturating_sub(UNIX_EPOCH) / 10_000 <= observed_ms)
}

#[test]
fn a_recycled_pid_cannot_prove_a_chat_is_alive() {
    let created = Some(116_444_736_000_000_000 + 15_000_000);
    assert!(!could_be_same_process(1499, created));
    assert!(could_be_same_process(1500, created));
    assert!(could_be_same_process(0, created));
    assert!(could_be_same_process(1499, None));
}

/// Only a process that was there when this chat checked in can supply its launch choices.
/// Ordinary liveness checks may accept an unknown start time. This check must not.
pub(in crate::tower) async fn same_launch(procs: &dyn Procs, holder: u32, child: u32, observed: u64) -> bool {
    if holder <= 1 || child <= 1 || holder == child || observed == 0 { return false; }
    #[cfg(target_os = "macos")]
    let starts = {
        let Some((parent, tool)) = mac_process(child) else { return false };
        if parent != holder { return false; }
        (mac_process(holder).map(|(_, start)| start), Some(tool))
    };
    #[cfg(all(unix, not(target_os = "macos")))]
    let starts = {
        let times = tokio::task::spawn_blocking(move || crate::platform::started_all(&[holder, child]));
        let Ok(Ok(times)) = tokio::time::timeout(Duration::from_secs(2), times).await else { return false };
        let start = |pid| times.get(&pid).and_then(|s| s.checked_mul(1000));
        (start(holder), start(child))
    };
    #[cfg(windows)]
    let starts = (procs.started_ms(holder), procs.started_ms(child));
    in_order(starts, observed) && procs.alive_since(holder, observed) && procs.alive_since(child, observed)
}

fn in_order(starts: (Option<u64>, Option<u64>), observed: u64) -> bool {
    matches!(starts, (Some(holder), Some(child)) if holder != 0 && holder <= child && child <= observed)
}

/// The parent and start time in milliseconds, from the same kernel snapshot.
#[cfg(target_os = "macos")]
fn mac_process(pid: u32) -> Option<(u32, u64)> {
    let mut info = std::mem::MaybeUninit::<libc::proc_bsdinfo>::uninit();
    let size = i32::try_from(std::mem::size_of::<libc::proc_bsdinfo>()).ok()?;
    // SAFETY: the buffer has exactly the requested size and is read only after a full result.
    let info = unsafe {
        let n = libc::proc_pidinfo(i32::try_from(pid).ok()?, libc::PROC_PIDTBSDINFO, 0, info.as_mut_ptr().cast(), size);
        if n != size { return None; }
        info.assume_init()
    };
    if info.pbi_pid != pid || info.pbi_start_tvusec >= 1_000_000 { return None; }
    let start = info.pbi_start_tvsec.checked_mul(1000)?.checked_add(info.pbi_start_tvusec / 1000)?;
    Some((info.pbi_ppid, start))
}

#[test]
fn launch_identity_needs_both_starts_in_order_before_check_in() {
    assert!(in_order((Some(10), Some(12)), 12));
    assert!(in_order((Some(12), Some(12)), 13));
    for pair in [(None, Some(12)), (Some(10), None), (Some(0), Some(12)), (Some(13), Some(12)), (Some(10), Some(13))] {
        assert!(!in_order(pair, 12));
    }
}

#[cfg(unix)]
#[tokio::test]
async fn launch_identity_checks_a_real_parent_and_child() {
    let child = std::process::id();
    // SAFETY: getppid has no arguments or preconditions.
    let parent = unsafe { libc::getppid() } as u32;
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as u64;
    assert!(same_launch(&SystemProcs, parent, child, now).await);
    assert!(!same_launch(&SystemProcs, parent, child, 1).await);
    assert!(!same_launch(&SystemProcs, child, child, now).await);
}

impl Procs for SystemProcs {
    fn started_ms(&self, pid: u32) -> Option<u64> {
        crate::platform::started(pid).map(|secs| secs * 1000)
    }
    #[cfg(windows)]
    fn alive_since(&self, pid: u32, observed_ms: u64) -> bool {
        self.alive(pid) && (observed_ms == 0 || could_be_same_process(observed_ms, crate::win::started(pid)))
    }
    #[cfg(unix)]
    fn alive(&self, pid: u32) -> bool {
        // signal 0 only asks; "not permitted" still means it exists
        unsafe { libc::kill(pid as i32, 0) == 0 || std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM) }
    }
    #[cfg(windows)]
    fn alive(&self, pid: u32) -> bool {
        use windows_sys::Win32::Foundation::{CloseHandle, ERROR_ACCESS_DENIED, GetLastError, WAIT_TIMEOUT};
        use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject};
        // SAFETY: the handle is opened here, only asked whether it has ended (without waiting), and closed
        unsafe {
            let process = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
            if process.is_null() {
                // "not permitted" still means it exists; any other refusal is no such process
                return GetLastError() == ERROR_ACCESS_DENIED;
            }
            let running = WaitForSingleObject(process, 0) == WAIT_TIMEOUT;
            CloseHandle(process);
            running
        }
    }
    #[cfg(unix)]
    fn terminate(&self, pid: u32) {
        unsafe {
            libc::kill(pid as i32, libc::SIGTERM);
        }
    }
    /// Windows has no asking a program with no window to finish: it is ended outright.
    #[cfg(windows)]
    fn terminate(&self, pid: u32) {
        crate::win::terminate(pid);
    }
    #[cfg(unix)]
    fn start_apart(&self, run: Run) -> Result<(), String> {
        use std::os::unix::process::CommandExt;
        let mut cmd = run.command();
        cmd.stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
        // a session of its own: whatever stops the tower and its children leaves this alone
        unsafe {
            cmd.pre_exec(|| {
                libc::setsid();
                Ok(())
            });
        }
        let mut child = cmd.spawn().map_err(|e| e.to_string())?;
        // not waited for as a child would be: collected when it ends, so it does not linger as a dead entry
        std::thread::spawn(move || {
            child.wait().ok();
        });
        Ok(())
    }
    /// On Windows: with a console of its own that has no window, in a process group of its own, and out of
    /// the job the tower runs in, so ending the tower leaves it running. Where that job does not let a program
    /// leave it, it is started in the job.
    #[cfg(windows)]
    fn start_apart(&self, run: Run) -> Result<(), String> {
        use std::os::windows::process::CommandExt;
        use windows_sys::Win32::System::Threading::{CREATE_BREAKAWAY_FROM_JOB, CREATE_NEW_PROCESS_GROUP, CREATE_NO_WINDOW};
        let start = |flags: u32| {
            let mut cmd = run.command();
            cmd.stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).creation_flags(flags);
            cmd.spawn()
        };
        let apart = CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP;
        let child = match start(apart | CREATE_BREAKAWAY_FROM_JOB) {
            Err(e) if e.raw_os_error() == Some(windows_sys::Win32::Foundation::ERROR_ACCESS_DENIED as i32) => start(apart),
            started => started,
        };
        let mut child = child.map_err(|e| e.to_string())?;
        std::thread::spawn(move || {
            child.wait().ok();
        });
        Ok(())
    }
    fn run(&self, run: Run) -> Boxed<'static, std::io::Result<std::process::Output>> {
        SystemProcs::run_child(run)
    }
    fn standby(&self, run: &Run) -> Option<tokio::process::Child> {
        use std::process::Stdio;
        tokio::process::Command::from(run.command())
            .args(["--input-format", "stream-json", "--output-format", "stream-json", "--verbose"])
            .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).kill_on_drop(true)
            .spawn().ok()
    }
    fn run_here(&self, run: Run) -> bool {
        run.command().stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).status().is_ok_and(|s| s.success())
    }
}

impl SystemProcs {
    /// [`Procs::run`] on this computer.
    fn run_child(run: Run) -> Boxed<'static, std::io::Result<std::process::Output>> {
        use std::process::Stdio;
        use tokio::io::AsyncWriteExt;
        Box::pin(async move {
            let mut cmd = tokio::process::Command::from(run.command());
            cmd.stdin(if run.input.is_some() { Stdio::piped() } else { Stdio::null() })
                .stdout(if run.reads_out { Stdio::piped() } else { Stdio::null() })
                .stderr(Stdio::piped())
                .kill_on_drop(run.ends_with_job);
            let mut child = cmd.spawn()?;
            if let (Some(input), Some(mut stdin)) = (run.input, child.stdin.take()) {
                // written beside the wait: a program that writes before it has read everything never stops both
                tokio::spawn(async move { drop(stdin.write_all(input.as_bytes()).await) });
            }
            child.wait_with_output().await
        })
    }
}

/// A program started beside the tower that runs as long as it is wanted, writing to `out`: a server the tower
/// speaks to. It is the caller's to end ([`end_child`]).
pub(in crate::tower) fn start_beside(run: &Run, out: std::fs::File) -> Result<std::process::Child, String> {
    run.command().stdin(std::process::Stdio::null()).stdout(out.try_clone().map_err(|e| e.to_string())?).stderr(out).spawn().map_err(|e| e.to_string())
}

/// How long a process asked to end is waited for, and how often it is looked at meanwhile.
const ENDS_WITHIN: Duration = Duration::from_secs(10);
const LOOKED_AT_EVERY: Duration = Duration::from_millis(200);

/// Ask a process to end and wait until it is gone. Err when it is still running after [`ENDS_WITHIN`].
pub(in crate::tower) async fn end_and_wait(procs: &dyn Procs, pid: u32) -> Result<(), ()> {
    end_and_wait_within(procs, pid, ENDS_WITHIN).await
}

/// [`end_and_wait`], giving it `within` to end: Err when it is still running after that.
pub(in crate::tower) async fn end_and_wait_within(procs: &dyn Procs, pid: u32, within: Duration) -> Result<(), ()> {
    procs.terminate(pid);
    let until = tokio::time::Instant::now() + within;
    while procs.alive(pid) {
        if tokio::time::Instant::now() >= until {
            return Err(());
        }
        tokio::time::sleep(LOOKED_AT_EVERY).await;
    }
    Ok(())
}

/// [`end_and_wait`], for a thread that is not the runtime's.
pub(in crate::tower) fn end_and_wait_here(procs: &dyn Procs, pid: u32) -> Result<(), ()> {
    procs.terminate(pid);
    let until = std::time::Instant::now() + ENDS_WITHIN;
    while procs.alive(pid) {
        if std::time::Instant::now() >= until {
            return Err(());
        }
        std::thread::sleep(LOOKED_AT_EVERY);
    }
    Ok(())
}

/// Ask a child of the tower's to end, and collect it once it has: asked, not killed, so it can pass the word on
/// to its own. Its ending is the system saying so, never a guess at how long it takes.
pub(in crate::tower) fn end_child(procs: &dyn Procs, child: &mut std::process::Child) {
    procs.terminate(child.id());
    // no asking on this system: a child of its own is ended outright (`terminate` has done it)
    #[cfg(not(unix))]
    child.kill().ok();
    child.wait().ok();
}

/// Processes that end when asked, after being looked at `lingers` more times; or never, when `lingers` is
/// `None`.
#[cfg(test)]
pub(in crate::tower) struct FakeProcs {
    pub(in crate::tower) started: std::sync::Mutex<Vec<Run>>,
    pub(in crate::tower) lingers: Option<usize>,
    pub(in crate::tower) asked_to_end: std::sync::atomic::AtomicBool,
    looked: std::sync::atomic::AtomicUsize,
}

#[cfg(test)]
impl FakeProcs {
    pub(in crate::tower) fn ending_after(lingers: Option<usize>) -> FakeProcs {
        FakeProcs { started: Default::default(), lingers, asked_to_end: Default::default(), looked: Default::default() }
    }
}

#[cfg(test)]
impl Procs for FakeProcs {
    fn alive(&self, _pid: u32) -> bool {
        use std::sync::atomic::Ordering::SeqCst;
        if !self.asked_to_end.load(SeqCst) {
            return true;
        }
        let looked = self.looked.fetch_add(1, SeqCst);
        self.lingers.is_none_or(|n| looked < n)
    }
    fn terminate(&self, _pid: u32) {
        self.asked_to_end.store(true, std::sync::atomic::Ordering::SeqCst);
    }
    fn start_apart(&self, run: Run) -> Result<(), String> {
        crate::lock::held(&self.started).push(run);
        Ok(())
    }
    /// Each run is noted and succeeds at once, having written nothing.
    fn run(&self, run: Run) -> Boxed<'static, std::io::Result<std::process::Output>> {
        crate::lock::held(&self.started).push(run);
        #[cfg(unix)]
        use std::os::unix::process::ExitStatusExt;
        #[cfg(windows)]
        use std::os::windows::process::ExitStatusExt;
        Box::pin(async { Ok(std::process::Output { status: std::process::ExitStatus::from_raw(0), stdout: Vec::new(), stderr: Vec::new() }) })
    }
    fn run_here(&self, run: Run) -> bool {
        crate::lock::held(&self.started).push(run);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test(start_paused = true)]
    async fn a_process_asked_to_end_is_waited_for_and_one_that_stays_is_said_to() {
        let ends = FakeProcs::ending_after(Some(3));
        assert_eq!(end_and_wait(&ends, 1).await, Ok(()));
        assert!(ends.asked_to_end.load(std::sync::atomic::Ordering::SeqCst));
        let stays = FakeProcs::ending_after(None);
        assert_eq!(end_and_wait(&stays, 1).await, Err(()));
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_run_is_given_its_input_and_folder_and_its_output_only_when_it_is_read() {
        let folder = std::env::temp_dir().canonicalize().unwrap();
        let mut run = Run::of("sh", ["-c", "cat; pwd; echo nothing >&2"]);
        (run.folder, run.input, run.reads_out) = (Some(folder.clone()), Some("given\n".into()), true);
        let out = SystemProcs.run(run.clone()).await.unwrap();
        assert_eq!(String::from_utf8_lossy(&out.stdout), format!("given\n{}\n", folder.display()));
        assert_eq!(String::from_utf8_lossy(&out.stderr), "nothing\n");
        run.reads_out = false;
        assert!(SystemProcs.run(run).await.unwrap().stdout.is_empty(), "what it writes is thrown away");
        assert!(SystemProcs.run_here(Run::of("sh", ["-c", "exit 0"])));
        assert!(!SystemProcs.run_here(Run::of("sh", ["-c", "exit 3"])));
    }

    #[test]
    fn a_process_asked_to_end_off_the_runtime_is_waited_for_by_looking() {
        let ends = FakeProcs::ending_after(Some(2));
        assert_eq!(end_and_wait_here(&ends, 1), Ok(()));
        assert!(ends.asked_to_end.load(std::sync::atomic::Ordering::SeqCst));
    }
}
