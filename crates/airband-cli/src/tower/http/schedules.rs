//! Schedules and questions put to him on purpose (`tower/schedules`): agent routes, opened by the tower's own token.
use super::*;

/// An agent asks for a schedule: answered at once, waiting on his card, or with why not.
pub(super) async fn schedule_make(State(app): State<Arc<App>>, Sent(ask): Sent<agent::at::MakeSchedule>) -> Answer<agent::at::MakeSchedule> {
    Ok(Json(super::super::schedules::make(&app, ask).await))
}

/// Every schedule here, with its newest runs.
pub(super) async fn schedules_list(State(app): State<Arc<App>>) -> Answer<agent::at::Schedules> {
    Ok(Json(super::super::schedules::list(&app).await))
}

/// Pause, resume, run now or remove one.
pub(super) async fn schedule_act(State(app): State<Arc<App>>, Path(id): Path<String>, Sent(acting): Sent<agent::at::ActOn>) -> Answer<agent::at::ActOn> {
    super::super::schedules::act(&app, &id, acting.act, acting.from.as_ref()).await.map(Json).map_err(no)
}

/// An agent puts a question to him: answered at once with the question as kept.
pub(super) async fn question_ask(State(app): State<Arc<App>>, Sent(ask): Sent<agent::at::Ask>) -> Answer<agent::at::Ask> {
    Ok(Json(super::super::schedules::ask(&app, ask).await))
}

/// Where a question stands, and his answer.
pub(super) async fn question_asked(State(app): State<Arc<App>>, Path(id): Path<String>) -> Answer<agent::at::Asked> {
    super::super::schedules::asked(&app, &id).await.map(Json).ok_or(No(Refusal::Gone))
}
