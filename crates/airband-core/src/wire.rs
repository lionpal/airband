//! How a route of a tower goes on the wire, the same for every protocol that meets there: the radio's
//! ([`crate::radio::wire::at`]) and the agent protocol's ([`crate::agent::at`]). Each route is one [`Endpoint`]:
//! its method, its path, and the types of its query, body and answer. A 200 carries the endpoint's answer and
//! nothing else; a refusal is a 4xx carrying a [`Refusal`]; a 200 never carries an error. "Nothing to say
//! back" is [`Done`].
//!
//! What is here is shared by both protocols, and a change to it changes both: it is versioned with both
//! (`airband.radio/N` and `airband.agent/N`), and the tests here hold its shape to what each version reads.

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

/// The methods the routes use.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum Method {
    Get,
    Post,
    Put,
    Delete,
}

impl Method {
    pub fn as_str(self) -> &'static str {
        match self {
            Method::Get => "GET",
            Method::Post => "POST",
            Method::Put => "PUT",
            Method::Delete => "DELETE",
        }
    }

    /// Whether a request of this method carries its endpoint's body: every one but a question. A `PUT` takes one
    /// as a `POST` does (`PUT settings`), and one sent without it is refused as no JSON at all. A `DELETE` names
    /// what it takes away in its path and sends nothing.
    pub fn sends_body(self) -> bool {
        matches!(self, Method::Post | Method::Put)
    }
}

impl std::fmt::Display for Method {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// One route of a tower.
pub trait Endpoint {
    const METHOD: Method;
    /// The whole path. `{id}` stands for the one part that names something (see [`path_of`]).
    const PATH: &'static str;
    /// What goes in the address after `?`; [`Nothing`] when nothing does.
    type Query: Serialize + DeserializeOwned + Default;
    /// What is sent; [`Nothing`] when nothing is.
    type Body: Serialize + DeserializeOwned;
    /// What a 200 carries.
    type Answer: Serialize + DeserializeOwned;
}

/// Why a tower would not do what was asked: what a 4xx carries.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "refusal", rename_all = "snake_case")]
pub enum Refusal {
    /// It could not be done, and why, in words for him.
    Told { reason: String },
    /// The request itself was wrong: a query value that is not a number, a body that is not the endpoint's.
    BadAsk { reason: String },
    /// The radio speaks a version of the protocol this tower does not read. `speaks` is the version this tower
    /// writes (`<name>/<number>`), the one field a radio of version 8 reads. `reads` is every version it reads and
    /// answers in, and `older` which side is to be updated when the radio said none of them: both left out by a
    /// tower older than version 9, and ignored by a radio of version 8. A radio that reads one of `reads` speaks
    /// the newest of them from then on ([`crate::radio::wire::OtherVersion::agree`]).
    OtherVersion {
        speaks: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reads: Option<crate::schema::Range>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        older: Option<crate::schema::Older>,
    },
    /// Not now, for the reason given, in words for him: it may work later and is not a no; the same request is sent again in a moment.
    NotNow { reason: String },
    /// Too big to pass through the relay.
    TooBig,
    /// What it names is not there (any more).
    Gone,
    /// Only a radio may ask this, or only the tower's own reporters; or it was asked at an address that serves
    /// only a paired radio's sealed requests (every address of the tower's but the computer's own). `reason` says
    /// which, in words for him: a refusal he cannot do anything about is no help without them. Empty from a tower
    /// older than the words, which sent this with nothing beside its tag (and a radio of then reads it the same,
    /// passing over the words).
    NotAllowed {
        #[serde(default)]
        reason: String,
    },
    /// The token opens nothing on this computer: the pairing is wrong or was undone, and the phone must be paired
    /// again. Not the same as a route this phone may not use.
    NotPaired,
}

impl Refusal {
    pub fn told(reason: impl Into<String>) -> Self {
        Refusal::Told { reason: reason.into() }
    }
    /// Not allowed, and why.
    pub fn not_allowed(reason: impl Into<String>) -> Self {
        Refusal::NotAllowed { reason: reason.into() }
    }
    /// The status it is sent with. A reader goes by the body's tag, never by the status.
    pub fn status(&self) -> u16 {
        match self {
            Refusal::Told { .. } => 409,
            Refusal::BadAsk { .. } => 400,
            Refusal::OtherVersion { .. } => 426,
            Refusal::NotNow { .. } => 503,
            Refusal::TooBig => 413,
            Refusal::Gone => 404,
            Refusal::NotAllowed { .. } => 403,
            Refusal::NotPaired => 401,
        }
    }
    /// What to tell him, when the tower gave words for it.
    pub fn reason(&self) -> Option<&str> {
        match self {
            Refusal::Told { reason } | Refusal::BadAsk { reason } | Refusal::NotNow { reason } => Some(reason),
            Refusal::NotAllowed { reason } if !reason.is_empty() => Some(reason),
            _ => None,
        }
    }
}

/// Where one task on an agent's list stands. Said by an agent (`airband.agent`) and passed on to a radio
/// (`airband.radio`'s roster): a change here is a change to both.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskStatus {
    Active,
    Done,
    /// Also what a status a later build knows and this one does not reads as: not done.
    #[serde(other)]
    Todo,
}

