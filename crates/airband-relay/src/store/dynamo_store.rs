//! The relay's records kept in DynamoDB: the same jobs the folder and Postgres stores do, in its tables.
#![expect(clippy::disallowed_macros, reason = "DynamoDB's own item shapes")]
use super::*;
use crate::dynamo::{Pages, Transaction, b};

/// A time in milliseconds that only goes up, so two messages kept in the same millisecond still have an order.
fn next_ms() -> u64 {
    static LAST: std::sync::Mutex<u64> = std::sync::Mutex::new(0);
    let now = airband_core::clock::now_ms();
    let mut last = held(&LAST);
    *last = now.max(*last + 1);
    *last
}

/// One place in a channel's line, as (key, id, expires). Every place is written with its time; one without is
/// not the relay's and is passed over, never read as long past its time and removed.
fn place(item: &Value) -> Option<(String, String, u64)> {
    Some((dynamo::text(item, "k")?, dynamo::text(item, "id")?, dynamo::number(item, "expires")?))
}

#[derive(Clone)]
pub(crate) struct Dyn {
    pub(super) db: Arc<Dynamo>,
    pub(super) channels: String,
    pub(super) held: String,
    #[cfg(feature = "admin")]
    pub(super) waitlist: String,
    #[cfg(feature = "admin")]
    pub(super) sessions: String,
}


impl Dyn {
    /// The four tables named by `prefix`, reached with the relay's AWS client.
    pub(crate) fn new(db: Arc<Dynamo>, prefix: &str) -> Dyn {
        Dyn {
            db,
            channels: format!("{prefix}-channels"),
            held: format!("{prefix}-held"),
            #[cfg(feature = "admin")]
            waitlist: format!("{prefix}-waitlist"),
            #[cfg(feature = "admin")]
            sessions: format!("{prefix}-sessions"),
        }
    }
    /// Write an item unless one with its key is already there, which is left as it is.
    pub(super) async fn put_new(&self, table: &str, key: &str, item: Value) -> Result<(), StoreError> {
        match self.db.call(dynamo::Op::PutItem, json!({ "TableName": table, "Item": item, "ConditionExpression": "attribute_not_exists(#k)", "ExpressionAttributeNames": { "#k": key } })).await {
            Ok(_) => Ok(()),
            Err(e) if e.condition() => Ok(()),
            Err(e) => Err(e.into()),
        }
    }
    pub(super) fn key(channel: &str, k: &str) -> Value {
        json!({ "channel": s(channel), "k": s(k) })
    }
    /// The key of the item that holds a kept message itself, by the id the radio gave it.
    fn body(id: &str) -> String {
        format!("i#{id}")
    }
    /// Asking for a channel's line: its places, oldest first.
    fn line_ask(&self, channel: &str) -> Value {
        json!({ "TableName": self.held, "ConsistentRead": true, "KeyConditionExpression": "#c = :c AND begins_with(#k, :m)", "ExpressionAttributeNames": { "#c": "channel", "#k": "k" }, "ExpressionAttributeValues": { ":c": s(channel), ":m": s("m#") } })
    }
    /// A channel's line: the place of every message kept for it, oldest first, as (key, id, expires).
    pub(super) async fn line(&self, channel: &str) -> Result<Vec<(String, String, u64)>, StoreError> {
        let items = self.db.all(dynamo::Op::Query, self.line_ask(channel)).await?;
        Ok(items.iter().filter_map(place).collect())
    }
    /// Take a message out of the table without touching the count: for one that has outlived its time. One that
    /// could not be taken out is said; it is passed over all the same, and DynamoDB drops it in its time.
    pub(super) async fn drop_stale(&self, channel: &str, place: &str, id: &str) {
        let line = self.db.call(dynamo::Op::DeleteItem, json!({ "TableName": self.held, "Key": Self::key(channel, place) })).await;
        let body = self.db.call(dynamo::Op::DeleteItem, json!({ "TableName": self.held, "Key": Self::key(channel, &Self::body(id)), "ConditionExpression": "#at = :at", "ExpressionAttributeNames": { "#at": "at" }, "ExpressionAttributeValues": { ":at": s(place) } })).await;
        for failed in [line.err(), body.err().filter(|e| !e.condition())].into_iter().flatten() {
            eprintln!("airband-relay: a kept message past its time could not be removed: {failed}");
        }
    }
    /// The count ran high because DynamoDB removed old messages by itself: count the line and put that in its
    /// place, unless the count changed while we looked, in which case someone else's change stands.
    pub(super) async fn recount(&self, channel: &str) -> Result<(), StoreError> {
        let counter = self.db.call(dynamo::Op::GetItem, json!({ "TableName": self.held, "Key": Self::key(channel, "n"), "ConsistentRead": true })).await.map_err(StoreError::failed)?;
        let Some(was) = dynamo::number(&counter["Item"], "held") else { return Ok(()) };
        let (line, now) = (self.line(channel).await?, airband_core::clock::now_secs());
        let mut live = 0u64;
        for (place, id, expires) in &line {
            if in_time(*expires, now) {
                live += 1;
            } else {
                self.drop_stale(channel, place, id).await;
            }
        }
        if live != was {
            let ask = json!({ "TableName": self.held, "Key": Self::key(channel, "n"), "UpdateExpression": "SET #h = :live", "ConditionExpression": "#h = :was", "ExpressionAttributeNames": { "#h": "held" }, "ExpressionAttributeValues": { ":live": n(live), ":was": n(was) } });
            match self.db.call(dynamo::Op::UpdateItem, ask).await {
                Ok(_) => {}
                Err(e) if e.condition() => {}
                Err(e) => return Err(e.into()),
            }
        }
        Ok(())
    }
}

