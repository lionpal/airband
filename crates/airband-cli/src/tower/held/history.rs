//! Continue from an earlier reply in a fresh held session. The adapter makes the
//! native history durable before its holder starts. A rewind also archives the original.
use super::*;
use airband_core::history::{ContinueFrom, Continued, ConversationHistory, HistoryAction};

/// What he is told of a new conversation that did not start; what its program said goes to the log.
fn not_started(e: &NotStarted) -> String {
    log(format!("a conversation from an earlier reply did not start: {e}"));
    format!("The new conversation did not start: {}", e.said())
}

fn source(app: &App, id: &str) -> Result<(Agent, Kept, Option<&'static crate::adapters::History>), String> {
    let inner = app.read();
    let s = inner.find(id).ok_or("This agent is no longer here.")?;
    let history = if s.recorded.is_some() { None } else { crate::adapters::history(&s.agent.harness) };
    let kept = inner.kept_held(id).ok_or("Take this agent over first.")?;
    if !s.waiting
        || s.archived
        || !s.queue.is_empty()
        || s.calling
        || matches!(
            inner.state_of(s, &inner.open_ids()),
            airband_core::radio::AgentState::Working | airband_core::radio::AgentState::Asking
        )
    {
        return Err("Wait for it to finish its turn.".into());
    }
    let mut agent = s.agent.clone();
    if let Some(native) = &kept.session {
        agent.id = native.clone();
    }
    Ok((agent, kept, history))
}

pub(in crate::tower) async fn list(app: &App, id: &str) -> Result<ConversationHistory, String> {
    let (agent, _, history) = source(app, id)?;
    let native = match history {
        Some(history) => tokio::task::spawn_blocking(move || (history.read)(&agent)).await.map_err(|e| e.to_string())?,
        None => Ok(ConversationHistory::default()),
    };
    let mut found = match native {
        Ok(found) if !found.points.is_empty() => found,
        other => {
            let mut recorded = recorded::Recorded::read(&app.read(), id).picker();
            if recorded.points.is_empty() {
                other?
            } else {
                recorded.revision = format!("recorded:{}", recorded.revision);
                recorded
            }
        }
    };
    // The same selection may reach us by relay after its direct answer was lost.
    // A fresh picker can intentionally fork the very same reply again.
    found.revision = format!("{}/{}", new_id(), found.revision);
    Ok(found)
}

pub(in crate::tower) async fn apply(app: &Arc<App>, ask: ContinueFrom) -> Result<Continued, String> {
    let lock = app.reviving.one_at_a_time(&ask.agent);
    let _one = lock.lock().await;
    use sha2::{Digest, Sha256};
    let (_, revision) = ask.revision.split_once('/').ok_or("Reload the conversation and choose a reply again.")?;
    let digest = Sha256::digest(serde_json::to_vec(&ask).map_err(|e| e.to_string())?);
    let id = airband_core::encode::hex(&digest[..16]);
    let id = format!("{}-{}-4{}-a{}-{}", &id[..8], &id[8..12], &id[13..16], &id[17..20], &id[20..]);
    if app.read().kept_held(&id).is_some() {
        return Ok(Continued { agent: id.into() });
    }
    let (original, mut kept, history) = source(app, &ask.agent)?;
    let revision = revision.to_owned();
    kept.id = id.clone();
    let recorded = if let Some(revision) = revision.strip_prefix("recorded:") {
        kept.session = None;
        Some(recorded::Recorded::read(&app.read(), &ask.agent).through(revision, &ask.point)?)
    } else {
        let history = history.ok_or("Reload the conversation and choose a reply again.")?;
        let agent = original.clone();
        let dest = id.clone();
        kept.session = Some(tokio::task::spawn_blocking(move || (history.branch)(&agent, &revision, &ask.point, &dest))
            .await.map_err(|e| e.to_string())??);
        None
    };
    let started = spawn(app, &kept, recorded.is_some()).await.map_err(|e| not_started(&e))?;
    kept.session = started.session.or(kept.session);
    let new = Agent {
        id: id.clone(),
        harness: original.harness,
        cwd: original.cwd,
        name: None,
        title: None,
        pid: None,
        deliver: Some(Deliver::Held),
        meta: Default::default(),
    };
    let registered = {
        let mut inner = app.change();
        learn(app, &mut inner, &kept.launcher, started.offers);
        inner.held.push(kept);
        if let Some(team) = inner.find(&ask.agent).map(|s| (s.team.clone(), s.moved.unwrap_or(Mover::Tower))) {
            inner.put(&id, &team.0, team.1);
        }
        let registered = inner.check_in(&new).is_some();
        if let Some(s) = inner.session(&id) {
            s.waiting = true;
            s.recorded = recorded;
        }
        inner.tell();
        registered
    };
    if !registered {
        end(app, &id).await;
        return Err("The new conversation could not join its team.".into());
    }
    if ask.action == HistoryAction::Rewind
        && let Err(why) = archive_replaced(app, &ask.agent).await
    {
        // Its source resumed work while the fork was opening. Leave the source
        // alone and end the unclaimed holder so a retry cannot duplicate it.
        end_agent(app, &id).await?;
        return Err(why);
    }
    app.kick.notify_one();
    Ok(Continued { agent: id.into() })
}

/// Carry a held agent's whole conversation on in a new session that works in `cwd`, for any tool: the
/// conversation the tower recorded is given to the new session with its first message. It joins the team that
/// works in `cwd`, and the old chat is archived. Refused, and nothing changed, while it is in the middle of a turn.
/// The new session's id.
pub(in crate::tower) async fn relocate(app: &Arc<App>, id: &str, cwd: &str) -> Result<String, String> {
    let lock = app.reviving.one_at_a_time(id);
    let _one = lock.lock().await;
    let (original, mut kept, _) = source(app, id)?;
    let recorded = recorded::Recorded::read(&app.read(), id).whole();
    let new = new_id();
    (kept.id, kept.cwd, kept.session) = (new.clone(), cwd.to_string(), None);
    let started = spawn(app, &kept, true).await.map_err(|e| not_started(&e))?;
    kept.session = started.session.or(kept.session);
    let agent = Agent { id: new.clone(), harness: original.harness, cwd: Some(cwd.to_string()), name: None, title: None, pid: None, deliver: Some(Deliver::Held), meta: Default::default() };
    let registered = {
        let mut inner = app.change();
        learn(app, &mut inner, &kept.launcher, started.offers);
        inner.held.push(kept);
        let registered = inner.check_in(&agent).is_some();
        if let Some(s) = inner.session(&new) {
            s.waiting = true;
            s.recorded = Some(recorded);
        }
        inner.tell();
        registered
    };
    if !registered {
        end(app, &new).await;
        return Err("The new conversation could not join its team.".into());
    }
    if let Err(why) = archive_replaced(app, id).await {
        end_agent(app, &new).await?;
        return Err(why);
    }
    app.kick.notify_one();
    Ok(new)
}
