//! What the relay holds in memory: each channel it knows, and the relay itself with who may do what on them.
use super::*;

/// How long a tower's pull is held open: the one hold every waiting request has.
pub(super) const HOLD: Duration = airband_core::HOLD;

/// How long a radio's call waits for the tower's answer. Longer than the 25 s a tower's pull is held open ([`HOLD`]).
pub(super) const ANSWER_WAIT: Duration = Duration::from_secs(40);

/// Requests in flight per channel; more are refused.
pub(super) const MAX_IN_FLIGHT: usize = 16;
// a tower following its tasks on another computer leaves room on the channel for new messages
const _: () = assert!(airband_core::peer::FOLLOWING_MOST * 2 <= MAX_IN_FLIGHT);

pub(super) struct Channel {
    pub(super) pull_hash: String,
    pub(super) queue: VecDeque<(String, Bytes)>,
    /// Each radio's call waiting on its tower: answered with the tower's sealed answer, or refused when the
    /// relay is closing down ([`Channel::close_down`]).
    pub(super) waiting: HashMap<String, oneshot::Sender<Result<Bytes, CallRefused>>>,
    /// The tower's last pull was answered (it was handed something, or its hold ran out), and no pull has come
    /// since: a tower pulls again as soon as it has its answer, so it is still there. Not so after a pull whose
    /// connection went before it was answered, or once a radio's call waited its whole [`ANSWER_WAIT`] with no
    /// pull coming.
    pub(super) pulls_again: bool,
    pub(super) wake: Arc<Notify>,
    /// There may be messages kept for this tower from while it was away. Assumed after a restart, until looked.
    pub(super) has_held: bool,
    /// How many messages have been kept for it since the relay started: a pull that found nothing kept unmarks
    /// `has_held` only when none came in while it looked.
    pub(super) keeps: u64,
    /// The kept message the tower has been handed and has not yet answered for, and whether a later pull said
    /// it got it ([`airband_core::relay::GOT_HEADER`]).
    pub(super) holding: Option<(String, Got)>,
    /// Radios' requests handed to a pull that no later pull has said it got: each still waits on its tower.
    pub(super) handed: Vec<(String, Bytes)>,
    /// Which pull is the tower's latest. A tower pulls one at a time, so an older pull still held open is one
    /// whose connection died: it is let go and takes nothing.
    pub(super) pulls: u64,
    /// The pull held open now, and the tower it is from ([`airband_core::relay::TOWER_HEADER`]). Another tower's
    /// pull is refused while it is: two computers with one pairing never take each other's place for ever.
    pub(super) live: Option<(Option<String>, u64)>,
    /// The tower another tower's held pull was last let go for ([`Channel::contend`]). Asking again while that
    /// other tower is pulling once more is how the relay knows both are really there.
    pub(super) let_go_for: Option<String>,
    /// The hash of the token the paired radio proves itself with, as the tower gave it when it opened the
    /// channel.
    pub(super) radio_hash: String,
    /// How many notifications it has sent lately, and since when.
    pub(super) pushed: Option<(Instant, u32)>,
    /// The relay is closing down: no pull is held open and no call waits from now on.
    pub(super) closing: bool,
}

impl Channel {
    #[cfg(test)]
    pub(super) fn new(pull_hash: String, radio_hash: String) -> Channel {
        Channel::from(store::Saved { pull_hash, radio_hash })
    }
    pub(super) fn from(saved: store::Saved) -> Channel {
        Channel { pull_hash: saved.pull_hash, queue: VecDeque::new(), waiting: HashMap::new(), pulls_again: false, wake: Arc::new(Notify::new()), has_held: true, keeps: 0, holding: None, handed: Vec::new(), pulls: 0, live: None, let_go_for: None, radio_hash: saved.radio_hash, pushed: None, closing: false }
    }
}

