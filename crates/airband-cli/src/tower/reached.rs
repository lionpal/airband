//! Which paired radios have reached this tower: a pairing is made when its code is shown, and is in use only
//! once a radio has opened with it. Kept, so it is still known after a restart.
use super::*;
use std::collections::BTreeSet;

pub(crate) struct Reached {
    keeper: super::saver::Keeper,
    /// The radios, by their channel ([`push::channel_of`]).
    radios: Mutex<BTreeSet<String>>,
    /// The version of the radio protocol each last spoke, by the same: what another copy of airband must still
    /// read before it takes this tower's place ([`unanswered`]).
    spoken: Mutex<std::collections::BTreeMap<String, u32>>,
    /// When each was last heard from, in seconds since 1970, since this tower started: for his list of clients.
    lately: Mutex<std::collections::HashMap<String, u64>>,
}

impl Reached {
    pub(super) fn load(store: &Store, keeper: super::saver::Keeper) -> Result<Reached, String> {
        Ok(Reached { keeper, radios: Mutex::new(store.reached()?), spoken: Mutex::new(store.spoken()?), lately: Mutex::default() })
    }
    /// The version this radio last spoke.
    #[cfg(test)]
    pub(super) fn spoken_by(&self, radio: &str) -> Option<u32> {
        crate::lock::held(&self.spoken).get(radio).copied()
    }
    /// A request of this radio's was in this version of the radio protocol.
    pub(super) fn spoke(&self, radio: &str, version: u32) {
        let mut spoken = crate::lock::held(&self.spoken);
        if spoken.insert(radio.to_string(), version) != Some(version) {
            self.keeper.keep("spoken", &*spoken);
        }
    }
    /// A request of this radio's came now.
    pub(super) fn seen(&self, radio: &str) {
        crate::lock::held(&self.lately).insert(radio.to_string(), airband_core::clock::now_secs());
    }
    /// When this radio was last heard from, since this tower started.
    pub(super) fn seen_at(&self, radio: &str) -> Option<u64> {
        crate::lock::held(&self.lately).get(radio).copied()
    }
    /// A request of this radio's was let in.
    pub(super) fn by(&self, radio: &str) {
        let mut radios = crate::lock::held(&self.radios);
        if radios.insert(radio.to_string()) {
            self.keeper.keep("reached", &*radios);
        }
    }
    pub(super) fn has(&self, pairing: &config::PairedRadio) -> bool {
        push::channel_of(pairing).is_some_and(|c| crate::lock::held(&self.radios).contains(&c))
    }
}

/// The versions of the radio protocol his paired radios last spoke that this build does not read, each with
/// the radio's name: a tower of this build could not talk to them. Read from the database of the tower that is
/// running, if any, before this build takes its place.
pub(crate) fn unanswered(cfg: &config::Config) -> Result<Vec<(String, u32)>, String> {
    Ok(spoken(cfg)?.into_iter().filter(|(_, v)| !airband_core::radio::SPEAKS.reads(*v)).collect())
}

/// The version of the radio protocol each paired radio last spoke, with its name, as the database keeps it: what
/// another build must still read before it takes this one's place (an update, `airband install`).
pub(crate) fn spoken(cfg: &config::Config) -> Result<Vec<(String, u32)>, String> {
    let spoken = Store::spoken_in(&config::dir().join("airband.db"))?;
    Ok(cfg.pairings.iter().filter_map(|r| push::channel_of(r).and_then(|c| spoken.get(&c)).map(|v| (r.name.clone(), *v))).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_paired_phone_that_last_spoke_a_version_this_build_does_not_read_is_named() {
        let home = std::env::temp_dir().join(format!("airband-spoken-{}", crate::config::random_hex(6)));
        std::fs::create_dir_all(home.join(".airband")).unwrap();
        crate::config::tests_home::set(home.clone());
        let secret = |n: &str| n.repeat(64);
        let cfg: config::Config = serde_json::from_value(serde_json::json!({ "pairings": [{ "name": "old phone", "secret": secret("a") }, { "name": "new phone", "secret": secret("b") }] })).unwrap();
        // no tower has run here: nothing is in the way
        assert_eq!(unanswered(&cfg).unwrap(), []);
        let path = config::dir().join("airband.db");
        drop(Store::open(&path).unwrap());
        let channel = |s: &str| airband_core::relay::Keys::derive(s).unwrap().channel;
        let oldest = airband_core::radio::SPEAKS.oldest;
        let spoken = serde_json::json!({ channel(&secret("a")): oldest - 1, channel(&secret("b")): oldest, "a radio no longer paired": 1 });
        rusqlite::Connection::open(&path).unwrap().execute("insert into state (key, value) values ('spoken', ?1)", [spoken.to_string()]).unwrap();
        assert_eq!(unanswered(&cfg).unwrap(), [("old phone".to_string(), oldest - 1)]);
        let _ = std::fs::remove_dir_all(home);
    }
}
