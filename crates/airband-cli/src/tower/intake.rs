//! Agents → tower. One `airband.agent/1` event at a time: who is on the radio, what they last said, and what is
//! now stale. Nothing here talks to a model; a message is only recorded and queued.
use super::*;
use airband_core::radio::Note;

/// Take in one event of an agent's, and set going what follows from it. The one way in, for an event that
/// came over HTTP and for one a watcher inside the tower saw. Call it where a runtime can be reached.
pub(super) fn take(app: &Arc<App>, ev: AgentEvent) -> Result<(), Refused> {
    take_with_fragment(app, ev, None)
}

fn take_with_fragment(app: &Arc<App>, mut ev: AgentEvent, fragment: Option<String>) -> Result<(), Refused> {
    // a report its reporter sent again (it did not hear the tower take it in time) is the same report
    if !crate::lock::held(&app.events_taken).first_time(&ev.id) {
        return Ok(());
    }
    // what a turn said is taken once, whichever of its tool's ways of saying it came first
    if let Event::Said { turn: Some(turn), .. } = &ev.event
        && app.read().find(&ev.agent.id).is_some_and(|s| s.turn.as_ref() == Some(turn))
    {
        // A duplicate must not release the turn that followed it.
        return Ok(());
    }
    // Strip known tool-emitted boilerplate warnings (e.g. local diagnostic DB locks) before failure matching or chat display.
    if !crate::adapters::scrub_event(&ev.agent.harness, &mut ev.event) {
        return Ok(());
    }
    // A limit notice must not complete a teammate's task or a scheduled run as a success.
    if ev.agent.deliver == Some(Deliver::Held)
        && let Some(failure) = crate::adapters::held_failure(&ev.agent.harness, &ev.event)
    {
        ev.event = failure;
    }
    // Let the holder finish posting its event before asking it to close.
    if let Event::Stopped { failure: Some(airband_core::failure::Failure::UsageLimit), ended: Some(airband_core::agent::TurnEnded::Failed), resets, .. } = &ev.event {
        let auto = app.cfg().auto_switch_accounts && crate::adapters::has_logins(&ev.agent.harness);
        if ev.agent.deliver == Some(Deliver::Held) && ev.agent.pid.is_some()
            && app.read().kept_held(&ev.agent.id).is_some()
            && (crate::adapters::launch_login(&ev.agent.harness).is_some() || auto)
        {
            let tower = app.clone();
            let resets = resets.clone();
            app.tasks.now("check the account after a limit", async move {
                if !held::resume_after_limit(&tower, &ev.agent, resets.as_ref()).await
                    && let Err(why) = finish_event(&tower, ev, fragment)
                {
                    log(format!("could not report a usage limit: {why}"));
                }
            });
            return Ok(());
        }
        if auto {
            let tower = app.clone();
            let harness = ev.agent.harness.clone();
            let resets = resets.clone();
            app.tasks.now("auto-switch account after a limit", async move {
                let _ = accounts::auto_switch_on_limit(&tower, &harness, None, resets.as_ref()).await;
            });
        }
    }
    finish_event(app, ev, fragment)
}

