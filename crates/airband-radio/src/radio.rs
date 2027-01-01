//! One paired computer's radio: its link, its jobs thread, and everything a host can ask of it.
use super::*;
use airband_core::radio::wire::{self, Nothing, at};
mod asks;
mod engine_asks;
mod picture;
mod video;
mod upload;
mod wake;
pub(crate) use upload::UploadEnd;
pub(crate) use wake::Wake;



/// What is kept for him on one computer's behalf and outlasts the radio talking to it: what he sends next takes
/// (the files he attached, the question it answers), and what is saved on the device (his unsent messages, the
/// recent chat). A desk starts a new radio for a computer on every reconnect and hands it the same, so nothing he
/// was about to send is lost, and only one copy of the saved file is ever written.
#[derive(Clone)]
pub(crate) struct Kept {
    pub(crate) session: Arc<Session>,
    pub(crate) store: Arc<Store>,
    /// The record of how requests went, beside the saved chat on this device.
    pub(crate) trail: Arc<crate::link::Trail>,
}
/// What he is told of an answer his computer could not take yet, after why, on this kind of device.
pub(crate) fn kept_for_later(on: DeviceKind) -> String {
    format!("It is on {} and goes when it can.", on.this())
}

impl Kept {
    pub(crate) fn open(data_dir: &str, host: Arc<dyn RadioHost>) -> Kept {
        let trail = crate::link::Trail::open((!data_dir.is_empty()).then(|| std::path::Path::new(data_dir).join("trail.json")), host.device_kind());
        Kept { session: Arc::default(), store: Arc::new(Store::open(data_dir, Some(host))), trail }
    }
}

pub struct Radio {
    pub(crate) jobs: Mutex<Sender<Job>>,
    /// His own dictation, heard in a lane of its own ([`call::dictation`]).
    pub(crate) dictations: Mutex<Sender<call::Dictate>>,
    /// His turn: nothing is read to him while it lasts ([`call::Turn`]).
    turn: Arc<call::Turn>,
    pub(crate) stop: Arc<AtomicBool>,
    pub(crate) calling: Arc<AtomicBool>,
    pub(crate) link: Arc<Link>,
    /// What the next thing he says takes with it: files he attached, the question it answers.
    pub(crate) session: Arc<Session>,
    pub(crate) store: Arc<Store>,
    pub(crate) host: Arc<dyn RadioHost>,
    pub(crate) wake: Arc<Wake>,
    /// What he chose to listen and speak with on this device.
    pub(crate) senses: Arc<Senses>,
    /// The roster as last seen, by the tower's number for it: sent back so a wait also ends when it changes.
    pub(crate) roster: std::sync::atomic::AtomicU64,
    /// Goes up each time a reading aloud is started or stopped: one that finds it changed leaves off.
    pub(crate) reading: std::sync::atomic::AtomicU64,
    /// Open streaming video caches, by video id, shared across byte-range reads until promoted to disk.
    pub(crate) video_streams: video::VideoStreams,
}

impl Radio {
    /// Start working with the tower this pairing link leads to (the link `airband pair` prints). Returns at
    /// once; fails only if the link is not a pairing link. `data_dir` is a folder of the app's own where
    /// unsent messages and the recent chat are kept across restarts; empty keeps nothing.
    pub fn start(link: String, data_dir: String, host: Arc<dyn RadioHost>) -> Result<Arc<Self>, RadioError> {
        // a radio on its own is a text radio (a terminal): what is said is shown by the host and what he says
        // is a line he types. That is what it is started with, as its choice for each.
        let senses = Senses::default();
        senses.mouth.set(Some(mouth::Own::Host));
        senses.ears.set(Some(ears::Own::Host));
        let kept = Kept::open(&data_dir, host.clone());
        Self::start_with(link, host, Arc::new(senses), kept, None)
    }

    /// Chat, for a bad connection: take what he typed and keep trying until the tower has it. Returns at
    /// once. The host hears about progress through `outbox`. Survives the app closing; gives up, and says
    /// so, after half an hour.
    ///
    /// Who it is for: tags at the start of the text if there are any; else the message `re` if he picked one;
    /// else the tower works it out from what he wrote, among the agents of the team `scope` names by its id
    /// (nothing for all of them).
    /// `label`, for a quick message, is the button's words: the chat shows those and the agent gets `text`.
    /// Returns the id it waits under, for following it.
    pub fn queue(&self, text: String, re: Option<String>, scope: Option<String>, label: Option<String>) -> String {
        self.queue_as(Outgoing { re, scope, label, ..Outgoing::of(text) }, Carry::Answer)
    }

    /// Put what he typed in the outbox, as [`Radio::queue`] does, and wait until there is nothing more to wait
    /// for: his computer has dealt with it, the relay keeps it for his computer, which is away, or it is not
    /// delivered. The outbox gets it through whenever it can, for as long as it takes; what came of it comes by
    /// the feed, which this follows meanwhile. For a host that has nothing else to do while it waits (a
    /// terminal).
    pub fn deliver_and_wait(self: &Arc<Self>, text: String, re: Option<String>) -> Waited {
        let id = self.queue(text, re, None, None);
        let waiting = Arc::new(AtomicBool::new(true));
        {
            let (radio, waiting) = (self.clone(), waiting.clone());
            thread::spawn(move || {
                while waiting.load(Ordering::SeqCst) && !radio.stop.load(Ordering::SeqCst) {
                    if radio.followed(airband_core::radio::wire::FeedQuery::WAIT_MOST).is_err() {
                        thread::sleep(crate::retry::FOLLOW_AGAIN);
                    }
                }
            });
        }
        let mut saved = self.store.saved.lock().unwrap();
        let came = loop {
            match saved.outbox.iter().find(|o| o.id == id) {
                None => break Waited::Delivered,
                Some(o) if o.undelivered.is_some() => break Waited::NotDelivered { message: Box::new(o.clone()) },
                Some(o) if o.stage == Stage::Left => break Waited::KeptByRelay,
                Some(_) => saved = self.store.moved.wait(saved).unwrap(),
            }
        };
        waiting.store(false, Ordering::SeqCst);
        came
    }
}

