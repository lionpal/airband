//! Multi-account switching, native rate-limit checks, and keepalive for Claude Code (`logins.oauth`).
//!
//! All network interaction with Anthropic happens exclusively through the official `claude` binary itself:
//! - Passive `rate_limit_event` frames streamed from held sessions (`usage_cache`),
//! - `claude` `stream-json` `get_usage` control requests (~375 ms, zero tokens),
//! - Minimal 1-turn Haiku checks after a window's reset time has passed or when an inactive saved account's
//!   token needs keepalive refresh (run in an isolated `CLAUDE_CONFIG_DIR`, never touching the active login).
//!
//! Airband never calls `api.anthropic.com/api/oauth/*` or `platform.claude.com/v1/oauth/token` directly, and
//! never sends OAuth tokens over HTTP itself.
mod live;
mod saved;
pub(super) mod vault;

use crate::adapters::logins::usage_cache;
use crate::config;
use airband_core::radio::{Account, Limit};
use airband_core::usage::{UsageBook, account_key};
use live::Live;
use serde::Deserialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::time::Duration;

type Res<T> = Result<T, Trouble>;

/// How old a cached observation may be on a normal Accounts open before re-querying the CLI:
/// active accounts stay super fresh (2 min, plus instant passive `rate_limit_event` updates),
/// while inactive accounts (which also receive peer-synced updates from other computers) reuse cache for 30 min.
const ACTIVE_FRESH_MS: u64 = 2 * 60 * 1000;
const INACTIVE_FRESH_MS: u64 = 30 * 60 * 1000;
/// How often an inactive saved account is checked in the background when no peer has observed it recently.
const KEEPALIVE_EVERY_MS: u64 = 3 * 3600 * 1000;
/// Minimum interval between background keepalive/reset attempts for the same account (avoids retrying a revoked login).
const PROBE_COOLDOWN: Duration = Duration::from_secs(15 * 60);
/// Refresh an inactive saved login through `claude` when its access/refresh token is within this window.
const TOKEN_LEFT_MS: i64 = 120_000;
const REFRESH_LEFT_MS: i64 = 7 * 86_400_000;

/// What a tool's row says under `logins.oauth`.
#[derive(Debug, Clone, Deserialize)]
pub(crate) struct Service {
    /// The field in the tool's account record that uniquely identifies the account (`accountUuid`).
    #[serde(default = "default_account_id_field")]
    pub(crate) account_id_field: String,
    /// The key the maker's own login is under in the tool's login item, and the names of its fields.
    pub(crate) login_key: String,
    pub(crate) login: LoginFields,
    /// The tool's login item on a Mac (a keychain service), and elsewhere its login file, in its folder or the
    /// one this variable names.
    pub(crate) keychain_service: String,
    pub(crate) credentials_file: String,
    #[serde(default)]
    pub(crate) credentials_env: String,
    /// The tool's account file (in its home folder's parent, or its moved folder), the record in it that names
    /// the account, the field of that record that is its email, and what a fresh one must hold for a sign-in to
    /// start at once.
    pub(crate) account_file: String,
    pub(crate) account_record: String,
    pub(crate) account_email: String,
    #[serde(default)]
    pub(crate) account_seed: String,
    /// The keychain service airband keeps this tool's saved logins under, on a Mac.
    pub(crate) saved_keychain: String,
}

fn default_account_id_field() -> String {
    "accountUuid".into()
}

/// The names of the fields in the maker's login.
#[derive(Debug, Clone, Deserialize)]
pub(crate) struct LoginFields {
    pub(crate) access: String,
    pub(crate) refresh: String,
    /// The reason the tool signed out, when it leaves a record with both tokens cleared.
    pub(crate) ended: Option<String>,
    pub(crate) expires: String,
    pub(crate) refresh_expires: String,
}

/// What went wrong with an account, by its kind.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Trouble {
    SignInAgain,
    NotSwitched(Box<Trouble>),
    Said(String),
}

impl Trouble {
    pub(super) fn said(&self) -> String {
        match self {
            Trouble::SignInAgain => "Sign in again with airband accounts add on the computer, then select the account.".into(),
            Trouble::NotSwitched(why) => format!("Did not switch: {}", why.said()),
            Trouble::Said(said) => said.clone(),
        }
    }
    fn not_switched(self) -> Trouble {
        match self {
            already @ Trouble::NotSwitched(_) => already,
            why => Trouble::NotSwitched(Box::new(why)),
        }
    }
}
impl From<String> for Trouble {
    fn from(said: String) -> Self {
        Trouble::Said(said)
    }
}
impl From<&str> for Trouble {
    fn from(said: &str) -> Self {
        Trouble::Said(said.into())
    }
}
impl std::fmt::Display for Trouble {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.said())
    }
}

