//! Claude Code's accounts: the logins this computer has saved, which one every session is using, how much of
//! each one's allowance is left, and switching between them. Nothing here leaves the computer except requests
//! to the tool's maker's own servers (its row names them), and no token is ever printed, logged or sent to a radio.
//!
//! The live login is a keychain item (`live`). Every running session reads it again within 30 seconds and
//! before a request, which is why a switch reaches sessions that are already running. `oauthAccount` in Claude
//! Code's account file names the account.
//!
//! Saved logins are kept beside it (`saved`). A login's refresh token changes every time it is used: Claude Code
//! refreshes the live one, the tower refreshes saved ones, and a switch saves the outgoing login back first. A
//! saved copy of the login in use shares its refresh token, so it is never refreshed: that would sign the live
//! one out. And there can be one keeper of saved logins on a computer: a second tool holding copies of the same
//! logins would log this one out, and be logged out by it.
//!
//! On a Mac the live login is the keychain item, and saved ones are keychain items beside it. On Linux and Windows
//! Claude Code keeps its login in a file instead (`.credentials.json` in its folder, or in the folder its row's
//! `credentials_env` names), which is read the same way; saved logins are sealed in one file in airband's folder.
//! Claude Code on Windows can be set to keep its login in the system's credential store instead, which airband
//! does not reach: a switch there is refused (`switch_in`), never half done.
mod live;
mod saved;
mod service;
mod vault;

use crate::config;
use airband_core::radio::Account;
use live::Live;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::path::PathBuf;
use std::time::Duration;

type Res<T> = Result<T, Trouble>;

use super::HARNESS;

/// What went wrong with an account, by its kind. What he reads is made of it only where it leaves this module
/// (`said`); nothing is decided here by what a sentence says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Trouble {
    /// The saved login has gone or was refused for good: he signs in to it again.
    SignInAgain,
    /// The service refused the login it was asked with: it has run out.
    Expired,
    /// Not refreshed: which account is in use is not known, and it may be this one, whose refresh would sign
    /// the live login out.
    MayBeInUse,
    /// A switch that changed nothing, and why.
    NotSwitched(Box<Trouble>),
    /// Anything else, in words for him.
    Said(String),
}

impl Trouble {
    /// What he reads.
    pub(super) fn said(&self) -> String {
        match self {
            Trouble::SignInAgain => "Sign in to it again on the computer: airband accounts add".into(),
            Trouble::Expired => "Its login has run out.".into(),
            Trouble::MayBeInUse => format!("Not checked: {} did not say which account is in use, so this login was not refreshed in case it is that one.", maker()),
            Trouble::NotSwitched(why) => format!("Did not switch: {}", why.said()),
            Trouble::Said(said) => said.clone(),
        }
    }
    /// A switch that changed nothing, for this reason.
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

/// What Claude Code's row says about it.
fn row(what: impl airband_core::catalog::Key) -> String {
    crate::adapters::row_says(HARNESS, what)
}
/// The arguments that start a sign-in, as the row lists them; nothing when it lists none, never the tool run bare.
pub(crate) fn sign_in_args() -> Option<Vec<String>> {
    crate::adapters::tool_row(HARNESS).and_then(|t| t.said(crate::adapters::tools::claude_code::Row::SignIn)).and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_str).map(String::from).collect::<Vec<_>>()).filter(|a| !a.is_empty())
}

/// Where in the tool's login item, and in a saved copy of it, the account's login is kept: its row says.
pub(super) fn login_key() -> String {
    row(crate::adapters::tools::claude_code::Row::LoginKey)
}
/// What the tool is called, and who makes it, as its row has them: for what he is told.
fn tool() -> String {
    crate::adapters::called(HARNESS).0
}
fn maker() -> String {
    crate::adapters::called(HARNESS).1
}

