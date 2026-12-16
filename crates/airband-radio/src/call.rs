//! Call mode: ask for the next transmission, speak it, listen, send what he said, say when free. One thing at
//! a time. The host only speaks and listens; the order of everything is decided here.
use super::*;

/// How many times in a row the radio reopens the microphone because the tower asked a follow-up.
pub(crate) const MAX_ROUNDS: usize = 4;

pub(crate) enum Job {
    Transmission(Transmission),
    /// He wants to speak: the message he is answering, if he picked one, and the room he is looking at.
    Talk(Option<String>, Option<String>),
}

/// He opened the microphone himself: listen until he closes it, and hand over what he said. Nothing is sent
/// from here; where it goes is the caller's to work out, and is kept with the recording as aimed. Done in a
/// lane of its own ([`dictation`]): however long hearing him takes, nothing else this radio does waits on it.
/// What he says is written to its take already (`capture`, from the host's microphone `mic`), from its first
/// sample: what is heard here is read from that.
pub(crate) struct Dictate {
    pub(crate) capture: Arc<crate::takes::Capture>,
    pub(crate) mic: Arc<dyn Microphone>,
    pub(crate) done: Box<dyn FnOnce(Listened) + Send>,
    /// His turn, begun as he handed it over: held until what he said has settled.
    pub(crate) turn: Over,
}

/// What is said to him in the car once his computer has what he said: someone has his words.
pub(crate) const COPY: &str = "Copy.";
/// How long a call waits for his computer to take and answer what he said before falling back to "Copy.".
const COPY_WAIT: Duration = Duration::from_secs(16);

/// His turn on this radio: from the moment he opens the microphone until what he said has settled. Nothing is
/// read to him while it lasts, so a message never talks over him, and the next one comes after he is told his
/// words went. It begins as his dictation is handed to the radio, not when its lane gets to it: a message that
/// came in between was read over him. Counted, so a dictation waiting behind another keeps it his.
#[derive(Default)]
pub(crate) struct Turn {
    his: Mutex<u32>,
    over: std::sync::Condvar,
}
/// One dictation's part of his turn: it ends when this is dropped.
pub(crate) struct Over(Arc<Turn>);
impl Drop for Over {
    fn drop(&mut self) {
        let mut his = self.0.his.lock().unwrap_or_else(|e| e.into_inner());
        *his = his.saturating_sub(1);
        self.0.over.notify_all();
    }
}
impl Turn {
    pub(crate) fn begin(self: &Arc<Self>) -> Over {
        *self.his.lock().unwrap_or_else(|e| e.into_inner()) += 1;
        Over(self.clone())
    }
    /// Wait while it is his turn, or until `give_up` says so.
    fn wait(&self, give_up: &dyn Fn() -> bool) {
        let mut his = self.his.lock().unwrap_or_else(|e| e.into_inner());
        while *his > 0 && !give_up() {
            his = self.over.wait_timeout(his, Duration::from_millis(200)).unwrap_or_else(|e| e.into_inner()).0;
        }
    }
}

/// The lane his own dictation is heard in, one at a time, apart from the radio's other jobs. It is his turn
/// ([`Turn`]) until what he said has settled: in the car, until he is told his computer has it.
pub(crate) fn dictation(asked: Receiver<Dictate>, with: Dictating) {
    let Dictating { link, session, store, wake, host, stop, calling, senses } = with;
    let ears = ears::Ears::new(senses.clone());
    while let Ok(Dictate { capture, mic, done, turn: _turn }) = asked.recv() {
        if stop.load(Ordering::SeqCst) {
            return;
        }
        let _here = still_here(&link, &calling);
        host.status(RadioStatus::Listening);
        let heard = ears.hear_captured(&*host, &capture, &*mic);
        // as he aims it now: he may have picked someone else while he talked
        let scope = senses.takes.aim(&capture.id).map_or_else(|| capture.aim.room.clone(), |a| a.room);
        let take = match &heard {
            Listened::Said { take: Some(take), .. } => Some(take.clone()),
            _ => None,
        };
        done(heard);
        // Whenever Speaker (call mode) is on — in CarPlay or eyes-free on the phone — narrate what became of his
        // words ("Sent to ...", or "Who is that for? ...") and automatically open the mic when awaiting his choice.
        let on = || calling.load(Ordering::SeqCst) && !stop.load(Ordering::SeqCst);
        if let Some(take) = take.filter(|_| on()) {
            let line = CallLine { link: &link, session: &session, store: &store, wake: &wake };
            in_the_car(&line, &*host, &ears, &senses.mouth, &take, scope, &on);
        }
        host.status(RadioStatus::Idle);
    }
}