/// Outcome of probing one account through the official CLI.
type ProbeFn = Box<dyn Fn(Option<&Path>, bool) -> Result<Vec<Limit>, String> + Send + Sync>;
type AuthEmailFn = Box<dyn Fn() -> Option<String> + Send + Sync>;

/// Where everything is for one run: the keychain/files, the tool's account file, and the native CLI prober.
struct Here {
    tool: String,
    o: Service,
    vault: Box<dyn vault::Vault>,
    /// airband's own folder for this tool's saved accounts and lock.
    dir: PathBuf,
    /// Root folder where `usage.json` lives (`~/.airband` in production; isolated in tests).
    usage_dir: PathBuf,
    /// Station name attached to usage observations.
    station: String,
    /// The tool's account file, which holds the account record (`.claude.json`).
    account_file: PathBuf,
    /// Where the tool keeps the login in use.
    live: vault::Item,
    /// The account the keychain items are kept under: this computer's login name.
    user: Res<String>,
    /// Official CLI usage prober (`(isolated_config_dir, force_haiku_turn) -> limits`).
    probe: ProbeFn,
    /// Official CLI email fallback (`claude auth status --json`).
    auth_email: AuthEmailFn,
}

fn sha8(s: &str) -> String {
    airband_core::encode::hex(&Sha256::digest(s.as_bytes())[..4])
}

/// Where the tool keeps its login for a home folder. On a Mac, the keychain item, named after the folder when it
/// was moved from the usual one. Elsewhere, the folder its login file is in.
fn login_item(tool: &str, o: &Service, moved: Option<&Path>) -> vault::Item {
    if !cfg!(target_os = "macos") {
        let named = (moved.is_none() && !o.credentials_env.is_empty())
            .then(|| crate::adapters::env(&o.credentials_env))
            .flatten()
            .filter(|d| !d.is_empty())
            .map(PathBuf::from);
        return vault::Item::LoginIn(
            named
                .or_else(|| moved.map(PathBuf::from))
                .unwrap_or_else(|| config::home().join(crate::adapters::row_says(tool, airband_core::catalog::ToolKey::Home))),
        );
    }
    vault::Item::Keychain(match moved {
        Some(d) => format!("{}-{}", o.keychain_service, sha8(&d.to_string_lossy())),
        None => o.keychain_service.clone(),
    })
}

use crate::adapters::stand_in;

impl Here {
    fn this_computer(tool: &str, o: Service) -> Here {
        let place = |key: &str, default: String| stand_in(key).unwrap_or(default);
        let moved = crate::adapters::moved_home(tool);
        let live = stand_in("AIRBAND_STAND_IN_LIVE_ITEM").map(vault::Item::Keychain).unwrap_or_else(|| login_item(tool, &o, moved.as_deref()));
        let vault: Box<dyn vault::Vault> = if cfg!(target_os = "macos") {
            Box::new(vault::Keychain { saved: place("AIRBAND_STAND_IN_VAULT_ITEM", o.saved_keychain.clone()) })
        } else {
            Box::new(vault::Files { sealed: dir(tool).join("logins.sealed"), credentials_file: o.credentials_file.clone() })
        };
        let cred_env = o.credentials_env.clone();
        let cred_env2 = cred_env.clone();
        let station = usage_cache::local_station();
        Here {
            tool: tool.to_string(),
            vault,
            dir: dir(tool),
            usage_dir: config::dir(),
            station,
            account_file: moved.unwrap_or_else(config::home).join(&o.account_file),
            live,
            user: config::account().map(|a| a.login).filter(|l| !l.is_empty()).ok_or_else(|| "This computer's account has no login name.".into()),
            probe: Box::new(move |cfg_dir, force_turn| crate::adapters::tools::claude_code::usage::query(cfg_dir, &cred_env, force_turn)),
            auth_email: Box::new(move || crate::adapters::tools::claude_code::usage::auth_status_email(None, &cred_env2)),
            o,
        }
    }
    fn user(&self) -> Res<&str> {
        self.user.as_deref().map_err(|e| e.clone())
    }
    fn tool(&self) -> String {
        crate::adapters::called(&self.tool).0
    }
    fn field<'a>(&self, login: &'a Value, name: &str) -> Option<&'a str> {
        login.get(name)?.as_str().filter(|t| !t.is_empty())
    }
}

fn dir(tool: &str) -> PathBuf {
    config::dir().join(tool)
}

pub(crate) fn strengthen(tool: &str, o: &Service) -> Result<bool, String> {
    if cfg!(target_os = "macos") {
        return Ok(false);
    }
    let _held = crate::lock::take(&dir(tool).join("accounts.lock"))?;
    vault::Files { sealed: dir(tool).join("logins.sealed"), credentials_file: o.credentials_file.clone() }.strengthen()
}

