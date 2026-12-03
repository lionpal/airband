//! What he said, taken once under its id: its receipt read before anything is done (answered already, handed
//! over part way before a restart, or new), what came of it written before it is let go, and the same answer
//! given again to anyone who asks under the same id.
use super::*;
use airband_core::radio::{Outcome, Utterance};
use airband_core::radio::wire::Refusal;
use crate::tower::state::Taking;

/// An utterance that takes longer than this to answer is written down as slow.
const SLOW: Duration = Duration::from_secs(10);

/// Something he said, from `radio`, which came the way `came` says (nothing when the request said it came some
/// way the tower's own link does not write). It is answered at once: the tower has it,
/// under its id. Working out who it is for and handing it over can take a model a while, and no request waits on
/// that: what comes of it is told in the feed, and to anyone who asks again under the same id.
pub(in crate::tower) async fn take(app: &Arc<App>, radio: String, came: Option<status::Via>, u: Utterance) -> Result<Outcome, Refusal> {
    let via = came.map_or("a way it did not say", status::Via::words);
    if u.id.is_empty() {
        return Err(Refusal::BadAsk { reason: "what he said has to come with an id".into() });
    }
    // The id is taken before anything is done: held among those being answered under the state's lock, so the
    // same utterance arriving twice (a retry, or two ways at once) is taken once. The record is then read
    // with that lock let go, so the database never holds up the rest of the tower; one that turns out to be
    // answered already, or cannot be read, lets the id go again.
    let taking = app.change().answering.take(u.id.as_str());
    if let Taking::Again { first_time } = taking {
        // said once: a radio waiting on it asks again every moment
        if first_time {
            log(format!("utterance {} from {} by {via}: asked after, still being answered", u.id, radio_tag(&radio)));
        }
        return Ok(Outcome::Taken);
    }
    let receipt = {
        let id = u.id.clone();
        app.db(move |store| store.begin_receipt(&id)).await
    };
    match receipt {
        Receipt::Begun => {}
        Receipt::Done(kept) => {
            // as it stands now: a tool it went to may have said since what came of it
            let reply = {
                let mut inner = app.change();
                inner.answering.done(u.id.as_str());
                inner.answer_now(&u.id, kept)
            };
            log(format!("utterance {} from {} by {via}: already answered, the same answer given again", u.id, radio_tag(&radio)));
            return Ok(Outcome::Answered { reply });
        }
        // handed over part way when the tower stopped: nothing is handed over again, and he is told what came of it
        Receipt::Interrupted(handed) => {
            let reply = after_stopping(app, &handed);
            let mut inner = app.change();
            inner.answering.done(u.id.as_str());
            // written to its receipt with the next lines: asked again before then, it is the same answer
            inner.answered.push(Answered { id: u.id.to_string(), reply: reply.clone() });
            log(format!("utterance {} from {} by {via}: handed over part way before a restart; what came of it given, nothing handed over again", u.id, radio_tag(&radio)));
            return Ok(Outcome::Answered { reply });
        }
        // the radio keeps it and sends it again: answered now, it might be answered twice
        Receipt::Unknown(why) => {
            app.change().answering.done(u.id.as_str());
            log(format!("utterance {} from {} by {via}: whether it was answered could not be read ({why})", u.id, radio_tag(&radio)));
            return Err(Refusal::NotNow { reason: Say::RecordsUnchecked.said() });
        }
    }
    // answered in the order it came from this radio: several can arrive in one moment (what the relay kept
    // while the tower was away), and each is finished before the next is begun
    let line = crate::lock::held(&app.said).entry(radio.clone()).or_insert_with(|| {
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<std::pin::Pin<Box<dyn std::future::Future<Output = ()> + Send>>>();
        app.tasks.now("a radio's words, in order", async move {
            while let Some(next) = rx.recv().await {
                next.await;
            }
        });
        tx
    }).clone();
    let (app_, id) = (app.clone(), u.id.clone());
    let queued = line.send(Box::pin(async move {
        let app = app_;
        let began = Instant::now();
        // what "nothing said" means (no words, no files, no button, nobody picked) is the router's to say
        let reply = on_utterance(&app, &radio, u.text.trim(), &u).await;
        // one line for everything he says: its id (the same on the phone and at the relay), how it came, what
        // became of it and how long that took
        let took = began.elapsed();
        let record = status::Answered { id: u.id.to_string(), radio: radio.clone(), via: came, took_ms: took.as_millis() as u64 };
        if let Err(why) = app.db(move |store| store.note_answered(&record)).await {
            log(format!("database: how utterance {} was answered could not be written down ({why})", u.id));
        }
        log(format!("utterance {} from {} by {via}: answered in {:.1} s{}{}", u.id, radio_tag(&radio), took.as_secs_f32(), if reply.say.is_empty() { String::new() } else { format!(" ({} characters said back)", reply.say.chars().count()) }, if took > SLOW { ", which is slow" } else { "" }));
        // The answer is handed to the saver after the lines that came of it, and written with them in one go,
        // so it is never on record while they are not. The id stays among those being answered until it is
        // written: the same words sent again meanwhile are told they are taken, never answered a second time.
        app.change().answered.push(Answered { id: u.id.to_string(), reply: reply.clone() });
        let written = app.clone();
        let written = tokio::task::spawn_blocking(move || written.saver.flush()).await.unwrap_or(false);
        let mut inner = app.change();
        // not yet on record (the saver keeps it and tries again): the same words sent again meanwhile are still
        // told they are taken, never answered a second time. Once the saver has written it, the state lets go of
        // the id itself (`Saver::written`), and a resend is given the answer on record
        if written {
            inner.answering.done(u.id.as_str());
        } else {
            log(format!("utterance {}: its answer is not written down yet; it is kept as being answered", u.id));
        }
        inner.settle(&radio, &u.id, Outcome::Answered { reply });
    }));
    // a line whose worker has gone takes nothing: he is told to send it again, never told it was taken
    if queued.is_err() {
        // nothing will answer it, so the same words sent again are answered then
        app.change().answering.done(id.as_str());
        return Err(Refusal::NotNow { reason: "This computer could not take that just now. It is sent again in a moment.".into() });
    }
    Ok(Outcome::Taken)
}

