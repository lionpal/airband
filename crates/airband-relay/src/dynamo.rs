//! Amazon DynamoDB, spoken to directly: JSON over HTTPS, each request signed (AWS Signature Version 4) with
//! what the relay already has for Apple's push service (`ring`, and its one HTTP client, `web`). No AWS SDK: this
//! is the whole of it. One client is made, for the relay's region, and shared by everything that reaches AWS
//! (the store, and the admin page's secrets).
//!
//! Who the relay is comes from the machine it runs on: on EC2, the instance's role, asked of the metadata
//! service (IMDSv2) and asked again every quarter of an hour. Nothing is read from a credentials file. For a
//! test on a developer's machine the three standard variables are taken if they are set
//! (AWS_ACCESS_KEY_ID, AWS_SECRET_ACCESS_KEY, AWS_SESSION_TOKEN).
#![expect(clippy::disallowed_macros, reason = "DynamoDB's own item shapes")]
use crate::web::{Ask, Unsent, Web};
use ring::{digest, hmac};
use serde_json::{Value, json};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// How long one request to AWS has, how long it has to connect, and how long an idle connection is kept for the
/// next.
const CALL_WITHIN: Duration = Duration::from_secs(10);
const CONNECT_WITHIN: Duration = Duration::from_secs(4);
const IDLE_KEPT: Duration = Duration::from_secs(50);
/// Credentials once had are used for this long before they are asked for again.
const CREDS_KEPT: Duration = Duration::from_secs(900);
/// How long the instance's metadata service, on the machine itself, has to answer.
const METADATA_WITHIN: Duration = Duration::from_secs(2);
/// How many times one operation is tried. Before each try after the first it waits twice as long as before,
/// from twice `FIRST_WAIT_MS`, and up to `APART_MS` more for each try so far, so two requests that collided do
/// not try again together.
const TRIES: u32 = 6;
const FIRST_WAIT_MS: u64 = 40;
const APART_MS: u64 = 97;

/// The DynamoDB operations the relay sends, each with the permissions it needs, in one place: the enum the
/// relay sends by ([`Dynamo::call`] takes nothing else) is made from this table. The list its role is given is
/// written in `infra/relay-dynamodb.json`, which the stack reads (`infra/cdk.mjs`), and a test holds that file to
/// this table.
macro_rules! operations {
    ($($op:ident => [$($needs:literal),+];)+) => {
        /// One DynamoDB operation the relay sends: the only ones it may.
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub(crate) enum Op {
            $($op,)+
        }

        impl Op {
            /// Every one of them.
            #[cfg(test)]
            pub(crate) const ALL: &[Op] = &[$(Op::$op,)+];

            /// Its name in DynamoDB's API.
            fn name(self) -> &'static str {
                match self {
                    $(Op::$op => stringify!($op),)+
                }
            }

            /// The permissions it needs.
            #[cfg(test)]
            pub(crate) fn needs(self) -> &'static [&'static str] {
                match self {
                    $(Op::$op => &[$($needs),+],)+
                }
            }
        }
    };
}

operations! {
    GetItem => ["dynamodb:GetItem"];
    PutItem => ["dynamodb:PutItem"];
    UpdateItem => ["dynamodb:UpdateItem"];
    DeleteItem => ["dynamodb:DeleteItem"];
    Query => ["dynamodb:Query"];
    Scan => ["dynamodb:Scan"];
    // a transaction is checked against each of its parts' own permissions, not one of its own; the relay's
    // transactions put, update, delete and check a condition
    TransactWriteItems => ["dynamodb:PutItem", "dynamodb:UpdateItem", "dynamodb:DeleteItem", "dynamodb:ConditionCheckItem"];
}

pub(crate) struct Dynamo {
    region: String,
    http: Web,
    creds: tokio::sync::Mutex<Option<(Creds, Instant)>>,
}

#[derive(Clone)]
struct Creds {
    key: String,
    secret: String,
    token: Option<String>,
}

/// Why a request failed: what the service said, by its own name for it, and its own words for the log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Failed {
    pub(crate) kind: Kind,
    pub(crate) message: String,
    /// For a transaction that was cancelled: what became of each of its parts, in the order they were sent
    /// ([`Transaction::refused`] reads them back by the parts' names).
    pub(crate) reasons: Vec<Reason>,
}

