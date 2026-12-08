//! Continue from an earlier reply in a fresh held session. The adapter makes the
//! native history durable before its holder starts. A rewind also archives the original.
use super::*;
use airband_core::history::{ContinueFrom, Continued, ConversationHistory, HistoryAction};

fn source(app: &App, id: &str) -> Result<(Agent, Kept, &'static crate::adapters::History), String> {
    let inner = app.read();
    let s = inner.find(id).ok_or("This agent is no longer here.")?;
    let history = crate::adapters::history(&s.agent.harness).ok_or("This tool does not offer conversation history.")?;
    let kept = inner.kept_held(id).ok_or("Take over this agent before continuing from an earlier reply.")?;
    if !s.waiting
        || s.archived
        || !s.queue.is_empty()
        || s.calling
        || matches!(
            inner.state_of(s, &inner.open_ids()),
            airband_core::radio::AgentState::Working | airband_core::radio::AgentState::Asking
        )
    {
        return Err("Wait for this agent to finish its turn before choosing a reply.".into());
    }
    let mut agent = s.agent.clone();
    if let Some(native) = &kept.session {
        agent.id = native.clone();
    }
    Ok((agent, kept, history))
}

pub(in crate::tower) async fn list(app: &App, id: &str) -> Result<ConversationHistory, String> {
    let (agent, _, history) = source(app, id)?;
    tokio::task::spawn_blocking(move || (history.read)(&agent)).await.map_err(|e| e.to_string())?
}

pub(in crate::tower) async fn apply(app: &Arc<App>, ask: ContinueFrom) -> Result<Continued, String> {
    let lock = app.reviving.one_at_a_time(&ask.agent);
    let _one = lock.lock().await;
    let (original, mut kept, history) = source(app, &ask.agent)?;
    let id = new_id();
    let agent = original.clone();
    let dest = id.clone();
    let native = tokio::task::spawn_blocking(move || (history.branch)(&agent, &ask.revision, &ask.point, &dest))
        .await
        .map_err(|e| e.to_string())??;
    kept.id = id.clone();
    kept.session = Some(native);
    let started = spawn(app, &kept, false).await.map_err(|e| e.to_string())?;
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
        }
        inner.tell();
        registered
    };
    if !registered {
        end(app, &id).await;
        return Err("The new conversation could not join its team.".into());
    }
    if ask.action == HistoryAction::Rewind
        && let Err(why) = archive(app, &ask.agent, true).await
    {
        // Its source resumed work while the fork was opening. Leave the source
        // alone and end the unclaimed holder so a retry cannot duplicate it.
        end_agent(app, &id).await?;
        return Err(why);
    }
    app.kick.notify_one();
    Ok(Continued { agent: id.into() })
}
