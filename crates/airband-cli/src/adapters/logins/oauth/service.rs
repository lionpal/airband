//! What the tool's maker's account service is asked: whose a token is, how much of an account is used, and a new
//! access token for a saved login. Every answer is read by its status and its own fields; one that cannot be
//! read is said to be so, never taken for an empty one.
#![expect(clippy::disallowed_macros, reason = "the account service's own request bodies, and the tool's own records (oauthAccount, its login), field for field as the tool writes them")]
use super::{Here, Res, Trouble};
use airband_core::radio::Limit;
use airband_io::http::Ask;
use serde_json::{json, Value};
use std::time::Duration;

/// How long the account service has to answer one question.
const ANSWERS_WITHIN: Duration = Duration::from_secs(20);

fn http() -> airband_io::http::Client {
    airband_io::http::Client::new(ANSWERS_WITHIN)
}

/// One question to the account service with a login's token: its status and its answer's text.
fn ask(here: &Here, path: &str, token: &str) -> Result<(u16, String), String> {
    let mut res = http()
        .send(here.o.headers.iter().fold(Ask::get(format!("{}{path}", here.api)).header("authorization", airband_core::token::as_bearer(token)), |ask, (k, v)| ask.header(k, v)))
        .map_err(|_| format!("Could not reach {} to check it.", here.maker()))?;
    let status = res.status().as_u16();
    let text = res.body_mut().read_to_string().map_err(|_| format!("{}'s answer could not be read.", here.maker()))?;
    Ok((status, text))
}

/// Whose token this is: its email, and the account record the tool keeps for that account. Nothing when the
/// server cannot say (expired, offline), or says it in a shape that lacks the account's own fields.
pub(super) fn profile(here: &Here, token: &str) -> Option<(String, Value)> {
    checked_profile(here, token).ok()
}

/// A switch needs to tell a rejected saved token apart from a service that cannot answer.
pub(super) fn checked_profile(here: &Here, token: &str) -> Res<(String, Value)> {
    match ask(here, &here.o.profile.path, token)? {
        (401, _) => return Err(Trouble::Expired),
        (200, text) => {
            if let Some(record) = serde_json::from_str(&text).ok().and_then(|answer| account_record(&here.o.profile, &answer)) {
                return Ok(record);
            }
        }
        _ => {}
    }
    Err(format!("{} would not say whose login that is just now. Try again in a moment.", here.maker()).into())
}

/// The account record for a profile answer, field by field as the row has it. A field the profile does not
/// have (or has as nothing) is left out, never filled in; one the row says is needed must be there as text.
pub(super) fn account_record(shape: &super::Profile, v: &Value) -> Option<(String, Value)> {
    let at = |path: &[String]| path.iter().try_fold(v, |at, k| at.get(k)).filter(|x| !x.is_null() && x.as_str() != Some(""));
    let email = at(&shape.email)?.as_str()?.to_string();
    let mut record = serde_json::Map::new();
    for f in &shape.record {
        match at(&f.at) {
            Some(Value::String(s)) => drop(record.insert(f.field.clone(), Value::String(s.clone()))),
            _ if f.needed => return None,
            Some(other) => drop(record.insert(f.field.clone(), other.clone())),
            None => {}
        }
    }
    Some((email, Value::Object(record)))
}

/// What a refresh asks for: the scopes the login has, and none named when it has none (an empty scope is a
/// request for no scopes, not for the ones it had).
fn refresh_body(refresh: &str, client: &str, scopes: &str) -> Value {
    let mut body = json!({ "grant_type": "refresh_token", "refresh_token": refresh, "client_id": client });
    if !scopes.is_empty() {
        body["scope"] = json!(scopes);
    }
    body
}