/// What went wrong, as AWS names it in its answer (`__type`), read into the kinds the relay acts on. Any other is
/// kept by the name AWS gave it, for the log, and acted on by none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Kind {
    /// A condition written into the request did not hold. For these requests that is an answer, not a fault.
    ConditionalCheckFailed,
    /// A transaction was cancelled: why, for each part, is in [`Failed::reasons`].
    TransactionCanceled,
    /// Asked too fast, or two transactions touched one item at once: tried again.
    Busy(String),
    /// The keys the request was signed with are no longer good: asked for again.
    KeysReplaced(String),
    /// There is no such thing (a secret by that name, a table).
    ResourceNotFound,
    /// The secret has no text value.
    #[cfg(feature = "admin")]
    NoSecretString,
    /// The machine's keys could not be had: why.
    NoCredentials(String),
    /// It never got there, or its answer did not.
    Unsent(Unsent),
    /// It answered with this status and no name for what went wrong, or with an answer that could not be read.
    Unnamed { status: u16 },
    /// Any other, by its name.
    Other(String),
}

impl Kind {
    /// The kind AWS's name for it says (`__type`, with or without the namespace before `#`).
    fn named(name: &str) -> Kind {
        let name = name.rsplit('#').next().unwrap_or(name);
        match name {
            "ConditionalCheckFailedException" => Kind::ConditionalCheckFailed,
            "TransactionCanceledException" => Kind::TransactionCanceled,
            "ProvisionedThroughputExceededException" | "ThrottlingException" | "RequestLimitExceeded" | "TransactionConflictException" | "TransactionInProgressException" => Kind::Busy(name.to_string()),
            "ExpiredTokenException" | "UnrecognizedClientException" => Kind::KeysReplaced(name.to_string()),
            "ResourceNotFoundException" => Kind::ResourceNotFound,
            other => Kind::Other(other.to_string()),
        }
    }
}

impl std::fmt::Display for Kind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Kind::ConditionalCheckFailed => f.write_str("ConditionalCheckFailedException"),
            Kind::TransactionCanceled => f.write_str("TransactionCanceledException"),
            Kind::Busy(name) | Kind::KeysReplaced(name) | Kind::Other(name) => f.write_str(name),
            Kind::ResourceNotFound => f.write_str("ResourceNotFoundException"),
            #[cfg(feature = "admin")]
            Kind::NoSecretString => f.write_str("the secret has no text value"),
            Kind::NoCredentials(why) => write!(f, "this machine's role could not be read from the metadata service: {why}"),
            Kind::Unsent(why) => write!(f, "{why}"),
            Kind::Unnamed { status } => write!(f, "status {status} with no reason that could be read"),
        }
    }
}

/// What became of one part of a cancelled transaction (`CancellationReasons[].Code`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Reason {
    /// It would have gone through.
    Fine,
    /// Its condition did not hold.
    ConditionalCheckFailed,
    /// Another transaction touched it, or it was asked too fast: tried again.
    Busy,
    /// Any other, by its name.
    Other(String),
}

impl Reason {
    fn named(code: Option<&str>) -> Reason {
        match code {
            None | Some("None") => Reason::Fine,
            Some("ConditionalCheckFailed") => Reason::ConditionalCheckFailed,
            Some("TransactionConflict" | "ThrottlingError") => Reason::Busy,
            Some(other) => Reason::Other(other.to_string()),
        }
    }
}

impl Failed {
    fn of(kind: Kind) -> Failed {
        Failed { kind, message: String::new(), reasons: Vec::new() }
    }
    /// A condition written into the request did not hold. For these requests that is an answer, not a fault.
    pub(crate) fn condition(&self) -> bool {
        self.kind == Kind::ConditionalCheckFailed
    }
    /// Is it worth asking again: the service was busy, could not be reached, or two transactions met?
    fn busy(&self, status: u16) -> bool {
        status >= 500 || matches!(self.kind, Kind::Busy(_) | Kind::Unsent(_)) || self.reasons.contains(&Reason::Busy)
    }
    /// What the service answered with this status and body.
    fn read(status: u16, answer: &[u8]) -> Failed {
        #[derive(serde::Deserialize)]
        struct Answer {
            #[serde(rename = "__type")]
            kind: Option<String>,
            #[serde(alias = "Message")]
            message: Option<String>,
            #[serde(rename = "CancellationReasons", default)]
            reasons: Vec<Cancelled>,
        }
        #[derive(serde::Deserialize)]
        struct Cancelled {
            #[serde(rename = "Code")]
            code: Option<String>,
        }
        match serde_json::from_slice::<Answer>(answer) {
            Ok(Answer { kind: Some(kind), message, reasons }) => Failed { kind: Kind::named(&kind), message: message.unwrap_or_default(), reasons: reasons.iter().map(|r| Reason::named(r.code.as_deref())).collect() },
            _ => Failed::of(Kind::Unnamed { status }),
        }
    }
}

