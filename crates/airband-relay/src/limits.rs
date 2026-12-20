//! How much one caller may ask of the relay, and how often.
use super::*;
use std::net::{IpAddr, Ipv6Addr};

/// How many keys (channels or internet addresses) one limit remembers at once.
pub(super) const KEYS_KEPT: usize = 20_000;

/// Who is asking, as the load balancer saw them. It adds the caller's address to the end of this header, so the
/// last entry is the one a caller cannot make up; anything before it is whatever they chose to send.
pub(super) fn caller(headers: &HeaderMap) -> Caller {
    let Some(last) = header(headers, "x-forwarded-for").and_then(|v| v.rsplit(',').next()).map(str::trim).filter(|a| !a.is_empty()) else { return Caller::Unseen };
    match last.parse::<IpAddr>() {
        Ok(address) => Caller::At(subscriber(address)),
        Err(_) => Caller::Unread(last.to_string()),
    }
}

/// The part of an address that is one subscriber's: the whole of an IPv4 address, and the first 64 bits of an
/// IPv6 one, as a provider hands each home or phone a /64 of its own. Counted by the whole address, one phone
/// could ask from as many addresses as it likes. An IPv4 address written as IPv6 (`::ffff:a.b.c.d`) is the IPv4
/// one.
pub(super) fn subscriber(address: IpAddr) -> IpAddr {
    match address.to_canonical() {
        IpAddr::V6(v6) => IpAddr::V6(Ipv6Addr::from(u128::from(v6) & !(u64::MAX as u128))),
        v4 => v4,
    }
}

/// Who is asking, by internet address.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(super) enum Caller {
    /// The subscriber the load balancer saw ([`subscriber`]).
    At(IpAddr),
    /// The load balancer's entry is not an address: counted under what it says.
    Unread(String),
    /// No load balancer said: every such caller is counted as one.
    Unseen,
}

/// One count in one stretch of time: may another be taken, at most `most` in each `window`? Counts it if so.
/// The one rule every limit here is made of.
pub(super) fn count(slot: &mut Option<(Instant, u32)>, most: u32, window: Duration, now: Instant) -> bool {
    let (began, taken) = slot.filter(|(began, _)| now.duration_since(*began) < window).unwrap_or((now, 0));
    if taken >= most {
        return false;
    }
    *slot = Some((began, taken + 1));
    true
}

/// At most so many requests per key in each stretch of time. A key is a channel or an internet address.
pub(super) struct Limiter<K = String> {
    pub(super) most: u32,
    pub(super) window: Duration,
    pub(super) by: HashMap<K, Option<(Instant, u32)>>,
    pub(super) swept: Option<Instant>,
}

impl<K: std::hash::Hash + Eq + Clone> Limiter<K> {
    pub(super) fn new(most: u32, seconds: u64) -> Limiter<K> {
        Limiter { most, window: Duration::from_secs(seconds), by: HashMap::new(), swept: None }
    }
    /// Would this one be taken now? Counts nothing. A key not seen before always would: with the table full, the
    /// stalest key is forgotten to make room for it ([`Limiter::allow`]), so a full table never turns everyone new
    /// away.
    pub(super) fn room(&mut self, key: &K, now: Instant) -> bool {
        self.sweep(now);
        match self.by.get(key) {
            Some(slot) => count(&mut slot.clone(), self.most, self.window, now),
            None => self.most > 0,
        }
    }
    /// May this one be taken? Counts it if so.
    pub(super) fn allow(&mut self, key: &K, now: Instant) -> bool {
        if !self.room(key, now) {
            return false;
        }
        if !self.by.contains_key(key) && self.by.len() >= KEYS_KEPT {
            self.forget_stalest();
        }
        count(self.by.entry(key.clone()).or_default(), self.most, self.window, now)
    }
    /// Forget the key whose stretch of time began longest ago: the one nearest its end, and so the least lost.
    fn forget_stalest(&mut self) {
        let stalest = self.by.iter().min_by_key(|(_, slot)| slot.map(|(began, _)| began)).map(|(k, _)| k.clone());
        if let Some(k) = stalest {
            self.by.remove(&k);
        }
    }
    /// One taken that came to nothing is not counted after all.
    pub(super) fn give_back(&mut self, key: &K) {
        if let Some(Some((_, taken))) = self.by.get_mut(key) {
            *taken = taken.saturating_sub(1);
        }
    }
    /// Forget stretches that are over: now and then, and at once when there is no room left.
    fn sweep(&mut self, now: Instant) {
        if self.by.len() >= KEYS_KEPT || self.swept.is_none_or(|at| now.duration_since(at) >= self.window) {
            let window = self.window;
            self.by.retain(|_, slot| slot.is_some_and(|(began, _)| now.duration_since(began) < window));
            self.swept = Some(now);
        }
    }
}