/// What he said while Speaker is on, under `take`, has gone to his computer: once it answers he hears who got it
/// (or "Copy." if still in flight); and when it cannot tell who they are for, it narrates the question and choices
/// and opens the microphone at once for his spoken answer. Only while `on`.
pub(crate) fn in_the_car(line: &CallLine, host: &dyn RadioHost, ears: &ears::Ears, mouth: &mouth::Mouth, take: &str, scope: Option<String>, on: &dyn Fn() -> bool) {
    host.status(RadioStatus::Sending);
    let speaking = || host.status(RadioStatus::Speaking { agent: None, callsign: None });
    match ears.takes().wait_settled(take, COPY_WAIT, on) {
        Some(crate::takes::Settled::Taken) => {
            voice::say_until(host, mouth, COPY, &|| !on(), &speaking);
        }
        Some(crate::takes::Settled::Answered { say }) => {
            let words = if say.trim().is_empty() { COPY } else { say.as_str() };
            voice::say_until(host, mouth, words, &|| !on(), &speaking);
        }
        Some(crate::takes::Settled::Asked { say, question }) => {
            let heard = voice::say_until(host, mouth, &say, &|| !on(), &speaking);
            if on() && !say.trim().is_empty() && matches!(heard, voice::Said::Aloud) {
                // what he says next answers it
                if let Some(question) = question {
                    line.session.answering(question);
                }
                converse(line, host, ears, mouth, None, scope, Some(on));
            }
        }
        None => {}
    }
}

/// Everything the dictation lane is given to work with.
pub(crate) struct Dictating {
    pub(crate) link: Arc<Link>,
    pub(crate) session: Arc<Session>,
    pub(crate) store: Arc<Store>,
    pub(crate) wake: Arc<Wake>,
    pub(crate) host: Arc<dyn RadioHost>,
    pub(crate) stop: Arc<AtomicBool>,
    pub(crate) calling: Arc<AtomicBool>,
    pub(crate) senses: Arc<Senses>,
}

/// Everything the polling thread is given to work with.
pub(crate) struct Polling {
    pub(crate) jobs: Sender<Job>,
    pub(crate) link: Arc<Link>,
    pub(crate) host: Arc<dyn RadioHost>,
    pub(crate) stop: Arc<AtomicBool>,
    pub(crate) busy: Arc<AtomicBool>,
    pub(crate) calling: Arc<AtomicBool>,
    pub(crate) wake: Arc<Wake>,
    pub(crate) senses: Arc<Senses>,
}

/// Asks the tower for the next transmission, over and over. The tower only hands one out when the radio has
/// said it is ready, so this never gets ahead of the speaking.
pub(crate) fn poll(with: Polling) {
    let Polling { jobs, link, host, stop, busy, calling, wake, senses } = with;
    let mut online = false;
    let mut backoff = crate::retry::POLL;
    let mut joined = true;
    // the last transmission this radio got: a tower that gave it another since, in an answer that never
    // arrived, gives that one again
    let mut have = String::new();
    while !stop.load(Ordering::SeqCst) {
        // the turn first: a call started after the look below still ends the sleep
        let turn = wake.turn();
        if !calling.load(Ordering::SeqCst) {
            // not in call mode: ask for nothing, so the tower keeps transmissions for the chat or for later
            online = false;
            joined = true;
            wake.wait_since(turn, Duration::from_secs(30));
            continue;
        }
        // with no voice chosen there is nothing to read with: nothing is asked for, and it all stays in the chat
        if !senses.mouth.ready() {
            online = false;
            joined = true;
            wake.wait_since(turn, Duration::from_secs(5));
            continue;
        }
        // the first request after he turned reading aloud on says so, and only that one: the tower leaves old
        // news for the chat when he joins, and never because a radio was quiet for a while
        match link.next(joined, &have) {
            Ok(next) => {
                joined = false;
                if !online && !busy.load(Ordering::SeqCst) {
                    host.status(RadioStatus::Idle);
                }
                online = true;
                backoff.worked();
                if let Some(t) = next {
                    have = t.id.to_string();
                    if jobs.send(Job::Transmission(t)).is_err() {
                        return;
                    }
                }
            }
            Err(_) => {
                if online || backoff.fresh() {
                    host.status(RadioStatus::Offline);
                }
                online = false;
                thread::sleep(backoff.failed());
            }
        }
    }
}

