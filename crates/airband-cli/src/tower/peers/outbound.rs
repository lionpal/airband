//! An agent here asking an agent on another of his computers: `airband send` and `airband mcp` call the routes
//! (`/v1/agent/send`, `peers`, `task`, `cancel`); this calls the other computer over the pair's channel toward
//! it, as a radio calls its tower, follows the task there, and brings the answer back to the agent that asked.
use super::*;
use airband_core::peer::local::{Computer, Peers as PeersList, Send, Sender, TaskView};
use airband_core::radio::wire::{Endpoint, Method, Refusal};
use airband_core::relay::{Call, Keys, Route};

/// How long a call to another computer may take: longer than a held `SubscribeToTask`.
const CALL_WITHIN: Duration = Duration::from_secs(45);
/// The pause after a follow of a task that failed to reach the other computer, doubling to the longest.
const FIRST_PAUSE: Duration = Duration::from_secs(2);
const LONGEST_PAUSE: Duration = Duration::from_secs(60);

/// Why a call did not come back answered.
#[derive(Debug)]
pub(super) enum NotCalled {
    Unreachable(String),
    OtherVersion,
}

/// One request to another computer over the pair's channel toward it: its status and body.
pub(super) async fn call(_app: &App, to: &config::Peer, method: Method, path: &str, body: Value) -> Result<(u16, Value), NotCalled> {
    #[cfg(test)]
    if let Some(other) = in_process::other(&to.name) {
        let call = Call { t: now_ms(), id: airband_core::encode::random_hex(12), method, path: path.into(), body, schema: peer::SCHEMA.into(), presence: Default::default() };
        return Ok(Box::pin(inbound::answer(&other, &to.pair(), &call)).await);
    }
    let keys = Keys::derive_peer(&to.secret, to.side.other()).map_err(NotCalled::Unreachable)?;
    // where the other computer pulls; one that said none is reached at no relay this build knows of
    let relay = to.relay.clone().ok_or_else(|| NotCalled::Unreachable("it pulls at no relay".into()))?;
    let call = Call { t: now_ms(), id: airband_core::encode::random_hex(12), method, path: path.into(), body, schema: peer::SCHEMA.into(), presence: Default::default() };
    let sealed = keys.seal_call(&call);
    let (url, auth) = (keys.to(&relay, Route::Call), keys.as_radio());
    let got = tokio::task::spawn_blocking(move || {
        let client = airband_io::http::Client::new(CALL_WITHIN);
        let ask = airband_io::http::Ask::post(url).header("authorization", auth).bytes("application/octet-stream", sealed);
        client.send(ask).map_err(|e| e.to_string()).and_then(|mut r| Ok((r.status().as_u16(), r.body_mut().read_to_vec().map_err(|e| e.to_string())?)))
    })
    .await
    .map_err(|e| NotCalled::Unreachable(e.to_string()))?
    .map_err(NotCalled::Unreachable)?;
    match got {
        (200, bytes) => {
            let answer = keys.open_answer(&bytes, &call.id).ok_or_else(|| NotCalled::Unreachable("its answer did not open".into()))?;
            if let Ok(Refusal::OtherVersion { .. }) = serde_json::from_value::<Refusal>(answer.body.clone()) {
                return Err(NotCalled::OtherVersion);
            }
            Ok((answer.status, answer.body))
        }
        (status, _) => Err(NotCalled::Unreachable(format!("the relay answered {status}"))),
    }
}

/// An A2A call to another computer, answered as its result type.
async fn rpc<T: serde::de::DeserializeOwned>(app: &App, to: &config::Peer, request: a2a::Call) -> Result<T, NotCalled> {
    let body = serde_json::to_value(a2a::Request::new(airband_core::encode::random_hex(8), request)).unwrap_or_default();
    let (status, answer) = call(app, to, <peer::at::A2a as Endpoint>::METHOD, <peer::at::A2a as Endpoint>::PATH, body).await?;
    if status != 200 {
        return Err(NotCalled::Unreachable(format!("it answered {status}")));
    }
    let answer: a2a::Response = serde_json::from_value(answer).map_err(|e| NotCalled::Unreachable(e.to_string()))?;
    answer.read::<T>().map_err(|e| NotCalled::Unreachable(format!("error {}", e.code)))
}

