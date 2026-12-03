//! What the relay holds in memory: each channel it knows, and the relay itself with who may do what on them.
use super::*;

/// How long a tower's pull is held open: the one hold every waiting request has.
pub(super) const HOLD: Duration = airband_core::HOLD;

/// How long a radio's call waits for the tower's answer. Longer than the 25 s a tower's pull is held open ([`HOLD`]).
pub(super) const ANSWER_WAIT: Duration = Duration::from_secs(40);

/// Requests in flight per channel; more are refused.
pub(super) const MAX_IN_FLIGHT: usize = 16;

pub(super) struct Channel {
    pub(super) pull_hash: String,
    pub(super) queue: VecDeque<(String, Bytes)>,
    pub(super) waiting: HashMap<String, oneshot::Sender<Bytes>>,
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
}

impl Channel {
    #[cfg(test)]
    pub(super) fn new(pull_hash: String, radio_hash: String) -> Channel {
        Channel::from(store::Saved { pull_hash, radio_hash })
    }
    pub(super) fn from(saved: store::Saved) -> Channel {
        Channel { pull_hash: saved.pull_hash, queue: VecDeque::new(), waiting: HashMap::new(), pulls_again: false, wake: Arc::new(Notify::new()), has_held: true, keeps: 0, holding: None, handed: Vec::new(), pulls: 0, live: None, let_go_for: None, radio_hash: saved.radio_hash, pushed: None }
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
    /// TestFlight invites, sent from the admin page to the addresses Charles chooses.
    pub(super) invites: testflight::Invites,
    /// Who may sign in to the admin page.
    pub(super) admin: admin::Admin,
    pub(super) admission: Option<String>,
    /// How many sign-ups the waiting list has taken lately.
    pub(super) signups: Mutex<Signups>,
    /// At most two sign-ups are being written to the database at any moment.
    pub(super) writing: tokio::sync::Semaphore,
    /// How much each channel and each internet address has asked for lately.
    pub(super) limits: Mutex<Limits>,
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
    pub(super) fn new(push: push::Push, channels: HashMap<String, Channel>, store: store::Store, admission: Option<String>, invites: testflight::Invites) -> Relay {
        Relay { push, channels: Mutex::new(channels), ended: Mutex::new(HashMap::new()), store, admission, invites, admin: admin::Admin::unnamed(), signups: Mutex::new(Signups::default()), writing: tokio::sync::Semaphore::new(2), limits: Mutex::new(Limits::new()) }
    }

    /// The same relay, knowing these channels as closed, each with its radio's token hash.
    pub(super) fn with_ended(self, ended: HashMap<String, String>) -> Relay {
        Relay { ended: Mutex::new(ended), ..self }
    }

    /// The same relay, with this admin sign-in.
    pub(super) fn with_admin(self, admin: admin::Admin) -> Relay {
        Relay { admin, ..self }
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
        if !self.limits.lock().unwrap().address(asks, &caller(headers), now) {
            return Err(Box::new(say(StatusCode::TOO_MANY_REQUESTS, "too many requests from this address; try again in a minute")));
        }
        let shown = token_hash(bearer(headers));
        if !self.channels.lock().unwrap().get(channel).is_some_and(|ch| same(&shown, &ch.radio_hash)) {
            if self.ended.lock().unwrap().get(channel).is_some_and(|radio| same(&shown, radio)) {
                return Err(Box::new(call_refused(CallRefused::Ended)));
            }
            return Err(Box::new(not_the_radio()));
        }
        // counted only now, so a stranger who knows a channel's name cannot use up its radio's share
        if !self.limits.lock().unwrap().channel(asks, channel, now) {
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
        let (in_flight, has_held, pulling) = self.channels.lock().unwrap().get(channel).map(|ch| (ch.waiting.len(), ch.has_held, ch.pulling())).unwrap_or_default();
        eprintln!("{}", failed_line(route, channel, status.as_u16(), began.elapsed(), bytes, (in_flight, has_held, pulling)));
    }

    /// Do this to the channel, if this request carries its tower's pull token: what it came to, or the answer
    /// for a request that may not.
    pub(super) fn with_tower<R>(&self, channel: &str, headers: &HeaderMap, then: impl FnOnce(&mut Channel) -> R) -> Result<R, Box<Response>> {
        self.as_tower(&mut self.channels.lock().unwrap(), channel, headers).map(then)
    }

    /// The channel, if this request carries its tower's pull token.
    pub(super) fn as_tower<'a>(&self, channels: &'a mut HashMap<String, Channel>, channel: &str, headers: &HeaderMap) -> Result<&'a mut Channel, Box<Response>> {
        let ch = channels.get_mut(channel).ok_or_else(|| Box::new(say(StatusCode::NOT_FOUND, "no such channel: open it first")))?;
        if same(&token_hash(bearer(headers)), &ch.pull_hash) { Ok(ch) } else { Err(Box::new(say(StatusCode::FORBIDDEN, "not this channel's tower"))) }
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
