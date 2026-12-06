//! The relay's records kept in a folder on its own disk: `channels.json`, `closed.json` (the channels their
//! towers closed, each with its radio's token hash), `waitlist.json` (each address given, when, and its
//! TestFlight invite once sent), `sessions.json` (the admin page's sign-ins by their hashes), and under `held/`
//! one folder per channel with its kept messages and their list. For a relay run on a machine with a disk.
use super::*;
use std::path::Path;

/// One change to a folder's channel list or waiting list at a time: two towers opening at once must not each read
/// the list and write it back without the other's channel.
static LISTS: std::sync::Mutex<()> = std::sync::Mutex::new(());
/// One change to a channel's list of kept messages at a time: two requests for one channel must not each read it
/// and write it.
static HELD: std::sync::Mutex<()> = std::sync::Mutex::new(());

use airband_core::schema::{Speaks, Versioned};
use airband_io::kept::Keepable;

/// channels.json (`airband.kept.channels/1`): each channel's [`Saved`]. Version 0, from before versions, was the
/// map alone.
#[derive(Default, serde::Serialize, serde::Deserialize)]
struct Channels {
    channels: HashMap<String, Saved>,
}
impl Versioned for Channels {
    const SPEAKS: Speaks = Speaks { name: "airband.kept.channels", oldest: 0, newest: 1 };
}
impl Keepable for Channels {
    fn older(_: u32, kept: serde_json::Value) -> serde_json::Result<Self> {
        Ok(Channels { channels: serde_json::from_value(kept)? })
    }
}
/// channels.json: each channel's [`Saved`]. A file that is there but cannot be read is an error, never "no
/// channels": taken for empty, the next change would write that back and lose every pairing. So is one a newer
/// relay kept: this one writes nothing over it.
fn read_channels(dir: &Path) -> Result<HashMap<String, Saved>, StoreError> {
    airband_io::kept::read::<Channels>(&dir.join("channels.json")).map(|c| c.unwrap_or_default().channels).map_err(StoreError::Unreadable)
}
fn write_channels(dir: &Path, all: &HashMap<String, Saved>) -> Result<(), StoreError> {
    let file = dir.join("channels.json");
    airband_io::kept::save(&file, &Channels { channels: all.clone() }).map_err(|e| StoreError::Failed(format!("cannot save {}: {e}", file.display())))
}
/// Every channel its tower closed, with the hash of its radio's token: none for one closed before that was kept.
type Closed = std::collections::BTreeMap<String, Option<String>>;
/// closed.json (`airband.kept.closed/1`): every channel its tower closed. Version 0, from before versions, was the
/// map alone, or, as it was written before the hash was kept, a list of the names alone.
#[derive(Default, serde::Serialize, serde::Deserialize)]
struct ClosedRecord {
    closed: Closed,
}
impl Versioned for ClosedRecord {
    const SPEAKS: Speaks = Speaks { name: "airband.kept.closed", oldest: 0, newest: 1 };
}
impl Keepable for ClosedRecord {
    fn older(_: u32, kept: serde_json::Value) -> serde_json::Result<Self> {
        #[derive(serde::Deserialize)]
        #[serde(untagged)]
        enum Before {
            Radios(Closed),
            Names(std::collections::BTreeSet<String>),
        }
        Ok(ClosedRecord {
            closed: match serde_json::from_value(kept)? {
                Before::Radios(closed) => closed,
                Before::Names(names) => names.into_iter().map(|c| (c, None)).collect(),
            },
        })
    }
}
/// closed.json: every channel its tower closed. Read the same way: unreadable is an error, never "none closed".
fn read_closed(dir: &Path) -> Result<Closed, StoreError> {
    airband_io::kept::read::<ClosedRecord>(&dir.join("closed.json")).map(|c| c.unwrap_or_default().closed).map_err(StoreError::Unreadable)
}

/// What a channel's folder keeps, in the order it came: each by the number it is kept under and the id the
/// radio gave it. Written whole (`kept`), so what is kept is read from here and never worked out from the names
/// of the files, and a half-written file in the folder counts for nothing. `held/<channel>/list.json`
/// (`airband.kept.held/1`); version 0, from before versions, has the same shape.
#[derive(Default, serde::Serialize, serde::Deserialize)]
pub(super) struct HeldList {
    pub(super) items: Vec<HeldItem>,
}
impl Versioned for HeldList {
    const SPEAKS: Speaks = Speaks { name: "airband.kept.held", oldest: 0, newest: 1 };
}
impl Keepable for HeldList {}
#[derive(serde::Serialize, serde::Deserialize)]
pub(super) struct HeldItem {
    pub(super) seq: u64,
    pub(super) id: String,
    /// When it was kept, in seconds since 1970: what a tower never came back for is dropped after a while.
    pub(super) at: u64,
}