fn finish_event(app: &Arc<App>, ev: AgentEvent, fragment: Option<String>) -> Result<(), Refused> {
    // A delayed terminal report belongs to its original holder. A replacement
    // may already own a different scheduled turn under the same session id.
    if ev.agent.deliver == Some(Deliver::Held)
        && matches!(ev.event, Event::Stopped { .. } | Event::Said { .. } | Event::Signoff)
        && let Some(pid) = ev.agent.pid
        && app.read().find(&ev.agent.id).is_some_and(|s| s.agent.deliver == Some(Deliver::Held) && s.agent.pid.is_some_and(|current| current != pid))
    {
        return Ok(());
    }
    // on some of an agent's reports the tower looks at whether it is in the right team
    let reported = matches!(ev.event, Event::Said { .. }).then(|| ev.agent.id.clone());
    let spoke = matches!(ev.event, Event::Said { .. } | Event::Notice { .. }).then(|| ev.agent.id.clone());
    // its turn is over, with or without words
    let ended = matches!(ev.event, Event::Said { .. } | Event::Stopped { .. }).then(|| ev.agent.id.clone());
    // how it ended, for a message from another computer that it was answering
    use airband_core::agent::TurnEnded;
    let stopping = ended.is_some() && app.read().find(&ev.agent.id).is_some_and(|s| s.interrupting);
    let cancelled = match &ev.event {
        Event::Stopped { ended: Some(TurnEnded::Failed | TurnEnded::Disconnected), .. } => false,
        Event::Stopped { ended: Some(TurnEnded::Interrupted), .. } => true,
        _ => stopping,
    };
    let interrupted = cancelled || stopping || matches!(ev.event, Event::Stopped { ended: Some(TurnEnded::Disconnected), .. });
    let turn_end = match &ev.event {
        _ if interrupted => Some(peers::TurnEnd::Stopped { failed: true }),
        Event::Said { text, .. } => Some(peers::TurnEnd::Said(text.clone())),
        Event::Stopped { why, ended, .. } => Some(peers::TurnEnd::Stopped { failed: why.as_deref().is_some_and(|w| !w.trim().is_empty()) || *ended == Some(airband_core::agent::TurnEnded::Failed) }),
        _ => None,
    };
    // and for a schedule's run it started
    let (said, failed_why) = match &ev.event {
        Event::Stopped { why, ended: Some(TurnEnded::Failed | TurnEnded::Disconnected), .. } => {
            (None, Some(why.clone().filter(|w| !w.trim().is_empty()).unwrap_or_else(|| "The turn failed or disconnected.".into())))
        }
        _ if interrupted => (None, Some("The turn was interrupted.".to_string())),
        Event::Said { text, .. } => (Some(text.clone()), None),
        Event::Stopped { why, .. } => (None, why.clone().filter(|w| !w.trim().is_empty())),
        _ => (None, None),
    };
    let id = ev.id.clone();
    let ev_agent = ev.agent.id.clone();
    let signed_off = ev.event == Event::Signoff;
    let wedged_acp = ev.agent.deliver == Some(Deliver::Held)
        && matches!(&ev.event, Event::Stopped { why: Some(w), .. } if w == crate::acp::UNCONFIRMED_WHY || w == crate::acp::CANCEL_STUCK_WHY);
    if let Err(why) = on_event_with_fragment(app, ev, fragment) {
        // refused, so not taken: the same report sent again is tried again, not passed over as done
        crate::lock::held(&app.events_taken).forget(&id);
        return Err(why);
    }
    // at the end of a turn, the title its tool made for the session by itself, where its row says it keeps them
    if let Some(agent) = ended.clone() {
        let found = {
            let inner = app.read();
            inner.find(&agent).map(|s| (s.agent.harness.clone(), inner.kept_held(&agent).and_then(|k| k.session).unwrap_or_else(|| agent.clone())))
        };
        if let Some((harness, session)) = found.filter(|(h, _)| crate::adapters::tool_row(h).is_some_and(|t| t.said(airband_core::catalog::ToolKey::Titles).is_some())) {
            let app2 = app.clone();
            app.tasks.now("the title its tool made", async move {
                let Ok(Some(title)) = tokio::task::spawn_blocking(move || crate::adapters::titles::made(&harness, &session)).await else { return };
                let mut inner = app2.change();
                if inner.take_made_title(&agent, &title) {
                    inner.tell();
                }
            });
        }
    }
    // With a phone that can be woken and nobody reading the chat, what it said is read now: whether it
    // deserves a notification is not known until then. With a radio reading, that radio's own request
    // has it read.
    if let Some(id) = spoke.filter(|_| app.push.any()) {
        let unread: Vec<Entry> = {
            let inner = app.read();
            // the last thing this agent said, which is what was just recorded, if nobody has read it yet
            inner.log.iter().rev().find(|e| e.agent.as_deref() == Some(id.as_str())).filter(|e| app.readers.load(std::sync::atomic::Ordering::SeqCst) == 0 && e.short.is_none()).cloned().into_iter().collect()
        };
        judge_later(app, unread);
    }
    // a held agent that signed off is let go once its holder is seen gone, and kept while it still runs
    if signed_off && {
        let inner = app.read();
        inner.kept_held(&ev_agent).is_some() || inner.find(&ev_agent).is_some_and(|s| s.agent.deliver == Some(Deliver::Held))
    } {
        let (app2, agent) = (app.clone(), ev_agent.clone());
        app.tasks.now("a held agent signed off", async move { held::signed_off(&app2, &agent).await });
    }
    // a held agent he took back: its held copy is ended once it is between turns, and what waited for that copy
    // goes to his terminal once it can
    let agent = ev_agent;
    if app.read().held.iter().any(|k| k.back.is_some_and(|b| !b.busy && !b.ending)) {
        let app2 = app.clone();
        app.tasks.now("ending held copies of agents taken back", async move { held::end_copies(&app2).await });
    }
    // and what waited while it was on a choice at its keyboard goes once it has moved on, never into the choice
    if app.read().find(&agent).is_some_and(|s| !s.queue.is_empty() && s.at_keyboard.is_none() && s.agent.deliver.as_ref().is_some_and(|d| *d != Deliver::Held)) {
        let (app2, agent) = (app.clone(), agent.clone());
        app.tasks.now("words that waited for an agent taken back", async move { held::pass_on(&app2, &agent).await });
    }
    if ended.is_some() {
        remote::wake(app, &agent);
    }
    if let (Some(id), Some(end)) = (&ended, turn_end) {
        schedules::turn_ended(app, id, said.as_deref(), failed_why.as_deref(), cancelled);
        if wedged_acp {
            let (app2, id2) = (app.clone(), id.clone());
            app.tasks.now("retiring a wedged holder", async move {
                held::retire_wedged(&app2, &id2).await;
                peers::turn_ended(&app2, &id2, end);
            });
        } else {
            peers::turn_ended(app, id, end);
        }
    }
    if let Some(id) = reported.filter(|id| app.read().find(id).is_some_and(|s| place::due(s.reports))) {
        app.tasks.now("where an agent works", place::look(app.clone(), id));
    }
    Ok(())
}

/// How long the name of an agent's model or effort may be.
const MODEL_LONGEST: usize = 32;
/// How many pictures an agent touched are held for what it says next: one working through a folder of
/// screenshots has only its latest worth keeping.
const PICTURES_HELD: usize = 12;

/// The ids of the events lately taken in, the newest last. Enough to cover a reporter sending one again after
/// a timeout or from its kept folder; an event without an id is never taken for another.
#[derive(Default)]
pub(super) struct Taken {
    order: std::collections::VecDeque<String>,
    ids: HashSet<String>,
}

impl Taken {
    const MOST: usize = 2000;
    /// An event that was refused: it was not taken, and one sent again with its id is taken in.
    pub(super) fn forget(&mut self, id: &str) {
        if self.ids.remove(id) {
            self.order.retain(|o| o != id);
        }
    }
    /// Whether this is the first time the event with this id is seen; it is remembered from now on.
    pub(super) fn first_time(&mut self, id: &str) -> bool {
        if id.is_empty() {
            return true;
        }
        if !self.ids.insert(id.to_string()) {
            return false;
        }
        self.order.push_back(id.to_string());
        if self.order.len() > Self::MOST
            && let Some(old) = self.order.pop_front()
        {
            self.ids.remove(&old);
        }
        true
    }
}

/// Why an event a tool sent was not taken.
#[derive(Debug)]
pub(super) enum Unrecorded {
    /// It could not be written down, so it is not acted on: its tool keeps it and sends it again.
    NotWritten,
    /// It is written down, and it is in a version of the agent protocol this build does not read: which side
    /// is older.
    OtherVersion(Option<airband_core::schema::Older>),
    /// It is written down, and it is not an `airband.agent/1` event this build can read: why, as the reader
    /// said.
    NotAnEvent(String),
    /// It is written down and read, and could not be taken.
    Refused(Refused),
}

