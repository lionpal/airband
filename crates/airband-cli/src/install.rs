//! `airband install` / `uninstall`: putting the tower in place and starting it at login.
use crate::config;
use std::path::{Path, PathBuf};

#[cfg(target_os = "macos")]
const LABEL: &str = crate::platform::MAC_NAME;

fn installed_exe() -> PathBuf {
    config::dir().join("bin").join(if cfg!(windows) { "airband.exe" } else { "airband" })
}
#[cfg(target_os = "macos")]
fn plist_path() -> PathBuf {
    config::home().join("Library/LaunchAgents").join(format!("{LABEL}.plist"))
}

/// The lasting path to this binary when a package manager installed it, given where the binary really is. A
/// package manager keeps each version in a folder of its own and points one folder at the current one, so a path
/// through that one still works after it updates airband. The installer's row says how it is asked for that
/// folder (a run that prints the path alone) and where the binary is under it; the caller keeps the path only
/// when it leads to this very binary.
fn packaged_exe(installer: &airband_core::catalog::Installer, real: &Path) -> Option<PathBuf> {
    let (program, args) = installer.lasting.split_first()?;
    let out = airband_io::child::command(program).args(args).stderr(std::process::Stdio::null()).output().ok().filter(|o| o.status.success())?;
    let lasting = PathBuf::from(String::from_utf8(out.stdout).ok()?.trim_end_matches('\n'));
    Some(in_lasting(installer, &lasting, real))
}
/// This binary's place under the package manager's lasting folder.
fn in_lasting(installer: &airband_core::catalog::Installer, lasting: &Path, real: &Path) -> PathBuf {
    lasting.join(&installer.bin).join(real.file_name().unwrap_or_default())
}

pub(crate) fn install() -> Result<(), String> {
    let cfg = config::load()?;
    // a tower of this build must still talk to every phone paired with this computer: one whose phone last spoke
    // a version of the radio protocol it does not read is not put in place, and the one running is left as it is
    refuse_unanswered(&crate::tower::unanswered(&cfg)?)?;
    // the PATH the tower is started with, and what of the programs it is set up to run is
    // not found on it. Each fails when it is needed, which is said here and in `airband status`; it does not stop the
    // rest (the folder of a tool he no longer has may still be here)
    #[cfg(unix)]
    let path = Some({
        let shell = crate::programs::login_shell()?;
        let path = crate::programs::login_path(&shell, &config::home())?;
        let unfound = crate::programs::unfound(&cfg, &path);
        if !unfound.is_empty() {
            println!("{}", crate::programs::missing(&shell, &unfound));
        }
        path.into_string().map_err(|_| "Your PATH has a folder whose name is not text, which airband cannot write down.".to_string())?
    });
    // on Windows the tower takes the PATH the registry has whenever it starts a program
    #[cfg(not(unix))]
    let path = {
        let _ = &cfg;
        None
    };
    // where nothing can keep it running, that is said before anything is put in place
    #[cfg(target_os = "linux")]
    service_manager()?;
    let me = std::env::current_exe().map_err(|e| e.to_string())?;
    let real = airband_io::files::real_path(&me).map_err(|e| format!("where airband runs from ({}) could not be followed: {e}", me.display()))?;
    // a package manager's copy is used where it is, so its updates change what the hooks and the tower run
    let packaged = airband_core::catalog::installers().into_iter().find_map(|i| packaged_exe(&i, &real).filter(|lasting| airband_io::files::real_path(lasting).is_ok_and(|to| to == real)).map(|lasting| (i.name, lasting)));
    let exe = match packaged {
        Some((name, lasting)) => {
            println!("Using {name}\u{2019}s copy at {}. After {name} updates airband, run `airband install` again to restart airband.", lasting.display());
            lasting
        }
        None => {
            // a copy of this binary that a rebuild cannot pull out from under running sessions
            let exe = installed_exe();
            airband_io::files::make_folder(exe.parent().unwrap()).map_err(|e| e.to_string())?;
            if me != exe {
                let tmp = exe.with_extension("new");
                airband_io::files::copy(&me, &tmp).map_err(|e| format!("cannot copy the binary to {}: {e}", exe.display()))?;
                put_in_place(&tmp, &exe)?;
                // and on Windows, the program that starts it with no window, from beside this one
                #[cfg(windows)]
                {
                    let (from, to) = (me.with_file_name(LAUNCHER), exe.with_file_name(LAUNCHER));
                    let tmp = to.with_extension("new");
                    airband_io::files::copy(&from, &tmp).map_err(|e| format!("cannot copy {} to {}: {e}", from.display(), to.display()))?;
                    put_in_place(&tmp, &to)?;
                }
            }
            exe
        }
    };
    // each harness that needs something set up on this machine to report to the tower gets it
    for line in crate::adapters::install(&exe)? {
        println!("{line}");
    }
    // airband's MCP server in each tool's own settings, so its agents can send him files (and, while messages
    // between computers are on, ask agents on his other computers: the server lists those tools only then)
    for line in crate::adapters::mcp_servers::set_all(true, &exe).said {
        println!("{line}");
    }
    start_at_login(&Start { exe, path })
}