fn locked<T>(here: &Here, work: impl FnOnce() -> T) -> Res<T> {
    let _held = crate::lock::take(&here.dir.join("accounts.lock"))?;
    Ok(work())
}

fn keep_outgoing(here: &Here, email: &str, blob: &serde_json::Map<String, Value>) -> Res<()> {
    let oauth = live::oauth(here, blob).ok_or_else(|| format!("{}'s login changed while switching. Try again.", here.tool()))?;
    let acct = saved::entry(here, email)
        .ok()
        .and_then(|e| e.get(saved::RECORD).filter(|a| a[&here.o.account_id_field].is_string()).cloned())
        .or_else(|| live::oauth_account(here, &here.account_file).filter(|a| a[&here.o.account_id_field].is_string()))
        .ok_or_else(|| format!("Could not read {}'s account record for {email}.", here.tool()))?;
    saved::keep(here, email, oauth, &acct)
}

fn save_live(here: &Here) -> Res<String> {
    let blob = live::blob(here)?.ok_or_else(|| format!("{} is not signed in on this computer.", here.tool()))?;
    let oauth = live::oauth(here, &blob).cloned().ok_or_else(|| format!("{} is signed in with an API key or a setup token, which cannot be switched.", here.tool()))?;
    let acct = live::oauth_account(here, &here.account_file).ok_or_else(|| format!("{} has no account record in {}.", here.tool(), here.account_file.display()))?;
    let email = here.field(&acct, &here.o.account_email).map(String::from).ok_or_else(|| format!("{}'s account record has no email.", here.tool()))?;
    saved::keep(here, &email, &oauth, &acct)?;
    remember(here, &email);
    Ok(email)
}

/// Whether a saved login's access or refresh token is expired or nearing expiry (keepalive due).
fn token_needs_keepalive(here: &Here, o: &Value, now_ms: i64) -> bool {
    let token = here.field(o, &here.o.login.access).unwrap_or("");
    let refresh_due = o.get(&here.o.login.refresh_expires).and_then(Value::as_i64).is_some_and(|t| t <= now_ms + REFRESH_LEFT_MS);
    let access_due = token.is_empty() || o.get(&here.o.login.expires).and_then(Value::as_i64).is_some_and(|t| t <= now_ms + TOKEN_LEFT_MS);
    refresh_due || access_due
}

fn identity(here: &Here, email: &str, live: bool) -> airband_core::identity::AccountIdentity {
    if live {
        let folder = here.account_file.parent().map(PathBuf::from).unwrap_or_default();
        let at = crate::adapters::Looking { tool_home: folder.clone(), user_home: folder, env: &|_| None, keychain: &|_| None };
        return crate::adapters::identity_of(&here.tool, &at);
    }
    saved::saved(here, email)
        .ok()
        .flatten()
        .and_then(|d| d.get(saved::RECORD).cloned())
        .map(|r| crate::adapters::identity_in_copy(&here.tool, &here.o.account_file, &Value::Object([(here.o.account_record.clone(), r)].into_iter().collect())))
        .unwrap_or_default()
}

