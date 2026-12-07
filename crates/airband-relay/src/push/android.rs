//! Android phones' push services: Google's (Firebase Cloud Messaging), for phones with Google Play, and Huawei's
//! (Push Kit), for phones without it. Each takes the same sealed notification Apple's does; what either sees of
//! it is the same as Apple sees.
//!
//! Google's message is data alone: it goes to the app, which opens it and shows what it says, so Google never
//! has words of any kind. Huawei's system shows a notification without the app, so a shown one carries the same
//! fixed words Apple's does, with the sealed notification inside for the app to open when he taps it. A quiet
//! one is data alone on both.
//!
//!   FCM_SERVICE_ACCOUNT  the Firebase project's service account, as the JSON file's text
//!   FCM_HOST             where to send (default https://fcm.googleapis.com)
//!   HMS_APP_ID           the app's id in AppGallery Connect (its OAuth client id)
//!   HMS_CLIENT_SECRET    the app's secret there
//!   HMS_HOST             where to send (default https://push-api.cloud.huawei.com)
//!   HMS_TOKEN_URL        where to sign in (default https://oauth-login.cloud.huawei.com/oauth2/v3/token)
use super::{Outcome, Said, Unsent, OTHER_KEPT, QUESTION_KEPT};
use crate::held;
use crate::sign;
use crate::web::{self, Answer, Ask, Web};
use airband_core::relay::PushRequest;
use ring::signature::RsaKeyPair;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// How long a request to either service has, how long it has to connect, and how long an idle connection is kept.
const WITHIN: Duration = Duration::from_secs(15);
const CONNECT_WITHIN: Duration = Duration::from_secs(15);
const IDLE_KEPT: Duration = Duration::from_secs(600);
/// A pass is made again this long before the service says it runs out.
const PASS_MARGIN: u64 = 300;

/// How long the service keeps it for a phone that is off, in seconds: as Apple does, never past `until`.
fn kept_for(ask: &PushRequest, now: u64) -> u64 {
    let kept = now + if ask.question { QUESTION_KEPT } else { OTHER_KEPT };
    ask.until.map_or(kept, |u| u.min(kept)).saturating_sub(now).max(1)
}

/// What the app is handed with every notification: the sealed notification, and the three things the relay is
/// told of it (all a service learns of it besides). Values are strings: both services ask for that.
fn data(ask: &PushRequest) -> serde_json::Map<String, serde_json::Value> {
    let mut data = serde_json::Map::new();
    data.insert("sealed".into(), ask.sealed.clone().into());
    let kind = if ask.quiet { "quiet" } else if ask.question { "question" } else { "message" };
    data.insert("kind".into(), kind.into());
    if ask.passive {
        data.insert("passive".into(), "1".into());
    }
    if let Some(tag) = &ask.replaces {
        data.insert("replaces".into(), tag.clone().into());
    }
    data
}

/// A pass a service signs in with, and when it stops being good.
struct Pass {
    token: String,
    until: Instant,
}

/// The pass in `slot` if it is still good, else one `make` signs in for. The service names how long it lasts.
async fn pass_from<F, Fut>(slot: &Mutex<Option<Pass>>, make: F) -> Result<String, Unsent>
where
    F: FnOnce() -> Fut,
    Fut: std::future::Future<Output = Result<(String, u64), Unsent>>,
{
    if let Some(pass) = held(slot).as_ref()
        && Instant::now() < pass.until
    {
        return Ok(pass.token.clone());
    }
    let (token, lasts) = make().await?;
    let until = Instant::now() + Duration::from_secs(lasts.saturating_sub(PASS_MARGIN).max(60));
    *held(slot) = Some(Pass { token: token.clone(), until });
    Ok(token)
}

/// Send and read the answer, or say why it never got there.
async fn sent(http: &Web, ask: Ask) -> Result<Answer, Unsent> {
    match http.send(ask).await {
        Ok(answer) => Ok(answer),
        Err(web::Unsent::TimedOut) => Err(Unsent::TimedOut),
        Err(web::Unsent::Unreachable(_)) => Err(Unsent::Unreachable),
    }
}

