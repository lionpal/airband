//! Teams and folders: moving an agent, naming a team or an agent, walking the computer's folders, starting a team.
use super::*;

/// He moved an agent to another team.
pub(super) async fn team(State(app): State<Arc<App>>, Sent(to): Sent<at::Team>) -> Answer<at::Team> {
    place::by_him(&app, &to.agent, &to.to).map(Json).map_err(no)
}

/// He renamed one of his teams, from a radio.
pub(super) async fn team_rename(State(app): State<Arc<App>>, Sent(to): Sent<at::RenameTeam>) -> Answer<at::RenameTeam> {
    let mut inner = app.change();
    let team = inner.rename_team(&to.team, &to.to).map_err(no)?;
    inner.tell();
    Ok(Json(airband_core::radio::TeamRenamed { team: team.into_string() }))
}

/// He chose the colour of one of his teams, from a radio.
pub(super) async fn team_colour(State(app): State<Arc<App>>, Sent(to): Sent<at::RecolourTeam>) -> Answer<at::RecolourTeam> {
    let mut inner = app.change();
    inner.recolour_team(&to.team, to.colour).map_err(no)?;
    inner.tell();
    done()
}

/// His choices about his teams, the same for every computer, from a radio ([`Inner::chosen`]).
pub(super) async fn team_choices(State(app): State<Arc<App>>, Sent(told): Sent<at::Teams>) -> Answer<at::Teams> {
    let mut inner = app.change();
    if inner.chosen(told) {
        inner.tell();
    }
    done()
}

/// He gave one of the agents here a name of its own, from a radio.
/// When the session runs an agent defined in memory, renames that definition too (its file, avatar folder,
/// workers' `reports_to`, and bindings) so the new name sticks everywhere and across handoffs.
pub(super) async fn agent_rename(State(app): State<Arc<App>>, Sent(to): Sent<at::RenameAgent>) -> Answer<at::RenameAgent> {
    let (defined_id, defined_name) = {
        let inner = app.read();
        (inner.defined_id.get(to.agent.as_str()).cloned(), inner.defined_as.get(to.agent.as_str()).cloned())
    };
    let listed_for_session = if defined_id.is_none() && defined_name.is_none() {
        app.engine.resolve_listed(None, to.agent.as_str())
    } else {
        None
    };
    if defined_id.is_some() || defined_name.is_some() || listed_for_session.is_some() {
        let cid = defined_id.or_else(|| listed_for_session.as_ref().and_then(|a| a.id.clone()));
        let old_name = defined_name
            .or_else(|| listed_for_session.map(|a| a.name))
            .unwrap_or_default();
        let new_name = super::super::engine::phone::rename_by_id(&app, cid.as_deref(), &old_name, &to.to, to.agent.as_str()).await.map_err(no)?;
        let mut inner = app.change();
        let callsign = match inner.rename_agent(to.agent.as_str(), &new_name) {
            Ok(c) => c,
            Err(_) => inner.find(to.agent.as_str()).map(|s| s.callsign.clone()).ok_or_else(|| no(Say::NotRunning.said()))?,
        };
        inner.defined_as.insert(to.agent.as_str().to_string(), new_name);
        if let Some(cid) = cid {
            inner.defined_id.insert(to.agent.as_str().to_string(), cid);
        }
        inner.tell();
        return Ok(Json(airband_core::radio::AgentRenamed { callsign }));
    }
    let mut inner = app.change();
    let callsign = inner.rename_agent(to.agent.as_str(), &to.to).map_err(no)?;
    inner.tell();
    Ok(Json(airband_core::radio::AgentRenamed { callsign }))
}

/// The folders inside one of his, for choosing where a new team works.
pub(super) async fn folders(State(app): State<Arc<App>>, Sent(ask): Sent<at::Folders>) -> Answer<at::Folders> {
    walk::folders_under(&app, ask.under).await.map(Json).map_err(|why| no(why.said()))
}

/// The folders his coding tools have had sessions in, newest first, then his teams no tool has a record of, and
/// the folder new projects are made in.
pub(super) async fn recent(State(app): State<Arc<App>>) -> Answer<at::Recent> {
    let worked = app.worked();
    // the projects folder is offered whether or not it is there yet: it is made when first used
    let projects = crate::projects::folder(&app.cfg());
    let projects_shown = app.read().disk.shown(&projects);
    Ok(Json(airband_core::radio::Recent { folders: app.read().recent(&worked), projects: projects.display().to_string(), projects_shown }))
}

/// He made a new team from a radio, or asked for another agent in one ([`walk::new_team`]).
pub(super) async fn project(State(app): State<Arc<App>>, Sent(new): Sent<at::Project>) -> Answer<at::Project> {
    walk::new_team(&app, new).await.map(Json).map_err(no)
}

/// Read one team's org and communication policy, for his phone or desktop.
pub(super) async fn team_org_get(State(app): State<Arc<App>>, Ask(q): Ask<at::TeamOrg>) -> Answer<at::TeamOrg> {
    Ok(Json(super::super::org::get(&app, &q.team).await))
}

/// Save one team's org and communication policy, from his phone or desktop.
pub(super) async fn team_org_set(State(app): State<Arc<App>>, Sent(org): Sent<at::SetTeamOrg>) -> Answer<at::SetTeamOrg> {
    super::super::org::save(&app, org, None).await.map_err(no)?;
    done()
}