/// What the tower is started with at login: this program, and on unix the PATH it is given.
struct Start {
    exe: PathBuf,
    #[cfg_attr(windows, allow(dead_code, reason = "the tower takes Windows' own PATH when it starts a program"))]
    path: Option<String>,
}
impl Start {
    /// The PATH it is given, where it is given one.
    #[cfg(unix)]
    fn path(&self) -> Result<&str, String> {
        self.path.as_deref().ok_or_else(|| "airband has no PATH to start with".to_string())
    }
}

/// The new copy takes the place of the one there. On Windows a program that is running (the tower, a hook) cannot
/// be written over or removed, but it can be renamed: it is moved aside, to be removed the next time this runs,
/// when nothing runs it any more.
fn put_in_place(new: &Path, exe: &Path) -> Result<(), String> {
    #[cfg(windows)]
    {
        let dir = exe.parent().unwrap_or(Path::new("."));
        let aside_as = format!("{}.old-", exe.file_stem().unwrap_or_default().to_string_lossy());
        // the ones an earlier install moved aside: gone now unless still running, and then next time
        for old in airband_io::files::entries(dir).unwrap_or_default() {
            if old.file_name().is_some_and(|n| n.to_string_lossy().starts_with(&aside_as)) {
                airband_io::files::remove(&old).ok();
            }
        }
        if airband_io::files::move_to(new, exe).is_ok() {
            return Ok(());
        }
        let aside = dir.join(format!("{aside_as}{}.exe", config::random_hex(4)));
        airband_io::files::move_to(exe, &aside).map_err(|e| format!("cannot move the copy of airband that is running out of the way ({}): {e}", exe.display()))?;
    }
    airband_io::files::move_to(new, exe).map_err(|e| e.to_string())
}

