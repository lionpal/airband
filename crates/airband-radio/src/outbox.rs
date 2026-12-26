//! Getting his typed messages to the tower over a connection that may be slow, dropping or absent.
use super::*;

use crate::retry::{ASK_AFTER_LEFT, ASK_AGAIN};

/// Sends his typed messages in order, for as long as it takes. A slow or dropping connection (a plane, a
/// tunnel) only delays them; each carries an id, so one that got through but whose answer was lost is not
/// delivered twice when it is tried again.
///
/// A message is in the list until the tower says what came of it. The tower takes it at once and says so
/// (`Taken`); the outcome comes by the feed ([`settle`]) or to this asking again. The next message waits only
/// until his computer has the one before, so his words reach his agents in the order he said them; one taken,
/// kept by the relay for a computer that is away (`Left`), or handed over holds up nothing ([`next_in_turn`]).
///
/// What he said aloud goes under the id of its recording: when his computer takes it, the recording is deleted
/// ([`crate::takes::Takes::taken`]), and not before.
pub(crate) fn deliver_outbox(link: Arc<Link>, session: Arc<Session>, store: Arc<Store>, host: Arc<dyn RadioHost>, stop: Arc<AtomicBool>, wake: Arc<Wake>, senses: Arc<Senses>) {
    let mut backoff = crate::retry::OUTBOX;
    // when each message the tower has, or the relay keeps, is next asked after
    let mut ask_at: std::collections::HashMap<String, std::time::Instant> = Default::default();
    while !stop.load(Ordering::SeqCst) {
        // the turn first: something queued after the look below still ends the sleep
        let turn = wake.turn();
        let_handed_go(&store, &*host);
        // each that has had its time ends, whether or not it is next: one passed over for what he said after it
        // must not stay on its way for ever
        if give_up_on_overdue(&store, &*host) {
            continue;
        }
        let outbox = store.saved.lock().unwrap().outbox.clone();
        ask_at.retain(|id, _| outbox.iter().any(|o| o.id == *id));
        let now = std::time::Instant::now();
        let due = |o: &Outgoing| ask_at.get(&o.id).is_none_or(|at| now >= *at);
        let Some(next) = next_in_turn(&outbox, due, now_ms()).cloned() else {
            // nothing to do now: sleep until something is queued or settled, or the next is due
            let soonest = ask_at.values().map(|at| at.saturating_duration_since(now)).min().unwrap_or(Duration::from_secs(30));
            wake.wait_since(turn, soonest.clamp(Duration::from_millis(200), Duration::from_secs(30)));
            continue;
        };
        // it did not go and is not tried any more: it stays in the list with the reason, for him to send
        // again or let go. He is told once, wherever he is looking.
        let gave_up = |why: NotDelivered| fail(&store, &*host, &next.id, why);
        let staged = |stage: Stage| {
            store.change(|s| {
                if let Some(o) = s.outbox.iter_mut().find(|o| o.id == next.id) {
                    o.stage = stage;
                    // when his computer first had it, not when he wrote it: a message that waited hours with
                    // the relay is given its full half hour from when his computer took it
                    if stage == Stage::Taken && o.taken_at.is_none() {
                        o.taken_at = Some(now_ms());
                    }
                }
                s.outbox.clone()
            })
        };
        let utterance = next.utterance();
        link.keeps_at_relay(outbox.iter().any(|o| o.stage == Stage::Left && o.undelivered.is_none() && o.id != next.id));
        let (got, steps) = link.utterance_once(&utterance);
        // It went straight to his computer while the relay still keeps earlier words of his for it: these
        // arrive first. Worth a line, for whoever wonders about the order.
        let kept = outbox.iter().filter(|o| o.stage == Stage::Left && o.undelivered.is_none() && o.id != next.id).count();
        if kept > 0 && got.is_ok() && steps.last().is_some_and(|s| s.way == Way::Near && s.outcome.is_ok()) {
            link.remark(format!("a message went straight to the computer ahead of {kept} the relay still keeps for it"));
        }
        match got {
            Ok(Sent::Answered(reply)) => {
                backoff.worked();
                session.asked(&reply);
                settle(&store, &*host, &senses.takes, &next.id, airband_core::radio::Outcome::Answered { reply });
                // handed over, and a tool it went to has yet to say: asked after again, in case what it says
                // reaches the feed while this phone is not looking
                if store.saved.lock().unwrap().outbox.iter().any(|o| o.id == next.id && o.stage == Stage::Handed && o.undelivered.is_none()) {
                    ask_at.insert(next.id.clone(), now + ASK_AFTER_LEFT);
                }
            }
            Ok(Sent::Taken) => {
                backoff.worked();
                // his computer has it: the recording it was heard from has done its job
                senses.takes.taken(&next.id);
                // one handed over stays so while it is asked after
                if !matches!(next.stage, Stage::Taken | Stage::Handed) {
                    host.outbox(staged(Stage::Taken), None);
                }
                ask_at.insert(next.id.clone(), now + ASK_AGAIN);
            }
            Ok(Sent::Left { away }) => {
                backoff.worked();
                if !matches!(next.stage, Stage::Left | Stage::Handed) {
                    // said once, when it is first left: it will get there, and it has not yet
                    host.outbox(staged(Stage::Left), away.then(|| Note::new(AWAY, NoteLevel::Info)));
                }
                ask_at.insert(next.id.clone(), now + ASK_AFTER_LEFT);
            }
            Err(e) => {
                // how this try went, each way it was tried, stays with the message for him to see
                let trail = told(&steps);
                let waiting = store.change(|s| {
                    if let Some(o) = s.outbox.iter_mut().find(|o| o.id == next.id) {
                        (o.tries, o.last_tried, o.trail) = (o.tries + 1, now_ms(), trail.clone());
                    }
                    s.outbox.clone()
                });
                host.outbox(waiting, None);
                match after_failure(e.retry(), next.stage) {
                    AfterFailure::GiveUp => {
                        backoff.worked();
                        gave_up(NotDelivered::Refused { why: e.said() });
                    }
                    AfterFailure::AskAfter(then) => {
                        ask_at.insert(next.id.clone(), now + then);
                    }
                    AfterFailure::Soon => {
                        wake.wait_since(turn, backoff.failed());
                    }
                    AfterFailure::Later => wake.wait_since(turn, crate::retry::OUTBOX_LATER),
                }
            }
        }
    }
}

/// Every message that has had its time, not delivered, with why: for him to try again or delete, never shown as
/// on its way for longer. Whether any was.
fn give_up_on_overdue(store: &Store, host: &dyn RadioHost) -> bool {
    let now = now_ms();
    let overdue: Vec<(String, NotDelivered)> = store
        .saved
        .lock()
        .unwrap()
        .outbox
        .iter()
        .filter(|o| o.undelivered.is_none())
        .filter_map(|o| {
            let why = match o.stage {
                // with how the last try went, when there was one: "no connection" alone tells him nothing
                Stage::Trying if now.saturating_sub(o.at) > OUTBOX_EXPIRY_MS => NotDelivered::Expired,
                // His computer took it minutes ago and, asked again and again, still says only that it has it.
                // Sent again, it goes under the same id, so his computer never acts on it twice.
                Stage::Taken if o.taken_at.is_some_and(|taken| now.saturating_sub(taken) > crate::store::UNSETTLED_FOR_MS) => NotDelivered::NeverSettled,
                Stage::Left if now.saturating_sub(o.at) > airband_core::relay::HELD_FOR_MS => NotDelivered::AwayTooLong,
                _ => return None,
            };
            Some((o.id.clone(), why))
        })
        .collect();
    let any = !overdue.is_empty();
    for (id, why) in overdue {
        fail(store, host, &id, why);
    }
    any
}

