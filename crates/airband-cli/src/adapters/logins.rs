//! Several logins for any coding tool whose row says where it keeps the one it is signed in with (`logins`), and
//! switching between them: `airband accounts --tool <tool>`. Nothing here knows any tool: its row names the
//! places its login is kept (files, or an item in the system's credential store) and how he signs in to another.
//!
//! A saved login is a copy of what those places held, kept in airband's folder in files only he can read (the
//! tools keep their own login the same way). A switch first saves the login in use back over its saved copy (a
//! tool refreshes its login as it works, so the copy goes stale), then puts the chosen one in its places. A
//! session already running may keep its old login. For tools that read it only at startup, the tower
//! reopens the held session before its next turn.
//!
//! A tool whose login is kept by an account service (`logins.oauth`) is kept by `oauth` instead: its saved logins
//! are refreshed so they never lapse, and each one says how much of it is used.
//!
//! Adding one: with a tool whose folder can be moved (`home_env`), its sign-in runs with that folder set to an
//! empty one, so the login in use is never touched. Otherwise the login in use is set aside, the sign-in runs,
//! what it kept is saved, and the login in use is put back.
use super::*;
use airband_core::identity::{AccountIdentity, Under};
use airband_core::radio::Account;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

pub(crate) mod oauth;
pub(crate) mod usage;
pub(crate) mod usage_cache;

/// What a tool's row says under `logins`.
#[derive(Debug, Clone, Deserialize)]
pub(crate) struct Shape {
    /// Every place its login is kept. All of them together are one login.
    #[serde(default)]
    pub(crate) kept: Vec<Kept>,
    /// A login kept by an account service: what `oauth` needs to know of it. With this, `kept` is not read.
    #[serde(default)]
    pub(crate) oauth: Option<oauth::Service>,
    /// The arguments to its program that sign in to an account. Empty: the program run bare asks him to sign in
    /// when it has no login.
    #[serde(default)]
    pub(crate) sign_in: Vec<String>,
    /// Where a login says whom it is for, to show him (an email).
    #[serde(default)]
    pub(crate) label: Option<Label>,
    /// The program that signs in, when it is not the one the row names for the tool.
    #[serde(default)]
    pub(crate) program: Option<String>,
}

/// One place a tool keeps its login.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum Kept {
    /// A file, under the tool's folder or his home.
    File { file: String, under: Under },
    /// An item in the system's credential store: the keychain on a Mac, by its service and account; the
    /// Credential Manager on Windows, by its target name (`windows_target`, else the service).
    Credential {
        service: String,
        account: String,
        #[serde(default)]
        windows_target: Option<String>,
    },
}

/// Where in a kept file, or in the item kept in the system's credential store under the service `credential`, the
/// name to show is: a field at `path`, read in the payload of the token at `jwt` when that is given. An item a
/// tool keeps the way Go's keyring does (`go-keyring-base64:` and base64) is read as what it encodes.
#[derive(Debug, Clone, Deserialize)]
pub(crate) struct Label {
    #[serde(default)]
    pub(crate) file: String,
    #[serde(default)]
    pub(crate) credential: Option<String>,
    #[serde(default)]
    pub(crate) jwt: Vec<String>,
    pub(crate) path: Vec<String>,
}

/// What is kept with a saved login.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct About {
    label: String,
    #[serde(default)]
    identity: AccountIdentity,
    saved_at: u64,
}

/// The tool's row's `logins`, when it says one that can be read.
pub(crate) fn shape(tool: &str) -> Option<Shape> {
    let v = tool_row(tool)?.said(airband_core::catalog::ToolKey::Logins)?;
    serde_json::from_value(v.clone()).ok().filter(|s: &Shape| !s.kept.is_empty() || s.oauth.is_some())
}

/// Every tool with a row that says where it keeps its login.
pub(crate) fn tools() -> Vec<String> {
    airband_core::catalog::built().tools.iter().filter(|t| shape(&t.id).is_some()).map(|t| t.id.clone()).collect()
}

/// Where airband keeps a tool's saved logins.
fn saved_dir(tool: &str) -> PathBuf {
    crate::config::dir().join("logins").join(tool)
}

/// Whether the keychain is kept from asking him anything (`store::quiet`): set by the tower as it starts.
pub(crate) static QUIET: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Which saved login airband last put in use, kept beside them: what says which is in use when the tool's own
/// item cannot be read without his being asked.
fn put_in_use_at(tool: &str) -> PathBuf {
    saved_dir(tool).join("in-use")
}
fn put_in_use(tool: &str) -> Option<String> {
    airband_io::files::read_text(&put_in_use_at(tool)).ok().flatten().map(|id| id.trim().to_string()).filter(|id| saved_ids(tool).contains(id))
}

/// What one place holds now: nothing when it holds nothing.
fn read_place(tool: &str, place: &Kept, home: &std::path::Path) -> Result<Option<Vec<u8>>, String> {
    match place {
        Kept::File { file, under } => airband_io::files::read_bytes(&folder(tool, *under, home).join(file)).map_err(|e| format!("{file} could not be read: {e}")),
        Kept::Credential { service, account, windows_target } => store::read(service, account, windows_target.as_deref().unwrap_or(service)),
    }
}

/// Whether a place holds something, without reading what: a file is there, or the credential store has the
/// item. Never asks him anything.
fn place_there(tool: &str, place: &Kept, home: &std::path::Path) -> bool {
    match place {
        Kept::File { file, under } => folder(tool, *under, home).join(file).is_file(),
        Kept::Credential { service, account, windows_target } => store::there(service, account, windows_target.as_deref().unwrap_or(service)),
    }
}

