//! The live login: the keychain item (or `.credentials.json` file) the tool keeps it in, the account record in
//! its account file (`.claude.json`), and which account it is — determined locally without calling any
//! provider OAuth API directly.
use super::{Here, Res, saved};
use serde_json::{Map, Value};
use std::path::Path;

/// The live item, or nothing when the tool is not signed in. One that is there and cannot be read is an
/// error: replacing it would lose the logins kept beside the maker's own one.
pub(super) fn blob(here: &Here) -> Res<Option<Map<String, Value>>> {
    let Some(s) = here.vault.read(&here.live, here.user.as_ref().map_err(|e| e.clone())?)? else { return Ok(None) };
    match serde_json::from_str::<Value>(&s).map_err(|e| format!("{}'s login cannot be read ({e}), so nothing was changed.", here.tool()))? {
        Value::Object(m) => Ok(Some(m)),
        _ => Err(format!("{}'s login is not in the form expected, so nothing was changed.", here.tool()).into()),
    }
}

/// Whether a login object has been signed out, either via an explicit `ended` flag or by clearing
/// both tokens to empty strings. Missing fields or expired non-empty tokens still count as present.
pub(super) fn is_signed_out(here: &Here, login: &Value) -> bool {
    let fields = &here.o.login;
    let ended = fields.ended.as_ref().and_then(|key| here.field(login, key)).is_some();
    let cleared = login.get(&fields.access).and_then(Value::as_str) == Some("")
        && login.get(&fields.refresh).and_then(Value::as_str) == Some("");
    ended || cleared
}

/// Some tools leave the account in place after signing out, either with an explicit `ended` flag
/// or by clearing both tokens to empty strings. A missing field or an expired token could still
/// hide a login, so only explicit empty strings for both tokens count as cleared.
pub(super) fn oauth<'a>(here: &Here, blob: &'a Map<String, Value>) -> Option<&'a Value> {
    let login = blob.get(&here.o.login_key)?;
    (!is_signed_out(here, login)).then_some(login)
}

/// The account record in the tool's account file.
pub(super) fn oauth_account(here: &Here, file: &Path) -> Option<Value> {
    record_in(file, &here.o.account_record)
}

/// The record under `key` in an account file.
pub(super) fn record_in(file: &Path, key: &str) -> Option<Value> {
    let d: Value = serde_json::from_str(&airband_io::files::read_text(file).ok()??).ok()?;
    d.get(key).cloned()
}

/// Set the record, reading the file again just before writing so nothing else in it is lost.
pub(super) fn set_record(file: &Path, key: &str, acct: &Value) -> Res<()> {
    write_account_file(file, with_record(file, key, acct)?)
}

/// The account file as it is now with the account record set, to be written: an error, before anything is
/// changed, when it cannot be read.
pub(super) fn with_oauth_account(here: &Here, file: &Path, acct: &Value) -> Res<String> {
    with_record(file, &here.o.account_record, acct)
}

fn with_record(file: &Path, key: &str, acct: &Value) -> Res<String> {
    let text = airband_io::files::read_text(file).map_err(|e| format!("{}: {e}", file.display()))?.ok_or_else(|| format!("{} is not there", file.display()))?;
    let mut d: Value = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", file.display()))?;
    d.as_object_mut().ok_or_else(|| format!("{} is not in the form expected", file.display()))?.insert(key.to_string(), acct.clone());
    serde_json::to_string_pretty(&d).map_err(|e| e.to_string().into())
}

/// His own file, which holds his login: whole or not at all, and as private as it was.
pub(super) fn write_account_file(file: &Path, text: String) -> Res<()> {
    airband_io::files::write_keeping(file, text).map_err(|e| format!("{}: {e}", file.display()).into())
}

/// Which account the live login is.
#[derive(PartialEq)]
pub(super) enum Live {
    /// The tool is not signed in to an account (nothing there, or an API key).
    Out,
    /// This account.
    Known(String),
    /// Signed in, and neither a saved login nor the tool's account file says which account it is.
    /// Nothing saved may be probed in isolation then: it could share this login's refresh token.
    Unknown,
}

/// Which account is in use, locally: first by matching the live refresh token against a saved copy, then by
/// the tool's own account file (`.claude.json`), and finally by asking the tool's CLI (`claude auth status`)
/// if needed. Never calls any provider OAuth API directly.
pub(super) fn who(here: &Here, saved: &[String]) -> Res<Live> {
    let Some(blob) = blob(here)? else { return Ok(Live::Out) };
    let Some(o) = oauth(here, &blob) else { return Ok(Live::Out) };
    if let Some(refresh) = here.field(o, &here.o.login.refresh)
        && let Some(matched) = saved.iter().find(|e| saved::refresh_token_of(here, e).as_deref() == Some(refresh))
    {
        return Ok(Live::Known(matched.clone()));
    }
    if let Some(acct) = oauth_account(here, &here.account_file)
        && let Some(email) = here.field(&acct, &here.o.account_email)
    {
        return Ok(Live::Known(email.to_string()));
    }
    if let Some(email) = (here.auth_email)() {
        return Ok(Live::Known(email));
    }
    Ok(Live::Unknown)
}

/// An account's email is never in a Debug form.
impl std::fmt::Debug for Live {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Live::Out => f.write_str("Out"),
            Live::Known(email) => write!(f, "Known({})", crate::unshown(email)),
            Live::Unknown => f.write_str("Unknown"),
        }
    }
}

#[cfg(test)]
mod debug_tests {
    #[test]
    fn the_live_accounts_email_is_never_in_its_debug_form() {
        assert!(!format!("{:?}", super::Live::Known("me@example.com".into())).contains("example"));
    }
}
