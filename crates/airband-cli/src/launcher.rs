//! `airbandw`: what Windows starts at sign-in. It runs the tower (`airband run`, beside it) with no window, its
//! output going to airband's log, and starts it again if it stops with an error, as launchd and systemd do on a
//! Mac and on Linux. The tower is in a job that ends it when this program ends, so stopping the task Windows
//! runs this under stops the tower with it.
#![cfg_attr(windows, windows_subsystem = "windows")]

fn main() {
    std::process::exit(run());
}

#[cfg(windows)]
fn run() -> i32 {
    use std::os::windows::process::CommandExt;
    use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;
    let Ok(me) = std::env::current_exe() else { return 2 };
    let tower = me.with_file_name("airband.exe");
    // the home it was installed in (`<home>\.airband\bin`): the one the tower then runs for, whoever's profile
    // Windows started this with
    let Some(dir) = me.parent().filter(|bin| bin.file_name().is_some_and(|n| n == "bin")).and_then(std::path::Path::parent).map(std::path::Path::to_path_buf) else { return 2 };
    let Some(home) = dir.parent().map(std::path::Path::to_path_buf) else { return 2 };
    if airband_io::files::make_folder(&dir).is_err() {
        return 2;
    }
    // the tower and everything it starts end when this does, unless started apart (an agent's holder)
    if !in_a_job_of_my_own() {
        return 2;
    }
    /// A tower that stopped by failing is started again after this long, so one that fails at once does not
    /// spin.
    const AGAIN_AFTER: std::time::Duration = std::time::Duration::from_secs(2);
    loop {
        let Ok(log) = airband_io::files::log_to(&dir.join("airband.log")) else { return 2 };
        let Ok(log_too) = log.try_clone() else { return 2 };
        let started = airband_io::child::command(&tower).arg("run").env("USERPROFILE", &home).creation_flags(CREATE_NO_WINDOW).stdin(std::process::Stdio::null()).stdout(log).stderr(log_too).spawn();
        let ended = match started.and_then(|mut tower| tower.wait()) {
            Ok(status) => status,
            Err(_) => return 2,
        };
        // stopped on purpose: so is this
        if ended.success() {
            return 0;
        }
        std::thread::sleep(AGAIN_AFTER);
    }
}

/// A job that ends every process in it when this one ends, with this process in it.
#[cfg(windows)]
fn in_a_job_of_my_own() -> bool {
    use windows_sys::Win32::System::JobObjects::{AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_BREAKAWAY_OK, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation, SetInformationJobObject};
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    // SAFETY: the job is made, set and joined here; its handle stays open until this process ends, which ends it
    unsafe {
        let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
        if job.is_null() {
            return false;
        }
        let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE | JOB_OBJECT_LIMIT_BREAKAWAY_OK;
        SetInformationJobObject(job, JobObjectExtendedLimitInformation, (&raw const limits).cast(), size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32) != 0 && AssignProcessToJobObject(job, GetCurrentProcess()) != 0
    }
}

#[cfg(not(windows))]
fn run() -> i32 {
    eprintln!("airbandw starts airband on Windows. Here, run: airband run");
    2
}
