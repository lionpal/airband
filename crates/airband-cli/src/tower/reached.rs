//! Which paired radios have reached this tower: a pairing is made when its code is shown, and is in use only
//! once a radio has opened with it. Kept, so it is still known after a restart.
use super::*;
use std::collections::BTreeSet;

pub(crate) struct Reached {
    store: Arc<Store>,
    /// The radios, by their channel ([`push::channel_of`]).
    radios: Mutex<BTreeSet<String>>,
}

impl Reached {
    pub(super) fn load(store: &Arc<Store>) -> Result<Reached, String> {
        Ok(Reached { store: store.clone(), radios: Mutex::new(store.reached()?) })
    }
    /// A request of this radio's was let in.
    pub(super) fn by(&self, radio: &str) {
        let mut radios = self.radios.lock().unwrap();
        if radios.insert(radio.to_string()) {
            self.store.save_reached(&radios);
        }
    }
    pub(super) fn has(&self, pairing: &config::PairedRadio) -> bool {
        push::channel_of(pairing).is_some_and(|c| self.radios.lock().unwrap().contains(&c))
    }
}