/// An agent's event, as its tool sent it. It is written down exactly as it arrived before anything is made of
/// it, so an event this build cannot read is still on record for one that can; then it is read and taken. An
/// event its tool's own hook reported says this session's hooks report.
pub(super) async fn record(app: &Arc<App>, raw: Value) -> Result<(), Unrecorded> {
    if raw.get("via").and_then(Value::as_str) == Some("hook")
        && raw.pointer("/agent/harness").and_then(Value::as_str).is_some_and(|h| !app.read().follows_tool(h))
    {
        return Ok(());
    }
    let written = {
        let raw = raw.clone();
        app.db(move |store| store.event(&raw)).await
    };
    written.map_err(|_| Unrecorded::NotWritten)?;
    // the version is read before the rest, so a tool of another version is told which side to update
    let said = agent::SPEAKS.read(raw.get("schema").and_then(Value::as_str).unwrap_or_default());
    if !matches!(said, airband_core::schema::Said::Speaks(_)) {
        return Err(Unrecorded::OtherVersion(agent::SPEAKS.older(&said)));
    }
    let unmarked = raw.pointer("/event/commentary").is_none();
    let mut ev: AgentEvent = serde_json::from_value(raw).map_err(|e| Unrecorded::NotAnEvent(e.to_string()))?;
    let from = ev.agent.id.clone();
    let by_hook = ev.via == Some(airband_core::agent::Via::Hook);
    // an event with a picture is slow to take in (the picture is shrunk); the other requests must not wait behind it
    tokio::task::block_in_place(|| {
        let mut fragment = None;
        if unmarked && !by_hook && ev.agent.deliver == Some(Deliver::Held)
            && let Event::Activity { text, commentary } = &mut ev.event
            && !text.is_empty()
            && let Some(recover) = crate::adapters::recover_update(&ev.agent.harness)
        {
            // Read only the tower's own session, outside the state lock.
            let (session, previous) = {
                let inner = app.read();
                (inner.kept_held(&from).and_then(|k| k.session), inner.find(&from).and_then(|s| s.doing.clone()))
            };
            if let Some(full) = session.and_then(|s| recover(&s, text, previous.as_deref())) {
                // The holder may repeat only the last part as its final answer.
                if previous.is_some_and(|prior| full.split_whitespace().collect::<Vec<_>>().join(" ") == format!("{prior} {text}")) {
                    fragment = Some(airband_core::redact::redact(text));
                }
                *text = full;
                *commentary = true;
            }
        }
        take_with_fragment(app, ev, fragment)
    }).map_err(Unrecorded::Refused)?;
    if by_hook
        && app.read().find(&from).is_some_and(|s| !s.hooked || (cfg!(windows) && s.listed && crate::adapters::tools::antigravity_cli::remote::candidate(&s.agent)))
        && let Some(s) = app.change().session(&from)
    {
        s.hooked = true;
        #[cfg(windows)]
        if crate::adapters::tools::antigravity_cli::remote::candidate(&s.agent) {
            s.listed = false;
        }
    }
    Ok(())
}

/// The same for an event a watcher inside the tower saw: written down first, as one that came over HTTP is, and
/// not acted on when it cannot be.
pub(super) fn record_and_take(app: &Arc<App>, ev: AgentEvent) -> Result<(), crate::adapters::Untaken> {
    use crate::adapters::Untaken;
    if ev.agent.deliver != Some(Deliver::Held) && !app.read().follows_tool(&ev.agent.harness) {
        return Ok(());
    }
    app.store.event(&serde_json::to_value(&ev).unwrap_or_default()).map_err(|_| Untaken::NotNow)?;
    take(app, ev).map_err(|why| Untaken::Refused(why.to_string()))
}

/// Why an agent's event is not taken in: said back to the tool that sent it, which keeps it no longer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Refused {
    /// No team can be found or made for its agent: it has no name it can give a team and no folder with one.
    Unplaced,
}

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Refused::Unplaced => f.write_str("airband cannot tell which team this agent goes in. Start it in a project folder, or report it with --name."),
        }
    }
}

#[cfg(test)]
pub(super) fn on_event(app: &Arc<App>, ev: AgentEvent) -> Result<(), Refused> {
    on_event_with_fragment(app, ev, None)
}

