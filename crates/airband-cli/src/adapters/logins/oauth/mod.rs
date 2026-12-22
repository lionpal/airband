//! Logins kept by an account service (OAuth): the logins this computer has saved for a tool whose row says so
//! (`logins.oauth`), which one every session is using, how much of each one's allowance is left, and switching
//! between them. Nothing here knows any tool: its row names the service, the places its login is kept and the
//! shape of what it keeps. Nothing leaves the computer except requests to the tool's maker's own servers (its row
//! names them), and no token is ever printed, logged or sent to a radio.
//!
//! The live login is a keychain item (`live`) holding JSON, with the maker's login under the key the row names
//! beside the tool's other logins. A tool that reads it again before each request takes a switch in sessions
//! already running. The tool's account file names the account (its row's `account_record`).
//!
//! Saved logins are kept beside it (`saved`). A login's refresh token changes every time it is used: the tool
//! refreshes the live one, the tower refreshes saved ones, and a switch saves the outgoing login back first. A
//! saved copy of the login in use shares its refresh token, so it is never refreshed: that would sign the live
//! one out. And there can be one keeper of saved logins on a computer: a second tool holding copies of the same
//! logins would log this one out, and be logged out by it.
//!
//! On a Mac the live login is the keychain item, and saved ones are keychain items beside it. On Linux and Windows
//! the tool keeps its login in a file instead (its row's `credentials_file`, in its folder or the folder its row's
//! `credentials_env` names), which is read the same way; saved logins are sealed in one file in airband's folder.
//! A tool on Windows set to keep its login in the system's credential store instead is not reached: a switch
//! there is refused (`switch_in`), never half done.
mod live;
mod saved;
mod service;
pub(super) mod vault;

use crate::config;
use airband_core::radio::Account;
use live::Live;
use serde::Deserialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::path::PathBuf;
use std::time::Duration;

type Res<T> = Result<T, Trouble>;

/// What a tool's row says under `logins.oauth`.
#[derive(Debug, Clone, Deserialize)]
pub(crate) struct Service {
    /// The account service's address, and what every question to it carries besides the login's token.
    pub(crate) api: String,
    #[serde(default)]
    pub(crate) headers: std::collections::BTreeMap<String, String>,
    /// Where a saved login's refresh token is traded for a new login, and the client a login that names none was
    /// made by.
    pub(crate) token: String,
    pub(crate) client: String,
    pub(crate) profile: Profile,
    pub(crate) usage: Usage,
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

/// The names of the fields in the maker's login.
#[derive(Debug, Clone, Deserialize)]
pub(crate) struct LoginFields {
    pub(crate) access: String,
    pub(crate) refresh: String,
    /// The reason the tool signed out, when it leaves a record with both tokens cleared.
    pub(crate) ended: Option<String>,
    pub(crate) expires: String,
    pub(crate) refresh_expires: String,
    pub(crate) scopes: String,
    pub(crate) client: String,
}

/// The profile question: whose a token is. Its answer makes the tool's account record, field by field.
#[derive(Debug, Clone, Deserialize)]
pub(crate) struct Profile {
    pub(crate) path: String,
    /// Where the answer has the account's email.
    pub(crate) email: Vec<String>,
    /// The record's field that is the account's own id: an account is known by it, never by its email.
    pub(crate) id: String,
    pub(crate) record: Vec<RecordField>,
}

/// One field of the account record: where in the profile answer it is, and whether there is no record without it.
#[derive(Debug, Clone, Deserialize)]
pub(crate) struct RecordField {
    pub(crate) field: String,
    pub(crate) at: Vec<String>,
    #[serde(default)]
    pub(crate) needed: bool,
}

/// The usage question: how much of an account is used, window by window.
#[derive(Debug, Clone, Deserialize)]
pub(crate) struct Usage {
    pub(crate) path: String,
    pub(crate) windows: Vec<Window>,
    /// In each window: the field with how much is used, what that is out of, and when it starts again.
    pub(crate) used: String,
    pub(crate) per: f64,
    pub(crate) resets: String,
}

/// One window of the usage answer: what he reads it as, and its key.
#[derive(Debug, Clone, Deserialize)]
pub(crate) struct Window {
    pub(crate) name: String,
    pub(crate) key: String,
}

/// What went wrong with an account, by its kind. What he reads is made of it only where it leaves this module
/// (`said`); nothing is decided here by what a sentence says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Trouble {
    /// The saved login has gone or was refused for good: he signs in to it again.
    SignInAgain,
    /// The service refused the login it was asked with: it has run out.
    Expired,
    /// Not refreshed: which account is in use is not known, and it may be this one, whose refresh would sign
    /// the live login out. Who did not say.
    MayBeInUse(String),
    /// The service answered a refresh with this status, which is neither a new login nor trouble of its own.
    WouldNotRefresh(String, u16),
    /// A switch that changed nothing, and why.
    NotSwitched(Box<Trouble>),
    /// Anything else, in words for him.
    Said(String),
}

