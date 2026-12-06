//! The pass a live listening service gives: asked for with his key, kept for the minutes it lasts.
use super::*;

/// What the phone needs to listen live with a service: which dialect to speak, a pass from the service that
/// expires in minutes (made here, with his key), and whatever that service has to be told (a region, a
/// language, a model).
#[derive(Clone, PartialEq)]
pub(crate) struct Pass {
    pub dialect: String,
    pub token: String,
    pub set: BTreeMap<String, String>,
    /// Names he is likely to say (callsigns, projects), for a recogniser that can be told what to expect.
    pub phrases: Vec<String>,
    /// What the service's row tells its dialect: where its stream is, among the rest.
    pub by: By,
    /// When it ends (ms), as it says itself or as it was asked for; nothing when it does not say.
    pub until: Option<u64>,
}

/// What a dialect is given by its service: the pass, and when it ends when that is known.
pub(crate) struct Ticket {
    pub token: String,
    pub until: Option<u64>,
}

/// When a signed web token says it ends (its `exp`, in ms): nothing for a token that is not one or does not
/// say.
pub(super) fn signed_until(token: &str) -> Option<u64> {
    #[derive(serde::Deserialize)]
    struct Claims {
        exp: u64,
    }
    let mut parts = token.split('.');
    let (_, claims, _, None) = (parts.next()?, parts.next()?, parts.next()?, parts.next()) else { return None };
    let claims: Claims = serde_json::from_slice(&airband_core::encode::unbase64_url(claims)?).ok()?;
    claims.exp.checked_mul(1000)
}

/// The pass itself is never printed.
impl std::fmt::Debug for Pass {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Pass").field("dialect", &self.dialect).field("token", &"…").field("set", &self.set).field("phrases", &self.phrases).field("until", &self.until).finish_non_exhaustive()
    }
}

impl Pass {
    /// One of the settings, or empty.
    pub(crate) fn get(&self, field: &str) -> &str {
        self.set.get(field).map(String::as_str).unwrap_or_default()
    }

    /// Where the live connection is made, as the row says (`stream`, with his settings filled in where it
    /// names them): a WebSocket address with a host. One the row builds from a service's web address
    /// (`{url}/…`) is reached at the same place over its WebSocket, secure when the address is.
    pub(crate) fn stream(&self) -> Result<url::Url, ()> {
        let url = airband_core::providers::fill(self.by.text(crate::models::field::STREAM), &|field| self.get(field).to_string()).map_err(|_| ())?;
        let mut url = url::Url::parse(&url).map_err(|_| ())?;
        let socket = match url.scheme() {
            "https" | "wss" => "wss",
            "http" | "ws" => "ws",
            _ => return Err(()),
        };
        url.set_scheme(socket)?;
        url.host_str().ok_or(())?;
        Ok(url)
    }

    /// The names he is likely to say, as many as the service takes when its row says it takes no more than
    /// some (`most_phrases`).
    pub(crate) fn phrases_sent(&self) -> &[String] {
        let most = self.by.said(crate::models::field::MOST_PHRASES).and_then(Value::as_u64).map_or(self.phrases.len(), |m| m as usize);
        &self.phrases[..most.min(self.phrases.len())]
    }
}

/// When a pass asked for now is to end, in ms, as the row says how long it is to last (`lasts`): nothing when the
/// row does not say.
pub(super) fn lasts(by: &By) -> Option<u64> {
    by.said(crate::models::field::LASTS).and_then(Value::as_u64).map(|s| now_ms() + s * 1000)
}

/// How long a service is given to answer when it is asked for a pass.
const PASS_WAIT: Duration = Duration::from_secs(8);

/// A service answered and gave nothing to listen with: what he is told, in the service's name.
pub(super) fn no_pass(service: &Provider) -> Unheard {
    Unheard::Service { why: airband_core::providers::Answering::of(service).no_answer() }
}

/// A pass that a service gives as one field of a JSON answer.
pub(super) fn pass_field(by: &By, service: &Provider, set: &BTreeMap<String, String>, key: &str, body: Option<Value>, field: &str) -> Result<String, Unheard> {
    let mut res = ask_pass(by, service, set, key, body)?;
    res.body_mut().read_json::<Value>().ok().and_then(|v| v[field].as_str().map(String::from)).ok_or_else(|| no_pass(service))
}

/// A pass that a service gives as the whole of its answer.
pub(super) fn pass_whole(by: &By, service: &Provider, set: &BTreeMap<String, String>, key: &str) -> Result<String, Unheard> {
    ask_pass(by, service, set, key, None)?.body_mut().read_to_string().map_err(|_| no_pass(service))
}