fn on_event_with_fragment(app: &Arc<App>, mut ev: AgentEvent, fragment: Option<String>) -> Result<(), Refused> {
    // copies of pictures are made, what he typed at its keyboard is read, and its folder is made real on the
    // disk, before anything is locked
    let kept = pictures_of(&ev);
    let typed = typed_at_keyboard(app, &ev);
    if let Event::Took { receipt } = &ev.event { peers::accepted(app, &ev.agent.id, receipt); }
    if let Some((told, _, _)) = &typed {
        for t in told.iter().filter(|t| !t.his) { peers::accepted(app, &ev.agent.id, &t.id); }
    }
    if let Some(cwd) = &ev.agent.cwd {
        let disk = app.read().disk.clone();
        disk.real(cwd);
    }
    // words that end a turn answering another computer's agent are its answer there: asked before the state is
    // held, as the peers' state is never taken inside it
    let peer_turn = if matches!(ev.event, Event::Said { .. } | Event::Activity { commentary: true, .. }) { peers::answering(app, &ev.agent.id) } else { None };
    let mut inner = app.change();
    let id = ev.agent.id.clone();
    if let Some((told, with, upto)) = typed {
        inner.told(&id, told, with, upto);
    }
    // a held agent he carried on in a terminal of his own is his terminal's from now; what its held copy says
    // until it has ended reaches nothing, and its ending ends nothing of the session
    let back = held::sorted(&mut inner, &mut ev);
    if back == held::Report::CopyGone {
        log(format!("the copy airband held of {} has ended", short_id(&id)));
        inner.tell();
        return Ok(());
    }
    if ev.event == Event::Signoff {
        if let Some(s) = inner.find(&id) {
            log(format!("{} signed off", short_id(&s.agent.id)));
        }
        // A holder can sign off as its replacement checks in under this same id.
        // Keep the session and its queue until signed_off checks the holder.
        if inner.kept_held(&id).is_none() { inner.remove(&id); }
        inner.tell();
        return Ok(());
    }
    if inner.check_in(&ev.agent).is_none() {
        return Err(Refused::Unplaced);
    }
    // A progress event created before the latest turn ended arrived late (for example after an HTTP timeout or
    // spool replay) and must never flip an idle session back to working or append stale commentary.
    let progress = matches!(ev.event, Event::Working | Event::Activity { .. } | Event::Subagent { .. } | Event::Helpers { .. });
    if progress
        && let Some(at) = ev.at
        && inner.find(&id).is_some_and(|s| s.turn_ended_at > 0 && at < s.turn_ended_at)
    {
        return Ok(());
    }
    // the log names an agent by its id, never by its callsign, which carries its team's name
    let logged = short_id(&id).to_string();
    if back == held::Report::TookBack {
        log(format!("{logged} was carried on in a terminal of his: his words go there from now"));
        held::say_back(&mut inner, &id);
    }
    if shows_work(&ev.event)
        && let Some(s) = inner.session(&id)
    {
        s.active_at = now_ms();
        s.holder_missing = false;
    }
    // a step, or its turn ending, shows it is past a choice it was on at its keyboard
    if moved_on(&ev.event) {
        inner.off_keyboard(&id);
    }
    match ev.event {
        Event::Working => {
            let Some(s) = inner.session(&id) else { return Err(Refused::Unplaced) };
            s.waiting = false;
            s.doing = None;
            s.commentary = None;
            // a call of the turn before is not one of this turn's: the next look at its record says
            s.calling = false;
            inner.no_longer_waiting(&id);
        }
        Event::Activity { text, commentary } => {
            let Some(s) = inner.session(&id) else { return Err(Refused::Unplaced) };
            s.waiting = false;
            let doing = text.split_whitespace().collect::<Vec<_>>().join(" ");
            s.doing = (!doing.is_empty()).then(|| airband_core::prose::clip(&doing, DOING_LONGEST));
            if commentary && peer_turn.is_none() && !doing.is_empty() && keep_update(&mut inner, &id, text, fragment) {
                inner.tell();
            }
            return Ok(());
        }
        Event::Commands { list } => {
            let Some(s) = inner.session(&id) else { return Err(Refused::Unplaced) };
            if s.tool_commands.as_ref() == Some(&list) {
                return Ok(());
            }
            log(format!("{logged}: its tool lists {} commands and skills", list.len()));
            s.tool_commands = Some(list);
            s.tool_commands_rev.next();
            inner.tool_commands_dirty = true;
            // a radio holding its list sees the roster change and asks again
            inner.tell();
            return Ok(());
        }
        // work of its own still running in the background keeps it at work after its turn ends
        Event::Helpers { running } => {
            let Some(s) = inner.session(&id) else { return Err(Refused::Unplaced) };
            if s.helpers != running {
                log(format!("{logged}: {running} of its helpers running in the background"));
            }
            // one of them finished: a helper was heard from. A count told as the turn ends is not a helper's doing.
            if running < s.helpers {
                s.helper_at = now_ms();
            }
            s.helpers = running;
        }
        // a radio that is looking sees the roster change
        Event::Tasks { change } => change.apply(&mut inner.session(&id).unwrap().tasks),
        Event::Model { name, effort } => {
            let short = |t: String| -> Option<String> { Some(airband_core::prose::clip(&t.split_whitespace().collect::<Vec<_>>().join(" "), MODEL_LONGEST)).filter(|t| !t.is_empty()) };
            let Some(s) = inner.session(&id) else { return Err(Refused::Unplaced) };
            (s.model, s.effort) = (short(name), effort.and_then(short));
            return Ok(());
        }
        Event::Said { text, kind, turn } => {
            let Some(s) = inner.session(&id) else { return Err(Refused::Unplaced) };
            if turn.is_some() {
                s.turn = turn;
            }
            // Release held agents only after settling the previous owner of the turn.
            s.waiting = s.agent.deliver != Some(Deliver::Held);
            s.scheduled = None;
            s.turn_ends += 1;
            s.turn_ended_at = s.turn_ended_at.max(ev.at.unwrap_or_else(now_ms));
            s.interrupting = false;
            s.doing = None;
            let update = s.commentary.take();
            s.reports += 1;
            // its turn is over: whatever subagents it had are done with
            s.subagents = 0;
            let seen = std::mem::take(&mut s.pictures);
            // what it sent him on purpose goes first, then the pictures it showed or named
            let sent = sent::take_waiting(&mut inner, &id);
            let with = pictures::for_message(seen, sent.pictures, kept);
            if !with.is_empty() {
                log(format!("{logged}: {} with what it says next", if with.len() == 1 { "1 picture".to_string() } else { format!("{} pictures", with.len()) }));
            }
            // Quiet from the start. After a reply, only a result for him can make it a report.
            let kind = if peer_turn.is_some() { Some(Kind::Fyi) } else { kind.map(Into::into) };
            // If the agent wrote nothing after its last tool, ACP returns the note itself as
            // the answer. Finish that same line, with its attachments and normal reading.
            if let Some((line, fragment)) = update.filter(|_| peer_turn.is_none())
                && let Some(e) = inner.log.iter_mut().find(|e| e.id == line)
                && (e.full == airband_core::redact::redact(text.trim())
                    || fragment.is_some_and(|part| part == airband_core::redact::redact(&text.split_whitespace().collect::<Vec<_>>().join(" "))))
            {
                e.kind = kind;
                e.short = None;
                e.whole = false;
                e.pictures = with;
                e.files = sent.files;
                inner.supersede(&id, false);
                inner.links.said(&id, &line, &text);
                inner.set_aloud(&line, Aloud::Waiting);
            } else if let Some(line) = enqueue_with(&mut inner, &id, false, text, kind, with, sent.files, None)
                && peer_turn.is_some()
                && let Some(e) = inner.log.iter_mut().find(|e| e.id == line)
            {
                e.peer_turn = peer_turn;
            }
        }
        Event::Picture { shown, .. } => {
            let Some(s) = inner.session(&id) else { return Err(Refused::Unplaced) };
            for picture in kept {
                s.pictures.retain(|p| p.picture.id != picture.id);
                s.pictures.push(pictures::Seen { picture, shown });
            }
            // an agent working through a folder of screenshots: only the latest are worth keeping
            let extra = s.pictures.len().saturating_sub(PICTURES_HELD);
            s.pictures.drain(..extra);
        }
        Event::Made { address, title, kind } => {
            log(format!("{logged}: its tool made something, shown with what it says next"));
            inner.links.made(&id, &address, title, kind);
        }
        Event::Subagent { done, .. } => {
            let Some(s) = inner.session(&id) else { return Err(Refused::Unplaced) };
            s.subagents = if done { s.subagents.saturating_sub(1) } else { s.subagents + 1 };
            s.helper_at = now_ms();
        }
        // the tool asks at its keyboard for what is on his phone already: he is not told twice. An agent has one
        // request at a time (a newer one takes the place of the one before), so the one waiting is the one its
        // tool means. A question of the agent's is one too: Claude Code puts it in the same prompt, and says it
        // "needs your permission" for it as for any other.
        Event::Notice { leave: true, .. } if inner.permits.values().any(|p| p.agent_id == id && p.question != Some(airband_core::agent::QuestionBehavior::Nonblocking) && p.decided.is_none()) => {
            log(format!("{logged}: its tool asks at the keyboard for what is on his phone already; not told again"));
        }
        // when its own request comes after it, the card takes this line's place (`permit::put`)
        Event::Notice { text, leave: true } => enqueue(&mut inner, &id, true, text, Some(Kind::NeedsYou), Vec::new(), Some(Note::LeaveAtKeyboard)),
        Event::Notice { text, leave: false } => enqueue(&mut inner, &id, true, text, Some(Kind::NeedsYou), Vec::new(), Some(Note::AtKeyboard)),
        // its turn is over with nothing said: it is waiting, like after anything it says. A turn that failed
        // is something he must know, even when nothing says why (`failure::line`).
        Event::Stopped { why, ended, failure, resets } => {
            let Some(s) = inner.session(&id) else { return Err(Refused::Unplaced) };
            // Release held agents only after settling the previous owner of the turn.
            s.waiting = s.agent.deliver != Some(Deliver::Held);
            s.scheduled = None;
            s.turn_ends += 1;
            s.turn_ended_at = s.turn_ended_at.max(ev.at.unwrap_or_else(now_ms));
            s.interrupting = false;
            s.doing = None;
            s.commentary = None;
            s.subagents = 0;
            // what it sent him and never said anything with goes in a line of its own
            sent::send_alone(&mut inner, &id, None);
            if let Some(ended) = ended {
                log(format!("{logged}: its turn ended with nothing said ({ended:?})"));
            }
            let why = why.map(|w| w.trim().to_string()).filter(|w| !w.is_empty());
            // a turn that failed or ended with nothing said may leave a menu of its tool's on its screen: looked
            // for once its tool has had a moment to draw it (`loops::screens_looked_at`)
            if (why.is_some() || ended.is_some())
                && let Some(s) = inner.session(&id)
            {
                s.look_at_screen = now_ms() + LOOK_AT_SCREEN_AFTER_MS;
            }
            if why.is_some() || ended == Some(airband_core::agent::TurnEnded::Failed) {
                // the tool's words can quote his: the log has their length only
                log(format!("{logged}: its turn failed ({} characters said why, {failure:?})", why.as_deref().map_or(0, |w| w.chars().count())));
                let now = airband_core::clock::now_secs();
                let line = airband_core::failure::line(failure, why.as_deref(), resets.as_ref(), |at| airband_core::failure::when(at, now, crate::platform::zone_offset(at)));
                let said = enqueue_with(&mut inner, &id, true, line, Some(Kind::NeedsYou), Vec::new(), Vec::new(), Some(Note::TurnFailed));
                // one that is the account's is marked, so a radio puts his accounts a tap away
                if let (Some(said), Some(account)) = (said, failure.and_then(airband_core::failure::Failure::account))
                    && let Some(e) = inner.log.iter_mut().rev().find(|e| e.id == said)
                {
                    e.account = Some(account);
                }
            }
        }
        Event::Took { receipt } => {
            inner.took_from(&id, &receipt, now_ms());
            return Ok(());
        }
        Event::Checkin | Event::Signoff => {}
    }
    inner.tell();
    Ok(())
}