/// Everything the thread that does the jobs is given to work with.
pub(crate) struct Working {
    pub(crate) jobs: Receiver<Job>,
    /// His turn: nothing is read while it lasts.
    pub(crate) turn: Arc<Turn>,
    pub(crate) link: Arc<Link>,
    pub(crate) session: Arc<Session>,
    /// The outbox: what he said on a call that his computer did not take there and then goes from it.
    pub(crate) store: Arc<Store>,
    pub(crate) wake: Arc<Wake>,
    pub(crate) host: Arc<dyn RadioHost>,
    pub(crate) stop: Arc<AtomicBool>,
    pub(crate) busy: Arc<AtomicBool>,
    pub(crate) calling: Arc<AtomicBool>,
    pub(crate) senses: Arc<Senses>,
}

pub(crate) fn work(with: Working) {
    let Working { jobs, turn, link, session, store, wake, host, stop, busy, calling, senses } = with;
    let ears = ears::Ears::new(senses.clone());
    while let Ok(job) = jobs.recv() {
        if stop.load(Ordering::SeqCst) {
            return;
        }
        busy.store(true, Ordering::SeqCst);
        match job {
            // He turned reading aloud off: what was on its way is not read, and what is being read stops at
            // once. It is all in the chat.
            Job::Transmission(_) if !calling.load(Ordering::SeqCst) => {
                link.tell::<airband_core::radio::wire::at::Ready>(&airband_core::radio::wire::Nothing {});
            }
            Job::Transmission(t) => {
                // he is speaking, or has yet to hear that what he said went: this waits
                turn.wait(&|| stop.load(Ordering::SeqCst) || !calling.load(Ordering::SeqCst));
                // speaking from its first sound, not while its voice is being made
                let speaking = RadioStatus::Speaking { agent: Some(t.agent.to_string()).filter(|a| !a.is_empty()), callsign: Some(t.callsign.clone()) };
                let on = || calling.load(Ordering::SeqCst) && !stop.load(Ordering::SeqCst);
                let heard = voice::say_until(&*host, &senses.mouth, &t.say, &|| !on(), &|| host.status(speaking.clone()));
                // "heard" is what takes it off the tower's list: if this is lost, he hears it once more, never zero
                // times. What made no sound was not heard: the tower is told why and keeps it.
                match heard {
                    voice::Said::Aloud => {
                        link.tell::<airband_core::radio::wire::at::Heard>(&Heard { id: t.id.clone() });
                        // The feed can arrive before or after the question. Never reopen one
                        // that was already answered while it was being read.
                        if t.kind == Kind::NeedsYou && !t.say.trim().is_empty() && on() {
                            let open = store.saved.lock().unwrap().history.iter().find(|m| m.id == t.id).is_none_or(|m| m.open);
                            if open && *turn.his.lock().unwrap_or_else(|e| e.into_inner()) == 0 {
                                let _here = still_here(&link, &calling);
                                let line = CallLine { link: &link, session: &session, store: &store, wake: &wake };
                                converse(&line, &*host, &ears, &senses.mouth, Some(t.id.to_string()), None, Some(&on));
                            }
                        }
                    }
                    voice::Said::Nothing(why) => {
                        link.tell::<airband_core::radio::wire::at::Unheard>(&airband_core::radio::Unheard { id: t.id.clone(), why });
                    }
                }
                link.tell::<airband_core::radio::wire::at::Ready>(&airband_core::radio::wire::Nothing {});
            }
            Job::Talk(re, scope) => {
                let _here = still_here(&link, &calling);
                let on = || calling.load(Ordering::SeqCst) && !stop.load(Ordering::SeqCst);
                converse(&CallLine { link: &link, session: &session, store: &store, wake: &wake }, &*host, &ears, &senses.mouth, re, scope, on().then_some(&on))
            }
        }
        busy.store(false, Ordering::SeqCst);
        host.status(RadioStatus::Idle);
    }
}

