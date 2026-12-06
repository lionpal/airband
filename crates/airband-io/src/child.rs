//! Every program an airband process starts: agents it holds, the tools that summarise, deliver and read, a
//! model's server, the system's own commands.
//!
//! A started program is given its standard input, output and error and nothing else the process has open.
//! On macOS a socket is made in two steps (made, then marked as not for programs started later), and a program
//! another thread starts between the two is handed it: it then holds that socket, and the port with it, for as
//! long as it runs, after the tower has let it go. So the program is not trusted to be handed only what was
//! marked: between the moment it is made a process of its own and the moment it becomes the program, every
//! descriptor past the three standard ones is marked to close, whatever its state in the parent was. Linux makes
//! each descriptor marked from the start (std and tokio ask for that in the same call), so nothing is left to do
//! there. Windows hands a program only the handles made to be inherited, and std makes none.
//!
//! [`command`] is the one way a program is started: `std::process::Command::new` and its tokio twin are refused by
//! the linter everywhere else, and a tokio command is made from this one (`tokio::process::Command::from`).
#![expect(clippy::disallowed_methods, reason = "the one place a program is started")]
use std::ffi::OsStr;
use std::process::Command;

/// A command for `program` that hands it only its standard input, output and error.
pub fn command(program: impl AsRef<OsStr>) -> Command {
    // Windows looks only for `name.exe`: a tool installed as `name.cmd` (npm's) is found as the system finds it
    #[cfg(windows)]
    let program = found(program.as_ref()).unwrap_or_else(|| program.as_ref().to_os_string());
    #[allow(unused_mut, reason = "marked only on the systems that need it")]
    let mut command = Command::new(program);
    #[cfg(all(unix, not(target_os = "linux")))]
    {
        use std::os::unix::process::CommandExt;
        let past = descriptors_end();
        // SAFETY: the closure runs in the new process before it becomes the program, and calls only fcntl, which
        // is safe to call there: it takes no lock and makes nothing.
        unsafe {
            command.pre_exec(move || {
                only_the_standard_three(past);
                Ok(())
            });
        }
    }
    #[cfg(windows)]
    if FRESH_PATH.load(std::sync::atomic::Ordering::Relaxed)
        && let Some(path) = system_path()
    {
        command.env("PATH", path);
    }
    #[cfg(windows)]
    if !has_console() {
        use std::os::windows::process::CommandExt;
        command.creation_flags(windows_sys::Win32::System::Threading::CREATE_NO_WINDOW);
    }
    command
}

/// Whether this process has a console, shown or not (Windows). A program for the console started by one that
/// has none is given a new console of its own, and its window pops up on his screen: so it is started with a
/// console that has no window. One started by a process with a console shares that console, a hidden one too
/// (the tower's, an agent's holder's), and is left to: a console of its own would cost a console host apiece,
/// and a program he runs in his terminal (a sign-in) is to be seen there. A caller that sets flags of its own
/// (`creation_flags`) says all of them.
#[cfg(windows)]
fn has_console() -> bool {
    // SAFETY: asks only, and answers 0 when this process has no console
    unsafe { windows_sys::Win32::System::Console::GetConsoleCP() != 0 }
}

/// Whether every program this process starts is given the PATH the system has now (Windows): the tower runs
/// from one sign-in to the next, and a tool he installs meanwhile adds its folder to the registry, never to the
/// PATH the tower was started with.
#[cfg(windows)]
static FRESH_PATH: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// From now on, every program this process starts is given the PATH the system has now.
#[cfg(windows)]
pub fn fresh_path() {
    FRESH_PATH.store(true, std::sync::atomic::Ordering::Relaxed);
}

/// A program named without a folder, as Windows finds it: in each folder of the PATH in turn, with each ending
/// the system runs (PATHEXT: `.exe` before `.cmd`), and as it is named only when the name has an ending of its
/// own (npm puts a shell script called just `name` beside `name.cmd`, which Windows cannot run). None when it is
/// named with a folder, or is not found.
#[cfg(windows)]
fn found(program: &OsStr) -> Option<std::ffi::OsString> {
    let name = program.to_str()?;
    if name.contains(['/', '\\']) || name.is_empty() {
        return None;
    }
    let path = if FRESH_PATH.load(std::sync::atomic::Ordering::Relaxed) { system_path() } else { None }.or_else(|| std::env::var_os("PATH"))?;
    // with no PATHEXT set, the endings Windows' own command line runs then
    const PATHEXT_UNSET: &str = ".COM;.EXE;.BAT;.CMD";
    let endings: Vec<String> = std::env::var("PATHEXT").unwrap_or_else(|_| PATHEXT_UNSET.into()).split(';').filter(|e| !e.is_empty()).map(String::from).collect();
    std::env::split_paths(&path).find_map(|dir| {
        let as_named = std::path::Path::new(name).extension().is_some().then(|| dir.join(name));
        as_named.into_iter().chain(endings.iter().map(|e| dir.join(format!("{name}{e}")))).find(|p| p.is_file()).map(std::path::PathBuf::into_os_string)
    })
}

