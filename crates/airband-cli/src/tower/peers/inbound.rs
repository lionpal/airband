//! What another of his computers asks of this one, opened with the pair's key by the relay link: A2A's methods on
//! `POST /v1/peer/a2a`, the agents' cards on `GET /v1/peer/cards`, and a session moving to it on
//! `/v1/peer/move…` (`moving`, refused unless he lets this computer give sessions away), and his defaults for
//! new agents on `/v1/peer/defaults` (`defaults`: values he chose on his phone, the newest winning). Nothing else. Every
//! other path, every radio route among them, is refused `not_allowed`, so a peer can never send an utterance,
//! answer a permission card, change a setting, start an agent by itself, take one over or switch an account. The
//! rule is which key opened the request, never what it says.
use super::*;
use airband_core::radio::wire::{Endpoint, Refusal};
use airband_core::relay::Call;
use a2a::{ErrorCode, Response, RpcError};

/// The answer to a request another computer sent on the channel toward this one: its status and body.
pub(in crate::tower) async fn answer(app: &Arc<App>, pair: &str, call: &Call) -> (u16, Value) {
    let refused = |no: Refusal| {
        log(format!("refused a request from {} ({} {}, {}): {}", tag(pair), call.method, call.path.split('?').next().unwrap_or_default(), no.status(), no.reason().unwrap_or("no reason given")));
        (no.status(), serde_json::to_value(&no).unwrap_or_default())
    };
    // turned off here (as it is until he turns it on): nothing at all is answered
    if !app.cfg().peers_on {
        return refused(Shut::PeersOff.refusal());
    }
    let route = (call.method, call.path.as_str());
    let a2a_route = (<peer::at::A2a as Endpoint>::METHOD, <peer::at::A2a as Endpoint>::PATH);
    let cards_route = (<peer::at::Cards as Endpoint>::METHOD, <peer::at::Cards as Endpoint>::PATH);
    let file_route = (<peer::at::File as Endpoint>::METHOD, <peer::at::File as Endpoint>::PATH);
    let manage_route = (<peer::at::Manage as Endpoint>::METHOD, <peer::at::Manage as Endpoint>::PATH);
    // a session moving to the computer that asks: answered only while he lets this one give them away
    if let Some(answer) = moving::answer(app, pair, call).await {
        return (200, answer);
    }
    // memory, events, his allows and leases (the engine): taken, and what this computer has answered
    if let Some(answer) = crate::tower::engine::sync::answer(app, pair, call).await {
        return (200, answer);
    }
    // his defaults for new agents: taken when newer, and this computer's answered
    if let Some(answer) = defaults::answer(app, pair, call) {
        return (200, answer);
    }
    // observed per-account rate limits: taken when newer, and this computer's answered
    if let Some(answer) = usage::answer(app, pair, call) {
        return (200, answer);
    }
    if route != a2a_route && route != cards_route && route != file_route && route != manage_route {
        // a route of another computer's that this one does not know: that one is newer, so look for it
        if call.path.starts_with("/v1/peer/") {
            crate::tower::updates::a_peer_is_newer();
        }
        return refused(Shut::NotForPeers.refusal());
    }
    if !matches!(peer::SPEAKS.read(&call.schema), airband_core::schema::Said::Speaks(_)) {
        return refused(Refusal::other_version(&call.schema));
    }
    if route == cards_route {
        return (200, serde_json::to_value(cards(app)).unwrap_or_default());
    }
    if route == manage_route {
        let Ok(ask) = serde_json::from_value::<peer::PeerManage>(call.body.clone()) else { return refused(Refusal::Gone) };
        return (200, serde_json::to_value(manage(app, pair, ask).await).unwrap_or_default());
    }
    // a part of a file this computer offered the one asking, and nothing else
    if route == file_route {
        let Ok(ask) = serde_json::from_value::<airband_core::peer::files::FilePartAsk>(call.body.clone()) else { return refused(Refusal::Gone) };
        return match files::serve(app, pair, &ask).await {
            Ok(part) => (200, serde_json::to_value(part).unwrap_or_default()),
            Err(no) => refused(no),
        };
    }
    let Ok(request) = serde_json::from_value::<a2a::Request>(call.body.clone()) else {
        // an id it carries is answered under; one with none is answered as JSON-RPC answers that
        let id = call.body.get("id").cloned().unwrap_or(Value::Null);
        let known = call.body.get("method").and_then(Value::as_str).is_some_and(|m| ["SendMessage", "GetTask", "CancelTask", "SubscribeToTask"].contains(&m));
        let error = if known { RpcError::new(ErrorCode::InvalidParams, "its params are not that method's") } else { RpcError::new(ErrorCode::MethodNotFound, "this computer answers SendMessage, GetTask, CancelTask and SubscribeToTask") };
        return (200, serde_json::to_value(Response::failed(id, error)).unwrap_or_default());
    };
    let id = request.id.clone();
    let answered = match request.call {
        a2a::Call::SendMessage(sent) => {
            let sent = durable(app, sent_message(app, pair, sent.message).await).await;
            checked_result(app, pair, sent).await.map(|t| Response::ok(id.clone(), &a2a::SendMessageResponse::Task(t)))
        }
        a2a::Call::GetTask(get) => checked_result(app, pair, task(app, pair, &get.id)).await.map(|t| Response::ok(id.clone(), &t)),
        a2a::Call::CancelTask(c) => durable(app, canceled(app, pair, &c.id)).await.map(|t| Response::ok(id.clone(), &t)),
        a2a::Call::SubscribeToTask(s) => subscribed(app, pair, &s.id).await.map(|t| Response::ok(id.clone(), &a2a::StreamResponse::Task(t))),
    };
    let answer = answered.unwrap_or_else(|e| Response::failed(id, e));
    (200, serde_json::to_value(answer).unwrap_or_default())
}