/// While he has the microphone open on a call this line asks the tower for nothing, and a tower that hears
/// nothing for long takes the radio for gone. So it is told, every quarter of a minute, that the radio is
/// still there, until the returned guard is dropped.
fn still_here(link: &Arc<Link>, calling: &Arc<AtomicBool>) -> impl Drop {
    struct Until(Arc<AtomicBool>);
    impl Drop for Until {
        fn drop(&mut self) {
            self.0.store(true, Ordering::SeqCst);
        }
    }
    let over = Arc::new(AtomicBool::new(false));
    if calling.load(Ordering::SeqCst) {
        let (link, over) = (link.clone(), over.clone());
        thread::spawn(move || {
            let mut waited = 0;
            while !over.load(Ordering::SeqCst) {
                thread::sleep(Duration::from_millis(500));
                waited += 1;
                if waited % 30 == 0 {
                    link.say_presence();
                }
            }
        });
    }
    Until(over)
}

/// What a call sends what he says by: the link now, and the outbox for what does not reach his computer now.
pub(crate) struct CallLine<'a> {
    pub(crate) link: &'a Link,
    pub(crate) session: &'a Session,
    pub(crate) store: &'a Store,
    pub(crate) wake: &'a Wake,
}

/// Open the microphone; send what he says; speak the tower's answer; listen again if the tower asks. With
/// Speaker on, he is told when his computer has his words and says nothing more. What he
/// says goes under the id of its recording, now and every time it is tried again, so his computer acts on it
/// once. The recording is kept until his computer has the words: what the relay keeps for it, and what could
/// not be sent now, goes into the outbox under that id, which sends it on and lets the recording go only when
/// his computer takes it.
pub(crate) fn converse(line: &CallLine, host: &dyn RadioHost, ears: &ears::Ears, mouth: &mouth::Mouth, mut re: Option<String>, scope: Option<String>, on: Option<&dyn Fn() -> bool>) {
    let speak = |text: &str| voice::say(host, mouth, text, &|| host.status(RadioStatus::Speaking { agent: None, callsign: None }));
    let off = || on.is_some_and(|active| !active());
    for _ in 0..MAX_ROUNDS {
        if off() { return; }
        host.status(RadioStatus::Listening);
        let (text, take) = match ears.hear(host, false, crate::takes::Aim { re: re.clone(), ..Default::default() }) {
            Listened::Said { text, take } => (text, take),
            // he was told why with the tone (`ears.rs`); on a call he may not be looking, so it is said too
            // and what the listening service could not be reached for is heard once it can be
            Listened::Unheard { why, .. } => {
                ears.unheard(&why);
                return speak(UNHEARD_ON_CALL);
            }
            Listened::Nothing | Listened::Cannot => return,
        };
        host.status(RadioStatus::Sending);
        match send_said(line, host, ears.takes(), &text, take, re.take(), scope.clone()) {
            Went::Answered(reply) => {
                let said = !reply.say.trim().is_empty() && matches!(
                    voice::say_until(host, mouth, &reply.say, &off, &|| host.status(RadioStatus::Speaking { agent: None, callsign: None })),
                    voice::Said::Aloud
                );
                if !reply.listen || !said {
                    return;
                }
            }
            Went::Say(text) => return speak(&text),
            Went::Quiet if on.is_some() => return speak(COPY),
            Went::Quiet => return,
        }
    }
}

/// What came of sending something he said on a call.
#[derive(Debug)]
pub(crate) enum Went {
    /// His computer answered.
    Answered(Reply),
    /// It is not with his computer yet, and he is told so: it is in the outbox.
    Say(String),
    /// His computer has it and has not said what came of it yet: that is in the chat when it does.
    Quiet,
}

/// Send what he said, under the id of its take (`take`), and keep its recording until his computer has it.
pub(crate) fn send_said(line: &CallLine, host: &dyn RadioHost, takes: &crate::takes::Takes, text: &str, take: Option<String>, re: Option<String>, scope: Option<String>) -> Went {
    let out = Outgoing { spoken: true, ..line.session.outgoing(take.clone().unwrap_or_else(|| random_hex(12)), text, re, scope, None) };
    let got = line.session.send(line.link, &out);
    went(line, host, takes, out, take, got)
}

