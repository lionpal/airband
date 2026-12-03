//! Which paired radios have reached this tower: a pairing is made when its code is shown, and is in use only
//! once a radio has opened with it. Kept, so it is still known after a restart.
use super::*;
use std::collections::BTreeSet;

pub(crate) struct Reached {
    keeper: super::saver::Keeper,
    /// The radios, by their channel ([`push::channel_of`]).
    radios: Mutex<BTreeSet<String>>,
}

impl Reached {
    pub(super) fn load(store: &Store, keeper: super::saver::Keeper) -> Result<Reached, String> {
        Ok(Reached { keeper, radios: Mutex::new(store.reached()?) })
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
