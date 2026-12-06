//! Waking a phone: handing a tower's sealed notification to a push service. The relay holds the service's key
//! and can read nothing of what it passes on; what the phone's owner sees before his phone has opened it is the
//! same few words for every notification.
//!
//! Apple's, here, and Android's two in [`android`]: Google's, and Huawei's for phones without Google. Another
//! is a struct beside [`Apns`] with a `send` of its own and an arm in [`Push::send`]; nothing outside this
//! module knows which services there are. Each is set up by all its settings or none.
//!
//!   APNS_KEY       Apple's .p8 signing key, as the file's text
//!   APNS_KEY_ID    the key's id
//!   APNS_TEAM_ID   the developer team it belongs to
//!   APNS_TOPIC     the app's bundle id
//!   APNS_HOST      where to send (default https://api.push.apple.com; a development build needs the sandbox)
#![expect(clippy::disallowed_macros, reason = "Apple's own token and notification shapes")]
mod android;

use airband_core::relay::{PushRequest, PushService};
use ring::signature::EcdsaKeyPair;
use crate::held;
use crate::sign::{self, NotAKey};
use crate::web::{self, Ask, Web};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// What became of one notification.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Outcome {
    Sent,
    /// The address is no longer good: the app was removed, or the address was never this service's.
    Gone,
    /// The service said no for another reason.
    Refused(Said),
    /// It never got to the service.
    Failed(Unsent),
}

/// What a push service said when it refused one: its status, and the reason it gave in its own answer, if any.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Said {
    pub(crate) status: u16,
    pub(crate) reason: Option<String>,
}
impl std::fmt::Display for Said {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.reason {
            Some(reason) => write!(f, "the push service said no ({reason}, status {})", self.status),
            None => write!(f, "the push service said no (status {})", self.status),
        }
    }
}

/// Why a notification never got to the service.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Unsent {
    /// The relay's own key could not sign the pass the service asks for.
    CannotSign,
    TimedOut,
    Unreachable,
}
impl Unsent {
    /// What the tower is told.
    pub(crate) fn told(&self) -> airband_core::relay::NotPushed {
        use airband_core::relay::NotPushed;
        match self {
            Unsent::CannotSign => NotPushed::CannotSign,
            Unsent::TimedOut => NotPushed::TimedOut,
            Unsent::Unreachable => NotPushed::Unreachable,
        }
    }
}
impl std::fmt::Display for Unsent {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Unsent::CannotSign => "the push key could not sign",
            Unsent::TimedOut => "the push service did not answer in time",
            Unsent::Unreachable => "the push service could not be reached",
        })
    }
}

/// Every push service this relay can use.
#[derive(Default)]
pub(crate) struct Push {
    apns: Option<Apns>,
    fcm: Option<android::Fcm>,
    hms: Option<android::Hms>,
}

use super::var;