/// Ask a live service for a pass, the way every dialect here does: one request to where its row says
/// (`pass`), with the key presented as its row says (`auth`), and `body` when the dialect sends one. The
/// answer comes back for the dialect to take its pass from. Err says why not: the service could not be reached
/// (worth trying again once it can), or it said no, in words for him naming it as its row does, or his
/// settings cannot make the request.
pub(super) fn ask_pass(by: &By, service: &Provider, set: &BTreeMap<String, String>, key: &str, body: Option<Value>) -> Result<crate::net::Response, Unheard> {
    let url = airband_core::providers::fill(by.text(crate::models::field::PASS), &|field| set.get(field).cloned().unwrap_or_default()).map_err(|why| Unheard::Cannot { why: why.to_string() })?;
    let req = crate::services::keyed(crate::net::Ask::post(&url), by, key).map_err(|why| Unheard::Cannot { why })?;
    let req = match body {
        Some(body) => req.json(&body),
        None => req.header("Content-Length", "0"),
    };
    let res = crate::net::Client::new(PASS_WAIT).send(req).map_err(|_| Unheard::Unreachable)?;
    airband_core::providers::Answering::of(service).status(res.status().as_u16()).map_err(|why| Unheard::Service { why })?;
    Ok(res)
}

#[cfg(test)]
mod tests {
    use super::*;
    use airband_core::providers::{Job, Use};

    /// The pass a live listening offer of the catalogue's would be given, with his settings over the usual.
    fn granted(provider: &str, set: &[(&str, &str)], phrases: usize) -> Pass {
        let mut with = Use::of(provider, &airband_core::providers::provider(provider).unwrap().offers.iter().find(|o| o.job == Job::Ears).unwrap().id);
        for (field, value) in set {
            with.set.insert((*field).into(), serde_json::json!(value));
        }
        let (_, offer) = with.offer(Job::Ears).unwrap();
        Pass { dialect: String::new(), token: String::new(), set: with.settings(Job::Ears), phrases: (0..phrases).map(|n| format!("name {n}")).collect(), by: offer.by.clone(), until: None }
    }

    #[test]
    fn a_stream_the_row_builds_from_the_services_address_follows_it() {
        // the stream was a fixed host while its passes were asked for at his address
        assert_eq!(granted("openai", &[], 0).stream().map(|u| u.to_string()), Ok("wss://api.openai.com/v1/realtime?intent=transcription".into()));
        assert_eq!(granted("openai", &[("url", "http://127.0.0.1:8080/v1")], 0).stream().map(|u| u.to_string()), Ok("ws://127.0.0.1:8080/v1/realtime?intent=transcription".into()));
        // and anything else the address is to say is the row's
        assert!(granted("azure", &[("region", "eastus")], 0).stream().unwrap().query().is_some_and(|q| q.contains("profanity=raw")));
    }

    #[test]
    fn a_service_is_sent_as_many_names_as_its_row_says_it_takes() {
        assert_eq!(granted("gemini", &[], 300).phrases_sent().len(), 100);
        assert_eq!(granted("elevenlabs", &[], 300).phrases_sent().len(), 50);
        assert_eq!(granted("elevenlabs", &[], 3).phrases_sent().len(), 3);
        // one whose row says no most is sent them all
        assert_eq!(granted("azure", &[("region", "eastus")], 300).phrases_sent().len(), 300);
    }

    #[test]
    fn a_pass_lasts_as_long_as_its_row_says() {
        let at = now_ms();
        let ends = lasts(&granted("gemini", &[], 0).by).unwrap();
        assert!((at + 1_200_000..at + 1_210_000).contains(&ends), "{ends}");
        assert_eq!(lasts(&granted("elevenlabs", &[], 0).by), None);
    }

    #[test]
    fn a_signed_pass_says_when_it_ends_and_anything_else_says_nothing() {
        let claims = airband_core::encode::base64_url(br#"{"exp":1900000000,"region":"r"}"#);
        assert_eq!(super::signed_until(&format!("h.{claims}.s")), Some(1_900_000_000_000));
        assert_eq!(super::signed_until("opaque-token"), None);
        assert_eq!(super::signed_until(&format!("h.{}.s", airband_core::encode::base64_url(b"{}"))), None);
        assert_eq!(super::signed_until(&format!("h.{claims}.s.extra")), None);
    }
}