/// What came of something sent and waited for ([`Radio::deliver_and_wait`]).
#[derive(Debug)]
pub enum Waited {
    /// His computer has dealt with it.
    Delivered,
    /// The relay keeps it for his computer, which is away: it goes when that computer is back. He has been
    /// told so.
    KeptByRelay,
    /// It is not delivered: why is with it ([`Outgoing::why_not_delivered`]). It stays kept for him to send
    /// again or let go.
    NotDelivered { message: Box<Outgoing> },
}

/// What a message in the outbox takes with it from what he has armed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Carry {
    /// His own next words: the files he attached and the question he was asked go with them.
    Answer,
    /// Not his next words: it goes as it is.
    Nothing,
}


/// What became of an answer given from a notification, with the words he is told when it did not go now.
#[derive(Debug, Clone, PartialEq, uniffi::Enum)]
pub enum AnswerOutcome {
    /// His computer has it.
    Sent,
    /// It is kept on the phone and goes when it can.
    KeptForLater { why: String },
    /// It did not go, and why: it is kept in the chat as not delivered, to send again or let go.
    Refused { why: String },
    /// The computer it was for is no longer paired.
    NotPaired { why: String },
    /// It answered a request for leave that had already ended: nothing was allowed or refused, and nothing is to
    /// send again. News, not a failure: the request's line says how it ended.
    Over { why: String },
}
/// What he is told of an answer from a notification that his computer had and its agent did not get.
const NOT_DELIVERED_THERE: &str = "Not delivered. It\u{2019}s in the chat to try again.";
/// What follows why an answer from a notification did not go.
const KEPT_IN_CHAT: &str = "It\u{2019}s in the chat to try again.";

impl AnswerOutcome {
    /// Whether the answer is given, now or later: only then is the question no longer waiting on him.
    pub(crate) fn given(&self) -> bool {
        matches!(self, AnswerOutcome::Sent | AnswerOutcome::KeptForLater { .. })
    }
    /// Whether the question no longer waits on him: his answer is given, or what it answered had already ended.
    pub(crate) fn settled(&self) -> bool {
        self.given() || matches!(self, AnswerOutcome::Over { .. })
    }
}

/// What a notification tells him of an answer he gave from one: a title, and what he said with why.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct AnswerNotice {
    pub title: String,
    pub body: String,
}

/// The notification that tells him of his answer `text` to `callsign` (nothing when what it is called is not
/// known here): `outcome`, or still on its way when there is none yet and the time the system gave ran out.
/// Nothing when it went: there is nothing to tell.
#[uniffi::export]
pub fn answer_notice(outcome: Option<AnswerOutcome>, callsign: Option<String>, text: String) -> Option<AnswerNotice> {
    let to = |doing: &str| match &callsign {
        Some(c) => format!("{doing} to {c}"),
        None => doing.to_string(),
    };
    // a pick of who his words are for has no words of its own to quote
    let said = if text.is_empty() { String::new() } else { format!("\u{201C}{text}\u{201D}. ") };
    let (title, why) = match outcome {
        None => (to("Still sending"), "Open airband to check.".to_string()),
        Some(AnswerOutcome::Sent) => return None,
        Some(AnswerOutcome::KeptForLater { why }) => (to("Waiting to send"), why),
        Some(AnswerOutcome::Refused { why } | AnswerOutcome::NotPaired { why }) => (to("Not delivered"), why),
        // nothing to send again: only what became of it
        Some(AnswerOutcome::Over { why }) => return Some(AnswerNotice { title: callsign.unwrap_or_else(|| "Request over".into()), body: why }),
    };
    Some(AnswerNotice { title, body: format!("{said}{why}") })
}

/// The tower says it keeps another chat than the one the lines kept here came from. Either not saying is not
/// another: a tower from before `log`, or the first feed this phone has had of it.
fn other_log(kept: &str, said: &str) -> bool {
    !kept.is_empty() && !said.is_empty() && kept != said
}

/// Two lines under one number: the tower that gave both forgot the first.
fn forgot<'a>(lines: impl Iterator<Item = (u64, &'a str)>) -> bool {
    let mut by_seq: std::collections::HashMap<u64, &str> = std::collections::HashMap::new();
    lines.into_iter().any(|(seq, id)| by_seq.insert(seq, id).is_some_and(|was| was != id))
}

#[cfg(test)]
mod forgot_tests {
    #[test]
    fn a_number_given_to_two_lines_means_the_tower_forgot_the_first() {
        use super::forgot;
        assert!(!forgot([(1, "a"), (2, "b"), (3, "c")].into_iter()));
        // the same line again, replaced by its current form, is not forgetting
        assert!(!forgot([(1, "a"), (2, "b"), (2, "b")].into_iter()));
        // lines 1654 on were kept in memory and lost; their numbers were given again
        assert!(forgot([(1653, "x"), (1654, "lost"), (1655, "lost too"), (1654, "new")].into_iter()));
    }

    #[test]
    fn another_chat_is_only_one_both_sides_name() {
        use super::other_log;
        assert!(other_log("a1", "b2"));
        assert!(!other_log("a1", "a1"));
        // a tower that does not say, and a phone that has not been told yet
        assert!(!other_log("a1", ""));
        assert!(!other_log("", "b2"));
    }
}