impl Push {
    /// The services the environment sets up. Apple's is set up by all four of its settings, or none: some of them
    /// without the rest, or a key that cannot sign, is an error, with the reason, never a relay that quietly
    /// wakes no phones.
    pub(crate) fn from_env() -> Result<Push, String> {
        Push::from_settings(var)
    }
    fn from_settings(setting: impl Fn(&str) -> Option<String>) -> Result<Push, String> {
        let apns = match all_or_none(&setting, "Apple's", ["APNS_KEY", "APNS_KEY_ID", "APNS_TEAM_ID", "APNS_TOPIC"])? {
            Some([key, key_id, team, topic]) => {
                let host = setting("APNS_HOST").unwrap_or_else(|| "https://api.push.apple.com".into());
                Some(Apns::new(&key, &key_id, &team, &topic, &host).map_err(|e| format!("Apple's push key cannot be used: {e}"))?)
            }
            None => None,
        };
        let fcm = match setting("FCM_SERVICE_ACCOUNT") {
            Some(account) => {
                let host = setting("FCM_HOST").unwrap_or_else(|| "https://fcm.googleapis.com".into());
                Some(android::Fcm::new(&account, &host).map_err(|e| format!("Google's push service account cannot be used: {e}"))?)
            }
            None => None,
        };
        let hms = all_or_none(&setting, "Huawei's", ["HMS_APP_ID", "HMS_CLIENT_SECRET"])?.map(|[app, secret]| {
            let host = setting("HMS_HOST").unwrap_or_else(|| "https://push-api.cloud.huawei.com".into());
            let token_url = setting("HMS_TOKEN_URL").unwrap_or_else(|| "https://oauth-login.cloud.huawei.com/oauth2/v3/token".into());
            android::Hms::new(&app, &secret, &host, &token_url)
        });
        Ok(Push { apns, fcm, hms })
    }
    #[cfg(test)]
    pub(crate) fn with_apns(apns: Apns) -> Push {
        Push { apns: Some(apns), ..Push::default() }
    }
    pub(crate) fn describe(&self) -> String {
        let can: Vec<&str> = [
            self.apns.as_ref().map(|_| "iPhones (Apple's push service)"),
            self.fcm.as_ref().map(|_| "Android phones (Google's)"),
            self.hms.as_ref().map(|_| "Huawei phones (Huawei's)"),
        ]
        .into_iter()
        .flatten()
        .collect();
        if can.is_empty() { "has no push service: phones are not woken".into() } else { format!("can wake {}", can.join(", ")) }
    }
    /// Hand a sealed notification to the service an address belongs to. Nothing when this relay has no such service.
    pub(crate) async fn send(&self, ask: &PushRequest) -> Option<Outcome> {
        match ask.provider {
            PushService::Apns => Some(self.apns.as_ref()?.send(ask).await),
            PushService::Fcm => Some(self.fcm.as_ref()?.send(ask).await),
            PushService::Hms => Some(self.hms.as_ref()?.send(ask).await),
            PushService::Unknown => None,
        }
    }
}

/// A service's settings, when all of them are set; none when none are; an error naming the rest when only some are.
fn all_or_none<const N: usize>(setting: impl Fn(&str) -> Option<String>, whose: &str, names: [&str; N]) -> Result<Option<[String; N]>, String> {
    let set = names.map(&setting);
    if set.iter().all(Option::is_none) {
        return Ok(None);
    }
    if set.iter().all(Option::is_some) {
        return Ok(Some(set.map(Option::unwrap_or_default)));
    }
    let missing: Vec<&str> = names.iter().zip(&set).filter(|(_, v)| v.is_none()).map(|(n, _)| *n).collect();
    Err(format!("{whose} push service is half set up: set {} too, or none of its settings", missing.join(", ")))
}

/// How long Apple keeps a notification for a phone that is off, in seconds: a question for a day, anything else
/// for an hour.
const QUESTION_KEPT: u64 = 86_400;
const OTHER_KEPT: u64 = 3600;
/// How long a request to Apple has, how long it has to connect, and how long an idle connection is kept.
const APPLE_WITHIN: Duration = Duration::from_secs(15);
const APPLE_CONNECT_WITHIN: Duration = Duration::from_secs(15);
const APPLE_IDLE_KEPT: Duration = Duration::from_secs(600);

/// What Apple is handed for one request.
#[derive(Debug, PartialEq, Eq)]
struct ToApple {
    body: String,
    /// Until when Apple keeps it for a phone that is off, in seconds since 1970.
    until: u64,
    /// Handed to the app behind the lock screen and never shown (`apns-push-type: background`), or shown.
    background: bool,
}

/// What Apple is handed for a notification, and until when it keeps it for a phone that is off. What shows if
/// the phone cannot open it (the app's extension did not run) is the same few words every time, and always
/// true of what it carries: a message, or an agent waiting on him. A quiet one is never shown at all: it goes
/// to the app in the background, so no words of the relay's can stand in for it.
fn apple_body(ask: &PushRequest, now: u64) -> ToApple {
    // kept by Apple for a phone that is off: a question for a day, anything else for an hour, and never past
    // the time the tower says it is worth something
    let kept = now + if ask.question { QUESTION_KEPT } else { OTHER_KEPT };
    let until = ask.until.map_or(kept, |u| u.min(kept));
    if ask.quiet {
        // `content-available` alone: the app is given a moment with what it carries, and nothing is shown
        let body = serde_json::json!({ "aps": { "content-available": 1 }, "sealed": ask.sealed }).to_string();
        return ToApple { body, until, background: true };
    }
    let body = if ask.question { "An agent needs you" } else { "New message" };
    // `content-available` asks the system to give the app a moment behind the lock screen as well, to fetch the
    // chat, so it is current when he opens it. The system may not: nothing the phone shows depends on it.
    let mut aps = serde_json::json!({ "alert": { "title": "airband", "body": body }, "mutable-content": 1, "content-available": 1 });
    if ask.passive {
        // in place of one he was woken for already: without lighting the screen or a sound
        aps["interruption-level"] = "passive".into();
    } else {
        aps["sound"] = "default".into();
    }
    ToApple { body: serde_json::json!({ "aps": aps, "sealed": ask.sealed }).to_string(), until, background: false }
}