/// What he is told of words the tower had handed over part way when it stopped (`store::Handed`): the agents
/// they reached, and each they were for and did not reach, with why: tried and failed, or not known to have
/// them (the tower stopped before it handed them over, or before it heard how that went). Nothing is handed
/// over again; the radio keeps his words for the ones they did not reach. Each agent goes by what it is called
/// now, or, once gone, by what it was called then.
pub(super) fn after_stopping(app: &App, handed: &store::Handed) -> Reply {
    let inner = app.read();
    let name = |id: &str, was: &str| inner.find(id).map(|s| inner.called(s).said).unwrap_or_else(|| was.to_string());
    let reached: Vec<&str> = handed.reached.iter().filter_map(|(id, _)| id.as_deref()).collect();
    let sent: Vec<String> = handed.reached.iter().map(|(id, was)| id.as_deref().map_or_else(|| was.clone(), |id| name(id, was))).collect();
    let missed: Vec<(Missed, String)> = handed
        .intended
        .iter()
        .flatten()
        .filter(|(id, _)| !reached.contains(&id.as_str()))
        .map(|(id, was)| (Missed { agent: id.into(), why: if handed.failed.contains(id) { NotReachable::Failed } else { NotReachable::Untold } }, name(id, was)))
        .collect();
    let failed: Vec<String> = missed.iter().map(|(_, n)| n.clone()).collect();
    let undelivered = (!missed.is_empty()).then(|| Box::new(Undelivered::Missed { missed: missed.into_iter().map(|(m, _)| m).collect() }));
    Reply { came: if undelivered.is_none() { airband_core::radio::Came::Done } else { airband_core::radio::Came::Told }, undelivered, ..reply(Say::SentTo { sent: &sent, failed: &failed }.said(), false) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn words_with_no_id_are_refused_and_words_still_being_answered_are_taken_once() {
        let app = super::super::super::http::tests::app("receipt-take");
        let said = |id: &str| Utterance { text: String::new(), id: id.into(), ..Default::default() };
        assert!(matches!(take(&app, "phone".into(), Some(status::Via::Straight), said("")).await, Err(Refusal::BadAsk { .. })));
        assert_eq!(app.change().answering.take("u1"), Taking::First);
        assert!(matches!(take(&app, "phone".into(), Some(status::Via::Straight), said("u1")).await, Ok(Outcome::Taken)));
        assert!(app.read().answering.has("u1"), "it is still the first that answers it");
    }

    /// A radio waiting on words still being answered asks after them again and again: that is said once, as it
    /// starts, and again only for the next time the same id is being answered.
    #[test]
    fn asking_after_words_still_being_answered_is_told_once() {
        let mut answering = crate::tower::state::Answering::default();
        assert_eq!(answering.take("u1"), Taking::First);
        assert_eq!(answering.take("u1"), Taking::Again { first_time: true });
        assert_eq!(answering.take("u1"), Taking::Again { first_time: false });
        assert_eq!(answering.take("u1"), Taking::Again { first_time: false });
        answering.done("u1");
        assert_eq!(answering.take("u1"), Taking::First);
        assert_eq!(answering.take("u1"), Taking::Again { first_time: true });
    }
}