impl Trouble {
    /// What he reads.
    pub(super) fn said(&self) -> String {
        match self {
            Trouble::SignInAgain => "Sign in again with airband accounts add on the computer, then select the account.".into(),
            Trouble::Expired => "This login was refused. Sign in again with airband accounts add or choose another account.".into(),
            Trouble::MayBeInUse(_) => "Not checked yet. Choose an account to switch to it.".into(),
            Trouble::WouldNotRefresh(maker, status) => format!("{maker} would not refresh this login ({status})."),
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

/// Where everything is for one run: the keychain, the service, the files. The environment can point them
/// elsewhere so the whole thing can be tried against made-up logins and a stand-in server, without touching a
/// real login; the tests build one of their own.
struct Here {
    /// The tool, and what its row says of its logins.
    tool: String,
    o: Service,
    vault: Box<dyn vault::Vault>,
    api: String,
    token_url: String,
    /// airband's own folder for these accounts: the list of saved ones, and the lock.
    dir: PathBuf,
    /// The tool's account file, which holds the account record.
    account_file: PathBuf,
    /// Where the tool keeps the login in use.
    live: vault::Item,
    /// The account the keychain items are kept under: this computer's login name.
    user: Res<String>,
}

fn sha8(s: &str) -> String {
    airband_core::encode::hex(&Sha256::digest(s.as_bytes())[..4])
}

/// Where the tool keeps its login for a home folder. On a Mac, the keychain item, named after the folder when it
/// was moved from the usual one. Elsewhere, the folder its login file is in: the one its row's `credentials_env`
/// names when that is set, else the home folder itself.
fn login_item(tool: &str, o: &Service, moved: Option<&std::path::Path>) -> vault::Item {
    if !cfg!(target_os = "macos") {
        let named = (!o.credentials_env.is_empty()).then(|| crate::adapters::env(&o.credentials_env)).flatten().filter(|d| !d.is_empty()).map(PathBuf::from);
        return vault::Item::LoginIn(named.or_else(|| moved.map(PathBuf::from)).unwrap_or_else(|| config::home().join(crate::adapters::row_says(tool, airband_core::catalog::ToolKey::Home))));
    }
    vault::Item::Keychain(match moved {
        Some(d) => format!("{}-{}", o.keychain_service, sha8(&d.to_string_lossy())),
        None => o.keychain_service.clone(),
    })
}

use crate::adapters::stand_in;

impl Here {
    /// This computer's keychain, account service and files. The end-to-end suites put a stand-in in place of the
    /// account service and the keychain items; only a build made with the `stand-ins` feature reads those: the
    /// airband he installs never does, so nothing set in his shell can send his logins anywhere else.
    fn this_computer(tool: &str, o: Service) -> Here {
        let place = |key: &str, default: String| stand_in(key).unwrap_or(default);
        let moved = crate::adapters::moved_home(tool);
        let live = stand_in("AIRBAND_STAND_IN_LIVE_ITEM").map(vault::Item::Keychain).unwrap_or_else(|| login_item(tool, &o, moved.as_deref()));
        let vault: Box<dyn vault::Vault> = if cfg!(target_os = "macos") { Box::new(vault::Keychain { saved: place("AIRBAND_STAND_IN_VAULT_ITEM", o.saved_keychain.clone()) }) } else { Box::new(vault::Files { sealed: dir(tool).join("logins.sealed"), credentials_file: o.credentials_file.clone() }) };
        Here {
            tool: tool.to_string(),
            vault,
            api: place("AIRBAND_STAND_IN_ACCOUNTS", o.api.clone()),
            token_url: place("AIRBAND_STAND_IN_TOKENS", o.token.clone()),
            dir: dir(tool),
            account_file: moved.unwrap_or_else(config::home).join(&o.account_file),
            live,
            user: config::account().map(|a| a.login).filter(|l| !l.is_empty()).ok_or_else(|| "This computer's account has no login name.".into()),
            o,
        }
    }
    fn user(&self) -> Res<&str> {
        self.user.as_deref().map_err(|e| e.clone())
    }
    /// What the tool is called, and who makes it, as its row has them: for what he is told.
    fn tool(&self) -> String {
        crate::adapters::called(&self.tool).0
    }
    fn maker(&self) -> String {
        crate::adapters::called(&self.tool).1
    }
    /// A field of the maker's login, by what it is.
    fn field<'a>(&self, login: &'a Value, name: &str) -> Option<&'a str> {
        login.get(name)?.as_str().filter(|t| !t.is_empty())
    }
}

/// airband's folder for a tool's logins.
fn dir(tool: &str) -> PathBuf {
    config::dir().join(tool)
}

/// Saved logins sealed by this machine's id alone, sealed again under a secret of his own where this run has one
/// (`crate::vault::strengthen` does the same for the tower's keys): the tower, at its start. True when they were.
/// Never on a Mac, where they are in the keychain.
pub(crate) fn strengthen(tool: &str, o: &Service) -> Result<bool, String> {
    if cfg!(target_os = "macos") {
        return Ok(false);
    }
    let _held = crate::lock::take(&dir(tool).join("accounts.lock"))?;
    vault::Files { sealed: dir(tool).join("logins.sealed"), credentials_file: o.credentials_file.clone() }.strengthen()
}

/// One thing at a time across every airband process on this computer: a saved login must never be refreshed
/// twice at once, or switched while it is being refreshed.
fn locked<T>(here: &Here, work: impl FnOnce() -> T) -> Res<T> {
    let _held = crate::lock::take(&here.dir.join("accounts.lock"))?;
    Ok(work())
}

/// Keep the newest login of the account a switch moves away from, known to be `email`: found by the server
/// or by the refresh token a saved copy shares. Its record is the saved one, or the server's when there is none.
fn keep_outgoing(here: &Here, email: &str, blob: &serde_json::Map<String, Value>) -> Res<()> {
    let oauth = live::oauth(here, blob).ok_or_else(|| format!("{}'s login changed while switching. Try again.", here.tool()))?;
    let acct = match saved::entry(here, email).ok().and_then(|e| e.get(saved::RECORD).filter(|a| a[&here.o.profile.id].is_string()).cloned()) {
        Some(acct) => acct,
        None => service::profile(here, access_token(here, oauth)?).filter(|(e, _)| e == email).map(|(_, a)| a).ok_or_else(|| format!("Could not tell which account {} is signed in to: {} did not say.", here.tool(), here.maker()))?,
    };
    saved::keep(here, email, oauth, &acct)
}

/// A login's access token. A login with none is said, never sent as an empty one.
fn access_token<'a>(here: &Here, oauth: &'a Value) -> Res<&'a str> {
    here.field(oauth, &here.o.login.access).ok_or_else(|| format!("{} is signed in without an access token. Sign in to it again.", here.tool()).into())
}