impl std::fmt::Display for Failed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "DynamoDB: {} {}", self.kind, self.message)
    }
}

/// A transaction (`TransactWriteItems`) whose parts each have a name of the caller's own (`P`), kept in the order
/// they are sent: which part's condition did not hold is read back by that name, never by a part's place.
pub(crate) struct Transaction<P> {
    parts: Vec<(P, Value)>,
}

impl<P: Copy + PartialEq> Transaction<P> {
    pub(crate) fn new() -> Transaction<P> {
        Transaction { parts: Vec::new() }
    }
    /// One more part: `item` is one `TransactItems` entry (`{"Put": …}`, `{"Update": …}` and so on).
    pub(crate) fn part(mut self, name: P, item: Value) -> Transaction<P> {
        self.parts.push((name, item));
        self
    }
    fn body(&self) -> Value {
        json!({ "TransactItems": self.parts.iter().map(|(_, item)| item.clone()).collect::<Vec<_>>() })
    }
    /// Was the transaction cancelled because the condition of the part named `name` did not hold?
    pub(crate) fn refused(&self, failed: &Failed, name: P) -> bool {
        failed.kind == Kind::TransactionCanceled && self.parts.iter().zip(&failed.reasons).any(|((part, _), reason)| *part == name && *reason == Reason::ConditionalCheckFailed)
    }
}

use super::var;
use airband_core::encode::hex;
fn sha256(data: &[u8]) -> String {
    hex(digest::digest(&digest::SHA256, data).as_ref())
}
fn mac(key: &[u8], data: &[u8]) -> Vec<u8> {
    hmac::sign(&hmac::Key::new(hmac::HMAC_SHA256, key), data).as_ref().to_vec()
}

/// The key a day's requests to one service in one region are signed with.
fn signing_key(secret: &str, date: &str, region: &str, service: &str) -> Vec<u8> {
    let day = mac(format!("AWS4{secret}").as_bytes(), date.as_bytes());
    mac(&mac(&mac(&day, region.as_bytes()), service.as_bytes()), b"aws4_request")
}

/// An AWS service the relay signs requests to: its name in the signature and the JSON its API speaks.
#[derive(Clone, Copy)]
struct Service {
    name: &'static str,
    content_type: &'static str,
}
const DYNAMODB: Service = Service { name: "dynamodb", content_type: "application/x-amz-json-1.0" };
#[cfg(feature = "admin")]
const SECRETS: Service = Service { name: "secretsmanager", content_type: "application/x-amz-json-1.1" };

/// The headers that sign one request: `authorization` and those it covers besides `host`.
fn signed(creds: &Creds, service: Service, region: &str, host: &str, target: &str, body: &[u8], secs: u64) -> Vec<(&'static str, String)> {
    let when = airband_core::clock::compact(secs);
    let date = &when[..8];
    let mut headers = vec![("content-type", service.content_type.to_string()), ("host", host.to_string()), ("x-amz-date", when.clone())];
    if let Some(token) = &creds.token {
        headers.push(("x-amz-security-token", token.clone()));
    }
    headers.push(("x-amz-target", target.to_string()));
    let names = headers.iter().map(|(n, _)| *n).collect::<Vec<_>>().join(";");
    let listed: String = headers.iter().map(|(n, v)| format!("{n}:{v}\n")).collect();
    let request = format!("POST\n/\n\n{listed}\n{names}\n{}", sha256(body));
    let scope = format!("{date}/{region}/{}/aws4_request", service.name);
    let to_sign = format!("AWS4-HMAC-SHA256\n{when}\n{scope}\n{}", sha256(request.as_bytes()));
    let signature = hex(&mac(&signing_key(&creds.secret, date, region, service.name), to_sign.as_bytes()));
    headers.push(("authorization", format!("AWS4-HMAC-SHA256 Credential={}/{scope}, SignedHeaders={names}, Signature={signature}", creds.key)));
    headers.retain(|(n, _)| *n != "host");
    headers
}