/// The PATH Windows gives a program started now: the computer's folders, then this account's, as the registry
/// has them, with any `%NAME%` in them filled in. None when neither can be read.
#[cfg(windows)]
pub fn system_path() -> Option<std::ffi::OsString> {
    use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
    let machine = registry_text(HKEY_LOCAL_MACHINE, r"SYSTEM\CurrentControlSet\Control\Session Manager\Environment", "Path");
    let mine = registry_text(HKEY_CURRENT_USER, "Environment", "Path");
    let parts: Vec<std::ffi::OsString> = [machine, mine].into_iter().flatten().filter(|p| !p.is_empty()).collect();
    if parts.is_empty() {
        return None;
    }
    let mut path = std::ffi::OsString::new();
    for (i, p) in parts.iter().enumerate() {
        if i > 0 {
            path.push(";");
        }
        path.push(p);
    }
    Some(path)
}

/// A text value in the registry, with `%NAME%` filled in as the system fills it in.
#[cfg(windows)]
fn registry_text(root: windows_sys::Win32::System::Registry::HKEY, key: &str, value: &str) -> Option<std::ffi::OsString> {
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    use windows_sys::Win32::System::Registry::{RRF_RT_REG_SZ, RegGetValueW};
    let wide = |s: &str| std::ffi::OsStr::new(s).encode_wide().chain([0]).collect::<Vec<u16>>();
    let (key, value) = (wide(key), wide(value));
    let mut bytes: u32 = 0;
    // SAFETY: asked first for the size only (no buffer), then given a buffer of that size, which it writes at most
    unsafe {
        if RegGetValueW(root, key.as_ptr(), value.as_ptr(), RRF_RT_REG_SZ, std::ptr::null_mut(), std::ptr::null_mut(), &mut bytes) != 0 {
            return None;
        }
        /// A value written between the two asks can be longer: it is asked for again, this many times.
        const ASKED_AGAIN: u32 = 4;
        for _ in 0..ASKED_AGAIN {
            let mut buf = vec![0u16; (bytes as usize).div_ceil(2) + 1];
            let mut size = (buf.len() * 2) as u32;
            match RegGetValueW(root, key.as_ptr(), value.as_ptr(), RRF_RT_REG_SZ, std::ptr::null_mut(), buf.as_mut_ptr().cast(), &mut size) {
                0 => {
                    let len = buf.iter().position(|c| *c == 0).unwrap_or(buf.len());
                    return Some(std::ffi::OsString::from_wide(&buf[..len]));
                }
                windows_sys::Win32::Foundation::ERROR_MORE_DATA => bytes = size,
                _ => return None,
            }
        }
        None
    }
}

/// One past the highest descriptor this process can have open: the system gives each new one the lowest number
/// free below its limit on open files, and nothing in airband lowers that limit once descriptors are open.
#[cfg(all(unix, not(target_os = "linux")))]
fn descriptors_end() -> i32 {
    let mut limit = libc::rlimit { rlim_cur: 0, rlim_max: 0 };
    // SAFETY: getrlimit writes only the struct it is given
    let asked = unsafe { libc::getrlimit(libc::RLIMIT_NOFILE, &mut limit) };
    assert_eq!(asked, 0, "the limit on open files is always there to read");
    // and never past the system's own limit for one process, which an unlimited soft limit stands for
    let most = per_process_most();
    i32::try_from(limit.rlim_cur).map_or(most, |soft| soft.min(most))
}

/// The most files one process may have open, whatever its own limit says.
#[cfg(target_os = "macos")]
fn per_process_most() -> i32 {
    let mut most: libc::c_int = 0;
    let mut size = std::mem::size_of::<libc::c_int>();
    // SAFETY: the name ends in a nul, and the value is written into an int of the size it is told
    let asked = unsafe { libc::sysctlbyname(c"kern.maxfilesperproc".as_ptr(), (&raw mut most).cast(), &mut size, std::ptr::null_mut(), 0) };
    assert_eq!(asked, 0, "the system always says how many files a process may have open");
    most
}

#[cfg(all(unix, not(target_os = "linux"), not(target_os = "macos")))]
fn per_process_most() -> i32 {
    i32::MAX
}