/// Text as it is written inside an XML element: a folder or PATH with `&` or `<` in it stays what it is.
#[cfg(any(target_os = "macos", windows, test))]
fn xml_text(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

#[cfg(target_os = "macos")]
fn start_at_login(start: &Start) -> Result<(), String> {
    let (exe, path) = (start.exe.as_path(), start.path()?);
    let log = config::dir().join("airband.log");
    // the tower finds the coding tools where his terminal does: by his login shell's PATH (`programs::login_path`),
    // never the PATH of whatever ran this, which over ssh leaves out the folders his shell adds
    let plist = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>Label</key><string>{LABEL}</string>
  <key>ProgramArguments</key><array><string>{exe}</string><string>run</string></array>
  <key>EnvironmentVariables</key><dict><key>PATH</key><string>{path}</string></dict>
  <key>RunAtLoad</key><true/><key>KeepAlive</key><true/>
  <key>StandardOutPath</key><string>{log}</string><key>StandardErrorPath</key><string>{log}</string>
</dict></plist>
"#,
        exe = xml_text(&exe.display().to_string()),
        log = xml_text(&log.display().to_string()),
        path = xml_text(path),
    );
    airband_io::files::make_folder(plist_path().parent().unwrap()).map_err(|e| e.to_string())?;
    airband_io::files::write_atomic(&plist_path(), plist).map_err(|e| e.to_string())?;
    let uid = unsafe { libc::getuid() };
    // the one running is stopped first; one not running answers with an error, which is no trouble here, and
    // launchctl that cannot be run at all is said by the start below
    airband_io::child::command(crate::platform::LAUNCHCTL).args(["bootout", &format!("gui/{uid}/{LABEL}")]).output().ok();
    // stopping the old one takes a moment, and starting before it has gone fails ("Input/output error"): this left
    // the tower down for some minutes once. Try again until it takes.
    let start = || airband_io::child::command(crate::platform::LAUNCHCTL).args(["bootstrap", &format!("gui/{uid}"), &plist_path().display().to_string()]).output().map_err(|e| e.to_string());
    /// How many times, and how far apart, the start is tried again: four seconds in all.
    const TRIES: u32 = 8;
    const APART: std::time::Duration = std::time::Duration::from_millis(500);
    let mut out = start()?;
    for _ in 0..TRIES {
        if out.status.success() {
            break;
        }
        std::thread::sleep(APART);
        out = start()?;
    }
    if !out.status.success() {
        return Err(format!("airband could not be set to start at login: {}", String::from_utf8_lossy(&out.stderr).trim()));
    }
    println!("airband is running, and starts again when you log in. Its log: {}", log.display());
    Ok(())
}

#[cfg(target_os = "linux")]
const UNIT: &str = "airband.service";
#[cfg(target_os = "linux")]
fn unit_path() -> PathBuf {
    let own = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).filter(|p| p.is_absolute());
    own.unwrap_or_else(|| config::home().join(".config")).join("systemd/user").join(UNIT)
}
/// Run systemd's control for this account's own services. What it said is the reason when it would not.
#[cfg(target_os = "linux")]
fn systemctl(args: &[&str]) -> Result<(), String> {
    let mut cmd = airband_io::child::command(crate::platform::SYSTEMCTL);
    // over ssh or su the session may not name the folder the account's manager listens in: it is always this one
    if std::env::var_os("XDG_RUNTIME_DIR").is_none() {
        cmd.env("XDG_RUNTIME_DIR", format!("/run/user/{}", unsafe { libc::getuid() }));
    }
    let out = cmd.arg("--user").args(args).output().map_err(|e| format!("{} could not be run: {e}", crate::platform::SYSTEMCTL))?;
    if out.status.success() { Ok(()) } else { Err(String::from_utf8_lossy(&out.stderr).trim().to_string()) }
}
/// Is there a manager of this account's own services to keep the tower running?
#[cfg(target_os = "linux")]
fn service_manager() -> Result<(), String> {
    systemctl(&["show-environment"]).map_err(|why| {
        let me = std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_else(|_| "airband".into());
        format!("airband was not installed, and nothing was changed. It is kept running by systemd for your account, which did not answer here: {why}\nLog in as yourself (not with su or sudo) and try again, or keep it running yourself:  \"{me}\" run")
    })
}
/// A value as a systemd unit takes it between double quotes, with none of it read as anything but itself.
#[cfg(target_os = "linux")]
fn unit_text(text: &str) -> String {
    text.replace('\\', "\\\\").replace('"', "\\\"").replace('%', "%%")
}
#[cfg(target_os = "linux")]
fn unit(exe: &Path, path: &str, log: &Path) -> String {
    // in a command a `$` starts a variable; in a setting of the environment it does not
    let exe = unit_text(&exe.display().to_string()).replace('$', "$$");
    let log = log.display().to_string().replace('%', "%%");
    format!("[Unit]\nDescription=airband\n\n[Service]\nExecStart=\"{exe}\" run\nEnvironment=\"PATH={}\"\nRestart=always\nRestartSec=2\nStandardOutput=append:{log}\nStandardError=append:{log}\n\n[Install]\nWantedBy=default.target\n", unit_text(path))
}
#[cfg(target_os = "linux")]
fn start_at_login(start: &Start) -> Result<(), String> {
    let (exe, path) = (start.exe.as_path(), start.path()?);
    let log = config::dir().join("airband.log");
    airband_io::files::make_folder(unit_path().parent().unwrap()).map_err(|e| e.to_string())?;
    airband_io::files::write_atomic(&unit_path(), unit(exe, path, &log)).map_err(|e| e.to_string())?;
    let cannot = |why: String| format!("airband could not be set to start at login: {why}");
    systemctl(&["daemon-reload"]).map_err(cannot)?;
    systemctl(&["enable", UNIT]).map_err(cannot)?;
    systemctl(&["restart", UNIT]).map_err(cannot)?;
    // a server is logged out of: without this, systemd stops the account's services when its last session ends
    let lingers = airband_io::child::command(crate::platform::LOGINCTL).arg("enable-linger").output().is_ok_and(|o| o.status.success());
    println!("airband is running, and starts again {}. Its log: {}", if lingers { "with this computer" } else { "when you log in" }, log.display());
    if !lingers {
        println!("It stops when you log out. To keep it running:  sudo loginctl enable-linger $USER");
    }
    Ok(())
}