/// Which agent here is asking: the id a holder gave it, the id its delivery command runs with, or a session whose
/// process it runs under. One known by none of them is not named.
pub(in crate::tower) fn sender(inner: &Inner, from: &Sender) -> Option<(String, String, TeamId)> {
    let by_id = |id: &str| inner.find(id).map(|s| (s.agent.id.clone(), s.callsign.text(), s.team.clone()));
    from.held.as_deref().and_then(by_id).or_else(|| from.agent.as_deref().and_then(by_id)).or_else(|| from.ancestors.iter().find_map(|pid| inner.sessions.iter().find(|s| s.agent.pid == Some(*pid)).map(|s| (s.agent.id.clone(), s.callsign.text(), s.team.clone()))))
}

fn view_of(id: &str, t: &Outbound) -> TaskView {
    TaskView { id: id.into(), to: t.to.clone(), thread: t.thread.clone(), state: t.state, reply: t.reply.clone(), note: t.note.clone() }
}

/// `POST /v1/agent/send`: answered at once with the task.
pub(in crate::tower) async fn send(app: &Arc<App>, ask: Send) -> TaskView {
    let cfg = app.cfg();
    let asker = sender(&app.read(), &ask.from);
    let hop = asker.as_ref().map_or(1, |(id, _, _)| app.peers.look(|st| st.hop_for(id)));
    let thread = ask.thread.clone().or_else(|| asker.as_ref().and_then(|(id, _, _)| app.peers.look(|st| st.thread_for(id)))).unwrap_or_else(airband_core::encode::uuid_v4);
    let to = cfg.peers.iter().find(|p| p.name.eq_ignore_ascii_case(&ask.to.computer)).cloned();
    let refused = |refused: Refused| -> TaskView {
        let id = airband_core::encode::uuid_v4();
        log(format!("a message for another computer was not sent ({refused:?}, hop {hop})"));
        let t = Outbound { pair: to.as_ref().map(|p| p.pair()).unwrap_or_default(), to: ask.to.clone(), thread: thread.clone(), asker: asker.as_ref().map(|a| a.0.clone()).unwrap_or_default(), line: None, state: TaskState::Rejected, note: Note { refused: Some(refused), hop, ..Note::default() }, reply: None, reply_line: None, told: true, waiters: 0, back: false, rev: 0 };
        let view = view_of(&id, &t);
        app.peers.with(|st| st.outbound.insert(id, t));
        view
    };
    let Some((asker_id, callsign, team)) = asker.clone() else { return refused(Refused::UnknownSender) };
    if !cfg.peers_on {
        return refused(Refused::Off);
    }
    let Some(to_peer) = to.clone() else { return refused(Refused::NoSuchComputer { names: cfg.peers.iter().map(|p| p.name.clone()).collect() }) };
    if !peer::hop_allowed(hop) {
        return refused(Refused::HopLimit { hop });
    }
    if app.peers.look(|st| st.stopped.contains(&thread)) {
        return refused(Refused::Stopped);
    }
    if let Err(why) = app.peers.with(|st| st.limits_out.entry(to_peer.pair()).or_default().admit(&thread, now_ms())) {
        return refused(Refused::Paused { why });
    }
    let station = config::station(&cfg);
    let teammate = Teammate { computer: station.clone(), agent: asker_id.clone(), callsign: callsign.clone(), hop, to: Some(ask.to.agent.clone()), start: ask.start };
    let message = a2a::Message { message_id: airband_core::encode::uuid_v4(), context_id: Some(thread.clone()), task_id: None, role: a2a::Role::User, parts: vec![a2a::Part::text(ask.text.clone())], metadata: None, extensions: Vec::new(), reference_task_ids: Vec::new() }.with(peer::TEAMMATE, &teammate);
    let message_id = message.message_id.clone();
    let sent = rpc::<a2a::SendMessageResponse>(app, &to_peer, a2a::Call::SendMessage(Box::new(a2a::SendMessageRequest { message, metadata: None }))).await;
    let task = match sent {
        Ok(a2a::SendMessageResponse::Task(task)) => task,
        Ok(a2a::SendMessageResponse::Message(_)) => return refused(Refused::Unreachable),
        Err(NotCalled::OtherVersion) => return refused(Refused::OtherVersion),
        Err(NotCalled::Unreachable(why)) => {
            log(format!("{}: could not be reached ({why})", tag(&to_peer.pair())));
            return refused(Refused::Unreachable);
        }
    };
    {
        let mut inner = app.change();
        line(&mut inner, &message_id, Some(team), &ask.text, PeerLine { wrote: true, ..peer_line(&thread, Some(&asker_id), false, here_end(&station, &callsign, Some(&asker_id)), there_end(&to_peer.name, &ask.to.agent, None)) });
    }
    let note = task.said_by::<Note>(peer::TEAMMATE).unwrap_or(Note { hop, ..Note::default() });
    log(format!("{}: agent {} sent task {} ({} characters, hop {hop}): {:?}", tag(&to_peer.pair()), short_id(&asker_id), short_id(&task.id), ask.text.chars().count(), task.status.state));
    let t = Outbound { pair: to_peer.pair(), to: ask.to.clone(), thread, asker: asker_id, line: Some(message_id), state: task.status.state, note, reply: None, reply_line: None, told: false, waiters: 0, back: false, rev: 0 };
    let view = view_of(&task.id, &t);
    let ended = t.state.ended();
    app.peers.with(|st| st.outbound.insert(task.id.clone(), t));
    if ended {
        finish(app, &task.id).await;
    } else {
        let (app2, id) = (app.clone(), task.id.clone());
        app.tasks.now("following a task on another computer", async move { follow(&app2, &id).await });
    }
    view
}