/// Something that has been tried this long and still has not reached his computer no longer holds up what he
/// said after it: that goes first, and it is tried again after.
const HOLDS_UP_FOR_MS: u64 = 2 * 60 * 1000;

/// Which message to try or ask after now, of those in the outbox, oldest first; `due` says whether one is due to
/// be asked after again. The oldest still to reach his computer is next, so his words reach it in the order he
/// said them. Only one still to reach it holds up what comes after: his computer answers what one radio says in
/// the order it took it, so one it has taken (asked after while it is worked out), one the relay keeps, and one
/// handed over never hold up anything newer. Nor does one tried in vain for a while ([`HOLDS_UP_FOR_MS`]): what
/// he says next is tried first. Failing all of those, one that is due to be asked after.
fn next_in_turn(outbox: &[Outgoing], due: impl Fn(&Outgoing) -> bool, now: u64) -> Option<&Outgoing> {
    let open = || outbox.iter().filter(|o| o.undelivered.is_none());
    let stuck = |o: &Outgoing| o.tries > 0 && now.saturating_sub(o.at) > HOLDS_UP_FOR_MS;
    let to_send = || open().filter(|o| o.stage == Stage::Trying);
    to_send()
        .find(|o| !stuck(o))
        .or_else(|| to_send().next())
        .or_else(|| open().filter(|o| o.stage != Stage::Trying).find(|o| due(o)))
}

/// Put it at the end of what is waiting to go, wake the sender, and show him what waits: the one way into the
/// outbox.
pub(crate) fn enqueue(store: &Store, wake: &Wake, host: &dyn RadioHost, out: Outgoing) {
    let save = stage(store, out);
    finish(store, wake, host, save);
}

pub(crate) fn stage(store: &Store, out: Outgoing) -> crate::store::PendingSave {
    store.stage(|s| s.outbox.push(out)).1
}

pub(crate) fn finish(store: &Store, wake: &Wake, host: &dyn RadioHost, save: crate::store::PendingSave) {
    store.finish(save);
    let waiting = store.saved.lock().unwrap().outbox.clone();
    host.outbox(waiting, None);
    wake.ring();
}

/// What is done with a message after a try at it failed.
#[derive(Debug, PartialEq)]
enum AfterFailure {
    /// It ends here, and he is told: it holds up nothing behind it.
    GiveUp,
    /// His computer has it, or the relay does: it is asked after again then.
    AskAfter(Duration),
    /// Tried again in a moment, a little later each time.
    Soon,
    /// Tried again in a minute.
    Later,
}

/// By how the failure is to be retried and how far the message had got.
fn after_failure(retry: Retry, stage: Stage) -> AfterFailure {
    match (retry, stage) {
        // it can never be sent or asked after, however often it is tried: one his computer took and then
        // refuses for good (it no longer knows this phone, it says it is too old) ends too
        (Retry::Never, _) => AfterFailure::GiveUp,
        (_, Stage::Taken) => AfterFailure::AskAfter(ASK_AGAIN),
        (_, Stage::Left | Stage::Handed) => AfterFailure::AskAfter(ASK_AFTER_LEFT),
        (Retry::Soon, Stage::Trying) => AfterFailure::Soon,
        (Retry::Later, Stage::Trying) => AfterFailure::Later,
    }
}

/// It is not delivered and not tried any more, and why: it stays in the list for him to send again or let go,
/// and he is told.
fn fail(store: &Store, host: &dyn RadioHost, id: &str, why: NotDelivered) {
    let (text, waiting) = store.change(|s| {
        // quoted as he saw it
        let text = s.outbox.iter_mut().find(|o| o.id == id).map(|o| {
            o.undelivered = Some(why.clone());
            o.shown()
        });
        (text, s.outbox.clone())
    });
    if let Some(text) = text {
        if let Some(why) = waiting.iter().find(|o| o.id == id && matches!(o.act, Some(Act::Launch(_)))).and_then(Outgoing::why_not_delivered) {
            host.launch_answer(id, Err(why));
        }
        host.outbox(waiting, Some(Note::error(format!("Not delivered: “{}”.", opening(&text)))));
    }
}

/// The tower has said what came of something he said: by the feed, or to the outbox asking. A message that
/// is not in the list (it was settled already, or was never typed) is nothing more to do. His computer having
/// it, whatever came of it, is the fact the recording it was heard from is deleted on, before it leaves the list.
pub(crate) fn settle(store: &Store, host: &dyn RadioHost, takes: &crate::takes::Takes, id: &str, outcome: airband_core::radio::Outcome) {
    use airband_core::radio::Outcome;
    match &outcome {
        Outcome::Taken => takes.taken(id),
        Outcome::Answered { reply } => {
            takes.came_of(id, match kept_for(reply) {
                Some(NotDelivered::WhoFor { question, .. }) => crate::takes::Settled::Asked { say: reply.say.clone(), question },
                _ if reply.listen && reply.question.is_some() => crate::takes::Settled::Asked { say: reply.say.clone(), question: reply.question.as_ref().map(|q| q.as_str().to_string()) },
                _ => crate::takes::Settled::Answered { say: reply.say.clone() },
            });
            let_settled_go(store, host, reply);
        }
        Outcome::Rejected { .. } => {}
    }
    let Some(was) = store.saved.lock().unwrap().outbox.iter().find(|o| o.id == id).cloned() else { return };
    let gone = || {
        store.change(|s| {
            s.outbox.retain(|o| o.id != id);
            s.outbox.clone()
        })
    };
    let reply = match outcome {
        Outcome::Taken => return,
        Outcome::Rejected { why } => return fail(store, host, id, NotDelivered::Refused { why: LinkError::Rejected(why).said() }),
        Outcome::Answered { reply } => reply,
    };
    if matches!(was.act, Some(Act::Launch(_))) {
        host.launch_answer(id, Ok(&reply));
    }
    // he answered a "Who is that for?" whose words his computer no longer holds: nothing was sent, and he is
    // told why. Words that went, or were let go, are no longer his to send: they leave with it. Ones it no
    // longer knows of stay, for him to send again if they did not go.
    if let Some(stale) = &reply.stale_answer {
        let question = stale.question.as_str();
        let settled = stale.why != airband_core::radio::Stale::NotHeld;
        let waiting = store.change(|s| {
            s.outbox.retain(|o| o.id != id && !(settled && matches!(&o.undelivered, Some(NotDelivered::WhoFor { question: Some(q), .. }) if q == question)));
            s.outbox.clone()
        });
        return host.outbox(waiting, Some(Note::new(stale_said(stale.why), stale_level(stale.why))));
    }
    match kept_for(&reply) {
        // The agents it was for did not get it, all or some: it stays, with why, wherever he sent it from. It
        // leaves only when he lets it go, or sends it again and they get it.
        Some(why @ NotDelivered::Agents { .. }) => fail(store, host, id, why),
        // Not delivered: it is for an agent on another computer, or the tower cannot tell who it is for. It
        // stays here as not delivered while the host offers who it is for (and sends it on to an agent another
        // computer has), and leaves once it has gone there.
        Some(why) => {
            let waiting = store.change(|s| {
                s.outbox.iter_mut().filter(|o| o.id == id).for_each(|o| o.undelivered = Some(why.clone()));
                s.outbox.clone()
            });
            host.outbox(waiting, None);
            // the agents it might be for, by id
            host.unplaced(Outgoing { undelivered: Some(why), ..was }, reply.elsewhere.map(|a| a.into_string()), reply.ask.into_iter().map(|a| a.into_string()).collect());
        }
        // Asked after long enough, and told the same again: what his computer said the first time is all there
        // is to have here. It leaves the list as handed over; what the tool says later shows on his line in the
        // chat. Kept, it would be asked after for as long as the app runs, and show as on its way all that time.
        None if !reply.pending.is_empty() && was.handed_long_ago(now_ms()) => {
            host.landed(vec![was]);
            host.outbox(gone(), None);
        }
        // Handed over, and a tool it went to may still hold it at his computer or turn it away: it stays, never
        // sent again and holding up nothing, until his computer answers again with what came of it.
        None if !reply.pending.is_empty() => {
            let waiting = store.change(|s| {
                s.outbox.iter_mut().filter(|o| o.id == id).for_each(|o| {
                    o.stage = Stage::Handed;
                    // how long it has been asked after counts from when his computer had it, not from when he
                    // wrote it: words the relay kept for hours are asked after all the same
                    o.taken_at.get_or_insert(now_ms());
                });
                s.outbox.clone()
            });
            host.outbox(waiting, (!reply.say.is_empty() && reply.came != airband_core::radio::Came::Done).then(|| Note::new(reply.say.clone(), reply_level(&reply))));
        }
        // what was done as he asked shows as his own line in the chat; anything else he has to see
        None => {
            let note = (!reply.say.is_empty() && reply.came != airband_core::radio::Came::Done && was.stage != Stage::Handed).then(|| Note::new(reply.say.clone(), reply_level(&reply)));
            if went_to_chat(&was, &reply) {
                host.landed(vec![was]);
            }
            host.outbox(gone(), note);
        }
    }
}