/// Probe an inactive saved login in an isolated `CLAUDE_CONFIG_DIR` via the official `claude` CLI.
/// Strictly refuses if the live login is unknown or shares this account's refresh token (so we never race or
/// invalidate the active login!). Saves back any rotated OAuth tokens written by `claude`.
fn probe_saved(here: &Here, email: &str, force_turn: bool) -> Result<Vec<Limit>, String> {
    // Stage 1: under lock, verify this account is truly inactive and snapshot its saved login + account record.
    let (saved_oauth, saved_acct, orig_refresh) = locked(here, || -> Res<(Value, Value, Option<String>)> {
        let emails = saved::index(here)?;
        let live = live::who(here, &emails)?;
        if matches!(&live, Live::Unknown) || matches!(&live, Live::Known(cur) if cur == email) {
            return Err("Not checked: account is currently active or unknown.".into());
        }
        let live_refresh = live::blob(here)?.and_then(|b| live::oauth(here, &b).and_then(|o| here.field(o, &here.o.login.refresh).map(String::from)));
        let entry = saved::entry(here, email)?;
        let oauth = entry.get(&here.o.login_key).cloned().ok_or(Trouble::SignInAgain)?;
        let saved_refresh = here.field(&oauth, &here.o.login.refresh).map(String::from);
        if live_refresh.is_some() && live_refresh == saved_refresh {
            return Err("Not checked: shares refresh token with the active login.".into());
        }
        let acct = entry.get(saved::RECORD).cloned().unwrap_or_else(|| {
            let mut m = serde_json::Map::new();
            m.insert(here.o.account_email.clone(), Value::String(email.to_string()));
            Value::Object(m)
        });
        Ok((oauth, acct, saved_refresh))
    })
    .and_then(|r| r)
    .map_err(|t| t.said())?;

    // Stage 2: materialize isolated temp config dir + isolated credential item.
    airband_io::files::make_folder(&here.dir).map_err(|e| e.to_string())?;
    let tmp = here.dir.join(format!("probe-{}", airband_core::encode::random_hex(4)));
    airband_io::files::make_folder(&tmp).map_err(|e| e.to_string())?;
    let isolated_item = if cfg!(target_os = "macos") {
        login_item(&here.tool, &here.o, Some(&tmp))
    } else {
        vault::Item::LoginIn(tmp.clone())
    };
    let user = here.user().map_err(|t| t.said())?.to_string();

    let mut account_doc = serde_json::from_str::<Value>(&here.o.account_seed).unwrap_or_else(|_| Value::Object(serde_json::Map::new()));
    if let Some(obj) = account_doc.as_object_mut() {
        obj.insert(here.o.account_record.clone(), saved_acct.clone());
    }
    let write_res = (|| -> Result<(), String> {
        airband_io::files::write_private(&tmp.join(&here.o.account_file), serde_json::to_string_pretty(&account_doc).unwrap_or_default()).map_err(|e| e.to_string())?;
        let mut cred_map = serde_json::Map::new();
        cred_map.insert(here.o.login_key.clone(), saved_oauth.clone());
        here.vault.write(&isolated_item, &user, &Value::Object(cred_map).to_string())
    })();

    let probe_result = match write_res {
        Ok(()) => {
            let res = (here.probe)(Some(&tmp), force_turn);
            // Stage 3: if `claude` rotated tokens inside the isolated config dir, persist them back to `saved`.
            if let Ok(Some(updated_text)) = here.vault.read(&isolated_item, &user)
                && let Ok(updated_doc) = serde_json::from_str::<Value>(&updated_text)
                && let Some(updated_oauth) = updated_doc.get(&here.o.login_key)
                && updated_oauth != &saved_oauth
                && here.field(updated_oauth, &here.o.login.access).is_some()
            {
                let updated_acct = live::oauth_account(here, &tmp.join(&here.o.account_file)).unwrap_or(saved_acct);
                locked(here, || {
                    // Re-verify the account didn't become live while we were probing.
                    let emails = saved::index(here).unwrap_or_default();
                    let still_inactive = match live::who(here, &emails) {
                        Ok(Live::Known(cur)) => cur != email,
                        Ok(Live::Out) => true,
                        _ => false,
                    };
                    let still_same = saved::refresh_token_of(here, email) == orig_refresh;
                    if still_inactive && still_same {
                        saved::keep(here, email, updated_oauth, &updated_acct).ok();
                    }
                })
                .ok();
            }
            res
        }
        Err(e) => Err(e),
    };

    // Always clean up isolated credential item and temp directory.
    here.vault.delete(&isolated_item, &user).ok();
    airband_io::files::remove_folder(&tmp).ok();
    probe_result
}

/// Probe one account (live or inactive) and record any observed limits into `usage_cache`.
fn probe_and_record(here: &Here, email: &str, who: &airband_core::identity::AccountIdentity, is_live: bool, force_turn: bool) -> Result<Vec<Limit>, String> {
    let res = if is_live { (here.probe)(None, force_turn) } else { probe_saved(here, email, force_turn) };
    if let Ok(limits) = &res
        && !limits.is_empty()
    {
        let now = airband_core::clock::now_ms();
        let _ = usage_cache::record_snapshot_in(&here.usage_dir, &here.tool, who, email, limits.clone(), now, &here.station);
    }
    res
}