/// The region the relay's AWS services are in, as the environment says: `AWS_REGION`, or `AWS_DEFAULT_REGION`.
/// The one place it is read.
pub(crate) fn region_from_env() -> Option<String> {
    var("AWS_REGION").or_else(|| var("AWS_DEFAULT_REGION"))
}

impl Dynamo {
    pub(crate) fn new(region: String) -> Dynamo {
        Dynamo { region, http: Web::new(CALL_WITHIN, CONNECT_WITHIN, IDLE_KEPT), creds: tokio::sync::Mutex::new(None) }
    }
    pub(crate) fn region(&self) -> &str {
        &self.region
    }

    async fn creds(&self) -> Result<Creds, Failed> {
        let mut have = self.creds.lock().await;
        if let Some((creds, _)) = have.as_ref().filter(|(_, when)| when.elapsed() < CREDS_KEPT) {
            return Ok(creds.clone());
        }
        let fresh = match (var("AWS_ACCESS_KEY_ID"), var("AWS_SECRET_ACCESS_KEY")) {
            (Some(key), Some(secret)) => Creds { key, secret, token: var("AWS_SESSION_TOKEN") },
            _ => self.instance_creds().await.map_err(|why| Failed::of(Kind::NoCredentials(why)))?,
        };
        *have = Some((fresh.clone(), Instant::now()));
        Ok(fresh)
    }

    /// The instance's role, from the metadata service (IMDSv2: a session token first, then the role's keys).
    async fn instance_creds(&self) -> Result<Creds, String> {
        const AT: &str = "http://169.254.169.254/latest";
        let text = |ask: Ask| async move {
            let answer = self.http.send(ask.within(METADATA_WITHIN)).await.map_err(|e| e.to_string())?;
            if !(200..300).contains(&answer.status) {
                return Err(format!("status {}", answer.status));
            }
            String::from_utf8(answer.body).map_err(|_| "an answer that is not text".to_string())
        };
        let session = text(Ask::put(format!("{AT}/api/token")).header("x-aws-ec2-metadata-token-ttl-seconds", "300")).await?;
        let roles = text(Ask::get(format!("{AT}/meta-data/iam/security-credentials/")).header("x-aws-ec2-metadata-token", &session)).await?;
        let role = roles.lines().next().map(str::trim).filter(|r| !r.is_empty()).ok_or("the machine has no role")?.to_string();
        let keys = text(Ask::get(format!("{AT}/meta-data/iam/security-credentials/{role}")).header("x-aws-ec2-metadata-token", &session)).await?;
        let keys: Value = serde_json::from_str(&keys).map_err(|e| e.to_string())?;
        let field = |name: &str| keys[name].as_str().map(str::to_string).ok_or(format!("no {name}"));
        Ok(Creds { key: field("AccessKeyId")?, secret: field("SecretAccessKey")?, token: Some(field("Token")?) })
    }

    /// Every item a `Scan` or a `Query` finds, page after page. For a reader that stops at the first it can use,
    /// [`Pages`].
    pub(crate) async fn all(&self, operation: Op, ask: Value) -> Result<Vec<Value>, Failed> {
        let (mut all, mut pages) = (Vec::new(), Pages::new(operation, ask));
        while let Some(items) = pages.next(self).await? {
            all.extend(items);
        }
        Ok(all)
    }

