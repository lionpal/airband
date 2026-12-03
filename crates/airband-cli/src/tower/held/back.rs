//! A held agent whose session is his again: he carried it on in a terminal of his own (`claude --resume` there),
//! or asked for it back from his phone. The copy held here is ended once it is between turns, never in the middle
//! of one, and from then on his words go to his terminal, as to any session he runs there.
//!
//! That he took it back is known by typed data alone: a report of the session's start from a process the tower
//! does not hold (its reporter was not started under `AIRBAND_HELD`, so it says no `held` delivery) and that names
//! its process. What the held copy reports until it has ended still counts as the session's words, and changes
//! nothing of how his words reach it.
use super::*;

/// What is kept of a held agent he has taken back, until its held copy has ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub(crate) struct Back {
    /// Its held copy is in the middle of a turn: it is ended when that turn is over.
    #[serde(default)]
    pub(in crate::tower) busy: bool,
    /// Its held copy has been told to end, and its sign-off is waited for.
    #[serde(default)]
    pub(in crate::tower) ending: bool,
}

/// What a report says of a held agent he may have taken back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::tower) enum Report {
    /// Nothing of taking it back: taken as any report.
    Usual,
    /// He has just carried its session on outside the tower: it is his terminal's from now.
    TookBack,
    /// From the held copy of one he took back: its words count, and it reaches nothing.
    FromCopy,
    /// The held copy of one he took back has ended: nothing of the session goes with it.
    CopyGone,
}

/// Read a report for what it says of a held agent he took back, and keep what it says: the session is his
/// terminal's from the moment he took it back, and what its held copy reports after that reaches nothing. A
/// report from that copy is changed to name no way in, so taking it in leaves his terminal's way as it is.
pub(in crate::tower) fn sorted(inner: &mut Inner, ev: &mut AgentEvent) -> Report {
    let id = ev.agent.id.clone();
    let from_copy = ev.agent.deliver == Some(Deliver::Held);
    let busy = inner.find(&id).is_some_and(|s| !s.waiting);
    let Some(k) = inner.held.iter_mut().find(|k| k.id == id) else { return Report::Usual };
    match (&mut k.back, from_copy) {
        // a start reported by a process of his own that names itself: he carried the session on there
        (None, false) if ev.event == Event::Checkin && ev.agent.pid.is_some() => {
            k.back = Some(Back { busy, ending: false });
            if let Some(s) = inner.session(&id) {
                // the held way in goes; his terminal's own comes with this report, or with its tool's list
                s.agent.deliver = None;
            }
            Report::TookBack
        }
        (None, _) | (Some(_), false) => Report::Usual,
        (Some(back), true) => {
            ev.agent.deliver = None;
            ev.agent.pid = None;
            match &ev.event {
                Event::Signoff => {
                    inner.held.retain(|k| k.id != id);
                    return Report::CopyGone;
                }
                Event::Working | Event::Activity { .. } => back.busy = true,
                Event::Said { .. } | Event::Stopped { .. } => back.busy = false,
                _ => {}
            }
            Report::FromCopy
        }
    }
}

/// The held agents he took back whose copy is between turns and not yet told to end: each is marked as told,
/// for the caller to tell.
pub(in crate::tower) fn to_end(inner: &mut Inner) -> Vec<Kept> {
    inner
        .held
        .iter_mut()
        .filter_map(|k| match &mut k.back {
            Some(back) if !back.busy && !back.ending => {
                back.ending = true;
                Some(k.clone())
            }
            _ => None,
        })
        .collect()
}

/// End the held copies of agents he took back that are between turns. One whose holder has already gone is let
/// go here; one told to end is let go when it signs off.
pub(in crate::tower) async fn end_copies(app: &Arc<App>) {
    let ending = to_end(&mut app.change());
    for kept in ending {
        match tell_holder(&kept, crate::hold::Tell::End).await {
            Ok(()) => log(format!("ended the copy airband held of {}: it is in his terminal", short_id(&kept.id))),
            Err(_) => {
                app.change().held.retain(|k| k.id != kept.id);
                log(format!("the copy airband held of {} had already gone", short_id(&kept.id)));
            }
        }
    }
}