#[cfg(test)]
mod notice_tests {
    use super::*;

    #[test]
    fn an_answer_from_a_notification_is_told_by_what_became_of_it_and_never_names_a_guess() {
        let n = answer_notice(Some(AnswerOutcome::Refused { why: "Nope.".into() }), Some("shop 1".into()), "Yes".into()).unwrap();
        assert_eq!((n.title.as_str(), n.body.as_str()), ("Not delivered to shop 1", "\u{201C}Yes\u{201D}. Nope."));
        // a pick from "Who is that for?" quotes nothing
        let n = answer_notice(Some(AnswerOutcome::Refused { why: "Nope.".into() }), Some("shop 1".into()), String::new()).unwrap();
        assert_eq!(n.body, "Nope.");
        // who it was for is not known here: no stand-in name is made up
        assert_eq!(answer_notice(None, None, "Yes".into()).unwrap().title, "Still sending");
        assert_eq!(answer_notice(Some(AnswerOutcome::KeptForLater { why: "Later.".into() }), None, "Yes".into()).unwrap().title, "Waiting to send");
        assert_eq!(answer_notice(Some(AnswerOutcome::Sent), None, "Yes".into()), None);
    }

    /// An Allow on a request that had already ended allowed nothing, and is told as what became of it: not as
    /// something that failed to go, with nothing to send again. It no longer waits on him.
    #[test]
    fn an_answer_to_a_request_that_had_ended_is_news_and_not_a_failure() {
        let over = AnswerOutcome::Over { why: airband_core::radio::rules::REQUEST_OVER.into() };
        assert!(!over.given() && over.settled());
        let n = answer_notice(Some(over.clone()), Some("shop 1".into()), "Allow".into()).unwrap();
        assert_eq!((n.title.as_str(), n.body.as_str()), ("shop 1", airband_core::radio::rules::REQUEST_OVER));
        assert_eq!(answer_notice(Some(over), None, "Allow".into()).unwrap().title, "Request over");
    }
}

impl Radio {
    /// As [`Radio::start`], listening and speaking with what he chose on this device, and with what is kept for
    /// him on this computer's behalf ([`Kept`]).
    /// `transport`, when given, carries every request in place of the network ([`crate::link::Transport`]).
    pub(crate) fn start_with(link: String, host: Arc<dyn RadioHost>, senses: Arc<Senses>, kept: Kept, transport: Option<Arc<dyn crate::link::Transport>>) -> Result<Arc<Self>, RadioError> {
        let store = &kept.store;
        let me = store.saved.lock().unwrap().radio.clone();
        let me = if me.is_empty() { store.change(|s| { s.radio = format!("radio-{}", random_hex(4)); s.radio.clone() }) } else { me };
        // a link that is not a pairing link is refused whatever carries the requests
        let link = Pairing::parse(&link).map_err(|e| e.to_string()).and_then(|p| Link::new(p, &me, kept.trail.clone())).map_err(|reason| RadioError::BadLink { reason })?;
        let link = match transport {
            Some(transport) => Link::through(transport, kept.trail.clone()),
            None => link,
        };
        Ok(Self::start_on(link, host, senses, kept))
    }

    /// The same, to the demo's own computer: no pairing and no network.
    pub(crate) fn start_demo(demo: Arc<crate::demo::DemoTower>, host: Arc<dyn RadioHost>, senses: Arc<Senses>, kept: Kept) -> Arc<Self> {
        Self::start_on(Link::through(demo, kept.trail.clone()), host, senses, kept)
    }

    fn start_on(link: Link, host: Arc<dyn RadioHost>, senses: Arc<Senses>, kept: Kept) -> Arc<Self> {
        let Kept { session, store, trail: _ } = kept;
        {
            let saved = store.saved.lock().unwrap();
            if saved.relay_knew {
                link.relay_knew_before();
            }
            // where the computer said it can be reached straight: its first request tries there too
            if !saved.direct.is_empty() && link.direct_addrs().is_empty() {
                link.set_direct(saved.direct.clone());
            }
        }
        let (tx, rx) = channel();
        let stop = Arc::new(AtomicBool::new(false));
        let link = Arc::new(link);
        let busy = Arc::new(AtomicBool::new(false));
        let calling = Arc::new(AtomicBool::new(false));
        let wake = Arc::new(Wake::default());
        let turn = Arc::new(call::Turn::default());
        {
            let (link, session, store, wake, host, stop, busy, calling, senses, turn) = (link.clone(), session.clone(), store.clone(), wake.clone(), host.clone(), stop.clone(), busy.clone(), calling.clone(), senses.clone(), turn.clone());
            thread::spawn(move || work(call::Working { jobs: rx, turn, link, session, store, wake, host, stop, busy, calling, senses }));
        }
        {
            let (tx, stop, link, calling, host, wake, senses) = (tx.clone(), stop.clone(), link.clone(), calling.clone(), host.clone(), wake.clone(), senses.clone());
            thread::spawn(move || poll(call::Polling { jobs: tx, link, host, stop, busy, calling, wake, senses }));
        }
        let (said, asked) = channel();
        {
            let (link, session, store, wake, host, stop, calling, senses) = (link.clone(), session.clone(), store.clone(), wake.clone(), host.clone(), stop.clone(), calling.clone(), senses.clone());
            thread::spawn(move || call::dictation(asked, call::Dictating { link, session, store, wake, host, stop, calling, senses }));
        }
        store.prune_pictures();
        {
            let (link, session, store, host, stop, wake, senses) = (link.clone(), session.clone(), store.clone(), host.clone(), stop.clone(), wake.clone(), senses.clone());
            thread::spawn(move || deliver_outbox(link, session, store, host, stop, wake, senses));
        }
        Arc::new(Radio { jobs: Mutex::new(tx), dictations: Mutex::new(said), turn, stop, calling, link, session, store, host, wake, senses, roster: std::sync::atomic::AtomicU64::new(0), reading: std::sync::atomic::AtomicU64::new(0), video_streams: video::VideoStreams::default() })
    }