/// One limit and the key a request is counted under in it, for [`all_or_none`].
pub(super) trait Counted {
    fn room(&mut self, now: Instant) -> bool;
    fn take(&mut self, now: Instant) -> bool;
}

impl<K: std::hash::Hash + Eq + Clone> Counted for (&mut Limiter<K>, &K) {
    fn room(&mut self, now: Instant) -> bool {
        self.0.room(self.1, now)
    }
    fn take(&mut self, now: Instant) -> bool {
        self.0.allow(self.1, now)
    }
}

/// A request that is counted against several limits at once is taken by all of them or by none: the one way
/// limits are put together here. Nothing is counted unless every one has room; the place of the first that has
/// none, if one has none.
pub(super) fn all_or_none(limits: &mut [&mut dyn Counted], now: Instant) -> Result<(), usize> {
    if let Some(full) = limits.iter_mut().position(|l| !l.room(now)) {
        return Err(full);
    }
    for l in limits.iter_mut() {
        l.take(now);
    }
    Ok(())
}

/// The two things a radio asks of the relay.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Asks {
    Call,
    Queue,
}

/// How much is taken in a minute: on one channel, and from one internet address whatever channels it names.
/// A phone sending a large file makes many calls quickly, six at a time, so calls are allowed generously; how
/// many may wait at once (`MAX_IN_FLIGHT`) is what bounds them. Messages to keep are written to the database,
/// so those are few. An address gets twice a channel's share: a household's phones come from one address.
pub(super) const CALLS_A_MINUTE: u32 = 4500;

pub(super) const KEPT_A_MINUTE: u32 = 90;

/// Notifications asked for from one address in ten minutes, across its channels (`push::PUSHES` is one channel's).
pub(super) const PUSHES_AN_ADDRESS: u32 = push::PUSHES * 4;

/// New channels: how many one internet address may open in a day, and how many the relay opens in an hour
/// whoever asks. A channel is a pairing of one computer with one phone, so a person opens a handful in all;
/// the hourly figure is what a script with many addresses is held to.
pub(super) const OPENED_AN_ADDRESS_A_DAY: u32 = 10;

pub(super) const OPENED_AN_HOUR: u32 = 300;
/// The spans the limits above count in, in seconds.
const A_MINUTE: u64 = 60;
const AN_HOUR: u64 = 3600;
const A_DAY: u64 = 86_400;

pub(super) struct Limits {
    /// For each of [`Asks`]: by channel, then by address.
    pub(super) radio: [(Limiter, Limiter<Caller>); 2],
    pub(super) push_by_address: Limiter<Caller>,
    pub(super) opened_by_address: Limiter<Caller>,
    /// Everyone's, under one key.
    pub(super) opened: Limiter<()>,
}