/// Where everything is for one run: the keychain, the service, the files. The environment can point them
/// elsewhere so the whole thing can be tried against made-up logins and a stand-in server, without touching a
/// real login; the tests build one of their own.
struct Here {
    vault: Box<dyn vault::Vault>,
    api: String,
    token_url: String,
    /// airband's own folder for these accounts: the list of saved ones, and the lock.
    dir: PathBuf,
    /// Claude Code's account file, which holds `oauthAccount`.
    account_file: PathBuf,
    /// Where Claude Code keeps the login in use.
    live: vault::Item,
    /// The account the keychain items are kept under: this computer's login name.
    user: Res<String>,
}

fn sha8(s: &str) -> String {
    airband_core::encode::hex(&Sha256::digest(s.as_bytes())[..4])
}

/// Where Claude Code keeps its login for a home folder. On a Mac, the keychain item, named after the folder when it
/// was moved from the usual one. Elsewhere, the folder its login file is in: the one its row's `credentials_env`
/// names when that is set, else the home folder itself.
fn login_item(moved: Option<&std::path::Path>) -> vault::Item {
    if !cfg!(target_os = "macos") {
        let named = crate::adapters::env(&row(crate::adapters::tools::claude_code::Row::CredentialsEnv)).filter(|d| !d.is_empty()).map(PathBuf::from);
        return vault::Item::LoginIn(named.or_else(|| moved.map(PathBuf::from)).unwrap_or_else(|| config::home().join(row(airband_core::catalog::ToolKey::Home))));
    }
    vault::Item::Keychain(match moved {
        Some(d) => format!("{}-{}", row(crate::adapters::tools::claude_code::Row::KeychainService), sha8(&d.to_string_lossy())),
        None => row(crate::adapters::tools::claude_code::Row::KeychainService),
    })
}

use crate::adapters::stand_in;

impl Here {
    /// This computer's keychain, account service and files. The end-to-end suites put a stand-in in place of the
    /// account service and the keychain items; only a build made with the `stand-ins` feature reads those: the
    /// airband he installs never does, so nothing set in his shell can send his logins anywhere else.
    fn this_computer() -> Here {
        let place = |key: &str, default: String| stand_in(key).unwrap_or(default);
        let moved = crate::adapters::moved_home(HARNESS);
        let live = stand_in("AIRBAND_STAND_IN_LIVE_ITEM").map(vault::Item::Keychain).unwrap_or_else(|| login_item(moved.as_deref()));
        let vault: Box<dyn vault::Vault> = if cfg!(target_os = "macos") { Box::new(vault::Keychain { saved: place("AIRBAND_STAND_IN_VAULT_ITEM", "airband".into()) }) } else { Box::new(vault::Files { sealed: dir().join("logins.sealed") }) };
        Here {
            vault,
            api: place("AIRBAND_STAND_IN_ACCOUNTS", row(crate::adapters::tools::claude_code::Row::AccountsApi)),
            token_url: place("AIRBAND_STAND_IN_TOKENS", row(crate::adapters::tools::claude_code::Row::AccountsToken)),
            dir: dir(),
            account_file: moved.unwrap_or_else(config::home).join(row(crate::adapters::tools::claude_code::Row::AccountFile)),
            live,
            user: config::account().map(|a| a.login).filter(|l| !l.is_empty()).ok_or_else(|| "This computer's account has no login name.".into()),
        }
    }
    fn user(&self) -> Res<&str> {
        self.user.as_deref().map_err(|e| e.clone())
    }
}

/// airband's folder for Claude Code.
pub(super) fn dir() -> PathBuf {
    config::dir().join(HARNESS)
}

/// Saved logins sealed by this machine's id alone, sealed again under a secret of his own where this run has one
/// (`crate::vault::strengthen` does the same for the tower's keys): the tower, at its start. True when they were.
/// Never on a Mac, where they are in the keychain.
pub(crate) fn strengthen() -> Result<bool, String> {
    if cfg!(target_os = "macos") {
        return Ok(false);
    }
    let _held = crate::lock::take(&dir().join("accounts.lock"))?;
    vault::Files { sealed: dir().join("logins.sealed") }.strengthen()
}

