//! Where the relay remembers which channels exist: the channel's name, the hash of its tower's pull token, the
//! hash of its radio's token. With the sealed messages kept for
//! a tower that is away, that is all it ever stores about anyone's traffic ([`ChannelStore`]). With the relay's
//! `admin` feature it also keeps the admin page's records ([`AdminStore`]): the waiting list (email addresses
//! people gave the homepage's old form to ask for a TestFlight invite, when each was given and whether its
//! invite was sent, and nothing else about them) and the page's sign-ins, by their hashes. A folder
//! when run on a machine with a disk (folder.rs); a Postgres database (postgres.rs) or Amazon DynamoDB
//! (dynamo_store.rs) when run somewhere without one. This file chooses one and hands each job to it.
//!
//! DynamoDB is chosen by setting AIRBAND_RELAY_DYNAMO to a prefix. Three tables, which must already exist
//! (infra/cdk.mjs makes them; the relay's role needs no right to make or change a table):
//!
//!   <prefix>-channels   key `channel`. One item per channel: pull_hash, radio_hash; a closed one is `closed` and
//!                       its radio_hash and nothing else, so its name is never opened again and its radio is told
//!                       its pairing was ended.
//!   <prefix>-held       key `channel` + `k`; time to live on `expires`. Per channel:
//!                         k = "n"              how many are kept (`held`), changed only inside a transaction;
//!                                              its `expires` is put forward by each one kept
//!                         k = "m#<ms>#<id>"    one per kept message, small, sorted as they arrived
//!                         k = "i#<id>"         the sealed message itself, and `at`, the key of its place in line
//!   <prefix>-waitlist   key `email`; `joined_at`; once Charles has sent its TestFlight invite from the admin
//!                       page, `invited_at` and `invite` (an [`Invited`]). An item without them has had none.
//!   <prefix>-sessions   key `hash`; time to live on `expires`. One per admin sign-in (admin.rs): the SHA-256 of
//!                       the session cookie's token, never the token itself.
//!
//!   AWS_REGION   the region the tables are in. Who the relay is comes from the machine's role (dynamo.rs).
//!
//! Keeping a message is one transaction: the item named by its id is written only if it is not there (so one
//! left twice is kept once), its place in line is written, and the count goes up only if it is under the most
//! a channel may have. All three happen or none does. DynamoDB removes what is past `expires` by itself, some
//! time after; until it has, reads pass over those items. It does not lower the count when it does, so the
//! count can only run high, never low, and is counted again from the line when a channel looks full.
//!
//! Postgres is chosen by setting DB_HOST. The relay keeps its own database on that server (DB_NAME, default
//! `airband`) and creates it and its one table on first start, so it can share a server with other applications
//! without touching anything of theirs.
//!
//!   DB_HOST, DB_PORT (5432 when not set), DB_USER, DB_PASS, DB_NAME (airband)
//!   DB_CA    a PEM file of certificate authorities to trust for the connection (for Amazon RDS, its global bundle)
//!   DB_SSL   `off` for a plain local database
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use crate::dynamo::{self, Dynamo, n, s};
use serde_json::{Value, json};
use super::{held, var};

mod dynamo_store;
mod folder;
mod postgres;
pub(crate) use dynamo_store::Dyn;
pub(crate) use folder::Folder;
pub(crate) use postgres::Pg;

/// What is remembered about one channel.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct Saved {
    /// The hash of the token its tower pulls with.
    #[serde(rename = "pull")]
    pub(crate) pull_hash: String,
    /// The hash of the token its radio proves itself with.
    #[serde(rename = "radio")]
    pub(crate) radio_hash: String,
}

/// How long a kept message waits for its tower, in seconds, in every store.
const HELD_FOR_SECS: u64 = airband_core::relay::HELD_FOR_MS / 1000;

/// When a message kept at `at` (seconds since 1970) is past its time.
fn expires(at: u64) -> u64 {
    at + HELD_FOR_SECS
}
/// Is a message that expires at `expires` still within its time at `now`: the one rule every store keeps.
fn in_time(expires: u64, now: u64) -> bool {
    expires > now
}

/// Every channel a store has on record: the open ones, and the ones their towers closed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct OnRecord {
    /// Each open channel and what is remembered about it.
    pub(crate) open: HashMap<String, Saved>,
    /// Each closed channel and the hash of the token its radio proved itself with, so that radio is told its
    /// pairing was ended rather than refused as a stranger. A channel closed before its radio's hash was kept
    /// with it is not here.
    pub(crate) ended: HashMap<String, String>,
}

/// What a store has on record for a channel a tower asked to open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Added {
    /// Open, with what is on record: the tower's own, or the one that opened it first.
    Open(Saved),
    /// Its tower closed it. A channel's name comes from its pairing, so only a new pairing opens one again.
    Closed,
}

