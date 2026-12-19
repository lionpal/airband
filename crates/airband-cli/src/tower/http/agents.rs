//! What a radio does to one agent: take it over, stop it, end it, let a question go, answer a request.
use super::*;

/// He asked the tower to take over an agent he started in a terminal. Answered as soon as it is under way, or at
/// once with why it cannot be: ending its terminal session and carrying it on here takes longer than a radio
/// waits, so how that ends is said on the roster ([`held::take_over`]).
pub(super) async fn takeover(State(app): State<Arc<App>>, Sent(to): Sent<at::TakeOver>) -> Answer<at::TakeOver> {
    held::take_over(&app, &to.agent).map_err(|why| no(why.said()))?;
    Ok(Json(airband_core::radio::TakeOverAnswer { under_way: true }))
}

/// He asked for an agent airband runs back in a terminal of his own ([`held::give_back`]).
pub(super) async fn giveback(State(app): State<Arc<App>>, Sent(to): Sent<at::GiveBack>) -> Answer<at::GiveBack> {
    held::give_back(&app, &to.agent).await.map(Json).map_err(no)
}

/// He asked from his phone for an agent on another of his computers to carry on here: refused at once when this
/// computer cannot ask for it, and otherwise brought after the answer ([`peers::moving::bring_later`]).
pub(super) async fn move_here(State(app): State<Arc<App>>, Sent(ask): Sent<at::Move>) -> Answer<at::Move> {
    super::super::peers::moving::bring_later(&app, ask).map_err(no)?;
    done()
}

/// He handed an agent's work to a new session: refused at once when it cannot begin, and under way otherwise.
pub(super) async fn handoff(State(app): State<Arc<App>>, Sent(ask): Sent<at::Handoff>) -> Answer<at::Handoff> {
    crate::tower::peers::moving::hand_off_later(&app, ask).map_err(no)?;
    done()
}

pub(super) async fn conversation_history(State(app): State<Arc<App>>, Ask(q): Ask<at::ConversationHistory>) -> Answer<at::ConversationHistory> {
    held::history::list(&app, &q.agent).await.map(Json).map_err(no)
}

pub(super) async fn continue_from(State(app): State<Arc<App>>, Sent(ask): Sent<at::ContinueFrom>) -> Answer<at::ContinueFrom> {
    held::history::apply(&app, ask).await.map(Json).map_err(no)
}

/// The commands and skills an agent's tool takes, and whether each runs from here.
pub(super) async fn agent_commands(State(app): State<Arc<App>>, Ask(q): Ask<at::Commands>) -> Answer<at::Commands> {
    commands::of(&app, &q.agent).await.map(Json).map_err(no)
}

/// An agent's settings, as they are now.
pub(super) async fn agent_settings(State(app): State<Arc<App>>, Ask(q): Ask<at::Settings>) -> Answer<at::Settings> {
    agent_settings::of(&app, q.agent.as_str()).await.map(Json).map_err(no)
}

/// He changed one of an agent's settings.
pub(super) async fn set_setting(State(app): State<Arc<App>>, Sent(s): Sent<at::SetSetting>) -> Answer<at::SetSetting> {
    agent_settings::set(&app, s).await.map(Json).map_err(|why| match why {
        agent_settings::Refused::Told(why) => no(why),
        agent_settings::Refused::BadAsk(why) => No(Refusal::BadAsk { reason: why }),
    })
}

/// He put an agent away, or brought it back.
pub(super) async fn archive(State(app): State<Arc<App>>, Sent(a): Sent<at::Archive>) -> Answer<at::Archive> {
    held::archive(&app, a.agent.as_str(), a.archived).await.map_err(no)?;
    done()
}

/// He stopped following an agent, or followed it again.
pub(super) async fn hide(State(app): State<Arc<App>>, Sent(h): Sent<at::Hide>) -> Answer<at::Hide> {
    held::hide(&app, h.agent.as_str(), h.hidden).map_err(no)?;
    done()
}

/// He removed agents he put away or hid, for good.
pub(super) async fn remove_agents(State(app): State<Arc<App>>, Sent(r): Sent<at::Remove>) -> Answer<at::Remove> {
    let ids: Vec<String> = r.agents.iter().map(|a| a.as_str().to_string()).collect();
    held::remove(&app, &ids).await.map_err(no)?;
    done()
}

/// He stopped what an agent is doing.
pub(super) async fn stop_agent(State(app): State<Arc<App>>, Sent(to): Sent<at::Stop>) -> Answer<at::Stop> {
    held::stop(&app, &to.agent, to.queued.as_deref()).await.map_err(no)?;
    done()
}

pub(super) async fn restart_agent(State(app): State<Arc<App>>, Sent(to): Sent<at::Restart>) -> Answer<at::Restart> {
    held::restart(&app, &to.agent).await.map_err(no)?;
    done()
}

/// He ended an agent ([`held::end_agent`]).
pub(super) async fn end_agent(State(app): State<Arc<App>>, Sent(to): Sent<at::End>) -> Answer<at::End> {
    let id = short_id(&to.agent);
    log(format!("end requested for {id}"));
    held::end_agent(&app, &to.agent).await.map_err(|why| {
        log(format!("end failed for {id}"));
        no(why)
    })?;
    log(format!("end completed for {id}"));
    done()
}

/// A radio says which names his other computers use.
pub(super) async fn taken(State(app): State<Arc<App>>, Sent(t): Sent<at::Taken>) -> Answer<at::Taken> {
    let mut inner = app.change();
    if inner.taken_elsewhere(t) {
        inner.tell();
    }
    done()
}

/// He let a question go without answering it.
pub(super) async fn dismiss(State(app): State<Arc<App>>, Sent(to): Sent<at::Dismiss>) -> Answer<at::Dismiss> {
    let mut inner = app.change();
    if !inner.dismiss(&to.message) {
        return Err(no(airband_core::radio::rules::GONE));
    }
    inner.tell();
    done()
}

/// He took back something he said that was still waiting its turn.
pub(super) async fn unsend(State(app): State<Arc<App>>, Sent(to): Sent<at::Unsend>) -> Answer<at::Unsend> {
    held::unsend(&app, &to.message).map_err(no)?;
    done()
}

pub(super) async fn permission_ask(State(app): State<Arc<App>>, Sent(ask): Sent<agent::at::Permission>) -> Answer<agent::at::Permission> {
    Ok(Json(permit::ask(&app, ask)))
}

/// His answer to a request, waiting up to `wait` seconds for it. A value that is not a number is refused,
/// never read as none.
pub(super) async fn permission_state(State(app): State<Arc<App>>, Path(id): Path<String>, Ask(agent::WaitQuery { wait }): Ask<agent::at::PermissionAnswer>) -> Answer<agent::at::PermissionAnswer> {
    Ok(Json(permit::state(&app, &id, wait).await))
}

pub(super) async fn permission_withdraw(State(app): State<Arc<App>>, Path(id): Path<String>, Ask(agent::WithdrawQuery { why }): Ask<agent::at::PermissionWithdraw>) -> Answer<agent::at::PermissionWithdraw> {
    permit::withdraw(&app, &id, why);
    done()
}