fn save_live(here: &Here) -> Res<String> {
    let blob = live::blob(here)?.ok_or_else(|| format!("{} is not signed in on this computer.", here.tool()))?;
    let oauth = blob.get(&here.o.login_key).cloned().ok_or_else(|| format!("{} is signed in with an API key or a setup token, which cannot be switched.", here.tool()))?;
    // whose login it is, from the server and never from the file a switch itself rewrites
    let (email, acct) = service::profile(here, access_token(here, &oauth)?).ok_or_else(|| format!("Could not tell which account {} is signed in to: {} did not say.", here.tool(), here.maker()))?;
    saved::keep(here, &email, &oauth, &acct)?;
    remember(here, &email);
    Ok(email)
}

/// A saved login's access token. One that has run out or is about to is refreshed, with the new login saved at
/// once, but only when `may_refresh`: never while the login in use may be this one.
fn saved_token(here: &Here, email: &str, may_refresh: bool) -> Res<String> {
    let entry = saved::entry(here, email)?;
    let o = entry.get(&here.o.login_key).ok_or(Trouble::SignInAgain)?;
    let token = here.field(o, &here.o.login.access).unwrap_or("");
    let now = airband_core::clock::now_ms() as i64;
    /// A saved login is refreshed when its access token has under two minutes left, and also while its refresh
    /// token has under a week left, so a login unused for weeks never lapses.
    const TOKEN_LEFT_MS: i64 = 120_000;
    const REFRESH_LEFT_MS: i64 = 7 * 86_400_000;
    let refresh_good = o.get(&here.o.login.refresh_expires).and_then(|x| x.as_i64()).is_none_or(|t| t > now + REFRESH_LEFT_MS);
    if refresh_good && !token.is_empty() && o.get(&here.o.login.expires).and_then(|x| x.as_i64()).is_some_and(|t| t > now + TOKEN_LEFT_MS) {
        return Ok(token.to_string());
    }
    if !may_refresh {
        return Err(Trouble::MayBeInUse(here.maker()));
    }
    let n = service::refresh(here, o)?;
    let new_token = n[&here.o.login.access].as_str().filter(|t| !t.is_empty()).ok_or(Trouble::SignInAgain)?.to_string();
    // the account record it was saved with, or the real one fetched now with its own token
    let acct = entry.get(saved::RECORD).filter(|a| a[&here.o.profile.id].is_string()).cloned().or_else(|| service::profile(here, &new_token).map(|(_, a)| a)).ok_or(Trouble::SignInAgain)?;
    saved::keep(here, email, &n, &acct)?;
    Ok(new_token)
}

