//! Give each agent one peer message at a time. The phone queue takes priority.
use super::*;
use crate::adapters::tools::antigravity_cli::remote;

fn direct(inner: &Inner, s: &Session) -> bool {
    s.hooked && !s.listed && !s.archived && !inner.is_hidden(Some(&s.agent.id)) && inner.follows_tool(&s.agent.harness)
        && remote::candidate(&s.agent) && !held::holds(inner, &s.agent.id)
}

/// Addressability is separate from presence. Refuse a known dead end
/// before acknowledging a task, keeping a busy conversation in the queue.
pub(super) async fn reachable(app: &Arc<App>, agent: &str) -> bool {
    let (check_held, candidate) = {
        let inner = app.read();
        let Some(s) = inner.find(agent) else { return false };
        if let Some(how) = &s.agent.deliver {
            if *how != Deliver::Held || app.deliverer.is_some() || inner.kept_held(agent).is_some() {
                return true;
            }
            (true, None)
        } else {
            if !direct(&inner, s) { return false }
            if !inner.free_for_turn(agent) { return true }
            (false, Some(s.agent.clone()))
        }
    };
    if check_held {
        return held::take_back(app, agent).await;
    }
    match candidate {
        Some(candidate) => remote::available(&candidate).await,
        None => false,
    }
}