impl Channel {
    /// Is its tower there: a pull of its held open now, or one answered that it is coming back from
    /// ([`Channel::pulls_again`])? A radio's call waits for it only then; otherwise he is told at once.
    pub(super) fn pulling(&self) -> bool {
        self.live.is_some() || self.pulls_again
    }
    /// Is a kept message to be handed to the tower now? The count of keeps seen so far, when it is: there may be
    /// one, and none is in the tower's hands.
    pub(super) fn kept_due(&self) -> Option<u64> {
        (self.has_held && self.holding.is_none()).then_some(self.keeps)
    }
    /// A new pull from the tower, saying what it got from the one before and which kept message it is still
    /// answering for. Every older pull is let go (the number this one goes by is returned). What was
    /// handed over and not got went to a pull whose connection died: a radio's request goes back to the front of
    /// the line while its radio still waits, and a kept message is handed over again. So is a kept message the
    /// tower got and no longer says it is answering for: its answer did not reach the relay, and the relay keeps
    /// it still.
    pub(super) fn pulled(&mut self, said: Said) -> u64 {
        self.pulls += 1;
        for (id, sealed) in std::mem::take(&mut self.handed).into_iter().rev() {
            if Some(id.as_str()) != said.got && self.waiting.contains_key(&id) && !self.queue.iter().any(|(queued, _)| queued == &id) {
                self.queue.push_front((id, sealed));
            }
        }
        match &mut self.holding {
            // named as got, or as being answered for (a tower that opened again while it still works on it)
            Some((id, at)) if Some(id.as_str()) == said.got || said.answering == Some(id.as_str()) => *at = Got::Got,
            Some((_, Got::Handed)) => self.holding = None,
            _ => {}
        }
        if let Some((id, Got::Got)) = &self.holding
            && said.answering != Some(id.as_str())
        {
            self.holding = None;
        }
        self.wake.notify_waiters();
        self.pulls
    }
    /// The tower opened its channel again. A radio's request handed to it before and not said to be got is
    /// handed again. A kept message it says it is still answering for (`answering`) stays in its hands while it
    /// does, and is handed again when it no longer names it, as on a pull.
    pub(super) fn reopened(&mut self, answering: Option<&str>) {
        self.pulled(Said { got: None, answering });
    }
    /// A pull or an opening from tower `this` (its [`airband_core::relay::TOWER_HEADER`]): may it go on? Not
    /// while another tower's pull is held open. The first time, that pull is let go and this one is told to ask
    /// again: a tower that is still there pulls again at once, and the next time is refused as another tower;
    /// one that is gone (restarted under a new id, its connection kept by a proxy) does not, and this one is taken.
    /// Nothing is waited for by the clock.
    pub(super) fn contend(&mut self, this: Option<&str>) -> Result<(), PullRefused> {
        let (Some((Some(pulling), _)), Some(this)) = (&self.live, this) else { return Ok(()) };
        if pulling == this {
            return Ok(());
        }
        if self.let_go_for.as_deref() == Some(this) {
            return Err(PullRefused::AnotherTower);
        }
        self.let_go_for = Some(this.to_string());
        // the held pull is no longer the latest: woken, it answers that it has nothing and takes nothing
        self.pulls += 1;
        self.wake.notify_waiters();
        Err(PullRefused::AskAgain)
    }
    /// The store had nothing kept, as looked at when `seen` keeps had come in. Unmarked only if none came since:
    /// one kept while the store was being read is still there, and newer ordered words must not pass it.
    pub(super) fn found_nothing_kept(&mut self, seen: u64) {
        if self.keeps == seen {
            self.has_held = false;
        }
    }
    /// A message was kept for it: marked, and the tower woken for it.
    pub(super) fn kept_one(&mut self) {
        self.keeps += 1;
        self.has_held = true;
        self.wake.notify_one();
    }
}

/// What a pull is to do next, as its channel says ([`Channel::next_for`]).
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Next {
    /// A newer pull came: this one's connection is gone, and what it was handed would be lost with it.
    LetGo,
    /// Hand over this radio's request, by its id.
    Request(String, Bytes),
    /// Look in the store for a message kept for the tower, as at this count of keeps ([`Channel::kept_due`]).
    LookForKept(u64),
    /// Nothing to hand over: wait to be woken.
    Wait,
}

