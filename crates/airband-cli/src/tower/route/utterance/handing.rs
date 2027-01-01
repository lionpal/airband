//! Handing his words over: to each agent they are for, in the way it takes them, with what reached each and
//! what did not; then what he is told, and what the chat keeps.
use super::*;

/// His words to each agent they are for: as his own turn to one the tower runs or one reached through its own
/// tool, and from outside with one line in front for the rest. What reached each, what did not, and which waited.
pub(super) async fn send(app: &Arc<App>, to: &Addressed, wordless: bool, re: Option<&str>, message_id: &str, uid: &str) -> Reached {
    let files = &to.files;
    let many = if to.targets.len() > 1 { format!(" Sent to {} agents.", to.targets.len()) } else { String::new() };
    let rest = if wordless { WORDLESS } else { to.rest.as_str() };
    let content = format!("{}{many}\n\n{rest}{files}", deliver::FROM_PHONE);
    let answering = answering(app, re);
    let (mut sent, mut failed, mut queued, mut saying) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    // who they are for is written down before they are handed to any: a tower that stops part way can then say
    // which of them they did not reach. When it cannot be written, they are handed to none.
    let intended: Vec<(String, String)> = to.targets.iter().map(|t| (t.agent.id.clone(), t.callsign.text())).collect();
    let written = {
        let (uid, intended) = (uid.to_string(), intended.clone());
        app.db(move |store| store.intend(&uid, &intended)).await
    };
    if written.is_err() {
        return Reached { sent, failed: to.targets.iter().map(|t| (t.clone(), NotReachable::Failed)).collect(), queued, saying };
    }
    for t in &to.targets {
        let about = answering(&t.agent.id);
        let content = if about.is_empty() { content.clone() } else { content.replacen("\n\n", &format!("\n\n{about}"), 1) };
        let ids = [message_id.to_string()];
        // One being taken over: its terminal session is about to end, and the one that carries it on is not
        // there yet. His words wait here, where he can still take them back, and go to whichever has it once
        // the take-over is over (`held::take_over`): never to a process that is ending, and never lost.
        if held::kept_for_take_over(app, &t.agent.id, message_id, &format!("{about}{rest}{files}")) {
            queued.push(t.agent.id.clone());
            sent.push(t.clone());
            continue;
        }
        // One on a choice at its own keyboard: typed in now, his words would be taken as its answer. They wait
        // here, shown held, and go once it has moved on (`held::kept_at_keyboard`).
        if held::kept_at_keyboard(app, &t.agent.id, message_id, &format!("{}{rest}{files}", if rest.starts_with('/') { "" } else { about.as_str() })) {
            queued.push(t.agent.id.clone());
            sent.push(t.clone());
            continue;
        }
        let outcome = match &t.agent.deliver {
            // One the tower runs itself gets his words as his own turn, with nothing in front. If it is in the
            // middle of something they wait here, where he can still take them back, until it stops.
            Some(Deliver::Held) => {
                // a turn that starts with "/" is one of its tool's commands, as the tool reads it: nothing goes in
                // front of it, or the tool would read it as words
                let about = if rest.starts_with('/') { "" } else { about.as_str() };
                let words = format!("{about}{rest}{files}");
                let busy = {
                    let mut inner = app.change();
                    if inner.claim_turn(&t.agent.id) {
                        false
                    } else if let Some(s) = inner.session(&t.agent.id) {
                        s.queue.push(Queued { line: message_id.to_string(), words: words.clone() });
                        true
                    } else {
                        false
                    }
                };
                if busy {
                    queued.push(t.agent.id.clone());
                    Ok(Took::Has)
                } else {
                    deliver(app, &Deliver::Held, &t.agent.id, &words, &ids).await.map_err(|e| {
                        crate::tower::held::release(app, &t.agent.id);
                        crate::tower::peers::wake(app, &t.agent.id);
                        (NotReachable::Failed, e)
                    })
                }
            }
            // One reached through its own tool takes his words as a turn of his own too, and the tool keeps them
            // in order itself while the agent is busy.
            Some(how @ Deliver::Harness { .. }) => deliver(app, how, &t.agent.id, &format!("{about}{rest}{files}"), &ids).await.map_err(|e| (NotReachable::Failed, e)),
            // Anything else gets them from outside, as a message: one line in front says who they are from.
            Some(how) => deliver(app, how, &t.agent.id, &content, &ids).await.map_err(|e| (NotReachable::Failed, e)),
            None if crate::tower::remote::is_candidate(app, &t.agent.id) => {
                let words = format!("{about}{rest}{files}");
                match crate::tower::remote::send(app, &t.agent.id, message_id, &words, &content).await {
                    Ok(crate::tower::remote::Sent::Now) => Ok(Took::Has),
                    Ok(crate::tower::remote::Sent::Queued) => {
                        queued.push(t.agent.id.clone());
                        Ok(Took::Has)
                    }
                    Err(e) => Err(e),
                }
            }
            None => Err((NotReachable::NoWayIn, NO_WAY_IN.to_string())),
        };
        if !queued.contains(&t.agent.id) && !matches!(&outcome, Ok(Took::Saying(_))) {
            let (message, uid, agent, called, how) = (message_id.to_string(), uid.to_string(), t.agent.id.clone(), t.callsign.text(), outcome.clone().map(|_| ()).map_err(|(_, e)| e));
            app.db(move |store| store.delivery(&message, Some(&uid), &agent, &called, &how)).await;
        }
        // his own words start its next turn: that turn is not another computer's
        if outcome.is_ok() && t.agent.deliver != Some(Deliver::Held) && !queued.contains(&t.agent.id) {
            crate::tower::peers::his_turn(app, &t.agent.id);
        }
        match outcome {
            Ok(Took::Has) => sent.push(t.clone()),
            Ok(Took::Saying(receipt)) => saying.push((t.clone(), receipt)),
            Err((why, e)) => {
                log(format!("could not reach agent {}: {e}", crate::tower::short_id(&t.agent.id)));
                failed.push((t.clone(), why));
            }
        }
    }
    Reached { sent, failed, queued, saying }
}