/// Everything his computer handed over long ago ([`Outgoing::handed_long_ago`]) leaves the list, as handed over:
/// no longer asked after, and no longer shown as on its way. Whether any did.
pub(crate) fn let_handed_go(store: &Store, host: &dyn RadioHost) -> bool {
    let now = now_ms();
    let landed: Vec<Outgoing> = store.saved.lock().unwrap().outbox.iter().filter(|o| o.handed_long_ago(now)).cloned().collect();
    if landed.is_empty() {
        return false;
    }
    host.landed(landed);
    let waiting = store.change(|s| {
        s.outbox.retain(|o| !o.handed_long_ago(now));
        s.outbox.clone()
    });
    host.outbox(waiting, None);
    true
}

/// Whether a settled reply means `was` was recorded in the computer's chat under `was.id`, so the screen
/// should keep showing it as on its way until the chat brings that line. Covers both current towers (which
/// return `Came::Told` with no `Effect` when words are queued for a busy agent or held at its keyboard) and
/// older ones that did not set `Came::Done`.
fn went_to_chat(was: &Outgoing, reply: &Reply) -> bool {
    use airband_core::radio::{Came, Effect};
    if was.undelivered.is_some() {
        return false;
    }
    if reply.came == Came::Done || was.stage == Stage::Handed {
        return true;
    }
    if reply.came == Came::RequestOver || reply.listen || reply.question.is_some() {
        return false;
    }
    if matches!(was.act, Some(Act::Launch(_))) || matches!(was.act, Some(Act::Control { control }) if control != airband_core::routing::Control::Poke) {
        return false;
    }
    match reply.effect.as_deref() {
        Some(Effect::Sent { .. } | Effect::Leave { .. } | Effect::Answered) => true,
        Some(Effect::Launching(_) | Effect::NotLaunched { .. } | Effect::NeedsYesOrNo | Effect::NobodyStopped) => false,
        None => {
            reply.say.starts_with("Waiting for ")
                || reply.say.starts_with("Held: ")
                || reply.say.starts_with("Sent to ")
                || reply.say == airband_core::radio::rules::answered(true)
                || reply.say == airband_core::radio::rules::answered(false)
        }
    }
}

/// How to take what his computer said of something he sent, from what came of it: an agent started or his words
/// went is done, one that did not start is a failure, an answer that decided nothing asks something of him, and
/// anything else (a question back, a request for leave already over) is news.
pub(crate) fn reply_level(reply: &Reply) -> NoteLevel {
    use airband_core::radio::{Came, Effect};
    if reply.came == Came::RequestOver {
        return NoteLevel::Info;
    }
    match reply.effect.as_deref() {
        Some(Effect::Launching(_) | Effect::Sent { .. } | Effect::Leave { .. } | Effect::Answered) => NoteLevel::Done,
        Some(Effect::NotLaunched { .. }) => NoteLevel::Error,
        Some(Effect::NeedsYesOrNo) => NoteLevel::Warning,
        Some(Effect::NobodyStopped) | None => NoteLevel::Info,
    }
}

/// How to take why nothing went with his answer to a "Who is that for?": words that went or were let go are
/// news; words his computer no longer has may need sending again.
pub(crate) fn stale_level(why: airband_core::radio::Stale) -> NoteLevel {
    use airband_core::radio::Stale;
    match why {
        Stale::Sent | Stale::LetGo => NoteLevel::Info,
        Stale::NotHeld => NoteLevel::Warning,
    }
}

/// Why nothing went with his answer to a "Who is that for?", in words for him.
pub(crate) fn stale_said(why: airband_core::radio::Stale) -> String {
    use airband_core::radio::Stale;
    match why {
        Stale::Sent => "Nothing more sent: those words already went to the agent picked first.".into(),
        Stale::LetGo => "Nothing sent: those words were let go.".into(),
        Stale::NotHeld => "Nothing sent: your computer no longer has those words. Send them again if needed.".into(),
    }
}

/// Why an answer of his computer's leaves his words not delivered, when it does: the agents did not get them, or
/// the tower read them as for an agent another computer has, or could not tell who they were for.
fn kept_for(reply: &Reply) -> Option<NotDelivered> {
    match (&reply.undelivered, &reply.elsewhere) {
        (Some(why), _) => Some(NotDelivered::Agents { why: (**why).clone() }),
        (None, Some(agent)) => Some(NotDelivered::Elsewhere { agent: agent.to_string() }),
        (None, None) if !reply.ask.is_empty() => Some(NotDelivered::WhoFor { guesses: reply.ask.iter().map(|a| a.to_string()).collect(), question: reply.question.as_ref().map(|q| q.as_str().to_string()), all: reply.ask_all }),
        (None, None) => None,
    }
}

/// He answered "Who is that for?" and the words he was asked it about went with his answer: they leave the
/// outbox, where they were kept as not delivered.
pub(crate) fn let_settled_go(store: &Store, host: &dyn RadioHost, reply: &Reply) {
    let Some(question) = reply.settles.as_ref().map(|q| q.as_str()) else { return };
    let asked = |o: &Outgoing| matches!(&o.undelivered, Some(NotDelivered::WhoFor { question: Some(q), .. }) if q == question);
    if !store.saved.lock().unwrap().outbox.iter().any(asked) {
        return;
    }
    let waiting = store.change(|s| {
        s.outbox.retain(|o| !asked(o));
        s.outbox.clone()
    });
    host.outbox(waiting, None);
}

/// Something of his that was answered at once, never having been in the outbox (said on a call, an answer from
/// a notification): when the answer leaves it not delivered, it is kept in the outbox as such, as anything of
/// his is, and the host is told as for anything settled. One handed to a tool that has yet to say whether it lets
/// it in is kept too, as handed over ([`Stage::Handed`]), so what that tool says can still leave it not
/// delivered. True when it was kept as not delivered.
pub(crate) fn keep_answered(store: &Store, host: &dyn RadioHost, takes: &crate::takes::Takes, out: Outgoing, reply: &Reply) -> bool {
    let why = kept_for(reply);
    if why.is_none() && reply.pending.is_empty() {
        let_settled_go(store, host, reply);
        return false;
    }
    let id = out.id.clone();
    store.change(|s| {
        if !s.outbox.iter().any(|o| o.id == id) {
            s.outbox.push(Outgoing { undelivered: why.clone(), stage: Stage::Taken, ..out });
        }
    });
    settle(store, host, takes, &id, airband_core::radio::Outcome::Answered { reply: reply.clone() });
    why.is_some()
}