/// Why a radio's call was not put in line for its tower ([`Channel::call`]).
#[derive(Debug, PartialEq, Eq)]
pub(super) enum NotCarried {
    /// Refused, as the radio is told ([`CallRefused`]).
    Refused(CallRefused),
    /// As many as a channel may have are already waiting ([`MAX_IN_FLIGHT`]).
    TooMany,
}

impl Channel {
    /// The tower opened its channel again (it was already known). Another tower's held pull is not let go for it
    /// ([`Channel::contend`]); what it says it is still answering for stays in its hands ([`Channel::reopened`]);
    /// and, opened, a tower pulls next.
    pub(super) fn opened_again(&mut self, tower: Option<&str>, answering: Option<&str>) -> Result<(), PullRefused> {
        self.contend(tower)?;
        self.reopened(answering);
        self.pulls_again = true;
        Ok(())
    }
    /// A pull from `tower` begins: may it go on, and the number it goes by if so. Held open from now on, it is the
    /// channel's live pull; whether its tower comes back is said when it is answered.
    pub(super) fn pull_begins(&mut self, tower: Option<String>, said: Said) -> Result<u64, PullRefused> {
        self.contend(tower.as_deref())?;
        let me = self.pulled(said);
        self.pulls_again = false;
        self.live = Some((tower, me));
        Ok(me)
    }
    /// What pull `me` is to do now: let go, hand over the next radio's request (a radio that gave up leaves its
    /// request behind, which is passed over), look for what was kept while the tower was away, or wait.
    pub(super) fn next_for(&mut self, me: u64) -> Next {
        if self.pulls != me || self.closing {
            return Next::LetGo;
        }
        while let Some((id, sealed)) = self.queue.pop_front() {
            if self.waiting.contains_key(&id) {
                self.handed.push((id.clone(), sealed.clone()));
                self.pulls_again = true;
                return Next::Request(id, sealed);
            }
        }
        // one at a time, the oldest first, the next only once this one is taken
        self.kept_due().map_or(Next::Wait, Next::LookForKept)
    }
    /// The store found message `id` kept for pull `me`'s tower. Handed over only if `me` is still the latest pull
    /// and no kept message is in the tower's hands: otherwise it stays kept, for the newer pull.
    pub(super) fn hand_kept(&mut self, me: u64, id: &str) -> bool {
        if self.pulls != me || self.holding.is_some() {
            return false;
        }
        self.holding = Some((id.to_string(), Got::Handed));
        self.pulls_again = true;
        true
    }
    /// Pull `me` was held its whole time and is answered with nothing: its tower pulls again at once.
    pub(super) fn held_out(&mut self, me: u64) {
        if self.pulls == me {
            self.pulls_again = true;
        }
    }
    /// Pull `pull` is over, answered or its connection gone: it is no longer the one another tower is refused for.
    pub(super) fn pull_ended(&mut self, pull: u64) {
        if self.live.as_ref().is_some_and(|(_, live)| *live == pull) {
            self.live = None;
        }
    }
    /// The store has let kept message `id` go: it is no longer in the tower's hands, and the tower is woken for
    /// the next.
    pub(super) fn kept_taken(&mut self, id: &str) {
        if self.holding.as_ref().is_some_and(|(held, _)| held == id) {
            self.holding = None;
        }
        self.wake.notify_one();
    }
    /// A radio's request, `id`, put in line for its tower, whose answer comes on the receiver; with the number of
    /// the pull it was put in line under. Not while the tower is away, nor an `ordered` one while older words are
    /// still being handed over (it is turned back to join the end of that line), nor past [`MAX_IN_FLIGHT`].
    pub(super) fn call(&mut self, id: &str, sealed: Bytes, ordered: bool) -> Result<(oneshot::Receiver<Result<Bytes, CallRefused>>, u64), NotCarried> {
        if !self.pulling() || self.closing {
            return Err(NotCarried::Refused(CallRefused::Away));
        }
        if self.has_held && ordered {
            return Err(NotCarried::Refused(CallRefused::Behind));
        }
        if self.waiting.len() >= MAX_IN_FLIGHT {
            return Err(NotCarried::TooMany);
        }
        let (tx, rx) = oneshot::channel();
        self.waiting.insert(id.to_string(), tx);
        self.queue.push_back((id.to_string(), sealed));
        self.wake.notify_one();
        Ok((rx, self.pulls))
    }
    /// A radio's call waited its whole [`ANSWER_WAIT`]. If no pull came since it was put in line (`pulls_then`)
    /// and none is held open, the tower that was to pull again never did and is not there: [`CallRefused::Away`],
    /// and it is no longer taken to be coming back. Otherwise it was there and did not answer.
    pub(super) fn call_unanswered(&mut self, pulls_then: u64) -> CallRefused {
        if self.live.is_none() && self.pulls == pulls_then {
            self.pulls_again = false;
            CallRefused::Away
        } else {
            CallRefused::TowerSilent
        }
    }
    /// The tower's answer to request `id`, handed to its radio. False when nobody is waiting for it any more.
    pub(super) fn answer(&mut self, id: &str, sealed: Bytes) -> bool {
        self.waiting.remove(id).is_some_and(|radio| radio.send(Ok(sealed)).is_ok())
    }
    /// The relay is closing down: every pull held open is let go, and every radio's call is answered at once
    /// rather than cut off. One its tower was not yet handed is told the tower is away, so its radio leaves it to
    /// be kept ([`CallRefused::Away`]); one handed over is told the tower did not answer
    /// ([`CallRefused::TowerSilent`]), as its tower may have acted on it. Nothing is held open after.
    pub(super) fn close_down(&mut self) {
        self.closing = true;
        self.pulls += 1;
        for (id, radio) in self.waiting.drain() {
            let handed = self.handed.iter().any(|(h, _)| h == &id);
            // a radio that has hung up is not there to be told
            let _gone = radio.send(Err(if handed { CallRefused::TowerSilent } else { CallRefused::Away }));
        }
        self.queue.clear();
        self.handed.clear();
        self.pulls_again = false;
        self.wake.notify_waiters();
    }
    /// Its radio stopped waiting for request `id`, answered or not: nothing of it stays.
    pub(super) fn forget_call(&mut self, id: &str) {
        self.waiting.remove(id);
        self.queue.retain(|(queued, _)| queued != id);
        self.handed.retain(|(handed, _)| handed != id);
    }
}

