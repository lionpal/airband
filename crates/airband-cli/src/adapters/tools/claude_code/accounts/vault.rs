//! Where logins are kept. On a Mac, the keychain, through /usr/bin/security exactly as Claude Code uses it, so
//! Claude Code's own access to its item never changes (an item written another way would make Claude Code ask
//! him for permission). Elsewhere, files (`Files`). The tests keep them in memory instead, so no real login is
//! ever touched.
use super::Res;
use crate::config;
use std::io::Write;
use std::process::{Command, Stdio};

/// A place that keeps one secret per service and account.
pub(super) trait Vault: Send + Sync {
    /// The secret, or nothing when there is no such item.
    fn read(&self, service: &str, account: &str) -> Res<Option<String>>;
    /// Keep it, and read it back to be sure it was kept.
    fn write(&self, service: &str, account: &str, data: &str) -> Res<()>;
    /// Take an item out. One that is not there is already out.
    fn delete(&self, service: &str, account: &str) -> Res<()>;
}

/// The login keychain.
pub(super) struct Keychain;

/// What `security` ends with when the item asked for is not there (`errSecItemNotFound`).
const ITEM_NOT_FOUND: i32 = 44;

/// `security`, run as the user it really is: the login keychain is found through the home folder, and with
/// HOME pointed anywhere else `security` finds no keychain and waits for ever on a dialog.
/// The keychain file the end-to-end suites make for a run of their own (`AIRBAND_STAND_IN_KEYCHAIN`), in place of
/// his login keychain: read only by a build with the `stand-ins` feature. Nothing for the airband he installs,
/// which always uses his login keychain.
#[cfg(not(test))]
fn stand_in_keychain() -> Option<String> {
    crate::adapters::stand_in("AIRBAND_STAND_IN_KEYCHAIN")
}

/// The keychain file every `security` call names. Under test, the one the test made for itself
/// ([`tests_keychain::set`]), and a test that names none is stopped before `security` runs: no test ever reads or
/// writes his login keychain.
fn keychain_file() -> Option<String> {
    #[cfg(test)]
    return Some(tests_keychain::get().expect("a test keeps logins in a keychain file of its own (accounts::vault::tests_keychain::set)"));
    #[cfg(not(test))]
    stand_in_keychain()
}

/// The keychain file a test keeps logins in, named for its own thread.
#[cfg(test)]
pub(crate) mod tests_keychain {
    thread_local!(static FILE: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) });
    pub(crate) fn set(file: String) {
        FILE.with(|f| *f.borrow_mut() = Some(file));
    }
    pub(crate) fn get() -> Option<String> {
        FILE.with(|f| f.borrow().clone())
    }
}

fn security() -> Command {
    // by its full path: the tower runs with his terminal's PATH, and every login goes to this program
    let mut c = airband_io::child::command(crate::platform::SECURITY);
    if let Some(a) = config::account().filter(|a| !a.home.is_empty()) {
        c.env("HOME", a.home);
    }
    c.stdin(Stdio::null());
    c
}

impl Vault for Keychain {
    fn read(&self, service: &str, account: &str) -> Res<Option<String>> {
        let out = security().args(["find-generic-password", "-a", account, "-s", service, "-w"]).args(keychain_file()).stderr(Stdio::piped()).output().map_err(|e| e.to_string())?;
        if !out.status.success() {
            // `security` exits with ITEM_NOT_FOUND when there is no such item (errSecItemNotFound)
            return if out.status.code() == Some(ITEM_NOT_FOUND) { Ok(None) } else { Err(format!("the keychain would not give {service} ({})", out.status)) };
        }
        let s = String::from_utf8_lossy(&out.stdout).trim_end_matches('\n').to_string();
        // `security -w` prints anything that is not plain text as hex
        if !s.is_empty()
            && let Some(t) = airband_core::encode::unhex(&s).and_then(|b| String::from_utf8(b).ok()).filter(|t| t.starts_with('{'))
        {
            return Ok(Some(t));
        }
        Ok(Some(s))
    }
    fn write(&self, service: &str, account: &str, data: &str) -> Res<()> {
        let line = add_line(service, account, data, keychain_file().as_deref())?;
        // On standard input, so the login is never in the process list. `security -i` takes a line of about 4 KB
        // at most (the login goes as quoted text, half the size of hex). An item already past that is one Claude
        // Code itself writes as an argument, where other programs he runs can see it for a moment, every time it
        // refreshes it: that one is written the same way, and so is no more seen than it already is. Any other
        // that would not fit is not handed over at all.
        let status = if line.len() <= LONGEST_LINE {
            let mut child = security().arg("-i").stdin(Stdio::piped()).stdout(Stdio::null()).spawn().map_err(|e| e.to_string())?;
            child.stdin.take().expect("piped").write_all(line.as_bytes()).map_err(|e| e.to_string())?;
            child.wait().map_err(|e| e.to_string())?
        } else if self.read(service, account)?.is_some_and(|now| add_line(service, account, &now, keychain_file().as_deref()).is_ok_and(|l| l.len() > LONGEST_LINE)) {
            let hex = airband_core::encode::hex(data.as_bytes());
            security().args(["add-generic-password", "-U", "-a", account, "-s", service, "-X", &hex]).args(keychain_file()).stdout(Stdio::null()).stderr(Stdio::null()).status().map_err(|e| e.to_string())?
        } else {
            return Err("This login is too long for airband to put in the keychain without other programs on this computer being able to see it for a moment, so nothing was changed.".into());
        };
        if !status.success() {
            return Err(format!("the keychain would not keep {service} ({status})"));
        }
        match self.read(service, account)? {
            Some(back) if back == data => Ok(()),
            _ => Err(format!("the keychain did not keep {service}")),
        }
    }
    fn delete(&self, service: &str, account: &str) -> Res<()> {
        let status = security().args(["delete-generic-password", "-a", account, "-s", service]).args(keychain_file()).stdout(Stdio::null()).stderr(Stdio::null()).status().map_err(|e| format!("could not ask the keychain: {e}"))?;
        // `security` ends with 44 for an item that is not there
        match status.code() {
            Some(0 | ITEM_NOT_FOUND) => Ok(()),
            _ => Err(format!("the keychain did not delete it ({status})")),
        }
    }
}

