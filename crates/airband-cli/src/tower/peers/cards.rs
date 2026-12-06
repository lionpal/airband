//! An agent on another computer asked for an agent here that is not running, or asked for a new one
//! (`start_agent`). Unless he lets agents start agents (`peers_start`, his switch under the first), nothing starts
//! by itself: a card on his phone, by the one way every request for leave is put to him (`permit`), names the
//! computer and agent that asked, with the message underneath. Only his radio answers it (an utterance whose `re`
//! is the card); a peer has no route to it. Allow starts one with his usual launcher in that team's folder, at
//! the launcher's own settings (never at the widest), and it is given the message; deny, or no answer, ends the
//! task rejected. With his leave given ahead, it is started at once the same way, and a line in his chat says
//! that it was and for whom. Either way the hop and the pair's limits were kept before this.
use super::*;

/// Where an agent is to be started for another computer, and whether he lets that happen without asking.
pub(super) struct Start {
    pub(super) place: Place,
    pub(super) team: TeamId,
    pub(super) by_itself: bool,
}

/// What his chat says when an agent was started for another computer without asking him.
pub(super) fn started_line(place: &str, callsign: &str, computer: &str) -> String {
    format!("Started an agent in {place} for {callsign} on {computer}")
}

/// Start an agent for `task`: at once when he lets agents start agents, otherwise after his card.
#[allow(clippy::too_many_arguments, reason = "each is a part of the one request, as the caller has it")]
pub(super) fn start_for(app: &Arc<App>, task: &str, wanted: Start, from: &Teammate, thread: &str, framed: String, line: String) {
    let Start { place, team, by_itself } = wanted;
    let asker = format!("{} · {}", from.computer, from.callsign);
    let permit_id = (!by_itself).then(|| config::random_hex(8));
    {
        let mut inner = app.change();
        let entry = config::random_hex(8);
        match &permit_id {
            Some(permit_id) => {
                let what = format!("start an agent in {} for {} on {}", place.name, from.callsign, from.computer);
                let request = permit::Request::waiting(&what);
                inner.record(Entry { id: entry.clone(), from: asker.clone(), team: Some(team), kind: Some(Kind::NeedsYou), short: request.line(), more: true, options: vec![permit::ALLOW.into(), permit::DENY.into()], permit: Some(permit_id.clone()), leave: Some(request), aloud: Aloud::Waiting, full: framed.clone(), ..Entry::default() });
                inner.permits.insert(permit_id.clone(), Permit { agent_id: String::new(), entry: entry.clone(), decided: None, asked: Instant::now(), polled: Instant::now(), question: false, multiple: false, until: None, asker: Some(asker) });
                push::consider(app, &mut inner, &entry);
            }
            // a quiet line: nothing waits on him
            None => {
                let said = started_line(&place.name, &from.callsign, &from.computer);
                inner.record(Entry { id: entry, from: asker, team: Some(team), kind: Some(Kind::Fyi), short: Some(said.clone()), full: said, ..Entry::default() });
            }
        }
        inner.tell();
    }
    if let Some(permit_id) = &permit_id {
        app.peers.with(|st| {
            let rev = st.next_rev();
            if let Some(t) = st.inbound.get_mut(task) {
                t.permit = Some(permit_id.clone());
                t.rev = rev;
            }
        });
        log(format!("task {}: asks him to start an agent for another computer", short_id(task)));
    } else {
        log(format!("task {}: starts an agent for another computer, as he lets agents start agents", short_id(task)));
    }
    let (app, task, turn) = (app.clone(), task.to_string(), Turn::of(from, thread));
    app.clone().tasks.now("starting an agent for another computer", async move {
        // asked after as a tool asks after its request, so it stays live until he answers or an hour goes by
        let allowed = match permit_id {
            None => true,
            Some(permit_id) => loop {
                let state = permit::state(&app, &permit_id, airband_core::radio::wire::FeedQuery::WAIT_MOST as u64).await;
                match state.state {
                    agent::Leave::Pending => continue,
                    agent::Leave::Allow => break true,
                    agent::Leave::Deny | agent::Leave::Nobody | agent::Leave::Gone => break false,
                }
            },
        };
        // canceled meanwhile: nothing is started
        if app.peers.look(|st| st.inbound.get(&task).is_none_or(|t| t.state.ended())) {
            return;
        }
        let started = if allowed { start(&app, &place, &framed).await } else { Err(()) };
        match started {
            Ok(Some(agent)) => {
                app.peers.with(|st| {
                    if let Some(t) = st.inbound.get_mut(&task) {
                        t.agent = Some(agent.clone());
                        t.note.waiting = None;
                    }
                });
                let how = hand(&app, Pending { agent, words: framed, line, turn, task: Some(task.clone()) }).await;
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
    let (named, launcher) = starter(app, &idea, None).map_err(|_| log("a start request was allowed and no launcher could start one"))?;
    if launcher.held.is_some() {
        let line = config::random_hex(8);
        // started with his defaults for new agents, as one he starts from his phone is
        let new = crate::tower::defaults::for_launcher(app, &named, &launcher, &Default::default()).map_err(|why| log(format!("a start request was allowed and its defaults could not be used: {why}")))?;
        return held::start(app, &named, &place.folder, new, "", &line).await.map(Some).map_err(|why| log(format!("a start request was allowed and the agent did not start: {why}")));
    }
    launch(app, place, &Idea { task: framed.to_string(), ..idea }).await.map(|_| None).map_err(|_| log("a start request was allowed and the launcher did not start one"))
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