/// What a pull said about the pulls before it.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Said<'a> {
    /// What the pull before it was handed and the tower read ([`airband_core::relay::GOT_HEADER`]).
    pub(super) got: Option<&'a str>,
    /// The kept message the tower is still answering for ([`airband_core::relay::ANSWERING_HEADER`]), if any.
    pub(super) answering: Option<&'a str>,
}

/// Where a kept message handed to the tower stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Got {
    /// Handed to a pull; no later pull has said it got it.
    Handed,
    /// A later pull said it got it: the tower is answering for it.
    Got,
}

pub(super) struct Relay {
    /// The push services this relay can wake phones through.
    pub(super) push: push::Push,
    pub(super) channels: Mutex<HashMap<String, Channel>>,
    /// Each channel its tower closed, with the hash of its radio's token: that radio is told its pairing was
    /// ended ([`CallRefused::Ended`]), not refused as a stranger. Kept as long as the store keeps the channel
    /// closed, which is for ever.
    pub(super) ended: Mutex<HashMap<String, String>>,
    pub(super) store: store::Store,
    pub(super) admission: Option<String>,
    /// How much each channel and each internet address has asked for lately.
    pub(super) limits: Mutex<Limits>,
    /// The meetings open now, where a new client is added (meetings.rs).
    pub(super) meetings: meetings::Meetings,
}

