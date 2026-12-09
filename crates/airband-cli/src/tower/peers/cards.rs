//! An agent on another computer asked for an agent here that is not running, or asked for a new one
//! (`start_agent`). Agents start agents, as any agent can start subagents of its own: one is started at once with
//! his usual launcher in that team's folder, at the launcher's own settings (never at the widest) and his defaults
//! for new agents, and is given the message; a quiet line in his chat says that it was and for whom. The hop and
//! the pair's limits were kept before this.
use super::*;

/// Where an agent is to be started for another computer.
pub(super) struct Start {
    pub(super) place: Place,
    pub(super) team: TeamId,
}

/// What his chat says when an agent was started for another computer without asking him.
pub(super) fn started_line(place: &str, callsign: &str, computer: &str) -> String {
    format!("Started an agent in {place} for {callsign} on {computer}")
}

/// Start an agent for `task`, at once: a quiet line in his chat says so, and nothing waits on him.
pub(super) fn start_for(app: &Arc<App>, task: &str, wanted: Start, from: &Teammate, thread: &str, framed: String, line: String) {
    let Start { place, team } = wanted;
    let asker = format!("{} · {}", from.computer, from.callsign);
    {
        let mut inner = app.change();
        let said = started_line(&place.name, &from.callsign, &from.computer);
        inner.record(Entry { id: config::random_hex(8), from: asker, team: Some(team), kind: Some(Kind::Fyi), short: Some(said.clone()), full: said, ..Entry::default() });
        inner.tell();
    }
    log(format!("task {}: starts an agent for another computer", short_id(task)));
    let (app, task, turn) = (app.clone(), task.to_string(), Turn::of(from, thread));
    app.clone().tasks.now("starting an agent for another computer", async move {
        // canceled meanwhile: nothing is started
        if app.peers.look(|st| st.inbound.get(&task).is_none_or(|t| t.state.ended())) {
            return;
        }
        match start(&app, &place, &framed).await {
            Ok(Some(agent)) => {
                app.peers.with(|st| {
                    if let Some(t) = st.inbound.get_mut(&task) {
                        t.agent = Some(agent.clone());
                        t.note.waiting = None;
                    }
                });
                let how = hand(&app, Pending { agent, words: framed, line, turn, task: Some(task.clone()), reply_from: None }).await;
                handed(&app, &task, how);
            }
            // started by a launcher that hands it off, with the message as its task: which agent it becomes is
            // not known, so nothing more is heard of it here
            Ok(None) => finish(&app, &task, TaskState::Completed, None),
            Err(()) => finish(&app, &task, TaskState::Rejected, Some(Refused::NotStarted)),
        }
    });
}

/// Start an agent in `place` by his usual launcher: one the tower runs, waiting for the message (its id); or one
/// handed off with the message as its task (nothing).
async fn start(app: &Arc<App>, place: &Place, framed: &str) -> Result<Option<String>, ()> {
    let idea = Idea { project: Some(place.clone()), ..Idea::default() };
    let (named, launcher) = starter(app, &idea, None).map_err(|_| log("a start request found no launcher to start one"))?;
    if launcher.held.is_some() {
        let line = config::random_hex(8);
        // started with his defaults for new agents, as one he starts from his phone is
        let new = crate::tower::defaults::for_launcher(app, &named, &launcher, &Default::default()).map_err(|why| log(format!("a start request's defaults could not be used: {why}")))?;
        return held::start(app, &named, &place.folder, new, "", &line).await.map(Some).map_err(|why| log(format!("a start request's agent did not start: {why}")));
    }
    launch_by(app, place, &Idea { task: framed.to_string(), ..idea }, Some(&LauncherId::new(&named)), LaunchSource::Peer).await.map(|_| None).map_err(|_| log("a start request's launcher did not start one"))
}

fn finish(app: &App, task: &str, state: TaskState, refused: Option<Refused>) {
    app.peers.with(|st| {
        let rev = st.next_rev();
        if let Some(t) = st.inbound.get_mut(task) {
            t.state = state;
            t.note.waiting = None;
            t.note.refused = refused;
            t.words.clear();
            t.rev = rev;
        }
    });
    log(format!("task {}: {state:?}", short_id(task)));
}