/// What the log and the delivery record say of an agent with no way in.
const NO_WAY_IN: &str = "it was started in a way that gives airband nowhere to send it messages";

/// What came of sending his words: the agents they reached, those they did not with why, the ids of the
/// ones that took them to wait until they stop (among `sent`), and the ones whose tool took them and has yet to
/// say whether it lets them in, with the id each went under.
pub(super) struct Reached {
    sent: Vec<Session>,
    failed: Vec<(Session, NotReachable)>,
    queued: Vec<String>,
    saying: Vec<(Session, String)>,
}

/// Context prepended when his reply refers to an earlier message (`re`):
/// - For the same agent that wrote `re`, only once more has been said between them since ("This answers what you
///   asked earlier...").
/// - For a peer exchange (`peer.is_some()` or no single author) or a message written by another agent (such as a
///   managed worker whose reply was routed to its lead or reviewer), always include what the message said so the
///   recipient knows what he is responding to.
fn answering(app: &App, re: Option<&str>) -> impl Fn(&str) -> String {
    enum About {
        SameAgent { agent: String, line: String, since: bool },
        Peer { from: String, line: String },
    }
    let about: Option<About> = re.and_then(|id| {
        let inner = app.read();
        let at = inner.log.iter().position(|e| e.id == id)?;
        let asked = &inner.log[at];
        if asked.his {
            return None;
        }
        let line = asked.line();
        if asked.peer.is_some() || asked.agent.is_none() {
            return Some(About::Peer { from: asked.from.clone(), line });
        }
        let agent = asked.agent.clone()?;
        let since = inner.log[at + 1..].iter().any(|e| e.worth_from(&agent) || e.to_agents.contains(&agent));
        Some(About::SameAgent { agent, line, since })
    });
    let from_author = re.and_then(|id| {
        let inner = app.read();
        let asked = inner.log.iter().find(|e| e.id == id)?;
        (!asked.his && asked.agent.is_some()).then(|| asked.from.clone())
    });
    move |agent: &str| match &about {
        Some(About::SameAgent { agent: a, line, since }) if a == agent => {
            since.then(|| format!("This answers what you asked earlier (as the user was shown it): \"{line}\"\n\n")).unwrap_or_default()
        }
        Some(About::SameAgent { line, .. }) => {
            let who = from_author.as_deref().filter(|s| !s.is_empty()).unwrap_or("another agent");
            format!("Regarding the message from {who} (as the user was shown it): \"{line}\"\n\n")
        }
        Some(About::Peer { from, line }) => {
            if from.is_empty() {
                format!("Regarding this message (as the user was shown it): \"{line}\"\n\n")
            } else {
                format!("Regarding the message ({from}, as the user was shown it): \"{line}\"\n\n")
            }
        }
        None => String::new(),
    }
}