    /// One DynamoDB operation, such as `PutItem`. Tried again a few times when the service is busy, cannot be
    /// reached, or two transactions touched the same item at once; a refusal that trying again cannot change
    /// comes back at once.
    pub(crate) async fn call(&self, operation: Op, body: Value) -> Result<Value, Failed> {
        let host = format!("dynamodb.{}.amazonaws.com", self.region);
        let bytes = serde_json::to_vec(&body).expect("JSON can be written");
        let mut last = Failed::of(Kind::Unsent(Unsent::TimedOut));
        for attempt in 0..TRIES {
            if attempt > 0 {
                // a little longer each time, and never the same wait as another request that collided with this one
                let apart = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.subsec_nanos() as u64 % APART_MS).unwrap_or(0);
                tokio::time::sleep(Duration::from_millis((FIRST_WAIT_MS << attempt) + apart * attempt as u64)).await;
            }
            let creds = self.creds().await?;
            let secs = airband_core::clock::now_secs();
            let mut ask = Ask::post(format!("https://{host}/")).body(bytes.clone());
            for (name, value) in signed(&creds, DYNAMODB, &self.region, &host, &format!("DynamoDB_20120810.{}", operation.name()), &bytes, secs) {
                ask = ask.header(name, value);
            }
            let answer = match self.http.send(ask).await {
                Ok(answer) => answer,
                Err(e) => {
                    last = Failed::of(Kind::Unsent(e));
                    continue;
                }
            };
            if answer.status == 200 {
                return serde_json::from_slice(&answer.body).map_err(|_| Failed::of(Kind::Unnamed { status: 200 }));
            }
            let failed = Failed::read(answer.status, &answer.body);
            // the keys were replaced under us: ask for them again
            if matches!(failed.kind, Kind::KeysReplaced(_)) {
                *self.creds.lock().await = None;
            } else if !failed.busy(answer.status) {
                return Err(failed);
            }
            last = failed;
        }
        Err(last)
    }
}

impl Dynamo {
    /// Run a transaction (`TransactWriteItems`): all of its parts, or none.
    pub(crate) async fn transact<P: Copy + PartialEq>(&self, tx: &Transaction<P>) -> Result<(), Failed> {
        self.call(Op::TransactWriteItems, tx.body()).await.map(|_| ())
    }
}

#[cfg(feature = "admin")]
/// What Secrets Manager said when asked for a secret's value, read from its answer.
fn secret_from(status: u16, answer: &[u8]) -> Result<Option<String>, Failed> {
    #[derive(serde::Deserialize)]
    struct Answer {
        #[serde(rename = "SecretString")]
        secret: Option<String>,
    }
    if status != 200 {
        let failed = Failed::read(status, answer);
        // there is no secret by that name (or it was deleted): an answer, not a fault
        return if failed.kind == Kind::ResourceNotFound { Ok(None) } else { Err(failed) };
    }
    match serde_json::from_slice::<Answer>(answer) {
        Ok(Answer { secret: Some(secret) }) => Ok(Some(secret)),
        Ok(Answer { secret: None }) => Err(Failed::of(Kind::NoSecretString)),
        Err(_) => Err(Failed::of(Kind::Unnamed { status })),
    }
}

#[cfg(feature = "admin")]
impl Dynamo {
    /// The text of one secret in AWS Secrets Manager, in this client's region, with the same keys the tables are
    /// reached with. Nothing when there is no secret by that name. Asked once; the caller asks again later.
    pub(crate) async fn secret(&self, id: &str) -> Result<Option<String>, Failed> {
        #[derive(serde::Serialize)]
        struct Ask<'a> {
            #[serde(rename = "SecretId")]
            id: &'a str,
        }
        let host = format!("secretsmanager.{}.amazonaws.com", self.region);
        let bytes = serde_json::to_vec(&Ask { id }).expect("JSON can be written");
        let creds = self.creds().await?;
        let mut ask = crate::web::Ask::post(format!("https://{host}/")).body(bytes.clone());
        for (name, value) in signed(&creds, SECRETS, &self.region, &host, "secretsmanager.GetSecretValue", &bytes, airband_core::clock::now_secs()) {
            ask = ask.header(name, value);
        }
        let answer = self.http.send(ask).await.map_err(|e| Failed::of(Kind::Unsent(e)))?;
        let read = secret_from(answer.status, &answer.body);
        // the keys were replaced under us: ask for them again next time
        if let Err(Failed { kind: Kind::KeysReplaced(_), .. }) = &read {
            *self.creds.lock().await = None;
        }
        read
    }
}

/// A `Scan` or a `Query` read a page at a time: the one way the relay pages through DynamoDB.
pub(crate) struct Pages {
    operation: Op,
    ask: Value,
    /// Where the next page starts; nothing once the last has been read.
    from: Option<Option<Value>>,
}