/// Who a login is, as the tool's own account record says, read the way the tool's row says and never from the
/// email: the live one's where the tool keeps it (the folder its account file is in, moved or not), a saved
/// one's from the record kept with it. A login by email is never known by a key: keys are not looked at here.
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
        .map(|r| crate::adapters::identity_in_copy(&here.tool, &here.o.account_file, &Value::Object([(here.o.account_record.clone(), r)].into_iter().collect()))).unwrap_or_default()
}

fn account(tool: &str, email: String, identity: airband_core::identity::AccountIdentity, live: bool, checked: Res<Vec<airband_core::radio::Limit>>) -> Account {
    let (limits, problem) = match checked {
        Ok(l) => (l, None),
        // the login in use is refreshed by the sessions that use it, so a refusal means none has lately
        Err(Trouble::Expired) if live => (Vec::new(), Some("Not checked: no session has used it lately.".to_string())),
        Err(other) => (Vec::new(), Some(other.said())),
    };
    Account { id: email.clone(), harness: tool.into(), label: email, identity, live, limits, problem }
}

// An unused saved login may need a new token. This never asks about usage.
// Ask who is signed in only if a saved login actually needs attention.
fn keep_saved_in(here: &Here) -> Res<()> {
    locked(here, || {
        let emails = saved::index(here)?;
        let due: Vec<_> = emails.iter().filter(|email| matches!(saved_token(here, email, false), Err(Trouble::MayBeInUse(_)))).collect();
        if due.is_empty() { return Ok(()) }
        let live = live::who(here, &emails)?;
        if live != Live::Unknown {
            for email in due {
                if !matches!(&live, Live::Known(current) if current == email) {
                    let _ = saved_token(here, email, true);
                }
            }
        }
        Ok(())
    })?
}

pub(super) fn keep_saved(tool: &str, o: Service) {
    let _ = keep_saved_in(&Here::this_computer(tool, o));
}