/// Background keepalive + post-expiration reset refresh for both active and inactive Claude accounts.
/// Returns true if any account's cached usage was updated (so peers should be synced).
fn keep_saved_in(here: &Here, book: &UsageBook) -> bool {
    let Ok(Ok(candidates)) = locked(here, || -> Res<Vec<(String, airband_core::identity::AccountIdentity, bool, bool)>> {
        let mut emails = saved::index(here)?;
        let live = live::who(here, &emails)?;
        if let Live::Known(ref l) = live
            && !emails.contains(l)
        {
            emails.insert(0, l.clone());
        }
        let now = airband_core::clock::now_ms();
        let now_i64 = now as i64;
        let mut due = Vec::new();
        for email in emails {
            let is_live = matches!(&live, Live::Known(l) if l == &email);
            if !is_live && matches!(&live, Live::Unknown) {
                continue;
            }
            let saved_oauth = (!is_live)
                .then(|| saved::entry(here, &email).ok().and_then(|e| e.get(&here.o.login_key).cloned()))
                .flatten();
            if saved_oauth.as_ref().is_some_and(|o| live::is_signed_out(here, o)) {
                continue;
            }
            let who = identity(here, &email, is_live);
            let cached = account_key(&here.tool, &who, &email).and_then(|k| book.get(&k));
            let reset_due = cached.is_some_and(|c| c.needs_reset_refresh(now));
            let token_due = saved_oauth.as_ref().is_some_and(|o| token_needs_keepalive(here, o, now_i64));
            let stale_due = !is_live && cached.is_none_or(|c| now.saturating_sub(c.observed_at) >= KEEPALIVE_EVERY_MS);
            if reset_due || token_due || stale_due {
                // After an expiration time passes, or when refreshing a nearing-expiry token, run a quick
                // Haiku turn so Claude itself resets the expired window back to 0% and rotates tokens.
                let force_turn = reset_due || token_due;
                due.push((email, who, is_live, force_turn));
            }
        }
        Ok(due)
    }) else {
        return false;
    };

    let mut updated = false;
    for (email, who, is_live, force_turn) in candidates {
        let cooldown_key = format!("{}:{email}", here.tool);
        if !crate::adapters::logins::allow_background_probe(&cooldown_key, PROBE_COOLDOWN) {
            continue;
        }
        if let Ok(limits) = probe_and_record(here, &email, &who, is_live, force_turn)
            && !limits.is_empty()
        {
            updated = true;
        }
    }
    updated
}

pub(super) fn keep_saved(tool: &str, o: Service, book: &UsageBook) -> bool {
    keep_saved_in(&Here::this_computer(tool, o), book)
}

fn list_reporting(here: &Here, force_fresh: bool, done: &(dyn Fn(&Account) + Sync)) -> (Vec<Account>, Option<String>) {
    let listed = locked(here, || {
        let mut notes: Vec<String> = Vec::new();
        let mut emails = saved::index(here).unwrap_or_else(|e| {
            notes.push(e.said());
            Vec::new()
        });
        let live = live::who(here, &emails).unwrap_or_else(|e| {
            notes.push(e.said());
            Live::Unknown
        });
        match &live {
            Live::Known(email) => remember(here, email),
            Live::Out => remember(here, ""),
            Live::Unknown => {}
        }
        if let Live::Known(l) = &live
            && !emails.contains(l)
        {
            emails.insert(0, l.clone());
        }
        let accounts: Vec<_> = emails
            .into_iter()
            .map(|e| {
                let is_live = live == Live::Known(e.clone());
                let who = identity(here, &e, is_live);
                let saved_oauth = (!is_live)
                    .then(|| saved::entry(here, &e).ok().and_then(|entry| entry.get(&here.o.login_key).cloned()))
                    .flatten();
                let signed_out = saved_oauth.as_ref().is_some_and(|o| live::is_signed_out(here, o));
                let token_due = !signed_out
                    && saved_oauth.as_ref().is_some_and(|o| token_needs_keepalive(here, o, airband_core::clock::now_ms() as i64));
                (e, who, is_live, token_due, signed_out)
            })
            .collect();
        match (&live, accounts.len()) {
            (Live::Unknown, _) => notes.push(format!("Could not tell which account {} is using. Choose an account to switch to it.", here.tool())),
            (_, 0) => notes.push(format!("{} is not signed in on this computer.", here.tool())),
            (Live::Out, _) => notes.push(format!("{} is signed out on this computer. Choose an account to sign back in.", here.tool())),
            (_, 1) => notes.push("To add another account, on the computer: airband accounts add".into()),
            _ => {}
        }
        (accounts, live != Live::Unknown, notes)
    });
    let (ready, can_probe_inactive, mut notes) = match listed {
        Ok(got) => got,
        Err(why) => return (Vec::new(), Some(why.said())),
    };

    let book = usage_cache::read_in(&here.usage_dir);
    let now = airband_core::clock::now_ms();

    let accounts = std::thread::scope(|s| {
        let checks: Vec<_> = ready
            .into_iter()
            .map(|(email, who, is_live, token_due, signed_out)| {
                let cached = account_key(&here.tool, &who, &email).and_then(|k| book.get(&k)).cloned();
                s.spawn(move || {
                    if signed_out {
                        let row = Account { id: email.clone(), harness: here.tool.clone(), label: email, identity: who, live: false, limits: Vec::new(), problem: Some(Trouble::SignInAgain.said()) };
                        done(&row);
                        return row;
                    }
                    // Fresh observation from this computer or a peer: serve immediately in 0 ms!
                    let max_age = if is_live { ACTIVE_FRESH_MS } else { INACTIVE_FRESH_MS };
                    if !force_fresh
                        && let Some(ref c) = cached
                        && c.is_fresh(now, max_age)
                        && !token_due
                    {
                        let row = Account { id: email.clone(), harness: here.tool.clone(), label: email, identity: who, live: is_live, limits: c.effective_limits(now), problem: None };
                        done(&row);
                        return row;
                    }
                    if !is_live && !can_probe_inactive {
                        let limits = cached.as_ref().map(|c| c.effective_limits(now)).unwrap_or_default();
                        let row = Account { id: email.clone(), harness: here.tool.clone(), label: email, identity: who, live: false, limits, problem: None };
                        done(&row);
                        return row;
                    }
                    let force_turn = cached.as_ref().is_some_and(|c| c.needs_reset_refresh(now)) || token_due;
                    let (limits, problem) = match probe_and_record(here, &email, &who, is_live, force_turn) {
                        Ok(l) => (l, None),
                        Err(why) => {
                            let fallback = cached.as_ref().map(|c| c.effective_limits(now)).unwrap_or_default();
                            if fallback.is_empty() { (Vec::new(), Some(why)) } else { (fallback, None) }
                        }
                    };
                    let row = Account { id: email.clone(), harness: here.tool.clone(), label: email, identity: who, live: is_live, limits, problem };
                    done(&row);
                    row
                })
            })
            .collect();
        checks
            .into_iter()
            .filter_map(|h| h.join().map_err(|_| notes.push("One saved account could not be checked: airband ran into trouble with it.".into())).ok())
            .collect()
    });
    (accounts, (!notes.is_empty()).then(|| notes.join(" ")))
}

