//! His computers introduced to each other, so an agent on one can ask an agent on another (`airband.peer/1`).
//! The phone is where both computers are paired, so it is what vouches for each to the other: it makes a secret
//! for the two of them alone and gives it to each over the sealed channel it already has with that computer.
//! The secret is never shown, logged or kept on the phone. The threads between them are shown in a later
//! version; this is the introduction alone.
use super::*;

#[uniffi::export]
impl Desk {
    /// Introduce two of his computers to each other, by their [`DeskComputer::id`]s. Both have to be answering;
    /// one whose airband is too old for this says so. Introducing the same two again gives them a new secret.
    /// Blocks: call it off the main thread.
    pub fn introduce_computers(&self, a: String, b: String) -> Result<(), RadioError> {
        let (a, b) = (StationId::new(a), StationId::new(b));
        if a == b {
            return Err(crate::choices::told("Choose two different computers."));
        }
        let (radio_a, _) = self.station_of(Some(&a))?;
        let (radio_b, _) = self.station_of(Some(&b))?;
        let (name_a, name_b) = {
            let state = self.shared.state.lock().unwrap();
            (state.computer_name(&a), state.computer_name(&b))
        };
        let secret = airband_core::encode::random_hex(32);
        let (to_a, to_b) = airband_core::peer::introductions(&secret, (&name_a, radio_a.link.relay()), (&name_b, radio_b.link.relay()));
        radio_a.peer(&to_a)?;
        // the first took it and the second did not: the first is told to forget it, so neither keeps half a pair
        if let Err(e) = radio_b.peer(&to_b) {
            if let Some(pair) = airband_core::peer::pair_of(&secret) {
                radio_a.peer(&airband_core::peer::Change::Stop { pair }).ok();
            }
            return Err(e);
        }
        Ok(())
    }
}