/// Wait for a tool he is signing in with to be signed in (`signed_in`), checked every second, then close it and
/// put his terminal back as it was. It may also end by itself, as when he quits it.
fn closed_once_signed_in(mut child: std::process::Child, signed_in: impl Fn() -> bool) -> Result<(), String> {
    loop {
        if child.try_wait().map_err(|e| e.to_string())?.is_some() {
            return Ok(());
        }
        if signed_in() {
            break;
        }
        std::thread::sleep(Duration::from_secs(1));
    }
    // a moment for it to finish writing the rest of its login
    std::thread::sleep(Duration::from_secs(1));
    #[cfg(unix)]
    {
        // asked to end first, so it can put the terminal back itself
        // SAFETY: a signal to the child this process started and has not yet waited for
        unsafe { libc::kill(child.id() as libc::pid_t, libc::SIGTERM) };
        for _ in 0..30 {
            if child.try_wait().ok().flatten().is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
    child.kill().ok();
    child.wait().ok();
    // out of a full-screen program's screen, the cursor shown, colours reset
    print!("\x1b[?1049l\x1b[?25h\x1b[0m");
    #[cfg(unix)]
    airband_io::child::command("stty").arg("sane").stdin(std::process::Stdio::inherit()).status().ok();
    println!();
    Ok(())
}

/// Put what a place is to hold there: nothing takes what is there away.
fn write_place(tool: &str, place: &Kept, home: &std::path::Path, bytes: Option<&[u8]>) -> Result<(), String> {
    match (place, bytes) {
        (Kept::File { file, under }, Some(b)) => {
            let path = folder(tool, *under, home).join(file);
            if let Some(dir) = path.parent() {
                airband_io::files::make_folder(dir).map_err(|e| e.to_string())?;
            }
            airband_io::files::write_private(&path, b).map_err(|e| format!("{file} could not be written: {e}"))
        }
        (Kept::File { file, under }, None) => airband_io::files::remove(&folder(tool, *under, home).join(file)).map_err(|e| format!("{file} could not be taken away: {e}")),
        (Kept::Credential { service, account, windows_target }, Some(b)) => store::write(service, account, windows_target.as_deref().unwrap_or(service), b),
        (Kept::Credential { service, account, windows_target }, None) => store::remove(service, account, windows_target.as_deref().unwrap_or(service)),
    }
}

/// The folder a file is under: the tool's own (`home`, which a sign-in may have moved) or his home.
fn folder(tool: &str, under: Under, home: &std::path::Path) -> PathBuf {
    match under {
        Under::Home => home.to_path_buf(),
        Under::User => {
            let _ = tool;
            crate::config::home()
        }
    }
}

/// What every place holds now, in the row's order.
fn read_all(tool: &str, shape: &Shape, home: &std::path::Path) -> Result<Vec<Option<Vec<u8>>>, String> {
    shape.kept.iter().map(|p| read_place(tool, p, home)).collect()
}

fn write_all(tool: &str, shape: &Shape, home: &std::path::Path, held: &[Option<Vec<u8>>]) -> Result<(), String> {
    shape.kept.iter().zip(held).try_for_each(|(p, b)| write_place(tool, p, home, b.as_deref()))
}

/// Who a login is, and what to show him: from its kept files, by the tool's row. A login nothing names is shown
/// by a short fingerprint of what it holds.
fn about(tool: &str, shape: &Shape, held: &[Option<Vec<u8>>]) -> About {
    let file_doc = |name: &str| {
        shape.kept.iter().zip(held).find_map(|(p, b)| match p {
            Kept::File { file, .. } if file == name || file.ends_with(&format!("/{name}")) => b.as_deref().and_then(|b| serde_json::from_slice::<Value>(b).ok()),
            _ => None,
        })
    };
    let identity = shape
        .kept
        .iter()
        .filter_map(|p| match p {
            Kept::File { file, .. } => Some(file.rsplit('/').next().unwrap_or(file)),
            Kept::Credential { .. } => None,
        })
        .find_map(|name| file_doc(name).map(|doc| identity_in_copy(tool, name, &doc)).filter(|i| *i != AccountIdentity::None))
        .unwrap_or_default();
    let credential_doc = |service: &str| {
        // Check newer entries first (e.g. unified over legacy) while falling back to older ones.
        shape.kept.iter().zip(held).rev().find_map(|(p, b)| match p {
            Kept::Credential { service: s, .. } if s == service => b.as_deref().and_then(credential_json),
            _ => None,
        })
    };
    let label = shape.label.as_ref().and_then(|l| {
        let doc = match &l.credential {
            Some(service) => credential_doc(service)?,
            None => file_doc(&l.file)?,
        };
        let mut at = &doc;
        let claims;
        if !l.jwt.is_empty() {
            for k in &l.jwt {
                at = at.get(k)?;
            }
            claims = airband_core::identity::jwt_payload(at.as_str()?)?;
            at = &claims;
        }
        for k in &l.path {
            at = at.get(k)?;
        }
        at.as_str().map(String::from)
    });
    let label = label.unwrap_or_else(|| {
        use sha2::Digest;
        let mut h = sha2::Sha256::new();
        held.iter().flatten().for_each(|b| h.update(b));
        format!("login {}", &airband_core::encode::hex(&h.finalize())[..8])
    });
    About { label, identity, saved_at: airband_core::clock::now_ms() }
}

/// What an item in the system's credential store holds, as JSON: as it is, or as the base64 a tool written in Go
/// keeps it in (`go-keyring-base64:`).
fn credential_json(bytes: &[u8]) -> Option<Value> {
    let text = std::str::from_utf8(bytes).ok()?.trim();
    match text.strip_prefix("go-keyring-base64:") {
        Some(encoded) => serde_json::from_slice(&airband_core::encode::unbase64(encoded)?).ok(),
        None => serde_json::from_str(text).ok(),
    }
}

/// A saved login's id: its folder's name.
fn new_id() -> String {
    airband_core::encode::random_hex(4)
}

/// Whether airband keeps a saved login of this tool. Reads airband's own folder alone, never the keychain.
pub(super) fn any_saved(tool: &str) -> bool {
    !saved_ids(tool).is_empty()
}

fn saved_ids(tool: &str) -> Vec<String> {
    let mut ids: Vec<(u64, String)> = airband_io::files::entries(&saved_dir(tool))
        .unwrap_or_default()
        .into_iter()
        .filter(|p| p.is_dir())
        .filter_map(|p| {
            let id = p.file_name()?.to_string_lossy().to_string();
            Some((read_about(tool, &id)?.saved_at, id))
        })
        .collect();
    ids.sort();
    ids.into_iter().map(|(_, id)| id).collect()
}

fn read_about(tool: &str, id: &str) -> Option<About> {
    airband_io::files::read_bytes(&saved_dir(tool).join(id).join("about.json")).ok().flatten().and_then(|b| serde_json::from_slice(&b).ok())
}

fn read_saved(tool: &str, shape: &Shape, id: &str) -> Result<Vec<Option<Vec<u8>>>, String> {
    let dir = saved_dir(tool).join(id);
    (0..shape.kept.len()).map(|n| airband_io::files::read_bytes(&dir.join(n.to_string())).map_err(|e| e.to_string())).collect()
}

fn write_saved(tool: &str, id: &str, held: &[Option<Vec<u8>>], about: &About) -> Result<(), String> {
    let dir = saved_dir(tool).join(id);
    airband_io::files::make_folder(&dir).map_err(|e| format!("airband's folder for saved logins could not be made: {e}"))?;
    for (n, b) in held.iter().enumerate() {
        let path = dir.join(n.to_string());
        match b {
            Some(b) => airband_io::files::write_private(&path, b).map_err(|e| e.to_string())?,
            None => airband_io::files::remove(&path).map_err(|e| e.to_string())?,
        }
    }
    airband_io::files::write_private(&dir.join("about.json"), serde_json::to_vec(about).unwrap_or_default()).map_err(|e| e.to_string())
}

/// The saved login that is the one in use: the one whose account is the live one's, else the one last put in
/// use, while what is in use is still what was put there.
fn in_use(tool: &str, shape: &Shape) -> Option<String> {
    let live = read_all(tool, shape, &tool_home(tool)).ok()?;
    matching_saved(tool, shape, &live)
}

fn matching_saved(tool: &str, shape: &Shape, live: &[Option<Vec<u8>>]) -> Option<String> {
    if live.iter().all(Option::is_none) {
        return None;
    }
    let now = about(tool, shape, live);
    let ids = saved_ids(tool);
    if now.identity != AccountIdentity::None {
        return ids.into_iter().find(|id| read_about(tool, id).is_some_and(|a| a.identity == now.identity));
    }
    ids.into_iter().find(|id| read_about(tool, id).is_some_and(|a| a.label == now.label) || read_saved(tool, shape, id).is_ok_and(|s| s == live))
}

fn shape_of(tool: &str) -> Result<Shape, String> {
    shape(tool).ok_or_else(|| format!("{} does not say where it keeps its login, so airband cannot keep several.", called(tool).0))
}

fn switched_at_path(tool: &str) -> PathBuf {
    saved_dir(tool).join("switched-at")
}

/// When `tool` was last switched to another account on this computer (ms since 1970, or 0 if never).
pub(crate) fn last_switched_ms(tool: &str) -> u64 {
    airband_io::files::read_text(&switched_at_path(tool))
        .ok()
        .flatten()
        .and_then(|s| s.trim().parse::<u64>().ok())
        .unwrap_or(0)
}

fn note_switched(tool: &str) {
    let dir = saved_dir(tool);
    airband_io::files::make_folder(&dir).ok();
    airband_io::files::write_private(&switched_at_path(tool), airband_core::clock::now_ms().to_string()).ok();
}

/// How old a cached usage snapshot may be on a normal Accounts open before re-querying the tool.
const ACTIVE_FRESH_MS: u64 = 2 * 60 * 1000;
const INACTIVE_FRESH_MS: u64 = 30 * 60 * 1000;
/// How often inactive saved accounts are checked in the background when no peer has observed them recently.
const KEEPALIVE_EVERY_MS: u64 = 3 * 3600 * 1000;
/// Minimum interval between background keepalive/reset attempts for the same account.
const PROBE_COOLDOWN: Duration = Duration::from_secs(15 * 60);

/// Per-account cooldown for background keepalive/reset probes so a revoked or unreachable login is not
/// retried every 5 minutes.
pub(crate) fn allow_background_probe(key: &str, cooldown: Duration) -> bool {
    #[cfg(test)]
    {
        let _ = (key, cooldown);
        true
    }
    #[cfg(not(test))]
    {
        use std::collections::HashMap;
        use std::sync::{Mutex, OnceLock};
        static LAST: OnceLock<Mutex<HashMap<String, std::time::Instant>>> = OnceLock::new();
        let mut map = crate::lock::held(LAST.get_or_init(|| Mutex::new(HashMap::new())));
        let now = std::time::Instant::now();
        if map.get(key).is_some_and(|at| now.duration_since(*at) < cooldown) {
            return false;
        }
        map.insert(key.to_string(), now);
        true
    }
}

/// Fast (<5 ms) passive poll of any tool that supports cheap local rate-limit reading (such as recent
/// session logs), recording into `~/.airband/usage.json` so changes propagate to linked peers quickly.
pub(crate) fn refresh_passive() -> bool {
    let by = usage_cache::local_station();
    let mut changed = false;
    for tool in tools() {
        let Some(read_passive) = super::harness(&tool).and_then(|h| h.passive_usage) else { continue };
        let Some(shape) = shape(&tool) else { continue };
        let Some(live_id) = put_in_use(&tool).or_else(|| in_use(&tool, &shape)) else { continue };
        let Some(a) = read_about(&tool, &live_id) else { continue };
        let Some(limits) = read_passive() else { continue };
        changed |= usage_cache::record_snapshot(&tool, &a.identity, &a.label, limits, &by);
    }
    changed
}

/// Probe an inactive saved file-backed account inside an isolated tool-home directory via the tool's
/// `usage_in_dir` hook, saving back any rotated credentials written by the CLI.
fn probe_inactive_in_dir(
    tool: &str,
    shape: &Shape,
    query: fn(&std::path::Path) -> Result<Vec<airband_core::radio::Limit>, &'static str>,
    id: &str,
    about: &About,
    by: &str,
) -> Result<Vec<airband_core::radio::Limit>, String> {
    let saved = read_saved(tool, shape, id)?;
    if saved.iter().all(Option::is_none) {
        return Err("No saved login bytes for this account.".into());
    }
    let tmp = saved_dir(tool).join(format!("probe-{}", airband_core::encode::random_hex(4)));
    airband_io::files::make_folder(&tmp).map_err(|e| e.to_string())?;
    let res = (|| -> Result<Vec<airband_core::radio::Limit>, String> {
        write_all(tool, shape, &tmp, &saved)?;
        let limits = query(&tmp).map_err(String::from)?;
        // If the tool refreshed its login files inside the isolated home, persist them back (if still inactive).
        if let Ok(updated) = read_all(tool, shape, &tmp)
            && updated != saved
            && updated.iter().any(Option::is_some)
            && put_in_use(tool).as_deref() != Some(id)
        {
            write_saved(tool, id, &updated, about).ok();
        }
        Ok(limits)
    })();
    airband_io::files::remove_folder(&tmp).ok();
    if let Ok(limits) = &res
        && !limits.is_empty()
    {
        let _ = usage_cache::record_snapshot(tool, &about.identity, &about.label, limits.clone(), by);
    }
    res
}

/// Run background keepalive + post-expiration reset checks across tools. Returns true if any account's cached
/// usage changed (so linked peers should be synced).
pub(crate) fn keep_saved(book: &airband_core::usage::UsageBook) -> bool {
    let now = airband_core::clock::now_ms();
    let by = usage_cache::local_station();
    let mut updated = false;
    for tool in tools() {
        let Some(shape) = shape(&tool) else { continue };
        if let Some(o) = shape.oauth {
            updated |= oauth::keep_saved(&tool, o, book);
            continue;
        }
        let ids = saved_ids(&tool);
        let live_id = put_in_use(&tool).or_else(|| {
            let files_only = shape.kept.iter().all(|p| matches!(p, Kept::File { .. }));
            files_only.then(|| in_use(&tool, &shape)).flatten()
        });
        for id in ids {
            let Some(a) = read_about(&tool, &id) else { continue };
            let is_live = live_id.as_deref() == Some(id.as_str());
            let cached = airband_core::usage::account_key(&tool, &a.identity, &a.label).and_then(|k| book.get(&k));
            let reset_due = cached.is_some_and(|c| c.needs_reset_refresh(now));
            if is_live {
                if reset_due
                    && allow_background_probe(&format!("{tool}:{id}"), PROBE_COOLDOWN)
                    && let Some(read) = super::harness(&tool).and_then(|h| h.usage)
                {
                    let files_only = shape.kept.iter().all(|p| matches!(p, Kept::File { .. }));
                    let held = files_only.then(|| read_all(&tool, &shape, &tool_home(&tool)).ok()).flatten();
                    if let Ok(limits) = read(held.as_deref().unwrap_or_default())
                        && !limits.is_empty()
                    {
                        updated |= usage_cache::record_snapshot(&tool, &a.identity, &a.label, limits, &by);
                    }
                }
            } else if let Some(query) = super::harness(&tool).and_then(|h| h.usage_in_dir) {
                let stale_due = cached.is_none_or(|c| now.saturating_sub(c.observed_at) >= KEEPALIVE_EVERY_MS);
                if (reset_due || stale_due)
                    && allow_background_probe(&format!("{tool}:{id}"), PROBE_COOLDOWN)
                    && let Ok(limits) = probe_inactive_in_dir(&tool, &shape, query, &id, &a, &by)
                    && !limits.is_empty()
                {
                    updated = true;
                }
            }
        }
    }
    updated
}

/// Every saved login of a tool.
pub(crate) fn list(tool: &str, names_only: bool, force_fresh: bool, done: &(dyn Fn(&Account) + Sync)) -> (Vec<Account>, Option<String>) {
    let Ok(shape) = shape_of(tool) else { return (Vec::new(), None) };
    if let Some(o) = shape.oauth {
        return oauth::list(tool, o, names_only, force_fresh, done);
    }
    // Another tool's item in the system's store is read only to say which of his saved logins is in use, and
    // only by a command he runs at the computer, with some saved. The tower never reads it: on a Mac, reading it
    // asks him each time that tool has written it again, whatever airband asks the keychain, and nobody may be
    // at the computer. There, the one airband put in use last is the one in use.
    let saved = saved_ids(tool);
    let files_only = shape.kept.iter().all(|place| matches!(place, Kept::File { .. }));
    let at_the_computer = !QUIET.load(std::sync::atomic::Ordering::SeqCst);
    let read_live = (!names_only || files_only) && (files_only || (at_the_computer && !saved.is_empty()));
    let home = tool_home(tool);
    let held = read_live.then(|| shape.kept.iter().map(|place| read_place(tool, place, &home)).collect::<Result<Vec<_>, _>>()).and_then(Result::ok);
    // where the tool's item could not be read without asking him, the one airband put in use last
    let live = held.as_deref().and_then(|bytes| matching_saved(tool, &shape, bytes)).or_else(|| (!files_only && !saved.is_empty()).then(|| put_in_use(tool)).flatten());
    let book = usage_cache::read();
    let now = airband_core::clock::now_ms();
    let by = usage_cache::local_station();
    let mut accounts = saved
        .into_iter()
        .filter_map(|id| {
            let mut a = read_about(tool, &id)?;
            // one saved before its name could be read: named from airband's own copy of it now
            if a.label.starts_with("login ") && shape.label.is_some()
                && let Ok(copy) = read_saved(tool, &shape, &id)
            {
                let now_label = about(tool, &shape, &copy).label;
                if !now_label.starts_with("login ") {
                    a.label = now_label;
                }
            }
            Some(Account { live: live.as_deref() == Some(id.as_str()), id, harness: tool.to_string(), label: a.label, identity: a.identity, limits: Vec::new(), problem: None })
        })
        .collect::<Vec<_>>();
    usage_cache::apply(&book, &mut accounts, now);
    if !names_only {
        if let Some(read) = super::harness(tool).and_then(|h| h.usage)
            && let Some(account) = accounts.iter_mut().find(|a| a.live)
        {
            let cached = airband_core::usage::account_key(tool, &account.identity, &account.label).and_then(|k| book.get(&k));
            let is_fresh = !force_fresh && cached.is_some_and(|c| c.is_fresh(now, ACTIVE_FRESH_MS));
            if !is_fresh {
                match read(held.as_deref().unwrap_or_default()) {
                    Ok(limits) if !limits.is_empty() => {
                        let _ = usage_cache::record_snapshot(tool, &account.identity, &account.label, limits.clone(), &by);
                        account.limits = limits;
                    }
                    Err(why) if account.limits.is_empty() => account.problem = Some(why.into()),
                    _ if account.limits.is_empty() => account.problem = Some("No usage windows were reported.".into()),
                    _ => {}
                }
            }
        }
        // Inactive accounts of any tool that supports isolated home-dir probing run in parallel when stale/expired/forced.
        if let Some(query) = super::harness(tool).and_then(|h| h.usage_in_dir) {
            let todo: Vec<(usize, String, About)> = accounts
                .iter()
                .enumerate()
                .filter(|(_, a)| !a.live)
                .filter_map(|(idx, account)| {
                    let cached = airband_core::usage::account_key(tool, &account.identity, &account.label).and_then(|k| book.get(&k));
                    let is_fresh = !force_fresh && cached.is_some_and(|c| c.is_fresh(now, INACTIVE_FRESH_MS));
                    if is_fresh {
                        return None;
                    }
                    Some((idx, account.id.clone(), read_about(tool, &account.id)?))
                })
                .collect();
            let results: Vec<(usize, Option<Vec<airband_core::radio::Limit>>)> = std::thread::scope(|s| {
                let handles: Vec<_> = todo
                    .into_iter()
                    .map(|(idx, id, about)| {
                        let shape_ref = &shape;
                        let by_ref = by.as_str();
                        s.spawn(move || (idx, probe_inactive_in_dir(tool, shape_ref, query, &id, &about, by_ref).ok()))
                    })
                    .collect();
                handles.into_iter().filter_map(|h| h.join().ok()).collect()
            });
            for (idx, limits) in results {
                if let Some(limits) = limits
                    && !limits.is_empty()
                {
                    accounts[idx].limits = limits;
                }
            }
        }
    }
    for account in &accounts {
        done(account);
    }
    let note = (accounts.is_empty() && held.is_some_and(|places| places.iter().any(Option::is_some)))
        .then(|| format!("{} is signed in to an account airband has not saved: airband accounts --tool {tool} save", called(tool).0));
    (accounts, note)
}

/// A login a tool on this computer is signed in to that airband keeps no copy of, found for
/// `airband accounts add`. Its label is his email: it has no Debug form.
pub(crate) struct Unattached {
    pub(crate) tool: String,
    pub(crate) label: String,
    /// What was read of it, kept so that attaching it reads nothing again. Nothing for a tool whose account
    /// record names it without its login being read: its login is read once, when it is attached.
    held: Option<Vec<Option<Vec<u8>>>>,
}

/// Every login the tools here are signed in to that airband keeps no copy of. Each tool's login is read once,
/// here: run only by a command he runs at the computer, where macOS may ask him, never by the tower.
pub(crate) fn unattached() -> Vec<Unattached> {
    unattached_of(tools())
}

/// The same, of these tools.
fn unattached_of(tools: Vec<String>) -> Vec<Unattached> {
    tools
        .into_iter()
        .filter_map(|tool| {
            let shape = shape(&tool)?;
            if let Some(o) = shape.oauth {
                return oauth::unattached(&tool, o).map(|label| Unattached { tool, label, held: None });
            }
            let held = read_all(&tool, &shape, &tool_home(&tool)).ok()?;
            if held.iter().all(Option::is_none) || matching_saved(&tool, &shape, &held).is_some() {
                return None;
            }
            let label = about(&tool, &shape, &held).label;
            Some(Unattached { tool, label, held: Some(held) })
        })
        .collect()
}

/// Keep a login [`unattached`] found, from what was read of it then. It is the one in use.
pub(crate) fn attach(found: Unattached) -> Result<String, String> {
    let Unattached { tool, held, .. } = found;
    let Some(held) = held else { return save(&tool) };
    let shape = shape_of(&tool)?;
    let a = about(&tool, &shape, &held);
    let id = new_id();
    write_saved(&tool, &id, &held, &a)?;
    airband_io::files::write_private(&put_in_use_at(&tool), &id).ok();
    Ok(a.label)
}

/// Keep the login in use now. Saved again over its own copy when it is one already.
pub(crate) fn save(tool: &str) -> Result<String, String> {
    let shape = shape_of(tool)?;
    if let Some(o) = shape.oauth {
        return oauth::save(tool, o);
    }
    let live = read_all(tool, &shape, &tool_home(tool))?;
    if live.iter().all(Option::is_none) {
        return Err(format!("{} is not signed in to any account here.", called(tool).0));
    }
    let a = about(tool, &shape, &live);
    let id = in_use(tool, &shape).unwrap_or_else(new_id);
    write_saved(tool, &id, &live, &a)?;
    airband_io::files::write_private(&put_in_use_at(tool), &id).ok();
    Ok(a.label)
}

/// A local fingerprint of a credential-backed login from its readable label (such as an email),
/// which stays stable across token refreshes. Unreadable blobs return `None` so a refresh never
/// looks like an account switch.
#[cfg(any(windows, test))]
fn label_fingerprint(tool: &str, shape: &Shape, held: &[Option<Vec<u8>>]) -> Option<String> {
    if shape.label.is_none() || held.iter().all(Option::is_none) {
        return None;
    }
    let label = about(tool, shape, held).label;
    (!label.starts_with("login ")).then(|| airband_core::identity::fingerprint(tool, &format!("label:{label}")))
}

/// A local fingerprint for the active account of a tool whose `account_id` does not read its OAuth
/// sign-in. On Windows, Credential Manager reads are silent so manual sign-ins are seen too; on
/// macOS the keychain is never touched and airband's own `in-use` marker is used instead.
pub(super) fn live_fingerprint(tool: &str) -> Option<String> {
    #[cfg(all(windows, not(test)))]
    if let Some(shape) = shape(tool).filter(|s| s.oauth.is_none())
        && let Ok(live) = read_all(tool, &shape, &tool_home(tool))
        && let Some(fp) = label_fingerprint(tool, &shape, &live)
    {
        return Some(fp);
    }
    put_in_use(tool).map(|id| airband_core::identity::fingerprint(tool, &format!("saved:{id}")))
}

/// Make a saved login the one in use. The swap is done on return; the thread it hands back finishes the tidying.
pub(crate) fn switch(tool: &str, id: &str) -> Result<std::thread::JoinHandle<()>, String> {
    let shape = shape_of(tool)?;
    match shape.oauth.clone() {
        Some(o) => oauth::switch(tool, o, id),
        None => copied_switch(tool, &shape, id).map(|switched| {
            let after = switched.then(|| super::harness(tool).and_then(|h| h.after_account_switch)).flatten();
            std::thread::spawn(move || {
                if let Some(f) = after {
                    f();
                }
            })
        }),
    }
}

/// Make a saved copy the one in use. The one in use is saved back first, so nothing it refreshed is lost.
/// Returns `true` when the active login changed, `false` when it was already the chosen account.
fn copied_switch(tool: &str, shape: &Shape, id: &str) -> Result<bool, String> {
    let id = resolve(tool, id)?;
    let chosen = read_saved(tool, shape, &id)?;
    if chosen.iter().all(Option::is_none) {
        return Err("That saved login holds nothing: sign in to it again with airband accounts add.".into());
    }
    let home = tool_home(tool);
    let live = read_all(tool, shape, &home)?;
    if live.iter().any(Option::is_some) {
        let a = about(tool, shape, &live);
        let back = in_use(tool, shape).unwrap_or_else(new_id);
        if back == id {
            return Ok(false);
        }
        write_saved(tool, &back, &live, &a)?;
    }
    write_all(tool, shape, &home, &chosen)?;
    airband_io::files::write_private(&put_in_use_at(tool), &id).ok();
    note_switched(tool);
    Ok(true)
}

/// A saved login by its id, its number in the list (from 1) or what it is shown as.
fn resolve(tool: &str, said: &str) -> Result<String, String> {
    let ids = saved_ids(tool);
    if ids.iter().any(|i| i == said) {
        return Ok(said.to_string());
    }
    if let Ok(n) = said.parse::<usize>()
        && let Some(id) = ids.get(n.wrapping_sub(1))
    {
        return Ok(id.clone());
    }
    ids.into_iter().find(|id| read_about(tool, id).is_some_and(|a| a.label.eq_ignore_ascii_case(said))).ok_or_else(|| format!("No saved login of {} is {said}: airband accounts --tool {tool}", called(tool).0))
}

/// Forget a saved login. The one in use stays in use.
pub(crate) fn forget(tool: &str, said: &str) -> Result<String, String> {
    if let Some(o) = shape(tool).and_then(|s| s.oauth) {
        return oauth::forget(tool, o, said);
    }
    let id = resolve(tool, said)?;
    let label = read_about(tool, &id).map(|a| a.label).unwrap_or_else(|| id.clone());
    airband_io::files::remove_folder(&saved_dir(tool).join(&id)).map_err(|e| e.to_string())?;
    Ok(label)
}

/// Sign in to another account, at the computer, and keep it. The login in use is left as it was.
pub(crate) fn add(tool: &str) -> Result<String, String> {
    let shape = shape_of(tool)?;
    if let Some(o) = shape.oauth {
        return oauth::add(tool, o, &shape.sign_in);
    }
    let program = shape.program.clone().unwrap_or_else(|| row_says(tool, airband_core::catalog::ToolKey::Program));
    if program.is_empty() {
        return Err(format!("{}'s row names no program to sign in with.", called(tool).0));
    }
    let home_env = row_says(tool, airband_core::catalog::ToolKey::HomeEnv);
    // a tool whose folder can be moved signs in to an empty one, if every place it keeps its login is in that folder
    let in_own_folder = !home_env.is_empty() && shape.kept.iter().all(|p| matches!(p, Kept::File { under: Under::Home, .. }));
    let run = |envs: &[(&str, &std::path::Path)]| -> Result<(), String> {
        let mut cmd = airband_io::child::command(&program);
        cmd.args(&shape.sign_in);
        for (k, v) in envs {
            cmd.env(k, v);
        }
        if shape.sign_in.is_empty() {
            // the tool itself, with no way to only sign in: closed as soon as its login is there, so no agent of it
            // is left running
            println!("Sign in to the other account in {}. airband keeps the login and closes it once you are signed in.", called(tool).0);
            let home = envs.first().map_or_else(|| tool_home(tool), |(_, v)| v.to_path_buf());
            let child = cmd.spawn().map_err(|e| format!("{program} could not be started: {e}"))?;
            return closed_once_signed_in(child, || shape.kept.iter().all(|p| place_there(tool, p, &home)));
        }
        println!("Sign in to the other account in {}. airband keeps the login when it is done.", called(tool).0);
        let status = cmd.status().map_err(|e| format!("{program} could not be started: {e}"))?;
        if status.success() { Ok(()) } else { Err(format!("{program} did not sign in ({status}).")) }
    };
    let (got, a) = if in_own_folder {
        let fresh = crate::config::dir().join("logins").join(".signing-in").join(new_id());
        airband_io::files::make_folder(&fresh).map_err(|e| e.to_string())?;
        let done = run(&[(home_env.as_str(), &fresh)]).and_then(|()| read_all(tool, &shape, &fresh));
        airband_io::files::remove_folder(&fresh).ok();
        let got = done?;
        let a = about(tool, &shape, &got);
        (got, a)
    } else {
        let home = tool_home(tool);
        let before = read_all(tool, &shape, &home)?;
        // what is in use is saved first: whatever happens next, it is not lost
        if before.iter().any(Option::is_some) {
            let id = in_use(tool, &shape).unwrap_or_else(new_id);
            write_saved(tool, &id, &before, &about(tool, &shape, &before))?;
        }
        write_all(tool, &shape, &home, &vec![None; shape.kept.len()])?;
        let done = run(&[]).and_then(|()| read_all(tool, &shape, &home));
        let put_back = write_all(tool, &shape, &home, &before);
        let got = done?;
        put_back?;
        let a = about(tool, &shape, &got);
        (got, a)
    };
    if got.iter().all(Option::is_none) {
        return Err(format!("{} kept no login: nothing was saved.", called(tool).0));
    }
    // the same account again replaces its own saved copy
    let id = saved_ids(tool).into_iter().find(|id| read_about(tool, id).is_some_and(|s| (a.identity != AccountIdentity::None && s.identity == a.identity) || s.label == a.label)).unwrap_or_else(new_id);
    write_saved(tool, &id, &got, &a)?;
    Ok(a.label)
}

/// Saved logins sealed by this machine's id alone, sealed again under a secret of his own where this run has one.
/// True when any were.
pub(crate) fn strengthen() -> Result<bool, String> {
    let mut any = false;
    for tool in tools() {
        if let Some(o) = shape(&tool).and_then(|s| s.oauth) {
            any |= oauth::strengthen(&tool, &o)?;
        }
    }
    Ok(any)
}

/// The system's credential store: the keychain on a Mac, the Credential Manager on Windows. Elsewhere none is
/// reached, and a tool that keeps its login there cannot have several kept.
mod store {
    #[cfg(windows)]
    pub(super) fn read(service: &str, account: &str, target: &str) -> Result<Option<Vec<u8>>, String> {
        let _ = service;
        win::read(target, account)
    }
    #[cfg(windows)]
    pub(super) fn write(service: &str, account: &str, target: &str, bytes: &[u8]) -> Result<(), String> {
        let _ = service;
        win::write(target, account, bytes)
    }
    #[cfg(windows)]
    pub(super) fn remove(service: &str, account: &str, target: &str) -> Result<(), String> {
        let _ = service;
        win::remove(target, account)
    }

    /// Another tool's item, read and written through /usr/bin/security, as the tool itself does (Antigravity, by
    /// Go's keyring): macOS lets that program at the item without asking him, while any other way asks him each
    /// time the tool has written it again. The tower reaches it only for a switch he asked for; it never reads it
    /// to list his accounts.
    #[cfg(target_os = "macos")]
    fn keychain() -> super::oauth::vault::Keychain {
        super::oauth::vault::Keychain { saved: String::new() }
    }
    #[cfg(target_os = "macos")]
    pub(super) fn read(service: &str, account: &str, _target: &str) -> Result<Option<Vec<u8>>, String> {
        use super::oauth::vault::{Item, Vault};
        keychain().read(&Item::Keychain(service.into()), account).map(|got| got.map(String::into_bytes))
    }
    #[cfg(target_os = "macos")]
    pub(super) fn write(service: &str, account: &str, _target: &str, bytes: &[u8]) -> Result<(), String> {
        use super::oauth::vault::{Item, Vault};
        let text = std::str::from_utf8(bytes).map_err(|_| format!("the login for {service} is not text, so airband does not put it in the keychain"))?;
        keychain().write(&Item::Keychain(service.into()), account, text)
    }
    #[cfg(target_os = "macos")]
    pub(super) fn remove(service: &str, account: &str, _target: &str) -> Result<(), String> {
        use super::oauth::vault::{Item, Vault};
        keychain().delete(&Item::Keychain(service.into()), account)
    }

    /// Whether the keychain has the item, from its attributes alone, which macOS gives without asking; and it is
    /// never let ask.
    #[cfg(target_os = "macos")]
    pub(super) fn there(service: &str, account: &str, _target: &str) -> bool {
        use security_framework::item::{ItemClass, ItemSearchOptions};
        let Ok(_quiet) = security_framework::os::macos::keychain::SecKeychain::disable_user_interaction() else { return false };
        let mut query = ItemSearchOptions::new();
        query.class(ItemClass::generic_password()).service(service).account(account).load_attributes(true);
        query.search().is_ok_and(|items| !items.is_empty())
    }
    #[cfg(windows)]
    pub(super) fn there(service: &str, account: &str, target: &str) -> bool {
        let _ = service;
        win::read(target, account).is_ok_and(|b| b.is_some())
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    pub(super) fn there(_: &str, _: &str, _: &str) -> bool {
        false
    }

    #[cfg(not(any(windows, target_os = "macos")))]
    pub(super) fn read(_: &str, _: &str, _: &str) -> Result<Option<Vec<u8>>, String> {
        Err("airband does not reach this system's credential store".into())
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    pub(super) fn write(_: &str, _: &str, _: &str, _: &[u8]) -> Result<(), String> {
        Err("airband does not reach this system's credential store".into())
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    pub(super) fn remove(_: &str, _: &str, _: &str) -> Result<(), String> {
        Err("airband does not reach this system's credential store".into())
    }

    /// A generic credential in the Credential Manager, named by its target (`service`), with `account` as its user.
    #[cfg(windows)]
    mod win {
        use windows_sys::Win32::Foundation::{ERROR_NOT_FOUND, FILETIME, GetLastError};
        use windows_sys::Win32::Security::Credentials::{CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC, CREDENTIALW, CredDeleteW, CredFree, CredReadW, CredWriteW};

        fn wide(s: &str) -> Vec<u16> {
            s.encode_utf16().chain(Some(0)).collect()
        }

        pub(super) fn read(service: &str, _account: &str) -> Result<Option<Vec<u8>>, String> {
            let target = wide(service);
            let mut cred: *mut CREDENTIALW = std::ptr::null_mut();
            // SAFETY: target is a NUL-ended wide string; on success the system gives a credential freed below
            let ok = unsafe { CredReadW(target.as_ptr(), CRED_TYPE_GENERIC, 0, &mut cred) };
            if ok == 0 {
                // SAFETY: reads this thread's last error
                let e = unsafe { GetLastError() };
                return if e == ERROR_NOT_FOUND { Ok(None) } else { Err(format!("the Credential Manager did not give {service} (error {e})")) };
            }
            // SAFETY: cred is the system's, valid until freed; its blob is CredentialBlobSize bytes
            let bytes = unsafe {
                let c = &*cred;
                let b = if c.CredentialBlob.is_null() { Vec::new() } else { std::slice::from_raw_parts(c.CredentialBlob, c.CredentialBlobSize as usize).to_vec() };
                CredFree(cred.cast());
                b
            };
            Ok(Some(bytes))
        }

        pub(super) fn write(service: &str, account: &str, bytes: &[u8]) -> Result<(), String> {
            let (mut target, mut user) = (wide(service), wide(account));
            let mut blob = bytes.to_vec();
            let cred = CREDENTIALW {
                Flags: 0,
                Type: CRED_TYPE_GENERIC,
                TargetName: target.as_mut_ptr(),
                Comment: std::ptr::null_mut(),
                LastWritten: FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 },
                CredentialBlobSize: blob.len() as u32,
                CredentialBlob: blob.as_mut_ptr(),
                Persist: CRED_PERSIST_LOCAL_MACHINE,
                AttributeCount: 0,
                Attributes: std::ptr::null_mut(),
                TargetAlias: std::ptr::null_mut(),
                UserName: user.as_mut_ptr(),
            };
            // SAFETY: every pointer in cred lives until the call returns
            if unsafe { CredWriteW(&cred, 0) } == 0 {
                // SAFETY: reads this thread's last error
                return Err(format!("the Credential Manager did not take {service} (error {})", unsafe { GetLastError() }));
            }
            Ok(())
        }

        pub(super) fn remove(service: &str, _account: &str) -> Result<(), String> {
            let target = wide(service);
            // SAFETY: target is a NUL-ended wide string
            if unsafe { CredDeleteW(target.as_ptr(), CRED_TYPE_GENERIC, 0) } == 0 {
                // SAFETY: reads this thread's last error
                let e = unsafe { GetLastError() };
                if e != ERROR_NOT_FOUND {
                    return Err(format!("the Credential Manager did not let go of {service} (error {e})"));
                }
            }
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests;