/// What Windows starts at sign-in: it runs the tower beside it with no window (`launcher.rs`).
#[cfg(windows)]
const LAUNCHER: &str = "airbandw.exe";
/// The task Windows' task scheduler keeps the tower in.
#[cfg(windows)]
const TASK: &str = "airband";

/// The task that starts airband each time he signs in to Windows, as the task scheduler reads it: started by his
/// own sign-in, as him, with no more rights than he has; on battery too, for as long as it runs, and again a
/// minute after it fails. At the priority his own programs run at (4): the task scheduler's usual 7 is below
/// normal, for the processor and the disk, so anything else busy (a build, a model training) left the tower,
/// and every agent it starts, waiting seconds to answer a hook.
#[cfg(any(windows, test))]
fn task_xml(launcher: &Path, sid: &str, dir: &Path) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo><Description>airband: your phone's line to the coding agents on this computer</Description></RegistrationInfo>
  <Triggers><LogonTrigger><Enabled>true</Enabled><UserId>{sid}</UserId></LogonTrigger></Triggers>
  <Principals><Principal id="Author"><UserId>{sid}</UserId><LogonType>InteractiveToken</LogonType><RunLevel>LeastPrivilege</RunLevel></Principal></Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <AllowHardTerminate>true</AllowHardTerminate>
    <StartWhenAvailable>true</StartWhenAvailable>
    <RunOnlyIfNetworkAvailable>false</RunOnlyIfNetworkAvailable>
    <IdleSettings><StopOnIdleEnd>false</StopOnIdleEnd><RestartOnIdle>false</RestartOnIdle></IdleSettings>
    <AllowStartOnDemand>true</AllowStartOnDemand>
    <Enabled>true</Enabled>
    <Hidden>false</Hidden>
    <RunOnlyIfIdle>false</RunOnlyIfIdle>
    <WakeToRun>false</WakeToRun>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
    <Priority>4</Priority>
    <RestartOnFailure><Interval>PT1M</Interval><Count>999</Count></RestartOnFailure>
  </Settings>
  <Actions Context="Author"><Exec><Command>{launcher}</Command><WorkingDirectory>{dir}</WorkingDirectory></Exec></Actions>
</Task>
"#,
        sid = xml_text(sid),
        launcher = xml_text(&launcher.display().to_string()),
        dir = xml_text(&dir.display().to_string()),
    )
}