/// One card for each agent here, plus the coding tools and teams new agents can be started on.
fn cards(app: &App) -> peer::Cards {
    let cfg = app.cfg();
    let tower = app.store.tower_id(&crate::vault::machine_digest()).unwrap_or_default();
    let inner = app.read();
    let open = inner.open_ids();
    let agents = inner.sessions.iter().map(|s| {
        let org = inner.resolve_org(&s.agent.id);
        peer::Card {
            can_interrupt: Some(s.can_interrupt),
            family: Some(family(&inner, &s.agent.id)),
            agent: s.agent.id.clone(),
            callsign: s.callsign.text(),
            team: inner.team_name(&s.team).unwrap_or_default().to_string(),
            working: inner.state_of(s, &open) == airband_core::radio::AgentState::Working,
            harness: (!s.agent.harness.is_empty()).then(|| s.agent.harness.clone()),
            model: s.model.clone().or_else(|| inner.kept_held(&s.agent.id).and_then(|k| k.model)),
            role: (!org.role.is_empty()).then_some(org.role),
            group: org.group,
            reports_to: org.reports_to,
        }.a2a(&tower)
    }).collect();
    let direct = crate::lock::held(&app.listening).iter().map(|a| config::direct_url(*a, cfg.port)).collect();
    let tools = held::carried_on(&cfg);
    let mut teams: Vec<String> = inner.teams.keys().filter_map(|id| inner.team_place(id)).map(|p| p.name).collect();
    teams.sort();
    teams.dedup();
    peer::Cards { computer: config::station(&cfg), agents, direct, tools, teams }
}

/// Who a name finds here: the one agent it names, or the one agent of the team it names, or a team to start one
/// in. By typed lookup of callsigns and team names, never guessed.
pub(super) enum Found {
    Agent(String),
    Start(Place, TeamId),
    Refused(Refused),
}