/// The access token and how long it lasts from a sign-in service's answer (OAuth 2.0, as both give it).
fn signed_in(answer: &Answer) -> Result<(String, u64), Unsent> {
    let v: serde_json::Value = serde_json::from_slice(&answer.body).map_err(|_| Unsent::CannotSign)?;
    match (answer.status, v["access_token"].as_str()) {
        (200, Some(token)) => Ok((token.into(), v["expires_in"].as_u64().unwrap_or(3600))),
        _ => Err(Unsent::CannotSign),
    }
}

/// Text as a form field's value (`application/x-www-form-urlencoded`).
fn form(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for b in text.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'*') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

// ---------------------------------------------------------------------------------------------------- Google

/// Google's push service, signed in to with a service account (a JWT it signs, RS256, for an access token).
pub(crate) struct Fcm {
    key: RsaKeyPair,
    email: String,
    project: String,
    token_url: String,
    host: String,
    http: Web,
    pass: Mutex<Option<Pass>>,
}

/// Why a service account cannot be used.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum NotAnAccount {
    /// Not the JSON of a service account's key file: a field it must have is missing.
    Missing(&'static str),
    Key(&'static str),
}
impl std::fmt::Display for NotAnAccount {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            NotAnAccount::Missing(field) => write!(f, "it is not a service account's key file: it has no {field}"),
            NotAnAccount::Key(e) => write!(f, "its private_key cannot be used: {e}"),
        }
    }
}

/// The parts of a service account's key file the relay uses.
#[derive(Debug, PartialEq, Eq)]
struct Account {
    project: String,
    email: String,
    key: String,
    token_url: String,
}

fn account(text: &str) -> Result<Account, NotAnAccount> {
    let v: serde_json::Value = serde_json::from_str(text).map_err(|_| NotAnAccount::Missing("JSON"))?;
    let field = |name: &'static str| v[name].as_str().map(String::from).ok_or(NotAnAccount::Missing(name));
    Ok(Account {
        project: field("project_id")?,
        email: field("client_email")?,
        key: field("private_key")?,
        token_url: v["token_uri"].as_str().unwrap_or("https://oauth2.googleapis.com/token").into(),
    })
}

/// What Google is handed for a notification: data alone, so nothing shows without the app opening it. A quiet
/// one goes at normal priority, which Android may hold back until the phone wakes; any other at high.
fn google_body(ask: &PushRequest, now: u64) -> serde_json::Value {
    let mut android = serde_json::json!({
        "priority": if ask.quiet { "NORMAL" } else { "HIGH" },
        "ttl": format!("{}s", kept_for(ask, now)),
    });
    if let Some(tag) = ask.replaces.as_deref().filter(|_| !ask.quiet) {
        android["collapse_key"] = tag.into();
    }
    serde_json::json!({ "message": { "token": ask.to, "data": data(ask), "android": android } })
}

/// What Google's answer means, past success. Its errors carry a code of their own in their details.
fn google_outcome(answer: &Answer) -> Outcome {
    let v: serde_json::Value = serde_json::from_slice(&answer.body).unwrap_or_default();
    let code = v["error"]["details"].as_array().and_then(|d| d.iter().find_map(|d| d["errorCode"].as_str())).or_else(|| v["error"]["status"].as_str());
    match (answer.status, code) {
        // the app was removed, or the address is another project's
        (404, _) | (_, Some("UNREGISTERED" | "SENDER_ID_MISMATCH")) => Outcome::Gone,
        (status, code) => Outcome::Refused(Said { status, reason: code.map(String::from) }),
    }
}

impl Fcm {
    pub(crate) fn new(service_account: &str, host: &str) -> Result<Fcm, NotAnAccount> {
        let a = account(service_account)?;
        let key = sign::rsa(&a.key).map_err(NotAnAccount::Key)?;
        let http = Web::new(WITHIN, CONNECT_WITHIN, IDLE_KEPT);
        Ok(Fcm { key, email: a.email, project: a.project, token_url: a.token_url, host: host.trim_end_matches('/').into(), http, pass: Mutex::new(None) })
    }

    async fn sign_in(&self) -> Result<(String, u64), Unsent> {
        let now = airband_core::clock::now_secs();
        let claims = serde_json::json!({
            "iss": self.email, "scope": "https://www.googleapis.com/auth/firebase.messaging",
            "aud": self.token_url, "iat": now, "exp": now + 3600,
        });
        let jwt = sign::rs256(&self.key, &serde_json::json!({ "alg": "RS256", "typ": "JWT" }), &claims).map_err(|_| Unsent::CannotSign)?;
        let body = format!("grant_type={}&assertion={jwt}", form("urn:ietf:params:oauth:grant-type:jwt-bearer"));
        let answer = sent(&self.http, Ask::post(&self.token_url).header("content-type", "application/x-www-form-urlencoded").body(body.into_bytes())).await?;
        signed_in(&answer)
    }