    /// What this radio keeps for him that outlasts it: the next radio started for this computer takes it over.
    pub(crate) fn kept(&self) -> Kept {
        Kept { session: self.session.clone(), store: self.store.clone(), trail: self.link.trail.clone() }
    }

    /// Is this computer being reached straight, on its own network, and not through the relay?
    pub(crate) fn near(&self) -> bool {
        self.link.is_direct()
    }

    /// Read a question to him as a call reads it: who is asking, then its line in the chat's words, in the
    /// voice he chose on this device. Blocks until it has been heard or
    /// [`Radio::hush`] is called. False when it was not read: he is told why.
    pub(crate) fn read_question(&self, id: &str) -> bool {
        self.read_asked(id) == ReadOut::Heard
    }
    /// The same, saying also whether he left off the reading meanwhile ([`Radio::hush`]).
    pub(crate) fn read_asked(&self, id: &str) -> ReadOut {
        let mine = self.reading.fetch_add(1, Ordering::SeqCst) + 1;
        let heard = self.read_turn(id, mine);
        match (heard, self.reading.load(Ordering::SeqCst) == mine) {
            (_, false) => ReadOut::Stopped,
            (true, true) => ReadOut::Heard,
            (false, true) => ReadOut::Unread,
        }
    }
    fn read_turn(&self, id: &str, mine: u64) -> bool {
        let part = Some(airband_core::radio::Part::Asked);
        // With no voice chosen nothing can read it: he is told where to choose one, before anything is asked
        // of his computer.
        if !self.senses.mouth.ready() {
            self.host.told(voice::nothing_chosen());
            return false;
        }
        // His computer is asked for the words as they are read, and they are said here. When the voice he chose
        // cannot speak he is told why (`say_until` does), and nothing else reads it in its place.
        let words = match self.link.call::<at::Message>(Some(id), &wire::MessageQuery { form: Some(airband_core::radio::Form::Spoken), part }, &Nothing {}) {
            Ok(words) => words,
            Err(e) => {
                self.host.told(match RadioError::from(e) {
                    RadioError::Told { reason } => reason,
                    e => format!("That could not be read aloud. {}", e.said()),
                });
                return false;
            }
        };
        !words.text.trim().is_empty() && matches!(voice::say_until(&*self.host, &self.senses.mouth, &words.text, &|| self.reading.load(Ordering::SeqCst) != mine, &|| {}), voice::Said::Aloud)
    }
    /// Leave off reading aloud: a reading under way stops.
    pub(crate) fn hush(&self) {
        self.reading.fetch_add(1, Ordering::SeqCst);
    }

    /// He opened the microphone himself: listen until the host closes it and hand over what he said. Nothing
    /// is sent; the caller decides where it goes. What he says is written to its take already (`capture`, from
    /// the host's microphone `mic`): this hears it from there. When this radio has stopped, `done` is let go of unrun, and whoever made it hears it another
    /// way.
    pub(crate) fn dictate(&self, capture: Arc<crate::takes::Capture>, mic: Arc<dyn Microphone>, done: Box<dyn FnOnce(Listened) + Send>) {
        // his turn from now: nothing that comes while the lane gets to it is read over him
        let turn = self.turn.begin();
        self.dictations.lock().unwrap().send(call::Dictate { capture, mic, done, turn }).ok();
    }

    /// Put something in the outbox to go to the tower. What it takes with it is said by `carry`: his own next
    /// words take whatever he attached that has reached the tower and answer the question his computer last
    /// asked him back; anything else (a button, a command, words sent on to another agent) goes as it is and
    /// leaves both for what he says next. Returns the id it waits under.
    pub(crate) fn queue_as(&self, out: Outgoing, carry: Carry) -> String {
        let mut out = out;
        if carry == Carry::Answer {
            out.attachments.extend(self.session.take_armed());
            out.answers = out.answers.or_else(|| self.session.take_question());
        }
        let id = out.id.clone();
        self.enqueue(out);
        id
    }
    /// His own next words, with the files he sent them with ([`Outgoing::attachments`]): as [`Radio::queue_as`]
    /// with [`Carry::Answer`], but what is armed of `leave` (files still in his tray, for something he has not
    /// sent yet) stays armed.
    pub(crate) fn stage_his(&self, out: Outgoing, leave: &[String]) -> crate::store::PendingSave {
        let mut out = out;
        out.attachments.extend(self.session.take_armed_but(leave));
        out.answers = out.answers.or_else(|| self.session.take_question());
        crate::outbox::stage(&self.store, out)
    }

    pub(crate) fn finish_send(&self, save: crate::store::PendingSave) {
        crate::outbox::finish(&self.store, &self.wake, &*self.host, save);
    }

    /// Put it at the end of what is waiting to go ([`enqueue`]).
    fn enqueue(&self, out: Outgoing) {
        enqueue(&self.store, &self.wake, &*self.host, out);
    }