impl Pages {
    pub(crate) fn new(operation: Op, ask: Value) -> Pages {
        Pages { operation, ask, from: Some(None) }
    }
    /// The next page's items; nothing once every page has been read.
    pub(crate) async fn next(&mut self, db: &Dynamo) -> Result<Option<Vec<Value>>, Failed> {
        let Some(from) = self.from.take() else { return Ok(None) };
        let mut ask = self.ask.clone();
        if let Some(from) = from {
            ask["ExclusiveStartKey"] = from;
        }
        let mut page = db.call(self.operation, ask).await?;
        self.from = page.get("LastEvaluatedKey").filter(|k| k.is_object()).cloned().map(Some);
        Ok(Some(match page["Items"].take() {
            Value::Array(items) => items,
            _ => Vec::new(),
        }))
    }
}

/// A text value, a number and bytes, as DynamoDB writes them.
pub(crate) fn s(text: &str) -> Value {
    json!({ "S": text })
}
pub(crate) fn n(number: u64) -> Value {
    json!({ "N": number.to_string() })
}
pub(crate) fn b(bytes: &[u8]) -> Value {
    json!({ "B": airband_core::encode::base64(bytes) })
}
pub(crate) fn text(item: &Value, name: &str) -> Option<String> {
    item[name]["S"].as_str().map(str::to_string)
}
pub(crate) fn number(item: &Value, name: &str) -> Option<u64> {
    item[name]["N"].as_str().and_then(|n| n.parse().ok())
}
pub(crate) fn bytes(item: &Value, name: &str) -> Option<Vec<u8>> {
    item[name]["B"].as_str().and_then(airband_core::encode::unbase64)
}

#[cfg(test)]
mod tests {

    #[test]
    fn that_role_is_given_every_permission_the_relay_asks_for() {
        let given: serde_json::Value = serde_json::from_str(include_str!("../../../infra/relay-dynamodb.json")).unwrap();
        let given: Vec<&str> = given["actions"].as_array().unwrap().iter().map(|a| a.as_str().unwrap()).collect();
        let mut needed: Vec<&str> = Op::ALL.iter().flat_map(|o| o.needs().iter().copied()).collect();
        needed.sort();
        needed.dedup();
        let mut sorted = given.clone();
        sorted.sort();
        // exactly what is needed: a permission too few refuses the relay, one too many is more than it should have
        assert_eq!(sorted, needed);
        assert!(needed.contains(&"dynamodb:ConditionCheckItem"));
        // and each is sent under the name DynamoDB knows it by
        assert_eq!(Op::TransactWriteItems.name(), "TransactWriteItems");
        assert_eq!(Op::ALL.len(), 7);
    }
    #[test]
    fn the_stack_gives_the_role_what_that_file_lists() {
        // the list is real only if the stack reads it: infra/cdk.mjs gives the role its actions from the file
        let stack = include_str!("../../../infra/cdk.mjs");
        assert!(stack.contains("actions: JSON.parse(readFileSync(join(HERE, 'relay-dynamodb.json'), 'utf8')).actions"), "the stack no longer reads infra/relay-dynamodb.json");
        assert!(!stack.contains("'dynamodb:"), "the stack names a DynamoDB permission of its own");
    }
    use super::*;