/// Where logins are kept on a computer with no keychain Claude Code uses (Linux, Windows): Claude Code keeps its
/// own in a file, `.credentials.json`, in a folder; a service here is that folder. Saved logins, the one service
/// that is airband's own (`saved`), are sealed in one file in airband's folder (`crate::vault::seal_apart`), never
/// kept in the clear.
pub(super) struct Files {
    /// The service saved logins are kept under.
    pub(super) saved: String,
    /// The sealed file that holds them.
    pub(super) sealed: std::path::PathBuf,
}

/// What the sealed logins are sealed as: never to be opened as anything else.
const SEALED_AS: &[u8] = b"airband.claude-logins/1";

impl Files {
    /// Claude Code's own login file in the folder `service` names.
    fn login_file(&self, service: &str) -> std::path::PathBuf {
        std::path::Path::new(service).join(super::row("credentials_file"))
    }
    fn logins(&self) -> Res<std::collections::BTreeMap<String, String>> {
        let Some(sealed) = airband_io::files::read_bytes(&self.sealed).map_err(|e| format!("cannot read the saved logins: {e}"))? else { return Ok(Default::default()) };
        let plain = crate::vault::open_apart(&sealed, SEALED_AS).map_err(|e| format!("the saved logins cannot be opened: {e}"))?;
        serde_json::from_slice(&plain).map_err(|_| "the saved logins cannot be read".to_string())
    }
    fn put_logins(&self, logins: &std::collections::BTreeMap<String, String>) -> Res<()> {
        let sealed = crate::vault::seal_apart(&serde_json::to_vec(logins).map_err(|e| e.to_string())?, SEALED_AS).map_err(|e| format!("the saved logins could not be sealed: {e}"))?;
        config::write_private(&self.sealed, sealed).map_err(|e| format!("cannot write the saved logins: {e}"))
    }
}

impl Vault for Files {
    fn read(&self, service: &str, account: &str) -> Res<Option<String>> {
        if service == self.saved {
            return Ok(self.logins()?.remove(account));
        }
        let file = self.login_file(service);
        airband_io::files::read_text(&file).map_err(|e| format!("{}: {e}", file.display()))
    }
    fn write(&self, service: &str, account: &str, data: &str) -> Res<()> {
        if service == self.saved {
            let mut logins = self.logins()?;
            logins.insert(account.to_string(), data.to_string());
            self.put_logins(&logins)?;
        } else {
            let file = self.login_file(service);
            // whole or not at all, and as private as it was; a new one private to him
            let written = if file.exists() { airband_io::files::write_keeping(&file, data) } else { config::write_private(&file, data) };
            written.map_err(|e| format!("{}: {e}", file.display()))?;
        }
        match self.read(service, account)? {
            Some(back) if back == data => Ok(()),
            _ => Err("the login was written and did not read back the same".into()),
        }
    }
    fn delete(&self, service: &str, account: &str) -> Res<()> {
        if service == self.saved {
            let mut logins = self.logins()?;
            if logins.remove(account).is_some() {
                self.put_logins(&logins)?;
            }
            return Ok(());
        }
        let file = self.login_file(service);
        airband_io::files::remove(&file).map_err(|e| format!("{}: {e}", file.display()))
    }
}