/// The id under which Apple keeps only the newest notification (`apns-collapse-id`), if the tower gave one and it
/// is one to show. A request is taken only when it is short and plain ([`PushRequest::well_formed`]), so it is a
/// header as it is.
fn collapse(ask: &PushRequest) -> Option<&str> {
    ask.replaces.as_deref().filter(|_| !ask.quiet)
}

/// Apple's push service, with a signing key (token-based authentication, HTTP/2).
pub(crate) struct Apns {
    key: EcdsaKeyPair,
    key_id: String,
    team: String,
    topic: String,
    host: String,
    http: Web,
    /// The signed pass in use and when it was made. Apple wants the same one used for a while: it refuses one
    /// older than an hour, and a relay that makes a new one more often than every twenty minutes.
    pass: Mutex<Option<(String, Instant)>>,
}

/// A signed pass is made again after this long: inside the hour Apple takes one for, and past the twenty
/// minutes it wants between new ones.
const PASS_FOR: Duration = Duration::from_secs(40 * 60);

impl Apns {
    /// `key` is the text of the .p8 file: PKCS#8, base64, between its two marker lines.
    pub(crate) fn new(key: &str, key_id: &str, team: &str, topic: &str, host: &str) -> Result<Apns, NotAKey> {
        let key = sign::p8(key)?;
        let http = Web::new(APPLE_WITHIN, APPLE_CONNECT_WITHIN, APPLE_IDLE_KEPT);
        Ok(Apns { key, key_id: key_id.into(), team: team.into(), topic: topic.into(), host: host.trim_end_matches('/').into(), http, pass: Mutex::new(None) })
    }

    /// The pass Apple asks for with every notification: a JWT signed with the key (ES256).
    fn pass(&self) -> Result<String, Unsent> {
        let mut pass = held(&self.pass);
        if let Some((made, when)) = pass.as_ref()
            && when.elapsed() < PASS_FOR {
                return Ok(made.clone());
            }
        let now = airband_core::clock::now_secs();
        let made = sign::es256(&self.key, &serde_json::json!({ "alg": "ES256", "kid": self.key_id }), &serde_json::json!({ "iss": self.team, "iat": now })).map_err(|_| Unsent::CannotSign)?;
        *pass = Some((made.clone(), Instant::now()));
        Ok(made)
    }

    async fn send(&self, ask: &PushRequest) -> Outcome {
        let to = &ask.to;
        let ToApple { body, until, background } = apple_body(ask, airband_core::clock::now_secs());
        // Apple takes one for the background only at its low priority
        let (kind, priority) = if background { ("background", "5") } else { ("alert", "10") };
        let mut tried_again = false;
        loop {
            let pass = match self.pass() {
                Ok(pass) => pass,
                Err(e) => return Outcome::Failed(e),
            };
            let mut sending = Ask::post(format!("{}/3/device/{to}", self.host))
                .header("authorization", format!("bearer {pass}"))
                .header("apns-topic", self.topic.as_str())
                .header("apns-push-type", kind)
                .header("apns-priority", priority)
                .header("apns-expiration", until.to_string())
                .header("content-type", "application/json")
                .body(body.clone().into_bytes());
            if let Some(id) = collapse(ask) {
                sending = sending.header("apns-collapse-id", id);
            }
            let res = match self.http.send(sending).await {
                Ok(res) => res,
                Err(web::Unsent::TimedOut) => return Outcome::Failed(Unsent::TimedOut),
                Err(web::Unsent::Unreachable(_)) => return Outcome::Failed(Unsent::Unreachable),
            };
            let status = res.status;
            if status == 200 {
                return Outcome::Sent;
            }
            // Apple's answer names its reason in a field of its own, from a list it publishes
            let reason = serde_json::from_slice::<serde_json::Value>(&res.body).ok().and_then(|v| v["reason"].as_str().map(String::from));
            return match (status, reason.as_deref()) {
                // the pass went stale between two notifications: make another and try once more
                (403, Some("ExpiredProviderToken")) if !tried_again => {
                    *held(&self.pass) = None;
                    tried_again = true;
                    continue;
                }
                (410, _) | (400, Some("BadDeviceToken" | "DeviceTokenNotForTopic")) => Outcome::Gone,
                _ => Outcome::Refused(Said { status, reason }),
            };
        }
    }
}

