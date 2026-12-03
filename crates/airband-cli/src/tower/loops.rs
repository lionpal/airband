//! What the tower keeps doing on its own while it runs: noticing agents that have gone quiet, and telling him
//! how a long piece of work is going.
use super::*;

/// What each working agent is doing and what it runs on, asked of its harness's adapter every couple of seconds,
/// and only while a radio has read the feed lately: with nobody looking this costs nothing. An adapter that
/// cannot say leaves whatever the agent reported itself (an `activity` or a `model` event).
pub(super) async fn activity_loop(app: Arc<App>) {
    loop {
        tokio::time::sleep(super::tasks::every::ACTIVITY).await;
        // the ones at work, and any whose model is not known yet (one that has been waiting since the tower started)
        let (looked_at, everyone): (Vec<agent::Agent>, Vec<(agent::Agent, u64)>) = {
            let inner = app.read();
            if !inner.following() {
                continue;
            }
            (inner.sessions.iter().filter(|s| !s.waiting || s.model.is_none()).map(|s| s.agent.clone()).collect(), inner.sessions.iter().map(|s| (s.agent.clone(), s.told_upto)).collect())
        };
        if everyone.is_empty() {
            continue;
        }
        let Some((found, typed)) = super::tasks::blocking("looking at what each agent is doing", move || {
            // what he has typed to each at its own keyboard since the last look: he sees it in the chat as he goes
            let typed: Vec<_> = everyone.into_iter().map(|(a, upto)| (intake::typed_since(&a, upto), a.id, upto)).filter(|((told, _, now), _, was)| !told.is_empty() || now != was).collect();
            (looked_at.into_iter().map(|a| (crate::adapters::glance(&a), a.id)).collect::<Vec<_>>(), typed)
        })
        .await
        else {
            continue;
        };
        let mut inner = app.change();
        for ((told, pictures, upto), id, _) in typed {
            inner.told(&id, told, pictures, upto);
        }
        for (seen, id) in found {
            // looked at every couple of seconds: what it is doing is not kept, what it runs on is (written only
            // when it changed: see `Inner::changes`)
            let Some(s) = inner.session(&id) else { continue };
            if let Some(doing) = seen.doing.filter(|_| !s.waiting) {
                s.doing = Some(doing);
            }
            // what it runs on changes rarely (he switched model or effort part way): kept when it does
            if seen.model.is_some() && (s.model != seen.model || s.effort != seen.effort) {
                (s.model, s.effort) = (seen.model, seen.effort);
            }
        }
    }
}

/// A turn can end with no word from its tool: Claude Code sends no `Stop` when the session is taken from under it
/// (signed in to another account, moved to another device), and an older one none for a turn an error or he
/// ended. Without this the agent shows at work for ever. Once a minute the record of each agent the tower thinks
/// at work is read for where its turn stands ([`crate::adapters::turn`]).
pub(super) async fn settle_loop(app: Arc<App>) {
    let mut seen = HashMap::new();
    loop {
        tokio::time::sleep(super::tasks::every::SETTLE).await;
        settle(&app, &mut seen).await;
    }
}

/// One look at the agents at work, `seen` holding what the look before found. One whose record said its turn
/// ended at both looks, and that is at work still, has its turn ended as its record says: a minute is long
/// enough for any word its tool was still to send. One with a tool call still running never reads ended, however
/// long the call runs.
pub(super) async fn settle(app: &Arc<App>, seen: &mut HashMap<String, crate::adapters::Turn>) {
    let working: Vec<agent::Agent> = app.read().sessions.iter().filter(|s| !s.waiting).map(|s| s.agent.clone()).collect();
    seen.retain(|id, _| working.iter().any(|a| &a.id == id));
    let read = tokio::task::spawn_blocking(move || working.into_iter().map(|a| (crate::adapters::turn(&a), a)).collect::<Vec<_>>()).await.unwrap_or_default();
    for (turn, agent) in read {
        let before = seen.insert(agent.id.clone(), turn);
        let crate::adapters::Turn::Ended(ended) = turn else { continue };
        if before != Some(turn) || !app.read().find(&agent.id).is_some_and(|s| !s.waiting) {
            continue;
        }
        seen.remove(&agent.id);
        log(format!("{}: its turn ended with no word from its tool ({ended:?})", short_id(&agent.id)));
        if let Err(e) = intake::take(app, agent::AgentEvent::new(agent, agent::Event::Stopped { why: None, ended: Some(ended) })) {
            log(format!("its ended turn was not taken: {e:?}"));
        }
    }
}