/// Every peer delivery joins the same queue, including answers. A turn ending
/// during admission wakes the same drain, so it cannot miss a new arrival.
pub(super) fn hand(app: &Arc<App>, p: Pending) -> bool {
    let agent = p.agent.clone();
    // Only report a wait to subscribers when blocked behind other work.
    // An idle agent can take its turn straight away.
    let (busy_turn, busy_direct) = {
        let inner = app.read();
        let busy = inner.find(&agent).filter(|_| !inner.free_for_turn(&agent));
        (busy.filter(|s| s.agent.deliver == Some(Deliver::Held)).map(|s| s.turn_ends),
         busy.is_some_and(|s| direct(&inner, s)))
    };
    let mut interrupt = None;
    let added = app.peers.with(|st| {
        if let Some(id) = &p.task {
            let queued = busy_direct || busy_turn.is_some() || st.turns.contains_key(&agent) || st.waiting.iter().any(|q| q.agent == agent);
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

/// A reservation survives replacement but grants no right to the next answer.
/// Only the original recipient's record can promote this exact request.
pub(in crate::tower) fn awaiting(app: &App, agent: &str, receipt: &str) -> bool {
    app.peers.look(|st| st.awaiting.get(receipt).is_some_and(|p| p.agent == agent))
}

pub(super) fn returned(st: &mut State, p: &Pending) {
    if p.task.is_some() { return }
    for (id, t) in &mut st.outbound {
        if t.asker == p.agent && t.thread == p.turn.thread
            && t.reply_line.as_ref().map_or_else(|| p.line == format!("peer-{id}"), |line| *line == p.line)
            && p.reply_from.as_ref().is_none_or(|(pair, from)| *pair == t.pair && t.reply_from.as_ref() == Some(from)) {
            t.back = true;
            break;
        }
    }
}

/// A delivery script may call send or attach_to_answer while reading its
/// request. Give it the matching turn before EOF lets it start that work.
/// Only the exact peer line is eligible, never phone input or a held prompt.
pub(in crate::tower) fn command_written(app: &App, agent: &str, lines: &[String]) {
    let [line] = lines else { return };
    let receipt = app.peers.look(|st| st.awaiting.iter().find_map(|(key, p)|
        (p.agent == agent && p.line == *line && p.task.is_some()).then(|| key.clone())));
    if let Some(receipt) = receipt { accepted(app, agent, &receipt); }
}

pub(in crate::tower) fn accepted(app: &App, agent: &str, receipt: &str) {
    app.peers.change_if(|st| {
        let Some(p) = st.awaiting.get(receipt).filter(|p| p.agent == agent) else { return false };
        if st.turns.contains_key(agent) || st.replies.contains_key(receipt) { return false }
        if let Some(id) = &p.task {
            let Some(t) = st.inbound.get(id) else { return false };
            if t.state != TaskState::Submitted || t.agent.as_deref() != Some(agent)
                || t.thread != p.turn.thread || t.message != p.line || t.receipt.is_some() { return false }
        }
        let Some(mut p) = st.awaiting.remove(receipt) else { return false };
        let rev = st.next_rev();
        if let Some(t) = p.task.as_ref().and_then(|id| st.inbound.get_mut(id)) {
            t.state = TaskState::Working;
            t.note.waiting = None;
            t.rev = rev;
        }
        returned(st, &p);
        p.turn.task = p.task;
        st.turns.insert(agent.into(), p.turn);
        true
    });
}

/// A stop or a user's own turn cannot answer a still unacknowledged request.
pub(super) fn unconfirmed(app: &App, agent: &str, receipt: Option<&str>, why: &str) {
    app.peers.change_if(|st| {
        let Some(key) = st.awaiting.iter().find(|(r, p)| p.agent == agent && receipt.is_none_or(|s| s == r.as_str())).map(|(r, _)| r.clone()) else { return false };
        let Some(p) = st.awaiting.remove(&key) else { return false };
        st.replies.remove(&key);
        log(format!("{}: peer line {} unconfirmed: {why}", short_id(agent), short_id(&p.line)));
        let rev = st.next_rev();
        if let Some(id) = p.task && let Some(t) = st.inbound.get_mut(&id).filter(|t| t.state == TaskState::Submitted) {
            t.state = TaskState::Failed;
            t.note.waiting = None;
            t.rev = rev;
            st.remember_end(&id);
        }
        true
    });
}

async fn dispatch(app: &Arc<App>, p: &Pending, receipt: &str, how: Option<Deliver>, direct: Option<airband_core::agent::Agent>) -> bool {
    let agent = &p.agent;
    let tower = app.clone();
    let saved = tokio::task::spawn_blocking(move || kept::save(&tower)).await.unwrap_or(false);
    if !saved {
        // Nothing was sent. Put the exact item back, unless withdrawn meanwhile.
        app.peers.with(|st| {
            if let Some(p) = st.awaiting.remove(receipt) { st.waiting.insert(0, p); }
        });
        log(format!("{}: could not save peer queue, leaving it waiting", short_id(agent)));
        held::release(app, agent);
        return true;
    }
    if !awaiting(app, agent, receipt) { return false }
    if let Some(target) = direct {
        direct_turn(app, p, target, receipt).await;
        return false;
    }
    if how != Some(Deliver::Held) {
        let command = matches!(how, Some(Deliver::Command { .. }));
        match give(app, p, how).await {
            Handed::Has => accepted(app, agent, receipt),
            Handed::Failed(why) => {
                unconfirmed(app, agent, Some(receipt), &why);
                if command && p.task.is_some() && app.peers.look(|st| st.turns.get(agent) == Some(&p.turn)) {
                    complete_turn(app, agent, TurnEnd::Stopped { failed: true });
                }
                return false;
            }
            Handed::Saying(socket) => {
                app.peers.with(|st| {
                    let Some(p) = st.awaiting.remove(receipt) else { return };
                    if let Some(id) = &p.task {
                        let rev = st.next_rev();
                        if let Some(t) = st.inbound.get_mut(id).filter(|t| t.state == TaskState::Submitted) {
                            t.receipt = Some(socket);
                            t.note.waiting = None;
                            t.rev = rev;
                        }
                    } else {
                        st.replies.insert(socket.clone(), (p.agent.clone(), p.turn.clone()));
                        st.awaiting.insert(socket, p);
                    }
                });
                settle_receipts(app);
            }
        }
        return true;
    }
    match held::send_queued(app, agent, &p.words.text(), receipt, std::slice::from_ref(&p.line)).await {
        Ok(true) => accepted(app, agent, receipt),
        Ok(false) => {}
        Err(why) => {
            unconfirmed(app, agent, Some(receipt), &why);
            return false;
        }
    }
    true
}

/// One drain per agent. Leave the head in the queue during permission checks.
/// A canceled, refused or failed item must not strand the rest of the queue.
pub(super) async fn drain(app: &Arc<App>, agent: &str) {
    let lock = app.peers.sending.one_at_a_time(agent);
    let mut yielded = false;
    loop {
        let one = lock.lock().await;
        let Some(mut p) = app.peers.look(|st| {
            if st.turns.contains_key(agent) || st.awaiting.values().any(|p| p.agent == agent)
                || st.inbound.values().any(|t| t.agent.as_deref() == Some(agent) && t.state == TaskState::Submitted && t.receipt.is_some())
                || st.replies.values().any(|(a, _)| a == agent) { return None }
            st.waiting.iter().find(|p| p.agent == agent).cloned()
        }) else { return };
        p.turn.task.clone_from(&p.task);
        let (how, existing) = {
            let inner = app.read();
            let target = inner.find(agent);
            if target.is_none() || inner.restarting.contains(agent) { return }
            let existing = target.filter(|s| direct(&inner, s)).map(|s| s.agent.clone());
            if existing.is_some() && !inner.free_for_turn(agent) { return }
            (target.and_then(|s| s.agent.deliver.clone()), existing)
        };
        let held = how == Some(Deliver::Held);
        if held && !app.read().free_for_turn(agent) {
            return;
        }
        if held && !yielded && let Some(wait) = schedules::peer_grace(app, agent)
            && !app.peers.look(|st| p.task.as_ref().and_then(|id| st.inbound.get(id)).is_some_and(|t| t.from.send_now))
        {
            // Keep the line queued and release the lock for Send Now. Check
            // the head, permissions and availability again after the wait.
            yielded = true;
            drop(one);
            tokio::time::sleep(wait).await;
            continue;
        }
        let allowed = permitted(app, &p).await;
        let claim = allowed && held;
        if claim && !app.change().claim_turn(agent) {
            return;
        }
        let receipt = deliver::receipt();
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
                t.note.waiting = Some(Waiting::Queued);
            }
            if !allowed { return false }
            let mut sent = p.clone();
            sent.sent_at = Some(now_ms());
            st.awaiting.insert(receipt.clone(), sent);
            true
        });
        if ready && dispatch(app, &p, &receipt, how, existing).await { return }
        if claim { held::release(app, agent); }
    }
}

/// A dedicated client loads the existing conversation. Recheck after loading,
/// before sending any words. Ordinary hooks can fire while a client is opening.
async fn direct_turn(app: &Arc<App>, p: &Pending, target: airband_core::agent::Agent, receipt: &str) {
    let id = &p.agent;
    let fail = |why: &str| {
        app.peers.with(|st| st.direct_turns.remove(id));
        unconfirmed(app, id, Some(receipt), why);
    };
    app.peers.with(|st| st.direct_turns.insert(id.clone()));
    let client = match remote::load(target.clone()).await {
        Ok(client) => client,
        Err(why) => return fail(why),
    };
    if !permitted(app, p).await || !awaiting(app, id, receipt) { return fail("the request is no longer allowed") }
    let ready = {
        let inner = app.read();
        inner.free_for_turn(id) && inner.find(id).is_some_and(|s| direct(&inner, s) && s.agent.cwd == target.cwd)
    };
    if !ready { return fail("the conversation is no longer available") }
    let report = |event| intake::record_and_take(app, AgentEvent::new(target.clone(), event));
    if report(Event::Working).is_err() { return fail("could not record the turn") }
    if !awaiting(app, id, receipt) { return fail("the request was withdrawn") }
    let result = client.prompt(&p.words.text()).await;
    if result.is_ok() { accepted(app, id, receipt); }
    else { unconfirmed(app, id, Some(receipt), "the client could not take the prompt"); }
    let (event, end) = match result {
        Ok(text) if !text.is_empty() => (Event::Said { text: text.clone(), kind: None, turn: None }, TurnEnd::Said(text)),
        other => (Event::Stopped { why: other.as_ref().err().map(|e| e.to_string()), ended: None, failure: None, resets: None }, TurnEnd::Stopped { failed: other.is_err() }),
    };
    if report(event).is_err() { log(format!("{}: could not record the end of a peer turn", short_id(id))); }
    if app.peers.look(|st| st.direct_turns.contains(id) && st.turns.get(id) == Some(&p.turn)) { complete_turn(app, id, end); }
    app.peers.with(|st| { st.direct_turns.remove(id); });
}

async fn give(app: &Arc<App>, p: &Pending, how: Option<Deliver>) -> Handed {
    let Some(how) = how else {
        let why = if app.read().find(&p.agent).is_some() {
            "the agent is listed but has no connection for receiving messages"
        } else { "the agent it was for is no longer on this computer" };
        return Handed::Failed(why.into());
    };
    // one the computer's restart ended is not started by another agent's message
    if how == Deliver::Held && crate::tower::held::waits_for_him(app, &p.agent) {
        log(format!("agent {}: a message from another agent was not delivered: {}", short_id(&p.agent), crate::tower::held::WAITS_FOR_HIM));
        return Handed::Failed(crate::tower::held::WAITS_FOR_HIM.into());
    }
    let words = p.words.text();
    let got = deliver::deliver(app, &how, &p.agent, &words, std::slice::from_ref(&p.line)).await;
    match got {
        Ok(Took::Has) => {
            log(format!("agent {}: delivered a message from another computer ({} characters, hop {})", short_id(&p.agent), words.chars().count(), p.turn.hop));
            Handed::Has
        }
        // its tool says later whether it lets it in: the turn is the peer's only once it has
        Ok(Took::Saying(receipt)) => Handed::Saying(receipt),
        Err(e) => {
            log(format!("agent {}: a message from another computer could not be delivered: {}", short_id(&p.agent), airband_core::prose::clip(&e, 120)));
            Handed::Failed(airband_core::prose::clip(&e, 80))
        }
    }
}