/// How many notifications one channel may send, and in how long. A tower sends one for a question or a report,
/// to each phone paired with it; anything faster than this is not a person's agents.
pub(crate) const PUSHES: u32 = 60;
pub(crate) const PUSHES_IN: Duration = Duration::from_secs(600);

/// May this channel send another now? Counts it if so.
pub(crate) fn allow(slot: &mut Option<(Instant, u32)>, now: Instant) -> bool {
    super::limits::count(slot, PUSHES, PUSHES_IN, now)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::sign::tests::{test_key, verified};

    /// Is this the pass Apple would accept: the right fields, signed by the key?
    pub(crate) fn pass_is_good(pass: &str, public: &[u8], key_id: &str, team: &str) -> bool {
        verified(pass, public).is_some_and(|(head, claims)| head["alg"] == "ES256" && head["kid"] == key_id && claims["iss"] == team && claims["iat"].as_u64().is_some())
    }

    #[test]
    fn the_pass_is_signed_by_the_key_and_used_again() {
        let (key, public) = test_key();
        let apns = Apns::new(&key, "KEY123", "TEAM456", "dev.example.app", "http://127.0.0.1:1").unwrap();
        let pass = apns.pass().unwrap();
        assert!(pass_is_good(&pass, &public, "KEY123", "TEAM456"));
        assert!(!pass_is_good(&pass, &test_key().1, "KEY123", "TEAM456"));
        assert_eq!(apns.pass().unwrap(), pass);
        // the key's text with its lines joined by a written-out "\n", as an environment variable may hold it
        assert!(Apns::new(&key.replace('\n', "\\n"), "K", "T", "t", "http://x").is_ok());
        assert_eq!(Apns::new("not a key", "K", "T", "t", "http://x").err().map(|_| ()), Some(()));
    }

    /// A question wakes him with sound; newer words take the place of the one shown under the tag, softly, with
    /// the same words as any message; a quiet one goes to the app in the background, with no words of the
    /// relay's at all and no tag. One about something with a deadline is not kept past it.
    #[test]
    fn what_apple_is_handed_follows_the_typed_request() {
        let ask = PushRequest { provider: PushService::Apns, to: "ab".into(), sealed: "c2VhbGVk".into(), question: true, replaces: None, quiet: false, passive: false, until: None };
        let to = apple_body(&ask, 1000);
        let v: serde_json::Value = serde_json::from_str(&to.body).unwrap();
        assert_eq!((v["aps"]["sound"].as_str(), v["aps"]["alert"]["body"].as_str(), to.until, to.background), (Some("default"), Some("An agent needs you"), 1000 + 86_400, false));
        assert_eq!(collapse(&ask), None);
        // newer words in place of a report shown: softly, and if the phone cannot open it, still "New message"
        let again = PushRequest { question: false, replaces: Some("c0ffee12".into()), passive: true, until: Some(1100), ..ask.clone() };
        let to = apple_body(&again, 1000);
        let v: serde_json::Value = serde_json::from_str(&to.body).unwrap();
        assert!(v["aps"].get("sound").is_none(), "{v}");
        assert_eq!(v["aps"]["interruption-level"].as_str(), Some("passive"));
        assert_eq!((v["aps"]["alert"]["body"].as_str(), v["sealed"].as_str(), to.until, to.background), (Some("New message"), Some("c2VhbGVk"), 1100, false));
        assert_eq!(collapse(&again), Some("c0ffee12"));
        // quiet: to the app alone, never shown, so nothing of the relay's can stand in for it
        let quiet = PushRequest { question: false, replaces: Some("c0ffee12".into()), quiet: true, ..ask.clone() };
        let to = apple_body(&quiet, 1000);
        let v: serde_json::Value = serde_json::from_str(&to.body).unwrap();
        assert!(to.background);
        assert_eq!(v["aps"], serde_json::json!({ "content-available": 1 }), "no alert, no sound, no badge: {v}");
        assert_eq!(v["sealed"].as_str(), Some("c2VhbGVk"));
        assert_eq!(collapse(&quiet), None);
        // what an older tower sent to take one down is quiet too: it comes to the app, and shows nothing
        let older: PushRequest = serde_json::from_str(r#"{"provider":"apns","to":"ab","sealed":"c2VhbGVk","replaces":"c0ffee12","quiet":true}"#).unwrap();
        assert!(apple_body(&older, 1000).background);
        // a replacing id that is not a short plain one is not passed on at all
        assert!(!PushRequest { replaces: Some("not plain!".into()), ..again.clone() }.well_formed());
        assert!(!PushRequest { replaces: Some("a".repeat(65)), ..again }.well_formed());
    }

    #[test]
    fn apples_push_service_is_set_up_by_all_its_settings_or_none_and_never_half() {
        let (key, _) = test_key();
        let with = |set: &[(&str, &str)]| {
            let set: std::collections::HashMap<String, String> = set.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
            Push::from_settings(move |name| set.get(name).cloned()).map(|p| p.describe())
        };
        assert_eq!(with(&[]), Ok("has no push service: phones are not woken".into()));
        let all = [("APNS_KEY", key.as_str()), ("APNS_KEY_ID", "K"), ("APNS_TEAM_ID", "T"), ("APNS_TOPIC", "dev.example.app")];
        assert_eq!(with(&all), Ok("can wake iPhones (Apple's push service)".into()));
        let both = [("APNS_KEY", key.as_str()), ("APNS_KEY_ID", "K"), ("APNS_TEAM_ID", "T"), ("APNS_TOPIC", "t"), ("HMS_APP_ID", "1"), ("HMS_CLIENT_SECRET", "s")];
        assert_eq!(with(&both), Ok("can wake iPhones (Apple's push service), Huawei phones (Huawei's)".into()));
        assert!(with(&[("HMS_APP_ID", "1")]).unwrap_err().contains("Huawei's push service is half set up: set HMS_CLIENT_SECRET"));
        assert!(with(&[("FCM_SERVICE_ACCOUNT", "{}")]).unwrap_err().contains("Google's"));
        let half = with(&all[..2]).unwrap_err();
        assert!(half.contains("APNS_TEAM_ID, APNS_TOPIC"), "{half}");
        assert!(with(&[("APNS_KEY", "not a key"), ("APNS_KEY_ID", "K"), ("APNS_TEAM_ID", "T"), ("APNS_TOPIC", "t")]).is_err());
    }

    #[test]
    fn a_channel_sends_so_many_and_then_waits() {
        let (mut slot, t0) = (None, Instant::now());
        assert!((0..PUSHES).all(|_| allow(&mut slot, t0)) && !allow(&mut slot, t0 + Duration::from_secs(1)));
        assert!(allow(&mut slot, t0 + PUSHES_IN));
    }

    /// Against Apple itself, for a key in a file: an address nobody has must come back as not good, which
    /// shows the key, the pass and the HTTP/2 connection all work.
    ///   APNS_KEY_PATH=… APNS_KEY_ID=… APNS_TEAM_ID=… APNS_TOPIC=… cargo test -p airband-relay apple_itself -- --ignored --nocapture
    #[tokio::test]
    #[ignore]
    async fn apple_itself_refuses_an_address_nobody_has() {
        let key = std::fs::read_to_string(std::env::var("APNS_KEY_PATH").expect("APNS_KEY_PATH")).unwrap();
        let apns = Apns::new(&key, &std::env::var("APNS_KEY_ID").unwrap(), &std::env::var("APNS_TEAM_ID").unwrap(), &std::env::var("APNS_TOPIC").unwrap(), "https://api.push.apple.com").unwrap();
        let ask = PushRequest { provider: PushService::Apns, to: "ab".repeat(32), sealed: "c2VhbGVk".into(), question: false, replaces: None, quiet: false, passive: false, until: None };
        let outcome = apns.send(&ask).await;
        println!("Apple answered: {outcome:?}");
        assert_eq!(outcome, Outcome::Gone);
    }
}