/// Follow a task on the other computer until it ends, then bring its end back.
async fn follow(app: &Arc<App>, id: &str) {
    let mut pause = FIRST_PAUSE;
    loop {
        let Some(pair) = app.peers.look(|st| st.outbound.get(id).filter(|t| !t.state.ended()).map(|t| t.pair.clone())) else { return };
        let Some(to) = app.cfg().peers.iter().find(|p| p.pair() == pair).cloned() else { return };
        if !app.cfg().peers_on {
            tokio::time::sleep(LONGEST_PAUSE).await;
            continue;
        }
        // a few at a time: each holds a call open through the relay, which lets a channel have only so many
        let room = app.peers.with(|st| st.following(&pair));
        let Ok(_one) = room.acquire().await else { return };
        let followed = rpc::<a2a::StreamResponse>(app, &to, a2a::Call::SubscribeToTask(a2a::TaskIdRequest { id: id.into() })).await;
        drop(_one);
        match followed {
            Ok(a2a::StreamResponse::Task(task)) => {
                pause = FIRST_PAUSE;
                if taken(app, id, task) {
                    finish(app, id).await;
                    return;
                }
            }
            Err(_) => {
                tokio::time::sleep(pause).await;
                pause = (pause * 2).min(LONGEST_PAUSE);
            }
        }
    }
}

/// The task as the other computer now has it. Whether it has ended.
fn taken(app: &App, id: &str, task: a2a::Task) -> bool {
    app.peers.with(|st| {
        let rev = st.next_rev();
        let Some(t) = st.outbound.get_mut(id) else { return true };
        let note = task.said_by::<Note>(peer::TEAMMATE).unwrap_or_default();
        if (t.state, &t.note) != (task.status.state, &note) {
            t.rev = rev;
        }
        t.state = task.status.state;
        t.note = note;
        if let Some(reply) = &task.status.message {
            t.reply = Some(reply.words());
            t.reply_line = Some(reply.message_id.clone());
        }
        t.state.ended()
    })
}

/// A task ended: its answer is a line in the chat here too, and, unless the agent that asked read it already,
/// it is delivered to that agent, as from another agent. That delivery sends nothing by itself.
pub(super) async fn finish(app: &Arc<App>, id: &str) {
    let Some((t_state, reply, reply_line, asker, to, turn, told, pair, refused)) = app.peers.look(|st| st.outbound.get(id).map(|t| (t.state, t.reply.clone(), t.reply_line.clone(), t.asker.clone(), t.to.clone(), Turn::back(t.note.hop, &t.thread), t.told || t.waiters > 0, t.pair.clone(), t.note.refused.clone()))) else { return };
    log(format!("{}: task {} ended {t_state:?}", tag(&pair), short_id(id)));
    let station = config::station(&app.cfg());
    if let (Some(reply), Some(reply_line)) = (&reply, &reply_line) {
        let mut inner = app.change();
        let (name, team) = (here_name(&inner, &asker).unwrap_or_default(), inner.find(&asker).map(|s| s.team.clone()));
        line(&mut inner, reply_line, team, reply, peer_line(&turn.thread, Some(&asker), false, there_end(&to.computer, &to.agent, None), here_end(&station, &name, Some(&asker))));
    }
    if told {
        return;
    }
    let head = airband_core::template::filled(deliver::REPLY_FROM_TEAMMATE, &[("callsign", &to.agent), ("computer", &to.computer), ("task", id)]);
    let words = match (&reply, t_state) {
        (Some(reply), _) => format!("{head}\n\n{reply}"),
        (None, TaskState::Completed) => format!("{head}\n\nIt finished and said nothing."),
        (None, _) if refused == Some(Refused::Off) => format!("{head}\n\n{}", crate::teammates::OFF),
        (None, state) => format!("{head}\n\nIt did not get to it ({}).", ended_why(state, refused.as_ref())),
    };
    let line = reply_line.unwrap_or_else(|| format!("peer-{id}"));
    if let Handed::Has | Handed::Saying(_) | Handed::Queued = hand(app, Pending { agent: asker, words, line, turn, task: None }).await {
        app.peers.with(|st| {
            if let Some(t) = st.outbound.get_mut(id) {
                t.back = true;
            }
        });
    }
}