pub(super) fn held_dir(dir: &Path, channel: &str) -> PathBuf {
    dir.join("held").join(channel)
}
/// A channel's list. One that cannot be read is moved aside and said, and the channel starts again with
/// nothing kept, so it is never refused for ever; only one that cannot even be moved aside is an error, left
/// as it is.
pub(super) fn held_list(held: &Path) -> Result<HeldList, StoreError> {
    let (list, _, loaded) = airband_io::kept::Keeper::open::<HeldList>(Some(held.join("list.json")));
    let channel = held.file_name().map(|c| c.to_string_lossy().to_string()).unwrap_or_default();
    match loaded {
        // one a newer relay kept is refused, as one that cannot be moved aside is: nothing is written over it
        airband_io::kept::Loaded::LeftInPlace { why } | airband_io::kept::Loaded::Newer { why, .. } => Err(StoreError::Unreadable(why)),
        airband_io::kept::Loaded::SetAside { why } => {
            eprintln!("airband-relay: the list of kept messages on a channel could not be read; it starts again: {}", crate::state::masked(&why, &channel));
            // the bodies it named can never be handed over now: they go, and the next ones start at 1 again
            for body in airband_io::files::entries(held).map_err(StoreError::failed)? {
                if body.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.parse::<u64>().is_ok())
                    && let Err(e) = airband_io::files::remove(&body)
                {
                    eprintln!("airband-relay: a kept message that can no longer be handed over could not be removed: {}", crate::state::masked(&e.to_string(), &channel));
                }
            }
            Ok(list)
        }
        airband_io::kept::Loaded::Fresh | airband_io::kept::Loaded::Read => Ok(list),
    }
}
impl HeldItem {
    /// Still within the time a kept message waits for its tower.
    fn fresh(&self, now: u64) -> bool {
        in_time(expires(self.at), now)
    }
}

/// Take out of a channel's list every message `out` picks, keep the list, then remove their bodies. Nothing,
/// and nothing written, when it picks none.
fn drop_from(held: &Path, list: &mut HeldList, out: impl Fn(&HeldItem) -> bool) -> Result<(), StoreError> {
    let gone: Vec<u64> = list.items.iter().filter(|h| out(h)).map(|h| h.seq).collect();
    if gone.is_empty() {
        return Ok(());
    }
    list.items.retain(|h| !gone.contains(&h.seq));
    held_keep(held, list)?;
    gone.iter().for_each(|seq| remove_body(held, *seq));
    Ok(())
}

/// Remove a kept message's body once the list no longer names it. One that cannot be removed is said: it
/// counts for nothing, as the list is what is read, but it takes room on the disk.
fn remove_body(held: &Path, seq: u64) {
    if let Err(e) = airband_io::files::remove(&held.join(seq.to_string())) {
        eprintln!("airband-relay: a kept message's body could not be removed: {e}");
    }
}
pub(super) fn held_keep(held: &Path, list: &HeldList) -> Result<(), StoreError> {
    airband_io::kept::save(&held.join("list.json"), list).map_err(StoreError::failed)
}