/// One thing at a time across every airband process on this computer: a saved login must never be refreshed
/// twice at once, or switched while it is being refreshed.
fn locked<T>(here: &Here, work: impl FnOnce() -> T) -> Res<T> {
    let _held = crate::lock::take(&here.dir.join("accounts.lock"))?;
    Ok(work())
}

/// Save the login Claude Code is using now. Returns its email.
/// Keep the newest login of the account a switch moves away from, known to be `email`: found by the server
/// or by the refresh token a saved copy shares. Its record is the saved one, or the server's when there is none.
fn keep_outgoing(here: &Here, email: &str, blob: &serde_json::Map<String, Value>) -> Res<()> {
    let oauth = blob.get(&login_key()).ok_or_else(|| format!("{} is signed in with an API key or a setup token, which cannot be switched.", tool()))?;
    let acct = match saved::entry(here, email).ok().and_then(|e| e.get("oauthAccount").filter(|a| a["accountUuid"].is_string()).cloned()) {
        Some(acct) => acct,
        None => service::profile(here, access_token(oauth)?).filter(|(e, _)| e == email).map(|(_, a)| a).ok_or_else(|| format!("Could not tell which account {} is signed in to: {} did not say.", tool(), maker()))?,
    };
    saved::keep(here, email, oauth, &acct)
}

/// A login's access token. A login with none is said, never sent as an empty one.
fn access_token(oauth: &Value) -> Res<&str> {
    oauth.get("accessToken").and_then(|t| t.as_str()).filter(|t| !t.is_empty()).ok_or_else(|| format!("{} is signed in without an access token. Sign in to it again.", tool()).into())
}

fn save_live(here: &Here) -> Res<String> {
    let blob = live::blob(here)?.ok_or_else(|| format!("{} is not signed in on this computer.", tool()))?;
    let oauth = blob.get(&login_key()).cloned().ok_or_else(|| format!("{} is signed in with an API key or a setup token, which cannot be switched.", tool()))?;
    // whose login it is, from the server and never from the file a switch itself rewrites
    let (email, acct) = service::profile(here, access_token(&oauth)?).ok_or_else(|| format!("Could not tell which account {} is signed in to: {} did not say.", tool(), maker()))?;
    saved::keep(here, &email, &oauth, &acct)?;
    Ok(email)
}

/// A saved login's access token. One that has run out or is about to is refreshed, with the new login saved at
/// once, but only when `may_refresh`: never while the login in use may be this one.
fn saved_token(here: &Here, email: &str, may_refresh: bool) -> Res<String> {
    let entry = saved::entry(here, email)?;
    let o = entry.get(login_key()).ok_or(Trouble::SignInAgain)?;
    let token = o.get("accessToken").and_then(|x| x.as_str()).unwrap_or("");
    let now = airband_core::clock::now_ms() as i64;
    /// A saved login is refreshed when its access token has under two minutes left, and also while its refresh
    /// token has under a week left, so a login unused for weeks never lapses.
    const TOKEN_LEFT_MS: i64 = 120_000;
    const REFRESH_LEFT_MS: i64 = 7 * 86_400_000;
    let refresh_good = o.get("refreshTokenExpiresAt").and_then(|x| x.as_i64()).is_none_or(|t| t > now + REFRESH_LEFT_MS);
    if refresh_good && !token.is_empty() && o.get("expiresAt").and_then(|x| x.as_i64()).is_some_and(|t| t > now + TOKEN_LEFT_MS) {
        return Ok(token.to_string());
    }
    if !may_refresh {
        return Err(Trouble::MayBeInUse);
    }
    let n = service::refresh(here, o)?;
    let new_token = n["accessToken"].as_str().filter(|t| !t.is_empty()).ok_or(Trouble::SignInAgain)?.to_string();
    // the account record it was saved with, or the real one fetched now with its own token
    let acct = entry.get("oauthAccount").filter(|a| a["accountUuid"].is_string()).cloned().or_else(|| service::profile(here, &new_token).map(|(_, a)| a)).ok_or(Trouble::SignInAgain)?;
    saved::keep(here, email, &n, &acct)?;
    Ok(new_token)
}