#[cfg(feature = "admin")]
pub(crate) use admin_records::*;
#[cfg(feature = "admin")]
mod admin_records {
use super::*;

/// How an address on the waiting list came to have its TestFlight invite: the record kept once it has. An
/// address with no such record has not had one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Invited {
    /// Apple took it as a new tester in the group, and emails the invite.
    New,
    /// Apple already had it as a tester in the group: invited before.
    AlreadyTester,
}
impl Invited {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Invited::New => "new",
            Invited::AlreadyTester => "already_tester",
        }
    }
}

/// An address's TestFlight invite, once it has gone out: how, and when (seconds since 1970).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct Invite {
    pub(crate) how: Invited,
    pub(crate) at: u64,
}

/// One address on the waiting list, as the admin page lists it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub(crate) struct Request {
    pub(crate) email: String,
    /// When it was given, in seconds since 1970.
    pub(crate) joined_at: u64,
    /// Its invite, once one has gone out.
    pub(crate) invite: Option<Invite>,
}

/// An [`Invited`] as a store keeps it in a text column: by its name, read back into the type. Anything else is
/// an error, never taken for one or the other.
pub(super) fn invited_named(name: &str) -> Result<Invited, StoreError> {
    serde_json::from_value(Value::String(name.to_string())).map_err(|_| StoreError::Unreadable("an invite on record is of no known kind".into()))
}

/// The admin page's records (admin.rs): the waiting list and its invites, and the page's sign-ins. Each store
/// keeps them beside its channels, its own way.
#[async_trait::async_trait]
pub(crate) trait AdminStore: Send + Sync {
    /// Put an address on the waiting list. Returns only once it is kept; an address already there is left as it
    /// is. Only tests add to the list: the homepage's form that did is gone.
    #[cfg(test)]
    async fn join_waitlist(&self, email: &str) -> Result<(), StoreError>;
    /// Record that an address on the waiting list has had its TestFlight invite, at `at` (seconds since 1970).
    /// An address not on the list is [`StoreError::NotOnList`]. Recorded again, the later record stands.
    async fn invited(&self, email: &str, how: Invited, at: u64) -> Result<(), StoreError>;
    /// Every address on the waiting list, with when it came and its invite if it has had one, in no particular order.
    async fn waitlist(&self) -> Result<Vec<Request>, StoreError>;
    /// Remember an admin sign-in by its token's hash, until `expires` (seconds since 1970). Returns once it is kept.
    async fn session_start(&self, hash: &str, expires: u64) -> Result<(), StoreError>;
    /// Is there a sign-in by this hash that has not run out at `now`?
    async fn session_live(&self, hash: &str, now: u64) -> Result<bool, StoreError>;
    /// Forget a sign-in. One not there is already forgotten.
    async fn session_end(&self, hash: &str) -> Result<(), StoreError>;
}
}

/// Why a store could not do a job. Every store says it this way, and the handlers answer each kind one way
/// (handlers.rs, `store_failed`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum StoreError {
    /// It did not answer within the time it was given.
    TimedOut,
    /// It could not be reached, or could not do the job: its own words, for the log.
    Failed(String),
    /// A record it holds is not one the relay wrote (which, for the log). An error, never taken for nothing,
    /// and never written over.
    Unreadable(String),
    /// The address is not on the waiting list.
    #[cfg(feature = "admin")]
    NotOnList,
}

impl StoreError {
    pub(crate) fn failed(e: impl std::fmt::Display) -> StoreError {
        StoreError::Failed(e.to_string())
    }
}

impl std::fmt::Display for StoreError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            StoreError::TimedOut => f.write_str("the store did not answer in time"),
            StoreError::Failed(why) => f.write_str(why),
            StoreError::Unreadable(what) => write!(f, "a record could not be read: {what}"),
            #[cfg(feature = "admin")]
            StoreError::NotOnList => f.write_str("that address is not on the waiting list"),
        }
    }
}

/// What the file helpers say (airband_io): the store could not do the job.
impl From<String> for StoreError {
    fn from(why: String) -> StoreError {
        StoreError::Failed(why)
    }
}

impl From<dynamo::Failed> for StoreError {
    fn from(e: dynamo::Failed) -> StoreError {
        StoreError::failed(e)
    }
}

/// What came of keeping a message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Held {
    /// Kept, now or before.
    Kept,
    /// The channel already has as many as it may.
    Full,
    /// The channel was closed: nothing is kept for it.
    Closed,
}

/// What a store knows about a channel when it is asked to keep a message: the facts [`plan_hold`] decides on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct HoldFacts {
    /// Its tower closed it.
    pub(crate) closed: bool,
    /// A message under this id is kept already and still within its time.
    pub(crate) kept_already: bool,
    /// Whether the channel has room for one more: it has fewer than it may within their time.
    pub(crate) room: bool,
}

/// What a store is to do with a message it was asked to keep.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HoldPlan {
    /// Keep nothing, and say this.
    Answer(Held),
    /// Keep it: there is room, and it is new (or its id was kept before and is past its time).
    Keep,
}