    /// Try again something that was not delivered: it goes to the end of what is waiting, as if just said. One
    /// his computer answered before goes under `fresh` ([`Outgoing::again`]); `to`, when given, is who it is
    /// for now (an agent just taken over). Returns the id it now waits under, if it was there.
    pub(crate) fn send_again(&self, id: &str, fresh: &str, to: Option<String>) -> Option<String> {
        let (now, waiting) = self.store.change(|s| {
            let now = s.outbox.iter().position(|o| o.id == id && o.undelivered.is_some()).map(|i| {
                let was = s.outbox.remove(i);
                if to.is_some()
                    && let Some(NotDelivered::WhoFor { question: Some(q), .. }) = &was.undelivered
                {
                    self.session.clear_question_if(q);
                }
                let under = if was.undelivered.as_ref().is_some_and(NotDelivered::answered) { fresh.to_string() } else { was.id.clone() };
                let again = was.again(under);
                let again = match &to {
                    Some(agent) => Outgoing { to: vec![agent.clone()], ..again },
                    None => again,
                };
                let under = again.id.clone();
                s.outbox.push(again);
                under
            });
            (now, s.outbox.clone())
        });
        self.wake.ring();
        self.host.outbox(waiting, None);
        now
    }
    /// The message waiting under this id, if it is here.
    pub(crate) fn unsent_one(&self, id: &str) -> Option<Outgoing> {
        self.store.saved.lock().unwrap().outbox.iter().find(|o| o.id == id).cloned()
    }
    /// He took back words of his that have not reached his computer or the relay yet: they leave the outbox
    /// and are never tried. Whether any were here.
    pub(crate) fn withdraw(&self, id: &str) -> bool {
        let (gone, waiting) = self.store.change(|s| {
            let before = s.outbox.len();
            s.outbox.retain(|o| !(o.id == id && o.stage == crate::Stage::Trying));
            (s.outbox.len() != before, s.outbox.clone())
        });
        if gone {
            self.host.outbox(waiting, Some(Note::nothing()));
        }
        gone
    }
    /// Let go of something that was not sent, or that is stuck on its way: tried in vain a while (it shows how
    /// the tries go, [`crate::desk::DeskOutgoing::trying`]), or handed over and still asked after. Returns it,
    /// if it was there, so its words can be put back for him to change.
    pub(crate) fn discard(&self, id: &str) -> Option<Outgoing> {
        let stuck = |o: &Outgoing| o.undelivered.is_some() || o.stage == crate::Stage::Handed || crate::desk::still_trying(o);
        let (gone, waiting) = self.store.change(|s| {
            let gone = s.outbox.iter().position(|o| o.id == id && stuck(o)).map(|i| s.outbox.remove(i));
            (gone, s.outbox.clone())
        });
        // with a note of nothing to say: it did not go, so it is not shown as on its way to the chat
        self.host.outbox(waiting, Some(Note::nothing()));
        gone
    }
    /// Every request that failed lately and every try at sending what he said, a line each, oldest first.
    /// Nothing he or an agent said is in it. It is kept on this device and sent nowhere.
    pub(crate) fn link_trail(&self) -> Vec<String> {
        self.link.trail()
    }
    /// How many of each kind of thing the tower is told in passing did not get there, since the app started.
    pub(crate) fn lost(&self) -> Vec<(&'static str, u32)> {
        self.link.lost()
    }
    /// How this computer can be reached each way, through the relay and at its own address, and which way is in
    /// use ([`Link::reach`]).
    pub(crate) fn reach(&self) -> (DeskPath, DeskPath, Option<DeskWay>) {
        self.link.reach()
    }

    /// A file he attached has reached the tower: the next thing he says or sends from this radio takes it along.
    pub(crate) fn arm(&self, id: String) {
        self.session.arm(id);
    }
    /// He took it off again before sending.
    pub(crate) fn disarm(&self, id: String) {
        self.session.disarm(&id);
    }
    /// The attached files still waiting for something to go with.
    pub(crate) fn armed(&self) -> Vec<String> {
        self.session.armed()
    }

    /// What he typed that has not been dealt with yet: on its way, with the relay, or given up on.
    pub fn unsent(&self) -> Vec<Outgoing> {
        self.store.saved.lock().unwrap().outbox.clone()
    }

    /// How far this computer's chat has been followed: the change count the last answer was good up to.
    pub(crate) fn followed_to(&self) -> u64 {
        self.store.saved.lock().unwrap().rev
    }

    /// The lines of this computer's chat that have these words in them, newest first, from everything it keeps:
    /// agents that have gone are among them. An error when its airband is older than the request, or it does
    /// not answer; [`Radio::kept_with`] then looks through what the phone has. Blocks.
    pub(crate) fn search(&self, words: &str) -> Result<Vec<airband_core::radio::Message>, RadioError> {
        Ok(self.link.call::<at::Search>(None, &wire::SearchQuery { q: words.into(), limit: None }, &Nothing {})?.messages)
    }

    /// The same from what the phone keeps of this computer's chat: for a computer that cannot be asked.
    pub(crate) fn kept_with(&self, words: &str) -> Vec<airband_core::radio::Message> {
        let words = words.trim().to_lowercase();
        let saved = self.store.saved.lock().unwrap();
        saved.history.iter().rev().filter(|m| !words.is_empty() && m.text.to_lowercase().contains(&words)).take(wire::SearchQuery::MOST as usize).cloned().collect()
    }

    /// When each agent last said something or was told something by him, from what the phone keeps of this
    /// computer's chat: the later of that and what `into` already has for it.
    pub(crate) fn newest_of(&self, into: &mut std::collections::HashMap<String, u64>) {
        let saved = self.store.saved.lock().unwrap();
        for m in &saved.history {
            for agent in m.agent.iter().map(|a| a.to_string()).chain(m.to_agents.iter().cloned()) {
                let at = into.entry(agent).or_default();
                *at = (*at).max(m.at);
            }
        }
    }