/// In the new process, before it becomes the program: every descriptor past the standard three is closed as it
/// does, whether or not the parent marked it.
#[cfg(all(unix, not(target_os = "linux")))]
fn only_the_standard_three(past: i32) {
    for fd in 3..past {
        // SAFETY: fcntl on a number that is no descriptor answers an error and changes nothing
        unsafe {
            let flags = libc::fcntl(fd, libc::F_GETFD);
            if flags >= 0 && flags & libc::FD_CLOEXEC == 0 {
                libc::fcntl(fd, libc::F_SETFD, flags | libc::FD_CLOEXEC);
            }
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};

    /// Run by the test below as the program it starts: says how many sockets it was handed.
    const REPORT: &str = "AIRBAND_TEST_REPORT_SOCKETS";

    #[test]
    fn a_program_started_while_sockets_come_and_go_is_handed_none_of_them() {
        if std::env::var_os(REPORT).is_some() {
            return report_sockets();
        }
        // threads that open and close listeners, and pairs of connected sockets, as fast as they can: each is a socket
        // made at a moment a program may be starting
        let stop = Arc::new(AtomicBool::new(false));
        let churn: Vec<_> = (0..4)
            .map(|_| {
                let stop = stop.clone();
                std::thread::spawn(move || {
                    let mut made = 0u64;
                    while !stop.load(Ordering::Relaxed) {
                        // the system runs short of room for sockets made this fast now and then: one it could
                        // not make is simply not counted
                        made += u64::from(std::net::TcpListener::bind("127.0.0.1:0").is_ok());
                        made += u64::from(std::os::unix::net::UnixStream::pair().is_ok());
                    }
                    made
                })
            })
            .collect();
        let name = format!("{}::a_program_started_while_sockets_come_and_go_is_handed_none_of_them", module_path!().split_once("::").unwrap().1);
        let mut handed = Vec::new();
        const STARTS: usize = 200;
        for _ in 0..STARTS {
            let out = command(std::env::current_exe().unwrap()).args(["--exact", &name, "--test-threads=1", "--nocapture", "-q"]).env(REPORT, "1").output().unwrap();
            assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
            let said = String::from_utf8_lossy(&out.stdout);
            let line = said.lines().find_map(|l| l.strip_prefix("sockets=")).expect("the program said how many sockets it has");
            handed.push(line.parse::<usize>().unwrap());
        }
        stop.store(true, Ordering::Relaxed);
        let made: u64 = churn.into_iter().map(|t| t.join().unwrap()).sum();
        // the sockets really were coming and going all the while
        assert!(made > STARTS as u64 * 10, "only {made} sockets were made");
        assert_eq!(handed.iter().filter(|n| **n > 0).count(), 0, "{} of {STARTS} programs were handed sockets ({made} made meanwhile)", handed.iter().filter(|n| **n > 0).count());
    }

    /// The sockets this process has open, as one line on its output.
    fn report_sockets() {
        let sockets = (0..4096)
            .filter(|fd| {
                let mut stat: libc::stat = unsafe { std::mem::zeroed() };
                // SAFETY: fstat writes only the struct it is given, and answers an error for no descriptor
                unsafe { libc::fstat(*fd, &mut stat) == 0 && stat.st_mode & libc::S_IFMT == libc::S_IFSOCK }
            })
            .count();
        println!("sockets={sockets}");
    }
}

#[cfg(all(test, windows))]
mod windows_tests {
    use super::*;
    use std::os::windows::process::CommandExt;

    /// Run by the test below as the program it starts: says whether it has a console.
    const REPORT: &str = "AIRBAND_TEST_REPORT_CONSOLE";

    #[test]
    fn a_process_knows_whether_it_has_a_console_so_what_it_starts_never_pops_a_window() {
        if std::env::var_os(REPORT).is_some() {
            return println!("console={}", has_console());
        }
        let name = format!("{}::a_process_knows_whether_it_has_a_console_so_what_it_starts_never_pops_a_window", module_path!().split_once("::").unwrap().1);
        let said = |flags: u32| {
            let out = command(std::env::current_exe().unwrap()).args(["--exact", &name, "--test-threads=1", "--nocapture", "-q"]).env(REPORT, "1").creation_flags(flags).output().unwrap();
            String::from_utf8_lossy(&out.stdout).lines().find_map(|l| l.strip_prefix("console=").map(String::from)).expect("the program said whether it has a console")
        };
        use windows_sys::Win32::System::Threading::{CREATE_NO_WINDOW, DETACHED_PROCESS};
        // started with no console at all, as a program with a window of its own starts one: what it starts is
        // given a console with no window
        assert_eq!(said(DETACHED_PROCESS), "false");
        // started with a console that has no window, as the tower is: what it starts shares that console
        assert_eq!(said(CREATE_NO_WINDOW), "true");
    }
}
