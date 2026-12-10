//! What a radio sets on this computer: accounts, where to wake the phone, the coding tools he uses.
use super::*;

/// The accounts the harnesses here can run under, and how full each is. `fresh=true` asks again now.
pub(super) async fn accounts_list(State(app): State<Arc<App>>, Speaking(version): Speaking, Ask(q): Ask<at::Accounts>) -> Answer<at::Accounts> {
    Ok(Json(airband_core::radio::Accounts { schema: airband_core::schema::Schema::at(version).unwrap_or_default(), ..if q.names_only { accounts::names(&app).await } else { accounts::list(&app, q.fresh).await } }))
}

/// Switch a harness's sessions to another account. Answers with the accounts as they now stand, or why not.
pub(super) async fn accounts_use(State(app): State<Arc<App>>, Speaking(version): Speaking, Sent(to): Sent<at::UseAccount>) -> Answer<at::UseAccount> {
    accounts::switch(&app, to).await.map(|a| Json(airband_core::radio::Accounts { schema: airband_core::schema::Schema::at(version).unwrap_or_default(), ..a })).map_err(no)
}

/// A radio says where it can be woken when it is not listening (its address at a push service), or takes that back.
pub(super) async fn push_target(State(app): State<Arc<App>>, RadioId(radio): RadioId, Sent(target): Sent<at::Push>) -> Answer<at::Push> {
    push::register(&app, &radio, target);
    done()
}

/// A radio says which coding tools he uses. Only tools this computer can start are kept, and in no order that
/// counts: which starts a new agent is `launch::starter`'s rule, never the first of these.
/// The phone sends the same list to each of his computers, so a tool one of them does not have is no mistake.
pub(super) async fn uses_tools(State(app): State<Arc<App>>, Sent(said): Sent<at::Tools>) -> Answer<at::Tools> {
    let known = app.cfg().tools();
    app.change().uses_tools(said.tools.into_iter().filter(|t| known.contains(t)).collect());
    done()
}

/// A phone from before the setting was taken away still sends whether agents write for it: taken, and nothing
/// changes, so it does not keep sending it.
pub(super) async fn for_phone(Sent(_): Sent<at::ForPhone>) -> Answer<at::ForPhone> {
    done()
}

/// A radio says how the model that writes his summaries is to write them, or that it is to use the usual text.
/// Kept in this computer's settings, and used from the next message on. His words are never logged.
pub(super) async fn summary_brief(State(app): State<Arc<App>>, Sent(said): Sent<at::Brief>) -> Answer<at::Brief> {
    let his = match said.text {
        None => None,
        Some(text) => Some(airband_core::summary::checked(&text).map_err(|why| no(why.said()))?),
    };
    app.settings.change(|cfg| cfg.summary_brief = his).map_err(no)?;
    done()
}

/// A radio says whether the chats in his terminals come back after this computer restarts, or only asks: kept in
/// this computer's settings, as `airband resume` keeps it, and answered with how it stands.
pub(super) async fn resume_chats(State(app): State<Arc<App>>, Sent(said): Sent<at::Resume>) -> Answer<at::Resume> {
    if let Some(on) = said.on {
        app.settings.change(|cfg| cfg.resume_terminal_chats = on).map_err(no)?;
        log(format!("bringing back terminal chats after a restart: {}", if on { "on" } else { "off" }));
    }
    Ok(Json(airband_core::radio::ResumeHere { on: app.cfg().resume_terminal_chats }))
}

/// A radio says his defaults for new agents as it holds them: the newer of each is kept here, and this computer
/// answers with what it holds, the settings of each tool it starts, and where a new agent of the team it names
/// would work (`defaults`).
pub(super) async fn agent_defaults(State(app): State<Arc<App>>, Sent(ask): Sent<at::Defaults>) -> Answer<at::Defaults> {
    defaults::asked(&app, ask).map(Json).map_err(no)
}