/// What came of sending it, kept: anything of his that is not settled is in the outbox, which follows it from
/// there as it follows anything he typed.
fn went(line: &CallLine, host: &dyn RadioHost, takes: &crate::takes::Takes, out: Outgoing, take: Option<String>, got: Result<Sent, LinkError>) -> Went {
    let to_outbox = |out: Outgoing| {
        if let Some(take) = &take {
            takes.sent(take);
        }
        enqueue(line.store, line.wake, host, out);
    };
    match got {
        Ok(Sent::Answered(reply)) => {
            take.iter().for_each(|t| takes.taken(t));
            // the agents did not get it, or it is for one another computer has: it is kept in the chat as not
            // delivered (and sent on there), as anything of his is. What the tower said is still said to him
            crate::outbox::keep_answered(line.store, host, takes, out, &reply);
            Went::Answered(reply)
        }
        // His computer has it and has not said what came of it yet: the outbox asks after it from here, under
        // the same id, so what comes of it later (the agents did not get it) is kept with it in the chat
        Ok(Sent::Taken) => {
            take.iter().for_each(|t| takes.taken(t));
            enqueue(line.store, line.wake, host, Outgoing { stage: Stage::Taken, taken_at: Some(now_ms()), ..out });
            Went::Quiet
        }
        // the relay keeps it for his computer: the outbox follows it from here
        Ok(Sent::Left { away }) => {
            to_outbox(Outgoing { stage: Stage::Left, ..out });
            if away { Went::Say(AWAY.into()) } else { Went::Quiet }
        }
        Err(e) => {
            // in the one wording every failure is told in, after what did not happen. One that can never go
            // waits in the chat with why, for him to send again or let go; any other goes when it can.
            let never = e.retry() == Retry::Never;
            let why = e.said();
            let said = if never { format!("That was not sent. {why}") } else { format!("That was not sent yet. {why} It goes when it can.") };
            to_outbox(Outgoing { undelivered: never.then(|| NotDelivered::Refused { why: e.said() }), ..out });
            Went::Say(said)
        }
    }
}

/// Said on a call when what he said was not heard: its recording waits in the chat.
pub(crate) const UNHEARD_ON_CALL: &str = "I didn't catch that. It's in the chat to try again.";

#[cfg(test)]
mod tests {
    use super::*;
    use crate::link::Transport;

    /// A tower that answers every utterance with this, or cannot be reached.
    struct Tower(Result<(u16, Value), LinkError>);
    impl Transport for Tower {
        fn exchange(&self, _: crate::link::Asked) -> Result<(u16, Value), LinkError> {
            self.0.clone()
        }
    }
    fn line_to(tower: Tower) -> (Link, Session, Store, Wake) {
        let link = Link::through(Arc::new(tower), crate::link::Trail::open(None, crate::engines::DeviceKind::Phone));
        (link, Session::default(), Store::open("", None), Wake::default())
    }
    /// A take with words heard in it.
    fn heard(takes: &crate::takes::Takes) -> String {
        let rec = takes.begin(crate::takes::Aim::default());
        let id = rec.id.clone();
        takes.ended(rec, ears::Got::Words(Some("ship it".into())));
        id
    }
    struct Quiet;
    impl Microphone for Quiet {}
    impl Speaker for Quiet {}
    impl Screen for Quiet {
        fn told(&self, _: String) {}
        fn status(&self, _: RadioStatus) {}
        fn outbox(&self, _: Vec<Outgoing>, _: Option<crate::Note>) {}
        fn hearing(&self, _: String) {}
        fn unplaced(&self, _: Outgoing, _: Option<String>, _: Vec<String>) {}
    }
    impl Engine for Quiet {}
    impl Typed for Quiet {}

    #[test]
    fn what_he_said_on_a_call_that_did_not_reach_his_computer_waits_in_the_outbox_under_its_takes_id() {
        let (link, session, store, wake) = line_to(Tower(Err(LinkError::Unreachable(Way::Paired))));
        let line = CallLine { link: &link, session: &session, store: &store, wake: &wake };
        let takes = crate::takes::Takes::default();
        let take = heard(&takes);
        let went = send_said(&line, &Quiet, &takes, "ship it", Some(take.clone()), None, Some("team-1".into()));
        assert!(matches!(went, Went::Say(_)), "{went:?}");
        // one id for the one thing he said: tried again from the outbox, his computer acts on it once
        let outbox = store.saved.lock().unwrap().outbox.clone();
        assert_eq!(outbox.iter().map(|o| (o.id.as_str(), o.scope.as_deref(), o.undelivered.is_none())).collect::<Vec<_>>(), [(take.as_str(), Some("team-1"), true)]);
        // its recording is kept, and it is the outbox's to send
        assert!(takes.all().iter().any(|t| t.id == take && matches!(t.stage, crate::takes::Stage::Sent { .. })));
    }