/// Where his words go once he has taken an agent back, as the line in the chat says.
pub(in crate::tower) fn say_back(inner: &mut Inner, id: &str) {
    if let Some(s) = inner.find(id).cloned() {
        // airband's own line in its chat, never the agent's words
        let line = Entry { agent: None, ..Entry::said(config::random_hex(8), &s, Some(Kind::Fyi), Say::BackInTerminal.said()) };
        inner.record(Entry { short: Some(line.said_whole()), ..line });
    }
}

/// What he said to an agent he took back while its held copy was busy, which had waited for that copy's turn to
/// end: it goes to his terminal's session instead, in the way that session takes words, once that way is known.
/// Until then it waits, as it did, and is tried again on the session's next report.
pub(in crate::tower) async fn pass_on(app: &Arc<App>, id: &str) {
    let (how, called, waiting) = {
        let mut inner = app.change();
        let Some(s) = inner.session(id).filter(|s| !s.queue.is_empty()) else { return };
        let Some(how) = s.agent.deliver.clone().filter(|how| *how != Deliver::Held) else { return };
        (how, s.callsign.text(), std::mem::take(&mut s.queue))
    };
    for Queued { line, words } in waiting {
        // as from his phone, the way any other words to a session of his terminal go, unless its own tool takes
        // them as his turn
        let content = match how {
            Deliver::Harness { .. } => words.clone(),
            _ => format!("From {}, on his phone.\n\n{words}", app.cfg().name),
        };
        let outcome = deliver::deliver(app, &how, id, &content, std::slice::from_ref(&line)).await.map(|_| ());
        {
            let (message, agent, called, how) = (line.clone(), id.to_string(), called.clone(), outcome.clone());
            app.db(move |store| store.delivery(&message, None, &agent, &called, &how)).await;
        }
        let mut inner = app.change();
        match outcome {
            Ok(()) => {
                if let Some(e) = inner.log.iter_mut().find(|e| e.id == line && e.held == Some(Held::Queued)) {
                    e.held = None;
                }
                inner.touch(&line);
            }
            // not lost: it waits for the session's next report
            Err(e) => {
                log(format!("could not pass on to {} in his terminal what waited for it: {e}", short_id(id)));
                if let Some(s) = inner.session(id) {
                    s.queue.push(Queued { line, words });
                }
            }
        }
    }
}

/// The command that carries a held agent's session on in a terminal of his own, on the model, effort and
/// permission mode it has here: what he asked for when it started, or what it ran with when he took it over.
/// One started here with no mode runs in the one its program starts in, which its launcher says.
pub(in crate::tower) fn in_terminal(launchers: &BTreeMap<String, config::Launcher>, kept: &Kept) -> Result<airband_core::radio::GivenBack, NotInTerminal> {
    let launcher = launchers.get(&kept.launcher).ok_or(NotInTerminal::NoCommand)?;
    let command = launcher.in_terminal.as_ref().ok_or(NotInTerminal::NoCommand)?;
    let mode = kept.mode.as_deref().or_else(|| launcher.starts_in());
    // what its own tool calls the session, which is the agent's id unless the tool said otherwise
    let session = kept.session.as_deref().unwrap_or(&kept.id);
    let argv = command.command(session, kept.model.as_deref(), kept.effort.as_deref(), mode)?;
    Ok(airband_core::radio::GivenBack { cwd: kept.cwd.clone(), argv })
}
use airband_core::tools::NotInTerminal;

/// Why an agent cannot be given back to his terminal, in words for him.
pub(in crate::tower) fn not_in_terminal(why: &NotInTerminal) -> String {
    use airband_core::tools::Setting;
    let setting = |s: &Setting| match s {
        Setting::Model => "model",
        Setting::Effort => "effort",
        Setting::Mode => "permission mode",
    };
    match why {
        NotInTerminal::NoCommand => "airband does not know how to carry it on in a terminal.".into(),
        NotInTerminal::NoWay(s) => format!("Its {} cannot be given to it in a terminal, so it stays here.", setting(s)),
        NotInTerminal::UnknownMode(mode) => format!("Its permission mode ({mode}) cannot be given to it in a terminal, so it stays here."),
        NotInTerminal::ModeNotKnown => "airband cannot tell which permission mode it runs in, so it stays here.".into(),
    }
}

/// Whether an agent airband runs can be given back to his terminal, by the one rule ([`in_terminal`]).
pub(in crate::tower) fn gives_back(inner: &Inner, holding: &super::Holding, s: &Session) -> bool {
    s.agent.deliver == Some(Deliver::Held) && inner.kept_held(&s.agent.id).is_some_and(|k| in_terminal(&holding.launchers, &k).is_ok())
}