fn load(dir: &Path) -> Result<OnRecord, StoreError> {
    // one closed whose record could not then be forgotten is closed all the same
    let closed = read_closed(dir)?;
    let open = read_channels(dir)?.into_iter().filter(|(c, _)| !closed.contains_key(c)).collect();
    Ok(OnRecord { open, ended: closed.into_iter().filter_map(|(c, radio)| Some((c, radio?))).collect() })
}
#[cfg(feature = "admin")]
mod admin_records {
use super::*;

/// One address in waitlist.json.
#[derive(serde::Serialize, serde::Deserialize)]
struct Entry {
    joined_at: u64,
    invite: Option<Invite>,
}
type Waitlist = std::collections::BTreeMap<String, Entry>;
/// waitlist.json (`airband.kept.waitlist/1`): each address and its entry. Version 0, from before versions, was
/// the map alone.
#[derive(Default, serde::Serialize, serde::Deserialize)]
struct WaitlistFile {
    waitlist: Waitlist,
}
impl Versioned for WaitlistFile {
    const SPEAKS: Speaks = Speaks { name: "airband.kept.waitlist", oldest: 0, newest: 1 };
}
impl Keepable for WaitlistFile {
    fn older(_: u32, kept: serde_json::Value) -> serde_json::Result<Self> {
        Ok(WaitlistFile { waitlist: serde_json::from_value(kept)? })
    }
}
/// waitlist.json: not there yet is an empty list; there and unreadable is an error, never written over as empty.
fn read_waitlist(dir: &Path) -> Result<Waitlist, StoreError> {
    airband_io::kept::read::<WaitlistFile>(&dir.join("waitlist.json")).map(|w| w.unwrap_or_default().waitlist).map_err(StoreError::Unreadable)
}
/// Saved so only its owner can read it: it is people's email addresses.
fn write_waitlist(dir: &Path, all: Waitlist) -> Result<(), StoreError> {
    let file = dir.join("waitlist.json");
    let bytes = airband_io::kept::encode(&WaitlistFile { waitlist: all }).map_err(StoreError::Failed)?;
    airband_io::files::write_private(&file, bytes).map_err(|e| StoreError::Failed(format!("cannot save {}: {e}", file.display())))
}
#[cfg(test)]
pub(super) fn join_waitlist(dir: &Path, email: &str) -> Result<(), StoreError> {
    let _one = held(&LISTS);
    let mut all = read_waitlist(dir)?;
    if all.contains_key(email) {
        return Ok(());
    }
    all.insert(email.to_string(), Entry { joined_at: airband_core::clock::now_secs(), invite: None });
    write_waitlist(dir, all)
}
pub(super) fn invited(dir: &Path, email: &str, how: Invited, at: u64) -> Result<(), StoreError> {
    let _one = held(&LISTS);
    let mut all = read_waitlist(dir)?;
    let Some(entry) = all.get_mut(email) else { return Err(StoreError::NotOnList) };
    entry.invite = Some(Invite { how, at });
    write_waitlist(dir, all)
}
pub(super) fn waitlist(dir: &Path) -> Result<Vec<Request>, StoreError> {
    let _one = held(&LISTS);
    Ok(read_waitlist(dir)?.into_iter().map(|(email, e)| Request { email, joined_at: e.joined_at, invite: e.invite }).collect())
}
/// sessions.json: each admin sign-in's hash and when it runs out. Read the same way as the lists.
type Sessions = std::collections::BTreeMap<String, u64>;
/// sessions.json (`airband.kept.sessions/1`). Version 0, from before versions, was the map alone.
#[derive(Default, serde::Serialize, serde::Deserialize)]
struct SessionsFile {
    sessions: Sessions,
}
impl Versioned for SessionsFile {
    const SPEAKS: Speaks = Speaks { name: "airband.kept.sessions", oldest: 0, newest: 1 };
}
impl Keepable for SessionsFile {
    fn older(_: u32, kept: serde_json::Value) -> serde_json::Result<Self> {
        Ok(SessionsFile { sessions: serde_json::from_value(kept)? })
    }
}
fn read_sessions(dir: &Path) -> Result<Sessions, StoreError> {
    airband_io::kept::read::<SessionsFile>(&dir.join("sessions.json")).map(|s| s.unwrap_or_default().sessions).map_err(StoreError::Unreadable)
}
fn write_sessions(dir: &Path, all: &Sessions) -> Result<(), StoreError> {
    let file = dir.join("sessions.json");
    let bytes = airband_io::kept::encode(&SessionsFile { sessions: all.clone() }).map_err(StoreError::Failed)?;
    airband_io::files::write_private(&file, bytes).map_err(|e| StoreError::Failed(format!("cannot save {}: {e}", file.display())))
}
pub(super) fn session_start(dir: &Path, hash: &str, expires: u64) -> Result<(), StoreError> {
    let _one = held(&LISTS);
    let mut all = read_sessions(dir)?;
    // the ones that have run out go whenever one is added
    let now = airband_core::clock::now_secs();
    all.retain(|_, until| in_time(*until, now));
    all.insert(hash.to_string(), expires);
    write_sessions(dir, &all)
}
pub(super) fn session_live(dir: &Path, hash: &str, now: u64) -> Result<bool, StoreError> {
    let _one = held(&LISTS);
    Ok(read_sessions(dir)?.get(hash).is_some_and(|until| in_time(*until, now)))
}
pub(super) fn session_end(dir: &Path, hash: &str) -> Result<(), StoreError> {
    let _one = held(&LISTS);
    let mut all = read_sessions(dir)?;
    if all.remove(hash).is_some() {
        write_sessions(dir, &all)?;
    }
    Ok(())
}
}

