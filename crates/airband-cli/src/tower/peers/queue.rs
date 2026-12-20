//! Give each agent one peer message at a time. The phone queue takes priority.
use super::*;

/// Every peer delivery joins the same queue, including answers. A turn ending
/// during admission wakes the same drain, so it cannot miss a new arrival.
pub(super) fn hand(app: &Arc<App>, p: Pending) -> bool {
    let agent = p.agent.clone();
    // Only report a wait to subscribers when blocked behind other work.
    // An idle agent can take its turn straight away.
    let busy_turn = {
        let inner = app.read();
        inner.find(&agent).filter(|s| s.agent.deliver == Some(Deliver::Held) && !inner.free_for_turn(&agent)).map(|s| s.turn_ends)
    };
    let mut interrupt = None;
    let added = app.peers.with(|st| {
        if let Some(id) = &p.task {
            let queued = busy_turn.is_some() || st.turns.contains_key(&agent) || st.waiting.iter().any(|q| q.agent == agent);
            let rev = st.next_rev();
            let Some(t) = st.inbound.get_mut(id).filter(|t| t.state == TaskState::Submitted) else { return false };
            if queued {
                t.note.waiting = Some(Waiting::Queued);
                t.rev = rev;
            }
        }
        let urgent = |p: &Pending| p.task.as_ref().and_then(|id| st.inbound.get(id)).is_some_and(|t| t.from.send_now);
        if urgent(&p) {
            // Preserve order between two immediate requests. Only the first can stop
            // the current turn. A reply never carries the permission back.
            let first = st.waiting.iter().position(|q| q.agent == agent);
            if let Some(ends) = busy_turn && first.is_none_or(|at| !urgent(&st.waiting[at])) {
                interrupt = Some((p.clone(), ends));
            }
            let at = st.waiting.iter().position(|q| q.agent == agent && !urgent(q)).unwrap_or(st.waiting.len());
            st.waiting.insert(at, p);
        } else {
            st.waiting.push(p);
        }
        true
    });
    if let Some((p, ends)) = interrupt {
        let next = app.clone();
        app.tasks.now("send a peer message now", async move {
            interrupt_for(&next, &p, ends).await;
            wake(&next, &p.agent);
        });
    } else if added { wake(app, &agent); }
    added
}

/// Serialize with delivery. A canceled message, a late retry or a turn that
/// already finished must not stop the next one.
async fn interrupt_for(app: &Arc<App>, p: &Pending, ends: u64) {
    let lock = app.peers.sending.one_at_a_time(&p.agent);
    let _one = lock.lock().await;
    if !permitted(app, p).await { return }
    let queued = || app.peers.look(|st| st.waiting.iter().find(|q| q.agent == p.agent).is_some_and(|q| q.task == p.task && q.line == p.line));
    if queued() && let Err(why) = held::stop_for_peer(app, &p.agent, ends, queued).await {
        log(format!("{}: could not interrupt, leaving the message queued: {why}", short_id(&p.agent)));
    }
}

pub(in crate::tower) fn wake(app: &Arc<App>, agent: &str) {
    if app.peers.look(|st| st.waiting.iter().any(|p| p.agent == agent)) {
        let (app2, agent) = (app.clone(), agent.to_string());
        app.tasks.now("a waiting peer message", async move { drain(&app2, &agent).await });
    }
}

async fn permitted(app: &App, p: &Pending) -> bool {
    let sender = match &p.task {
        Some(id) => {
            let sender = app.peers.look(|st| st.inbound.get(id).map(|t| (t.pair.clone(), t.from.clone())));
            let Some(sender) = sender else { return false };
            sender
        }
        None => match p.reply_from.clone() {
            Some((pair, from)) if p.reply_to_interrupt && !from.send_now && from.to_id.as_deref() == Some(p.agent.as_str()) && app.read().find(&p.agent).is_some_and(|s| s.can_interrupt) => {
                return app.cfg().peers_on && (pair == outbound::HERE || app.cfg().peers.iter().any(|peer| peer.pair() == pair));
            }
            Some(sender) => sender,
            None => return !app.read().is_worker(&p.agent),
        },
    };
    let (pair, from) = sender;
    let linked = pair == outbound::HERE || app.cfg().peers.iter().any(|peer| peer.pair() == pair);
    app.cfg().peers_on && linked && inbound::allowed(app, &pair, &from, Some(&p.agent)).await
}

