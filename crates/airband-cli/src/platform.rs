//! The operating system's own programs airband runs, each by its full path so a program of the same name earlier
//! on his PATH is never run in its place. These are the system's, not a coding tool's or a service's: they are
//! not catalogue rows.

/// The service manager that keeps the tower running (macOS).
#[cfg(target_os = "macos")]
pub(crate) const LAUNCHCTL: &str = "/bin/launchctl";
/// The service manager that keeps the tower running, and the one that keeps an account's services going when it
/// has no session (Linux).
#[cfg(target_os = "linux")]
pub(crate) const SYSTEMCTL: &str = "/usr/bin/systemctl";
/// Starts a program as a service of its own, so it outlives the tower's (the update's watcher).
#[cfg(target_os = "linux")]
pub(crate) const SYSTEMD_RUN: &str = "/usr/bin/systemd-run";
#[cfg(target_os = "linux")]
pub(crate) const LOGINCTL: &str = "/usr/bin/loginctl";
/// Process status: when a process started, to tell a process from a later one given the same number.
#[cfg(unix)]
pub(crate) const PS: &str = "/bin/ps";
/// Unpacks a downloaded program: a `.tar.gz`, and on Windows a `.zip` too.
#[cfg(unix)]
pub(crate) fn tar() -> std::path::PathBuf {
    std::path::PathBuf::from("/usr/bin/tar")
}
/// Unpacks a downloaded program: Windows' own copy (bsdtar), which reads a `.zip` as well as a `.tar.gz`.
#[cfg(windows)]
pub(crate) fn tar() -> std::path::PathBuf {
    let root = std::env::var_os("SystemRoot").map(std::path::PathBuf::from).unwrap_or_else(|| std::path::PathBuf::from(r"C:\Windows"));
    root.join("System32").join("tar.exe")
}
/// Runs one command line.
#[cfg(unix)]
pub(crate) const SH: &str = "/bin/sh";
/// The computer's name as he set it (macOS).
#[cfg(unix)]
pub(crate) const SCUTIL: &str = "/usr/sbin/scutil";
/// The computer's short host name.
#[cfg(unix)]
pub(crate) const HOSTNAME: &str = "/bin/hostname";
/// The login keychain (macOS).
pub(crate) const SECURITY: &str = "/usr/bin/security";

/// airband's own name on a Mac: the label the tower runs under in launchd, and the service its keys are kept
/// under in the keychain.
#[cfg(target_os = "macos")]
pub(crate) const MAC_NAME: &str = "dev.airband.tower";

/// When process `pid` started, in seconds since 1970 (UTC), as the system says: what tells it from a later
/// process given the same number. None when there is no such process.
#[cfg(unix)]
pub(crate) fn started(pid: u32) -> Option<u64> {
    started_all(&[pid]).remove(&pid)
}

/// When each of these processes started, as [`started`] says, asked of the system once for all of them. A
/// process that is not there is not in the answer.
#[cfg(unix)]
pub(crate) fn started_all(pids: &[u32]) -> std::collections::HashMap<u32, u64> {
    if pids.is_empty() {
        return Default::default();
    }
    let list = pids.iter().map(u32::to_string).collect::<Vec<_>>().join(",");
    // ps says nothing of a process that is not there, and its status does not say which were
    let Ok(out) = airband_io::child::command(PS).args(["-p", &list, "-o", "pid=,lstart="]).env("LC_ALL", "C").env("TZ", "UTC").output() else { return Default::default() };
    // a number it does not take at all (past the system's highest) stops the whole question, and it says so: then
    // each is asked alone, so one such number never hides the others
    if !out.status.success() && !out.stderr.is_empty() && pids.len() > 1 {
        return pids.iter().filter_map(|pid| Some((*pid, started(*pid)?))).collect();
    }
    started_in(&String::from_utf8_lossy(&out.stdout))
}
/// `ps -o pid=,lstart=` read: each line a process's number, then when it started.
#[cfg(unix)]
fn started_in(said: &str) -> std::collections::HashMap<u32, u64> {
    said.lines().filter_map(|line| {
        let line = line.trim_start();
        let (pid, at) = line.split_once(char::is_whitespace)?;
        Some((pid.parse().ok()?, lstart(at)?))
    }).collect()
}

/// The processes this one runs under, its parent first, as the system says: what tells the tower which of its
/// agents ran a command (`airband send`), by a session's own process among them.
#[cfg(unix)]
pub(crate) fn ancestors() -> Vec<u32> {
    let Ok(out) = airband_io::child::command(PS).args(["-A", "-o", "pid=,ppid="]).env("LC_ALL", "C").output() else { return Vec::new() };
    let parents: std::collections::HashMap<u32, u32> = String::from_utf8_lossy(&out.stdout).lines().filter_map(|line| {
        let mut it = line.split_whitespace();
        Some((it.next()?.parse().ok()?, it.next()?.parse().ok()?))
    }).collect();
    let mut chain = Vec::new();
    let mut at = std::process::id();
    while let Some(&parent) = parents.get(&at) {
        // the system's first process, or one seen already, ends it
        if parent <= 1 || chain.contains(&parent) || chain.len() > 64 {
            break;
        }
        chain.push(parent);
        at = parent;
    }
    chain
}
/// The processes this one runs under, its parent first (Windows).
#[cfg(windows)]
pub(crate) fn ancestors() -> Vec<u32> {
    crate::win::ancestors()
}