/// Logins kept in memory, for the tests.
#[cfg(test)]
#[derive(Default)]
pub(super) struct Memory(pub(super) std::sync::Mutex<std::collections::HashMap<(String, String), String>>);

#[cfg(test)]
impl Vault for Memory {
    fn read(&self, service: &str, account: &str) -> Res<Option<String>> {
        Ok(self.0.lock().unwrap().get(&(service.to_string(), account.to_string())).cloned())
    }
    fn write(&self, service: &str, account: &str, data: &str) -> Res<()> {
        self.0.lock().unwrap().insert((service.to_string(), account.to_string()), data.to_string());
        Ok(())
    }
    fn delete(&self, service: &str, account: &str) -> Res<()> {
        self.0.lock().unwrap().remove(&(service.to_string(), account.to_string()));
        Ok(())
    }
}

/// The line that puts a login in the keychain, for `security -i` on standard input. The account and the service
/// go inside quotes there, which nothing in them may end: one that holds a quote, a backslash or a control
/// character is refused, never put on the line as it is (it could end the quotes and add words of its own).
/// The longest line `security -i` reads whole: a longer one is cut, and what it would keep is not the login.
const LONGEST_LINE: usize = 4032;

/// The line that keeps `data` under `service` and `account`. The login goes as quoted text, its quotes and
/// backslashes escaped as `security -i` reads them: half the length of hex, so a login as long as the ones
/// Claude Code keeps fits. One with a control character in it (which a quoted string cannot carry) goes as hex.
fn add_line(service: &str, account: &str, data: &str, on: Option<&str>) -> Result<String, String> {
    let quotable = |s: &str| !s.chars().any(|c| c == '"' || c == '\\' || c.is_control());
    if !quotable(account) || !quotable(service) || !on.is_none_or(quotable) {
        return Err("This account's name has a character the keychain's command line cannot take, so nothing was changed.".into());
    }
    let secret = if data.chars().any(char::is_control) {
        format!("-X \"{}\"", airband_core::encode::hex(data.as_bytes()))
    } else {
        format!("-w \"{}\"", data.replace('\\', "\\\\").replace('"', "\\\""))
    };
    let on = on.map(|k| format!(" \"{k}\"")).unwrap_or_default();
    Ok(format!("add-generic-password -U -a \"{account}\" -s \"{service}\" {secret}{on}\n"))
}

#[cfg(test)]
mod line_tests {
    #[test]
    fn an_account_that_could_end_its_quotes_is_refused_never_put_on_the_line() {
        assert!(super::add_line("svc", "a\" -X \"00", "{}", None).is_err());
        assert!(super::add_line("svc", "a\nb", "{}", None).is_err());
        assert!(super::add_line("svc", "a\\b", "{}", None).is_err());
        let line = super::add_line("svc", "me@example.com", "{}", None).unwrap();
        assert!(line.starts_with("add-generic-password -U -a \"me@example.com\" -s \"svc\""));
        // a run's own keychain file is named last, quoted like the rest
        let line = super::add_line("svc", "me@example.com", "{}", Some("/tmp/run.keychain")).unwrap();
        assert!(line.ends_with(" \"/tmp/run.keychain\"\n"), "{line}");
        assert!(super::add_line("svc", "me@example.com", "{}", Some("/tmp/a\" -X \"00")).is_err());
        // the login as quoted text, its quotes and backslashes escaped; one with a control character as hex
        let line = super::add_line("svc", "me@example.com", r#"{"a":"b\\c"}"#, None).unwrap();
        assert!(line.ends_with(r#" -w "{\"a\":\"b\\\\c\"}"
"#), "{line}");
        assert!(super::add_line("svc", "me@example.com", "{\n}", None).unwrap().contains(" -X \"7b0a7d\""));
        // a login like the ones Claude Code keeps, with what airband adds to save it, fits on one line
        let saved = serde_json::json!({ "claudeAiOauth": { "accessToken": "t".repeat(110), "refreshToken": "r".repeat(110) }, "mcpOAuth": { "server": "x".repeat(1800) }, "oauthAccount": { "organizationName": "o".repeat(700) } }).to_string();
        assert!(super::add_line("airband", "me@example.com", &saved, None).unwrap().len() <= super::LONGEST_LINE);
    }
}

#[cfg(test)]
mod guard_tests {
    use super::*;

    #[test]
    #[should_panic(expected = "a keychain file of its own")]
    fn a_test_that_names_no_keychain_of_its_own_never_reaches_his() {
        let _ = Keychain.read("airband", "him");
    }

    #[test]
    fn a_test_names_the_keychain_file_it_made() {
        tests_keychain::set("/nowhere/airband-test.keychain-db".into());
        assert_eq!(keychain_file().as_deref(), Some("/nowhere/airband-test.keychain-db"));
    }
}