/// Why a message of his was not delivered, in a sentence for him. `named` says what an agent is called, by id.
pub(crate) fn not_delivered_why(o: &Outgoing, named: &dyn Fn(&str) -> String) -> String {
    use airband_core::radio::{NotReachable, Undelivered};
    let Some(why) = &o.undelivered else { return String::new() };
    match why {
        NotDelivered::Expired => expired(&o.trail),
        NotDelivered::NeverSettled => NEVER_SETTLED.into(),
        NotDelivered::AwayTooLong => "Your computer was away for over a week.".into(),
        NotDelivered::Refused { why } => why.clone(),
        NotDelivered::Agents { why: Undelivered::NobodyRunning } => "No agents are running.".into(),
        NotDelivered::Agents { why: Undelivered::Files } => "Too many files at once, or one hadn\u{2019}t arrived.".into(),
        NotDelivered::Agents { why: Undelivered::TeamGone } => "That team isn\u{2019}t on your computer anymore.".into(),
        NotDelivered::Agents { why: Undelivered::Missed { missed } } => {
            // a sentence for each reason, naming the agents it holds for
            let of = |kind: NotReachable| missed.iter().filter(|m| m.why == kind).map(|m| named(&m.agent)).collect::<Vec<_>>();
            let mut said = Vec::new();
            for kind in [NotReachable::NoWayIn, NotReachable::Gone, NotReachable::Failed, NotReachable::TurnedAway, NotReachable::Untold] {
                let names = of(kind);
                if names.is_empty() {
                    continue;
                }
                let who = and_list(&names);
                said.push(match kind {
                    NotReachable::NoWayIn => format!("airband can\u{2019}t send messages to {who}."),
                    NotReachable::Gone if names.len() == 1 => format!("{who} isn\u{2019}t running anymore."),
                    NotReachable::Gone => format!("{who} aren\u{2019}t running anymore."),
                    NotReachable::Failed => format!("Couldn\u{2019}t hand it to {who}."),
                    NotReachable::TurnedAway => format!("{who} didn\u{2019}t let it in."),
                    NotReachable::Untold => format!("airband restarted before {who} took it."),
                });
            }
            said.join(" ")
        }
        NotDelivered::Elsewhere { .. } => "That agent isn\u{2019}t running anymore.".into(),
        NotDelivered::WhoFor { .. } => "airband couldn\u{2019}t tell who it was for.".into(),
    }
}