#[cfg(feature = "admin")]
#[async_trait::async_trait]
impl AdminStore for Dyn {
    #[cfg(test)]
    async fn join_waitlist(&self, email: &str) -> Result<(), StoreError> {
        self.put_new(&self.waitlist, "email", json!({ "email": s(email), "joined_at": n(airband_core::clock::now_secs()) })).await
    }
    async fn invited(&self, email: &str, how: Invited, at: u64) -> Result<(), StoreError> {
        let ask = json!({ "TableName": self.waitlist, "Key": { "email": s(email) }, "UpdateExpression": "SET #at = :at, #how = :how", "ConditionExpression": "attribute_exists(#e)",
            "ExpressionAttributeNames": { "#at": "invited_at", "#how": "invite", "#e": "email" }, "ExpressionAttributeValues": { ":at": n(at), ":how": s(how.name()) } });
        match self.db.call(dynamo::Op::UpdateItem, ask).await {
            Ok(_) => Ok(()),
            Err(e) if e.condition() => Err(StoreError::NotOnList),
            Err(e) => Err(e.into()),
        }
    }
    async fn waitlist(&self) -> Result<Vec<Request>, StoreError> {
        let ask = json!({ "TableName": self.waitlist, "ConsistentRead": true });
        self.db
            .all(dynamo::Op::Scan, ask)
            .await?
            .iter()
            .map(|item| {
                let (Some(email), Some(joined_at)) = (dynamo::text(item, "email"), dynamo::number(item, "joined_at")) else {
                    return Err(StoreError::Unreadable("an address on the waiting list has no email or no time".into()));
                };
                let invite = match (dynamo::text(item, "invite"), dynamo::number(item, "invited_at")) {
                    (None, None) => None,
                    (Some(how), Some(at)) => Some(Invite { how: invited_named(&how)?, at }),
                    _ => return Err(StoreError::Unreadable("an invite on record has its kind or its time and not both".into())),
                };
                Ok(Request { email, joined_at, invite })
            })
            .collect()
    }
    async fn session_start(&self, hash: &str, expires: u64) -> Result<(), StoreError> {
        // DynamoDB drops it by itself some time after `expires`; until then `session_live` passes over it
        self.db.call(dynamo::Op::PutItem, json!({ "TableName": self.sessions, "Item": { "hash": s(hash), "expires": n(expires) } })).await.map(|_| ()).map_err(StoreError::failed)
    }
    async fn session_live(&self, hash: &str, now: u64) -> Result<bool, StoreError> {
        let got = self.db.call(dynamo::Op::GetItem, json!({ "TableName": self.sessions, "Key": { "hash": s(hash) }, "ConsistentRead": true })).await.map_err(StoreError::failed)?;
        Ok(dynamo::number(&got["Item"], "expires").is_some_and(|until| in_time(until, now)))
    }
    async fn session_end(&self, hash: &str) -> Result<(), StoreError> {
        self.db.call(dynamo::Op::DeleteItem, json!({ "TableName": self.sessions, "Key": { "hash": s(hash) } })).await.map(|_| ()).map_err(StoreError::failed)
    }
}