/// Who a login is, as Claude Code's own account record says, read the way the tool's row says and never from the
/// email: the live one's where Claude Code keeps it (the folder its account file is in, moved or not), a saved
/// one's from the record kept with it. A login by email is never known by a key: keys are not looked at here.
fn identity(here: &Here, email: &str, live: bool) -> airband_core::identity::AccountIdentity {
    if live {
        let folder = here.account_file.parent().map(PathBuf::from).unwrap_or_default();
        let at = crate::adapters::Looking { tool_home: folder.clone(), user_home: folder, env: &|_| None, keychain: &|_| None };
        return crate::adapters::identity_of(HARNESS, &at);
    }
    saved::saved(here, email).ok().flatten().map(|d| crate::adapters::identity_in_copy(HARNESS, &row(crate::adapters::tools::claude_code::Row::AccountFile), &d)).unwrap_or_default()
}

fn account(email: String, identity: airband_core::identity::AccountIdentity, live: bool, checked: Res<Vec<airband_core::radio::Limit>>) -> Account {
    let (limits, problem) = match checked {
        Ok(l) => (l, None),
        // the login in use is refreshed by the sessions that use it, so a refusal means none has lately
        Err(Trouble::Expired) if live => (Vec::new(), Some("Not checked: no session has used it lately.".to_string())),
        Err(other) => (Vec::new(), Some(other.said())),
    };
    Account { id: email.clone(), harness: HARNESS.into(), label: email, identity, live, limits, problem }
}

fn list_in(here: &Here) -> (Vec<Account>, Option<String>) {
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
        if let Live::Known(l) = &live
            && !emails.contains(l)
        {
            emails.insert(0, l.clone());
        }
        let may_refresh = live != Live::Unknown;
        // each account is asked about at the same time; a saved login is only ever refreshed here, under the lock
        let accounts: Vec<Account> = std::thread::scope(|s| {
            let checks: Vec<_> = emails
                .into_iter()
                .map(|e| {
                    let is_live = live == Live::Known(e.clone());
                    s.spawn(move || {
                        let token = if is_live { live::token(here).ok_or_else(|| Trouble::Said(format!("{} is not signed in.", tool()))) } else { saved_token(here, &e, may_refresh) };
                        account(e.clone(), identity(here, &e, is_live), is_live, token.and_then(|t| service::usage(here, &t)))
                    })
                })
                .collect();
            // one whose check failed inside is said, not left off the list as if it were not saved
            checks.into_iter().filter_map(|h| h.join().map_err(|_| notes.push("One saved account could not be checked: airband ran into trouble with it.".into())).ok()).collect()
        });
        match (&live, accounts.len()) {
            (Live::Unknown, _) => notes.push(format!("Could not tell which account {} is using just now: {} did not say.", tool(), maker())),
            (_, 0) => notes.push(format!("{} is not signed in on this computer.", tool())),
            (_, 1) => notes.push("To add another account, on the computer: airband accounts add".into()),
            _ => {}
        }
        (accounts, (!notes.is_empty()).then(|| notes.join(" ")))
    });
    listed.unwrap_or_else(|why| (Vec::new(), Some(why.said())))
}

static SWITCHES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
/// After a switch the account's name is held in place this many times, this far apart (five seconds in all): a
/// session still on the old login may write its own back meanwhile.
const HELD_TIMES: u32 = 5;
const HELD_EVERY: Duration = Duration::from_secs(1);