/// Names as said in English: "a", "a and b", "a, b and c".
fn and_list(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

/// The start of what he said, for a note about it.
fn opening(text: &str) -> String {
    airband_core::prose::clip(text, 80)
}

/// How one try went, a sentence for each way it was tried that failed, without saying the same thing twice.
pub(crate) fn told(steps: &[Step]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for told in steps.iter().filter_map(|s| s.outcome.as_ref().err()).map(LinkError::said) {
        if !out.contains(&told) {
            out.push(told);
        }
    }
    out
}

/// What he is told of a message his computer took and, in five minutes, never said what came of.
pub(crate) const NEVER_SETTLED: &str = "Your computer didn\u{2019}t confirm it.";

/// What he is told of a message that half an hour of trying did not send.
fn expired(trail: &[String]) -> String {
    match trail {
        [] => "Couldn\u{2019}t send it for half an hour.".into(),
        last => format!("Couldn\u{2019}t send it for half an hour. {}", last.join(" ")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_message_his_computer_took_and_then_refuses_for_good_ends_and_holds_up_nothing() {
        assert_eq!(after_failure(Retry::Never, Stage::Taken), AfterFailure::GiveUp);
        assert_eq!(after_failure(Retry::Never, Stage::Left), AfterFailure::GiveUp);
        assert_eq!(after_failure(Retry::Never, Stage::Trying), AfterFailure::GiveUp);
        assert_eq!(after_failure(Retry::Soon, Stage::Taken), AfterFailure::AskAfter(ASK_AGAIN));
        assert_eq!(after_failure(Retry::Later, Stage::Left), AfterFailure::AskAfter(ASK_AFTER_LEFT));
        assert_eq!(LinkError::Refused(airband_core::radio::wire::Refusal::NotPaired).retry(), Retry::Never);
    }

    #[test]
    fn a_quick_message_is_quoted_by_the_words_he_saw() {
        let mut o = Outgoing::new("a".into(), "Keep going with what you planned, and say when it is done.".into(), None, None, Some("Keep going".into()), Vec::new(), Vec::new());
        assert_eq!(o.shown(), "Keep going");
        o.label = None;
        assert!(o.shown().starts_with("Keep going with"));
    }

    #[test]
    fn a_try_is_told_a_sentence_for_each_way_it_failed() {
        let step = |way, outcome| Step { at: 0, what: "POST /v1/radio/utterance".into(), way, outcome, ms: 3 };
        let steps = [step(Way::Relay, Err(LinkError::Away)), step(Way::Near, Err(LinkError::Unreachable(Way::Near))), step(Way::Kept, Err(LinkError::HoldRefused(507))), step(Way::Kept, Err(LinkError::HoldRefused(507))), step(Way::Near, Ok(200))];
        // each cause once, in the order tried; the try that worked says nothing
        assert_eq!(told(&steps), [LinkError::Away.said(), LinkError::Unreachable(Way::Near).said(), LinkError::HoldRefused(507).said()]);
        assert_eq!(expired(&[]), "Couldn\u{2019}t send it for half an hour.");
        assert_eq!(expired(&told(&steps[..1])), format!("{} {}", expired(&[]), LinkError::Away.said()));
    }

    /// A host that only keeps what it is told about the outbox.
    #[derive(Default)]
    /// What the outbox showed, how each note in it was to be taken, and which messages landed in the chat.
    struct Watching(Mutex<Vec<(Vec<Outgoing>, Option<String>)>>, Mutex<Vec<NoteLevel>>, Mutex<Vec<String>>);
    impl Microphone for Watching {}
    impl Speaker for Watching {}
    impl Screen for Watching {
        fn told(&self, _: String) {}
        fn outbox(&self, waiting: Vec<Outgoing>, note: Option<crate::Note>) {
            self.1.lock().unwrap().extend(note.as_ref().map(|n| n.level));
            self.0.lock().unwrap().push((waiting, note.map(|n| n.text)));
        }
        fn landed(&self, messages: Vec<Outgoing>) {
            self.2.lock().unwrap().extend(messages.into_iter().map(|o| o.id));
        }
        fn unplaced(&self, message: Outgoing, _: Option<String>, ask: Vec<String>) {
            self.0.lock().unwrap().push((vec![message], Some(format!("unplaced: {}", ask.join(", ")))));
        }
        fn status(&self, _: RadioStatus) {}
        fn hearing(&self, _: String) {}
    }
    impl Engine for Watching {}
    impl Typed for Watching {}

    #[test]
    fn a_message_that_cannot_go_is_kept_with_its_reason_and_holds_up_nothing() {
        let host = Arc::new(Watching::default());
        // a relay nobody is at
        let radio = Radio::start(format!("airband://pair?relay=http%3A%2F%2F127.0.0.1%3A9&secret={}&name=Mac", "ab".repeat(32)), String::new(), host.clone()).unwrap();
        let outbox = || radio.store.saved.lock().unwrap().outbox.clone();
        let until = |what: &dyn Fn(&[Outgoing]) -> bool| {
            for _ in 0..200 {
                if what(&outbox()) {
                    return true;
                }
                thread::sleep(Duration::from_millis(50));
            }
            false
        };
        radio.queue("the first thing".into(), None, None, None);
        // tried, and how the try went is with the message
        assert!(until(&|o| o.first().is_some_and(|m| m.tries >= 1 && m.last_tried > 0 && m.trail == [LinkError::Unreachable(Way::Relay).said()])), "{:?}", outbox());
        // half an hour on, it is given up on: it stays, with the reason, and he is told once
        radio.store.change(|s| s.outbox[0].at = 1);
        radio.wake.ring();
        assert!(until(&|o| o[0].undelivered == Some(NotDelivered::Expired) && not_delivered_why(&o[0], &|a| a.to_string()) == expired(&[LinkError::Unreachable(Way::Relay).said()])), "{:?}", outbox());
        let notes: Vec<String> = host.0.lock().unwrap().iter().filter_map(|(_, note)| note.clone()).collect();
        assert_eq!(notes.len(), 1);
        assert_eq!(notes[0], "Not delivered: “the first thing”.");
        // what he says next is tried all the same
        let second = radio.queue("the second thing".into(), None, None, None);
        assert!(until(&|o| o.len() == 2 && o[0].undelivered.is_some() && o[1].undelivered.is_none() && o[1].tries >= 1), "{:?}", outbox());
        // it is followed by the id it was queued under, not by being the last one waiting
        assert_eq!(outbox()[1].id, second);
        // sent again, the first goes to the end as if just said
        let first = outbox()[0].id.clone();
        radio.send_again(&first, "fresh", None);
        assert!(until(&|o| o.len() == 2 && o[1].id == first && o[1].undelivered.is_none() && o[1].at > 1), "{:?}", outbox());
        // and one that was given up on can be let go, which hands back its words
        radio.store.change(|s| s.outbox[0].at = 1);
        radio.wake.ring();
        assert!(until(&|o| o[0].undelivered.is_some()));
        let second = outbox()[0].id.clone();
        assert_eq!(radio.discard(&second).map(|o| o.text), Some("the second thing".into()));
        assert!(outbox().iter().all(|o| o.id != second));
        // one still being tried is not let go that way
        assert!(radio.discard(&first).is_none());
        radio.stop();
    }

    #[test]
    fn words_the_agents_did_not_get_stay_with_why_until_he_lets_them_go_or_they_get_there() {
        use airband_core::radio::{Missed, NotReachable, Outcome, Undelivered};
        let host = Watching::default();
        let store = Store::open("", None);
        let takes = crate::takes::Takes::default();
        let put = |id: &str| store.change(|s| s.outbox.push(Outgoing { stage: Stage::Taken, sent_from: SentFrom { room: Some("r1".into()), agent: None }, ..Outgoing::new(id.into(), format!("words of {id}"), None, None, None, Vec::new(), Vec::new()) }));
        let kept = |id: &str| store.saved.lock().unwrap().outbox.iter().find(|o| o.id == id).cloned();
        // for an agent airband has no way to send to: it stays, marked, and he is told once
        put("a");
        let missed = vec![Missed { agent: "x1".into(), why: NotReachable::NoWayIn }, Missed { agent: "x2".into(), why: NotReachable::Gone }];
        settle(&store, &host, &takes, "a", Outcome::Answered { reply: Reply { say: "Could not reach shop one.".into(), undelivered: Some(Box::new(Undelivered::Missed { missed: missed.clone() })), ..Reply::default() } });
        let a = kept("a").expect("kept");
        assert_eq!(a.undelivered, Some(NotDelivered::Agents { why: Undelivered::Missed { missed } }));
        assert_eq!(host.0.lock().unwrap().last().unwrap().1.as_deref(), Some("Not delivered: “words of a”."));
        // why, in words, naming each agent
        let named = |id: &str| if id == "x1" { "shop one".to_string() } else { "shop two".to_string() };
        assert_eq!(not_delivered_why(&a, &named), "airband can\u{2019}t send messages to shop one. shop two isn\u{2019}t running anymore.");
        // told again (the feed and the asking both say it): nothing changes
        settle(&store, &host, &takes, "a", Outcome::Answered { reply: Reply { undelivered: Some(Box::new(Undelivered::NobodyRunning)), ..Reply::default() } });
        assert!(kept("a").is_some());
        // tried again: under a new id, since his computer has had this one, to the agents it did not reach, from
        // where he sent it
        let again = a.clone().again("b".into());
        assert_eq!((again.id.as_str(), again.to.clone(), again.undelivered.clone(), again.sent_from.room.as_deref(), again.text.as_str()), ("b", vec!["x1".to_string(), "x2".into()], None, Some("r1"), "words of a"));
        // one that never reached his computer goes under its own id again
        let expired = Outgoing { undelivered: Some(NotDelivered::Expired), ..a.clone() };
        assert!(!expired.undelivered.as_ref().unwrap().answered());
        // nobody running, files that had not arrived: kept the same way
        for (id, why) in [("c", Undelivered::NobodyRunning), ("d", Undelivered::Files)] {
            put(id);
            settle(&store, &host, &takes, id, Outcome::Answered { reply: Reply { undelivered: Some(Box::new(why.clone())), ..Reply::default() } });
            assert_eq!(kept(id).and_then(|o| o.undelivered), Some(NotDelivered::Agents { why }));
        }
        // for an agent another computer has: kept as not delivered while the host sends it there
        put("e");
        settle(&store, &host, &takes, "e", Outcome::Answered { reply: Reply { elsewhere: Some("far".into()), ..Reply::default() } });
        assert_eq!(kept("e").and_then(|o| o.undelivered), Some(NotDelivered::Elsewhere { agent: "far".into() }));
        // delivered: it leaves the list
        put("f");
        settle(&store, &host, &takes, "f", Outcome::Answered { reply: Reply { say: "Sent to shop one.".into(), came: airband_core::radio::Came::Done, ..Reply::default() } });
        assert!(kept("f").is_none());
    }

    /// What his computer says of something he sent is drawn as what came of it: an agent started or his words
    /// went is done, one that did not start a failure, words that did not reach the agents a failure, and an
    /// answer that decided nothing something to act on. Only a failure is drawn as one.
    #[test]
    fn what_his_computer_says_of_a_message_carries_how_to_take_it() {
        use airband_core::radio::{Came, Effect, Launching, NotLaunched, Outcome, Stale, Undelivered};
        let host = Watching::default();
        let store = Store::open("", None);
        let takes = crate::takes::Takes::default();
        let put = |id: &str| store.change(|s| s.outbox.push(Outgoing { stage: Stage::Taken, ..Outgoing::new(id.into(), format!("words of {id}"), None, None, None, Vec::new(), Vec::new()) }));
        let said = |say: &str, effect: Option<Effect>| Reply { say: say.into(), effect: effect.map(Box::new), ..Reply::default() };
        let launching = Effect::Launching(Launching { agent: None, team: "arcady".into(), model: None, effort: None, task: false });
        for (id, reply, level) in [
            ("ready", said("A new agent is ready in arcady.", Some(launching)), NoteLevel::Done),
            ("not started", said("The folder is gone.", Some(Effect::NotLaunched { why: NotLaunched::FolderGone })), NoteLevel::Error),
            ("neither", said("Say yes or no.", Some(Effect::NeedsYesOrNo)), NoteLevel::Warning),
            ("nobody", said("None of them had stopped.", Some(Effect::NobodyStopped)), NoteLevel::Info),
            ("over", Reply { came: Came::RequestOver, ..said("That request had already ended.", Some(Effect::Leave { allow: true })) }, NoteLevel::Info),
            ("plain", said("Which project is that for?", None), NoteLevel::Info),
            ("missed", Reply { undelivered: Some(Box::new(Undelivered::NobodyRunning)), ..said("No agents are running.", None) }, NoteLevel::Error),
        ] {
            put(id);
            settle(&store, &host, &takes, id, Outcome::Answered { reply });
            assert_eq!(host.1.lock().unwrap().pop(), Some(level), "{id}");
        }
        // what was done whole is not told at all: his words in the chat say it
        put("done");
        settle(&store, &host, &takes, "done", Outcome::Answered { reply: Reply { came: Came::Done, ..said("Sent to shop one.", Some(Effect::Sent { to: vec!["x1".into()] })) } });
        assert!(host.1.lock().unwrap().is_empty());
        // a stale answer: news when its words went or were let go, to act on when his computer lost them
        assert_eq!([Stale::Sent, Stale::LetGo, Stale::NotHeld].map(stale_level), [NoteLevel::Info, NoteLevel::Info, NoteLevel::Warning]);
    }

    /// His pick for a "Who is that for?" came after its words were sent, let go, or forgotten: he is told
    /// which, the pick leaves, and the words it was about leave with it unless his computer no longer knows.
    #[test]
    fn a_pick_that_came_too_late_says_why_nothing_was_sent() {
        use airband_core::radio::{Outcome, Stale, StaleAnswer};
        for (why, words_stay) in [(Stale::Sent, false), (Stale::LetGo, false), (Stale::NotHeld, true)] {
            let host = Watching::default();
            let store = Store::open("", None);
            let takes = crate::takes::Takes::default();
            let words = Outgoing { undelivered: Some(NotDelivered::WhoFor { guesses: vec!["a1".into()], question: Some("q1".into()), all: false }), ..Outgoing::new("w".into(), "move it".into(), None, None, None, Vec::new(), Vec::new()) };
            let pick = Outgoing { stage: Stage::Taken, ..Outgoing::new("p".into(), String::new(), None, None, None, Vec::new(), Vec::new()) };
            store.change(|s| s.outbox.extend([words.clone(), pick.clone()]));
            settle(&store, &host, &takes, "p", Outcome::Answered { reply: Reply { stale_answer: Some(StaleAnswer { question: "q1".into(), why }), ..Reply::default() } });
            let (left, note) = host.0.lock().unwrap().last().cloned().unwrap();
            assert_eq!(left.iter().map(|o| o.id.as_str()).collect::<Vec<_>>(), if words_stay { vec!["w"] } else { vec![] }, "{why:?}");
            assert_eq!(note, Some(stale_said(why)));
        }
    }

    #[test]
    fn words_handed_to_a_tool_that_may_still_hold_or_turn_them_away_are_kept_until_it_says() {
        use airband_core::radio::{Missed, NotReachable, Outcome, Undelivered};
        let host = Watching::default();
        let store = Store::open("", None);
        let takes = crate::takes::Takes::default();
        let put = |id: &str| store.change(|s| s.outbox.push(Outgoing { stage: Stage::Taken, ..Outgoing::new(id.into(), format!("words of {id}"), None, None, None, Vec::new(), Vec::new()) }));
        let kept = |id: &str| store.saved.lock().unwrap().outbox.iter().find(|o| o.id == id).cloned();
        let handed = Reply { say: "Sent to shop one.".into(), came: airband_core::radio::Came::Done, pending: vec!["x1".into()], ..Reply::default() };
        // handed over: kept, never sent again, and nothing to tell him yet
        put("a");
        settle(&store, &host, &takes, "a", Outcome::Answered { reply: handed.clone() });
        let a = kept("a").expect("kept while its tool has yet to say");
        assert_eq!((a.stage, a.undelivered.is_none()), (Stage::Handed, true));
        assert_eq!(host.0.lock().unwrap().last().unwrap().1, None);
        // and it holds up nothing behind it: the next one is the one tried
        put("b");
        let outbox = store.saved.lock().unwrap().outbox.clone();
        assert_eq!(outbox.iter().find(|o| o.undelivered.is_none() && !matches!(o.stage, Stage::Left | Stage::Handed)).map(|o| o.id.as_str()), Some("b"));
        // let in: it leaves the list, quietly
        settle(&store, &host, &takes, "a", Outcome::Answered { reply: Reply { pending: Vec::new(), ..handed.clone() } });
        assert!(kept("a").is_none());
        // turned away at his computer: not delivered, with why, for him to send again
        put("c");
        settle(&store, &host, &takes, "c", Outcome::Answered { reply: handed.clone() });
        let missed = vec![Missed { agent: "x1".into(), why: NotReachable::TurnedAway }];
        settle(&store, &host, &takes, "c", Outcome::Answered { reply: Reply { say: "shop one did not get it.".into(), came: airband_core::radio::Came::Told, pending: Vec::new(), undelivered: Some(Box::new(Undelivered::Missed { missed: missed.clone() })), ..Reply::default() } });
        let c = kept("c").expect("kept as not delivered");
        assert_eq!(c.undelivered, Some(NotDelivered::Agents { why: Undelivered::Missed { missed } }));
        assert_eq!(host.0.lock().unwrap().last().unwrap().1.as_deref(), Some("Not delivered: “words of c”."));
        assert_eq!(not_delivered_why(&c, &|_| "shop one".to_string()), "shop one didn\u{2019}t let it in.");
        assert!(c.undelivered.as_ref().unwrap().answered(), "sent again under a new id");
        // asked after again when its answer may have been missed, the asking never moves it to another stage
        assert_eq!(after_failure(Retry::Soon, Stage::Handed), AfterFailure::AskAfter(ASK_AFTER_LEFT));
        // said on a call and answered at once: kept the same way
        let out = Outgoing::of("said on a call".into());
        assert!(!keep_answered(&store, &host, &takes, out.clone(), &handed), "handed over is not not delivered");
        assert_eq!(kept(&out.id).map(|o| o.stage), Some(Stage::Handed));
    }

    #[test]
    fn something_answered_at_once_that_did_not_get_there_is_kept_as_anything_is() {
        use airband_core::radio::{Missed, NotReachable, Undelivered};
        let host = Watching::default();
        let store = Store::open("", None);
        let takes = crate::takes::Takes::default();
        let out = Outgoing::of("said on a call".into());
        // delivered: nothing is kept
        assert!(!keep_answered(&store, &host, &takes, out.clone(), &Reply { came: airband_core::radio::Came::Done, ..Reply::default() }));
        assert!(store.saved.lock().unwrap().outbox.is_empty());
        // not delivered: kept, marked, and never tried again by itself
        let reply = Reply { undelivered: Some(Box::new(Undelivered::Missed { missed: vec![Missed { agent: "x1".into(), why: NotReachable::Failed }] })), ..Reply::default() };
        assert!(keep_answered(&store, &host, &takes, out.clone(), &reply));
        let kept = store.saved.lock().unwrap().outbox.clone();
        assert_eq!((kept.len(), kept[0].id.clone(), kept[0].undelivered.is_some()), (1, out.id.clone(), true));
    }

    #[test]
    fn a_message_stays_until_the_tower_says_what_came_of_it() {
        use airband_core::radio::{Outcome, Rejected};
        let host = Watching::default();
        let store = Store::open("", None);
        let takes = crate::takes::Takes::default();
        let put = |id: &str, stage: Stage| {
            store.change(|s| s.outbox.push(Outgoing { stage, ..Outgoing::new(id.into(), format!("words of {id}"), None, None, None, Vec::new(), Vec::new()) }));
        };
        let ids = || store.saved.lock().unwrap().outbox.iter().map(|o| o.id.clone()).collect::<Vec<_>>();
        let last = || host.0.lock().unwrap().last().cloned().unwrap();
        for (id, stage) in [("a", Stage::Taken), ("b", Stage::Taken), ("c", Stage::Left), ("d", Stage::Taken), ("e", Stage::Left)] {
            put(id, stage);
        }
        // the tower has it and nothing more: it stays
        settle(&store, &host, &takes, "a", Outcome::Taken);
        assert_eq!(ids(), ["a", "b", "c", "d", "e"]);
        // done as he asked: it leaves the list, and there is nothing to tell him
        settle(&store, &host, &takes, "a", Outcome::Answered { reply: Reply { say: "Sent to shop two.".into(), came: airband_core::radio::Came::Done, ..Reply::default() } });
        assert_eq!((ids(), last().1), (vec!["b".to_string(), "c".into(), "d".into(), "e".into()], None));
        // not done as he asked: it leaves the list and he is told what the tower said
        settle(&store, &host, &takes, "b", Outcome::Answered { reply: Reply { say: "Nobody has stopped.".into(), ..Reply::default() } });
        assert_eq!(last().1.as_deref(), Some("Nobody has stopped."));
        // one the relay kept, answered when his computer came back: the same
        settle(&store, &host, &takes, "c", Outcome::Answered { reply: Reply { say: "Sent to shop two.".into(), came: airband_core::radio::Came::Done, ..Reply::default() } });
        assert_eq!(ids(), ["d", "e"]);
        // the tower cannot tell who it is for: the host asks him, and it stays as not delivered meanwhile
        settle(&store, &host, &takes, "d", Outcome::Answered { reply: Reply { ask: vec!["a2".into(), "a1".into()], ..Reply::default() } });
        assert_eq!((ids(), last().1.as_deref()), (vec!["d".to_string(), "e".into()], Some("unplaced: a2, a1")));
        assert_eq!(store.saved.lock().unwrap().outbox[0].undelivered, Some(NotDelivered::WhoFor { guesses: vec!["a2".into(), "a1".into()], question: None, all: false }));
        store.change(|s| s.outbox.retain(|o| o.id != "d"));
        // one his computer got too late: it stays, with the reason, to send again or let go, and he is told
        settle(&store, &host, &takes, "e", Outcome::Rejected { why: Rejected::TooOld });
        let kept = store.saved.lock().unwrap().outbox.clone();
        assert_eq!(kept[0].undelivered, Some(NotDelivered::Refused { why: LinkError::Rejected(Rejected::TooOld).said() }));
        assert_eq!(last().1.as_deref(), Some("Not delivered: “words of e”."));
        // an outcome told twice, or for something this radio never typed, is nothing to do
        let before = host.0.lock().unwrap().len();
        settle(&store, &host, &takes, "a", Outcome::Answered { reply: Reply::default() });
        settle(&store, &host, &takes, "zz", Outcome::Rejected { why: Rejected::TooOld });
        assert_eq!(host.0.lock().unwrap().len(), before);
    }

    #[test]
    fn words_kept_for_who_they_are_for_go_only_once_an_answer_settles_their_question() {
        use airband_core::ids::QuestionId;
        use airband_core::radio::Outcome;
        let host = Watching::default();
        let store = Store::open("", None);
        let takes = crate::takes::Takes::default();
        let out = |id: &str| Outgoing { stage: Stage::Taken, ..Outgoing::new(id.into(), format!("words of {id}"), None, None, None, Vec::new(), Vec::new()) };
        store.change(|s| s.outbox.push(out("first")));
        let asking = Reply { say: "Who is that for? Shop one or shop two.".into(), listen: true, ask: vec!["a1".into(), "a2".into()], question: Some(QuestionId::new("q1")), ..Reply::default() };
        settle(&store, &host, &takes, "first", Outcome::Answered { reply: asking });
        let kept = store.saved.lock().unwrap().outbox.clone();
        assert_eq!(kept[0].undelivered, Some(NotDelivered::WhoFor { guesses: vec!["a1".into(), "a2".into()], question: Some("q1".into()), all: false }));
        // the car is told to ask him, in the tower's words
        assert_eq!(takes.wait_settled("first", std::time::Duration::from_millis(1), &|| true), Some(crate::takes::Settled::Asked { say: "Who is that for? Shop one or shop two.".into(), question: Some("q1".into()) }));
        // an answer that went, settling another question, or none: the words stay
        assert!(!keep_answered(&store, &host, &takes, out("answer"), &Reply { came: airband_core::radio::Came::Done, ..Reply::default() }));
        assert!(!keep_answered(&store, &host, &takes, out("answer"), &Reply { came: airband_core::radio::Came::Done, settles: Some(QuestionId::new("q0")), ..Reply::default() }));
        assert_eq!(store.saved.lock().unwrap().outbox.len(), 1);
        // an answer that took them with it: they go
        assert!(!keep_answered(&store, &host, &takes, out("answer"), &Reply { came: airband_core::radio::Came::Done, settles: Some(QuestionId::new("q1")), ..Reply::default() }));
        assert!(store.saved.lock().unwrap().outbox.is_empty());
        assert!(host.0.lock().unwrap().last().unwrap().0.is_empty());
    }

    #[test]
    fn an_answer_given_again_for_words_handed_over_long_ago_is_final_and_they_are_no_longer_asked_after() {
        use airband_core::radio::Outcome;
        let host = Watching::default();
        let store = Store::open("", None);
        let takes = crate::takes::Takes::default();
        let kept = |id: &str| store.saved.lock().unwrap().outbox.iter().find(|o| o.id == id).cloned();
        // his computer handed them to a tool that has yet to say, and says so each time it is asked again
        let handed = Reply { say: "Sent to biking.".into(), came: airband_core::radio::Came::Done, pending: vec!["x1".into()], ..Reply::default() };
        store.change(|s| s.outbox.push(Outgoing { stage: Stage::Taken, ..Outgoing::of("Yes".into()) }));
        let id = store.saved.lock().unwrap().outbox[0].id.clone();
        settle(&store, &host, &takes, &id, Outcome::Answered { reply: handed.clone() });
        let first = kept(&id).expect("asked after while it is fresh");
        assert_eq!(first.stage, Stage::Handed);
        assert!(first.taken_at.is_some(), "counted from when his computer had it");
        // asked again a minute on: the same answer, and it is still asked after
        settle(&store, &host, &takes, &id, Outcome::Answered { reply: handed.clone() });
        assert!(kept(&id).is_some());
        // asked again past the time: the same answer is the last it is asked, and it leaves the list, quietly
        store.change(|s| s.outbox[0].taken_at = Some(now_ms() - crate::store::HANDED_FOR_MS - 1));
        let notes = host.0.lock().unwrap().len();
        settle(&store, &host, &takes, &id, Outcome::Answered { reply: handed.clone() });
        assert!(kept(&id).is_none(), "the answer given again is final");
        assert_eq!(host.0.lock().unwrap()[notes..].iter().map(|(_, n)| n.clone()).collect::<Vec<_>>(), [None]);
        // and one whose answer does not come again leaves all the same, on the sender's next look
        store.change(|s| s.outbox.push(Outgoing { stage: Stage::Handed, taken_at: Some(now_ms() - crate::store::HANDED_FOR_MS - 1), ..Outgoing::of("Um, you can't run it?".into()) }));
        assert!(let_handed_go(&store, &host));
        assert!(store.saved.lock().unwrap().outbox.is_empty());
        assert!(!let_handed_go(&store, &host), "nothing more to settle");
    }

    #[test]
    fn what_he_says_next_never_waits_behind_words_his_computer_has_or_that_have_been_tried_in_vain_a_while() {
        let now = now_ms();
        let at = |stage: Stage, id: &str, at: u64, tries: u32| Outgoing { stage, at, tries, ..Outgoing::new(id.into(), id.into(), None, None, None, Vec::new(), Vec::new()) };
        let fresh = at(Stage::Trying, "new", now, 0);
        let next = |outbox: &[Outgoing], due: &dyn Fn(&Outgoing) -> bool| next_in_turn(outbox, due, now).map(|o| o.id.clone());
        // in order, while the one before is still to reach his computer and has not been tried long
        assert_eq!(next(&[at(Stage::Trying, "old", now - 1000, 2), fresh.clone()], &|_| true).as_deref(), Some("old"));
        // one his computer has, asked after and not due yet, holds up nothing: the new line goes at once
        assert_eq!(next(&[at(Stage::Taken, "taken", now - 1000, 1), fresh.clone()], &|o| o.id != "taken").as_deref(), Some("new"));
        // nor does one it has, due to be asked after: what he said next goes first
        assert_eq!(next(&[at(Stage::Taken, "taken", now - 1000, 1), fresh.clone()], &|_| true).as_deref(), Some("new"));
        // nor one handed over, or kept by the relay
        assert_eq!(next(&[at(Stage::Handed, "stuck", now - 6 * 3600 * 1000, 300), at(Stage::Left, "left", now - 1000, 1), fresh.clone()], &|_| true).as_deref(), Some("new"));
        // nor one tried in vain for minutes: the new line is tried first, and the old one after it
        let stuck = at(Stage::Trying, "stuck", now - HOLDS_UP_FOR_MS - 1, 40);
        assert_eq!(next(&[stuck.clone(), fresh.clone()], &|_| true).as_deref(), Some("new"));
        assert_eq!(next(std::slice::from_ref(&stuck), &|_| true).as_deref(), Some("stuck"));
        // with nothing to send, one due to be asked after is
        assert_eq!(next(&[at(Stage::Handed, "handed", now, 1)], &|_| true).as_deref(), Some("handed"));
        assert_eq!(next(&[at(Stage::Handed, "handed", now, 1)], &|_| false), None);
    }

    #[test]
    fn a_line_his_computer_took_and_never_settled_is_not_delivered_after_minutes_with_try_again_and_delete() {
        let host = Arc::new(Watching::default());
        let radio = Radio::start(format!("airband://pair?relay=http%3A%2F%2F127.0.0.1%3A9&secret={}&name=Mac", "ab".repeat(32)), String::new(), host.clone()).unwrap();
        let outbox = || radio.store.saved.lock().unwrap().outbox.clone();
        radio.store.change(|s| s.outbox.push(Outgoing { stage: Stage::Taken, taken_at: Some(now_ms() - crate::store::UNSETTLED_FOR_MS - 1), ..Outgoing::of("Um, you can't run it?".into()) }));
        radio.wake.ring();
        let mut ended = false;
        for _ in 0..200 {
            if outbox().first().is_some_and(|o| o.undelivered == Some(NotDelivered::NeverSettled)) {
                ended = true;
                break;
            }
            thread::sleep(Duration::from_millis(50));
        }
        assert!(ended, "{:?}", outbox());
        assert_eq!(not_delivered_why(&outbox()[0], &|a| a.to_string()), NEVER_SETTLED);
        // and he can delete it
        let id = outbox()[0].id.clone();
        assert_eq!(radio.discard(&id).map(|o| o.text), Some("Um, you can't run it?".into()));
        radio.stop();
    }

    #[test]
    fn queued_and_held_messages_land_even_when_the_tower_sends_a_note_and_non_chat_replies_do_not() {
        use airband_core::radio::{Came, Effect, Launching, NotLaunched, Outcome, Stale, StaleAnswer};
        let host = Watching::default();
        let store = Store::open("", None);
        let takes = crate::takes::Takes::default();
        let put = |id: &str, act: Option<Act>| {
            store.change(|s| {
                s.outbox.push(Outgoing {
                    stage: Stage::Taken,
                    act,
                    ..Outgoing::new(id.into(), format!("words {id}"), None, None, None, Vec::new(), Vec::new())
                });
            });
        };
        let take_landed = || std::mem::take(&mut *host.2.lock().unwrap());

        // queued for a busy agent: note is shown AND the message lands so it does not vanish from chat
        put("queued", None);
        settle(&store, &host, &takes, "queued", Outcome::Answered { reply: Reply { say: "Waiting for shop one.".into(), came: Came::Told, ..Reply::default() } });
        assert_eq!(take_landed(), ["queued"]);
        assert_eq!(host.0.lock().unwrap().last().unwrap().1.as_deref(), Some("Waiting for shop one."));

        // held at keyboard: note is shown AND the message lands
        put("held", None);
        settle(&store, &host, &takes, "held", Outcome::Answered { reply: Reply { say: "Held: shop one is on a choice at the computer. It goes once that\u{2019}s answered.".into(), came: Came::Told, ..Reply::default() } });
        assert_eq!(take_landed(), ["held"]);

        // immediate delivery on a current or older tower lands
        put("done", None);
        settle(&store, &host, &takes, "done", Outcome::Answered { reply: Reply { say: "Sent to shop one.".into(), came: Came::Done, effect: Some(Box::new(Effect::Sent { to: vec!["a".into()] })), ..Reply::default() } });
        put("old-sent", None);
        settle(&store, &host, &takes, "old-sent", Outcome::Answered { reply: Reply { say: "Sent to shop one.".into(), came: Came::Told, ..Reply::default() } });
        assert_eq!(take_landed(), ["done", "old-sent"]);

        // non-chat replies must never land as phantom "sending" lines
        for (id, act, reply) in [
            ("over", None, Reply { say: "That request isn't waiting anymore.".into(), came: Came::RequestOver, ..Reply::default() }),
            ("launch", Some(Act::Launch(airband_core::radio::Launch { team: airband_core::ids::TeamId::new("shop"), tool: None, model: None, effort: None, task: String::new(), settings: Default::default(), account: None })), Reply { say: "Starting shop one.".into(), effect: Some(Box::new(Effect::Launching(Launching { agent: Some("a".into()), team: "shop".into(), model: None, effort: None, task: false }))), ..Reply::default() }),
            ("not-launched", None, Reply { say: "Folder gone.".into(), effect: Some(Box::new(Effect::NotLaunched { why: NotLaunched::FolderGone })), ..Reply::default() }),
            ("yesno", None, Reply { say: "That one needs a yes or a no from you.".into(), effect: Some(Box::new(Effect::NeedsYesOrNo)), ..Reply::default() }),
            ("nobody", Some(Act::Control { control: airband_core::routing::Control::Poke }), Reply { say: "Nobody has stopped.".into(), effect: Some(Box::new(Effect::NobodyStopped)), ..Reply::default() }),
            ("status", Some(Act::Control { control: airband_core::routing::Control::Status }), Reply { say: "Waiting for nothing.".into(), ..Reply::default() }),
            ("ask-back", None, Reply { say: "Which project?".into(), listen: true, question: Some("q1".into()), ..Reply::default() }),
            ("gone", None, Reply { say: "That agent has gone.".into(), ..Reply::default() }),
            ("stale", None, Reply { say: "That was sent already.".into(), stale_answer: Some(StaleAnswer { question: "q1".into(), why: Stale::Sent }), ..Reply::default() }),
        ] {
            put(id, act);
            settle(&store, &host, &takes, id, Outcome::Answered { reply });
        }
        assert!(take_landed().is_empty());
    }
}