#[async_trait::async_trait]
impl ChannelStore for Dyn {
    fn describe(&self) -> String {
        format!("the DynamoDB table {} in {}", self.channels, self.db.region())
    }
    async fn load(&self) -> Result<OnRecord, StoreError> {
        let items = self.db.all(dynamo::Op::Scan, json!({ "TableName": self.channels, "ConsistentRead": true })).await?;
        let (mut on_record, mut not_ours) = (OnRecord::default(), 0);
        for item in &items {
            match (dynamo::text(item, "channel"), dynamo::number(item, "closed"), dynamo::text(item, "pull_hash"), dynamo::text(item, "radio_hash")) {
                // closed: one closed before its radio's hash was kept with it has none
                (Some(channel), Some(_), _, Some(radio_hash)) => {
                    on_record.ended.insert(channel, radio_hash);
                }
                (Some(channel), None, Some(pull_hash), Some(radio_hash)) => {
                    on_record.open.insert(channel, Saved { pull_hash, radio_hash });
                }
                // not a record the relay wrote: passed over, and said
                _ => not_ours += 1,
            }
        }
        if not_ours > 0 {
            eprintln!("airband-relay: {not_ours} item(s) in {} are not channels the relay wrote, and were passed over", self.channels);
        }
        Ok(on_record)
    }
    async fn remove(&self, channel: &str, radio_hash: &str) -> Result<(), StoreError> {
        // the channel's item becomes a closed one, with nothing of its tower's in it: never opened again. Its
        // radio's hash stays, so the radio is told its pairing was ended
        self.db.call(dynamo::Op::PutItem, json!({ "TableName": self.channels, "Item": { "channel": s(channel), "closed": n(airband_core::clock::now_secs()), "radio_hash": s(radio_hash) } })).await.map_err(StoreError::failed)?;
        // what was kept for it goes too: its count, its line and the messages themselves
        let ask = json!({ "TableName": self.held, "ConsistentRead": true, "KeyConditionExpression": "#c = :c", "ProjectionExpression": "#c, #k", "ExpressionAttributeNames": { "#c": "channel", "#k": "k" }, "ExpressionAttributeValues": { ":c": s(channel) } });
        for item in self.db.all(dynamo::Op::Query, ask).await? {
            let Some(k) = dynamo::text(&item, "k") else { continue };
            self.db.call(dynamo::Op::DeleteItem, json!({ "TableName": self.held, "Key": Self::key(channel, &k) })).await.map_err(|e| format!("the channel is forgotten, but what was kept for it could not all be removed: {e}"))?;
        }
        Ok(())
    }
    async fn add(&self, channel: &str, pull_hash: &str, radio_hash: &str) -> Result<Added, StoreError> {
        self.put_new(&self.channels, "channel", json!({ "channel": s(channel), "pull_hash": s(pull_hash), "radio_hash": s(radio_hash), "created_at": n(airband_core::clock::now_secs()) })).await?;
        // what is on record now: this tower's, the one that was first, or a closed one
        let got = self.db.call(dynamo::Op::GetItem, json!({ "TableName": self.channels, "Key": { "channel": s(channel) }, "ConsistentRead": true })).await.map_err(StoreError::failed)?;
        let item = &got["Item"];
        if dynamo::number(item, "closed").is_some() {
            return Ok(Added::Closed);
        }
        match (dynamo::text(item, "pull_hash"), dynamo::text(item, "radio_hash")) {
            (Some(pull_hash), Some(radio_hash)) => Ok(Added::Open(Saved { pull_hash, radio_hash })),
            _ => Err(StoreError::Unreadable("the channel's record could not be read back".into())),
        }
    }
    async fn hold(&self, channel: &str, id: &str, sealed: &[u8], most: usize) -> Result<Held, StoreError> {
        // the parts of the one transaction a message is kept by, each a condition for one of plan_hold's facts
        #[derive(Clone, Copy, PartialEq)]
        enum Part {
            /// kept once: only if nothing is there under this id, or what is there has outlived its time
            Body,
            Place,
            /// only while the channel has fewer than it may; the count lasts as long as what it counts
            Count,
            /// only while its tower has not closed it
            Open,
        }
        for attempt in 0..2 {
            let (now, place) = (airband_core::clock::now_secs(), format!("m#{:013}#{id}", next_ms()));
            let expires = n(expires(now));
            let tx = Transaction::new()
                .part(Part::Body, json!({ "Put": { "TableName": self.held, "Item": { "channel": s(channel), "k": s(&Self::body(id)), "at": s(&place), "sealed": b(sealed), "expires": expires },
                    "ConditionExpression": "attribute_not_exists(#k) OR #e <= :now", "ExpressionAttributeNames": { "#k": "k", "#e": "expires" }, "ExpressionAttributeValues": { ":now": n(now) } } }))
                .part(Part::Place, json!({ "Put": { "TableName": self.held, "Item": { "channel": s(channel), "k": s(&place), "id": s(id), "expires": expires } } }))
                .part(Part::Count, json!({ "Update": { "TableName": self.held, "Key": Self::key(channel, "n"), "UpdateExpression": "ADD #h :one SET #e = :expires",
                    "ConditionExpression": "attribute_not_exists(#h) OR #h < :most", "ExpressionAttributeNames": { "#h": "held", "#e": "expires" }, "ExpressionAttributeValues": { ":one": n(1), ":most": n(most as u64), ":expires": expires } } }))
                .part(Part::Open, json!({ "ConditionCheck": { "TableName": self.channels, "Key": { "channel": s(channel) }, "ConditionExpression": "attribute_not_exists(#x)", "ExpressionAttributeNames": { "#x": "closed" } } }));
            let failed = match self.db.transact(&tx).await {
                Ok(()) => return Ok(Held::Kept),
                Err(failed) => failed,
            };
            let facts = HoldFacts { closed: tx.refused(&failed, Part::Open), kept_already: tx.refused(&failed, Part::Body), room: !tx.refused(&failed, Part::Count) };
            match plan_hold(facts) {
                HoldPlan::Answer(Held::Full) if attempt == 0 => self.recount(channel).await?,
                HoldPlan::Answer(held) => return Ok(held),
                // no part's condition failed: it failed for another reason
                HoldPlan::Keep => return Err(failed.into()),
            }
        }
        Ok(Held::Full)
    }
    async fn held_next(&self, channel: &str) -> Result<Option<(String, Vec<u8>)>, StoreError> {
        let mut ask = self.line_ask(channel);
        ask["Limit"] = 20.into();
        let mut pages = Pages::new(dynamo::Op::Query, ask);
        while let Some(items) = pages.next(&self.db).await? {
            let now = airband_core::clock::now_secs();
            for item in &items {
                let Some((place, id, expires)) = place(item) else { continue };
                // past its time and not yet removed: as good as gone
                if !in_time(expires, now) {
                    continue;
                }
                let kept = self.db.call(dynamo::Op::GetItem, json!({ "TableName": self.held, "Key": Self::key(channel, &Self::body(&id)), "ConsistentRead": true })).await.map_err(StoreError::failed)?;
                match dynamo::bytes(&kept["Item"], "sealed").filter(|_| dynamo::text(&kept["Item"], "at").as_deref() == Some(place.as_str())) {
                    Some(sealed) => return Ok(Some((id, sealed))),
                    // a place in line with no message behind it: taken already, or half removed
                    None => self.drop_stale(channel, &place, &id).await,
                }
            }
        }
        Ok(None)
    }
    async fn held_done(&self, channel: &str, id: &str) -> Result<(), StoreError> {
        let kept = self.db.call(dynamo::Op::GetItem, json!({ "TableName": self.held, "Key": Self::key(channel, &Self::body(id)), "ConsistentRead": true, "ProjectionExpression": "#at", "ExpressionAttributeNames": { "#at": "at" } })).await.map_err(StoreError::failed)?;
        let Some(place) = dynamo::text(&kept["Item"], "at") else { return Ok(()) };
        #[derive(Clone, Copy, PartialEq)]
        enum Part {
            Body,
            Place,
            Count,
        }
        let tx = Transaction::new()
            .part(Part::Body, json!({ "Delete": { "TableName": self.held, "Key": Self::key(channel, &Self::body(id)), "ConditionExpression": "#at = :at", "ExpressionAttributeNames": { "#at": "at" }, "ExpressionAttributeValues": { ":at": s(&place) } } }))
            .part(Part::Place, json!({ "Delete": { "TableName": self.held, "Key": Self::key(channel, &place) } }))
            .part(Part::Count, json!({ "Update": { "TableName": self.held, "Key": Self::key(channel, "n"), "UpdateExpression": "ADD #h :less", "ConditionExpression": "#h > :none", "ExpressionAttributeNames": { "#h": "held" }, "ExpressionAttributeValues": { ":less": { "N": "-1" }, ":none": n(0) } } }));
        match self.db.transact(&tx).await {
            Ok(()) => Ok(()),
            // someone took it first
            Err(e) if tx.refused(&e, Part::Body) => Ok(()),
            // the count was already nothing: take the message away all the same
            Err(e) if tx.refused(&e, Part::Count) => {
                self.drop_stale(channel, &place, id).await;
                Ok(())
            }
            Err(e) => Err(e.into()),
        }
    }
    #[cfg(test)]
    async fn outlive(&self, channel: &str, id: &str) {
        let kept = self.db.call(dynamo::Op::GetItem, json!({ "TableName": self.held, "Key": Self::key(channel, &Self::body(id)), "ConsistentRead": true })).await.unwrap();
        let place = dynamo::text(&kept["Item"], "at").unwrap();
        for k in [Self::body(id), place] {
            self.db.call(dynamo::Op::UpdateItem, json!({ "TableName": self.held, "Key": Self::key(channel, &k), "UpdateExpression": "SET #e = :old", "ExpressionAttributeNames": { "#e": "expires" }, "ExpressionAttributeValues": { ":old": n(1) } })).await.unwrap();
        }
    }
}