pub(super) fn find(inner: &Inner, named: &str) -> Found {
    use airband_core::routing::{self, Listed};
    let named = named.trim().to_lowercase();
    // an agent defined in memory, by its name there: the session it runs in, whatever that is called
    if let Some(id) = inner.engine_names.get(&named).filter(|id| inner.sessions.iter().any(|s| s.agent.id == **id)) {
        return Found::Agent(id.clone());
    }
    let roster = inner.names();
    let listed: Vec<Listed> = inner.sessions.iter().zip(roster.in_order()).map(|(s, name)| Listed {
        id: s.agent.id.clone(), team: s.team.as_str().to_string(), shown: name.shown.clone(), callsign: s.callsign.clone(),
    }).collect();
    let names = |ids: &[&Listed]| ids.iter().map(|l| l.shown.clone()).collect::<Vec<_>>();
    match routing::agent_called(&listed, &named) {
        routing::Found::One(id) => return Found::Agent(id),
        routing::Found::Several => return Found::Refused(Refused::Several { names: names(&listed.iter().filter(|l| l.shown == named || l.callsign.text() == named).collect::<Vec<_>>()) }),
        routing::Found::Nobody => {}
    }
    // the team whose name it is: by its agents' callsigns, or by the team's own name
    let team = match routing::team_called(&listed, &named) {
        routing::Found::One(team) => Some(TeamId::new(&team)),
        routing::Found::Several => return Found::Refused(Refused::Several { names: names(&listed.iter().filter(|l| l.callsign.project == named).collect::<Vec<_>>()) }),
        routing::Found::Nobody => inner.teams.iter().find(|(_, t)| t.name.as_str() == named).map(|(id, _)| id.clone()),
    };
    let Some(team) = team else { return Found::Refused(Refused::NoSuchAgent { names: names(&listed.iter().collect::<Vec<_>>()) }) };
    let in_team: Vec<&Listed> = listed.iter().filter(|l| l.team == team.as_str()).collect();
    match in_team.as_slice() {
        [one] => Found::Agent(one.id.clone()),
        [] => match inner.team_place(&team) {
            Some(place) => Found::Start(place, team),
            None => Found::Refused(Refused::NoSuchAgent { names: names(&listed.iter().collect::<Vec<_>>()) }),
        },
        several => Found::Refused(Refused::Several { names: names(several) }),
    }
}

/// Where a request to start an agent finds a place here (`start_agent`): the team it names, by the team's name,
/// its agents' callsigns, or its folder's name, whether or not an agent is running there. By typed lookup, never
/// guessed.
pub(super) fn find_start(inner: &Inner, named: &str) -> Found {
    let named = named.trim().to_lowercase();
    let place = |team: &TeamId| inner.team_place(team);
    let folder_name = |p: &Place| std::path::Path::new(&p.folder).file_name().map(|n| n.to_string_lossy().to_lowercase());
    let by_name: Vec<(TeamId, Place)> = inner.teams.keys().filter_map(|id| Some((id.clone(), place(id)?))).filter(|(_, p)| p.name.to_lowercase() == named).collect();
    let found = if by_name.is_empty() {
        let mut teams: Vec<TeamId> = Vec::new();
        for s in inner.sessions.iter().filter(|s| s.callsign.project == named) {
            if !teams.contains(&s.team) {
                teams.push(s.team.clone());
            }
        }
        let by_callsign: Vec<(TeamId, Place)> = teams.into_iter().filter_map(|id| Some((id.clone(), place(&id)?))).collect();
        if by_callsign.is_empty() { inner.teams.keys().filter_map(|id| Some((id.clone(), place(id)?))).filter(|(_, p)| folder_name(p).as_deref() == Some(named.as_str())).collect() } else { by_callsign }
    } else {
        by_name
    };
    match found.as_slice() {
        [(team, place)] => Found::Start(place.clone(), team.clone()),
        [] => Found::Refused(Refused::NoSuchAgent { names: inner.teams.keys().filter_map(place).map(|p| p.name).collect() }),
        several => Found::Refused(Refused::Several { names: several.iter().map(|(_, p)| p.name.clone()).collect() }),
    }
}