/// Run the task scheduler. What it said is the reason when it would not.
#[cfg(windows)]
fn schtasks(args: &[&str]) -> Result<(), String> {
    let out = airband_io::child::command(crate::platform::schtasks()).args(args).output().map_err(|e| format!("the task scheduler could not be run: {e}"))?;
    if out.status.success() { Ok(()) } else { Err(String::from_utf8_lossy(&out.stderr).trim().to_string()) }
}

#[cfg(windows)]
fn start_at_login(start: &Start) -> Result<(), String> {
    let exe = start.exe.as_path();
    let log = config::dir().join("airband.log");
    let launcher = exe.with_file_name(LAUNCHER);
    if !launcher.is_file() {
        return Err(format!("{LAUNCHER} is not beside airband ({}), so Windows has nothing to start it with. Download airband again.", launcher.display()));
    }
    let sid = crate::win::user_sid()?;
    // the task scheduler reads its file as UTF-16, as the file says
    let xml = task_xml(&launcher, &sid, &config::dir());
    let mut bytes = vec![0xFF, 0xFE];
    bytes.extend(xml.encode_utf16().flat_map(u16::to_le_bytes));
    let file = config::dir().join(format!("task-{}.xml", config::random_hex(4)));
    airband_io::files::write_atomic(&file, bytes).map_err(|e| e.to_string())?;
    let made = schtasks(&["/Create", "/F", "/TN", TASK, "/XML", &file.display().to_string()]);
    airband_io::files::remove(&file).ok();
    made.map_err(|why| format!("airband could not be set to start when you sign in: {why}"))?;
    /// How long the one stopped is given to end before the new one starts.
    const ENDING: std::time::Duration = std::time::Duration::from_millis(500);
    // the one running is stopped (its launcher, and with it the tower), and the one just put in place started
    schtasks(&["/End", "/TN", TASK]).ok();
    std::thread::sleep(ENDING);
    schtasks(&["/Run", "/TN", TASK]).map_err(|why| format!("airband is set to start when you sign in, but did not start now: {why}"))?;
    println!("airband is running, and starts again when you sign in to Windows. Its log: {}", log.display());
    Ok(())
}

pub(crate) fn uninstall() -> Result<(), String> {
    crate::adapters::uninstall()?;
    for line in crate::adapters::mcp_servers::set_all(false, Path::new("")).said {
        println!("{line}");
    }
    stop_at_login()?;
    println!("airband is stopped and will not start at login. Your coding tools no longer report to it.");
    Ok(())
}

/// Stop the tower and take away what starts it at login: one function of the same form on every system.
#[cfg(target_os = "macos")]
fn stop_at_login() -> Result<(), String> {
    {
        let uid = unsafe { libc::getuid() };
        let service = format!("gui/{uid}/{LABEL}");
        // one not running cannot be stopped, and that is no error: whether it is still loaded after is the fact
        airband_io::child::command(crate::platform::LAUNCHCTL).args(["bootout", &service]).output().map_err(|e| format!("could not run launchctl: {e}"))?;
        let loaded = airband_io::child::command(crate::platform::LAUNCHCTL).args(["print", &service]).output().is_ok_and(|o| o.status.success());
        stopped(loaded, airband_io::files::remove(&plist_path()))
    }
}
#[cfg(target_os = "linux")]
fn stop_at_login() -> Result<(), String> {
    if unit_path().exists() {
        systemctl(&["disable", "--now", UNIT]).map_err(|why| format!("airband could not be stopped: {why}"))?;
        airband_io::files::remove(&unit_path()).map_err(|e| format!("airband is stopped, but its start-at-login file could not be removed ({e}): {}", unit_path().display()))?;
        systemctl(&["daemon-reload"])?;
    }
    Ok(())
}
#[cfg(windows)]
fn stop_at_login() -> Result<(), String> {
    if schtasks(&["/Query", "/TN", TASK]).is_ok() {
        schtasks(&["/End", "/TN", TASK]).ok();
        schtasks(&["/Delete", "/TN", TASK, "/F"]).map_err(|why| format!("airband could not be taken out of what starts when you sign in: {why}"))?;
    }
    Ok(())
}