fn list_reporting(here: &Here, done: &(dyn Fn(&Account) + Sync)) -> (Vec<Account>, Option<String>) {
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
        let may_refresh = live != Live::Unknown;
        // Take the identity and access token together. A saved login is only
        // refreshed under this lock, never after it might have gone live.
        let accounts: Vec<_> = std::thread::scope(|s| {
            let checks: Vec<_> = emails
                .into_iter()
                .map(|e| {
                    let is_live = live == Live::Known(e.clone());
                    s.spawn(move || {
                        let token = if is_live { live::token(here).ok_or_else(|| Trouble::Said(format!("{} is not signed in.", here.tool()))) } else { saved_token(here, &e, may_refresh) };
                        let who = identity(here, &e, is_live);
                        (e, who, is_live, token)
                    })
                })
                .collect();
            // one whose check failed inside is said, not left off the list as if it were not saved
            checks.into_iter().filter_map(|h| h.join().map_err(|_| notes.push("One saved account could not be checked: airband ran into trouble with it.".into())).ok()).collect()
        });
        match (&live, accounts.len()) {
            (Live::Unknown, _) => notes.push(format!("{} did not say which account {} is using. Choose an account to switch to it.", here.maker(), here.tool())),
            (_, 0) => notes.push(format!("{} is not signed in on this computer.", here.tool())),
            (_, 1) => notes.push("To add another account, on the computer: airband accounts add".into()),
            _ => {}
        }
        (accounts, notes)
    });
    let (ready, mut notes) = match listed {
        Ok(got) => got,
        Err(why) => return (Vec::new(), Some(why.said())),
    };
    // Reading allowances changes no credentials. A switch can go ahead
    // while a usage service is slow or unreachable.
    let accounts = std::thread::scope(|s| {
        let checks: Vec<_> = ready.into_iter().map(|(email, who, is_live, token)| {
            s.spawn(move || {
                let row = account(&here.tool, email, who, is_live, token.and_then(|t| service::usage(here, &t)));
                done(&row);
                row
            })
        }).collect();
        checks.into_iter().filter_map(|h| h.join().map_err(|_| notes.push("One saved account could not be checked: airband ran into trouble with it.".into())).ok()).collect()
    });
    (accounts, (!notes.is_empty()).then(|| notes.join(" ")))
}

/// What a login in use that nothing could name turned out to be, once asked for itself.
enum Settled {
    /// This account's: its newest login is now the one in use and the one kept for it.
    Account(String),
    /// Ended: the service refuses it, so the tool cannot use it either. The live item as it was found.
    Ended(serde_json::Map<String, Value>),
}