fn switch_in(here: &Here, id: &str) -> Res<std::thread::JoinHandle<()>> {
    locked(here, || {
        let target = saved::resolve(here, id)?;
        // which account is in use comes first: a saved copy of it must not be refreshed, and asking blind could be
        // refreshing that very login
        let outgoing = match live::who(here, &saved::index(here)?).map_err(Trouble::not_switched)? {
            Live::Known(e) if e == target => return Ok(std::thread::spawn(|| {})),
            Live::Unknown => return Err(Trouble::Said(format!("{} did not say which account {} is using just now, and switching without knowing could sign it out. Try again in a moment.", maker(), tool())).not_switched()),
            Live::Known(e) => Some(e),
            // Off the Mac, an account named in the account file with no login file beside it is one whose login
            // is kept where airband does not reach (Windows' credential store): writing a login file there would
            // leave the account file naming one account and the login another
            Live::Out if !cfg!(target_os = "macos") && live::oauth_account(&here.account_file).is_some_and(|a| !a.is_null()) => {
                return Err(Trouble::Said(format!("{} keeps its login somewhere airband cannot reach on this computer.", tool())).not_switched());
            }
            Live::Out => None,
        };
        // the account record Claude Code is given is the real one, asked for with that account's own token;
        // without it there is no switch, rather than a record made up from the email
        let token = saved_token(here, &target, true)?;
        let acct = service::profile(here, &token).map(|(_, a)| a).ok_or_else(|| Trouble::Said(format!("{} would not say whose login that is just now. Try again in a moment.", maker())).not_switched())?;
        let incoming = saved::entry(here, &target)?.get(login_key()).cloned().ok_or(Trouble::SignInAgain)?;
        // the account file must take the new record, or the login is not swapped at all
        let record = live::with_oauth_account(&here.account_file, &acct).map_err(Trouble::not_switched)?;
        // Keep the outgoing account's newest login (its refresh token has changed since it was saved), then read
        // the live item once more: the running tool may have refreshed it meanwhile, and the copy kept must be
        // the one it uses. What it holds when it is written over is what was kept.
        let mut blob = live::blob(here).map_err(Trouble::not_switched)?;
        loop {
            if let (Some(email), Some(blob)) = (&outgoing, &blob) {
                keep_outgoing(here, email, blob).map_err(|e| Trouble::Said(format!("the current login could not be saved first. {e}")).not_switched())?;
            }
            let again = live::blob(here).map_err(Trouble::not_switched)?;
            if again == blob {
                break;
            }
            blob = again;
        }
        // swap the maker's own login inside the live item, keeping the other logins beside it
        let before = blob.clone().map(|b| Value::Object(b).to_string());
        let mut blob = blob.unwrap_or_default();
        blob.insert(login_key(), incoming);
        let user = here.user()?;
        let swapped = Value::Object(blob).to_string();
        if let Err(e) = here.vault.write(&here.live, user, &swapped) {
            // what the item holds now says what became of it: as before, nothing changed; anything else was
            // written by something besides this switch, and he is told so, with nothing written over it
            return Err(match here.vault.read(&here.live, user) {
                Ok(now) if now == before => Trouble::Said(e).not_switched(),
                Ok(now) if now.as_deref() == Some(swapped.as_str()) => Trouble::Said(format!("The switch went half way: the login was swapped and could not be checked ({e}). Switch again, or sign in to {} again.", tool())),
                _ => Trouble::Said(format!("Did not switch, and {}'s login changed while switching ({e}). Sign in to {} again if it is signed out.", tool(), tool())),
            });
        }
        if let Err(e) = live::write_account_file(&here.account_file, record) {
            // the login goes back as it was, so the two never disagree
            let undone = match &before {
                Some(before) => here.vault.write(&here.live, user, before),
                None => here.vault.delete(&here.live, user),
            };
            return Err(match undone {
                Ok(()) => e.not_switched(),
                Err(u) => Trouble::Said(format!("The switch went half way: the login was swapped, the account file could not be written ({e}), and the login could not be put back ({u}). Sign in to {} again.", tool())),
            });
        }
        // a later switch ends this one's hold, or the two would fight over the name
        let mine = SWITCHES.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
        let file = here.account_file.clone();
        Ok(std::thread::spawn(move || {
            for _ in 0..HELD_TIMES {
                std::thread::sleep(HELD_EVERY);
                if SWITCHES.load(std::sync::atomic::Ordering::SeqCst) != mine {
                    return;
                }
                if !same_account(live::oauth_account(&file).as_ref(), &acct)
                    && let Err(e) = live::set_oauth_account(&file, &acct)
                {
                    eprintln!("airband: the account file could not be set back to the account chosen: {e}");
                }
            }
        }))
    })?
}