/// He asked for an agent airband runs back in a terminal of his own: its held copy is ended once it is between
/// turns, and he is given the command that carries the session on there. Err is what he is told.
pub(in crate::tower) async fn give_back(app: &Arc<App>, id: &str) -> Result<airband_core::radio::GivenBack, String> {
    let given = {
        let mut inner = app.change();
        let busy = !inner.find(id).ok_or_else(|| Say::NotRunning.said())?.waiting;
        let kept = inner.kept_held(id).ok_or_else(|| Say::NoLongerHeld.said())?;
        let given = in_terminal(&app.cfg().launchers, &kept).map_err(|why| not_in_terminal(&why))?;
        if let Some(k) = inner.held.iter_mut().find(|k| k.id == id) {
            k.back = Some(Back { busy, ending: false });
        }
        // nothing reaches it here from now; his terminal's way in comes when he carries it on there
        if let Some(s) = inner.session(id) {
            s.agent.deliver = None;
        }
        inner.tell();
        given
    };
    log(format!("gave {} back to his terminal", short_id(id)));
    end_copies(app).await;
    Ok(given)
}

#[cfg(test)]
mod tests {
    use super::*;
    use airband_core::agent::AgentEvent;

    /// A report of the session `a` in `/x/shop`: from the copy airband holds, or from a process of his own.
    fn report(id: &str, held: bool, event: serde_json::Value) -> AgentEvent {
        let deliver = if held { Some(Deliver::Held) } else { Some(Deliver::Socket { path: "/tmp/his-terminal.sock".into(), token: None, replies: None }) };
        let pid = (!held).then_some(4242);
        let agent = Agent { cwd: Some("/x/shop".into()), deliver, pid, ..crate::adapters::agent_with("a", "claude-code") };
        serde_json::from_value(serde_json::json!({ "schema": airband_core::agent::SCHEMA, "id": id, "agent": agent, "event": event })).unwrap()
    }

    /// An agent airband holds, at work on a turn of its own.
    fn held_at_work(app: &Arc<App>) {
        crate::tower::intake::take(app, report("e0", true, serde_json::json!({ "type": "checkin" }))).unwrap();
        crate::tower::intake::take(app, report("e1", true, serde_json::json!({ "type": "working" }))).unwrap();
        app.change().held.push(Kept { id: "a".into(), cwd: "/x/shop".into(), launcher: "claude-held".into(), ..Kept::default() });
    }

