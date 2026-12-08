//! Saved logins: one keychain item each (service `airband`, account: the email), with the list of emails, and
//! nothing secret, in `accounts.json`. A list that cannot be read is never taken for an empty one: writing it
//! back would orphan every login it names. Both say their version (`airband.kept.claude-code.accounts`,
//! `airband.kept.claude-code.saved-login`); one with none is from before versions, and has the shape of 1. One a
//! newer build kept is read by none of this, and never written over: why is said.
use super::{vault, Here, Res, Trouble};
use crate::config;
use serde_json::Value;

/// `accounts.json`: the emails of the saved logins, in the order they were saved.
#[derive(serde::Serialize, serde::Deserialize)]
struct List {
    accounts: Vec<String>,
}
impl Versioned for List {
    const SPEAKS: Speaks = Speaks { name: "airband.kept.claude-code.accounts", oldest: 0, newest: 1 };
}
impl airband_io::kept::Keepable for List {}

use airband_core::schema::{Said, Speaks, Versioned};
/// The versions of a saved login's keychain item this build reads, and the one it writes.
const SAVED_LOGIN: Speaks = Speaks { name: "airband.kept.claude-code.saved-login", oldest: 0, newest: 1 };

/// Where a saved login keeps the tool's account record: the name the first saved logins used, kept so they read.
pub(super) const RECORD: &str = "oauthAccount";

/// One saved login as it is kept in its keychain item: the email, the tool's own two records as the tool wrote
/// them (its login, under the tool's own name for it, and its `oauthAccount`), and when it was saved.
#[derive(serde::Serialize)]
struct Entry<'a> {
    schema: String,
    email: &'a str,
    #[serde(rename = "oauthAccount")]
    oauth_account: &'a Value,
    #[serde(rename = "savedAt")]
    saved_at: u64,
    #[serde(flatten)]
    login: std::collections::BTreeMap<String, &'a Value>,
}

fn index_path(here: &Here) -> std::path::PathBuf {
    here.dir.join("accounts.json")
}

/// The saved accounts, in the order they were saved. No list yet is none saved; a list that is there and cannot
/// be read is an error, and nothing is changed.
pub(super) fn index(here: &Here) -> Res<Vec<String>> {
    let p = index_path(here);
    let text = match airband_io::files::read_text(&p) {
        Ok(Some(t)) => t,
        Ok(None) => return Ok(Vec::new()),
        Err(e) => return Err(unreadable(&p, &e.to_string()).into()),
    };
    match airband_io::kept::decode::<List>(text.as_bytes()) {
        airband_io::kept::Decoded::Value(list) => Ok(list.accounts),
        airband_io::kept::Decoded::Newer(version) => Err(newer(&p, version).into()),
        airband_io::kept::Decoded::Not(e) => Err(unreadable(&p, &e).into()),
    }
}
fn newer(p: &std::path::Path, version: u32) -> String {
    format!("The list of saved accounts ({}) was kept by a newer airband (version {version}), so nothing was changed. Run the newer airband, or update this one.", p.display())
}
fn unreadable(p: &std::path::Path, why: &str) -> String {
    format!("The list of saved accounts ({}) cannot be read ({why}), so nothing was changed. Put it right or move it aside, then try again.", p.display())
}
fn write_index(here: &Here, list: &[String]) -> Res<()> {
    airband_io::files::make_folder(&here.dir).map_err(|e| e.to_string())?;
    let text = airband_io::kept::encode(&List { accounts: list.to_vec() })?;
    config::write_private(&index_path(here), text).map_err(|e| e.to_string().into())
}

/// A saved login, as it was kept.
pub(super) fn saved(here: &Here, email: &str) -> Res<Option<Value>> {
    let Some(s) = here.vault.read(&vault::Item::Saved, email)? else { return Ok(None) };
    let entry: Value = serde_json::from_str(&s).map_err(|e| format!("the saved login for {email} cannot be read: {e}"))?;
    match version_of(&entry) {
        Said::Speaks(_) => Ok(Some(entry)),
        Said::Newer(v) => Err(newer_login(email, v).into()),
        Said::Older(_) | Said::Other => Err(format!("the saved login for {email} is not a saved login of airband's").into()),
    }
}
/// The version a saved login says it is: 0 when it says none (from before versions).
fn version_of(entry: &Value) -> Said {
    #[derive(serde::Deserialize)]
    struct Version {
        #[serde(default)]
        schema: Option<String>,
    }
    match serde_json::from_value::<Version>(entry.clone()) {
        Ok(Version { schema: None }) => Said::Speaks(0),
        Ok(Version { schema: Some(said) }) => SAVED_LOGIN.read(&said),
        Err(_) => Said::Other,
    }
}
fn newer_login(email: &str, version: u32) -> String {
    format!("the saved login for {email} was kept by a newer airband (version {version}); run the newer airband, or update this one")
}

/// Keep a login, and list it if it is new.
pub(super) fn keep(here: &Here, email: &str, oauth: &Value, account: &Value) -> Res<()> {
    // the list first: one that cannot be read stops this before anything is written
    let mut list = index(here)?;
    // nor is a newer build's saved login written over
    let kept = here.vault.read(&vault::Item::Saved, email)?.and_then(|s| serde_json::from_str::<Value>(&s).ok());
    if let Some(Said::Newer(v)) = kept.as_ref().map(version_of) {
        return Err(newer_login(email, v).into());
    }
    let entry = Entry { schema: SAVED_LOGIN.schema(), email, oauth_account: account, saved_at: airband_core::clock::now_ms(), login: [(here.o.login_key.clone(), oauth)].into() };
    here.vault.write(&vault::Item::Saved, email, &serde_json::to_string(&entry).expect("a saved login writes"))?;
    if !list.iter().any(|e| e == email) {
        list.push(email.into());
        write_index(here, &list)?;
    }
    Ok(())
}

/// Delete a saved login and take it off the list.
pub(super) fn forget(here: &Here, email: &str) -> Res<()> {
    let list = index(here)?;
    // still listed while the keychain still has it: never a login kept that he can no longer see
    here.vault.delete(&vault::Item::Saved, email).map_err(|e| format!("Did not forget {email}: {e}"))?;
    write_index(here, &list.into_iter().filter(|x| x != email).collect::<Vec<_>>())
}

/// The saved account he means: its whole email, or the number it is listed under (`airband accounts`).
pub(super) fn resolve(here: &Here, query: &str) -> Res<String> {
    let list = index(here)?;
    let numbered = query.parse::<usize>().ok().and_then(|n| n.checked_sub(1)).and_then(|i| list.get(i));
    match list.iter().find(|e| e.as_str() == query).or(numbered) {
        Some(e) => Ok(e.clone()),
        None => Err(format!("No saved account is \"{query}\". Give its whole email or its number: {}.", if list.is_empty() { "none saved".into() } else { list.iter().enumerate().map(|(i, e)| format!("{}. {e}", i + 1)).collect::<Vec<_>>().join(", ") }).into()),
    }
}

/// A saved login's refresh token, compared whole to tell whether it is the very login in use.
pub(super) fn refresh_token_of(here: &Here, email: &str) -> Option<String> {
    saved(here, email).ok().flatten()?.get(&here.o.login_key)?.get(&here.o.login.refresh)?.as_str().map(String::from)
}

/// The saved login's own record, or a reason to sign in again.
pub(super) fn entry(here: &Here, email: &str) -> Res<Value> {
    saved(here, email)?.ok_or(Trouble::SignInAgain)
}
