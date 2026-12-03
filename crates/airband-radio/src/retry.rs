//! How long the radio waits before it tries again, in one table: each wait named for what it is for, and one
//! way of waiting longer after each failure in a row ([`Backoff`]). Timers all, standing in for a fact the
//! phone is not told: that its network, the relay or his computer is back.
use std::time::Duration;

/// Waiting longer after each failure in a row: from `first`, twice as long each time, up to `most`. Back to
/// `first` once something works.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Backoff {
    first: Duration,
    most: Duration,
    next: Duration,
}

impl Backoff {
    pub(crate) const fn new(first: Duration, most: Duration) -> Backoff {
        Backoff { first, most, next: first }
    }
    /// How long to wait after this failure. The next one waits longer.
    pub(crate) fn failed(&mut self) -> Duration {
        let now = self.next;
        self.next = (self.next * 2).min(self.most);
        now
    }
    /// Something worked: the next failure waits the shortest again.
    pub(crate) fn worked(&mut self) {
        self.next = self.first;
    }
    /// Nothing has failed since it last worked.
    pub(crate) fn fresh(&self) -> bool {
        self.next == self.first
    }
}

const fn secs(n: u64) -> Duration {
    Duration::from_secs(n)
}

/// Asking for the next thing to read him on a call, while his computer cannot be reached.
pub(crate) const POLL: Backoff = Backoff::new(secs(1), secs(15));
/// Sending the oldest message in the outbox, while his computer cannot be reached.
pub(crate) const OUTBOX: Backoff = Backoff::new(secs(1), secs(20));
/// Sending it again after trouble that may pass, though not in a moment (the relay's limits, his computer's
/// own trouble).
pub(crate) const OUTBOX_LATER: Duration = secs(60);
/// Asking his computer again what came of something it has taken and not yet said. What came of it usually
/// comes by the feed first; this is for when it does not (it restarted, the feed is behind).
pub(crate) const ASK_AGAIN: Duration = secs(15);
/// The same, for something the relay keeps for his computer, or that it handed to a tool that has yet to say.
pub(crate) const ASK_AFTER_LEFT: Duration = secs(60);
/// How long the answer to something he said on a call is waited for before the microphone is his again.
pub(crate) const CALL_WAIT: Duration = secs(90);
/// The longest his computer goes unasked meanwhile, for a radio that is not following the feed.
const CALL_ASK_LONGEST: Duration = secs(5);
/// Asking it meanwhile: sooner at first, since most answers take a second or two.
pub(crate) const CALL_ASK: Backoff = Backoff::new(secs(1), CALL_ASK_LONGEST);
/// Once his computer has it, a request that fails is only a question that went unanswered: asked again after
/// this.
pub(crate) const CALL_UNANSWERED: Duration = CALL_ASK_LONGEST;
/// Something sent while he waits (said on a call, or answered from a notification with seconds to send it in)
/// is tried this many times in all, this far apart, before it is left to the outbox.
pub(crate) const NOW_TRIES: u32 = 3;
pub(crate) const NOW_APART: Duration = secs(2);
/// Following a computer's chat when it did not answer: asked again at once after one failure, then every few
/// seconds.
pub(crate) const FOLLOW_FIRST: Duration = Duration::from_millis(300);
pub(crate) const FOLLOW_AGAIN: Duration = Duration::from_millis(2500);
/// How long a version of the radio protocol older than this radio's newest is spoken to a tower before the
/// newest is tried again: a tower updated meanwhile is found again by then (and at every launch, which starts at
/// the newest).
pub(crate) const SPEAK_NEWEST_AGAIN: Duration = secs(10 * 60);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_failure_in_a_row_waits_twice_as_long_up_to_the_most_and_a_success_starts_again() {
        let mut b = Backoff::new(secs(1), secs(5));
        assert!(b.fresh());
        assert_eq!([b.failed(), b.failed(), b.failed(), b.failed()], [secs(1), secs(2), secs(4), secs(5)]);
        assert!(!b.fresh());
        b.worked();
        assert!(b.fresh());
        assert_eq!(b.failed(), secs(1));
    }
}