/// How busy a channel was when a request on it failed: (requests in flight, messages kept for its tower, its
/// tower pulling).
pub(super) type Load = (usize, bool, bool);

/// A channel as the log names it: six characters tell one channel's lines from another's and are not enough to
/// use the channel.
pub(super) fn short(channel: &str) -> String {
    channel.chars().filter(char::is_ascii_hexdigit).take(6).collect()
}

/// A line for the log about a channel, with the channel's whole name (in a path, say) cut to [`short`].
pub(crate) fn masked(line: &str, channel: &str) -> String {
    if channel.is_empty() { line.to_string() } else { line.replace(channel, &short(channel)) }
}

/// The line for a radio's request that failed: see [`Relay::note_failed`].
pub(super) fn failed_line(route: &str, channel: &str, status: u16, took: Duration, bytes: usize, (in_flight, has_held, pulling): Load) -> String {
    let short = short(channel);
    format!("airband-relay: {route} on {short} answered {status} after {} ms ({bytes} bytes sent; {in_flight} in flight; kept messages: {}; tower pulling: {})", took.as_millis(), if has_held { "yes" } else { "no" }, if pulling { "yes" } else { "no" })
}

impl Relay {
    pub(super) fn new(push: push::Push, channels: HashMap<String, Channel>, store: store::Store, admission: Option<String>) -> Relay {
        Relay { push, channels: Mutex::new(channels), ended: Mutex::new(HashMap::new()), store, admission, limits: Mutex::new(Limits::new()), meetings: meetings::Meetings::default() }
    }

    /// The same relay, knowing these channels as closed, each with its radio's token hash.
    pub(super) fn with_ended(self, ended: HashMap<String, String>) -> Relay {
        Relay { ended: Mutex::new(ended), ..self }
    }

    /// The relay is asked to stop: every channel closes down ([`Channel::close_down`]), so the requests held
    /// open are answered now, within the time the system gives it to stop, and none is cut off unanswered.
    pub(super) fn close_down(&self) {
        let mut channels = held(&self.channels);
        channels.values_mut().for_each(Channel::close_down);
        println!("airband-relay: closing down: {} channels' pulls and calls answered", channels.len());
    }


    /// Is this request from the channel's radio, and within what a radio may ask? Every route a radio uses
    /// starts here.
    ///
    /// The radio shows a token made from the pairing secret (`Authorization: Bearer`), whose hash the channel's
    /// tower gave when it opened the channel. Without that token nothing is taken. The radio of a channel its
    /// tower closed is told so ([`CallRefused::Ended`]); anyone else asking about that channel is refused as on
    /// any other.
    pub(super) fn admit(&self, asks: Asks, channel: &str, headers: &HeaderMap) -> Result<(), Box<Response>> {
        let now = Instant::now();
        if !held(&self.limits).address(asks, &caller(headers), now) {
            return Err(Box::new(say(StatusCode::TOO_MANY_REQUESTS, "too many requests from this address; try again in a minute")));
        }
        // a request that shows no token is no channel's radio
        let Some(shown) = bearer(headers).map(token_hash) else { return Err(Box::new(not_the_radio())) };
        if !held(&self.channels).get(channel).is_some_and(|ch| same(&shown, &ch.radio_hash)) {
            if held(&self.ended).get(channel).is_some_and(|radio| same(&shown, radio)) {
                return Err(Box::new(call_refused(CallRefused::Ended)));
            }
            return Err(Box::new(not_the_radio()));
        }
        // counted only now, so a stranger who knows a channel's name cannot use up its radio's share
        if !held(&self.limits).channel(asks, channel, now) {
            return Err(Box::new(say(StatusCode::TOO_MANY_REQUESTS, "too many requests on this channel; try again in a minute")));
        }
        Ok(())
    }