/// The one rule every store keeps a message by, given what it knows: a closed channel keeps nothing; an id
/// kept already is kept once; a channel with as many as it may is full; anything else is kept. Each store finds
/// the facts its own way (a folder reads its list, Postgres counts under a lock, DynamoDB asks for each as a
/// condition of one transaction) and does what this says.
pub(crate) fn plan_hold(facts: HoldFacts) -> HoldPlan {
    if facts.closed {
        HoldPlan::Answer(Held::Closed)
    } else if facts.kept_already {
        HoldPlan::Answer(Held::Kept)
    } else if !facts.room {
        HoldPlan::Answer(Held::Full)
    } else {
        HoldPlan::Keep
    }
}

/// Every job the relay asks of the place it keeps its records. Each store does all of them its own way, in its
/// own file; nothing outside a store knows which one is in use.
#[async_trait::async_trait]
pub(crate) trait ChannelStore: Send + Sync {
    /// Where the records are, for the log.
    fn describe(&self) -> String;
    /// Every channel and what is remembered about it, open or closed. A store that needs its tables made makes
    /// them here.
    async fn load(&self) -> Result<OnRecord, StoreError>;
    /// Close a channel: it and everything kept for it are forgotten, and it is remembered as closed, with the
    /// hash of its radio's token (`radio_hash`), so a tower still running with that pairing cannot open it again
    /// and its radio is told the pairing was ended.
    ///
    /// A closed channel is remembered for good, and is never given a time to run out. Forgotten, a tower still
    /// running with that pairing could open the channel again, with the radio's hash its pairing holds, and the
    /// radio that was cut off would be let back in; its radio would be refused as a stranger rather than told the
    /// pairing ended (protocols.md promises 410 `ended` for good). What is kept is the channel's name and one hash,
    /// a closed channel comes only from someone unpairing a phone, and none is ever kept for a stranger.
    async fn remove(&self, channel: &str, radio_hash: &str) -> Result<(), StoreError>;
    /// Remember a new channel, with its radio's token hash. Returns only once it is durable, with what is on
    /// record: a channel already there is left as it is and its record given back, so two towers opening one
    /// name at once (or on two relays) agree on whose it is.
    async fn add(&self, channel: &str, pull_hash: &str, radio_hash: &str) -> Result<Added, StoreError>;

    // Sealed requests kept for a tower that is away, to hand over in the order they came once it is back. The
    // relay cannot read them. Each has an id of the radio's choosing, so one sent twice is kept once.

    /// Keep one. An id kept before and past its time is kept again, as new.
    async fn hold(&self, channel: &str, id: &str, sealed: &[u8], most: usize) -> Result<Held, StoreError>;
    /// The oldest one kept for a channel, if any.
    async fn held_next(&self, channel: &str) -> Result<Option<(String, Vec<u8>)>, StoreError>;
    /// The tower has taken one: it is kept no longer.
    async fn held_done(&self, channel: &str, id: &str) -> Result<(), StoreError>;
    /// Nothing is kept for ever: what a tower never came back for is dropped once it is past [`HELD_FOR_SECS`].
    /// Until then every store passes over it (`held_next`, and the count in `hold`), so the stores agree on what
    /// is kept whenever this last ran. A store whose database drops old items by itself has nothing to do.
    async fn held_purge(&self) -> Result<(), StoreError> {
        Ok(())
    }
    /// For the conformance test: make what is kept under `id` past its time, as it would be a week on.
    #[cfg(test)]
    async fn outlive(&self, channel: &str, id: &str);
}

/// The store the relay uses.
pub(crate) type Store = Box<dyn ChannelStore>;

/// The place the environment chooses, for each kind of record the relay keeps there.
pub(crate) struct Chosen {
    pub(crate) channels: Store,
    #[cfg(feature = "admin")]
    pub(crate) admin: Box<dyn AdminStore>,
}

#[cfg(feature = "admin")]
fn chosen<S: ChannelStore + AdminStore + Clone + 'static>(store: S) -> Chosen {
    Chosen { channels: Box::new(store.clone()), admin: Box::new(store) }
}
#[cfg(not(feature = "admin"))]
fn chosen<S: ChannelStore + 'static>(store: S) -> Chosen {
    Chosen { channels: Box::new(store) }
}