/// Check both sessions on this tower, or bind the remote sender to its card on
/// the paired tower when a worker is involved. The sender's callsign is a label.
pub(super) async fn allowed(app: &App, pair: &str, from: &Teammate, agent: Option<&str>) -> bool {
    if from.send_now {
        // Pin both ends. The authenticated sender's own tower keeps the permission.
        let Some(target) = agent else { return false };
        if from.start || from.to_id.as_deref() != Some(target) { return false }
        if pair == outbound::HERE {
            return from.agent != target && app.read().find(&from.agent).is_some_and(|s| s.can_interrupt);
        }
        let cfg = app.cfg();
        let Some(peer) = cfg.peers.iter().find(|p| p.pair() == pair) else { return false };
        return outbound::cards_of(app, peer).await.is_some_and(|cards| cards.iter().any(|c| c.agent == from.agent && c.can_interrupt == Some(true)));
    }
    if pair == outbound::HERE {
        let inner = app.read();
        return inner.find(&from.agent).is_some() && agent.map_or_else(|| !inner.is_worker(&from.agent), |id| inner.may_message(&from.agent, id));
    }
    let local = agent.map(|id| family(&app.read(), id)).unwrap_or_default();
    if !local.worker && !from.family.as_ref().is_some_and(|f| f.worker) {
        return true;
    }
    let cfg = app.cfg();
    let Some(peer) = cfg.peers.iter().find(|p| p.pair() == pair) else { return false };
    let Some(cards) = outbound::cards_of(app, peer).await else { return false };
    cards.iter().find(|c| c.agent == from.agent).is_some_and(|c| c.family == from.family && remote_card_allowed(app, agent, &local, &peer.name, c))
}

/// Do not tell a caller its queue change is safe until the chat and the
/// corresponding task have both reached storage. A retry keeps the same id.
async fn durable(app: &Arc<App>, result: Result<a2a::Task, RpcError>) -> Result<a2a::Task, RpcError> {
    let task = result?;
    if matches!(task.status.state, TaskState::Submitted | TaskState::Canceled) {
        let tower = app.clone();
        if !tokio::task::spawn_blocking(move || kept::save(&tower)).await.unwrap_or(false) {
            return Err(RpcError::new(ErrorCode::Internal, "could not save the peer queue"));
        }
    }
    Ok(task)
}