/// One drain per agent. Leave the head in the queue during permission checks.
/// A canceled, refused or failed item must not strand the rest of the queue.
pub(super) async fn drain(app: &Arc<App>, agent: &str) {
    let lock = app.peers.sending.one_at_a_time(agent);
    let _one = lock.lock().await;
    loop {
        let Some(p) = app.peers.look(|st| {
            if st.turns.contains_key(agent) { return None }
            st.waiting.iter().find(|p| p.agent == agent).cloned()
        }) else { return };
        let how = app.read().find(agent).and_then(|s| s.agent.deliver.clone());
        let held = how == Some(Deliver::Held);
        if held && !app.read().free_for_turn(agent) {
            return;
        }
        let allowed = permitted(app, &p).await;
        let claim = allowed && held;
        if claim && !app.change().claim_turn(agent) {
            return;
        }
        let ready = app.peers.with(|st| {
            let Some(at) = st.waiting.iter().position(|q| q.agent == agent && q.line == p.line && q.task == p.task) else { return false };
            st.waiting.remove(at);
            let rev = st.next_rev();
            if let Some(id) = &p.task {
                let Some(t) = st.inbound.get_mut(id).filter(|t| t.state == TaskState::Submitted) else { return false };
                t.rev = rev;
                t.note.waiting = None;
                if !allowed {
                    t.state = TaskState::Rejected;
                    t.note.refused = Some(Refused::NoSuchAgent { names: Vec::new() });
                    return false;
                }
                t.state = TaskState::Working;
            }
            if !allowed { return false }
            st.turns.insert(agent.to_string(), p.turn.clone());
            true
        });
        if ready {
            let result = give(app, &p, how).await;
            let delivered = !matches!(result, Handed::Failed(_));
            if let Some(id) = &p.task {
                handed(app, id, result);
            }
            if delivered { return }
        }
        if claim { held::release(app, agent); }
    }
}

async fn give(app: &Arc<App>, p: &Pending, how: Option<Deliver>) -> Handed {
    let Some(how) = how else {
        app.peers.with(|st| st.turns.remove(&p.agent));
        return Handed::Failed("the agent it was for is no longer on this computer".into());
    };
    let words = p.words.text();
    let got = deliver::deliver(app, &how, &p.agent, &words, std::slice::from_ref(&p.line)).await;
    match got {
        Ok(Took::Has) => {
            log(format!("agent {}: delivered a message from another computer ({} characters, hop {})", short_id(&p.agent), words.chars().count(), p.turn.hop));
            Handed::Has
        }
        // its tool says later whether it lets it in: the turn is the peer's only once it has
        Ok(Took::Saying(receipt)) => {
            app.peers.with(|st| {
                st.turns.remove(&p.agent);
                // an answer to its own message: its turn is the peer's once the tool lets it in
                if p.task.is_none() {
                    st.replies.insert(receipt.clone(), (p.agent.clone(), p.turn.clone()));
                }
            });
            app.change().stands(&receipt, &format!("peer {receipt}"));
            Handed::Saying(receipt)
        }
        Err(e) => {
            app.peers.with(|st| st.turns.remove(&p.agent));
            log(format!("agent {}: a message from another computer could not be delivered: {}", short_id(&p.agent), airband_core::prose::clip(&e, 120)));
            Handed::Failed(airband_core::prose::clip(&e, 80))
        }
    }
}