/// An agent that works for a long time says nothing until it stops, and things he would want to know happen
/// on the way. Once a minute: for each agent that has been at work without a word for some minutes, the labels
/// of its steps since then go to the model, which writes one line if there is something in them for him and
/// nothing if there is not. The line goes in the chat as a note: no notification, not read aloud, and it does
/// not count as the agent having stopped or having spoken past a question.
pub(super) async fn progress_loop(app: Arc<App>) {
    const QUIET_FOR: u64 = 4 * 60 * 1000;
    const FEWEST: usize = 4;
    // when each agent's steps were last looked at, so a quiet stretch with nothing in it is asked about once
    // every few minutes and not every time round
    let mut looked: HashMap<String, u64> = HashMap::new();
    loop {
        tokio::time::sleep(super::tasks::every::PROGRESS).await;
        let due: Vec<(agent::Agent, u64)> = {
            let inner = app.read();
            let live: HashSet<&str> = inner.sessions.iter().map(|s| s.agent.id.as_str()).collect();
            looked.retain(|id, _| live.contains(id.as_str()));
            inner
                .sessions
                .iter()
                .filter(|s| !s.waiting)
                .filter_map(|s| {
                    // since it last said anything, or he last said anything to it
                    let since = inner.log.iter().rev().find(|e| e.agent.as_deref() == Some(s.agent.id.as_str()) || e.to_agents.contains(&s.agent.id)).map(|e| e.at)?;
                    let last = since.max(looked.get(&s.agent.id).copied().unwrap_or(0));
                    (now_ms().saturating_sub(last) >= QUIET_FOR).then(|| (s.agent.clone(), since))
                })
                .collect()
        };
        for (agent, since) in due {
            looked.insert(agent.id.clone(), now_ms());
            let looked_at = agent.clone();
            let Some(steps) = super::tasks::blocking("reading an agent's steps for a note on the way", move || crate::adapters::steps(&looked_at, since)).await else { continue };
            if steps.len() < FEWEST {
                continue;
            }
            let Some(note) = judge::progress(&app.settings, &steps).await else { continue };
            let mut inner = app.change();
            // it spoke for itself while the model was reading: its own words are the news
            let Some(s) = inner.find(&agent.id).filter(|s| !s.waiting).cloned() else { continue };
            if inner.log.iter().any(|e| e.agent.as_deref() == Some(agent.id.as_str()) && e.at > since) {
                continue;
            }
            log(format!("{}: a note on the way ({} steps)", short_id(&s.agent.id), steps.len()));
            inner.record(Entry { short: Some(note.clone()), ..Entry::said(config::random_hex(8), &s, Some(Kind::Fyi), note) });
            inner.tell();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use agent::{AgentEvent, Event, TurnEnded};

    fn ev(agent: &agent::Agent, event: Event) -> AgentEvent {
        AgentEvent::new(agent.clone(), event)
    }

    /// A Claude Code session at work by the tower's account, whose transcript is this fixture.
    fn at_work(app: &Arc<App>, id: &str, fixture: &str) -> agent::Agent {
        let transcript = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/adapters/tools/claude_code/fixtures/turns").join(fixture);
        let meta = serde_json::Map::from_iter([("transcript".to_string(), serde_json::Value::String(transcript.display().to_string()))]);
        let agent = agent::Agent { cwd: Some("/x/shop".into()), meta, ..crate::adapters::agent_with(id, "claude-code") };
        intake::take(app, ev(&agent, Event::Checkin)).unwrap();
        intake::take(app, ev(&agent, Event::Working)).unwrap();
        agent
    }

    fn waiting(app: &Arc<App>, id: &str) -> bool {
        app.read().find(id).unwrap().waiting
    }

    /// Sessions whose turns ended with no word from Claude Code are taken as ended once their transcripts have
    /// said so at two looks running; one with a command still running stays at work however long it runs.
    #[tokio::test]
    async fn a_turn_its_tool_never_said_ended_is_ended_by_its_record_and_one_running_a_command_is_not() {
        let app = crate::tower::http::tests::app("settle-turns");
        let cases = [("gone", "disconnected.jsonl", true), ("failed", "api-error.jsonl", true), ("done", "ended.jsonl", true), ("long", "long-tool.jsonl", false), ("esc", "interrupted.jsonl", false)];
        for (id, fixture, _) in cases {
            at_work(&app, id, fixture);
        }
        let mut seen = HashMap::new();
        settle(&app, &mut seen).await;
        // one look is not enough: its tool may still be about to say
        assert!(cases.iter().all(|(id, _, _)| !waiting(&app, id)));
        settle(&app, &mut seen).await;
        for (id, _, ends) in cases {
            assert_eq!(waiting(&app, id), ends, "{id}");
        }
        // he stopped it with Esc: the Interrupt hook ends it
        let esc = app.read().find("esc").unwrap().agent.clone();
        intake::take(&app, ev(&esc, Event::Stopped { why: None, ended: Some(TurnEnded::Interrupted) })).unwrap();
        assert!(waiting(&app, "esc"));
        // one that went back to work before the second look is left to it
        let done = app.read().find("done").unwrap().agent.clone();
        intake::take(&app, ev(&done, Event::Working)).unwrap();
        settle(&app, &mut seen).await;
        assert!(!waiting(&app, "done"), "it read ended once since it went back to work");
    }

    /// A turn that ended with two helpers running in the background is at work until the last finishes; one whose
    /// process has gone is let go, helpers and all.
    #[tokio::test]
    async fn helpers_running_after_its_turn_keep_it_at_work_until_the_last_is_done() {
        let app = crate::tower::http::tests::app("helpers-running");
        let agent = agent::Agent { cwd: Some("/x/shop".into()), pid: Some(4_000_001), ..crate::adapters::agent_with("lead", "claude-code") };
        let state = || {
            let inner = app.read();
            inner.state_of(inner.find("lead").unwrap(), &HashSet::new())
        };
        intake::take(&app, ev(&agent, Event::Checkin)).unwrap();
        intake::take(&app, ev(&agent, Event::Working)).unwrap();
        intake::take(&app, ev(&agent, Event::Said { text: "Two helpers are on it.".into(), kind: None, turn: None })).unwrap();
        intake::take(&app, ev(&agent, Event::Helpers { running: 2 })).unwrap();
        assert_eq!(state(), AgentState::Working);
        intake::take(&app, ev(&agent, Event::Helpers { running: 1 })).unwrap();
        assert_eq!(state(), AgentState::Working);
        intake::take(&app, ev(&agent, Event::Helpers { running: 0 })).unwrap();
        assert_eq!(state(), AgentState::Idle);
        // its process ended with a helper still running: it is gone
        intake::take(&app, ev(&agent, Event::Helpers { running: 1 })).unwrap();
        let looked = state::Looked { ended: HashSet::from([4_000_001]), ..Default::default() };
        app.change().reap(&looked);
        assert!(app.read().find("lead").is_none());
    }
}