#[cfg(windows)]
pub(crate) fn started(pid: u32) -> Option<u64> {
    crate::win::started(pid).and_then(|at| at.checked_sub(EPOCH_AS_FILETIME)).map(|t| t / 10_000_000)
}
/// 1970-01-01 as a Windows FILETIME (tenths of a microsecond since 1601).
#[cfg(windows)]
pub(crate) const EPOCH_AS_FILETIME: u64 = 116_444_736_000_000_000;

/// The task scheduler, which starts the tower at sign-in (Windows): the system's own copy.
#[cfg(windows)]
pub(crate) fn schtasks() -> std::path::PathBuf {
    let root = std::env::var_os("SystemRoot").map(std::path::PathBuf::from).unwrap_or_else(|| std::path::PathBuf::from(r"C:\Windows"));
    root.join("System32").join("schtasks.exe")
}

/// When this computer last started, in seconds since 1970 (UTC), as the system says. None when it cannot be
/// asked.
#[cfg(target_os = "macos")]
pub(crate) fn booted_at() -> Option<u64> {
    let mut at = libc::timeval { tv_sec: 0, tv_usec: 0 };
    let mut size = std::mem::size_of::<libc::timeval>();
    // SAFETY: the name is a nul-ended string, and `at` is this frame's own, of the size given
    let asked = unsafe { libc::sysctlbyname(c"kern.boottime".as_ptr(), (&raw mut at).cast(), &raw mut size, std::ptr::null_mut(), 0) };
    (asked == 0).then(|| u64::try_from(at.tv_sec).ok()).flatten()
}
#[cfg(target_os = "linux")]
pub(crate) fn booted_at() -> Option<u64> {
    let stat = airband_io::files::read_text(std::path::Path::new("/proc/stat")).ok()??;
    stat.lines().find_map(|l| l.strip_prefix("btime ")).and_then(|t| t.trim().parse().ok())
}
#[cfg(windows)]
pub(crate) fn booted_at() -> Option<u64> {
    // SAFETY: asks the system how long it has been running, and changes nothing
    let up = unsafe { windows_sys::Win32::System::SystemInformation::GetTickCount64() } / 1000;
    airband_core::clock::now_secs().checked_sub(up)
}
#[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
pub(crate) fn booted_at() -> Option<u64> {
    None
}

/// How many seconds east of UTC this computer's clock is at moment `at` (seconds since 1970): for saying a moment
/// in his time. Nought when it cannot be asked.
#[cfg(unix)]
pub(crate) fn zone_offset(at: u64) -> i64 {
    let Ok(t) = libc::time_t::try_from(at) else { return 0 };
    // SAFETY: `tm` is this frame's own, and filled in by the call
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    if unsafe { libc::localtime_r(&t, &mut tm) }.is_null() {
        return 0;
    }
    tm.tm_gmtoff
}
#[cfg(windows)]
pub(crate) fn zone_offset(at: u64) -> i64 {
    crate::win::zone_offset(at)
}

/// A start time in the form `ps -o lstart=` gives it in the C locale at UTC (`Sun Nov 22 10:01:02 2026`), read
/// as seconds since 1970. Anything not in that form is None: never read as some other time.
pub(crate) fn lstart(text: &str) -> Option<u64> {
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let parts: Vec<&str> = text.split_whitespace().collect();
    let [_weekday, month, day, time, year] = parts.as_slice() else { return None };
    let month = MONTHS.iter().position(|m| m == month)? as i64 + 1;
    let (day, year): (i64, i64) = (day.parse().ok()?, year.parse().ok()?);
    let hms: Vec<u64> = time.split(':').map(|n| n.parse().ok()).collect::<Option<_>>()?;
    let [h, m, s] = hms.as_slice() else { return None };
    if !(1..=31).contains(&day) || *h > 23 || *m > 59 || *s > 60 {
        return None;
    }
    // days from 1970-01-01 to this date (Howard Hinnant's days_from_civil)
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if month > 2 { month - 3 } else { month + 9 }) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    u64::try_from(days).ok().map(|d| d * 86_400 + h * 3600 + m * 60 + s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn when_each_process_started_is_asked_once_for_all_and_one_not_there_is_left_out() {
        let said = "    1 Sun Nov 22 10:01:02 2026\n  4321 Sun Nov 22 10:01:03 2026\nnot a line\n";
        let read = started_in(said);
        assert_eq!((read.len(), read.get(&1), read.get(&4321).map(|at| at - read[&1])), (2, lstart("Sun Nov 22 10:01:02 2026").as_ref(), Some(1)));
        // this process, asked with one that cannot be there: it is still found
        let me = std::process::id();
        let both = started_all(&[me, u32::MAX - 1]);
        assert!(both.contains_key(&me) && both.len() == 1, "{both:?}");
        assert!(started_all(&[]).is_empty());
    }

    #[test]
    fn a_start_time_is_read_as_the_moment_it_names_and_anything_else_as_none() {
        assert_eq!(lstart("Thu Jan  1 00:00:00 1970"), Some(0));
        assert_eq!(lstart("Sun Nov 22 10:01:02 2026"), Some(1_795_341_662));
        assert_eq!(lstart("  Sun   Nov 22 10:01:02 2026\n"), lstart("Sun Nov 22 10:01:02 2026"), "spacing is not what it says");
        assert_eq!(lstart("Sun Nov 22 10:01:02"), None);
        assert_eq!(lstart("start 11"), None);
        assert_eq!(lstart(""), None);
    }

    #[cfg(unix)]
    #[test]
    fn this_process_has_a_start_time() {
        assert!(started(std::process::id()).is_some());
    }
}