    pub(crate) async fn send(&self, ask: &PushRequest) -> Outcome {
        let body = google_body(ask, airband_core::clock::now_secs()).to_string();
        let mut tried_again = false;
        loop {
            let pass = match pass_from(&self.pass, || self.sign_in()).await {
                Ok(pass) => pass,
                Err(e) => return Outcome::Failed(e),
            };
            let sending = Ask::post(format!("{}/v1/projects/{}/messages:send", self.host, self.project))
                .header("authorization", format!("Bearer {pass}"))
                .header("content-type", "application/json")
                .body(body.clone().into_bytes());
            let answer = match sent(&self.http, sending).await {
                Ok(answer) => answer,
                Err(e) => return Outcome::Failed(e),
            };
            match answer.status {
                200 => return Outcome::Sent,
                // the pass went stale: sign in again and try once more
                401 if !tried_again => {
                    *held(&self.pass) = None;
                    tried_again = true;
                }
                _ => return google_outcome(&answer),
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------------- Huawei

/// Huawei's push service, signed in to with the app's id and secret.
pub(crate) struct Hms {
    app: String,
    secret: String,
    token_url: String,
    host: String,
    http: Web,
    pass: Mutex<Option<Pass>>,
}

/// The intent a shown notification opens when he taps it: the app, with the sealed notification to open.
fn opens(ask: &PushRequest) -> String {
    format!("intent://push#Intent;scheme=airband;launchFlags=0x14000000;S.sealed={};end", form(&ask.sealed))
}

/// What Huawei is handed for a notification. Shown ones are shown by Huawei's system with the same fixed words
/// Apple's are, under the line's tag so a newer one takes the older one's place; a quiet one is data alone.
fn huawei_body(ask: &PushRequest, now: u64) -> serde_json::Value {
    let ttl = format!("{}s", kept_for(ask, now));
    let data = serde_json::Value::Object(data(ask)).to_string();
    if ask.quiet {
        return serde_json::json!({ "message": { "token": [ask.to], "data": data, "android": { "urgency": "NORMAL", "ttl": ttl } } });
    }
    let words = if ask.question { "An agent needs you" } else { "New message" };
    let mut shown = serde_json::json!({
        "title": "airband", "body": words,
        "click_action": { "type": 1, "intent": opens(ask) },
        "importance": if ask.passive { "LOW" } else { "NORMAL" },
        "default_sound": !ask.passive,
    });
    if let Some(tag) = &ask.replaces {
        shown["tag"] = tag.clone().into();
    }
    serde_json::json!({ "message": {
        "token": [ask.to],
        "notification": { "title": "airband", "body": words },
        "android": { "urgency": "HIGH", "ttl": ttl, "notification": shown },
    } })
}

/// What Huawei's answer means. It answers 200 for most refusals too, with its own code.
enum HuaweiSaid {
    Sent,
    StalePass,
    Done(Outcome),
}
fn huawei_outcome(answer: &Answer) -> HuaweiSaid {
    let v: serde_json::Value = serde_json::from_slice(&answer.body).unwrap_or_default();
    match (answer.status, v["code"].as_str()) {
        (200, Some("80000000")) => HuaweiSaid::Sent,
        // the pass ran out, or was refused
        (401, _) | (_, Some("80200003")) => HuaweiSaid::StalePass,
        // every address it was given is no longer good
        (_, Some("80300007")) => HuaweiSaid::Done(Outcome::Gone),
        (status, code) => HuaweiSaid::Done(Outcome::Refused(Said { status, reason: code.map(String::from) })),
    }
}

impl Hms {
    pub(crate) fn new(app: &str, secret: &str, host: &str, token_url: &str) -> Hms {
        let http = Web::new(WITHIN, CONNECT_WITHIN, IDLE_KEPT);
        Hms { app: app.into(), secret: secret.into(), token_url: token_url.into(), host: host.trim_end_matches('/').into(), http, pass: Mutex::new(None) }
    }

    async fn sign_in(&self) -> Result<(String, u64), Unsent> {
        let body = format!("grant_type=client_credentials&client_id={}&client_secret={}", form(&self.app), form(&self.secret));
        let answer = sent(&self.http, Ask::post(&self.token_url).header("content-type", "application/x-www-form-urlencoded").body(body.into_bytes())).await?;
        signed_in(&answer)
    }

    pub(crate) async fn send(&self, ask: &PushRequest) -> Outcome {
        let body = huawei_body(ask, airband_core::clock::now_secs()).to_string();
        let mut tried_again = false;
        loop {
            let pass = match pass_from(&self.pass, || self.sign_in()).await {
                Ok(pass) => pass,
                Err(e) => return Outcome::Failed(e),
            };
            let sending = Ask::post(format!("{}/v1/{}/messages:send", self.host, self.app))
                .header("authorization", format!("Bearer {pass}"))
                .header("content-type", "application/json; charset=UTF-8")
                .body(body.clone().into_bytes());
            let answer = match sent(&self.http, sending).await {
                Ok(answer) => answer,
                Err(e) => return Outcome::Failed(e),
            };
            match huawei_outcome(&answer) {
                HuaweiSaid::Sent => return Outcome::Sent,
                HuaweiSaid::StalePass if !tried_again => {
                    *held(&self.pass) = None;
                    tried_again = true;
                }
                HuaweiSaid::StalePass => return Outcome::Refused(Said { status: answer.status, reason: Some("the sign-in was refused".into()) }),
                HuaweiSaid::Done(outcome) => return outcome,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use airband_core::relay::PushService;

    fn ask(provider: PushService) -> PushRequest {
        PushRequest { provider, to: "phone-address".into(), sealed: "c2Vh+bGVk/w==".into(), question: true, replaces: None, quiet: false, passive: false, until: None }
    }
    fn answer(status: u16, body: &str) -> Answer {
        Answer { status, body: body.as_bytes().to_vec() }
    }

    #[test]
    fn google_is_handed_data_alone_and_never_any_words() {
        let q = ask(PushService::Fcm);
        let v = google_body(&q, 1000);
        let m = &v["message"];
        assert_eq!(m["token"], "phone-address");
        assert!(m.get("notification").is_none() && m["android"].get("notification").is_none(), "{v}");
        assert_eq!(m["data"], serde_json::json!({ "sealed": "c2Vh+bGVk/w==", "kind": "question" }));
        assert_eq!((m["android"]["priority"].as_str(), m["android"]["ttl"].as_str()), (Some("HIGH"), Some("86400s")));
        assert!(!v.to_string().contains("needs you") && !v.to_string().contains("New message"));
        // newer words for one shown: kept under its tag, and the app shows it softly
        let again = PushRequest { question: false, replaces: Some("c0ffee12".into()), passive: true, until: Some(1100), ..q.clone() };
        let m = google_body(&again, 1000)["message"].clone();
        assert_eq!(m["data"], serde_json::json!({ "sealed": "c2Vh+bGVk/w==", "kind": "message", "passive": "1", "replaces": "c0ffee12" }));
        assert_eq!((m["android"]["collapse_key"].as_str(), m["android"]["ttl"].as_str()), (Some("c0ffee12"), Some("100s")));
        // quiet: normal priority, and never kept in place of another
        let quiet = PushRequest { quiet: true, replaces: Some("c0ffee12".into()), ..q };
        let m = google_body(&quiet, 1000)["message"].clone();
        assert_eq!((m["android"]["priority"].as_str(), m["data"]["kind"].as_str()), (Some("NORMAL"), Some("quiet")));
        assert!(m["android"].get("collapse_key").is_none());
    }

    #[test]
    fn googles_answers_say_when_an_address_is_gone() {
        let unregistered = r#"{"error":{"code":404,"status":"NOT_FOUND","details":[{"@type":"type.googleapis.com/google.firebase.fcm.v1.FcmError","errorCode":"UNREGISTERED"}]}}"#;
        assert_eq!(google_outcome(&answer(404, unregistered)), Outcome::Gone);
        let mismatch = r#"{"error":{"code":403,"status":"PERMISSION_DENIED","details":[{"errorCode":"SENDER_ID_MISMATCH"}]}}"#;
        assert_eq!(google_outcome(&answer(403, mismatch)), Outcome::Gone);
        let quota = r#"{"error":{"code":429,"status":"RESOURCE_EXHAUSTED","details":[{"errorCode":"QUOTA_EXCEEDED"}]}}"#;
        assert_eq!(google_outcome(&answer(429, quota)), Outcome::Refused(Said { status: 429, reason: Some("QUOTA_EXCEEDED".into()) }));
        assert_eq!(google_outcome(&answer(500, "not json")), Outcome::Refused(Said { status: 500, reason: None }));
    }

    #[test]
    fn huawei_shows_the_same_few_words_apple_does_with_the_sealed_one_inside() {
        let q = ask(PushService::Hms);
        let v = huawei_body(&q, 1000);
        let m = &v["message"];
        assert_eq!(m["token"], serde_json::json!(["phone-address"]));
        assert_eq!((m["notification"]["title"].as_str(), m["notification"]["body"].as_str()), (Some("airband"), Some("An agent needs you")));
        let shown = &m["android"]["notification"];
        assert_eq!((shown["importance"].as_str(), shown["default_sound"].as_bool()), (Some("NORMAL"), Some(true)));
        assert_eq!(shown["click_action"]["intent"].as_str(), Some("intent://push#Intent;scheme=airband;launchFlags=0x14000000;S.sealed=c2Vh%2BbGVk%2Fw%3D%3D;end"));
        assert!(m.get("data").is_none());
        // newer words in place of one shown: under its tag, without a sound
        let again = PushRequest { question: false, replaces: Some("c0ffee12".into()), passive: true, ..q.clone() };
        let shown = huawei_body(&again, 1000)["message"]["android"]["notification"].clone();
        assert_eq!((shown["body"].as_str(), shown["tag"].as_str(), shown["importance"].as_str(), shown["default_sound"].as_bool()), (Some("New message"), Some("c0ffee12"), Some("LOW"), Some(false)));
        // quiet: data alone, nothing shown, so no words at all
        let quiet = PushRequest { quiet: true, ..q };
        let v = huawei_body(&quiet, 1000);
        assert!(v["message"].get("notification").is_none() && v["message"]["android"].get("notification").is_none(), "{v}");
        let data: serde_json::Value = serde_json::from_str(v["message"]["data"].as_str().unwrap()).unwrap();
        assert_eq!(data, serde_json::json!({ "sealed": "c2Vh+bGVk/w==", "kind": "quiet" }));
    }

    #[test]
    fn huaweis_answers_are_read_by_its_own_codes() {
        assert!(matches!(huawei_outcome(&answer(200, r#"{"code":"80000000","msg":"Success"}"#)), HuaweiSaid::Sent));
        assert!(matches!(huawei_outcome(&answer(200, r#"{"code":"80300007","msg":"All the tokens are invalid"}"#)), HuaweiSaid::Done(Outcome::Gone)));
        assert!(matches!(huawei_outcome(&answer(401, r#"{"code":"80200003"}"#)), HuaweiSaid::StalePass));
        assert!(matches!(huawei_outcome(&answer(200, r#"{"code":"80100003"}"#)), HuaweiSaid::Done(Outcome::Refused(Said { status: 200, .. }))));
    }

    #[test]
    fn a_service_account_must_have_what_signing_in_needs() {
        let file = r#"{"type":"service_account","project_id":"p","client_email":"a@p.iam.gserviceaccount.com","private_key":"-----BEGIN PRIVATE KEY-----\nx\n-----END PRIVATE KEY-----\n"}"#;
        let a = account(file).unwrap();
        assert_eq!((a.project.as_str(), a.email.as_str(), a.token_url.as_str()), ("p", "a@p.iam.gserviceaccount.com", "https://oauth2.googleapis.com/token"));
        assert_eq!(account(r#"{"project_id":"p"}"#), Err(NotAnAccount::Missing("client_email")));
        assert_eq!(account("not json"), Err(NotAnAccount::Missing("JSON")));
        assert!(matches!(Fcm::new(file, "https://fcm.googleapis.com"), Err(NotAnAccount::Key(_))));
    }

    #[test]
    fn a_form_value_is_escaped() {
        assert_eq!(form("a b+c/d=&é"), "a%20b%2Bc%2Fd%3D%26%C3%A9");
    }
}