fn remove(dir: &Path, channel: &str, radio_hash: &str) -> Result<(), StoreError> {
    let _one = held(&LISTS);
    // closed on record first: a tower still pulling is refused from here on, even if the rest fails
    let mut closed = read_closed(dir)?;
    let radio = Some(radio_hash.to_string());
    if closed.insert(channel.to_string(), radio.clone()) != Some(radio) {
        let file = dir.join("closed.json");
        airband_io::kept::save(&file, &ClosedRecord { closed: closed.clone() }).map_err(|e| StoreError::Failed(format!("cannot save {}: {e}", file.display())))?;
    }
    let mut all = read_channels(dir)?;
    if all.remove(channel).is_some() {
        write_channels(dir, &all)?;
    }
    // what was kept for it goes too, under the lock every keeping takes, which then finds it closed
    let _held = held(&HELD);
    airband_io::files::remove_folder(&held_dir(dir, channel)).map_err(|e| StoreError::Failed(format!("the channel is closed, but what was kept for it could not be removed: {e}")))
}
fn add(dir: &Path, channel: &str, pull_hash: &str, radio_hash: &str) -> Result<Added, StoreError> {
    let _one = held(&LISTS);
    if read_closed(dir)?.contains_key(channel) {
        return Ok(Added::Closed);
    }
    let mut all = read_channels(dir)?;
    if let Some(on_record) = all.get(channel) {
        return Ok(Added::Open(on_record.clone()));
    }
    let saved = Saved { pull_hash: pull_hash.into(), radio_hash: radio_hash.into() };
    all.insert(channel.into(), saved.clone());
    write_channels(dir, &all).map(|()| Added::Open(saved))
}
fn hold(dir: &Path, channel: &str, id: &str, sealed: &[u8], most: usize) -> Result<Held, StoreError> {
    let _one = held(&HELD);
    if read_closed(dir)?.contains_key(channel) {
        return Ok(Held::Closed);
    }
    let held = held_dir(dir, channel);
    airband_io::files::make_folder(&held).map_err(StoreError::failed)?;
    let mut list = held_list(&held)?;
    let now = airband_core::clock::now_secs();
    let kept_already = list.items.iter().any(|h| h.id == id && h.fresh(now));
    if !kept_already {
        // the same id, kept before and past its time: it goes, and this one is kept as new, as every store does
        drop_from(&held, &mut list, |h| h.id == id)?;
    }
    let room = list.items.iter().filter(|h| h.fresh(now)).count() < most;
    if let HoldPlan::Answer(held) = plan_hold(HoldFacts { closed: false, kept_already, room }) {
        return Ok(held);
    }
    // in the order they came: a number that only goes up
    let seq = list.items.iter().map(|h| h.seq).max().map_or(1, |n| n + 1);
    airband_io::files::write_atomic(&held.join(seq.to_string()), sealed).map_err(StoreError::failed)?;
    list.items.push(HeldItem { seq, id: id.to_string(), at: now });
    held_keep(&held, &list).map(|_| Held::Kept)
}
fn held_next(dir: &Path, channel: &str) -> Result<Option<(String, Vec<u8>)>, StoreError> {
    let _one = held(&HELD);
    let held = held_dir(dir, channel);
    let mut list = held_list(&held)?;
    list.items.sort_by_key(|h| h.seq);
    let now = airband_core::clock::now_secs();
    // what is past its time is passed over, as every store does; an entry whose message is not there
    // (its file was lost) is dropped from the list and said, so the channel does not stop at it for ever
    let mut lost = Vec::new();
    let mut found = None;
    for item in list.items.iter().filter(|h| h.fresh(now)) {
        match airband_io::files::read_bytes(&held.join(item.seq.to_string())) {
            Ok(Some(sealed)) => {
                found = Some((item.id.clone(), sealed));
                break;
            }
            Ok(None) => lost.push(item.seq),
            Err(e) => return Err(StoreError::failed(e)),
        }
    }
    if !lost.is_empty() {
        eprintln!("airband-relay: {} kept message(s) on a channel had no body and were dropped from its list", lost.len());
        // the one found is still handed over: a list that cannot be written now is tidied next time
        if let Err(e) = drop_from(&held, &mut list, |h| lost.contains(&h.seq)) {
            eprintln!("airband-relay: the list of kept messages on a channel could not be tidied: {}", crate::state::masked(&e.to_string(), channel));
        }
    }
    Ok(found)
}
fn held_done(dir: &Path, channel: &str, id: &str) -> Result<(), StoreError> {
    let _one = held(&HELD);
    let held = held_dir(dir, channel);
    let mut list = held_list(&held)?;
    drop_from(&held, &mut list, |h| h.id == id)
}
fn held_purge(dir: &Path) -> Result<(), StoreError> {
    let _one = held(&HELD);
    // a held folder that is not there has nothing in it; one that cannot be read is said. One channel that
    // cannot be cleared does not stop the rest from being cleared.
    let channels = airband_io::files::entries(&dir.join("held")).map_err(|e| StoreError::Failed(format!("cannot read the kept messages' folder: {e}")))?;
    let now = airband_core::clock::now_secs();
    let mut failed = 0;
    for held in channels {
        if held_list(&held).and_then(|mut list| drop_from(&held, &mut list, |h| !h.fresh(now))).is_err() {
            failed += 1;
        }
    }
    if failed == 0 { Ok(()) } else { Err(StoreError::Failed(format!("{failed} channel(s) could not be cleared of old kept messages"))) }
}