/// Find out whose the login in use is when neither its access token nor a saved copy says: refresh it, as the
/// tool itself would at its next request. A new login is written back where the tool keeps it before anything
/// else, so the tool is never left holding a refresh token that has been used up. A login the service refuses
/// has ended. A service that cannot answer leaves everything as it was.
fn settle(here: &Here) -> Res<Settled> {
    let said_nothing = || Trouble::Said(format!("{}'s login changed while switching. Try again.", here.tool()));
    let mut blob = live::blob(here)?.ok_or_else(said_nothing)?;
    let login = live::oauth(here, &blob).ok_or_else(said_nothing)?.clone();
    if here.field(&login, &here.o.login.refresh).is_none() {
        // no way to renew it: it is whoever its access token says, or over
        return match here.field(&login, &here.o.login.access).map(|t| service::checked_profile(here, t)) {
            None | Some(Err(Trouble::Expired)) => Ok(Settled::Ended(blob)),
            Some(Ok((email, acct))) => saved::keep(here, &email, &login, &acct).map(|()| Settled::Account(email)),
            Some(Err(other)) => Err(other),
        };
    }
    let new = match service::refresh(here, &login) {
        Ok(new) => new,
        Err(Trouble::SignInAgain) => return Ok(Settled::Ended(blob)),
        Err(Trouble::WouldNotRefresh(_, 400..=499)) => return Ok(Settled::Ended(blob)),
        Err(other) => return Err(other),
    };
    blob.insert(here.o.login_key.clone(), new.clone());
    here.vault.write(&here.live, here.user()?, &Value::Object(blob).to_string())?;
    let (email, acct) = service::checked_profile(here, access_token(here, &new)?)?;
    saved::keep(here, &email, &new, &acct)?;
    Ok(Settled::Account(email))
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
        let mut ended = None;
        let outgoing = match live::who(here, &saved::index(here)?).map_err(Trouble::not_switched)? {
            Live::Known(e) if e == target => {
                remember(here, &e);
                return Ok(std::thread::spawn(|| {}));
            }
            // He asked to switch, so the login in use is asked for itself: it is kept under its own account, or
            // it has ended and there is nothing of it to keep.
            Live::Unknown => match settle(here).map_err(Trouble::not_switched)? {
                Settled::Account(e) if e == target => {
                    remember(here, &e);
                    return Ok(std::thread::spawn(|| {}));
                }
                Settled::Account(e) => Some(e),
                Settled::Ended(blob) => {
                    ended = Some(blob);
                    None
                }
            },
            Live::Known(e) => Some(e),
            // Off the Mac, an account named in the account file with no login beside it is one whose login
            // is kept where airband does not reach (Windows' credential store): writing a login file there would
            // leave the account file naming one account and the login another. An explicit ended login in the
            // login file proves the login lives there and has signed out.
            Live::Out
                if !cfg!(target_os = "macos")
                    && live::blob(here).map_err(Trouble::not_switched)?.as_ref().and_then(|b| b.get(&here.o.login_key)).is_none()
                    && live::oauth_account(here, &here.account_file).is_some_and(|a| !a.is_null()) =>
            {
                return Err(Trouble::Said(format!("{} keeps its login somewhere airband cannot reach on this computer.", here.tool())).not_switched());
            }
            Live::Out => None,
        };
        // the account record the tool is given is the real one, asked for with that account's own token;
        // without it there is no switch, rather than a record made up from the email
        let token = saved_token(here, &target, true)?;
        let (email, acct) = service::checked_profile(here, &token).map_err(Trouble::not_switched)?;
        if email != target {
            return Err(Trouble::Said("The saved login belongs to a different account. Sign in again with airband accounts add.".into()).not_switched());
        }
        let incoming = saved::entry(here, &target)?.get(&here.o.login_key).cloned().ok_or(Trouble::SignInAgain)?;
        // the account file must take the new record, or the login is not swapped at all
        let record = live::with_oauth_account(here, &here.account_file, &acct).map_err(Trouble::not_switched)?;
        // Keep the outgoing account's newest login (its refresh token has changed since it was saved), then read
        // the live item once more: the running tool may have refreshed it meanwhile, and the copy kept must be
        // the one it uses. What it holds when it is written over is what was kept.
        let mut blob = live::blob(here).map_err(Trouble::not_switched)?;
        loop {
            // a login found ended may be written over while it is still the very one that was found so
            if outgoing.is_none() && blob.as_ref().and_then(|b| live::oauth(here, b)).is_some() && (ended.is_none() || blob != ended) {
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
        // swap the maker's own login inside the live item, keeping the other logins beside it
        let before = blob.clone().map(|b| Value::Object(b).to_string());
        let mut blob = blob.unwrap_or_default();
        blob.insert(here.o.login_key.clone(), incoming);
        let user = here.user()?;
        let swapped = Value::Object(blob).to_string();
        if let Err(e) = here.vault.write(&here.live, user, &swapped) {
            // what the item holds now says what became of it: as before, nothing changed; anything else was
            // written by something besides this switch, and he is told so, with nothing written over it
            return Err(match here.vault.read(&here.live, user) {
                Ok(now) if now == before => Trouble::Said(e).not_switched(),
                Ok(now) if now.as_deref() == Some(swapped.as_str()) => Trouble::Said(format!("The switch went half way: the login was swapped and could not be checked ({e}). Switch again, or sign in to {} again.", here.tool())),
                _ => Trouble::Said(format!("Did not switch, and {}'s login changed while switching ({e}). Sign in to {} again if it is signed out.", here.tool(), here.tool())),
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
                Err(u) => Trouble::Said(format!("The switch went half way: the login was swapped, the account file could not be written ({e}), and the login could not be put back ({u}). Sign in to {} again.", here.tool())),
            });
        }
        remember(here, &target);
        // a later switch ends this one's hold, or the two would fight over the name
        let mine = SWITCHES.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
        let (file, key, id) = (here.account_file.clone(), here.o.account_record.clone(), here.o.profile.id.clone());
        Ok(std::thread::spawn(move || {
            for _ in 0..HELD_TIMES {
                std::thread::sleep(HELD_EVERY);
                if SWITCHES.load(std::sync::atomic::Ordering::SeqCst) != mine {
                    return;
                }
                if !same_account(live::record_in(&file, &key).as_ref(), &acct, &id)
                    && let Err(e) = live::set_record(&file, &key, &acct)
                {
                    eprintln!("airband: the account file could not be set back to the account chosen: {e}");
                }
            }
        }))
    })?
}

/// Whether the account file holds this account: by the account's own id, never by its email.
fn same_account(file: Option<&Value>, acct: &Value, field: &str) -> bool {
    let id = |a: &Value| a.get(field).and_then(|u| u.as_str()).map(String::from);
    matches!((file.and_then(id), id(acct)), (Some(a), Some(b)) if a == b)
}

// ── what the rest of airband calls ──