/// Whether airband can say it is stopped and will not start at login: only when the system no longer has it
/// loaded and its start-at-login file is gone. Either left is said.
#[cfg(target_os = "macos")]
fn stopped(still_loaded: bool, removed: std::io::Result<()>) -> Result<(), String> {
    if still_loaded {
        return Err("airband is still running: the system would not stop it. Try again, or log out and in.".into());
    }
    removed.map_err(|e| format!("airband is stopped, but its start-at-login file could not be removed ({e}): {}", plist_path().display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_os = "macos")]
    #[test]
    fn stopped_is_said_only_when_it_is_unloaded_and_its_file_is_gone() {
        assert!(stopped(false, Ok(())).is_ok());
        assert!(stopped(true, Ok(())).is_err());
        assert!(stopped(false, Err(std::io::Error::other("busy"))).is_err());
    }

    #[test]
    fn a_packaged_binary_is_used_from_the_path_that_outlives_an_update() {
        let installer = airband_core::catalog::installers().into_iter().next().expect("this build compiles an installer row in");
        assert!(!installer.lasting.is_empty() && !installer.install.is_empty());
        let lasting = Path::new("/pm/opt/airband");
        assert_eq!(in_lasting(&installer, lasting, Path::new("/pm/Cellar/airband/0.1.1/bin/airband")), lasting.join(&installer.bin).join("airband"));
    }
}

#[cfg(all(test, target_os = "linux"))]
mod unit_tests {
    #[test]
    fn a_folder_with_marks_in_it_is_written_as_itself() {
        let unit = super::unit(std::path::Path::new("/home/a b/100%/$x/airband"), "/usr/bin:/home/\"q\"", std::path::Path::new("/home/a b/log"));
        assert!(unit.contains("ExecStart=\"/home/a b/100%%/$$x/airband\" run\n"), "{unit}");
        assert!(unit.contains("Environment=\"PATH=/usr/bin:/home/\\\"q\\\"\"\n"), "{unit}");
    }
}

#[cfg(test)]
mod xml_tests {
    #[test]
    fn a_path_with_markup_in_it_is_written_as_text() {
        assert_eq!(super::xml_text("/Users/a&b/<bin>"), "/Users/a&amp;b/&lt;bin&gt;");
    }

    #[test]
    fn the_sign_in_task_names_the_launcher_and_the_account_as_text() {
        let xml = super::task_xml(std::path::Path::new(r"C:\Users\a&b\.airband\bin\airbandw.exe"), "S-1-5-21-1-2-3-1001", std::path::Path::new(r"C:\Users\a&b\.airband"));
        assert!(xml.contains(r"<Command>C:\Users\a&amp;b\.airband\bin\airbandw.exe</Command>"), "{xml}");
        assert_eq!(xml.matches("<UserId>S-1-5-21-1-2-3-1001</UserId>").count(), 2);
        assert!(xml.contains("<ExecutionTimeLimit>PT0S</ExecutionTimeLimit>") && xml.contains("<LogonType>InteractiveToken</LogonType>"));
        assert!(xml.contains("<Priority>4</Priority>"), "the priority of his own programs, not the scheduler's below-normal 7");
    }
}

/// Why this build is not put in place of the tower: the phones it could not talk to, each by name with the
/// version of the radio protocol it last spoke.
fn refuse_unanswered(unanswered: &[(String, u32)]) -> Result<(), String> {
    if unanswered.is_empty() {
        return Ok(());
    }
    let speaks = airband_core::radio::SPEAKS;
    let phones: Vec<String> = unanswered.iter().map(|(name, v)| format!("{name} (version {v})")).collect();
    Err(format!(
        "This airband speaks versions {} to {} of the radio protocol, and {} last spoke another: it could not talk to {}. Update the app there first, or install an airband that still speaks it. The airband running now is left as it is.",
        speaks.oldest,
        speaks.newest,
        phones.join(", "),
        if unanswered.len() == 1 { "it" } else { "them" }
    ))
}