/// One task on an agent's list: its tool's id for it, what it is called, and where it stands.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Task {
    pub id: String,
    pub title: String,
    pub status: TaskStatus,
}

impl std::fmt::Debug for Task {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Task").field("id", &self.id).field("title", &crate::redact::Withheld(&self.title)).field("status", &self.status).finish()
    }
}

/// What a route that takes no query or no body is given: an empty object.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Nothing {}

/// The answer of a route that has nothing to say back but that it was done.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Done {}

/// Routes, one type each, and [`ALL`](crate::radio::wire::at::ALL) of them with their names, methods and
/// paths: what a protocol's `at` is made of.
macro_rules! endpoints {
    ($($(#[$doc:meta])* $name:ident: $method:ident $path:literal, $q:ty, $b:ty => $a:ty;)*) => {
        $(
            $(#[$doc])*
            #[derive(Debug, Clone, Copy)]
            pub struct $name;
            impl $crate::wire::Endpoint for $name {
                const METHOD: $crate::wire::Method = $crate::wire::Method::$method;
                const PATH: &'static str = $path;
                type Query = $q;
                type Body = $b;
                type Answer = $a;
            }
        )*
        /// Every route: its name, method and path.
        pub const ALL: &[(&str, $crate::wire::Method, &str)] = &[$((stringify!($name), $crate::wire::Method::$method, $path),)*];
    };
}
pub(crate) use endpoints;

/// An endpoint's path with the thing it names put in place of `{id}`.
pub fn path_of<E: Endpoint>(id: &str) -> String {
    crate::template::filled(E::PATH, &[("id", &crate::encode::address_part(id))])
}

/// An endpoint's whole address: its path (with `id` in place of `{id}`) and its query.
pub fn address<E: Endpoint>(id: Option<&str>, query: &E::Query) -> String {
    let path = id.map_or_else(|| E::PATH.to_string(), path_of::<E>);
    let q = query_of(query);
    if q.is_empty() { path } else { format!("{path}?{q}") }
}

/// A query type written as the part of an address after `?`: each field that has a value, in order. A field
/// with none is left out, so the reader takes its default. A query type is a struct of plain fields; one that
/// does not write as an object is a mistake in this build.
pub fn query_of<Q: Serialize>(query: &Q) -> String {
    let serde_json::Value::Object(fields) = serde_json::to_value(query).expect("a query writes") else { panic!("a query writes as an object of its fields") };
    fields
        .into_iter()
        .filter_map(|(k, v)| {
            let v = match v {
                serde_json::Value::Null => return None,
                serde_json::Value::String(s) => s,
                serde_json::Value::Bool(false) => return None,
                other => other.to_string(),
            };
            Some(format!("{}={}", crate::encode::address_part(&k), crate::encode::address_part(&v)))
        })
        .collect::<Vec<_>>()
        .join("&")
}

#[cfg(test)]
mod tests;
