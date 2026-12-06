//! Waking his phone through the relay: the tower's request, the relay's answer, and why it was not sent.
use serde::{Deserialize, Serialize};

/// A push service a phone can be woken through.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Enum))]
pub enum PushService {
    /// Apple's.
    #[serde(rename = "apns")]
    Apns,
    /// Google's (Firebase Cloud Messaging): an Android phone with Google's services, from the Play Store.
    #[serde(rename = "fcm")]
    Fcm,
    /// Huawei's (Push Kit): a Huawei phone, which has no Google services, from AppGallery.
    #[serde(rename = "hms")]
    Hms,
    /// One this build does not know, named by a newer phone or tower: read, so nothing else it came with is
    /// lost, and never sent to (a relay answers that it has no such service).
    #[serde(rename = "unknown", other)]
    Unknown,
}

/// `POST /v1/channels/<channel>/push`, from the channel's tower: have a push service wake the phone. The relay
/// passes `sealed` on as it is and can read none of it; the phone opens it with the pairing's key.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PushRequest {
    /// Which push service the address belongs to.
    pub provider: PushService,
    /// The phone's address at that service, as the phone gave it to the tower.
    pub to: String,
    /// A notification sealed for [`Direction::Push`], base64.
    pub sealed: String,
    /// It is a question to him. All the relay and the push service learn about what is inside.
    #[serde(default)]
    pub question: bool,
    /// Which notification this one takes the place of: the line's tag ([`super::Keys::notice_tag`]), which
    /// says nothing of the line, the same for every notification about it. The push service keeps only the
    /// newest under it, and the phone's system keeps a notification under it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub replaces: Option<String>,
    /// Nothing for him to see: it is handed to the app in the background, never shown, so no words of the
    /// relay's can appear for it (the icon badge's count). The push service may hold it back or let it go.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub quiet: bool,
    /// Shown without a sound and without lighting the screen: the line's notification again in newer words, in
    /// the place of the one under `replaces`. Added after `quiet`; a relay that does not read it shows it as any
    /// other.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub passive: bool,
    /// Not worth delivering after this, in seconds since 1970: what it asks will be over by then.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub until: Option<u64>,
}

/// The most characters a phone's address at a push service has.
const PUSH_ADDRESS_MOST: usize = 256;

/// Is this the shape of a phone's address at a push service: a short run of letters, digits, `-`, `_` and `:`?
/// The one rule, for the tower taking an address from a radio and the relay passing one on.
pub fn push_address(to: &str) -> bool {
    !to.is_empty() && to.len() <= PUSH_ADDRESS_MOST && to.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_:".contains(&b))
}

impl PushRequest {
    /// Is it the right shape to pass on: an address ([`push_address`]), and a sealed notification that is
    /// base64 of no more than [`PUSH_MOST`] bytes?
    pub fn well_formed(&self) -> bool {
        let base64 = !self.sealed.is_empty() && self.sealed.bytes().all(|b| b.is_ascii_alphanumeric() || b"+/=".contains(&b));
        // a replacing id is short and plain, as the push services take one (64 bytes at most)
        let replaces = self.replaces.as_ref().is_none_or(|r| !r.is_empty() && r.len() <= 64 && r.bytes().all(|b| b.is_ascii_alphanumeric()));
        push_address(&self.to) && base64 && replaces && self.sealed.len() <= PUSH_MOST.div_ceil(3) * 4
    }
}

/// The relay's answer to a [`PushRequest`]. The HTTP status says the same in a number: 200 sent, 400 a request
/// that is not one, 410 the address is no longer good, 429 too many, 503 this relay has no such push service, 502
/// the service refused or failed. A 403 or 404 (not this channel's tower, no such channel) carries no
/// `PushAnswer`: those are the relay's answers to any tower route.
///
/// On the wire as `{ sent, why }`: sent with no `why`, or not sent with one.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "PushAnswerOnTheWire", into = "PushAnswerOnTheWire")]
pub enum PushAnswer {
    /// Handed to the push service.
    Sent,
    /// Not sent, and why, as a fact a tower can act on. The push service's own words stay in the relay's log.
    NotSent(NotPushed),
    /// Not sent, and the answer says no more: one with neither, which no relay of now writes. Nothing more is
    /// claimed about it.
    #[default]
    Unsaid,
}

