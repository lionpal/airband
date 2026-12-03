//! The tower's counts of its chat: how many lines it has added (`seq`) and how many changes it has made
//! (`rev`). A radio follows the chat by them, so each only ever goes forward: a radio that asks for what
//! changed after a number it was given must never be given that number again for something else. The same
//! holds for how many times an agent's tool has listed its commands anew, which a radio asks again by.

/// A count that only goes forward. It starts at nothing, is moved on one at a time, and can be brought up to
/// what was kept from an earlier run, never down. There is no way to take from it or set it lower.
/// Kept as the plain number.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize)]
#[serde(transparent)]
pub(in crate::tower) struct Count(u64);

impl Count {
    /// Where it stands.
    pub(in crate::tower) fn now(self) -> u64 {
        self.0
    }
    /// One on: the number of the change being made.
    pub(in crate::tower) fn next(&mut self) -> u64 {
        self.0 += 1;
        self.0
    }
    /// At least `kept`, a number given out before (an earlier run's, as the database has it). A lower one
    /// leaves it where it is.
    pub(in crate::tower) fn at_least(&mut self, kept: u64) {
        self.0 = self.0.max(kept);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_count_only_ever_goes_forward() {
        let mut c = Count::default();
        assert_eq!((c.next(), c.next()), (1, 2));
        // what was kept is taken when it is ahead, and nothing lower ever brings it back
        c.at_least(40);
        assert_eq!(c.now(), 40);
        c.at_least(3);
        c.at_least(0);
        assert_eq!(c.now(), 40);
        assert_eq!(c.next(), 41);
    }

    #[test]
    fn a_count_is_kept_as_its_number() {
        let mut c = Count::default();
        c.at_least(7);
        assert_eq!(serde_json::to_string(&c).unwrap(), "7");
        assert_eq!(serde_json::from_str::<Count>("7").unwrap(), c);
    }
}