static SWITCHES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
const HELD_TIMES: u32 = 5;
const HELD_EVERY: Duration = Duration::from_secs(1);

fn switch_in(here: &Here, id: &str) -> Res<std::thread::JoinHandle<()>> {
    locked(here, || {
        let target = saved::resolve(here, id)?;
        let outgoing = match live::who(here, &saved::index(here)?).map_err(Trouble::not_switched)? {
            Live::Known(e) if e == target => {
                remember(here, &e);
                return Ok(std::thread::spawn(|| {}));
            }
            Live::Known(e) => Some(e),
            Live::Unknown => {
                return Err(Trouble::Said(format!("Could not tell which account {} is currently using. Save it first with airband accounts save.", here.tool())).not_switched());
            }
            Live::Out
                if !cfg!(target_os = "macos")
                    && live::blob(here).map_err(Trouble::not_switched)?.as_ref().and_then(|b| b.get(&here.o.login_key)).is_none()
                    && live::oauth_account(here, &here.account_file).is_some_and(|a| !a.is_null()) =>
            {
                return Err(Trouble::Said(format!("{} keeps its login somewhere airband cannot reach on this computer.", here.tool())).not_switched());
            }
            Live::Out => None,
        };

        let target_entry = saved::entry(here, &target).map_err(Trouble::not_switched)?;
        let incoming = target_entry
            .get(&here.o.login_key)
            .filter(|o| !live::is_signed_out(here, o))
            .cloned()
            .ok_or(Trouble::SignInAgain)
            .map_err(Trouble::not_switched)?;
        let acct = target_entry
            .get(saved::RECORD)
            .filter(|a| a[&here.o.account_id_field].is_string())
            .cloned()
            .ok_or_else(|| Trouble::Said("The saved login has no account record. Sign in again with airband accounts add.".into()).not_switched())?;

        // Prepare the updated account file before touching credentials.
        let record = live::with_oauth_account(here, &here.account_file, &acct).map_err(Trouble::not_switched)?;

        // Save the outgoing account's newest login back first, retrying if a running session refreshed it mid-switch.
        let mut blob = live::blob(here).map_err(Trouble::not_switched)?;
        loop {
            if outgoing.is_none() && blob.as_ref().and_then(|b| live::oauth(here, b)).is_some() {
                return Err(Trouble::Said(format!("{} signed in while switching. Check the account and try again.", here.tool())).not_switched());
            }
            if let (Some(email), Some(blob)) = (&outgoing, &blob) {
                keep_outgoing(here, email, blob).map_err(|e| Trouble::Said(format!("the current login could not be saved first. {e}")).not_switched())?;
            }
            let again = live::blob(here).map_err(Trouble::not_switched)?;
            if again == blob {
                break;
            }
            blob = again;
        }

        // Swap the tool's login inside the live blob, preserving other entries (e.g. mcpOAuth).
        let before = blob.clone().map(|b| Value::Object(b).to_string());
        let mut blob = blob.unwrap_or_default();
        blob.insert(here.o.login_key.clone(), incoming);
        let user = here.user()?;
        let swapped = Value::Object(blob).to_string();
        if let Err(e) = here.vault.write(&here.live, user, &swapped) {
            return Err(match here.vault.read(&here.live, user) {
                Ok(now) if now == before => Trouble::Said(e).not_switched(),
                Ok(now) if now.as_deref() == Some(swapped.as_str()) => Trouble::Said(format!("The switch went half way: the login was swapped and could not be checked ({e}). Switch again, or sign in to {} again.", here.tool())),
                _ => Trouble::Said(format!("Did not switch, and {}'s login changed while switching ({e}). Sign in to {} again if it is signed out.", here.tool(), here.tool())),
            });
        }
        if let Err(e) = live::write_account_file(&here.account_file, record) {
            let undone = match &before {
                Some(before) => here.vault.write(&here.live, user, before),
                None => here.vault.delete(&here.live, user),
            };
            return Err(match undone {
                Ok(()) => e.not_switched(),
                Err(u) => Trouble::Said(format!("The switch went half way: the login was swapped, the account file could not be written ({e}), and the login could not be put back ({u}). Sign in to {} again.", here.tool())),
            });
        }
        remember(here, &target);
        let mine = SWITCHES.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
        let (file, key, id_field) = (here.account_file.clone(), here.o.account_record.clone(), here.o.account_id_field.clone());
        Ok(std::thread::spawn(move || {
            for _ in 0..HELD_TIMES {
                std::thread::sleep(HELD_EVERY);
                if SWITCHES.load(std::sync::atomic::Ordering::SeqCst) != mine {
                    return;
                }
                if !same_account(live::record_in(&file, &key).as_ref(), &acct, &id_field)
                    && let Err(e) = live::set_record(&file, &key, &acct)
                {
                    eprintln!("airband: the account file could not be set back to the account chosen: {e}");
                }
            }
        }))
    })?
}