impl Limits {
    pub(super) fn new() -> Limits {
        let pair = |most: u32| (Limiter::new(most, A_MINUTE), Limiter::new(most * 2, A_MINUTE));
        Limits { radio: [pair(CALLS_A_MINUTE), pair(KEPT_A_MINUTE)], push_by_address: Limiter::new(PUSHES_AN_ADDRESS, push::PUSHES_IN.as_secs()), opened_by_address: Limiter::new(OPENED_AN_ADDRESS_A_DAY, A_DAY), opened: Limiter::new(OPENED_AN_HOUR, AN_HOUR) }
    }
    pub(super) fn channel(&mut self, asks: Asks, channel: &str, now: Instant) -> bool {
        self.radio[asks as usize].0.allow(&channel.to_string(), now)
    }
    pub(super) fn address(&mut self, asks: Asks, address: &Caller, now: Instant) -> bool {
        self.radio[asks as usize].1.allow(address, now)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_radio_can_burst_to_its_share_and_a_shared_address_gets_twice_as_much() {
        let mut limits = Limits::new();
        let now = Instant::now();
        let address = Caller::At("198.51.100.2".parse().unwrap());
        for (asks, most) in [(Asks::Call, 4500), (Asks::Queue, 90)] {
            for _ in 0..most {
                assert!(limits.channel(asks, "one", now));
                assert!(limits.address(asks, &address, now));
                assert!(limits.address(asks, &address, now));
            }
            assert!(!limits.channel(asks, "one", now));
            assert!(!limits.address(asks, &address, now));
            assert!(limits.channel(asks, "two", now));
            let later = now + Duration::from_secs(60);
            assert!(limits.channel(asks, "one", later));
            assert!(limits.address(asks, &address, later));
        }
    }

    #[test]
    fn a_limit_counts_per_key_and_starts_again_when_its_time_is_up() {
        let k = |s: &str| s.to_string();
        let (mut limit, t0) = (Limiter::new(3, 60), Instant::now());
        assert!((0..3).all(|_| limit.allow(&k("a"), t0)) && !limit.allow(&k("a"), t0 + Duration::from_secs(59)));
        assert!(limit.allow(&k("b"), t0));
        assert!(limit.allow(&k("a"), t0 + Duration::from_secs(60)));
    }

    #[test]
    fn a_full_table_takes_a_new_key_by_forgetting_the_stalest_and_keeps_counting_the_rest() {
        let k = |s: &str| s.to_string();
        let (mut limit, t0) = (Limiter::new(2, 60), Instant::now());
        // the first key's stretch began earliest; every other began a second later
        assert!(limit.allow(&k("first"), t0) && limit.allow(&k("first"), t0));
        for i in 1..KEYS_KEPT {
            assert!(limit.allow(&i.to_string(), t0 + Duration::from_secs(1)));
        }
        assert_eq!(limit.by.len(), KEYS_KEPT);
        // one more is taken, not turned away; the stalest is forgotten for it, and the table stays its size
        assert!(limit.allow(&k("one more"), t0 + Duration::from_secs(2)));
        assert_eq!(limit.by.len(), KEYS_KEPT);
        assert!(!limit.by.contains_key("first"));
        // the others are counted as before
        assert!(limit.allow(&k("7"), t0 + Duration::from_secs(2)) && !limit.allow(&k("7"), t0 + Duration::from_secs(2)));
    }

    #[test]
    fn an_ipv6_caller_is_counted_by_its_64_and_an_ipv4_one_by_its_whole_address() {
        let from = |a: &str| {
            let mut h = HeaderMap::new();
            h.insert("x-forwarded-for", a.parse().unwrap());
            caller(&h)
        };
        // two addresses in one /64 are one caller; the next /64 is another
        assert_eq!(from("2001:db8:1:2::1"), from("2001:db8:1:2:ffff:ffff:ffff:ffff"));
        assert_eq!(from("2001:db8:1:2::1"), Caller::At("2001:db8:1:2::".parse().unwrap()));
        assert_ne!(from("2001:db8:1:2::1"), from("2001:db8:1:3::1"));
        // IPv4, alone or written as IPv6, is the whole address
        assert_ne!(from("198.51.100.1"), from("198.51.100.2"));
        assert_eq!(from("::ffff:198.51.100.1"), from("198.51.100.1"));
        // the load balancer's entry is the last; one that is not an address is counted by what it says
        assert_eq!(from("2001:db8::1, 198.51.100.7"), Caller::At("198.51.100.7".parse().unwrap()));
        assert_eq!(from("unknown"), Caller::Unread("unknown".into()));
    }

    #[test]
    fn many_addresses_of_one_ipv6_subscriber_share_one_share() {
        let mut limit = Limiter::<Caller>::new(3, 60);
        let t0 = Instant::now();
        let taken = (0..10).filter(|i| {
            let mut h = HeaderMap::new();
            h.insert("x-forwarded-for", format!("2001:db8:aa:bb::{i:x}").parse().unwrap());
            limit.allow(&caller(&h), t0)
        });
        assert_eq!(taken.count(), 3);
    }

    #[test]
    fn a_request_one_limit_turns_away_is_counted_by_none_of_the_others() {
        // the relay-wide hour refusing used up the address's day all the same
        let (mut address, mut everyone, t0) = (Limiter::<String>::new(2, 86_400), Limiter::<()>::new(1, 3600), Instant::now());
        let here = "a".to_string();
        assert_eq!(all_or_none(&mut [&mut (&mut address, &here), &mut (&mut everyone, &())], t0), Ok(()));
        for _ in 0..50 {
            assert_eq!(all_or_none(&mut [&mut (&mut address, &here), &mut (&mut everyone, &())], t0), Err(1));
        }
        // the hour starts again: the address still has the one it did not use
        let later = t0 + Duration::from_secs(3600);
        assert_eq!(all_or_none(&mut [&mut (&mut address, &here), &mut (&mut everyone, &())], later), Ok(()));
        assert_eq!(all_or_none(&mut [&mut (&mut address, &here), &mut (&mut everyone, &())], later + Duration::from_secs(3600)), Err(0));
    }
}
