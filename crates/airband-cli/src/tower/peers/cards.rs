//! An agent on another computer asked for an agent here that is not running. Nothing starts by itself: a card on
//! his phone, by the one way every request for leave is put to him (`permit`), names the computer and agent that
//! asked, with the message underneath. Only his radio answers it (an utterance whose `re` is the card); a peer
//! has no route to it. Allow starts one with his usual launcher in that team's folder, at the launcher's own
//! settings (never at the widest), and it is given the message; deny, or no answer, ends the task rejected.
use super::*;

/// Put the card to him for `task`, and act on his answer when it comes.
#[allow(clippy::too_many_arguments, reason = "each is a part of the one request, as the caller has it")]
pub(super) fn ask_to_start(app: &Arc<App>, task: &str, place: Place, team: TeamId, from: &Teammate, thread: &str, framed: String, line: String) {
    let (permit_id, entry) = (config::random_hex(8), config::random_hex(8));
    let asker = format!("{} · {}", from.computer, from.callsign);
    let what = format!("start an agent in {} for {} on {}", place.name, from.callsign, from.computer);
    {
        let mut inner = app.change();
        let request = permit::Request::waiting(&what);
        inner.record(Entry { id: entry.clone(), from: asker.clone(), team: Some(team), kind: Some(Kind::NeedsYou), short: request.line(), more: true, options: vec![permit::ALLOW.into(), permit::DENY.into()], permit: Some(permit_id.clone()), leave: Some(request), aloud: Aloud::Waiting, full: framed.clone(), ..Entry::default() });
        inner.permits.insert(permit_id.clone(), Permit { agent_id: String::new(), entry: entry.clone(), decided: None, asked: Instant::now(), polled: Instant::now(), question: false, until: None, asker: Some(asker) });
        push::consider(app, &mut inner, &entry);
        inner.tell();
    }
    app.peers.with(|st| {
        let rev = st.next_rev();
        if let Some(t) = st.inbound.get_mut(task) {
            t.permit = Some(permit_id.clone());
            t.rev = rev;
        }
    });
    log(format!("task {}: asks him to start an agent for another computer", short_id(task)));
    let (app, task, turn) = (app.clone(), task.to_string(), Turn::of(from, thread));
    app.clone().tasks.now("a card to start an agent for another computer", async move {
        // asked after as a tool asks after its request, so it stays live until he answers or an hour goes by
        let allowed = loop {
            let state = permit::state(&app, &permit_id, airband_core::radio::wire::FeedQuery::WAIT_MOST as u64).await;
            match state.state {
                agent::Leave::Pending => continue,
                agent::Leave::Allow => break true,
                agent::Leave::Deny | agent::Leave::Nobody | agent::Leave::Gone => break false,
            }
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
        return held::start(app, &named, &place.folder, None, None, "", &line).await.map(Some).map_err(|why| log(format!("a start request was allowed and the agent did not start: {why}")));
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