    #[cfg(feature = "admin")]
    #[test]
    fn a_secret_is_its_text_and_one_that_is_not_there_is_nothing() {
        assert_eq!(secret_from(200, br#"{"Name":"x","SecretString":"{\"a\":1}"}"#).unwrap(), Some("{\"a\":1}".into()));
        assert_eq!(secret_from(400, br#"{"__type":"ResourceNotFoundException","Message":"Secrets Manager can't find the specified secret."}"#).unwrap(), None);
        let refused = secret_from(400, br#"{"__type":"AccessDeniedException","Message":"no"}"#).unwrap_err();
        assert_eq!(refused.kind, Kind::Other("AccessDeniedException".into()));
        assert_eq!(secret_from(200, br#"{"SecretBinary":"AAAA"}"#).unwrap_err().kind, Kind::NoSecretString);
        assert_eq!(secret_from(502, b"<html>").unwrap_err().kind, Kind::Unnamed { status: 502 });
    }

    #[test]
    fn what_dynamodb_says_is_read_into_kinds_and_a_transactions_parts_are_read_back_by_name() {
        let cancelled = Failed::read(400, br#"{"__type":"com.amazonaws.dynamodb.v20120810#TransactionCanceledException","message":"cancelled","CancellationReasons":[{"Code":"None"},{"Code":"ConditionalCheckFailed","Message":"x"},{"Code":"None"}]}"#);
        assert_eq!((cancelled.kind.clone(), cancelled.reasons.clone()), (Kind::TransactionCanceled, vec![Reason::Fine, Reason::ConditionalCheckFailed, Reason::Fine]));
        #[derive(Clone, Copy, PartialEq, Debug)]
        enum Part {
            First,
            Second,
            Third,
        }
        let tx = Transaction::new().part(Part::First, json!({})).part(Part::Second, json!({})).part(Part::Third, json!({}));
        assert!(tx.refused(&cancelled, Part::Second));
        assert!(!tx.refused(&cancelled, Part::First) && !tx.refused(&cancelled, Part::Third));
        // a condition that did not hold outside a transaction is no part's
        assert!(!tx.refused(&Failed::read(400, br#"{"__type":"ConditionalCheckFailedException"}"#), Part::First));
        // busy is tried again; a conflict inside a transaction is too
        assert!(Failed::read(400, br#"{"__type":"ThrottlingException"}"#).busy(400));
        assert!(Failed::read(400, br#"{"__type":"TransactionCanceledException","CancellationReasons":[{"Code":"TransactionConflict"}]}"#).busy(400));
        assert!(!cancelled.busy(400));
        // keys replaced, and an answer that cannot be read, are each said as such
        assert!(matches!(Failed::read(400, br#"{"__type":"ExpiredTokenException"}"#).kind, Kind::KeysReplaced(_)));
        assert_eq!(Failed::read(500, b"").kind, Kind::Unnamed { status: 500 });
    }
    #[cfg(feature = "admin")]
    #[test]
    fn a_secrets_request_is_signed_for_that_service() {
        let creds = Creds { key: "AKIDEXAMPLE".into(), secret: "secret".into(), token: None };
        let headers = signed(&creds, SECRETS, "us-east-2", "secretsmanager.us-east-2.amazonaws.com", "secretsmanager.GetSecretValue", b"{}", 1_440_938_160);
        assert!(headers.iter().any(|(n, v)| *n == "content-type" && v == "application/x-amz-json-1.1"));
        assert!(headers.iter().find(|(n, _)| *n == "authorization").unwrap().1.contains("/20150830/us-east-2/secretsmanager/aws4_request"));
    }

    #[test]
    fn the_signing_key_is_the_one_amazon_publishes_for_its_example() {
        // from "Examples of how to derive a signing key for Signature Version 4" in the AWS documentation
        let key = signing_key("wJalrXUtnFEMI/K7MDENG+bPxRfiCYEXAMPLEKEY", "20120215", "us-east-1", "iam");
        assert_eq!(hex(&key), "f4780e2d9f65fa895f9c67b32ce1baf0b0d8a43505a000a1a9e090d414db404d");
    }
    #[test]
    fn a_request_is_signed_over_its_headers_and_body_and_the_session_token_when_there_is_one() {
        let creds = Creds { key: "AKIDEXAMPLE".into(), secret: "secret".into(), token: None };
        let plain = signed(&creds, DYNAMODB, "us-east-2", "dynamodb.us-east-2.amazonaws.com", "DynamoDB_20120810.GetItem", b"{}", 1_440_938_160);
        let auth = &plain.iter().find(|(n, _)| *n == "authorization").unwrap().1;
        assert!(auth.starts_with("AWS4-HMAC-SHA256 Credential=AKIDEXAMPLE/20150830/us-east-2/dynamodb/aws4_request, SignedHeaders=content-type;host;x-amz-date;x-amz-target, Signature="));
        let other = signed(&creds, DYNAMODB, "us-east-2", "dynamodb.us-east-2.amazonaws.com", "DynamoDB_20120810.GetItem", b"{ }", 1_440_938_160);
        assert_ne!(auth, &other.iter().find(|(n, _)| *n == "authorization").unwrap().1);
        let with = signed(&Creds { token: Some("session".into()), ..creds }, DYNAMODB, "us-east-2", "dynamodb.us-east-2.amazonaws.com", "DynamoDB_20120810.GetItem", b"{}", 1_440_938_160);
        assert!(with.iter().any(|(n, v)| *n == "x-amz-security-token" && v == "session"));
        assert!(with.iter().find(|(n, _)| *n == "authorization").unwrap().1.contains("SignedHeaders=content-type;host;x-amz-date;x-amz-security-token;x-amz-target,"));
    }
}
