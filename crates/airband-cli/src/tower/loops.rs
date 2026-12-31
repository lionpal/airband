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
            (
                inner.sessions.iter().filter(|s| (!s.waiting || s.model.is_none()) && !held::holds(&inner, &s.agent.id)).map(|s| s.agent.clone()).collect(),
                inner.sessions.iter().filter(|s| !held::holds(&inner, &s.agent.id)).map(|s| (s.agent.clone(), s.told_upto)).collect(),
            )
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
        for ((told, _, _), id, _) in &typed {
            for t in told.iter().filter(|t| !t.his) { peers::accepted(&app, id, &t.id); }
        }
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

/// Every minute, the agents he put away or hid that have ended and cannot be brought back are let go once they
/// have been so a while ([`Inner::let_go_of_gone`]).
pub(super) async fn gone_loop(app: Arc<App>) {
    loop {
        tokio::time::sleep(super::tasks::every::GONE).await;
        if !app.read().anything_to_let_go(now_ms()) {
            continue;
        }
        let mut inner = app.change();
        if inner.let_go_of_gone(now_ms()) {
            inner.tell();
        }
    }
}

/// What he is told of an agent his words reached that has not taken them in ([`Inner::not_taking_in`]).
pub(super) const NOT_TAKEN_IN: &str = "Hasn't taken in your message: something on its screen, like a menu or a question, is waiting. Check the computer it's on.";

/// Every few seconds, the agents his words were handed to that have not been heard from since: each is said to
/// be held by something on its screen, once, as a line of its own that waits on him.
pub(super) async fn taken_in_loop(app: Arc<App>) {
    loop {
        tokio::time::sleep(super::tasks::every::TAKEN_IN).await;
        // the ones about to be said held have their records read first: a tool that tells nothing mid-turn may
        // be at work all the same, as its record shows
        let due = app.read().due_to_take_in(now_ms());
        if !due.is_empty() {
            let read = tokio::task::spawn_blocking(move || due.into_iter().map(|a| (crate::adapters::heard(&a), a.id)).collect::<Vec<_>>()).await.unwrap_or_default();
            let mut inner = app.change();
            for (heard, id) in read {
                if let Some(s) = inner.session(&id) {
                    s.active_at = s.active_at.max(heard.written.unwrap_or_default()).max(heard.helpers.unwrap_or_default());
                }
            }
        }
        not_taken_in(&app).await;
        screens_looked_at(&app).await;
    }
}

/// The agents whose screens are due a look after a turn that ended failed or unsaid (`Session::look_at_screen`):
/// a menu on one is put to him with its choices. Nothing is said when there is none.
pub(super) async fn screens_looked_at(app: &Arc<App>) {
    let now = now_ms();
    if !app.read().sessions.iter().any(|s| s.look_at_screen != 0 && s.look_at_screen <= now) {
        return;
    }
    let due: Vec<agent::Agent> = {
        let mut inner = app.change();
        let now = now_ms();
        let mut due = Vec::new();
        for s in inner.sessions.iter_mut().filter(|s| s.look_at_screen != 0 && s.look_at_screen <= now) {
            s.look_at_screen = 0;
            due.push(s.agent.clone());
        }
        due
    };
    if due.is_empty() {
        return;
    }
    let read = tokio::task::spawn_blocking(move || due.into_iter().map(|a| (crate::screen::menu_of(&a), a.id)).collect::<Vec<_>>()).await.unwrap_or_default();
    let mut inner = app.change();
    let mut any = false;
    for (menu, id) in read {
        match menu {
            Ok(Some(menu)) => {
                log(format!("{}: a menu is on its screen after its turn ended", short_id(&id)));
                put_menu(&mut inner, &id, &menu);
                any = true;
            }
            Ok(None) => {}
            Err(why) => log(format!("{}: its screen could not be read: {why}", short_id(&id))),
        }
    }
    if any {
        inner.tell();
    }
}

/// A menu read off an agent's screen, put to him as a line of its with the menu's choices as answers.
fn put_menu(inner: &mut Inner, id: &str, menu: &crate::screen::Menu) {
    let words = format!("Waiting on its screen: {}", if menu.question.is_empty() { "a choice" } else { menu.question.as_str() });
    if let Some(line) = intake::enqueue_with(inner, id, true, words, Some(Kind::NeedsYou), Vec::new(), Vec::new(), None) {
        if let Some(e) = inner.log.iter_mut().find(|e| e.id == line) {
            e.options = menu.options.clone();
        }
        inner.screen_menus.insert(line, (id.to_string(), menu.clone()));
    }
}