fn same_account(file: Option<&Value>, acct: &Value, field: &str) -> bool {
    let id = |a: &Value| a.get(field).and_then(|u| u.as_str()).map(String::from);
    matches!((file.and_then(id), id(acct)), (Some(a), Some(b)) if a == b)
}

// ── what the rest of airband calls ──

pub(crate) fn list(tool: &str, o: Service, names_only: bool, force_fresh: bool, done: &(dyn Fn(&Account) + Sync)) -> (Vec<Account>, Option<String>) {
    let here = Here::this_computer(tool, o);
    if names_only { local_accounts(&here) } else { list_reporting(&here, force_fresh, done) }
}

fn remember(here: &Here, id: &str) {
    let path = here.dir.join("in-use");
    if airband_io::files::read_text(&path).ok().flatten().as_deref() != Some(id)
        && airband_io::files::write_private(&path, id).is_err()
    {
        eprintln!("airband: could not remember the current account for {}", here.tool());
    }
}

fn local_accounts(here: &Here) -> (Vec<Account>, Option<String>) {
    let (mut emails, note) = match saved::index(here) {
        Ok(emails) => (emails, None),
        Err(why) => (Vec::new(), Some(why.said())),
    };
    let cached = airband_io::files::read_text(&here.dir.join("in-use")).ok().flatten();
    let active = match cached {
        Some(id) if id.is_empty() => None,
        Some(id) if emails.contains(&id) => Some(id),
        _ => {
            let record = live::oauth_account(here, &here.account_file);
            let unsaved = record.as_ref().and_then(|r| here.field(r, &here.o.account_email)).filter(|email| !emails.iter().any(|e| e == email));
            if let Some(email) = unsaved {
                emails.insert(0, email.to_owned());
            }
            unsaved.map(str::to_owned)
        }
    };
    let book = usage_cache::read_in(&here.usage_dir);
    let now = airband_core::clock::now_ms();
    let mut accounts: Vec<Account> = emails
        .into_iter()
        .map(|email| {
            let in_use = Some(&email) == active.as_ref();
            let who = identity(here, &email, in_use);
            Account { label: email.clone(), id: email, harness: here.tool.clone(), identity: who, live: in_use, ..Account::default() }
        })
        .collect();
    usage_cache::apply(&book, &mut accounts, now);
    (accounts, note)
}

pub(crate) fn switch(tool: &str, o: Service, id: &str) -> Result<std::thread::JoinHandle<()>, String> {
    switch_in(&Here::this_computer(tool, o), id).map_err(|t| t.said())
}

pub(crate) fn unattached(tool: &str, o: Service) -> Option<String> {
    let here = Here::this_computer(tool, o);
    let record = live::oauth_account(&here, &here.account_file)?;
    let email = here.field(&record, &here.o.account_email)?.to_string();
    let saved = saved::index(&here).ok()?;
    (!saved.contains(&email)).then_some(email)
}