/// Whether the account file holds this account: by the account's own id, never by its email.
fn same_account(file: Option<&Value>, acct: &Value) -> bool {
    let id = |a: &Value| a.get("accountUuid").and_then(|u| u.as_str()).map(String::from);
    matches!((file.and_then(id), id(acct)), (Some(a), Some(b)) if a == b)
}

// ── what the rest of airband calls ──

/// Every account, with its allowances, and anything he should know about the list.
pub(crate) fn list() -> (Vec<Account>, Option<String>) {
    list_in(&Here::this_computer())
}

/// Make a saved account the one every running session uses. The login is swapped at once; the returned thread
/// then holds the account's name in place for a few seconds, because a session still on the old login may
/// write its own back.
pub(crate) fn switch(id: &str) -> Result<std::thread::JoinHandle<()>, String> {
    switch_in(&Here::this_computer(), id).map_err(|t| t.said())
}

/// `airband accounts save`: keep the login Claude Code is using now.
pub(crate) fn save() -> Result<String, String> {
    let here = Here::this_computer();
    locked(&here, || save_live(&here)).and_then(|saved| saved).map_err(|t| t.said())
}

/// `airband accounts add`: sign in to another account in a private folder, so the login in use and every
/// running session are untouched, then keep that login.
pub(crate) fn add() -> Result<String, String> {
    add_in(&Here::this_computer()).map_err(|t| t.said())
}
fn add_in(here: &Here) -> Res<String> {
    airband_io::files::make_folder(&here.dir).map_err(|e| e.to_string())?;
    let tmp = here.dir.join(format!("login-{}", airband_core::clock::now_ms()));
    airband_io::files::make_folder(&tmp).map_err(|e| e.to_string())?;
    let service = login_item(Some(&tmp));
    // what the tool's own account file must hold for a sign-in to start at once, as its row has it
    airband_io::files::write_atomic(&tmp.join(row(crate::adapters::tools::claude_code::Row::AccountFile)), row(crate::adapters::tools::claude_code::Row::AccountSeed)).map_err(|e| e.to_string())?;
    println!("A browser opens: sign in to the account to add. The login in use now is not touched.");
    let program = row(airband_core::catalog::ToolKey::Program);
    let status = airband_io::child::command(&program).args(sign_in_args().ok_or_else(|| Trouble::Said(format!("airband does not know how {} is signed in to.", tool())))?).env(row(airband_core::catalog::ToolKey::HomeEnv), &tmp).env_remove(row(crate::adapters::tools::claude_code::Row::CredentialsEnv)).status().map_err(|e| Trouble::Said(format!("could not run {program}: {e}")));
    let result = (|| -> Res<String> {
        if !status?.success() {
            return Err("The sign-in did not finish.".into());
        }
        let blob: Value = serde_json::from_str(&here.vault.read(&service, here.user()?)?.ok_or("The sign-in saved no login.")?).map_err(|e| e.to_string())?;
        let oauth = blob.get(login_key()).cloned().ok_or("The sign-in saved no login for an account.")?;
        let acct = live::oauth_account(&tmp.join(row(crate::adapters::tools::claude_code::Row::AccountFile))).ok_or("The sign-in saved no account record.")?;
        let email = acct.get(row(crate::adapters::tools::claude_code::Row::AccountEmail)).and_then(|e| e.as_str()).map(String::from).ok_or("The account record has no email.")?;
        locked(here, || saved::keep(here, &email, &oauth, &acct))??;
        Ok(email)
    })();
    // the sign-in's own copy, in an item of its own: one left behind is said, never passed over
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

/// `airband accounts forget <account>`: delete a saved login.
pub(crate) fn forget(id: &str) -> Result<String, String> {
    let here = Here::this_computer();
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
