//! The relay's one way out to the network: HTTPS to Apple (its push service, App Store Connect) and to AWS
//! (DynamoDB, Secrets Manager, the server's own metadata). Everything a caller holds is this module's own
//! ([`Web`], [`Ask`], [`Answer`], [`Unsent`]); the library underneath is named nowhere else in the relay, and
//! clippy.toml refuses it everywhere but here.
//!
//! Not `airband_io::http`, which the rest of airband goes through: that one is a blocking HTTP/1.1 client, and
//! Apple's push service takes HTTP/2 only. The relay also waits on these from async code, many at once.
#![expect(clippy::disallowed_types, reason = "the one place the relay's HTTP library is called")]
use std::time::Duration;

/// A client, with how long it waits. Made once for each service it talks to, and kept: it holds its
/// connections open for the next request.
pub(crate) struct Web {
    client: reqwest::Client,
}

/// Why a request came to nothing: never an HTTP status, which is an answer ([`Answer::status`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Unsent {
    /// It took longer than the client waits.
    TimedOut,
    /// It never got there, or its answer did not get back: the library's words, for the log, never the address.
    Unreachable(String),
}

impl std::fmt::Display for Unsent {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Unsent::TimedOut => f.write_str("it did not answer in time"),
            Unsent::Unreachable(why) => write!(f, "it could not be reached ({why})"),
        }
    }
}

impl Unsent {
    fn of(e: reqwest::Error) -> Unsent {
        if e.is_timeout() { Unsent::TimedOut } else { Unsent::Unreachable(e.without_url().to_string()) }
    }
}

/// A service's answer, read whole: its status and its body.
#[derive(Debug)]
pub(crate) struct Answer {
    pub(crate) status: u16,
    pub(crate) body: Vec<u8>,
}

/// The methods the relay asks with.
#[derive(Debug, Clone, Copy)]
enum Verb {
    Get,
    Post,
    Put,
}

/// One request, as it will be sent.
pub(crate) struct Ask {
    verb: Verb,
    url: String,
    headers: Vec<(String, String)>,
    query: Vec<(String, String)>,
    body: Vec<u8>,
    within: Option<Duration>,
}

impl Ask {
    fn to(verb: Verb, url: impl Into<String>) -> Ask {
        Ask { verb, url: url.into(), headers: Vec::new(), query: Vec::new(), body: Vec::new(), within: None }
    }
    pub(crate) fn get(url: impl Into<String>) -> Ask {
        Ask::to(Verb::Get, url)
    }
    pub(crate) fn post(url: impl Into<String>) -> Ask {
        Ask::to(Verb::Post, url)
    }
    pub(crate) fn put(url: impl Into<String>) -> Ask {
        Ask::to(Verb::Put, url)
    }
    pub(crate) fn header(mut self, name: &str, value: impl Into<String>) -> Ask {
        self.headers.push((name.to_string(), value.into()));
        self
    }
    /// Pairs added to the address's query, each encoded.
    #[cfg(feature = "admin")]
    pub(crate) fn query(mut self, pairs: &[(&str, &str)]) -> Ask {
        self.query.extend(pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())));
        self
    }
    /// The body, as it is.
    pub(crate) fn body(mut self, bytes: Vec<u8>) -> Ask {
        self.body = bytes;
        self
    }
    /// The body as JSON, and said to be.
    #[cfg(feature = "admin")]
    pub(crate) fn json<T: serde::Serialize + ?Sized>(self, body: &T) -> Ask {
        let bytes = serde_json::to_vec(body).expect("a typed body can be written as JSON");
        self.header("content-type", "application/json").body(bytes)
    }
    /// Waits this long for this one, rather than as long as its client does.
    pub(crate) fn within(mut self, wait: Duration) -> Ask {
        self.within = Some(wait);
        self
    }
}

impl Web {
    /// A client that waits `within` for a whole request, `connect` for its connection, and keeps an idle
    /// connection open `idle` for the next.
    pub(crate) fn new(within: Duration, connect: Duration, idle: Duration) -> Web {
        let client = reqwest::Client::builder().timeout(within).connect_timeout(connect).pool_idle_timeout(idle).build().expect("an HTTP client can be made");
        Web { client }
    }

    /// Send it, and read the whole answer.
    pub(crate) async fn send(&self, ask: Ask) -> Result<Answer, Unsent> {
        let mut req = match ask.verb {
            Verb::Get => self.client.get(&ask.url),
            Verb::Post => self.client.post(&ask.url),
            Verb::Put => self.client.put(&ask.url),
        };
        if !ask.query.is_empty() {
            req = req.query(&ask.query);
        }
        for (name, value) in ask.headers {
            req = req.header(name, value);
        }
        if let Some(wait) = ask.within {
            req = req.timeout(wait);
        }
        let res = req.body(ask.body).send().await.map_err(Unsent::of)?;
        let status = res.status().as_u16();
        let body = res.bytes().await.map_err(Unsent::of)?.to_vec();
        Ok(Answer { status, body })
    }
}