    async fn until(what: impl Fn() -> bool) -> bool {
        for _ in 0..200 {
            if what() {
                return true;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        false
    }

    /// The case on his Mac mini: airband ran a session, and he carried it on himself in a terminal with
    /// `claude --resume`. From that moment his words go to his terminal; the copy airband ran finishes the turn
    /// it was in, is ended then and not before, and its ending ends nothing of the session.
    #[tokio::test]
    async fn a_held_session_he_carries_on_in_his_terminal_is_his_terminals_and_its_held_copy_ends_after_its_turn() {
        let ways = Arc::new(edges::deliver::FakeWays::default());
        let app = crate::tower::http::tests::app_on("took-back", serde_json::json!({}), Arc::new(edges::procs::FakeProcs::ending_after(Some(0))), Some(ways.clone()));
        held_at_work(&app);
        // he spoke to it while it worked: his words wait for its turn to end
        app.change().session("a").unwrap().queue.push(Queued { line: "l1".into(), words: "and the tests".into() });
        // his terminal's session starts, from a process airband does not hold
        crate::tower::intake::take(&app, report("e2", false, serde_json::json!({ "type": "checkin" }))).unwrap();
        let deliver = || app.read().find("a").and_then(|s| s.agent.deliver.clone());
        assert!(matches!(deliver(), Some(Deliver::Socket { .. })), "his words go to his terminal from now");
        assert!(app.read().kept_held("a").is_none(), "nothing more goes to the held copy");
        assert!(app.read().log.iter().any(|e| e.full == Say::BackInTerminal.said()), "the chat says so, once");
        // what waited for the held copy goes to his terminal instead
        assert!(until(|| crate::lock::held(&ways.0).iter().any(|(a, w)| a == "a" && w.contains("and the tests"))).await, "what waited reaches his terminal");
        // the held copy is in the middle of a turn: it is not ended
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert_eq!(app.read().held.iter().find(|k| k.id == "a").and_then(|k| k.back), Some(Back { busy: true, ending: false }), "never ended in the middle of a turn");
        // its turn ends: what it said is its words, and its way in stays his terminal's
        crate::tower::intake::take(&app, report("e3", true, serde_json::json!({ "type": "said", "text": "Done with the cart." }))).unwrap();
        assert!(matches!(deliver(), Some(Deliver::Socket { .. })));
        // and it is ended (here its holder is not there, so it is let go at once)
        assert!(until(|| app.read().held.is_empty()).await, "ended once its turn was over");
        // a held copy that signs off ends nothing of the session
        app.change().held.push(Kept { id: "a".into(), back: Some(Back { busy: false, ending: true }), ..Kept::default() });
        crate::tower::intake::take(&app, report("e4", true, serde_json::json!({ "type": "signoff" }))).unwrap();
        assert!(app.read().find("a").is_some() && app.read().held.is_empty());
    }

    /// Only a start, from a process that names itself and is not airband's, is him carrying it on elsewhere.
    #[tokio::test]
    async fn a_report_of_the_held_copy_or_without_a_process_is_not_him_taking_it_back() {
        let app = crate::tower::http::tests::app("not-took-back");
        held_at_work(&app);
        crate::tower::intake::take(&app, report("e2", true, serde_json::json!({ "type": "checkin" }))).unwrap();
        let mut nameless = report("e3", false, serde_json::json!({ "type": "checkin" }));
        nameless.agent.pid = None;
        crate::tower::intake::take(&app, nameless).unwrap();
        crate::tower::intake::take(&app, report("e4", false, serde_json::json!({ "type": "working" }))).unwrap();
        assert!(app.read().kept_held("a").is_some(), "still airband's");
    }

    /// Given back from his phone: he is told the command that carries the same session on in his terminal, in
    /// the mode, on the model and at the effort it had here; and one whose mode is not known is not given back.
    #[test]
    fn the_command_that_gives_a_session_back_carries_its_mode_model_and_effort() {
        let launchers: BTreeMap<String, config::Launcher> = airband_core::catalog::built().tools.iter().flat_map(|t| t.launchers.iter()).map(|l| (l.name.clone(), l.clone())).collect();
        let of = |harness: &str| launchers.values().find(|l| l.harness == harness && l.held.is_some()).unwrap().name.clone();
        let kept = |launcher: String, mode: Option<&str>| Kept { id: "s1".into(), cwd: "/w/shop".into(), launcher, model: Some("claude-opus-4-7".into()), effort: Some("max".into()), mode: mode.map(String::from), ..Kept::default() };
        let claude = in_terminal(&launchers, &kept(of("claude-code"), Some("bypassPermissions"))).unwrap();
        assert_eq!(claude.cwd, "/w/shop");
        assert_eq!(claude.argv, ["claude", "--resume", "s1", "--model", "claude-opus-4-7", "--effort", "max", "--permission-mode", "bypassPermissions"]);
        // one started from his phone runs in the mode its program starts in: no flag
        let started_here = in_terminal(&launchers, &kept(of("claude-code"), None)).unwrap();
        assert!(!started_here.argv.iter().any(|a| a == "--permission-mode"), "{:?}", started_here.argv);
        // Codex's approval and sandbox, in the flags its terminal takes, carried on under the session's own id
        let codex = in_terminal(&launchers, &Kept { session: Some("t-9".into()), model: Some("gpt-6".into()), effort: Some("high".into()), ..kept(of("codex"), Some("agent-full-access")) }).unwrap();
        assert_eq!(codex.argv, ["codex", "resume", "t-9", "-m", "gpt-6", "-c", "model_reasoning_effort=high", "-a", "never", "-s", "danger-full-access"]);
        // one whose mode is not known, or not listed, is not given a mode airband picks
        assert_eq!(in_terminal(&launchers, &kept(of("codex"), None)).err(), Some(NotInTerminal::ModeNotKnown));
        assert_eq!(in_terminal(&launchers, &kept(of("claude-code"), Some("someday"))).err(), Some(NotInTerminal::UnknownMode("someday".into())));
    }
}