/// Keep the agent's words before another step or the final answer arrives. A note
/// does not end a turn, claim its attachments, or enter the notification queue.
fn keep_update(inner: &mut Inner, agent: &str, text: String, fragment: Option<String>) -> bool {
    let Some(s) = inner.find(agent) else { return false };
    if s.archived || inner.is_hidden(Some(agent)) {
        return false;
    }
    let mut note = Entry { at: now_ms(), ..Entry::said(config::random_hex(8), s, Some(Kind::Report), text) };
    if engine::reporting::quiet(inner, &note).is_some() || engine::reporting::on_its_own(inner, &note) {
        return false;
    }
    note.scrub();
    if let Some(previous) = s.commentary.as_ref().and_then(|(id, _)| inner.entry(id))
        && previous.full == note.full
    {
        return false;
    }
    if let Some(s) = inner.session(agent) {
        s.commentary = Some((note.id.clone(), fragment));
    }
    inner.record(Entry { short: Some(note.full.clone()), whole: true, ..note });
    true
}

/// How long after a turn ends failed its screen is looked at for a menu.
const LOOK_AT_SCREEN_AFTER_MS: u64 = 5_000;

/// Whether an event shows its agent doing something now ([`Session::active_at`]): a step, a turn begun, something
/// it made or took in. Not one that ends a turn or asks him something (what it is then is said by its turn being
/// over), nor what the tower or a tool's listing says of it as it stands (that it is there, its model, its
/// commands), nor how many helpers it has (a helper's own doing is [`Session::helper_at`]).
pub(super) fn shows_work(event: &Event) -> bool {
    match event {
        Event::Working | Event::Activity { .. } | Event::Picture { .. } | Event::Made { .. } | Event::Subagent { .. } | Event::Tasks { .. } | Event::Took { .. } => true,
        Event::Checkin | Event::Said { .. } | Event::Notice { .. } | Event::Helpers { .. } | Event::Model { .. } | Event::Stopped { .. } | Event::Commands { .. } | Event::Signoff => false,
    }
}

/// Whether an event shows its agent is no longer stopped on a choice at its keyboard ([`Session::at_keyboard`]):
/// anything that shows work, or its turn ending. Not what the tower or a tool's listing says of it as it stands,
/// its helpers in the background, nor its tool's notices, which are about the choice itself.
fn moved_on(event: &Event) -> bool {
    shows_work(event) || matches!(event, Event::Said { .. } | Event::Stopped { .. })
}