pub(crate) fn save(tool: &str, o: Service) -> Result<String, String> {
    let here = Here::this_computer(tool, o);
    locked(&here, || save_live(&here)).and_then(|saved| saved).map_err(|t| t.said())
}

pub(crate) fn add(tool: &str, o: Service, sign_in: &[String]) -> Result<String, String> {
    add_in(&Here::this_computer(tool, o), sign_in).map_err(|t| t.said())
}

fn add_in(here: &Here, sign_in: &[String]) -> Res<String> {
    airband_io::files::make_folder(&here.dir).map_err(|e| e.to_string())?;
    let tmp = here.dir.join(format!("login-{}", airband_core::clock::now_ms()));
    airband_io::files::make_folder(&tmp).map_err(|e| e.to_string())?;
    let service = login_item(&here.tool, &here.o, Some(&tmp));
    if !here.o.account_seed.is_empty() {
        airband_io::files::write_atomic(&tmp.join(&here.o.account_file), &here.o.account_seed).map_err(|e| e.to_string())?;
    }
    println!("A browser opens: sign in to the account to add. The login in use now is not touched.");
    let program = crate::adapters::row_says(&here.tool, airband_core::catalog::ToolKey::Program);
    if sign_in.is_empty() {
        return Err(Trouble::Said(format!("airband does not know how {} is signed in to.", here.tool())));
    }
    let mut cmd = airband_io::child::command(&program);
    cmd.args(sign_in).env(crate::adapters::row_says(&here.tool, airband_core::catalog::ToolKey::HomeEnv), &tmp);
    if !here.o.credentials_env.is_empty() {
        cmd.env_remove(&here.o.credentials_env);
    }
    let status = cmd.status().map_err(|e| Trouble::Said(format!("could not run {program}: {e}")));
    let result = (|| -> Res<String> {
        if !status?.success() {
            return Err("The sign-in did not finish.".into());
        }
        let blob: Value = serde_json::from_str(&here.vault.read(&service, here.user()?)?.ok_or("The sign-in saved no login.")?).map_err(|e| e.to_string())?;
        let oauth = blob.get(&here.o.login_key).cloned().ok_or("The sign-in saved no login for an account.")?;
        let acct = live::oauth_account(here, &tmp.join(&here.o.account_file)).ok_or("The sign-in saved no account record.")?;
        let email = acct.get(&here.o.account_email).and_then(|e| e.as_str()).map(String::from).ok_or("The account record has no email.")?;
        locked(here, || -> Res<()> {
            saved::keep(here, &email, &oauth, &acct)?;
            apply_live_if_inactive_or_same(here, &email, &oauth, &acct);
            Ok(())
        })??;
        Ok(email)
    })();
    if let Ok(user) = here.user()
        && let Err(e) = here.vault.delete(&service, user)
    {
        eprintln!("The sign-in's copy of the login could not be taken out of the keychain ({e}). It is the item {service:?}.");
    }
    if let Err(e) = airband_io::files::remove_folder(&tmp) {
        eprintln!("The sign-in's folder could not be removed ({e}). It is {}.", tmp.display());
    }
    result
}

/// When adding or re-authenticating an account while the live tool is signed out or already on
/// that same account, apply the fresh login to the live credentials file as well; leave any other
/// live account untouched.
fn apply_live_if_inactive_or_same(here: &Here, email: &str, oauth: &Value, acct: &Value) {
    let should_apply = match live::who(here, &saved::index(here).unwrap_or_default()) {
        Ok(Live::Out) => true,
        Ok(Live::Known(current)) if current.eq_ignore_ascii_case(email) => true,
        _ => false,
    };
    if !should_apply {
        return;
    }
    let Ok(user) = here.user() else { return };
    let mut blob = match live::blob(here) {
        Ok(b) => b.unwrap_or_default(),
        Err(_) => return,
    };
    blob.insert(here.o.login_key.clone(), oauth.clone());
    if here.vault.write(&here.live, user, &Value::Object(blob).to_string()).is_err() {
        return;
    }
    if here.account_file.is_file()
        && let Ok(record) = live::with_oauth_account(here, &here.account_file, acct)
        && let Err(e) = live::write_account_file(&here.account_file, record)
    {
        eprintln!("airband: the account file could not be updated for the live login: {e}");
    }
    remember(here, email);
}

pub(crate) fn forget(tool: &str, o: Service, id: &str) -> Result<String, String> {
    let here = Here::this_computer(tool, o);
    locked(&here, || {
        let email = saved::resolve(&here, id)?;
        saved::forget(&here, &email)?;
        Ok(email)
    })
    .and_then(|forgot| forgot)
    .map_err(|t| t.said())
}

#[cfg(test)]
mod tests;