/// Why a task ended without an answer, for the agent that asked: the state and the typed reason, as data
/// written out.
fn ended_why(state: TaskState, refused: Option<&Refused>) -> String {
    let state = serde_json::to_value(state).ok().and_then(|v| v.as_str().map(String::from)).unwrap_or_default();
    match refused.and_then(|r| serde_json::to_value(r).ok()).and_then(|v| v.get("refused").and_then(Value::as_str).map(String::from)) {
        Some(why) => format!("{state}, {why}"),
        None => state,
    }
}

/// `GET /v1/agent/task/{id}`: held open up to `wait` seconds until it changes. Its end read here is not also
/// delivered.
pub(in crate::tower) async fn view(app: &App, id: &str, wait: u64) -> Option<TaskView> {
    let rev = |app: &App| app.peers.look(|st| st.outbound.get(id).map(|t| (t.rev, t.state.ended())));
    let (was, ended) = rev(app)?;
    if wait > 0 && !ended {
        app.peers.with(|st| st.outbound.get_mut(id).map(|t| t.waiters += 1));
        let until = tokio::time::Instant::now() + Duration::from_secs(wait.min(airband_core::radio::wire::FeedQuery::WAIT_MOST as u64));
        let mut changes = app.peers.watch();
        while rev(app).is_some_and(|(r, _)| r == was) {
            if tokio::time::timeout_at(until, changes.changed()).await.is_err() {
                break;
            }
        }
        app.peers.with(|st| st.outbound.get_mut(id).map(|t| t.waiters = t.waiters.saturating_sub(1)));
    }
    app.peers.with(|st| {
        let t = st.outbound.get_mut(id)?;
        if t.state.ended() {
            t.told = true;
        }
        Some(view_of(id, t))
    })
}

/// `DELETE /v1/agent/task/{id}`: `CancelTask` on the other computer.
pub(in crate::tower) async fn cancel(app: &App, id: &str) -> Option<TaskView> {
    let pair = app.peers.look(|st| st.outbound.get(id).map(|t| t.pair.clone()))?;
    if let Some(to) = app.cfg().peers.iter().find(|p| p.pair() == pair).cloned()
        && let Ok(task) = rpc::<a2a::Task>(app, &to, a2a::Call::CancelTask(a2a::TaskIdRequest { id: id.into() })).await
    {
        taken(app, id, task);
    }
    app.peers.look(|st| st.outbound.get(id).map(|t| view_of(id, t)))
}

/// `GET /v1/agent/peers`: each linked computer and its agents, as its cards say.
pub(in crate::tower) async fn list(app: &App) -> PeersList {
    let cfg = app.cfg();
    let mut computers = Vec::new();
    for p in &cfg.peers {
        let agents = if !cfg.peers_on {
            None
        } else {
            match call(app, p, <peer::at::Cards as Endpoint>::METHOD, <peer::at::Cards as Endpoint>::PATH, Value::Null).await {
                Ok((200, body)) => serde_json::from_value::<peer::Cards>(body).ok().map(|c| c.agents.iter().filter_map(peer::Card::of).collect()),
                _ => None,
            }
        };
        computers.push(Computer { name: p.name.clone(), agents });
    }
    PeersList { off: !cfg.peers_on, computers }
}

/// Another tower in the same test, reached by its name in place of through a relay.
#[cfg(test)]
pub(in crate::tower) mod in_process {
    use super::*;
    static OTHERS: std::sync::Mutex<Vec<(String, Arc<App>)>> = std::sync::Mutex::new(Vec::new());
    /// Calls to a computer of this name reach this tower.
    pub(in crate::tower) fn link(name: &str, app: &Arc<App>) {
        crate::lock::held(&OTHERS).push((name.to_string(), app.clone()));
    }
    pub(super) fn other(name: &str) -> Option<Arc<App>> {
        crate::lock::held(&OTHERS).iter().find(|(n, _)| n == name).map(|(_, a)| a.clone())
    }
}