/// The agents that have not taken in his words ([`Inner::not_taking_in`]), each said to be held by its screen,
/// once. Where the screen can be read and shows a menu, he is put the menu itself, with its choices as answers
/// (`route::utterance::screen_menu` takes his pick there).
pub(super) async fn not_taken_in(app: &Arc<App>) {
    let now = now_ms();
    if !app.read().has_not_taking_in(now) {
        return;
    }
    let held: Vec<agent::Agent> = {
        let mut inner = app.change();
        let ids = inner.not_taking_in(now_ms());
        ids.iter().filter_map(|id| inner.find(id).map(|s| s.agent.clone())).collect()
    };
    if held.is_empty() {
        return;
    }
    let read = tokio::task::spawn_blocking(move || held.into_iter().map(|a| (crate::screen::menu_of(&a), a.id)).collect::<Vec<_>>()).await.unwrap_or_default();
    let mut inner = app.change();
    for (menu, id) in read {
        log(format!("{}: has not taken in his words; something on its screen holds it", short_id(&id)));
        let menu = menu.unwrap_or_else(|why| {
            log(format!("{}: its screen could not be read: {why}", short_id(&id)));
            None
        });
        let Some(menu) = menu else {
            intake::enqueue(&mut inner, &id, true, NOT_TAKEN_IN.into(), Some(Kind::Stalled), Vec::new(), None);
            continue;
        };
        put_menu(&mut inner, &id, &menu);
    }
    inner.tell();
}

/// A turn can end with no word from its tool: Claude Code sends no `Stop` when the session is taken from under it
/// (signed in to another account, moved to another device), and an older one none for a turn an error or he
/// ended. Without this the agent shows at work for ever. Once a minute the record of each agent the tower thinks
/// at work is read for where its turn stands ([`crate::adapters::turn`]).
pub(super) async fn settle_loop(app: Arc<App>) {
    let mut seen = HashMap::new();
    let mut missing = HashSet::new();
    let mut states = Vec::new();
    loop {
        tokio::time::sleep(super::tasks::every::SETTLE).await;
        hear_records(&app).await;
        held::check_holders(&app).await;
        remote::wake_queued(&app);
        peers::settle_missing(&app, &mut missing);
        settle(&app, &mut seen).await;
        warn_quiet(&app, now_ms());
        // one that has not been heard from in a while is no longer at work, with nothing else changing: a radio
        // that is looking is told
        let now = {
            let inner = app.read();
            let open = inner.open_ids();
            inner.sessions.iter().map(|s| (s.agent.id.clone(), inner.state_of(s, &open))).collect::<Vec<_>>()
        };
        if now != states {
            states = now;
            app.change().tell();
        }
    }
}

const QUIET_TURN: &str = "No activity recorded for an hour. This turn may be stuck. Check for running jobs before restarting the chat.";

/// Reuse the activity and helper records we just checked. One notice per
/// quiet spell, even if the tower restarts. Never send the task again.
const PREVIOUS_ANSWER: &str = "The last answer belongs to the previous turn. No new activity for five minutes. Check the chat before sending again.";
const NO_RECEIPT: &str = "The agent has not confirmed a message for five minutes. It may already have it. Check the conversation before sending again.";

pub(super) fn warn_quiet(app: &Arc<App>, now: u64) {
    let peer = peers::unconfirmed_since(app);
    let (pending, quiet): (Vec<String>, Vec<String>) = {
        let inner = app.read();
        let open = inner.open_ids();
        let pending = inner.sessions.iter().filter_map(|s| {
            let id = &s.agent.id;
            let sent = inner.mail.unconfirmed_since(id).or_else(|| peer.get(id).copied())?;
            (!s.archived && !s.interrupting && !s.holder_missing && !inner.is_hidden(Some(id))
                && now.saturating_sub(sent) >= 5 * 60 * 1000
                && !inner.log.iter().rev().any(|e| e.notice && e.at >= sent && e.agent.as_deref() == Some(id) && matches!(e.full.as_str(), NO_RECEIPT | PREVIOUS_ANSWER)))
                .then(|| id.clone())
        }).collect();
        let quiet = inner.sessions.iter().filter(|s| {
            !s.archived && !inner.is_hidden(Some(&s.agent.id)) && !s.calling && inner.quiet_turn(s, &open, now)
                && !inner.log.iter().rev().any(|e| e.notice && e.agent.as_deref() == Some(&s.agent.id)
                    && e.at >= s.active_at.max(s.helper_at) && (e.full == QUIET_TURN || e.full == PREVIOUS_ANSWER))
        }).map(|s| s.agent.id.clone()).collect();
        (pending, quiet)
    };
    if pending.is_empty() && quiet.is_empty() {
        return;
    }
    let mut inner = app.change();
    for id in pending {
        intake::enqueue(&mut inner, &id, true, NO_RECEIPT.into(), Some(Kind::Fyi), Vec::new(), None);
    }
    for id in quiet {
        intake::enqueue(&mut inner, &id, true, QUIET_TURN.into(), Some(Kind::Fyi), Vec::new(), None);
    }
    inner.tell();
}