/// What reached its agents is kept in the chat as his, they are no longer waiting on him, and he is told who it
/// reached.
#[expect(clippy::too_many_arguments, reason = "who it was for, what he said, and what came of sending it, kept together")]
pub(super) fn kept(app: &App, radio: &str, to: &Addressed, said: &str, message_id: String, Reached { mut sent, mut failed, queued, saying }: Reached, shown: Option<String>, shown_files: crate::tower::attachments::Described) -> Reply {
    let mut inner = app.change();
    // a tool that has already said what came of its message has settled it; the others are waited on, and his
    // line shows as held while one holds it
    let (mut pending, mut held_there) = (Vec::new(), false);
    for (t, receipt) in saying {
        match inner.stands(&receipt, said) {
            handed::Stands::Has => sent.push(t),
            handed::Stands::TurnedAway => failed.push((t, NotReachable::TurnedAway)),
            handed::Stands::Pending { held } => {
                held_there |= held;
                pending.push(t.agent.id.clone());
                sent.push(t);
            }
        }
    }
    // the ones on a choice at their keyboard still wait on him there, and his words wait for them: he is told so
    let on_choice: Vec<String> = sent.iter().filter(|t| queued.contains(&t.agent.id) && inner.find(&t.agent.id).is_some_and(|s| s.at_keyboard.is_some())).map(|t| inner.called(t).said).collect();
    for t in &sent {
        let id = t.agent.id.clone();
        if inner.find(&id).is_some_and(|s| s.at_keyboard.is_some() || s.agent.deliver == Some(Deliver::Held) || crate::tower::remote::candidate(&inner, s)) {
            continue;
        }
        if let Some(s) = inner.session(&id) {
            // one waiting between turns starts one on his words at once, unless something on its screen holds it
            // (`Inner::not_taking_in`); one the tower runs has no screen, and one his words wait for has them later
            // one whose tool tells nothing, by hooks or a record, could never be heard from, and is not looked at
            let heard = s.hooked || crate::adapters::has_record(&s.agent.harness);
            if s.waiting && heard && !queued.contains(&id) {
                s.handed_at = now_ms();
            }
            s.waiting = false;
        }
        inner.no_longer_waiting(&id);
    }
    if let [one] = sent.as_slice() {
        inner.call(radio).focus = Some(one.agent.id.clone());
    }
    if !sent.is_empty() {
        // a quick message shows as the button he tapped; the whole instruction is still what was sent and kept
        // what he sees of his own message is his words, without the list of file paths that the agent got
        let entry = Entry::his(message_id, &sent, to.rest.clone());
        let held = if !queued.is_empty() { Some(Held::Queued) } else { held_there.then_some(Held::There) };
        inner.record(Entry { short: shown.or(entry.short.clone()), pictures: shown_files.pictures, files: shown_files.files, held, ..entry });
    }
    let sent_names: Vec<String> = sent.iter().map(|s| inner.called(s).said).collect();
    let failed_names: Vec<String> = failed.iter().map(|(s, _)| inner.called(s).said).collect();
    let waiting = |s: &&Session| queued.contains(&s.agent.id) || pending.contains(&s.agent.id);
    let waiting_names: Vec<_> = sent.iter().filter(waiting).map(|s| inner.called(s).said).collect();
    let delivered: Vec<_> = sent.iter().filter(|s| !waiting(s)).collect();
    let delivered_ids = delivered.iter().map(|s| short_id(&s.agent.id)).collect::<Vec<_>>().join(", ");
    let mut report = match (delivered.is_empty(), failed.is_empty()) {
        (false, true) => format!("delivered to {delivered_ids}"),
        (true, false) => format!("not delivered: {}", missed_of(&failed)),
        (false, false) => format!("delivered to {delivered_ids}; not delivered: {}", missed_of(&failed)),
        (true, true) => String::new(),
    };
    if !waiting_names.is_empty() {
        if !report.is_empty() { report.push_str(", "); }
        report.push_str(&format!("{} queued or pending", waiting_names.len()));
    }
    log(report);
    let reply = say(if !on_choice.is_empty() {
        Say::HeldAtKeyboard { held: &on_choice, failed: &failed_names }.said()
    } else if !waiting_names.is_empty() {
        let mut message = format!("Waiting for {}.", waiting_names.join(", "));
        if !failed_names.is_empty() { message.push_str(&format!(" Could not reach {}.", failed_names.join(", "))); }
        message
    } else { Say::SentTo { sent: &sent_names, failed: &failed_names }.said() });
    // the ones it did not reach, each with why: the radio keeps his words for them
    let undelivered = (!failed.is_empty()).then(|| Box::new(Undelivered::Missed { missed: failed.iter().map(|(s, why)| Missed { agent: s.agent.id.as_str().into(), why: *why }).collect() }));
    // it reached everyone it was for: the words only confirm that
    // the words he was asked "Who is that for?" about reached everyone: the radio lets go of them
    let settles = (failed.is_empty() && !sent.is_empty()).then(|| to.settles.clone()).flatten();
    let effect = (!delivered.is_empty()).then(|| Box::new(Effect::Sent { to: delivered.iter().map(|s| s.agent.id.clone()).collect() }));
    let reply = Reply { came: if failed.is_empty() && !sent_names.is_empty() && waiting_names.is_empty() { airband_core::radio::Came::Done } else { airband_core::radio::Came::Told }, undelivered, pending: pending.into_iter().map(Into::into).collect(), settles, effect, ..reply };
    inner.due(said, radio, &reply);
    reply
}

/// Agents his words did not reach, for the log: each by the start of its id, with why by kind.
fn missed_of(failed: &[(Session, NotReachable)]) -> String {
    list(&failed.iter().map(|(s, why)| format!("{} ({why:?})", short_id(&s.agent.id))).collect::<Vec<_>>())
}