/// SendMessage returns a submission. The recipient acknowledges separately.
async fn sent_message(app: &Arc<App>, pair: &str, message: a2a::Message) -> Result<a2a::Task, RpcError> {
    let Some(from) = message.said_by::<Teammate>(peer::TEAMMATE) else {
        return Err(RpcError::new(ErrorCode::InvalidParams, "a message between the user's computers says who sent it (the teammate extension)"));
    };
    let to = from.to.clone().unwrap_or_default();
    let thread = message.context_id.clone().unwrap_or_else(airband_core::encode::uuid_v4);
    // the same message sent again is the same task
    let existing = |st: &State| st.inbound.iter().find(|(_, t)| t.pair == pair && t.message == message.message_id).map(|(id, _)| id.clone());
    let retry = |id: &str| {
        let same = app.peers.look(|st| st.inbound.get(id).is_some_and(|t|
            t.from.agent == from.agent && t.from.to_id == from.to_id && t.from.to == from.to
            && message.context_id.as_ref().is_none_or(|thread| t.thread == *thread)));
        if !same { return Err(RpcError::new(ErrorCode::InvalidParams, "the message id is already in use")) }
        task(app, pair, id)
    };
    if let Some(id) = app.peers.look(existing) {
        return retry(&id);
    }
    let id = airband_core::encode::uuid_v4();
    let words = message.words();
    // Checking the other computer's card can overlap a retry of the same message.
    let record = |agent: Option<String>, state: TaskState, note: Note| app.peers.with(|st| {
        if let Some(previous) = existing(st) {
            return Some(previous);
        }
        let rev = st.next_rev();
        st.inbound.insert(id.clone(), Inbound { pair: pair.into(), thread: thread.clone(), from: from.clone(), message: message.message_id.clone(), agent, state, note, reply: None, receipt: None, permit: None, answer_files: Vec::new(), rev });
        None
    });
    let rejected = |refused: Refused| {
        log(format!("{}: a message from another computer was refused ({refused:?}, hop {})", tag(pair), from.hop));
        let note = Note { refused: Some(refused), hop: from.hop, ..Note::default() };
        let t = task_of(&id, &thread, TaskState::Rejected, None, &note);
        if let Some(previous) = record(None, TaskState::Rejected, note) {
            return retry(&previous);
        }
        Ok(t)
    };
    if !peer::hop_allowed(from.hop) {
        return rejected(Refused::HopLimit { hop: from.hop });
    }
    // the files it names: no more, and none larger, than one message carries
    let attached = message.said_by::<airband_core::peer::files::Attached>(airband_core::peer::files::FILES).map(|a| a.files).unwrap_or_default();
    if let Some(past) = attached.get(airband_core::agent::SHARE_MOST) {
        return rejected(Refused::File { file: past.name.clone(), why: airband_core::agent::NotShared::TooMany });
    }
    if let Some(large) = attached.iter().find(|f| f.bytes > airband_core::peer::files::FILE_MOST) {
        return rejected(Refused::File { file: large.name.clone(), why: airband_core::agent::NotShared::TooLarge });
    }
    let bytes: u64 = attached.iter().map(|f| f.bytes).sum();
    if bytes > airband_core::peer::files::TRANSFER_MOST {
        return rejected(Refused::TooMuch { bytes, most: airband_core::peer::files::TRANSFER_MOST });
    }
    if app.peers.look(|st| st.stopped.contains(&thread)) {
        return rejected(Refused::Stopped);
    }
    if let Err(why) = app.peers.with(|st| st.limits_in.entry(pair.to_string()).or_default().admit(&thread)) {
        return rejected(Refused::Paused { why });
    }
    let found = if from.start { find_start(&app.read(), &to) } else { find(&app.read(), &to) };
    let (agent, start) = match found {
        Found::Refused(no) => return rejected(no),
        Found::Agent(agent) => (Some(agent), None),
        Found::Start(place, team) => (None, Some((place, team))),
    };
    let denied = || Refused::NoSuchAgent { names: Vec::new() };
    if from.to_id.as_ref().is_some_and(|id| agent.as_ref() != Some(id)) {
        return rejected(denied());
    }
    if !allowed(app, pair, &from, agent.as_deref()).await {
        return rejected(denied());
    }
    if let Some(target) = &agent && !queue::reachable(app, target).await {
        return rejected(Refused::TurnedAway);
    }
    let callsign = agent.as_ref().and_then(|a| here_name(&app.read(), a));
    let note = Note { hop: from.hop, agent: callsign, ..Note::default() };
    let t = task_of(&id, &thread, TaskState::Submitted, None, &note);
    if let Some(previous) = record(agent.clone(), TaskState::Submitted, note) {
        return retry(&previous);
    }
    log(format!("{}: a message from another computer, task {} ({} characters, hop {}{})", tag(pair), short_id(&id), words.chars().count(), from.hop, files::count(&attached)));
    let station = config::station(&app.cfg());
    let pictures = if pair == outbound::HERE { files::pictures(app, &attached).await } else { Vec::new() };
    {
        let mut inner = app.change();
        let (name, team) = match (&agent, &start) {
            (Some(a), _) => (here_name(&inner, a).unwrap_or_default(), inner.find(a).map(|s| s.team.clone())),
            (None, Some((place, team))) => (format!("a new chat in {}", place.name), Some(team.clone())),
            (None, None) => (String::new(), None),
        };
        let reader = here_end(&station, &name, agent.as_deref());
        let (writer, line_agent, team) = if pair == outbound::HERE {
            (here_end(&station, &from.callsign, Some(&from.agent)), Some(from.agent.as_str()), inner.find(&from.agent).map(|s| s.team.clone()))
        } else {
            (there_end(&from.computer, &from.callsign, Some(&from.agent)), agent.as_deref(), team)
        };
        let transfer = files::transfer(&writer, &reader, &attached, false);
        let line = PeerLine { wrote: pair == outbound::HERE, ..peer_line(&thread, line_agent, false, writer, reader) };
        line_with(&mut inner, &message.message_id, team, &words, line, transfer, pictures);
    }
    let head = if start.is_some() {
        deliver::from_teammate_start(&from.callsign, &from.computer, "")
    } else {
        deliver::from_teammate(&from.callsign, &from.computer, "")
    };
    let framed = Framed::new(head, words, String::new());
    let (app2, id2, pair2) = (app.clone(), id.clone(), pair.to_string());
    match (agent, start) {
        (Some(agent), _) if attached.is_empty() => {
            // Queue before acknowledging, in the same order the requests arrived.
            hand(app, Pending { sent_at: None, agent, words: framed, line: message.message_id, turn: Turn::of(&from, &thread), task: Some(id), reply_to_interrupt: false, reply_from: None });
        }
        (Some(agent), _) => {
            app.tasks.now("a message from another computer", async move {
                // the files it carried are here, each checked, before its words go: the agent is told where
                let Some(framed) = with_files(&app2, &pair2, &id2, &attached, framed).await else { return };
                hand(&app2, Pending { sent_at: None, agent, words: framed, line: message.message_id.clone(), turn: Turn::of(&from, &thread), task: Some(id2.clone()), reply_to_interrupt: false, reply_from: None });
            });
        }
        (None, Some((place, team))) if attached.is_empty() => cards::start_for(app, &id, cards::Start { place, team }, &from, &thread, framed, message.message_id.clone()),
        (None, Some((place, team))) => {
            app.tasks.now("a message from another computer, with files", async move {
                let Some(framed) = with_files(&app2, &pair2, &id2, &attached, framed).await else { return };
                cards::start_for(&app2, &id2, cards::Start { place, team }, &from, &thread, framed, message.message_id.clone());
            });
        }
        (None, None) => {}
    }
    Ok(t)
}