    #[test]
    fn what_his_computer_answered_on_a_call_lets_its_recording_go() {
        let answered = serde_json::to_value(airband_core::radio::Outcome::Answered { reply: Reply { say: "Sent to shop two.".into(), ..Reply::default() } }).unwrap();
        let (link, session, store, wake) = line_to(Tower(Ok((200, answered))));
        let line = CallLine { link: &link, session: &session, store: &store, wake: &wake };
        let takes = crate::takes::Takes::default();
        let take = heard(&takes);
        let went = send_said(&line, &Quiet, &takes, "ship it", Some(take), None, None);
        assert!(matches!(&went, Went::Answered(r) if r.say == "Sent to shop two."), "{went:?}");
        assert!(takes.all().is_empty() && store.saved.lock().unwrap().outbox.is_empty());
    }

    #[test]
    fn what_his_computer_took_on_a_call_and_has_not_settled_is_followed_by_the_outbox_and_kept_if_the_agents_missed_it() {
        // after "taken" on a call the message was in no outbox: when his computer later said the agents did
        // not get it, nothing kept it as not delivered
        use airband_core::radio::{Missed, NotReachable, Outcome, Undelivered};
        let (link, session, store, wake) = line_to(Tower(Err(LinkError::Unreachable(Way::Paired))));
        let line = CallLine { link: &link, session: &session, store: &store, wake: &wake };
        let takes = crate::takes::Takes::default();
        let take = heard(&takes);
        let out = Outgoing { spoken: true, ..session.outgoing(take.clone(), "ship it", None, None, None) };
        assert!(matches!(went(&line, &Quiet, &takes, out, Some(take.clone()), Ok(Sent::Taken)), Went::Quiet));
        // his computer has it: its recording has done its job, and the outbox asks after it under the same id
        assert!(takes.all().is_empty());
        let outbox = store.saved.lock().unwrap().outbox.clone();
        assert_eq!(outbox.iter().map(|o| (o.id.as_str(), o.stage, o.taken_at.is_some())).collect::<Vec<_>>(), [(take.as_str(), Stage::Taken, true)]);
        // what came of it, later: the agent did not get it. It stays in the chat as not delivered
        let missed = Reply { undelivered: Some(Box::new(Undelivered::Missed { missed: vec![Missed { agent: "a1".into(), why: NotReachable::NoWayIn }] })), ..Reply::default() };
        crate::outbox::settle(&store, &Quiet, &takes, &take, Outcome::Answered { reply: missed });
        let kept = store.saved.lock().unwrap().outbox.clone();
        assert!(matches!(kept.as_slice(), [o] if o.id == take && matches!(o.undelivered, Some(NotDelivered::Agents { .. }))), "{kept:?}");
    }

    /// A tower that answers each utterance in turn with the next of these, and keeps what it was sent.
    struct Answering {
        replies: Mutex<Vec<Reply>>,
        got: Mutex<Vec<Value>>,
    }
    impl Transport for Answering {
        fn exchange(&self, asked: crate::link::Asked) -> Result<(u16, Value), LinkError> {
            self.got.lock().unwrap().push(asked.body.clone());
            let reply = self.replies.lock().unwrap().remove(0);
            Ok((200, serde_json::to_value(airband_core::radio::Outcome::Answered { reply }).unwrap()))
        }
    }
    /// A car: it says what it is given, and he answers with the next of `answers`.
    #[derive(Default)]
    struct Car {
        listened: Mutex<usize>,
        said: Mutex<Vec<String>>,
        answers: Mutex<Vec<String>>,
    }
    impl Microphone for Car {}
    impl Speaker for Car {}
    impl Screen for Car {
        fn told(&self, _: String) {}
        fn status(&self, _: RadioStatus) {}
        fn outbox(&self, _: Vec<Outgoing>, _: Option<crate::Note>) {}
        fn hearing(&self, _: String) {}
        fn unplaced(&self, _: Outgoing, _: Option<String>, _: Vec<String>) {}
    }
    impl Engine for Car {}
    impl Typed for Car {
        fn speak(&self, text: String) {
            self.said.lock().unwrap().push(text);
        }
        fn listen(&self) -> Option<String> {
            *self.listened.lock().unwrap() += 1;
            let mut answers = self.answers.lock().unwrap();
            (!answers.is_empty()).then(|| answers.remove(0))
        }
    }

