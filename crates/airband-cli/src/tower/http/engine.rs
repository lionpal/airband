//! The engine and questions put to him on purpose (`tower/engine`, `tower/schedules`): agent routes, opened by
//! the tower's own token.
use super::*;
use airband_core::engine::Published;

/// An event published, from an agent or his command line.
pub(super) async fn event_publish(State(app): State<Arc<App>>, Sent(ask): Sent<agent::at::PublishEvent>) -> Answer<agent::at::PublishEvent> {
    let (from, author) = match super::super::engine::bus::publisher(&app, ask.from.as_ref()) {
        Ok(from) => from,
        Err(why) => return Ok(Json(Published::Refused { why })),
    };
    Ok(Json(match super::super::engine::bus::publish(&app, &ask.topic, &ask.text, from, author).await {
        Ok(event) => Published::Done { event },
        Err(why) => Published::Refused { why },
    }))
}

/// Memory and the newest events searched.
pub(super) async fn recall(State(app): State<Arc<App>>, Sent(ask): Sent<agent::at::Recall>) -> Answer<agent::at::Recall> {
    Ok(Json(super::super::engine::recall(&app, &ask.query, ask.most).await))
}

/// Every agent in memory, with its triggers and runs, and the newest events.
pub(super) async fn engine_list(State(app): State<Arc<App>>) -> Answer<agent::at::Engine> {
    Ok(Json(super::super::engine::list(&app).await))
}

/// An agent in memory run now.
pub(super) async fn agent_run(State(app): State<Arc<App>>, Sent(ask): Sent<agent::at::RunAgent>) -> Answer<agent::at::RunAgent> {
    Ok(Json(super::super::engine::run_now(&app, ask).await))
}

/// An agent that manages others makes, changes or retires one that reports to it.
pub(super) async fn worker_set(State(app): State<Arc<App>>, Sent(ask): Sent<agent::at::SetWorker>) -> Answer<agent::at::SetWorker> {
    Ok(Json(super::super::engine::workers::set(&app, ask).await))
}

/// An agent defined in memory whose job is done ends.
pub(super) async fn agent_finish(State(app): State<Arc<App>>, Sent(ask): Sent<agent::at::Finish>) -> Answer<agent::at::Finish> {
    Ok(Json(super::super::engine::workers::finish(&app, ask).await))
}

/// An agent puts a question to him: answered at once with the question as kept.
pub(super) async fn question_ask(State(app): State<Arc<App>>, Sent(ask): Sent<agent::at::Ask>) -> Answer<agent::at::Ask> {
    Ok(Json(super::super::schedules::ask(&app, ask).await))
}

/// Where a question stands, and his answer.
pub(super) async fn question_asked(State(app): State<Arc<App>>, Path(id): Path<String>) -> Answer<agent::at::Asked> {
    super::super::schedules::asked(&app, &id).await.map(Json).ok_or(No(Refusal::Gone))
}

/// Read or update a team's org and communication rules from an agent (top-level agents may write).
pub(super) async fn agent_org(State(app): State<Arc<App>>, Sent(ask): Sent<agent::at::TeamOrg>) -> Answer<agent::at::TeamOrg> {
    Ok(Json(super::super::org::from_agent(&app, ask).await))
}

/// Settle a worker's pending tool question or approval request on behalf of its designated manager.
pub(super) async fn agent_decide(State(app): State<Arc<App>>, Sent(ask): Sent<agent::at::Decide>) -> Answer<agent::at::Decide> {
    Ok(Json(super::super::permit::decide_by_agent(&app, ask)))
}

/// The agents defined in memory, for his phone.
pub(super) async fn phone_agents(State(app): State<Arc<App>>) -> Answer<at::Agents> {
    Ok(Json(super::super::engine::list(&app).await))
}

/// One agent's file, whole, and its notes, for his phone.
pub(super) async fn phone_agent_file(State(app): State<Arc<App>>, Ask(q): Ask<at::AgentFile>) -> Answer<at::AgentFile> {
    super::super::engine::phone::file(&app, q.id.as_deref(), &q.name).await.map(Json).map_err(no)
}

/// An agent's picture, for his phone.
pub(super) async fn phone_agent_avatar(State(app): State<Arc<App>>, Ask(q): Ask<at::AgentAvatar>) -> Answer<at::AgentAvatar> {
    super::super::engine::phone::avatar(&app, q.id.as_deref(), &q.name).await.map(Json).map_err(no)
}

/// He gave an agent a picture, or took it away.
pub(super) async fn phone_agent_set_avatar(State(app): State<Arc<App>>, Sent(ask): Sent<at::SetAvatar>) -> Answer<at::SetAvatar> {
    super::super::engine::phone::set_avatar(&app, ask).await.map_err(no)?;
    done()
}

/// He tapped Run now on an agent's card.
pub(super) async fn phone_agent_run(State(app): State<Arc<App>>, Sent(ask): Sent<at::RunAgent>) -> Answer<at::RunAgent> {
    Ok(Json(super::super::engine::run_now(&app, airband_core::engine::RunNow { from: None, ..ask }).await))
}

/// He tapped New agent: a chat that helps him hand off one piece of ongoing work.
pub(super) async fn phone_agent_new(State(app): State<Arc<App>>, Sent(ask): Sent<at::NewAgent>) -> Answer<at::NewAgent> {
    Ok(Json(super::super::engine::phone::new_agent(&app, ask).await))
}

/// He paused an agent defined in memory, or let it run again.
pub(super) async fn phone_agent_pause(State(app): State<Arc<App>>, Sent(ask): Sent<at::PauseAgent>) -> Answer<at::PauseAgent> {
    super::super::engine::phone::pause(&app, ask).await.map_err(no)?;
    done()
}
