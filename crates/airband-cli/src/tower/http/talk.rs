//! Talking: what to say next, what he heard and said, and judging what agents said for him.
use super::*;

/// The next transmission for this radio, held open up to [`HOLD`]: none (`null`) when nothing came.
pub(super) async fn next(State(app): State<Arc<App>>, RadioId(radio): RadioId, Ask(q): Ask<at::Next>) -> Answer<at::Next> {
    {
        let mut inner = app.change();
        // He has just turned reading aloud on, and the radio says so (`joined`). What was said long before is
        // in the chat for him to read: it is not read out now, hours late. A radio that only went quiet for a
        // while and is back says no such thing, and nothing is taken from the queue for it.
        if q.joined {
            inner.leave_old_news();
            inner.call(&radio).began = now_ms();
        }
        // The radio says which transmission it last got (`have`). If the tower gave it another since and has
        // heard nothing about it, the answer that carried it was lost on the way: it is given again now, not
        // after two minutes of silence.
        let call = inner.call(&radio);
        if let (Some(have), Some(lost)) = (q.have.as_ref(), call.handed.clone())
            && *have != lost.id && call.outbox.is_none() && !call.ready {
                log(format!("{} never got line {} it was handed; handing it over again", radio_tag(&radio), lost.id));
                call.outbox = Some(lost);
            }
    }
    // watched from before the pump is woken, so what it hands this radio is never missed
    let mut changes = app.watch_changes();
    app.kick.notify_one();
    // tokio's clock, so the hold can be run with time paused
    let until = tokio::time::Instant::now() + HOLD;
    loop {
        if app.read().calls.get(&radio).is_some_and(|c| c.outbox.is_some()) {
            let mut inner = app.change();
            let call = inner.call(&radio);
            if let Some(t) = call.outbox.take() {
                call.handed = Some(t.clone());
                return Ok(Json(Some(t)));
            }
        }
        // woken when the state changes, and only then looked at again
        if tokio::time::timeout_at(until, changes.changed()).await.is_err() {
            return Ok(Json(None));
        }
    }
}

/// A radio was handed something to read out and no sound came of it. It goes back in the queue, the reason is
/// written down, and that radio is handed nothing more for a minute.
pub(super) async fn unheard(State(app): State<Arc<App>>, RadioId(radio): RadioId, Sent(u): Sent<at::Unheard>) -> Answer<at::Unheard> {
    let mut inner = app.change();
    let id = u.id.as_str();
    // a speech service's words for why can echo what it was given: the log has their length only. The line is
    // named by its id, never by who said it
    log(format!("{} could not read line {id} aloud ({} characters said why); it stays queued, and nothing more goes to that radio for a minute", radio_tag(&radio), u.why.chars().count()));
    if inner.log.iter().any(|e| e.id == id && matches!(&e.aloud, Aloud::Handed { radio: r, .. } if *r == radio)) {
        inner.set_aloud(id, Aloud::Waiting);
    }
    let call = inner.call(&radio);
    call.quiet_until = Some(Instant::now() + Duration::from_secs(60));
    call.ready = true;
    call.outbox = None;
    call.handed = None;
    done()
}

/// A radio says where it stands, when that changes and while it has nothing else to ask (he has the
/// microphone open on a call): so the tower does not take it for gone.
pub(super) async fn presence(State(app): State<Arc<App>>, RadioId(radio): RadioId, Sent(said): Sent<at::Presence>) -> Answer<at::Presence> {
    app.change().radio_says(&radio, said);
    app.kick.notify_one();
    done()
}

pub(super) async fn heard(State(app): State<Arc<App>>, RadioId(radio): RadioId, Sent(h): Sent<at::Heard>) -> Answer<at::Heard> {
    let mut inner = app.change();
    // remember when he was last told, so an unanswered question comes round again later and not at once
    let times = inner.offered.get(&h.id).map(|(n, _)| *n).unwrap_or(0);
    inner.offered.insert(h.id.clone(), (times + 1, Instant::now()));
    let call = inner.call(&radio);
    if call.handed.as_ref().is_some_and(|t| t.id == h.id) {
        call.handed = None;
    }
    // a reminder of a question he has heard before is not in the queue; what was is now heard
    if let Some(said_by) = inner.log.iter().find(|e| e.id == h.id && e.aloud.unheard()).map(|e| e.agent.clone()) {
        inner.set_aloud(&h.id, Aloud::Heard { radio: radio.clone(), at: now_ms() });
        // a line no agent said (airband's own note) has no agent to put him in touch with
        if let Some(agent_id) = said_by
            && let Some(s) = inner.session(&agent_id)
        {
            s.last_heard = Some(h.id.clone());
            inner.call(&radio).focus = Some(agent_id);
        }
    }
    done()
}