/// Every account, with its allowances, and anything he should know about the list.
pub(crate) fn list(tool: &str, o: Service, names_only: bool, done: &(dyn Fn(&Account) + Sync)) -> (Vec<Account>, Option<String>) {
    let here = Here::this_computer(tool, o);
    if names_only { local_accounts(&here) } else { list_reporting(&here, done) }
}

/// Keep just the account id beside the saved names, independently of the allowance cache.
/// Only a completed switch or a known login updates it, under the accounts lock. An empty
/// file records a confirmed sign-out. A failed cache write cannot undo a successful switch.
fn remember(here: &Here, id: &str) {
    let path = here.dir.join("in-use");
    if airband_io::files::read_text(&path).ok().flatten().as_deref() != Some(id)
        && airband_io::files::write_private(&path, id).is_err()
    {
        eprintln!("airband: could not remember the current account for {}", here.tool());
    }
}

/// Only the local names and the account last confirmed on this computer. Opening Settings
/// never waits on an allowance check's lock or opens the keychain to refresh a saved login.
/// A switch still verifies the actual live credentials before it moves anything.
fn local_accounts(here: &Here) -> (Vec<Account>, Option<String>) {
    let (mut emails, note) = match saved::index(here) {
        Ok(emails) => (emails, None),
        Err(why) => (Vec::new(), Some(why.said())),
    };
    // The account file can outlive a sign-out. A saved login is never picked just by
    // that file. An unsaved name can only be shown, never switched to.
    let cached = airband_io::files::read_text(&here.dir.join("in-use")).ok().flatten();
    let active = match cached {
        Some(id) if id.is_empty() => None,
        Some(id) if emails.contains(&id) => Some(id),
        _ => {
            let record = live::oauth_account(here, &here.account_file);
            let unsaved = record.as_ref().and_then(|r| here.field(r, &here.o.account_email))
                .filter(|email| !emails.iter().any(|e| e == email));
            if let Some(email) = unsaved {
                emails.insert(0, email.to_owned());
            }
            unsaved.map(str::to_owned)
        }
    };
    let accounts = emails.into_iter().map(|email| {
        let in_use = Some(&email) == active.as_ref();
        Account { label: email.clone(), id: email, harness: here.tool.clone(), live: in_use, ..Account::default() }
    }).collect();
    (accounts, note)
}

/// Make a saved account the one every running session uses. The login is swapped at once; the returned thread
/// then holds the account's name in place for a few seconds, because a session still on the old login may
/// write its own back.
pub(crate) fn switch(tool: &str, o: Service, id: &str) -> Result<std::thread::JoinHandle<()>, String> {
    switch_in(&Here::this_computer(tool, o), id).map_err(|t| t.said())
}

/// The email of the account the tool is signed in to, when airband keeps no copy of it. From the tool's own
/// account record and airband's list alone: its login is never read.
pub(crate) fn unattached(tool: &str, o: Service) -> Option<String> {
    let here = Here::this_computer(tool, o);
    let record = live::oauth_account(&here, &here.account_file)?;
    let email = here.field(&record, &here.o.account_email)?.to_string();
    let saved = saved::index(&here).ok()?;
    (!saved.contains(&email)).then_some(email)
}

/// `airband accounts save`: keep the login the tool is using now.
pub(crate) fn save(tool: &str, o: Service) -> Result<String, String> {
    let here = Here::this_computer(tool, o);
    locked(&here, || save_live(&here)).and_then(|saved| saved).map_err(|t| t.said())
}

/// `airband accounts add`: sign in to another account in a private folder, so the login in use and every
/// running session are untouched, then keep that login.
pub(crate) fn add(tool: &str, o: Service, sign_in: &[String]) -> Result<String, String> {
    add_in(&Here::this_computer(tool, o), sign_in).map_err(|t| t.said())
}
fn add_in(here: &Here, sign_in: &[String]) -> Res<String> {
    airband_io::files::make_folder(&here.dir).map_err(|e| e.to_string())?;
    let tmp = here.dir.join(format!("login-{}", airband_core::clock::now_ms()));
    airband_io::files::make_folder(&tmp).map_err(|e| e.to_string())?;
    let service = login_item(&here.tool, &here.o, Some(&tmp));
    // what the tool's own account file must hold for a sign-in to start at once, as its row has it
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