/// A message's words with where the files it carried are kept here. Files that could not all be had end the task
/// failed, and nothing is delivered.
async fn with_files(app: &Arc<App>, pair: &str, task: &str, attached: &[airband_core::peer::files::PeerFile], mut framed: Framed) -> Option<Framed> {
    match files::fetch(app, pair, task, attached).await {
        Ok(kept) => {
            framed.tail = files::told(&kept, false);
            Some(framed)
        }
        Err(why) => {
            log(format!("{}: the files for task {} did not come: {}", tag(pair), short_id(task), airband_core::prose::clip(&why, 120)));
            handed(app, task, Handed::Failed(format!("its files did not come ({})", airband_core::prose::clip(&why, 80))));
            None
        }
    }
}

/// `GetTask`: a task of this pair's.
fn task(app: &App, pair: &str, id: &str) -> Result<a2a::Task, RpcError> {
    settle_receipts(app);
    app.peers.look(|st| st.inbound.get(id).filter(|t| t.pair == pair).map(|t| task_of(id, &t.thread, t.state, t.reply.clone(), &t.note))).ok_or_else(|| RpcError::new(ErrorCode::TaskNotFound, "no such task"))
}

/// A subscription or retry can return a completed turn long after the original
/// request. Check the current sessions before releasing the answer or its files.
async fn checked_result(app: &App, pair: &str, result: Result<a2a::Task, RpcError>) -> Result<a2a::Task, RpcError> {
    let snapshot = result?;
    let id = &snapshot.id;
    if snapshot.status.message.is_none() { return Ok(snapshot); }
    let parties = app.peers.look(|st| st.inbound.get(id).and_then(|t| Some((t.agent.clone()?, t.from.clone()))));
    let permitted = if let Some((agent, from)) = parties {
        if from.send_now {
            allowed(app, pair, &from, Some(&agent)).await
        } else if pair == outbound::HERE {
            app.read().may_message(&from.agent, &agent)
        } else {
            let local = family(&app.read(), &agent);
            if from.family.is_none() {
                !local.worker
            } else if let Some(p) = app.cfg().peers.iter().find(|p| p.pair() == pair) {
                let cards = outbound::cards_of(app, p).await.ok_or_else(|| RpcError::new(ErrorCode::Internal, "the sender's tower could not be checked"))?;
                cards.iter().find(|c| c.agent == from.agent).is_some_and(|c| c.family.is_some() && remote_allowed(app, &local, &p.name, c.family.as_ref()))
            } else {
                false
            }
        }
    } else { false };
    if permitted { return Ok(snapshot); }
    let note = Note { refused: Some(Refused::NoSuchAgent { names: Vec::new() }), ..snapshot.said_by::<Note>(peer::TEAMMATE).unwrap_or_default() };
    Ok(task_of(id, snapshot.context_id.as_deref().unwrap_or_default(), TaskState::Rejected, None, &note))
}