pub(super) async fn ready(State(app): State<Arc<App>>, RadioId(radio): RadioId) -> Answer<at::Ready> {
    let waiting = {
        let mut inner = app.change();
        let call = inner.call(&radio);
        call.ready = true;
        // ready for the next with no word about the last (he turned reading off part way, or its own voice
        // failed): the last is still to be heard
        inner.give_back(&radio);
        inner.unheard().count()
    };
    app.kick.notify_one();
    Ok(Json(wire::ReadyAnswer { waiting }))
}

/// An utterance that takes longer than this to answer is written down as slow.
pub(super) const SLOW: Duration = Duration::from_secs(10);

/// Something he said. It is answered at once: the tower has it, under its id. Working out who it is for and
/// handing it over can take a model a while, and no request waits on that: what comes of it is told in the
/// feed, and to anyone who asks again under the same id.
pub(super) async fn utterance(State(app): State<Arc<App>>, RadioId(radio): RadioId, headers: HeaderMap, Sent(u): Sent<at::Utterance>) -> Answer<at::Utterance> {
    use airband_core::radio::Outcome;
    // how it came: through the relay, straight over his own network, kept by the relay while the tower was
    // away, or from this computer
    let via = headers.get(VIA_HEADER).and_then(|v| v.to_str().ok()).unwrap_or("this computer").to_string();
    if u.id.is_empty() {
        return Err(bad("what he said has to come with an id"));
    }
    // The id is taken before anything is done: held among those being answered under the state's lock, so the
    // same utterance arriving twice (a retry, or two ways at once) is taken once. The record is then read
    // with that lock let go, so the database never holds up the rest of the tower; one that turns out to be
    // answered already, or cannot be read, lets the id go again.
    if !app.change().answering.insert(u.id.clone()) {
        log(format!("utterance {} from {} by {via}: asked after, still being answered", u.id, radio_tag(&radio)));
        return Ok(Json(Outcome::Taken));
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
                inner.answering.remove(&u.id);
                inner.answer_now(&u.id, kept)
            };
            log(format!("utterance {} from {} by {via}: already answered, the same answer given again", u.id, radio_tag(&radio)));
            return Ok(Json(Outcome::Answered { reply }));
        }
        // handed over part way when the tower stopped: nothing is handed over again, and he is told what came of it
        Receipt::Interrupted(handed) => {
            let reply = after_stopping(&app, &handed);
            let mut inner = app.change();
            inner.answering.remove(&u.id);
            // written to its receipt with the next lines: asked again before then, it is the same answer
            inner.answered.push((u.id.clone(), reply.clone()));
            log(format!("utterance {} from {} by {via}: handed over part way before a restart; what came of it given, nothing handed over again", u.id, radio_tag(&radio)));
            return Ok(Json(Outcome::Answered { reply }));
        }
        // the radio keeps it and sends it again: answered now, it might be answered twice
        Receipt::Unknown(why) => {
            app.change().answering.remove(&u.id);
            log(format!("utterance {} from {} by {via}: whether it was answered could not be read ({why})", u.id, radio_tag(&radio)));
            return Err(No(Refusal::NotNow { reason: Say::RecordsUnchecked.said() }));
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
        log(format!("utterance {} from {} by {via}: answered in {:.1} s{}{}", u.id, radio_tag(&radio), took.as_secs_f32(), if reply.say.is_empty() { String::new() } else { format!(" ({} characters said back)", reply.say.chars().count()) }, if took > SLOW { ", which is slow" } else { "" }));
        // The answer is handed to the saver after the lines that came of it, and written with them in one go,
        // so it is never on record while they are not. The id stays among those being answered until it is
        // written: the same words sent again meanwhile are told they are taken, never answered a second time.
        app.change().answered.push((u.id.clone(), reply.clone()));
        let written = app.clone();
        let written = tokio::task::spawn_blocking(move || written.saver.flush()).await.unwrap_or(false);
        let mut inner = app.change();
        // not yet on record (the saver keeps it and tries again): the same words sent again meanwhile are still
        // told they are taken, never answered a second time. Once the saver has written it, the state lets go of
        // the id itself (`Saver::written`), and a resend is given the answer on record
        if written {
            inner.answering.remove(&u.id);
        } else {
            log(format!("utterance {}: its answer is not written down yet; it is kept as being answered", u.id));
        }
        inner.settle(&radio, &u.id, Outcome::Answered { reply });
    }));
    // a line whose worker has gone takes nothing: he is told to send it again, never told it was taken
    if queued.is_err() {
        // nothing will answer it, so the same words sent again are answered then
        app.change().answering.remove(&id);
        return Err(No(Refusal::NotNow { reason: "This computer could not take that just now. It is sent again in a moment.".into() }));
    }
    Ok(Json(Outcome::Taken))
}