#[derive(Serialize, Deserialize)]
struct PushAnswerOnTheWire {
    sent: bool,
    #[serde(default)]
    why: Option<NotPushed>,
}

impl TryFrom<PushAnswerOnTheWire> for PushAnswer {
    type Error = &'static str;
    fn try_from(w: PushAnswerOnTheWire) -> Result<PushAnswer, &'static str> {
        match (w.sent, w.why) {
            (true, None) => Ok(PushAnswer::Sent),
            (false, Some(why)) => Ok(PushAnswer::NotSent(why)),
            (false, None) => Ok(PushAnswer::Unsaid),
            (true, Some(_)) => Err("a push is not both sent and not sent"),
        }
    }
}

impl From<PushAnswer> for PushAnswerOnTheWire {
    fn from(a: PushAnswer) -> PushAnswerOnTheWire {
        match a {
            PushAnswer::Sent => PushAnswerOnTheWire { sent: true, why: None },
            PushAnswer::NotSent(why) => PushAnswerOnTheWire { sent: false, why: Some(why) },
            PushAnswer::Unsaid => PushAnswerOnTheWire { sent: false, why: None },
        }
    }
}

/// Why the relay did not hand a notification on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NotPushed {
    /// Too many from the tower's internet address lately.
    TooManyFromAddress,
    /// Too many on this channel lately.
    TooManyOnChannel,
    /// The body was not a [`PushRequest`].
    NotARequest,
    /// The address or the sealed notification was not the right shape ([`PushRequest::well_formed`]).
    WrongShape,
    /// This relay has no such push service.
    NoSuchService,
    /// The phone no longer takes notifications at that address.
    Gone,
    /// The push service said no, with this status.
    Refused { status: u16 },
    /// The relay could not sign what the push service asks for.
    CannotSign,
    /// The push service did not answer in time.
    TimedOut,
    /// The push service could not be reached.
    Unreachable,
}

impl std::fmt::Display for NotPushed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            NotPushed::TooManyFromAddress => f.write_str("too many notifications from this address; try again later"),
            NotPushed::TooManyOnChannel => f.write_str("too many notifications from this channel; try again later"),
            NotPushed::NotARequest => f.write_str("not a push request"),
            NotPushed::WrongShape => f.write_str("the address or the sealed notification is not the right shape"),
            NotPushed::NoSuchService => f.write_str("this relay has no such push service"),
            NotPushed::Gone => f.write_str("the phone's address is no longer good"),
            NotPushed::Refused { status } => write!(f, "the push service said no (status {status})"),
            NotPushed::CannotSign => f.write_str("the push key could not sign"),
            NotPushed::TimedOut => f.write_str("the push service did not answer in time"),
            NotPushed::Unreachable => f.write_str("the push service could not be reached"),
        }
    }
}

/// The largest sealed notification, in bytes before base64: what fits in one push with room for the rest.
pub const PUSH_MOST: usize = 2400;

#[cfg(test)]
mod tests {
    use super::*;

    /// Each service by the name on the wire; one a newer phone names is read as one this build does not know,
    /// never as a request that is not one, so an older tower keeps the rest of what the phone sent.
    #[test]
    fn a_push_service_is_read_by_its_name_and_one_unknown_is_kept_as_unknown() {
        for (service, name) in [(PushService::Apns, "apns"), (PushService::Fcm, "fcm"), (PushService::Hms, "hms")] {
            assert_eq!(serde_json::to_string(&service).unwrap(), format!("\"{name}\""));
            assert_eq!(serde_json::from_str::<PushService>(&format!("\"{name}\"")).unwrap(), service);
        }
        assert_eq!(serde_json::from_str::<PushService>("\"pigeon\"").unwrap(), PushService::Unknown);
        let target: crate::radio::PushTarget = serde_json::from_str(r#"{"provider":"pigeon","token":"ab12"}"#).unwrap();
        assert_eq!(target.provider, PushService::Unknown);
    }
}