#[cfg(test)]
pub(super) fn task_for_test(app: &App, pair: &str, id: &str) -> a2a::Task {
    task(app, pair, id).unwrap()
}

/// `CancelTask`: one still waiting is taken back; one at work is marked canceled (what the agent has, it has).
fn canceled(app: &App, pair: &str, id: &str) -> Result<a2a::Task, RpcError> {
    let permit = app.peers.with(|st| {
        let rev = st.next_rev();
        let t = st.inbound.get_mut(id).filter(|t| t.pair == pair).ok_or_else(|| RpcError::new(ErrorCode::TaskNotFound, "no such task"))?;
        if t.state.ended() {
            return Err(RpcError::new(ErrorCode::TaskNotCancelable, "it has ended"));
        }
        t.state = TaskState::Canceled;
        t.note.waiting = None;
        t.rev = rev;
        st.waiting.retain(|p| p.task.as_deref() != Some(id));
        st.awaiting.retain(|_, p| p.task.as_deref() != Some(id));
        st.remember_end(id);
        Ok(st.inbound.get(id).and_then(|t| t.permit.clone()))
    })?;
    if let Some(permit) = permit {
        app.change().close_permit(&permit, permit::Ended::Gone);
    }
    log(format!("{}: task {} canceled", tag(pair), short_id(id)));
    task(app, pair, id)
}

/// `SubscribeToTask`: held open until the task changes, or [`airband_core::HOLD`]. One that has ended is answered
/// at once: it will not change again, and the computer that asked may not have seen it end (it ended between two
/// of its calls).
async fn subscribed(app: &App, pair: &str, id: &str) -> Result<a2a::Task, RpcError> {
    let rev = |app: &App| app.peers.look(|st| st.inbound.get(id).filter(|t| t.pair == pair).map(|t| (t.rev, t.state.ended())));
    let Some((was, ended)) = rev(app) else { return Err(RpcError::new(ErrorCode::TaskNotFound, "no such task")) };
    if ended {
        return checked_result(app, pair, task(app, pair, id)).await;
    }
    let rev = |app: &App| rev(app).map(|(r, _)| r);
    let until = tokio::time::Instant::now() + airband_core::HOLD;
    let mut changes = app.peers.watch();
    // what a tool says of a message comes to the tower's own records, which are looked at each time
    let mut tower = app.watch_changes();
    loop {
        settle_receipts(app);
        if rev(app) != Some(was) || tokio::time::Instant::now() >= until {
            break;
        }
        let woke = tokio::time::timeout_at(until, async {
            tokio::select! {
                _ = changes.changed() => {}
                _ = tower.changed() => {}
            }
        })
        .await;
        if woke.is_err() {
            break;
        }
    }
    checked_result(app, pair, task(app, pair, id)).await
}

/// Find an agent here for `manage_agent`: exact session id first, then active callsign/team lookup, and for
/// unarchive/unhide/remove also archived and hidden agents by id or callsign.
fn find_managed(inner: &Inner, named: &str, action: peer::ManageAction) -> Result<(String, String), String> {
    let trimmed = named.trim();
    if let Some(s) = inner.find(trimmed) {
        return Ok((s.agent.id.clone(), s.callsign.text()));
    }
    match find(inner, trimmed) {
        Found::Agent(id) => {
            let callsign = inner.find(&id).map(|s| s.callsign.text()).unwrap_or_else(|| trimmed.to_string());
            return Ok((id, callsign));
        }
        Found::Refused(Refused::Several { names }) => {
            return Err(format!("several agents have that name: {}", names.join(", ")));
        }
        Found::Start(_, _) | Found::Refused(_) => {}
    }
    let search_put_away = matches!(action, peer::ManageAction::Unarchive | peer::ManageAction::Unhide | peer::ManageAction::Remove);
    if search_put_away {
        let lower = trimmed.to_lowercase();
        let put_away = inner.archived.iter().chain(inner.hidden.iter());
        if let Some(a) = put_away.clone().find(|a| a.id == trimmed) {
            return Ok((a.id.clone(), a.callsign.text()));
        }
        let matches: Vec<_> = put_away.filter(|a| a.callsign.text().to_lowercase() == lower).collect();
        if let [one] = matches.as_slice() {
            return Ok((one.id.clone(), one.callsign.text()));
        }
        if matches.len() > 1 {
            return Err(format!("several put-away agents have that name: {}", matches.iter().map(|a| a.callsign.text()).collect::<Vec<_>>().join(", ")));
        }
    }
    let names: Vec<String> = inner.sessions.iter().map(|s| s.callsign.text()).collect();
    Err(if names.is_empty() { "no agent is running here".into() } else { format!("no agent here has that name (here: {})", names.join(", ")) })
}