/// Copies of the pictures an event brings: one the agent sent him, or ones its words show. Shrinking one takes a
/// moment, so this is done before anything is locked.
fn pictures_of(ev: &AgentEvent) -> Vec<airband_core::radio::Picture> {
    match &ev.event {
        // Only a picture the agent sent him is copied. One it only looked at is not shown to him, so the tower
        // has no business opening it: an agent going through photos on a card or a network drive would have the
        // system ask him, over and over, whether airband may read that drive.
        Event::Picture { path, shown: true } => pictures::keep(std::path::Path::new(path)).into_iter().collect(),
        Event::Said { text, .. } => pictures::in_markdown(text, ev.agent.cwd.as_deref()).iter().take(pictures::PER_MESSAGE).filter_map(|p| pictures::keep(p)).collect(),
        _ => Vec::new(),
    }
}

/// What he typed to it at its own keyboard since last read, with the pictures he pasted in, read before anything
/// is locked. It goes in ahead of this event, so his words come before the answer to them.
fn typed_at_keyboard(app: &App, ev: &AgentEvent) -> Option<(Vec<crate::adapters::Told>, Vec<Vec<airband_core::radio::Picture>>, u64)> {
    let known = {
        let inner = app.read();
        (!held::holds(&inner, &ev.agent.id)).then(|| inner.find(&ev.agent.id).map(|s| (s.agent.clone(), s.told_upto))).flatten()
    };
    known.filter(|_| matches!(ev.event, Event::Working | Event::Said { .. })).map(|(agent, upto)| typed_since(&agent, upto))
}

/// What he typed at an agent's own keyboard after `upto`, with the pictures he pasted in with it (shrunk and
/// kept here, before anything is locked), and how far that reaches. Blocks.
pub(super) fn typed_since(agent: &Agent, upto: u64) -> (Vec<crate::adapters::Told>, Vec<Vec<airband_core::radio::Picture>>, u64) {
    let (told, reached) = crate::adapters::told(agent, upto);
    let with = pictures::pasted(&told);
    (told, with, reached)
}

/// An agent said something: it goes in the log, and in the queue of things he has not heard.
pub(super) fn enqueue(inner: &mut Inner, agent_id: &str, notice: bool, full: String, kind: Option<Kind>, pictures: Vec<airband_core::radio::Picture>, note: Option<Note>) {
    enqueue_with(inner, agent_id, notice, full, kind, pictures, Vec::new(), note);
}

/// The same, with files that have no picture, each a chip in the line he can open ([`sent`]).
#[expect(clippy::too_many_arguments, reason = "enqueue's own, and the files")]
/// Its line's id, when the agent is here to have one.
pub(super) fn enqueue_with(inner: &mut Inner, agent_id: &str, notice: bool, full: String, kind: Option<Kind>, pictures: Vec<airband_core::radio::Picture>, files: Vec<airband_core::radio::SentFile>, note: Option<Note>) -> Option<String> {
    let session = inner.find(agent_id).cloned()?;
    // only the latest thing each agent said is worth hearing
    inner.supersede(agent_id, notice);
    log(format!("{}: {} queued ({} characters)", short_id(agent_id), if notice { "notice" } else { "message" }, full.chars().count()));
    let id = config::random_hex(8);
    // a notice from the harness is read to him as it is: it has its line from the start and no model reads it
    let short = notice.then(|| spoken(&note.map_or_else(|| full.clone(), |n| n.said(&full))));
    inner.links.said(agent_id, &id, &full);
    // the line is its own place in the reading queue (a key in it is masked as it is recorded, so the copy a
    // model reads to shorten it has none either)
    inner.record(Entry { pictures, files, short, notice, note, aloud: Aloud::Waiting, ..Entry::said(id.clone(), &session, kind, full) });
    Some(id)
}

#[cfg(test)]
mod taken_tests {
    use super::Taken;

    #[test]
    fn a_report_sent_again_is_taken_once_and_one_without_an_id_is_never_taken_for_another() {
        let mut t = Taken::default();
        assert!(t.first_time("e1"));
        assert!(!t.first_time("e1"), "the same report sent again is not taken twice");
        assert!(t.first_time("e2"));
        assert!(t.first_time("") && t.first_time(""), "no id: nothing to know it again by");
        for i in 0..Taken::MOST {
            t.first_time(&format!("x{i}"));
        }
        assert!(t.first_time("e1"), "only the latest are remembered");
    }

    #[tokio::test]
    async fn a_report_refused_is_not_taken_and_is_taken_when_sent_again() {
        let app = crate::tower::http::tests::app("refused-report");
        // an agent with no name and no folder cannot be placed in a team
        let agent = airband_core::agent::Agent { cwd: None, ..crate::adapters::agent_with("a", "test") };
        let mut ev: airband_core::agent::AgentEvent = serde_json::from_value(serde_json::json!({ "schema": airband_core::agent::SCHEMA, "id": "e1", "agent": agent, "event": { "type": "checkin" } })).unwrap();
        assert_eq!(super::take(&app, ev.clone()).err(), Some(super::Refused::Unplaced));
        ev.agent.cwd = Some("/x/shop".into());
        super::take(&app, ev).unwrap();
        assert!(app.read().find("a").is_some(), "the same report, sent again, is taken in");
    }