/// A new login for a saved one, from its refresh token: the login as it was, with the new tokens and times.
pub(super) fn refresh(here: &Here, o: &Value) -> Res<Value> {
    let f = &here.o.login;
    let refresh = here.field(o, &f.refresh).ok_or(Trouble::SignInAgain)?;
    let scopes = o.get(&f.scopes).and_then(|x| x.as_array()).map(|a| a.iter().filter_map(|x| x.as_str()).collect::<Vec<_>>().join(" ")).unwrap_or_default();
    // the login says which client it was made by; one that does not was made by the tool's own, as its row has it
    let client = here.field(o, &f.client).map(String::from).unwrap_or_else(|| here.o.client.clone());
    let mut res = http()
        .send(Ask::post(&here.token_url).bytes("application/json", refresh_body(refresh, &client, &scopes).to_string().into_bytes()))
        .map_err(|_| format!("Could not reach {} to check it.", here.maker()))?;
    let status = res.status().as_u16();
    let body: Option<Value> = res.body_mut().read_to_string().ok().and_then(|t| serde_json::from_str(&t).ok());
    // OAuth names a refusal of the refresh token itself `invalid_grant` (RFC 6749, section 5.2)
    let refused = body.as_ref().and_then(|b| b.get("error")).and_then(|e| e.as_str()) == Some("invalid_grant");
    let body = match status {
        200 => body.ok_or_else(|| Trouble::Said(format!("{}'s new login for this account could not be read. Try again later.", here.maker())))?,
        401 => return Err(Trouble::SignInAgain),
        400 if refused => return Err(Trouble::SignInAgain),
        429 => return Err(format!("{} is busy just now. Try again in a minute.", here.maker()).into()),
        500..=599 => return Err(format!("{} had trouble just now ({status}). Try again later.", here.maker()).into()),
        n => return Err(format!("{} would not refresh this login ({n}).", here.maker()).into()),
    };
    // an empty token is no token: never sent on as "Bearer " with nothing after it
    let new_token = body.get("access_token").and_then(|x| x.as_str()).filter(|t| !t.is_empty()).ok_or_else(|| Trouble::Said(format!("{}'s new login for this account came without a token. Try again later.", here.maker())))?;
    let mut n = o.clone();
    n[&f.access] = json!(new_token);
    if let Some(r) = body.get("refresh_token").and_then(|x| x.as_str()) {
        n[&f.refresh] = json!(r);
    }
    let now = airband_core::clock::now_ms() as i64;
    if let Some(e) = body.get("expires_in").and_then(|x| x.as_i64()) {
        n[&f.expires] = json!(now + e * 1000);
    }
    if let Some(e) = body.get("refresh_token_expires_in").and_then(|x| x.as_i64()) {
        n[&f.refresh_expires] = json!(now + e * 1000);
    }
    Ok(n)
}

/// What the usage answer says, as limits: each window the row names, in its order, when that window is open.
pub(super) fn limits_in(shape: &super::Usage, usage: &Value) -> Vec<Limit> {
    shape
        .windows
        .iter()
        .filter_map(|w| {
            let at = usage.get(&w.key)?;
            Some(Limit { name: w.name.clone(), used: (at.get(&shape.used)?.as_f64()? / shape.per).clamp(0.0, 1.0), resets_at: at.get(&shape.resets).and_then(|r| r.as_str()).and_then(airband_core::clock::parse_rfc3339) })
        })
        .collect()
}

/// How much of an account is used. Costs nothing: it is the same question the tool's own usage page asks.
pub(super) fn usage(here: &Here, token: &str) -> Res<Vec<Limit>> {
    match ask(here, &here.o.usage.path, token)? {
        (200, text) => serde_json::from_str::<Value>(&text).map(|u| limits_in(&here.o.usage, &u)).map_err(|_| Trouble::Said(format!("{}'s answer about how much is used could not be read.", here.maker()))),
        (401 | 403, _) => Err(Trouble::Expired),
        (n, _) => Err(Trouble::Said(format!("{} would not say how much is used ({n}).", here.maker()))),
    }
}

#[cfg(test)]
mod body_tests {
    #[test]
    fn a_login_with_no_scopes_asks_for_none_by_name_never_for_an_empty_one() {
        assert!(super::refresh_body("r", "c", "").get("scope").is_none());
        assert_eq!(super::refresh_body("r", "c", "a b")["scope"], "a b");
    }
}