    /// The lines on either side of one line in its agent's chat, asked of its computer, oldest first. Blocks.
    pub(crate) fn lines_around(&self, id: &str) -> Result<Vec<airband_core::radio::Message>, RadioError> {
        Ok(self.link.call::<at::Around>(None, &wire::AroundQuery { id: id.into() }, &Nothing {})?.messages)
    }

    /// Messages in `agent`'s chat that carry pictures, videos, or files, newest first.
    pub(crate) fn agent_media(&self, agent: &str) -> Result<Vec<airband_core::radio::Message>, RadioError> {
        Ok(self.link.call::<at::Media>(None, &wire::MediaQuery { agent: agent.into(), limit: Some(wire::MediaQuery::MOST) }, &Nothing {})?.messages)
    }

    /// Those lines are kept with the rest of the chat, and stay however old they are until another found message
    /// is opened: an agent's chat then has the message he found in it, with what was said around it.
    pub(crate) fn keep_found(&self, lines: &[airband_core::radio::Message]) {
        *self.store.spared.lock().unwrap() = lines.iter().map(|m| m.id.to_string()).collect();
        self.store.change(|s| {
            for m in lines {
                match s.history.iter_mut().find(|h| h.id == m.id) {
                    Some(have) => *have = m.clone(),
                    None => s.history.push(m.clone()),
                }
            }
            s.history.sort_by_key(|m| m.seq);
            crate::store::trim(&mut s.history, &self.store.spared.lock().unwrap());
        });
    }

    /// One agent's newest lines, asked of its computer and kept with the rest of the chat: what he opens an
    /// agent's chat to read, when the others have said so much since that the phone no longer had them. True when
    /// there was a line the phone did not have. Blocks: call it off the main thread.
    pub(crate) fn catch_up(&self, agent: &str) -> Result<bool, RadioError> {
        let log = self.store.saved.lock().unwrap().log.clone();
        let ask = wire::FeedQuery { agent: Some(airband_core::ids::AgentId::new(agent)), limit: Some(airband_core::radio::rules::EACH_KEEPS as u32), ..Default::default() };
        let feed = self.link.call::<at::Feed>(None, &ask, &Nothing {})?;
        // another chat than the one kept here (its computer's was made again): the next round starts over
        if other_log(&log, &feed.log) {
            return Ok(false);
        }
        Ok(self.store.change(|s| {
            let mut new = false;
            for m in &feed.messages {
                match s.history.iter_mut().find(|h| h.id == m.id) {
                    Some(have) => *have = m.clone(),
                    None => {
                        s.history.push(m.clone());
                        new = true;
                    }
                }
            }
            s.history.sort_by_key(|m| m.seq);
            crate::store::trim(&mut s.history, &self.store.spared.lock().unwrap());
            new
        }))
    }

    /// The recent chat as last seen, from the device: there at once, with or without a connection.
    pub(crate) fn history(&self) -> Vec<ChatMessage> {
        self.store.saved.lock().unwrap().history.iter().cloned().map(chat).collect()
    }

    /// Chat: wait up to `wait_seconds` for anything new since the last call, across all agents, and return
    /// it. Keeps its own place, on the device, so nothing is fetched twice or missed between launches.
    /// Blocks: call it in a loop off the main thread.
    pub fn follow(&self, wait_seconds: u32) -> Result<ChatFeed, RadioError> {
        self.followed(wait_seconds).map(|f| f.chat).map_err(Into::into)
    }

    /// The same, with what went wrong as it was: the desk tells a computer that refuses this phone from one
    /// it cannot reach.
    pub(crate) fn followed(&self, wait_seconds: u32) -> Result<Followed, LinkError> {
        let (after, since, log) = {
            let saved = self.store.saved.lock().unwrap();
            (saved.after, saved.rev, saved.log.clone())
        };
        let roster = self.roster.load(Ordering::SeqCst);
        // with an address of the tower's still to try, this request does not wait for news: it only finds out
        // whether the tower is there, so the straight path is in use (and shown) within a moment
        let wait = if self.link.untried() { 0 } else { wait_seconds };
        let ask = wire::FeedQuery { since: Some(since), roster: Some(roster), wait, ..Default::default() };
        let feed = self.link.call::<at::Feed>(None, &ask, &Nothing {})?;
        self.roster.store(feed.roster_rev, Ordering::SeqCst);
        self.link.set_direct(feed.direct.clone());
        // what has come of things he said: a typed message leaves the outbox, and whoever is waiting on
        // something said aloud is given its answer
        for told in &feed.answers {
            if let airband_core::radio::Outcome::Answered { reply } = &told.outcome {
                self.session.asked(reply);
                self.link.answered(&told.id, reply);
            }
            settle(&self.store, &*self.host, &self.senses.takes, &told.id, told.outcome.clone());
        }
        if !feed.answers.is_empty() {
            self.wake.ring();
        }
        // the tower's log is behind ours: it was reset. Start over rather than wait for numbers that will not come.
        // or it keeps another chat than the one these lines came from (made again, or one that could not be
        // read): its numbers may be ahead of ours and still name none of them. A tower that does not say, never
        let reset = feed.seq < after || feed.rev < since || other_log(&log, &feed.log);
        self.store.change(|s| {
            s.relay_knew = self.link.relay_knew(s.relay_knew);
            s.direct = feed.direct.clone();
            if reset {
                s.history.clear();
                s.after = 0;
            }
            if !feed.log.is_empty() {
                s.log = feed.log.clone();
            }
            // after a reset this answer held nothing (it was asked for changes since a count the tower has not
            // reached): ask again from the start, and the newest lines come at once
            s.rev = if reset { 0 } else { feed.rev };
            s.after = feed.messages.iter().map(|m| m.seq).max().unwrap_or(s.after).max(s.after);
            // a line seen before is replaced by its current form: its short version was made, or its sender renamed
            for m in &feed.messages {
                match s.history.iter_mut().find(|h| h.id == m.id) {
                    Some(have) => *have = m.clone(),
                    None => s.history.push(m.clone()),
                }
            }
            s.history.sort_by_key(|m| m.seq);
            crate::store::trim(&mut s.history, &self.store.spared.lock().unwrap());
            // the tower forgot lines it had given (kept only in memory, then restarted) and gave their numbers
            // to new ones: what is kept here is no longer its chat. Start over from what it has now, so lines it
            // no longer has are not shown for ever, after everything else
            if forgot(s.history.iter().map(|m| (m.seq, m.id.as_str()))) {
                s.history.clear();
                s.after = 0;
                s.rev = 0;
            }
        });
        let (reading, reads_failed, peer_links) = (feed.reading.clone(), feed.reads_failed, feed.links.clone());
        Ok(Followed { chat: chat_feed(feed), reading, reads_failed, peer_links })
    }

