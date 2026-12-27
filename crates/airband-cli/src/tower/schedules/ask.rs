//! A question an agent puts to him on purpose (`ask_user`): a card, by the one way a question is put to him
//! (`permit`), with its answers as buttons and the text it is about beneath. It is kept under its id, open for up
//! to a day; his answer, a button's words or his own, goes back to the agent that asked as a message under that
//! id, and is kept, so an agent can make sure an approval it was told of is his (`get_answer`). Only his own
//! answer on the card answers it: an agent's words are never his answer.
use super::*;
use airband_core::schedule::{Ask, Asked, Question};

/// How much of the question the card shows before "more", as for any question.
const SHOWN: usize = 220;

pub(in crate::tower) async fn ask(app: &Arc<App>, ask: Ask) -> Question {
    let now = now_secs();
    let mut q = Question { id: config::random_hex(8), state: Asked::NotAsked, agent: String::new(), question: ask.question.trim().to_string(), detail: ask.detail.filter(|d| !d.trim().is_empty()), options: Vec::new(), asked: now, answer: None, answered: None, why: None };
    if q.question.is_empty() {
        q.why = Some("there is no question".into());
        return q;
    }
    let asker = {
        let inner = app.read();
        peers::sender(&inner, &ask.from)
    };
    let Some((agent, callsign, team)) = asker else {
        q.why = Some("airband does not know this session as one of its agents".into());
        return q;
    };
    q.agent = agent.clone();
    // one that reports to another agent asks that one: it decides whether this is put to him
    let reporting = app.read().effective_reporting(&agent);
    if let Some(r) = reporting {
        if r.lead.is_empty() {
            q.why = Some("Direct user questions are off for this agent in its team org settings.".into());
            return q;
        }
        let mut text = q.question.clone();
        if !ask.options.is_empty() {
            text.push_str(&format!("\nIts answers: {}", ask.options.join(" / ")));
        }
        if let Some(d) = &q.detail {
            text.push_str(&format!("\n\n{d}"));
        }
        crate::tower::org::deliver_diverted(app, &r.lead, &r.worker, true, format!("{} asks the user: {text}", r.worker), r.family());
        log(format!("question from {}: to {}, which it reports to", short_id(&agent), r.lead));
        q.why = Some(format!("{} reports to {}, so your question went to it instead of the user: it answers you itself, or puts it to the user and tells you what they said", r.worker, r.lead));
        return q;
    }
    // answers that fit on a button are buttons; with one that does not, he answers in words
    let fits = ask.options.iter().all(|o| !o.trim().is_empty() && o.chars().count() <= Question::OPTION_LONGEST) && ask.options.len() <= Question::OPTIONS;
    q.options = if fits { ask.options.iter().map(|o| o.trim().to_string()).collect() } else { Vec::new() };
    let hours = ask.hours.unwrap_or(Question::USUAL_HOURS).clamp(1, Question::MOST_HOURS);
    q.state = Asked::Waiting;
    let mut full = q.question.clone();
    if !fits && !ask.options.is_empty() {
        full.push_str(&format!("\n\n{}", ask.options.iter().map(|o| format!("- {o}")).collect::<Vec<_>>().join("\n")));
    }
    if let Some(d) = &q.detail {
        full.push_str(&format!("\n\n{d}"));
    }
    let (entry, permit_id) = (config::random_hex(8), config::random_hex(8));
    {
        let mut inner = app.change();
        let short = airband_core::prose::clip(&q.question, SHOWN);
        let more = full.chars().count() > short.chars().count();
        inner.record(Entry { id: entry.clone(), from: callsign.clone(), team: Some(team), agent: Some(agent.clone()), kind: Some(Kind::NeedsYou), short: Some(short), more, options: q.options.clone(), permit: Some(permit_id.clone()), aloud: Aloud::Waiting, full, ..Entry::default() });
        inner.permits.insert(permit_id.clone(), Permit { always: None, agent_id: String::new(), entry: entry.clone(), decided: None, asked: Instant::now(), polled: Instant::now(), question: Some(airband_core::agent::QuestionBehavior::Blocking), multiple: false, until: Some(now + u64::from(hours) * 3600), asker: Some(callsign) });
        push::consider(app, &mut inner, &entry);
        inner.tell();
    }
    let q2 = q.clone();
    app.db(move |store| kept::put_question(store, &q2)).await;
    log(format!("question {}: put to him for {}", short_id(&q.id), short_id(&agent)));
    let (app2, q2) = (app.clone(), q.clone());
    app.tasks.now("a question waiting on an answer", async move { answered(&app2, q2, permit_id).await });
    q
}

/// His answer, kept, and taken to the agent that asked; or that he gave none in time.
async fn answered(app: &Arc<App>, mut q: Question, permit: String) {
    let answer = loop {
        let state = permit::state(app, &permit, airband_core::radio::wire::FeedQuery::WAIT_MOST as u64).await;
        match state.state {
            agent::Leave::Pending => continue,
            // to a question, whatever he says is the answer: it comes back as the words of a "no" ([`permit::answer`])
            agent::Leave::Allow | agent::Leave::Deny => break Some(state.message).filter(|m| !m.trim().is_empty()),
            agent::Leave::Nobody | agent::Leave::Gone => break None,
        }
    };
    let now = now_secs();
    let words = match &answer {
        Some(a) => {
            q.state = Asked::Answered;
            q.answer = Some(a.clone());
            q.answered = Some(now);
            format!("[airband: the user's answer to your question {}]\nYou asked: {}\nThe user answered: {a}", q.id, airband_core::prose::clip(&q.question, SHOWN))
        }
        None => {
            q.state = Asked::Unanswered;
            q.why = Some("it was not answered in time".into());
            format!("[airband: your question {} was not answered in time]\nYou asked: {}", q.id, airband_core::prose::clip(&q.question, SHOWN))
        }
    };
    log(format!("question {}: {:?}", short_id(&q.id), q.state));
    let q2 = q.clone();
    app.db(move |store| kept::put_question(store, &q2)).await;
    let how = app.read().find(&q.agent).and_then(|s| s.agent.deliver.clone());
    let Some(how) = how else { return log(format!("question {}: the agent that asked has gone; the answer is kept", short_id(&q.id))) };
    if how == Deliver::Held && crate::tower::held::waits_for_him(app, &q.agent) {
        return log(format!("question {}: {}; the answer is kept", short_id(&q.id), crate::tower::held::WAITS_FOR_HIM));
    }
    if let Err(e) = deliver::deliver(app, &how, &q.agent, &words, &[]).await {
        log(format!("question {}: the answer could not be taken to its agent ({}); it is kept", short_id(&q.id), airband_core::prose::clip(&e, 120)));
    }
}

/// A question, as kept: where it stands, and his answer.
pub(in crate::tower) async fn asked(app: &Arc<App>, id: &str) -> Option<Question> {
    let id = id.to_string();
    app.db(move |store| kept::question(store, &id)).await
}