    #[test]
    fn speaker_listens_once_after_a_spoken_question_and_never_for_silence_or_a_report() {
        for (kind, say, voice, listens) in [
            ("needs-you", "Allow?", true, 1),
            ("needs-you", "Allow?", false, 0),
            ("needs-you", " ", true, 0),
            ("report", "Done.", true, 0),
        ] {
            let host = Arc::new(Car::default());
            let senses = Arc::new(Senses::default());
            if voice { senses.mouth.set(Some(crate::mouth::Own::Host)); }
            senses.ears.set(Some(ears::Own::Host));
            let (link, session, store, wake) = line_to(Tower(Ok((200, serde_json::json!({})))));
            let (tx, jobs) = std::sync::mpsc::channel();
            let t = serde_json::from_value(serde_json::json!({ "id": "q1", "callsign": "shop", "kind": kind, "say": say })).unwrap();
            tx.send(Job::Transmission(t)).unwrap();
            drop(tx);
            let store = Arc::new(store);
            work(Working {
                jobs, turn: Arc::default(), link: Arc::new(link), session: Arc::new(session), store: store.clone(),
                wake: Arc::new(wake), host: host.clone(), stop: Arc::default(), busy: Arc::default(),
                calling: Arc::new(AtomicBool::new(true)), senses,
            });
            assert_eq!(*host.listened.lock().unwrap(), listens, "{kind} {say} voice={voice}");
            assert!(store.saved.lock().unwrap().outbox.is_empty());
        }
    }

    #[test]
    fn in_the_car_words_his_computer_could_not_place_are_asked_about_aloud_and_his_answer_takes_them() {
        use airband_core::ids::QuestionId;
        let tower = Arc::new(Answering { replies: Mutex::new(vec![Reply { say: "Sent to airband.".into(), came: airband_core::radio::Came::Done, settles: Some(QuestionId::new("q1")), ..Reply::default() }]), got: Mutex::default() });
        let link = Link::through(tower.clone(), crate::link::Trail::open(None, crate::engines::DeviceKind::Phone));
        let (session, store, wake) = (Session::default(), Store::open("", None), Wake::default());
        let line = CallLine { link: &link, session: &session, store: &store, wake: &wake };
        let senses = Arc::new(Senses::default());
        senses.mouth.set(Some(crate::mouth::Own::Host));
        senses.ears.set(Some(ears::Own::Host));
        let ears = ears::Ears::new(senses.clone());
        let car = Car { answers: Mutex::new(vec!["airband".into()]), ..Car::default() };
        // what he said went, and his computer asked who it is for: it is kept as not delivered
        let take = heard(ears.takes());
        ears.takes().sent(&take);
        store.change(|s| s.outbox.push(Outgoing { stage: crate::Stage::Taken, ..Outgoing::new(take.clone(), "ship it".into(), None, None, None, Vec::new(), Vec::new()) }));
        let asking = Reply { say: "Who is that for? Airband or shop two.".into(), listen: true, ask: vec!["a1".into(), "a2".into()], question: Some(QuestionId::new("q1")), ..Reply::default() };
        crate::outbox::settle(&store, &car, ears.takes(), &take, airband_core::radio::Outcome::Answered { reply: asking });
        assert_eq!(store.saved.lock().unwrap().outbox.len(), 1);
        in_the_car(&line, &car, &ears, &senses.mouth, &take, None, &|| true);
        // he is asked, never told it went; then told where his answer took it
        assert_eq!(*car.said.lock().unwrap(), ["Who is that for? Airband or shop two.", "Sent to airband."]);
        // his answer went as the answer to that question
        let got = tower.got.lock().unwrap().clone();
        assert_eq!((got.len(), got[0]["text"].as_str(), got[0]["answers"].as_str()), (1, Some("airband"), Some("q1")));
        // and the words it took with it are no longer kept as not delivered
        assert!(store.saved.lock().unwrap().outbox.is_empty());
    }
}