    #[tokio::test]
    async fn consecutive_updates_stay_quiet_and_a_repeated_final_answer_finishes_the_same_line() {
        use super::*;
        let app = crate::tower::http::tests::app("mid-turn");
        let agent = Agent { cwd: Some("/x/shop".into()), ..crate::adapters::agent_with("a", "test") };
        let event = |e| on_event(&app, AgentEvent::new(agent.clone(), e)).unwrap();
        let note = |text: &str| event(Event::Activity { text: text.into(), commentary: true });
        event(Event::Working);
        note("I found the cause.");
        let id = app.read().log[0].id.clone();
        event(Event::Activity { text: "Read".into(), commentary: false });
        note("I found the cause.");
        {
            let inner = app.read();
            let s = inner.find("a").unwrap();
            assert!(!s.waiting && s.reports == 0);
            assert_eq!(inner.log.len(), 1);
            let e = inner.entry(&id).unwrap();
            assert_eq!(e.kind, Some(Kind::Report));
            assert_eq!(e.aloud, Aloud::No);
            assert!(!e.agents_own_words());
            assert_eq!(e.short.as_deref(), Some("I found the cause."));
        }
        event(Event::Said { text: " I found the cause.\n".into(), kind: None, turn: None });
        {
            let inner = app.read();
            assert_eq!(inner.log.len(), 1);
            let e = inner.entry(&id).unwrap();
            assert!(e.short.is_none() && e.agents_own_words());
            assert_eq!(e.aloud, Aloud::Waiting);
        }
        event(Event::Working);
        note("Four rounds are complete.");
        note("The route went from 3.8 to 7.6.");
        event(Event::Said { text: "Done.".into(), kind: None, turn: None });
        event(Event::Working);
        let inner = app.read();
        assert_eq!(inner.log.len(), 4);
        assert_eq!(inner.log[1].full, "Four rounds are complete.");
        assert_eq!(inner.log[2].full, "The route went from 3.8 to 7.6.");
        assert_eq!(inner.log[3].full, "Done.");
    }

    #[tokio::test]
    async fn a_final_fragment_finishes_the_recovered_message_in_full() {
        use super::*;
        let app = crate::tower::http::tests::app("rejoined-update");
        let agent = Agent { cwd: Some("/x/shop".into()), ..crate::adapters::agent_with("a", "test") };
        let event = |e| AgentEvent::new(agent.clone(), e);
        on_event(&app, event(Event::Working)).unwrap();
        let full = "The buttons no longer overlap. All sizes passed.";
        let last = "All sizes passed.";
        on_event_with_fragment(&app, event(Event::Activity { text: full.into(), commentary: true }), Some(last.into())).unwrap();
        on_event(&app, event(Event::Said { text: last.into(), kind: None, turn: None })).unwrap();
        let inner = app.read();
        assert_eq!(inner.log.len(), 1);
        assert_eq!(inner.log[0].full, full);
        assert_eq!(inner.log[0].aloud, Aloud::Waiting);
    }

    #[tokio::test]
    async fn only_user_facing_notes_reach_chat_and_only_the_activity_preview_is_clipped() {
        use super::*;
        let app = crate::tower::http::tests::app("updates-for-user");
        let agent = Agent { cwd: Some("/x/shop".into()), ..crate::adapters::agent_with("a", "test") };
        let event = |e| on_event(&app, AgentEvent::new(agent.clone(), e)).unwrap();
        event(Event::Working);
        let line = |id: &str| Entry { id: id.to_string(), to_agents: vec!["a".into()], ..Entry::default() };
        {
            let mut inner = app.change();
            inner.run_lines.insert("run".into());
            inner.record(line("run"));
        }
        event(Event::Activity { text: "A result for the scheduler".into(), commentary: true });
        assert_eq!(app.read().log.len(), 1);
        app.change().record(Entry { his: true, ..line("question") });
        let full = format!("Four rounds finished. {}\nNext up: lighting.", "The route improved. ".repeat(30));
        event(Event::Activity { text: full.clone(), commentary: true });
        assert!(app.read().find("a").unwrap().doing.as_ref().unwrap().chars().count() <= DOING_LONGEST);
        event(Event::Activity { text: "File map.jpg".into(), commentary: false });
        let inner = app.read();
        assert_eq!(inner.log.len(), 3);
        assert_eq!(inner.log[2].full, full);
        assert_eq!(inner.find("a").unwrap().doing.as_deref(), Some("File map.jpg"));
    }

    #[test]
    fn a_failed_turns_words_are_never_written_in_the_log() {
        let app = crate::tower::http::tests::app("turn-failed-unlogged");
        let agent = airband_core::agent::Agent { cwd: Some("/x/shop".into()), ..crate::adapters::agent_with("a", "test") };
        let ev = |id: &str, event: serde_json::Value| -> airband_core::agent::AgentEvent { serde_json::from_value(serde_json::json!({ "schema": airband_core::agent::SCHEMA, "id": id, "agent": agent, "event": event })).unwrap() };
        super::take(&app, ev("e1", serde_json::json!({ "type": "checkin" }))).unwrap();
        crate::tower::logged::take();
        super::take(&app, ev("e2", serde_json::json!({ "type": "stopped", "why": "could not do the secret plan" }))).unwrap();
        let lines = crate::tower::logged::take();
        assert!(lines.iter().any(|l| l.contains("turn failed")) && lines.iter().all(|l| !l.contains("secret plan")), "{lines:?}");
    }