/// The store chosen by the environment, with the relay's AWS client if it has one. Fails at once, with the
/// reason, on a half-configured database.
pub(crate) fn from_env(aws: Option<&Arc<Dynamo>>) -> Result<Chosen, String> {
    if let Some(prefix) = var("AIRBAND_RELAY_DYNAMO") {
        let aws = aws.ok_or("AIRBAND_RELAY_DYNAMO is set, so set AWS_REGION to the region its tables are in")?;
        return Ok(chosen(Dyn::new(aws.clone(), &prefix)));
    }
    let Some(host) = var("DB_HOST") else {
        let dir = PathBuf::from(var("AIRBAND_RELAY_DATA").unwrap_or_else(|| "relay-data".into()));
        airband_io::files::make_folder(&dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
        return Ok(chosen(Folder { dir }));
    };
    Ok(chosen(Pg::from_env(host)?))
}

/// A store in a folder on this machine's disk.
#[cfg(test)]
pub(crate) fn folder(dir: PathBuf) -> Store {
    Box::new(Folder { dir })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What every store must do, the same way. Run against the folder always, and against Postgres and DynamoDB
    /// when a test database is named (see the tests below). It works on a channel of its own and leaves nothing.
    async fn conformance(store: &dyn ChannelStore) {
        let channel = airband_core::encode::random_hex(16);
        let c = channel.as_str();
        // each id kept once, no more than the channel may have, handed over oldest first
        assert_eq!(store.hold(c, "aaaaaaaa", b"one", 2).await, Ok(Held::Kept));
        assert_eq!(store.hold(c, "aaaaaaaa", b"one", 2).await, Ok(Held::Kept));
        assert_eq!(store.hold(c, "bbbbbbbb", b"two", 2).await, Ok(Held::Kept));
        assert_eq!(store.hold(c, "cccccccc", b"three", 2).await, Ok(Held::Full));
        assert_eq!(store.held_next(c).await, Ok(Some(("aaaaaaaa".into(), b"one".to_vec()))));
        store.held_done(c, "aaaaaaaa").await.unwrap();
        store.held_done(c, "aaaaaaaa").await.unwrap(); // twice is once
        assert_eq!(store.held_next(c).await, Ok(Some(("bbbbbbbb".into(), b"two".to_vec()))));
        // R-B3: one past its time is passed over, does not count, and the same id left again is kept again as new
        store.outlive(c, "bbbbbbbb").await;
        assert_eq!(store.held_next(c).await, Ok(None));
        assert_eq!(store.hold(c, "bbbbbbbb", b"two again", 1).await, Ok(Held::Kept));
        assert_eq!(store.held_next(c).await, Ok(Some(("bbbbbbbb".into(), b"two again".to_vec()))));
        store.held_done(c, "bbbbbbbb").await.unwrap();
        assert_eq!(store.held_next(c).await, Ok(None));
        // a channel's record: made once, read back, and what is on record is what a second tower is told
        let first = Saved { pull_hash: "pull".into(), radio_hash: "radio".into() };
        assert_eq!(store.add(c, "pull", "radio").await, Ok(Added::Open(first.clone())));
        assert_eq!(store.add(c, "someone else's", "x").await, Ok(Added::Open(first.clone())));
        assert_eq!(store.load().await.unwrap().open[c], first);
        assert!(!store.load().await.unwrap().ended.contains_key(c));
        // closed: the record and everything kept for it are gone, and the name is never opened or kept for again;
        // its radio's hash stays, so the radio is told its pairing was ended
        store.remove(c, "radio").await.unwrap();
        assert!(!store.load().await.unwrap().open.contains_key(c));
        assert_eq!(store.load().await.unwrap().ended[c], "radio");
        assert_eq!(store.held_next(c).await, Ok(None));
        assert_eq!(store.add(c, "pull", "radio").await, Ok(Added::Closed));
        assert_eq!(store.hold(c, "dddddddd", b"four", 1).await, Ok(Held::Closed));
        assert!(!store.load().await.unwrap().open.contains_key(c));
        store.remove(c, "radio").await.unwrap();
        assert_eq!(store.load().await.unwrap().ended[c], "radio");
        assert_eq!(store.held_next(c).await, Ok(None));
    }

    /// What every store must do with the admin page's records, the same way.
    #[cfg(feature = "admin")]
    async fn admin_conformance(store: &dyn AdminStore) {
        // an admin sign-in: kept until it runs out or is ended, and found by its hash alone
        let hash = airband_core::encode::random_hex(32);
        let now = airband_core::clock::now_secs();
        assert_eq!(store.session_live(&hash, now).await, Ok(false));
        store.session_start(&hash, now + 60).await.unwrap();
        assert_eq!(store.session_live(&hash, now).await, Ok(true));
        assert_eq!(store.session_live(&hash, now + 60).await, Ok(false));
        store.session_end(&hash).await.unwrap();
        store.session_end(&hash).await.unwrap(); // twice is once
        assert_eq!(store.session_live(&hash, now).await, Ok(false));
    }

    #[test]
    fn a_message_is_kept_by_one_rule_closed_first_then_once_then_within_the_channels_share() {
        let facts = |closed, kept_already, room| plan_hold(HoldFacts { closed, kept_already, room });
        assert_eq!(facts(true, true, true), HoldPlan::Answer(Held::Closed));
        assert_eq!(facts(false, true, false), HoldPlan::Answer(Held::Kept));
        assert_eq!(facts(false, false, false), HoldPlan::Answer(Held::Full));
        assert_eq!(facts(false, false, true), HoldPlan::Keep);
    }

    #[tokio::test]
    async fn the_folder_store_does_every_job_as_every_store_must() {
        let dir = std::env::temp_dir().join(format!("airband-relay-conform-{}", airband_core::encode::random_hex(6)));
        std::fs::create_dir_all(&dir).unwrap();
        let store = Folder { dir: dir.clone() };
        conformance(&store).await;
        #[cfg(feature = "admin")]
        admin_conformance(&store).await;
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Against a test Postgres, only when one is named: AIRBAND_TEST_PG=1 with DB_HOST and the rest set to it.
    #[tokio::test]
    async fn the_postgres_store_does_every_job_as_every_store_must() {
        if std::env::var("AIRBAND_TEST_PG").is_err() {
            return;
        }
        let pg = Pg::from_env(std::env::var("DB_HOST").expect("set DB_HOST to the test database")).unwrap();
        pg.load().await.unwrap();
        conformance(&pg).await;
        #[cfg(feature = "admin")]
        admin_conformance(&pg).await;
    }

    /// Against test tables, only when they are named: AIRBAND_TEST_DYNAMO=<prefix> AWS_REGION=<region>, with
    /// AWS_ACCESS_KEY_ID and friends in the environment.
    #[tokio::test]
    async fn the_dynamo_store_does_every_job_as_every_store_must() {
        let Ok(prefix) = std::env::var("AIRBAND_TEST_DYNAMO") else { return };
        let store = Dyn::new(Arc::new(Dynamo::new(std::env::var("AWS_REGION").expect("set AWS_REGION"))), &prefix);
        conformance(&store).await;
        #[cfg(feature = "admin")]
        admin_conformance(&store).await;
    }

    #[tokio::test]
    async fn a_folder_closed_before_radios_were_kept_with_closed_channels_still_keeps_them_closed() {
        // closed.json was a list of names; read as it is, each stays closed, with no radio to tell
        let dir = std::env::temp_dir().join(format!("airband-relay-closed-{}", airband_core::encode::random_hex(6)));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("closed.json"), br#"["old"]"#).unwrap();
        let store = folder(dir.clone());
        assert_eq!(store.load().await, Ok(OnRecord::default()));
        assert_eq!(store.add("old", "p", "r").await, Ok(Added::Closed));
        // one closed now keeps its radio's hash beside it, and the old one stays closed
        store.add("new", "p", "r").await.unwrap();
        store.remove("new", "r").await.unwrap();
        assert_eq!(store.load().await.unwrap().ended, HashMap::from([("new".to_string(), "r".to_string())]));
        assert_eq!(store.add("old", "p", "r").await, Ok(Added::Closed));
        assert_eq!(store.hold("old", "aaaaaaaa", b"x", 1).await, Ok(Held::Closed));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(feature = "admin")]
    #[tokio::test]
    async fn the_folder_keeps_each_address_once_with_when_it_came_and_its_invite() {
        let dir = std::env::temp_dir().join(format!("airband-relay-invites-{}", airband_core::encode::random_hex(6)));
        let store = Folder { dir: dir.clone() };
        assert_eq!(store.waitlist().await, Ok(vec![]));
        let before = airband_core::clock::now_secs();
        for e in ["a@example.com", "b@example.com", "c@example.com", "a@example.com"] {
            store.join_waitlist(e).await.unwrap();
        }
        let listed = |mut v: Vec<Request>| {
            v.sort_by(|a, b| a.email.cmp(&b.email));
            v
        };
        let all = listed(store.waitlist().await.unwrap());
        assert_eq!(all.iter().map(|r| r.email.as_str()).collect::<Vec<_>>(), ["a@example.com", "b@example.com", "c@example.com"]);
        assert!(all.iter().all(|r| r.joined_at >= before && r.invite.is_none()));
        store.invited("b@example.com", Invited::New, 100).await.unwrap();
        store.invited("c@example.com", Invited::AlreadyTester, 101).await.unwrap();
        let all = listed(store.waitlist().await.unwrap());
        assert_eq!(all.iter().map(|r| r.invite).collect::<Vec<_>>(), [None, Some(Invite { how: Invited::New, at: 100 }), Some(Invite { how: Invited::AlreadyTester, at: 101 })]);
        // given again, an address keeps its first time and its invite
        let first = all[1].joined_at;
        store.join_waitlist("b@example.com").await.unwrap();
        assert_eq!(listed(store.waitlist().await.unwrap())[1], Request { email: "b@example.com".into(), joined_at: first, invite: Some(Invite { how: Invited::New, at: 100 }) });
        // only an address on the list is recorded
        assert_eq!(store.invited("nobody@example.com", Invited::New, 102).await, Err(StoreError::NotOnList));
        // only its owner can read the file
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(dir.join("waitlist.json")).unwrap().permissions().mode() & 0o077, 0);
        }
        // a list that cannot be read is an error, never "nobody on it", and is left as it is
        std::fs::write(dir.join("waitlist.json"), b"{half").unwrap();
        assert!(store.waitlist().await.is_err());
        assert!(store.join_waitlist("d@example.com").await.is_err());
        assert!(store.invited("a@example.com", Invited::New, 103).await.is_err());
        assert_eq!(std::fs::read(dir.join("waitlist.json")).unwrap(), b"{half");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn a_list_of_kept_messages_that_cannot_be_read_is_set_aside_and_the_channel_goes_on() {
        let dir = std::env::temp_dir().join(format!("airband-relay-badlist-{}", airband_core::encode::random_hex(6)));
        let store = folder(dir.clone());
        assert_eq!(store.hold("c", "aaaaaaaa", b"one", 5).await, Ok(Held::Kept));
        let held = folder::held_dir(&dir, "c");
        std::fs::write(held.join("list.json"), b"{not json").unwrap();
        // not refused for ever: what was kept cannot be had, so the channel starts again with nothing kept
        assert_eq!(store.held_next("c").await, Ok(None));
        assert_eq!(store.hold("c", "bbbbbbbb", b"two", 5).await, Ok(Held::Kept));
        assert_eq!(store.held_next("c").await, Ok(Some(("bbbbbbbb".into(), b"two".to_vec()))));
        // and what could not be read is still there, beside it
        assert!(std::fs::read_dir(&held).unwrap().flatten().any(|f| f.file_name().to_string_lossy().starts_with("list.json.unreadable")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn a_folder_keeps_each_id_once_in_order_by_its_list_and_no_more_than_a_channel_may_have() {
        let dir = std::env::temp_dir().join(format!("airband-relay-held-{}", airband_core::encode::random_hex(6)));
        let store = folder(dir.clone());
        assert_eq!(store.hold("c", "a-1", b"one", 2).await, Ok(Held::Kept));
        // the same id again is kept once; an id with a dash in it is still found by its record
        assert_eq!(store.hold("c", "a-1", b"one", 2).await, Ok(Held::Kept));
        assert_eq!(store.hold("c", "b", b"two", 2).await, Ok(Held::Kept));
        assert_eq!(store.hold("c", "c", b"three", 2).await, Ok(Held::Full));
        // a stray file in the folder (a write that never finished) is not something kept
        std::fs::write(folder::held_dir(&dir, "c").join(".tmp-half"), b"x").unwrap();
        assert_eq!(store.held_next("c").await, Ok(Some(("a-1".into(), b"one".to_vec()))));
        store.held_done("c", "a-1").await.unwrap();
        assert_eq!(store.held_next("c").await, Ok(Some(("b".into(), b"two".to_vec()))));
        assert_eq!(store.hold("c", "c", b"three", 2).await, Ok(Held::Kept));
        store.held_done("c", "b").await.unwrap();
        store.held_done("c", "c").await.unwrap();
        assert_eq!(store.held_next("c").await, Ok(None));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn a_lost_body_or_an_old_message_never_stops_a_channel_and_an_unreadable_waitlist_is_kept() {
        let dir = std::env::temp_dir().join(format!("airband-relay-lost-{}", airband_core::encode::random_hex(6)));
        let store = Folder { dir: dir.clone() };
        assert_eq!(store.hold("c", "a", b"one", 5).await, Ok(Held::Kept));
        assert_eq!(store.hold("c", "b", b"two", 5).await, Ok(Held::Kept));
        // the first one's body is gone: the next pull goes on to the second, and the list forgets the first
        let held = folder::held_dir(&dir, "c");
        let first = folder::held_list(&held).unwrap().items[0].seq;
        std::fs::remove_file(held.join(first.to_string())).unwrap();
        assert_eq!(store.held_next("c").await, Ok(Some(("b".into(), b"two".to_vec()))));
        assert_eq!(folder::held_list(&held).unwrap().items.len(), 1);
        // one past its time is passed over and does not count toward the most a channel may keep
        let mut list = folder::held_list(&held).unwrap();
        list.items[0].at = 1;
        folder::held_keep(&held, &list).unwrap();
        assert_eq!(store.held_next("c").await, Ok(None));
        assert_eq!(store.hold("c", "d", b"four", 1).await, Ok(Held::Kept));
        // the waiting list: one that cannot be read is an error and stays as it was
        #[cfg(feature = "admin")]
        {
            store.join_waitlist("a@example.com").await.unwrap();
            let waitlist = dir.join("waitlist.json");
            std::fs::write(&waitlist, [0xff, 0xfe]).unwrap();
            assert!(store.join_waitlist("b@example.com").await.is_err());
            assert_eq!(std::fs::read(&waitlist).unwrap(), vec![0xff, 0xfe]);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_message_found_is_handed_over_even_when_its_list_cannot_be_tidied() {
        // N19: the list cannot be written just now; the message behind a lost one is still handed over
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("airband-relay-tidy-{}", airband_core::encode::random_hex(6)));
        let store = folder(dir.clone());
        assert_eq!(store.hold("c", "aaaaaaaa01", b"one", 10).await, Ok(Held::Kept));
        assert_eq!(store.hold("c", "aaaaaaaa02", b"two", 10).await, Ok(Held::Kept));
        let held = folder::held_dir(&dir, "c");
        let first = folder::held_list(&held).unwrap().items[0].seq;
        std::fs::remove_file(held.join(first.to_string())).unwrap();
        std::fs::set_permissions(&held, std::fs::Permissions::from_mode(0o500)).unwrap();
        let got = store.held_next("c").await;
        std::fs::set_permissions(&held, std::fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(got, Ok(Some(("aaaaaaaa02".to_string(), b"two".to_vec()))));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn an_id_sent_again_after_its_time_is_kept_again_and_one_bad_channel_does_not_stop_the_clearing() {
        let dir = std::env::temp_dir().join(format!("airband-relay-again-{}", airband_core::encode::random_hex(6)));
        let store = folder(dir.clone());
        assert_eq!(store.hold("c", "aaaaaaaa", b"old", 5).await, Ok(Held::Kept));
        let held = folder::held_dir(&dir, "c");
        let mut list = folder::held_list(&held).unwrap();
        list.items[0].at = 1;
        folder::held_keep(&held, &list).unwrap();
        // past its time: sent again, it is kept as new and handed over
        assert_eq!(store.hold("c", "aaaaaaaa", b"new", 5).await, Ok(Held::Kept));
        assert_eq!(store.held_next("c").await, Ok(Some(("aaaaaaaa".into(), b"new".to_vec()))));
        assert_eq!(folder::held_list(&held).unwrap().items.len(), 1);
        // a channel whose list cannot be read is counted, and the next one is still cleared
        assert_eq!(store.hold("d", "bbbbbbbb", b"x", 5).await, Ok(Held::Kept));
        let other = folder::held_dir(&dir, "d");
        let mut list = folder::held_list(&other).unwrap();
        list.items[0].at = 1;
        folder::held_keep(&other, &list).unwrap();
        std::fs::create_dir_all(folder::held_dir(&dir, "b").join("list.json")).unwrap(); // a folder where a list goes
        assert!(store.held_purge().await.is_err());
        assert!(folder::held_list(&other).unwrap().items.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn the_bodies_a_set_aside_list_named_go_with_it() {
        let dir = std::env::temp_dir().join(format!("airband-relay-aside-{}", airband_core::encode::random_hex(6)));
        let store = folder(dir.clone());
        assert_eq!(store.hold("c", "aaaaaaaa", b"one", 5).await, Ok(Held::Kept));
        let held = folder::held_dir(&dir, "c");
        std::fs::write(held.join("list.json"), "{ half").unwrap();
        assert!(folder::held_list(&held).unwrap().items.is_empty());
        assert!(!held.join("1").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn two_channels_opened_at_once_are_both_kept() {
        let dir = std::env::temp_dir().join(format!("airband-relay-race-{}", airband_core::encode::random_hex(6)));
        std::fs::create_dir_all(&dir).unwrap();
        let store: Arc<Store> = Arc::new(folder(dir.clone()));
        let opens: Vec<_> = (0..16).map(|i| {
            let store = store.clone();
            std::thread::spawn(move || futures_lite_block(store.add(&format!("c{i}"), "p", "r")))
        }).collect();
        opens.into_iter().for_each(|t| { t.join().unwrap().unwrap(); });
        assert_eq!(store.load().await.map(|c| c.open.len()), Ok(16));
        let _ = std::fs::remove_dir_all(&dir);
    }
    /// Run one future to its end on this thread: each test thread opens its channel truly at the same time.
    fn futures_lite_block<F: std::future::Future>(f: F) -> F::Output {
        tokio::runtime::Builder::new_current_thread().build().unwrap().block_on(f)
    }

    #[tokio::test]
    async fn an_unreadable_channels_file_is_refused_and_never_written_over() {
        let dir = std::env::temp_dir().join(format!("airband-relay-store-{}", airband_core::encode::random_hex(6)));
        std::fs::create_dir_all(&dir).unwrap();
        let store = folder(dir.clone());
        // not there yet: no channels, and one can be added
        assert_eq!(store.load().await.map(|c| c.open.len()), Ok(0));
        store.add("c1", "p", "r").await.unwrap();
        assert_eq!(store.load().await.map(|c| c.open.len()), Ok(1));
        // there but broken: loading says so, and neither adding nor removing writes over it
        std::fs::write(dir.join("channels.json"), b"{not json").unwrap();
        assert!(store.load().await.is_err());
        assert!(store.add("c2", "p", "r").await.is_err());
        assert!(store.remove("c1", "r").await.is_err());
        assert_eq!(std::fs::read(dir.join("channels.json")).unwrap(), b"{not json");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn a_folder_kept_before_versions_reads_and_one_a_newer_relay_kept_is_never_written_over() {
        let dir = std::env::temp_dir().join(format!("airband-relay-store-{}", airband_core::encode::random_hex(6)));
        std::fs::create_dir_all(&dir).unwrap();
        let store = folder(dir.clone());
        store.add("c1", "p", "r").await.unwrap();
        // as a relay from before versions wrote it: the map alone
        let kept: serde_json::Value = serde_json::from_slice(&std::fs::read(dir.join("channels.json")).unwrap()).unwrap();
        assert_eq!(kept["schema"], "airband.kept.channels/1");
        std::fs::write(dir.join("channels.json"), serde_json::to_vec(&kept["channels"]).unwrap()).unwrap();
        assert_eq!(store.load().await.map(|c| c.open.len()), Ok(1));
        store.add("c2", "p", "r").await.unwrap();
        assert_eq!(store.load().await.map(|c| c.open.len()), Ok(2));
        // a newer relay's file: refused, and left exactly as it is
        let newer = br#"{"schema":"airband.kept.channels/2","channels":[]}"#;
        std::fs::write(dir.join("channels.json"), newer).unwrap();
        assert!(store.load().await.is_err());
        assert!(store.add("c3", "p", "r").await.is_err());
        assert_eq!(std::fs::read(dir.join("channels.json")).unwrap(), newer);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Against real tables, which is the only place DynamoDB's own rules can be seen to hold:
    ///   AIRBAND_TEST_DYNAMO=<prefix> AWS_REGION=<region> cargo test -p airband-relay -- --ignored dynamo
    /// with AWS_ACCESS_KEY_ID and friends in the environment. It works on a channel of its own and leaves nothing.
    #[tokio::test]
    #[ignore]
    async fn dynamo_keeps_each_id_once_in_order_and_no_more_than_a_channel_may_have() {
        let prefix = std::env::var("AIRBAND_TEST_DYNAMO").expect("set AIRBAND_TEST_DYNAMO to the tables' prefix");
        let d = &Dyn::new(Arc::new(Dynamo::new(std::env::var("AWS_REGION").expect("set AWS_REGION"))), &prefix);
        let store = d;
        let channel = airband_core::encode::random_hex(16);
        let channel = channel.as_str();
        let count = || async { dynamo::number(&d.db.call(dynamo::Op::GetItem, json!({ "TableName": d.held, "Key": Dyn::key(channel, "n"), "ConsistentRead": true })).await.unwrap()["Item"], "held").unwrap_or(0) };
        let set = move |k: String, name: &'static str, to: u64| async move {
            d.db.call(dynamo::Op::UpdateItem, json!({ "TableName": d.held, "Key": Dyn::key(channel, &k), "UpdateExpression": "SET #a = :n", "ExpressionAttributeNames": { "#a": name }, "ExpressionAttributeValues": { ":n": n(to) } })).await.unwrap();
        };

        // the same id five times at once is kept once
        let once = || store.hold(channel, "aaaaaaaa", b"first", 10);
        let all = tokio::join!(once(), once(), once(), once(), once());
        assert_eq!(all, (Ok(Held::Kept), Ok(Held::Kept), Ok(Held::Kept), Ok(Held::Kept), Ok(Held::Kept)));
        assert_eq!((d.line(channel).await.unwrap().len(), count().await), (1, 1));
        // no more than the channel may have, and a refusal changes nothing
        assert_eq!(store.hold(channel, "bbbbbbbb", b"second", 2).await, Ok(Held::Kept));
        assert_eq!(store.hold(channel, "cccccccc", b"third", 2).await, Ok(Held::Full));
        assert_eq!(store.hold(channel, "aaaaaaaa", b"first", 2).await, Ok(Held::Kept)); // one already kept is still kept
        assert_eq!((d.line(channel).await.unwrap().len(), count().await), (2, 2));
        // handed over oldest first; taking one makes room
        assert_eq!(store.held_next(channel).await, Ok(Some(("aaaaaaaa".into(), b"first".to_vec()))));
        store.held_done(channel, "aaaaaaaa").await.unwrap();
        store.held_done(channel, "aaaaaaaa").await.unwrap(); // twice is once
        assert_eq!(count().await, 1);
        assert_eq!(store.hold(channel, "cccccccc", b"third", 2).await, Ok(Held::Kept));
        // a count that ran high (DynamoDB removed old ones by itself) is counted again when the channel looks full
        set("n".into(), "held", 9).await;
        assert_eq!(store.hold(channel, "dddddddd", b"fourth", 3).await, Ok(Held::Kept));
        assert_eq!(store.hold(channel, "eeeeeeee", b"fifth", 3).await, Ok(Held::Full));
        assert_eq!(count().await, 3);
        // one past its time is passed over, though DynamoDB has not removed it yet
        set(d.line(channel).await.unwrap()[0].0.clone(), "expires", 1).await;
        assert_eq!(store.held_next(channel).await, Ok(Some(("cccccccc".into(), b"third".to_vec()))));
        store.held_done(channel, "cccccccc").await.unwrap();
        assert_eq!(store.held_next(channel).await, Ok(Some(("dddddddd".into(), b"fourth".to_vec()))));
        store.held_done(channel, "dddddddd").await.unwrap();
        assert_eq!(store.held_next(channel).await, Ok(None));
        // a channel's record: made once, read back, removed
        store.add(channel, "pull", "radio").await.unwrap();
        store.add(channel, "someone else's", "x").await.unwrap();
        assert_eq!(store.load().await.unwrap().open[channel], Saved { pull_hash: "pull".into(), radio_hash: "radio".into() });
        store.remove(channel, "radio").await.unwrap();
        assert!(!store.load().await.unwrap().open.contains_key(channel));
        // leave nothing: the one past its time goes when the line is counted
        d.recount(channel).await.unwrap();
        assert!(d.line(channel).await.unwrap().is_empty());
        d.db.call(dynamo::Op::DeleteItem, json!({ "TableName": d.held, "Key": Dyn::key(channel, "n") })).await.unwrap();
    }
}