/// Execute a lifecycle management action (`manage_agent`) on one agent here.
pub(super) async fn manage(app: &Arc<App>, pair: &str, ask: peer::PeerManage) -> peer::Managed {
    use peer::{ManageAction, Managed};
    if !app.cfg().peers_on {
        return Managed::Refused { why: crate::teammates::OFF.into() };
    }
    let (id, mut callsign) = match find_managed(&app.read(), &ask.agent, ask.action) {
        Ok(found) => found,
        Err(why) => return Managed::Refused { why },
    };
    if pair == outbound::HERE && id == ask.from.agent && ask.action != ManageAction::Rename {
        return Managed::Refused { why: "an agent cannot stop, end, archive, hide, remove, or restart itself".into() };
    }
    // Any unrestricted (non-worker) agent may manage agents across teams without team permission boundaries.
    let unrestricted_caller = if pair == outbound::HERE {
        let inner = app.read();
        inner.find(&ask.from.agent).is_some() && !inner.is_worker(&ask.from.agent)
    } else {
        !ask.from.family.as_ref().is_some_and(|f| f.worker)
    };
    if ask.from.send_now || (!unrestricted_caller && !allowed(app, pair, &ask.from, Some(&id)).await) {
        return Managed::Refused { why: "not allowed to manage that agent".into() };
    }
    let outcome = match ask.action {
        ManageAction::Stop => held::stop(app, &id, None).await,
        ManageAction::End => held::end_agent(app, &id).await,
        ManageAction::Archive => held::archive(app, &id, true).await,
        ManageAction::Unarchive => held::archive(app, &id, false).await,
        ManageAction::Hide => held::hide(app, &id, true),
        ManageAction::Unhide => held::hide(app, &id, false),
        ManageAction::Remove => {
            let (put_away, working_held) = {
                let inner = app.read();
                let put_away = inner.is_archived(Some(&id)) || inner.is_hidden(Some(&id)) || inner.find(&id).is_some_and(|s| s.archived);
                let working_held = inner.find(&id).is_some_and(|s| {
                    s.agent.deliver == Some(Deliver::Held)
                        && inner.kept_held(&id).is_some()
                        && inner.state_of(s, &inner.open_ids()) == airband_core::radio::AgentState::Working
                });
                (put_away, working_held)
            };
            if put_away {
                held::remove(app, std::slice::from_ref(&id)).await
            } else if working_held {
                Err("It is working. Stop it first, or end it explicitly.".into())
            } else {
                held::end_agent(app, &id).await
            }
        }
        ManageAction::Rename => {
            let Some(name) = ask.name.as_deref().map(str::trim).filter(|n| !n.is_empty()) else {
                return Managed::Refused { why: "rename requires a non-empty name".into() };
            };
            let mut inner = app.change();
            match inner.rename_agent(&id, name) {
                Ok(renamed) => {
                    callsign = renamed.text();
                    inner.tell();
                    Ok(())
                }
                Err(why) => Err(why),
            }
        }
        ManageAction::Restart => held::restart(app, &id).await,
    };
    match outcome {
        Ok(()) => {
            log(format!("{}: agent {} managed {} ({:?})", tag(pair), short_id(&ask.from.agent), short_id(&id), ask.action));
            Managed::Done { agent: id, callsign, action: ask.action }
        }
        Err(why) => Managed::Refused { why },
    }
}