    /// Every failed turn reaches him as a line that needs him, even with nothing said of why; one that is the
    /// account's is marked so.
    #[test]
    fn every_failed_turn_reaches_him_and_one_that_is_the_accounts_is_marked() {
        use airband_core::failure::AccountProblem;
        use airband_core::radio::{Kind, Note};
        let app = crate::tower::http::tests::app("turn-failed-told");
        let agent = airband_core::agent::Agent { cwd: Some("/x/shop".into()), ..crate::adapters::agent_with("a", "test") };
        let ev = |id: &str, event: serde_json::Value| -> airband_core::agent::AgentEvent { serde_json::from_value(serde_json::json!({ "schema": airband_core::agent::SCHEMA, "id": id, "agent": agent, "event": event })).unwrap() };
        super::take(&app, ev("e1", serde_json::json!({ "type": "checkin" }))).unwrap();
        let last = || {
            let inner = app.read();
            inner.log.last().map(|e| inner.message(e)).unwrap()
        };
        let failed = |id: &str, more: serde_json::Value| {
            let mut event = serde_json::json!({ "type": "stopped", "ended": "failed" });
            event.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
            super::take(&app, ev(id, event)).unwrap();
            let m = last();
            assert_eq!((m.kind, m.note), (Some(Kind::NeedsYou), Some(Note::TurnFailed)), "{id}");
            (m.text, m.account)
        };
        // a code and nothing said
        assert_eq!(failed("e2", serde_json::json!({ "failure": "usage-limit" })), ("Its turn failed, and it has stopped. It hit its usage limit.".into(), Some(AccountProblem::UsageLimit)));
        assert_eq!(failed("e3", serde_json::json!({ "failure": "sign-in" })), ("Its turn failed, and it has stopped. It needs signing in again.".into(), Some(AccountProblem::SignIn)));
        assert_eq!(failed("e4", serde_json::json!({ "failure": "billing", "why": "Credit balance is too low" })), ("Its turn failed, and it has stopped. Its account has a billing problem.".into(), Some(AccountProblem::Billing)));
        // with when it resets, as its adapter read it from the tool's words: a phrase as it is, a moment in his time
        let (text, account) = failed("e5", serde_json::json!({ "failure": "usage-limit", "why": "You've hit your limit, resets 3pm", "resets": "3pm" }));
        assert_eq!((text.as_str(), account), ("Its turn failed, and it has stopped. It hit its usage limit. It resets 3pm.", Some(AccountProblem::UsageLimit)));
        let (text, _) = failed("e5b", serde_json::json!({ "failure": "usage-limit", "why": "Usage limit reached", "resets": airband_core::clock::now_secs() + 3600 }));
        assert!(text.starts_with("Its turn failed, and it has stopped. It hit its usage limit. It resets ") && text.ends_with("m."), "{text}");
        // not the account's: the tool's words, unmarked
        assert_eq!(failed("e6", serde_json::json!({ "failure": "service", "why": "API Error: 529 Overloaded" })), ("Its turn failed, and it has stopped. API Error: 529 Overloaded".into(), None));
        // nothing to go on at all
        assert_eq!(failed("e7", serde_json::json!({})), (format!("Its turn failed, and it has stopped. {}", airband_core::failure::UNSAID), None));
        // a turn he stopped is not one that failed
        let lines = app.read().log.len();
        super::take(&app, ev("e8", serde_json::json!({ "type": "stopped", "ended": "interrupted" }))).unwrap();
        assert_eq!(app.read().log.len(), lines);
    }

    #[test]
    fn an_agents_task_list_is_kept_as_its_tool_changes_it_and_shown_in_the_roster_only_when_there_is_one() {
        use airband_core::agent::{Task, TaskStatus};
        let app = crate::tower::http::tests::app("task-list");
        let agent = airband_core::agent::Agent { cwd: Some("/x/shop".into()), ..crate::adapters::agent_with("a", "test") };
        let ev = |id: &str, event: serde_json::Value| -> airband_core::agent::AgentEvent { serde_json::from_value(serde_json::json!({ "schema": airband_core::agent::SCHEMA, "id": id, "agent": agent, "event": event })).unwrap() };
        super::take(&app, ev("e1", serde_json::json!({ "type": "checkin" }))).unwrap();
        let roster = || serde_json::to_value(app.read().roster_entries(&Default::default())).unwrap();
        assert!(roster()[0].get("tasks").is_none(), "no list: nothing in the roster");
        let before = app.read().roster_rev(&Default::default());
        super::take(&app, ev("e2", serde_json::json!({ "type": "tasks", "change": { "op": "added", "task": { "id": "1", "title": "write a", "status": "todo" } } }))).unwrap();
        super::take(&app, ev("e3", serde_json::json!({ "type": "tasks", "change": { "op": "added", "task": { "id": "2", "title": "write b", "status": "todo" } } }))).unwrap();
        super::take(&app, ev("e4", serde_json::json!({ "type": "tasks", "change": { "op": "changed", "id": "1", "status": "done" } }))).unwrap();
        let task = |id: &str, title: &str, status| Task { id: id.into(), title: title.into(), status };
        assert_eq!(app.read().roster_entries(&Default::default())[0].tasks, [task("1", "write a", TaskStatus::Done), task("2", "write b", TaskStatus::Todo)]);
        assert_ne!(app.read().roster_rev(&Default::default()), before, "a radio that is looking sees the roster change");
        // its titles are its words about his work: never in the log
        crate::tower::logged::take();
        super::take(&app, ev("e5", serde_json::json!({ "type": "tasks", "change": { "op": "added", "task": { "id": "3", "title": "rename the payroll export", "status": "active" } } }))).unwrap();
        assert!(crate::tower::logged::take().iter().all(|l| !l.contains("payroll")));
    }

    #[tokio::test]
    async fn stale_working_or_activity_from_before_turn_end_never_re_marks_session_working() {
        use super::*;
        let app = crate::tower::http::tests::app("stale-progress");
        let agent = Agent { cwd: Some("/x/shop".into()), ..crate::adapters::agent_with("a", "test") };
        let at = |ms: u64, event: Event| AgentEvent { at: Some(ms), ..AgentEvent::new(agent.clone(), event) };

        on_event(&app, at(1_000, Event::Working)).unwrap();
        on_event(&app, at(2_000, Event::Said { text: "All done.".into(), kind: None, turn: None })).unwrap();
        assert!(app.read().find("a").unwrap().waiting);
        assert_eq!(app.read().log.len(), 1);

        // Late-arriving commentary or Working from before the turn ended must be ignored.
        on_event(&app, at(1_500, Event::Activity { text: "Mid-turn note".into(), commentary: true })).unwrap();
        on_event(&app, at(1_200, Event::Working)).unwrap();
        on_event(&app, at(1_400, Event::Subagent { what: "helper".into(), done: false })).unwrap();
        on_event(&app, at(1_600, Event::Helpers { running: 2 })).unwrap();
        {
            let inner = app.read();
            let s = inner.find("a").unwrap();
            assert!(s.waiting, "stale progress must not flip waiting back to false");
            assert!(s.doing.is_none());
            assert_eq!(s.subagents, 0);
            assert_eq!(s.helpers, 0);
            assert_eq!(inner.log.len(), 1, "stale commentary must not appear after final answer");
        }

        // A genuinely new turn at or after turn_ended_at still marks the session working.
        on_event(&app, at(2_000, Event::Working)).unwrap();
        assert!(!app.read().find("a").unwrap().waiting);
        on_event(&app, at(2_500, Event::Stopped { why: None, ended: Some(airband_core::agent::TurnEnded::Interrupted), failure: None, resets: None })).unwrap();
        assert!(app.read().find("a").unwrap().waiting);
        on_event(&app, at(2_100, Event::Activity { text: "Old step".into(), commentary: false })).unwrap();
        assert!(app.read().find("a").unwrap().waiting);
    }
}