    /// Call mode: transmissions are spoken one at a time and the microphone opens after each. Off by
    /// default; with it off the radio is silent and only the chat calls below do anything.
    pub fn set_call_mode(&self, on: bool) {
        self.calling.store(on, Ordering::SeqCst);
        self.wake.ring();
        self.stands(|p| p.on_call = on);
    }

    /// Chat: everything said since `after`, all of it or one team's (`team`) or one agent's (`agent`, its id),
    /// each message cut to a line or two. Waits up to `wait_seconds` (25 at most) for something new. Blocks:
    /// call it off the main thread.
    pub fn feed(&self, team: Option<String>, agent: Option<String>, after: u64, wait_seconds: u32) -> Result<ChatFeed, RadioError> {
        let ask = wire::FeedQuery { team: team.map(airband_core::ids::TeamId::new), agent: agent.map(airband_core::ids::AgentId::new), after, wait: wait_seconds, ..Default::default() };
        let feed = self.link.call::<at::Feed>(None, &ask, &Nothing {})?;
        self.link.set_direct(feed.direct.clone());
        Ok(chat_feed(feed))
    }

    /// Chat: send what he typed. Leading tags say who it is for: "@shop2 leave them", "@shop stop", "@all".
    /// With no tag it goes to whoever spoke last. Returns the tower's one-line answer ("Sent to shop two.").
    /// `re` is the id of the message he is replying to, when he picked one.
    pub fn send(&self, text: String, re: Option<String>) -> Result<String, RadioError> {
        Ok(self.session.say(&self.link, &text, re, None, None)?.said())
    }

    /// Start a new agent in one of his teams, by the team's id, from a command line. Returns the tower's
    /// one-line answer.
    pub fn launch(&self, team: String, tool: Option<String>, model: Option<String>, effort: Option<String>, task: String) -> Result<String, RadioError> {
        let shown = "New chat".to_string();
        Ok(self.session.say(&self.link, &shown, None, None, Some(Act::Launch(airband_core::radio::Launch { team: airband_core::ids::TeamId::new(team), tool, model, effort, task, settings: Default::default(), account: None })))?.said())
    }

    /// These lines of the chat are on screen in front of him: the tower is told so, in the version of the
    /// protocol spoken with it ([`OnScreen::of`]).
    pub(crate) fn seen(&self, lines: &[ChatMessage]) {
        match OnScreen::of(self.link.speaks(), self.calling.load(Ordering::SeqCst), lines) {
            OnScreen::Seen(ids) if !ids.is_empty() => self.link.tell::<at::Seen>(&airband_core::radio::Seen { ids: ids.into_iter().map(Into::into).collect() }),
            OnScreen::Heard(ids) => ids.into_iter().for_each(|id| self.link.tell::<at::Heard>(&Heard { id: id.into() })),
            OnScreen::Seen(_) => {}
        }
    }

    /// He wants to say something unprompted (a button, Siri, a shortcut, a line typed in the terminal host):
    /// open the microphone when free. `re` is the id of the message he means to answer, when he picked one;
    /// without it the tower works out who it is for. `scope` is the team whose room he is looking at, which
    /// narrows that; nothing for all agents.
    pub fn talk(&self, re: Option<String>, scope: Option<String>) {
        self.jobs.lock().unwrap().send(Job::Talk(re, scope)).ok();
    }

    /// Stop for good. A transmission already being spoken finishes.
    pub(crate) fn stop(&self) {
        self.stop.store(true, Ordering::SeqCst);
        self.wake.ring();
        // what of the chat was yet to be written is on the device before the radio is let go
        self.store.settle();
    }
}

impl Drop for Radio {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        self.wake.ring();
    }
}

impl Radio {
    /// Whether the chat is in front of him, as the host last said: said by the request for the feed that
    /// follows it, which every round of following makes at once. Not told on its own as well: that would be a
    /// second request at the same moment, and on opening the app it would be the one to try the computer's own
    /// addresses, sending the feed the long way round meanwhile.
    pub(crate) fn set_away(&self, away: bool) {
        self.link.set_presence(|p| p.showing_chat = !away);
    }
    /// Where this radio stands has changed, perhaps: every request says so from now on, and when it is news
    /// the tower is told at once, without waiting for the next thing there is to ask it.
    fn stands(&self, change: impl FnOnce(&mut airband_core::radio::Presence)) {
        if self.link.set_presence(change) {
            let link = self.link.clone();
            thread::spawn(move || link.say_presence());
        }
    }