/// The folder store: the jobs above, for a relay with a disk.
#[derive(Clone)]
pub(crate) struct Folder {
    pub(crate) dir: PathBuf,
}

#[cfg(feature = "admin")]
#[async_trait::async_trait]
impl AdminStore for Folder {
    #[cfg(test)]
    async fn join_waitlist(&self, email: &str) -> Result<(), StoreError> {
        admin_records::join_waitlist(&self.dir, email)
    }
    async fn invited(&self, email: &str, how: Invited, at: u64) -> Result<(), StoreError> {
        admin_records::invited(&self.dir, email, how, at)
    }
    async fn waitlist(&self) -> Result<Vec<Request>, StoreError> {
        admin_records::waitlist(&self.dir)
    }
    async fn session_start(&self, hash: &str, expires: u64) -> Result<(), StoreError> {
        admin_records::session_start(&self.dir, hash, expires)
    }
    async fn session_live(&self, hash: &str, now: u64) -> Result<bool, StoreError> {
        admin_records::session_live(&self.dir, hash, now)
    }
    async fn session_end(&self, hash: &str) -> Result<(), StoreError> {
        admin_records::session_end(&self.dir, hash)
    }
}

#[async_trait::async_trait]
impl ChannelStore for Folder {
    fn describe(&self) -> String {
        format!("the folder {}", self.dir.display())
    }
    async fn load(&self) -> Result<OnRecord, StoreError> {
        load(&self.dir)
    }
    async fn remove(&self, channel: &str, radio_hash: &str) -> Result<(), StoreError> {
        remove(&self.dir, channel, radio_hash)
    }
    async fn add(&self, channel: &str, pull_hash: &str, radio_hash: &str) -> Result<Added, StoreError> {
        add(&self.dir, channel, pull_hash, radio_hash)
    }
    async fn hold(&self, channel: &str, id: &str, sealed: &[u8], most: usize) -> Result<Held, StoreError> {
        hold(&self.dir, channel, id, sealed, most)
    }
    async fn held_next(&self, channel: &str) -> Result<Option<(String, Vec<u8>)>, StoreError> {
        held_next(&self.dir, channel)
    }
    async fn held_done(&self, channel: &str, id: &str) -> Result<(), StoreError> {
        held_done(&self.dir, channel, id)
    }
    async fn held_purge(&self) -> Result<(), StoreError> {
        held_purge(&self.dir)
    }
    #[cfg(test)]
    async fn outlive(&self, channel: &str, id: &str) {
        let held = held_dir(&self.dir, channel);
        let mut list = held_list(&held).unwrap();
        list.items.iter_mut().filter(|h| h.id == id).for_each(|h| h.at = 1);
        held_keep(&held, &list).unwrap();
    }
}
