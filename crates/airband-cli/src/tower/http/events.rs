//! What the coding tools report: their events, and the files they hand over.
use super::*;

/// An agent's event ([`intake::record`]). Its body is read as [`agent::at::Events`]'s only once it is written down, so
/// this one route takes its body as it came.
pub(super) async fn events(State(app): State<Arc<App>>, body: String) -> Answer<agent::at::Events> {
    let raw = serde_json::from_str::<Value>(&body).map_err(|_| bad("not JSON"))?;
    match intake::record(&app, raw).await {
        Ok(()) => done(),
        // its tool keeps it and sends it again
        Err(intake::Unrecorded::NotWritten) => Err(No(Refusal::NotNow { reason: "This computer could not write that down just now. Send it again in a moment.".into() })),
        Err(intake::Unrecorded::OtherVersion(older)) => Err(No(Refusal::OtherVersion { speaks: agent::SCHEMA.into(), reads: Some(agent::SPEAKS.range()), older })),
        Err(intake::Unrecorded::NotAnEvent(why)) => Err(bad(format!("not an airband.agent/1 event: {why}"))),
        Err(intake::Unrecorded::Refused(why)) => Err(bad(why)),
    }
}

/// One part of a file he is attaching. Answers with how much of the file is whole from its start.
pub(super) async fn attachment(State(app): State<Arc<App>>, Sent(part): Sent<at::Attachment>) -> Answer<at::Attachment> {
    let kept = app.attachments.clone();
    match tokio::task::spawn_blocking(move || kept.take(part)).await {
        Ok(Ok(next)) => Ok(Json(wire::AttachmentNext { next })),
        Ok(Err(why)) => Err(no(why)),
        Err(_) => Err(No(Refusal::NotNow { reason: "That part of the file could not be taken just now.".into() })),
    }
}