    /// Send an answer now and wait for the tower to have it: for an answer given where there are only seconds
    /// to send it in (a notification's button, with the app behind the lock screen). If it cannot be sent in
    /// that time it is left in the outbox under the same id, to go when it can, and the caller is told.
    pub(crate) fn answer_now(&self, text: String, re: String, act: Option<Act>) -> AnswerOutcome {
        // one record of it, tried now and kept as it is: a button's answer stays what the button stood for
        self.send_now(Outgoing::new(random_hex(12), text, Some(re), None, None, Vec::new(), Vec::new()).with_act(act.as_ref()))
    }

    /// His pick, from a notification, of the agent his held words are for (`held`, the id they are held under):
    /// sent now as `answers` with that one agent and no words, the way the app sends a pick. Blocks for some
    /// seconds at most.
    pub(crate) fn answer_who_for_now(&self, held: String, agent: String) -> AnswerOutcome {
        self.send_now(Outgoing { answers: Some(held), to: vec![agent], ..Outgoing::new(random_hex(12), String::new(), None, None, None, Vec::new(), Vec::new()) })
    }

    /// Send this now, trying a few times, and say what became of it ([`AnswerOutcome`]).
    fn send_now(&self, out: Outgoing) -> AnswerOutcome {
        let u = out.utterance();
        const _: () = assert!(crate::retry::NOW_TRIES > 0, "sent now is tried at least once");
        let mut failed = None;
        for attempt in 0..crate::retry::NOW_TRIES {
            if attempt > 0 {
                thread::sleep(crate::retry::NOW_APART);
            }
            match self.link.utterance_once(&u).0 {
                // Left with the relay for a computer that is away, or behind earlier words of his: it will get
                // there, and he should know it has not yet. The outbox follows it until his computer has it.
                Ok(Sent::Left { away }) => {
                    self.enqueue(Outgoing { stage: Stage::Left, ..out });
                    return AnswerOutcome::KeptForLater { why: if away { AWAY.into() } else { LinkError::Behind.said() } };
                }
                // an answer to a request for leave that had ended: it did nothing, and he is told so where he gave it
                Ok(Sent::Answered(reply)) if (reply.came == airband_core::radio::Came::RequestOver) => return AnswerOutcome::Over { why: reply.say },
                // a pick that came after the words it was for had gone, or were let go: nothing was sent, and why
                Ok(Sent::Answered(airband_core::radio::Reply { stale_answer: Some(stale), .. })) => return AnswerOutcome::Refused { why: crate::outbox::stale_said(stale.why) },
                // his computer has it: that is the answer given, unless it says the agent did not get it. Then
                // it is kept in the chat as not delivered, as anything of his is
                Ok(Sent::Answered(reply)) if crate::outbox::keep_answered(&self.store, &*self.host, &self.senses.takes, out.clone(), &reply) => {
                    return AnswerOutcome::Refused { why: NOT_DELIVERED_THERE.into() };
                }
                Ok(Sent::Taken | Sent::Answered(_)) => return AnswerOutcome::Sent,
                // it cannot be sent however often it is tried: he is told why, and it is kept in the chat as not
                // delivered, to send again or let go
                Err(e) if e.retry() == Retry::Never => {
                    let why = RadioError::from(e).said();
                    self.enqueue(Outgoing { undelivered: Some(NotDelivered::Refused { why: why.clone() }), ..out });
                    return AnswerOutcome::Refused { why: format!("{why} {KEPT_IN_CHAT}") };
                }
                Err(e) => failed = Some(e),
            }
        }
        self.enqueue(out);
        let failed = failed.expect("every try that did not return failed");
        AnswerOutcome::KeptForLater { why: format!("{} {}", failed.said(), kept_for_later(self.host.device_kind())) }
    }

}

/// One answer of the feed, as the desk takes it: the chat as it is shown, and what reads there by its ids, for
/// telling when that changes.
pub(crate) struct Followed {
    pub(crate) chat: ChatFeed,
    /// What reads there. Nothing when the computer does not say (its airband is older than `airband.radio/9`).
    pub(crate) reading: Option<airband_core::radio::Reading>,
    /// Why what reads there could not, the last time it was asked. Nothing while it works.
    pub(crate) reads_failed: Option<airband_core::providers::Trouble>,
    /// How its calls to his other computers go, as it says (0.9.42 on).
    pub(crate) peer_links: Vec<airband_core::radio::PeerLink>,
}

/// What telling a tower that lines are on screen in front of him comes to, by the version of the protocol spoken
/// with it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum OnScreen {
    /// `POST seen` with every line on screen: a tower of `airband.radio/9` decides what seeing them does.
    Seen(Vec<String>),
    /// `POST heard` for each of these: what a tower of 8 understood by a line on screen, as 8 said it.
    Heard(Vec<String>),
}

impl OnScreen {
    /// Lines on screen, to a tower that speaks `version`, from a radio on a call or not (`calling`). Version 8 had
    /// no word for "on screen": the radio told it `heard` for each line that was not his and did not wait on him,
    /// and nothing while it was on a call. That is spoken to a tower of 8 here, and nowhere else.
    pub(crate) fn of(version: u32, calling: bool, lines: &[ChatMessage]) -> OnScreen {
        if version >= 9 {
            return OnScreen::Seen(lines.iter().map(|m| m.id.clone()).collect());
        }
        OnScreen::Heard(if calling { Vec::new() } else { lines.iter().filter(|m| !m.his && !m.needs_you).map(|m| m.id.clone()).collect() })
    }
}

/// What came of reading a question to him.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ReadOut {
    /// It was said to the end.
    Heard,
    /// He left off the reading.
    Stopped,
    /// It could not be read, and he was told why.
    Unread,
}