/// What the record of each agent that could be at work says of whether it is doing anything: when it and its
/// helpers' records were last written, and whether a tool call in it is open ([`crate::adapters::heard`]).
pub(super) async fn hear_records(app: &Arc<App>) {
    let looked_at: Vec<agent::Agent> = {
        let inner = app.read();
        inner.sessions.iter().filter(|s| !s.waiting || s.helpers > 0).map(|s| {
            let mut a = s.agent.clone();
            if !a.meta.contains_key("transcript") && !a.meta.contains_key("session")
                && let Some(native) = inner.held.iter().find(|k| k.id == s.agent.id).and_then(|k| k.session.as_deref())
            {
                a.meta.insert("session".into(), serde_json::Value::String(native.to_string()));
            }
            a
        }).collect()
    };
    let read = tokio::task::spawn_blocking(move || looked_at.into_iter().map(|a| (crate::adapters::heard(&a), a.id, a.pid)).collect::<Vec<_>>()).await.unwrap_or_default();
    let mut inner = app.change();
    let mut changed = false;
    for (heard, id, pid) in read {
        let Some(s) = inner.session(&id).filter(|s| s.agent.pid == pid) else { continue };
        s.active_at = s.active_at.max(heard.written.unwrap_or_default()).max(heard.helpers.unwrap_or_default());
        s.helper_at = s.helper_at.max(heard.helpers.unwrap_or_default());
        s.calling = heard.calling;
        if !s.waiting && let Some(doing) = heard.doing && s.doing.as_deref() != Some(doing.as_str()) {
            s.doing = Some(doing);
            changed = true;
        }
    }
    if changed {
        inner.tell();
    }
}

/// A transcript ending must belong to the same process and uninterrupted turn at both looks.
pub(super) type TurnLook = (crate::adapters::Turn, Option<u32>, u64, u64);