    /// A radio's request did not come to what it asked for: one line saying so. It has what the relay itself
    /// handled and nothing else: the route, the status, how long it took, how much was sent, a shortened name
    /// for the channel, how many requests were in flight on it, whether messages are kept for its tower, and
    /// whether its tower has been pulling. Never what was sent (it is sealed, and the relay has no key to it),
    /// and never a token or an internet address.
    pub(super) fn note_failed(&self, route: &str, channel: &str, status: StatusCode, began: Instant, bytes: usize, wanted: StatusCode) {
        if status == wanted {
            return;
        }
        let (in_flight, has_held, pulling) = held(&self.channels).get(channel).map(|ch| (ch.waiting.len(), ch.has_held, ch.pulling())).unwrap_or_default();
        eprintln!("{}", failed_line(route, channel, status.as_u16(), began.elapsed(), bytes, (in_flight, has_held, pulling)));
    }

    /// Do this to the channel, if this request carries its tower's pull token: what it came to, or the answer
    /// for a request that may not.
    pub(super) fn with_tower<R>(&self, channel: &str, headers: &HeaderMap, then: impl FnOnce(&mut Channel) -> R) -> Result<R, Box<Response>> {
        self.as_tower(&mut held(&self.channels), channel, headers).map(then)
    }

    /// The channel, if this request carries its tower's pull token.
    pub(super) fn as_tower<'a>(&self, channels: &'a mut HashMap<String, Channel>, channel: &str, headers: &HeaderMap) -> Result<&'a mut Channel, Box<Response>> {
        let ch = channels.get_mut(channel).ok_or_else(|| Box::new(say(StatusCode::NOT_FOUND, "no such channel: open it first")))?;
        if bearer(headers).is_some_and(|t| same(&token_hash(t), &ch.pull_hash)) { Ok(ch) } else { Err(Box::new(say(StatusCode::FORBIDDEN, "not this channel's tower"))) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failed_request_is_one_line_with_nothing_of_the_channel_but_its_first_six_characters() {
        let channel = "0123456789abcdef0123456789abcdef";
        let line = failed_line("call", channel, 504, Duration::from_millis(40_012), 412, (3, true, true));
        assert_eq!(line, "airband-relay: call on 012345 answered 504 after 40012 ms (412 bytes sent; 3 in flight; kept messages: yes; tower pulling: yes)");
        assert!(!line.contains(&channel[..7]));
        // a name that is not a channel's at all says nothing of itself either
        assert!(failed_line("queue", "../../etc/passwd", 400, Duration::ZERO, 0, (0, false, false)).contains("queue on ecad answered 400"));
    }

    #[test]
    fn a_call_is_put_in_line_only_while_its_tower_is_there_in_order_and_within_the_channels_share() {
        let mut ch = Channel::new("p".into(), "r".into());
        let sealed = || Bytes::from_static(b"sealed");
        ch.has_held = false;
        assert_eq!(ch.call("a", sealed(), false).err(), Some(NotCarried::Refused(CallRefused::Away)));
        ch.pulls_again = true;
        // ordered words wait behind kept ones; others do not
        ch.has_held = true;
        assert_eq!(ch.call("a", sealed(), true).err(), Some(NotCarried::Refused(CallRefused::Behind)));
        ch.has_held = false;
        let (_waiting, pulls) = ch.call("a", sealed(), true).unwrap();
        assert_eq!((pulls, ch.queue.len(), ch.waiting.len()), (0, 1, 1));
        for i in 1..MAX_IN_FLIGHT {
            std::mem::forget(ch.call(&i.to_string(), sealed(), false).unwrap());
        }
        assert_eq!(ch.call("one more", sealed(), false).err(), Some(NotCarried::TooMany));
        ch.forget_call("a");
        assert!(!ch.waiting.contains_key("a") && !ch.queue.iter().any(|(id, _)| id == "a"));
    }

    #[test]
    fn a_pull_hands_over_the_next_request_and_one_let_go_takes_nothing() {
        let mut ch = Channel::new("p".into(), "r".into());
        ch.has_held = false;
        let first = ch.pull_begins(Some("t1".into()), Said::default()).unwrap();
        assert_eq!((ch.pulling(), ch.live.clone()), (true, Some((Some("t1".into()), first))));
        assert_eq!(ch.next_for(first), Next::Wait);
        let _radio = ch.call("r1", Bytes::from_static(b"sealed"), false).unwrap();
        // a newer pull of the same tower: the older one is let go and is handed nothing
        let second = ch.pull_begins(Some("t1".into()), Said::default()).unwrap();
        assert_eq!(ch.next_for(first), Next::LetGo);
        assert_eq!(ch.next_for(second), Next::Request("r1".into(), Bytes::from_static(b"sealed")));
        assert!(ch.pulls_again);
        // the older pull ending does not end the newer one
        ch.pull_ended(first);
        assert!(ch.live.is_some());
        ch.pull_ended(second);
        assert!(ch.live.is_none());
        // a kept message found for a pull no longer the latest stays kept
        assert!(!ch.hand_kept(first, "k1"));
        assert!(ch.hand_kept(second, "k1") && ch.holding == Some(("k1".into(), Got::Handed)));
        assert!(!ch.hand_kept(second, "k2"), "one at a time");
        ch.kept_taken("k1");
        assert!(ch.holding.is_none());
    }

    #[test]
    fn a_call_that_waited_its_whole_time_says_whether_the_tower_was_there() {
        let mut ch = Channel::new("p".into(), "r".into());
        ch.has_held = false;
        ch.pulls_again = true;
        let (_radio, then) = ch.call("r1", Bytes::from_static(b"sealed"), false).unwrap();
        // no pull since, none held open: away, and no longer taken to be coming back
        assert_eq!(ch.call_unanswered(then), CallRefused::Away);
        assert!(!ch.pulling());
        // a pull came meanwhile: it was there and did not answer
        let me = ch.pull_begins(None, Said::default()).unwrap();
        assert_eq!(ch.call_unanswered(then), CallRefused::TowerSilent);
        ch.held_out(me);
        assert!(ch.pulls_again);
    }

    #[test]
    fn closing_down_lets_every_pull_go_and_answers_every_waiting_call_at_once() {
        let mut ch = Channel::new("p".into(), "r".into());
        ch.has_held = false;
        let me = ch.pull_begins(None, Said::default()).unwrap();
        let (mut handed, _) = ch.call("r1", Bytes::from_static(b"one"), false).unwrap();
        assert!(matches!(ch.next_for(me), Next::Request(id, _) if id == "r1"));
        let (mut queued, _) = ch.call("r2", Bytes::from_static(b"two"), false).unwrap();
        ch.close_down();
        // the tower may have acted on the one it was handed; the other its radio leaves to be kept
        assert_eq!(handed.try_recv(), Ok(Err(CallRefused::TowerSilent)));
        assert_eq!(queued.try_recv(), Ok(Err(CallRefused::Away)));
        assert_eq!(ch.next_for(me), Next::LetGo);
        // and from then on nothing is held open or waits
        let later = ch.pull_begins(None, Said::default()).unwrap();
        assert_eq!(ch.next_for(later), Next::LetGo);
        ch.pulls_again = true;
        assert!(matches!(ch.call("r3", Bytes::from_static(b"three"), false), Err(NotCarried::Refused(CallRefused::Away))));
    }

    #[test]
    fn a_message_kept_while_the_store_is_read_keeps_the_channel_marked() {
        // N18: a pull looks, a message is kept meanwhile, then the pull's read comes back empty
        let mut ch = Channel::new("p".into(), "r".into());
        let seen = ch.kept_due().unwrap();
        ch.kept_one();
        ch.found_nothing_kept(seen);
        assert!(ch.has_held && ch.kept_due().is_some());
        // with nothing kept meanwhile, an empty store unmarks it
        let seen = ch.kept_due().unwrap();
        ch.found_nothing_kept(seen);
        assert!(!ch.has_held && ch.kept_due().is_none());
    }
}