/// One look at the agents at work, `seen` holding what the look before found. One whose record said its turn
/// ended at both looks, and that is at work still, has its turn ended as its record says: a minute is long
/// enough for any word its tool was still to send. One with a tool call still running never reads ended, however
/// long the call runs.
pub(super) async fn settle(app: &Arc<App>, seen: &mut HashMap<String, TurnLook>) {
    let working: Vec<_> = app.read().sessions.iter().filter(|s| !s.waiting && !s.holder_missing)
        .map(|s| (s.agent.clone(), s.turn_ends, s.active_at)).collect();
    seen.retain(|id, _| working.iter().any(|(a, _, _)| &a.id == id));
    let read = tokio::task::spawn_blocking(move || working.into_iter().map(|(a, ends, active)| {
        ((crate::adapters::turn(&a), a.pid, ends, active), a)
    }).collect::<Vec<_>>()).await.unwrap_or_default();
    for (look, agent) in read {
        let before = seen.insert(agent.id.clone(), look);
        let (crate::adapters::Turn::Ended(ended), pid, ends, active) = look else { continue };
        if before != Some(look) { continue; }
        seen.remove(&agent.id);
        // what it said as it ended is in its record: he hears it as he would have from its tool. The record's
        // id for the answer goes with it, so its tool's own word of that turn, coming late, is not a second one.
        let read = agent.clone();
        let closing = if ended == agent::TurnEnded::Unsaid { tokio::task::spawn_blocking(move || crate::adapters::closing(&read)).await.ok().flatten() } else { None };
        let event = match closing {
            Some(closing) => agent::Event::Said { text: closing.text, kind: None, turn: closing.turn },
            // one that failed: why, as its record says, for him to be told
            None if ended == agent::TurnEnded::Failed => {
                let read = agent.clone();
                let failed = tokio::task::spawn_blocking(move || crate::adapters::failed(&read)).await.unwrap_or_default();
                agent::Event::Stopped { why: failed.words, ended: Some(ended), failure: failed.failure, resets: failed.resets }
            }
            None => agent::Event::Stopped { why: None, ended: Some(ended), failure: None, resets: None },
        };
        if !app.read().find(&agent.id).is_some_and(|s| !s.waiting && !s.holder_missing
            && s.agent.pid == pid && s.turn_ends == ends && s.active_at == active) {
            continue;
        }
        // A transcript can still end at the answer we already took while the
        // next prompt waits. Never describe that old answer as a new ending.
        if let agent::Event::Said { turn: Some(turn), .. } = &event {
            let mut inner = app.change();
            let Some(s) = inner.find(&agent.id) else { continue };
            if s.turn.as_ref() == Some(turn) {
                let last = s.active_at.max(s.helper_at);
                if s.agent.deliver == Some(Deliver::Held) && !s.waiting && !s.interrupting && !s.holder_missing
                    && !s.archived && !s.calling && s.helpers == 0 && s.subagents == 0 && s.at_keyboard.is_none()
                    && !inner.is_hidden(Some(&agent.id)) && !inner.restarting.contains(&agent.id)
                    && last != 0 && now_ms().saturating_sub(last) >= 5 * 60 * 1000
                    && inner.state_of(s, &inner.open_ids()) == AgentState::Working
                    && !inner.log.iter().rev().any(|e| e.notice && e.agent.as_ref() == Some(&agent.id)
                        && e.at >= last && matches!(e.full.as_str(), PREVIOUS_ANSWER | NO_RECEIPT | QUIET_TURN))
                {
                    intake::enqueue(&mut inner, &agent.id, true, PREVIOUS_ANSWER.into(), Some(Kind::Fyi), Vec::new(), None);
                    inner.tell();
                }
                continue;
            }
        }
        log(format!("{}: its turn ended with no word from its tool ({ended:?})", short_id(&agent.id)));
        if let Err(e) = intake::take(app, agent::AgentEvent::new(agent, event)) {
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
        intake::take(&app, ev(&esc, Event::Stopped { why: None, ended: Some(TurnEnded::Interrupted), failure: None, resets: None })).unwrap();
        assert!(waiting(&app, "esc"));
        // one that went back to work before the second look is left to it
        let done = app.read().find("done").unwrap().agent.clone();
        intake::take(&app, ev(&done, Event::Working)).unwrap();
        settle(&app, &mut seen).await;
        assert!(!waiting(&app, "done"), "it read ended once since it went back to work");
    }

    #[tokio::test]
    async fn terminal_record_a_new_turn_needs_two_observations_of_its_own() {
        let app = crate::tower::http::tests::app("turn-look");
        let a = at_work(&app, "switch", "api-error.jsonl");
        let mut seen = HashMap::new();
        settle(&app, &mut seen).await;
        intake::take(&app, ev(&a, Event::Stopped { why: None, ended: Some(TurnEnded::Interrupted), failure: None, resets: None })).unwrap();
        intake::take(&app, ev(&a, Event::Working)).unwrap();
        settle(&app, &mut seen).await;
        assert!(!waiting(&app, "switch"));
        assert!(said(&app, "switch").is_empty());
    }

    /// What an agent has said to him, oldest first.
    fn said(app: &Arc<App>, id: &str) -> Vec<String> {
        app.read().log.iter().filter(|e| !e.his && e.agent.as_deref() == Some(id)).map(|e| e.full.clone()).collect()
    }

    /// Claude Code's Stop did not reach the tower in time (its hook ran past its limit on a loaded computer): the
    /// turn's last answer is taken from the transcript when the turn is settled, as the one line the Stop would
    /// have been. The Stop coming after all, with the same answer's id, is not a second line; his next turn's is.
    #[tokio::test]
    async fn a_turn_settled_by_its_record_says_what_it_said_once_however_late_its_tool_says_so() {
        let app = crate::tower::http::tests::app("settle-said");
        let agent = at_work(&app, "late", "said.jsonl");
        let mut seen = HashMap::new();
        settle(&app, &mut seen).await;
        assert!(said(&app, "late").is_empty() && !waiting(&app, "late"));
        settle(&app, &mut seen).await;
        assert!(waiting(&app, "late"));
        assert_eq!(said(&app, "late"), ["The cart is tidy.\n\nAll 31 tests pass."]);
        // the hook that was slow arrives: the same turn, by the id its transcript has for the answer
        let stop = |turn: &str, text: &str| ev(&agent, Event::Said { text: text.into(), kind: None, turn: Some(turn.into()) });
        intake::take(&app, stop("msg_01last", "All 31 tests pass.")).unwrap();
        assert_eq!(said(&app, "late").len(), 1);
        assert!(waiting(&app, "late"));
        // the turn after it is another
        intake::take(&app, ev(&agent, Event::Working)).unwrap();
        intake::take(&app, stop("msg_02next", "Shipped.")).unwrap();
        assert_eq!(said(&app, "late").len(), 2);
    }

    #[tokio::test]
    async fn terminal_record_previous_answer_never_ends_the_next_held_turn_or_repeats_its_warning() {
        let app = crate::tower::http::tests::app("previous-answer");
        let a = at_work(&app, "busy", "said.jsonl");
        let mut seen = HashMap::new();
        settle(&app, &mut seen).await;
        settle(&app, &mut seen).await;
        assert!(waiting(&app, "busy"));
        intake::take(&app, ev(&a, Event::Working)).unwrap();
        {
            let mut inner = app.change();
            let s = inner.session("busy").unwrap();
            s.agent.deliver = Some(Deliver::Held);
            s.active_at = now_ms() - 6 * MINUTE;
            s.helper_at = 0;
            s.interrupting = true;
        }
        for _ in 0..4 { settle(&app, &mut seen).await; }
        assert!(!waiting(&app, "busy"));
        assert_eq!(said(&app, "busy").len(), 1);
        app.change().session("busy").unwrap().interrupting = false;
        for _ in 0..6 { settle(&app, &mut seen).await; }
        assert_eq!(said(&app, "busy").iter().filter(|s| *s == PREVIOUS_ANSWER).count(), 1);
        assert!(!waiting(&app, "busy"));
        assert_eq!(app.read().find("busy").unwrap().turn_ends, 1);
    }

    /// What the roster says of one agent at `at` (milliseconds since 1970).
    fn state_at(app: &Arc<App>, id: &str, at: u64) -> AgentState {
        let inner = app.read();
        inner.state_at(inner.find(id).unwrap(), &HashSet::new(), at)
    }

    const MINUTE: u64 = 60 * 1000;

    /// The subagents the roster counts are only those at work: the ones its turn waits on, and those in the
    /// background while one was heard from lately; none for an agent not at work itself.
    #[tokio::test]
    async fn only_subagents_at_work_are_counted() {
        let app = crate::tower::http::tests::app("subagents-at-work");
        let agent = agent::Agent { cwd: Some("/x/shop".into()), ..crate::adapters::agent_with("a", "claude-code") };
        intake::take(&app, ev(&agent, Event::Checkin)).unwrap();
        intake::take(&app, ev(&agent, Event::Working)).unwrap();
        let counted = |at: u64| {
            let inner = app.read();
            let s = inner.find("a").unwrap();
            inner.subagents_at(s, inner.state_at(s, &HashSet::new(), at), at)
        };
        for _ in 0..3 {
            intake::take(&app, ev(&agent, Event::Subagent { done: false, what: "look".into() })).unwrap();
        }
        intake::take(&app, ev(&agent, Event::Subagent { done: true, what: "look".into() })).unwrap();
        let heard = app.read().find("a").unwrap().helper_at;
        assert_eq!(counted(heard), 2, "two still running in its turn");
        // its turn is over: the ones it waited on are done, and two it left in the background count while heard from
        intake::take(&app, ev(&agent, Event::Said { text: "On it.".into(), kind: None, turn: None })).unwrap();
        {
            let mut inner = app.change();
            let s = inner.session("a").unwrap();
            s.helpers = 2;
            s.helper_at = heard;
        }
        assert_eq!(counted(heard + MINUTE), 2);
        // not heard from for sixteen minutes: they are only there, and count for nothing
        assert_eq!(counted(heard + 16 * MINUTE), 0);
    }

    /// An agent is at work only while something is happening: a tool call open however long it runs, or anything
    /// heard from it in the last fifteen minutes. A turn its tool never said was over is not work by itself, and
    /// it is at work again the moment it is heard from.
    #[tokio::test]
    async fn an_agent_is_at_work_only_while_a_call_is_open_or_it_was_heard_from_lately() {
        let app = crate::tower::http::tests::app("active-lately");
        let agent = agent::Agent { cwd: Some("/x/shop".into()), ..crate::adapters::agent_with("a", "claude-code") };
        intake::take(&app, ev(&agent, Event::Checkin)).unwrap();
        intake::take(&app, ev(&agent, Event::Working)).unwrap();
        let heard = app.read().find("a").unwrap().active_at;
        assert_ne!(heard, 0, "its turn begun is work");
        assert_eq!(state_at(&app, "a", heard + 14 * MINUTE), AgentState::Working);
        // its turn never ended, nothing was heard for sixteen minutes, nothing is open: idle, not asking
        assert_eq!(state_at(&app, "a", heard + 16 * MINUTE), AgentState::Idle);
        // a call with no result yet: a long build is work, an hour on
        app.change().session("a").unwrap().calling = true;
        assert_eq!(state_at(&app, "a", heard + 60 * MINUTE), AgentState::Working);
        app.change().session("a").unwrap().calling = false;
        // heard from again: at work at once
        app.change().session("a").unwrap().active_at = heard - 60 * MINUTE;
        assert_eq!(state_at(&app, "a", now_ms()), AgentState::Idle);
        intake::take(&app, ev(&agent, Event::Activity { commentary: false, text: "Running the tests".into() })).unwrap();
        assert_eq!(state_at(&app, "a", now_ms()), AgentState::Working);
        // what the tower or a listing says of it is not work: it being there, its model
        app.change().session("a").unwrap().active_at = heard - 60 * MINUTE;
        intake::take(&app, ev(&agent, Event::Checkin)).unwrap();
        intake::take(&app, ev(&agent, Event::Model { name: "Opus".into(), effort: None })).unwrap();
        assert_eq!(state_at(&app, "a", now_ms()), AgentState::Idle);
    }

    #[tokio::test]
    async fn unconfirmed_mail_warns_once_without_resending_or_claiming_success() {
        let app = crate::tower::http::tests::app("unconfirmed-chat");
        let agent = agent::Agent { cwd: Some("/x/shop".into()), deliver: Some(agent::Deliver::Held), ..crate::adapters::agent_with("h", "test") };
        intake::take(&app, ev(&agent, Event::Checkin)).unwrap();
        let sent = {
            let mut inner = app.change();
            let session = inner.session("h").unwrap();
            session.waiting = true;
            session.queue.push(Queued { line: "line".into(), words: "Check the result.".into() });
            inner.reserve_mail("h", "receipt").unwrap();
            inner.mail.unconfirmed_since("h").unwrap()
        };
        let count = || app.read().log.iter().filter(|e| e.notice && e.full == NO_RECEIPT).count();
        warn_quiet(&app, sent + 5 * MINUTE - 1);
        assert_eq!(count(), 0);
        warn_quiet(&app, sent + 5 * MINUTE);
        warn_quiet(&app, sent + 6 * MINUTE);
        assert_eq!(count(), 1);
        let mut inner = app.change();
        assert!(inner.reserve_mail("h", "retry").is_none());
        assert!(!inner.accept_mail("other", "receipt", sent + 7 * MINUTE));
        assert!(inner.accept_mail("h", "receipt", sent + 7 * MINUTE));
    }

    #[tokio::test]
    async fn a_managed_worker_needs_sign_in_then_finishes_on_the_same_session() {
        use airband_core::failure::{AccountProblem, Failure};
        let app = crate::tower::http::tests::app("worker-sign-in");
        let worker = agent::Agent { cwd: Some("/x/shop".into()), deliver: Some(agent::Deliver::Held), ..crate::adapters::agent_with("w", "test") };
        let take = |event| intake::take(&app, ev(&worker, event)).unwrap();
        take(Event::Checkin);
        app.change().reporting.insert("w".into(), crate::tower::state::Reporting { worker: "worker".into(), lead: "lead".into() });
        take(Event::Working);
        take(Event::Stopped { why: Some(crate::hold::SIGN_IN.into()), ended: Some(TurnEnded::Failed), failure: Some(Failure::SignIn), resets: None });
        {
            let inner = app.read();
            let s = inner.find("w").unwrap();
            assert!(s.waiting);
            assert_eq!(inner.state_of(s, &inner.open_ids()), AgentState::Asking);
            assert_eq!(inner.last_said("w").unwrap().account, Some(AccountProblem::SignIn));
        }
        // The owner explicitly retries. A fresh check-in by itself is not a result.
        take(Event::Checkin);
        take(Event::Working);
        take(Event::Said { text: "Task complete.".into(), kind: None, turn: Some("second".into()) });
        let inner = app.read();
        assert_eq!(inner.reporting["w"].lead, "lead");
        assert!(inner.find("w").unwrap().waiting);
        assert_eq!(inner.log.iter().filter(|e| e.agent.as_deref() == Some("w") && e.full == "Task complete.").count(), 1);
    }

    #[tokio::test]
    async fn a_worker_with_an_open_question_is_asking_even_during_a_turn() {
        let app = crate::tower::http::tests::app("open-worker-question");
        let agent = agent::Agent { cwd: Some("/x/shop".into()), deliver: Some(agent::Deliver::Held), ..crate::adapters::agent_with("h", "claude-code") };
        intake::take(&app, ev(&agent, Event::Checkin)).unwrap();
        intake::take(&app, ev(&agent, Event::Working)).unwrap();
        let mut inner = app.change();
        let id = intake::enqueue_with(&mut inner, "h", true, "Which account?".into(), Some(Kind::NeedsYou), Vec::new(), Vec::new(), None).unwrap();
        let s = inner.find("h").unwrap();
        assert!(!s.waiting);
        let open = inner.open_ids();
        assert!(open.contains(&id));
        assert_eq!(inner.state_of(s, &open), AgentState::Asking);
        assert_eq!(inner.state_of(s, &Default::default()), AgentState::Working);
    }

    #[tokio::test]
    async fn silence_warns_once_without_releasing_the_turn_or_replaying_work() {
        let app = crate::tower::http::tests::app("quiet-held");
        let agent = agent::Agent { cwd: Some("/x/shop".into()), deliver: Some(agent::Deliver::Held), ..crate::adapters::agent_with("h", "claude-code") };
        intake::take(&app, ev(&agent, Event::Checkin)).unwrap();
        intake::take(&app, ev(&agent, Event::Working)).unwrap();
        let now = now_ms();
        let hour = 60 * MINUTE;
        app.change().session("h").unwrap().active_at = now - hour;
        let count = || app.read().log.iter().filter(|e| e.notice && e.full == QUIET_TURN).count();
        warn_quiet(&app, now - 1);
        assert_eq!(count(), 0);
        app.change().session("h").unwrap().helper_at = now;
        warn_quiet(&app, now);
        assert_eq!(count(), 0);
        app.change().session("h").unwrap().helper_at = 0;
        warn_quiet(&app, now);
        warn_quiet(&app, now + MINUTE);
        assert_eq!(count(), 1);
        assert!(app.read().stalled().is_empty());
        assert!(!app.read().find("h").unwrap().waiting);
        let roster = || {
            let inner = app.read();
            inner.roster_entries(&held::Holding::of(&app.cfg())).into_iter().find(|r| r.id.as_str() == "h").unwrap().state
        };
        assert_eq!(roster(), AgentState::Stalled);
        app.change().session("h").unwrap().calling = true;
        assert_eq!(roster(), AgentState::Working);
        app.change().session("h").unwrap().calling = false;
        intake::take(&app, ev(&agent, Event::Activity { commentary: false, text: "Testing".into() })).unwrap();
        assert_eq!(roster(), AgentState::Working);
    }

    #[tokio::test]
    async fn an_open_tool_call_or_sleep_suppresses_the_quiet_turn_alarm() {
        let app = crate::tower::http::tests::app("quiet-calling");
        let agent = agent::Agent { cwd: Some("/x/shop".into()), deliver: Some(agent::Deliver::Held), ..crate::adapters::agent_with("h", "claude-code") };
        intake::take(&app, ev(&agent, Event::Checkin)).unwrap();
        intake::take(&app, ev(&agent, Event::Working)).unwrap();
        let now = now_ms();
        {
            let mut inner = app.change();
            let s = inner.session("h").unwrap();
            s.active_at = now - 2 * 60 * MINUTE;
            s.calling = true;
        }
        let count = || app.read().log.iter().filter(|e| e.notice && e.full == QUIET_TURN).count();
        warn_quiet(&app, now);
        assert_eq!(count(), 0);
        // Once the call is no longer open (e.g. overdue sleep or stalled turn), the alarm fires.
        app.change().session("h").unwrap().calling = false;
        warn_quiet(&app, now);
        assert_eq!(count(), 1);
    }

    /// A turn the tower runs itself is going until it says it is over, however quiet it is.
    #[tokio::test]
    async fn a_held_agent_is_at_work_while_the_turn_the_tower_runs_is_going() {
        let app = crate::tower::http::tests::app("active-held");
        let agent = agent::Agent { cwd: Some("/x/shop".into()), deliver: Some(agent::Deliver::Held), ..crate::adapters::agent_with("h", "claude-code") };
        intake::take(&app, ev(&agent, Event::Checkin)).unwrap();
        intake::take(&app, ev(&agent, Event::Working)).unwrap();
        assert_eq!(state_at(&app, "h", now_ms() + 120 * MINUTE), AgentState::Working);
        intake::take(&app, ev(&agent, Event::Stopped { why: None, ended: None, failure: None, resets: None })).unwrap();
        assert_eq!(state_at(&app, "h", now_ms()), AgentState::Idle);
    }

    /// Helpers running in the background after its turn are not work by themselves: it is at work only while one
    /// is heard from (one finishing, or its record written) in the last fifteen minutes. One whose process has
    /// gone is let go, helpers and all.
    #[tokio::test]
    async fn helpers_after_its_turn_are_work_only_while_they_are_heard_from() {
        let app = crate::tower::http::tests::app("helpers-running");
        let agent = agent::Agent { cwd: Some("/x/shop".into()), pid: Some(4_000_001), ..crate::adapters::agent_with("lead", "claude-code") };
        intake::take(&app, ev(&agent, Event::Checkin)).unwrap();
        intake::take(&app, ev(&agent, Event::Working)).unwrap();
        intake::take(&app, ev(&agent, Event::Said { text: "Two helpers are on it.".into(), kind: None, turn: None })).unwrap();
        // told as its turn ends: they are there, and none has been heard from
        intake::take(&app, ev(&agent, Event::Helpers { running: 2 })).unwrap();
        assert_eq!(state_at(&app, "lead", now_ms()), AgentState::Idle);
        // one finished: the other is heard at work, for fifteen minutes
        intake::take(&app, ev(&agent, Event::Helpers { running: 1 })).unwrap();
        let heard = app.read().find("lead").unwrap().helper_at;
        assert_eq!(state_at(&app, "lead", heard + 2 * MINUTE), AgentState::Working);
        assert_eq!(state_at(&app, "lead", heard + 16 * MINUTE), AgentState::Idle);
        // the last one's record written two minutes ago: at work
        app.change().session("lead").unwrap().helper_at = now_ms() - 2 * MINUTE;
        assert_eq!(state_at(&app, "lead", now_ms()), AgentState::Working);
        intake::take(&app, ev(&agent, Event::Helpers { running: 0 })).unwrap();
        assert_eq!(state_at(&app, "lead", now_ms()), AgentState::Idle);
        // its process ended with a helper still running: it is gone
        intake::take(&app, ev(&agent, Event::Helpers { running: 1 })).unwrap();
        let looked = state::Looked { ended: HashSet::from([4_000_001]), ..Default::default() };
        app.change().reap(&looked);
        assert!(app.read().find("lead").is_none());
    }

    /// What a Claude Code session's transcript says is taken at each look: a call with no result yet keeps it at
    /// work however long it runs, and a turn that read ended leaves it idle once it has been quiet a while.
    #[tokio::test]
    async fn its_record_says_whether_a_call_is_open_and_when_it_was_last_written() {
        let app = crate::tower::http::tests::app("active-record");
        at_work(&app, "long", "long-tool.jsonl");
        at_work(&app, "done", "ended.jsonl");
        hear_records(&app).await;
        let s = |id: &str| app.read().find(id).unwrap().clone();
        assert!(s("long").calling && !s("done").calling);
        assert_eq!(state_at(&app, "long", now_ms() + 60 * MINUTE), AgentState::Working);
        assert_eq!(state_at(&app, "done", now_ms() + 60 * MINUTE), AgentState::Idle);
    }
}
