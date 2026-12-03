//! Agents the tower runs itself. An agent he starts in a terminal belongs to that terminal: the tower can only
//! leave it a message from outside, which the agent treats as such. One started here is a process whose input
//! the tower holds, so what he says is written there as his own turn, with nothing around it, and waits its
//! turn in the agent's own queue.
//!
//! Nothing here knows which agent tool it is. The launcher (a tool's row, or one of his own in the settings)
//! says what program to run and which of the two kinds of driver its holder uses (`held.by`): a program that
//! reads a message a line and reports by itself, or one that speaks the Agent Client Protocol. The tower says
//! the same few things to either holder (`hold::Tell`).
//!
//! Each runs in a holder of its own (`airband hold`), a process apart from the tower that keeps the program
//! and its input open and listens on a socket. The tower writes there. So an agent goes on working while the
//! tower is restarted or updated; the tower that starts finds the socket again. Every one is also remembered,
//! so one whose holder has gone (the computer was restarted) is carried on from where its session was.
use super::*;
use edges::holder::{say, socket, status};

mod carry;
mod starting;
#[cfg(test)]
use carry::*;
use starting::*;
pub(super) use carry::{can_take_over, carried_on, carry_on, take_over};
pub(super) use starting::start;
pub(super) use crate::hold::NotStarted;

/// One held agent, as remembered across restarts.
#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct Kept {
    /// Its session's id, which is also its agent id.
    pub(super) id: String,
    pub(super) cwd: String,
    /// The launcher that started it, by name.
    pub(super) launcher: String,
    /// The model and effort he asked for when he started it, if he did: what it is set to again each time
    /// it is carried on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) effort: Option<String>,
    /// What the agent's own tool calls its session, when that is not `id`: what carries it on, and how the
    /// tower knows a session it sees elsewhere (a tool's own server) is this agent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) session: Option<String>,
    /// The permission mode it ran in when he took it over from his terminal, by its tool's name for it: it is
    /// carried on in that mode every time (`Launcher::with_mode`). Nothing for one started here, which runs in
    /// whatever its tool starts in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(in crate::tower) mode: Option<String>,
}

/// Is this session, as its own tool calls it, an agent the tower holds? Asked by a watcher that sees every
/// session of its tool, so that one the tower runs is reported by its driver and by nothing else.
pub(super) fn holds(inner: &Inner, session: &str) -> bool {
    inner.held.iter().any(|k| k.session.as_deref() == Some(session))
}

/// What a new agent of this launcher can be started on. A program started with arguments takes what its row
/// lists. One that speaks the Agent Client Protocol says for itself each time a session of its opens, and what
/// it last said is what is offered; until the first of its agents has said, nothing is (what he names goes to
/// the agent as he said it, and one it does not have is refused when it starts).
pub(super) fn offers(inner: &Inner, name: &str, launcher: &config::Launcher) -> airband_core::tools::Offers {
    if launcher.says_its_settings() { inner.menus.get(name).cloned().unwrap_or_default() } else { launcher.offers() }
}

/// Tell a held agent's holder something.
async fn tell_holder(kept: &Kept, tell: crate::hold::Tell) -> Result<(), String> {
    edges::holder::tell(&kept.id, tell).await
}

/// A session id of the usual shape, made here so the agent is known by it before it has said a word.
pub(super) fn new_id() -> String {
    airband_core::encode::uuid_v4()
}

/// Give a held agent one message of his as its next turn. One whose process has gone (the computer restarted,
/// or it crashed) is carried on first.
pub(super) async fn tell(app: &Arc<App>, id: &str, text: &str, lines: &[String]) -> Result<(), String> {
    let receipt = deliver::receipt();
    told_under(app, id, text, &receipt).await?;
    app.change().receipts.insert(receipt, lines.to_vec());
    Ok(())
}
async fn told_under(app: &Arc<App>, id: &str, text: &str, receipt: &str) -> Result<(), String> {
    let kept = app.read().kept_held(id).ok_or_else(|| Say::NoLongerHeld.said())?;
    let words = || crate::hold::Tell::Say(text.to_string(), receipt.to_string());
    if tell_holder(&kept, words()).await.is_ok() {
        return Ok(());
    }
    // its holder has gone: carry the session on, then say it. One at a time: another delivery may have
    // started it again while this one waited, and then it is only told
    let reviving = app.reviving.one_at_a_time(id);
    let _one = reviving.lock().await;
    if tell_holder(&kept, words()).await.is_ok() {
        return Ok(());
    }
    revive(app, &kept).await?;
    tell_holder(&kept, words()).await
}

/// How many of what waits go to the agent as its next turn: a command alone, or the words before the next one.
fn next_turn(queue: &[Queued]) -> usize {
    let command = |q: &Queued| q.words.starts_with('/');
    match queue.first() {
        Some(first) if command(first) => 1,
        _ => queue.iter().position(command).unwrap_or(queue.len()),
    }
}

/// A held agent has stopped (it finished its turn, or he stopped it): everything he said to it meanwhile, and
/// did not take back, goes to it now as one turn, in the order he said it. One of its tool's commands (a turn
/// that starts with "/", as the tool reads it) goes as a turn of its own: joined to other words it would be read
/// as words. What comes after it waits for the stop after that turn.
pub(super) async fn flush(app: &Arc<App>, id: &str) {
    let waiting: Vec<Queued> = {
        let mut inner = app.change();
        let Some(s) = inner.session(id).filter(|s| s.waiting && !s.queue.is_empty()) else { return };
        s.waiting = false;
        let take = next_turn(&s.queue);
        let waiting: Vec<Queued> = s.queue.drain(..take).collect();
        inner.no_longer_waiting(id);
        waiting
    };
    let words = waiting.iter().map(|q| q.words.as_str()).collect::<Vec<_>>().join("\n\n");
    let told = tell(app, id, &words, &waiting.iter().map(|q| q.line.clone()).collect::<Vec<_>>()).await;
    let mut inner = app.change();
    match told {
        Ok(()) => {
            for Queued { line, .. } in &waiting {
                // a line said to several waits until the last of them has it
                if inner.sessions.iter().any(|s| s.queue.iter().any(|q| q.line == *line)) {
                    continue;
                }
                if let Some(e) = inner.log.iter_mut().find(|e| e.id == *line && e.held == Some(Held::Queued)) {
                    e.held = None;
                }
                inner.touch(line);
            }
        }
        Err(e) => {
            // not lost: they wait for its next stop
            log(format!("could not pass on what was waiting for a held agent: {e}"));
            if let Some(s) = inner.session(id) {
                s.waiting = true;
                s.queue.splice(0..0, waiting);
            }
        }
    }
    inner.tell();
}

/// What this computer's settings say of the agents the tower runs or could run: the tools a launcher here carries
/// on (for taking one over, [`carried_on`]), and the launchers with a way to stop what their agent is doing.
/// Read from the settings once for each answer that needs them.
#[derive(Debug, Clone, Default)]
pub(in crate::tower) struct Holding {
    pub(in crate::tower) carried: Vec<String>,
    pub(in crate::tower) stoppable: Vec<String>,
}

impl Holding {
    pub(in crate::tower) fn of(cfg: &config::Config) -> Holding {
        // a program that reads lines can be stopped only if its launcher says what line stops it
        let stoppable = cfg.launchers.iter().filter(|(_, l)| !matches!(l.held.as_ref(), None | Some(config::Held::Lines { stop: None, .. }))).map(|(name, _)| name.clone()).collect();
        Holding { carried: carried_on(cfg), stoppable }
    }
}

/// Whether he can stop what this agent is doing from a radio, and why not: the one rule
/// ([`airband_core::radio::rules::stops`]), which the roster says of every agent and [`stop`] keeps to.
pub(in crate::tower) fn stops(inner: &Inner, s: &Session, holding: &Holding) -> Result<(), airband_core::radio::rules::CannotStop> {
    let kept = if s.agent.deliver == Some(Deliver::Held) { inner.kept_held(&s.agent.id) } else { None };
    let has_a_stop = kept.as_ref().is_some_and(|k| holding.stoppable.contains(&k.launcher));
    airband_core::radio::rules::stops(kept.is_some(), has_a_stop, !s.waiting)
}

/// Stop what a held agent is doing, now. What he said to it meanwhile is then read together as its next turn.
pub(super) async fn stop(app: &Arc<App>, id: &str) -> Result<(), String> {
    let (session, kept) = {
        let inner = app.read();
        let s = inner.find(id).cloned().ok_or_else(|| Say::NotRunning.said())?;
        if s.agent.deliver == Some(Deliver::Held) && inner.kept_held(id).is_none() {
            return Err(Say::NoLongerHeld.said());
        }
        stops(&inner, &s, &Holding::of(&app.cfg())).map_err(|why| why.said().to_string())?;
        let kept = inner.kept_held(id).ok_or_else(|| Say::NoLongerHeld.said())?;
        (s, kept)
    };
    tell_holder(&kept, crate::hold::Tell::Stop).await.map_err(|_| "Its process has gone.".to_string())?;
    log(format!("stopped {}", short_id(&session.agent.id)));
    // a harness may or may not report a stopped turn as finished: either way it is waiting from now
    {
        let mut inner = app.change();
        if let Some(s) = inner.session(id) {
            s.waiting = true;
            s.doing = None;
            s.subagents = 0;
        }
    }
    app.kick.notify_one();
    // its holder has written the stop to it (it said `taken`), and writes what comes next behind it: the program
    // reads the stop first, so what he said meanwhile can go at once
    flush(app, id).await;
    Ok(())
}

/// He took back something he said that had not been delivered yet.
pub(super) fn unsend(app: &App, line: &str) -> Result<(), String> {
    let mut inner = app.change();
    let mut held_by: Vec<String> = Vec::new();
    for s in inner.sessions.iter_mut() {
        let before = s.queue.len();
        s.queue.retain(|q| q.line != line);
        if s.queue.len() != before {
            held_by.push(s.agent.id.clone());
        }
    }
    if held_by.is_empty() {
        return Err("It has already been delivered.".into());
    }
    // taken back from the ones still waiting for it; one said to others too stands as said to them
    if let Some(e) = inner.log.iter_mut().find(|e| e.id == line) {
        let reached_others = e.to_agents.iter().any(|a| !held_by.contains(a));
        e.held = if reached_others { None } else { Some(Held::Cancelled) };
    }
    inner.touch(line);
    inner.tell();
    Ok(())
}

impl Inner {
    /// What is kept about an agent the tower runs, by its id.
    pub(super) fn kept_held(&self, id: &str) -> Option<Kept> {
        self.held.iter().find(|k| k.id == id).cloned()
    }
}

impl Inner {
    /// Let go of what is kept of held agents that are no longer on the radio.
    pub(super) fn drop_held_off_the_radio(&mut self) {
        let on: HashSet<String> = self.sessions.iter().map(|s| s.agent.id.clone()).collect();
        self.held.retain(|k| on.contains(&k.id));
    }
}

/// Whether a team could hold an agent working in this folder: the one there, or one the folder could name.
pub(super) fn a_team_can_hold(inner: &Inner, cwd: &str) -> bool {
    inner.team_at(cwd).is_some() || inner.name_for_folder(cwd).is_some()
}

/// Let a held agent go: its input is closed, and it ends by itself and signs off.
pub(super) async fn end(app: &Arc<App>, id: &str) -> bool {
    let kept = app.read().kept_held(id);
    let was = match &kept {
        Some(kept) => tell_holder(kept, crate::hold::Tell::End).await.is_ok(),
        None => false,
    };
    let mut inner = app.change();
    let before = inner.held.len();
    inner.held.retain(|k| k.id != id);
    was || inner.held.len() != before
}

/// He ended an agent: one the tower runs is ended by its holder; a session of a tool's own is put away by that
/// tool, and the tower then sees it is no longer open. Err is what he is told.
pub(super) async fn end_agent(app: &Arc<App>, id: &str) -> Result<(), String> {
    let reached = app.read().find(id).map(|s| s.agent.deliver.clone());
    match reached {
        None => Err(Say::NotRunning.said()),
        Some(Some(Deliver::Held)) if end(app, id).await => Ok(()),
        Some(Some(Deliver::Held)) => Err("It had already ended.".into()),
        Some(Some(Deliver::Harness { name, session })) => match tokio::task::spawn_blocking(move || crate::adapters::put_away(&name, &session)).await {
            Ok(result) => result,
            Err(_) => Err("That could not be done.".into()),
        },
        Some(_) => Err("Only an agent airband runs can be ended from here.".into()),
    }
}

/// He put an agent away, or brought it back. One the tower runs is ended first, between its turns: while it
/// is working it is not put away. One in a terminal of his is only put away, and goes on running there.
pub(super) async fn archive(app: &Arc<App>, id: &str, archived: bool) -> Result<(), String> {
    let (held, working) = {
        let inner = app.read();
        match inner.find(id) {
            Some(s) => (s.agent.deliver == Some(Deliver::Held), inner.state_of(s, &inner.open_ids()) == airband_core::radio::AgentState::Working),
            None => (false, false),
        }
    };
    if archived && held && working {
        return Err("It is working. Archive it once it has finished, or stop it first.".into());
    }
    {
        let mut inner = app.change();
        if !inner.archive(id, archived) {
            return Err(Say::NotRunning.said());
        }
        inner.tell();
    }
    log(format!("{}: {}", short_id(id), if archived { "archived" } else { "unarchived" }));
    if archived && held {
        end(app, id).await;
    }
    Ok(())
}

/// An agent has signed off: if the tower held it, it holds it no more.
pub(super) fn forget(inner: &mut Inner, id: &str) {
    inner.held.retain(|k| k.id != id);
}

#[cfg(test)]
mod tests {
    #[test]
    fn what_is_kept_of_a_held_agent_off_the_radio_is_let_go() {
        let mut inner = Inner::default();
        let kept = |id: &str| Kept { id: id.into(), cwd: "/w".into(), launcher: "l".into(), model: None, effort: None, session: None, mode: None };
        inner.held = vec![kept("on"), kept("off")];
        let on = airband_core::agent::Agent { cwd: Some("/w/shop".into()), ..crate::adapters::agent_with("on", "test") };
        inner.check_in(&on).expect("taken in");
        inner.drop_held_off_the_radio();
        assert_eq!(inner.held.iter().map(|k| k.id.as_str()).collect::<Vec<_>>(), ["on"]);
    }
    use super::*;

    #[test]
    fn an_archived_agent_is_kept_for_him_after_it_ends_and_comes_back_when_it_asks_him_something() {
        let mut inner = Inner::default();
        let watched = airband_core::agent::Agent { cwd: Some("/w/shop".into()), ..crate::adapters::agent_with("t1", "test") };
        let held = airband_core::agent::Agent { cwd: Some("/w/shop".into()), deliver: Some(Deliver::Held), ..crate::adapters::agent_with("h1", "test") };
        inner.check_in(&watched).expect("taken in");
        inner.check_in(&held).expect("taken in");
        let roster = |inner: &Inner| inner.roster_entries(&Holding::default()).into_iter().map(|e| (e.id.to_string(), e.archived)).collect::<Vec<_>>();
        // one in his terminal is only marked: it is still on the radio, as it runs
        assert!(inner.archive("t1", true));
        assert!(inner.find("t1").is_some());
        assert_eq!(roster(&inner), [("t1".to_string(), true), ("h1".to_string(), false)]);
        // one that ended after he put it away is still listed for him, archived
        assert!(inner.archive("h1", true));
        inner.sessions.retain(|s| s.agent.id != "h1");
        assert_eq!(roster(&inner), [("t1".to_string(), true), ("h1".to_string(), true)]);
        // a report from it wakes nothing; a question brings it back, so nothing waiting on him is hidden
        assert!(inner.is_archived(Some("t1")));
        let s = inner.find("t1").cloned().unwrap();
        inner.record(Entry::said("r1".into(), &s, Some(airband_core::radio::Kind::Report), "done".into()));
        assert!(inner.find("t1").unwrap().archived);
        inner.record(Entry::said("q1".into(), &s, Some(airband_core::radio::Kind::NeedsYou), "which one?".into()));
        assert!(!inner.find("t1").unwrap().archived && !inner.is_archived(Some("t1")));
        // brought back, an ended one leaves the list
        assert!(inner.archive("h1", false));
        assert_eq!(roster(&inner), [("t1".to_string(), false)]);
        assert!(!inner.archive("nobody", true));
    }

    #[test]
    fn a_command_that_waited_goes_as_a_turn_of_its_own() {
        let q = |texts: &[&str]| texts.iter().enumerate().map(|(i, t)| Queued { line: format!("l{i}"), words: t.to_string() }).collect::<Vec<_>>();
        assert_eq!(next_turn(&q(&["words", "more"])), 2, "words go together");
        assert_eq!(next_turn(&q(&["words", "/review main", "more"])), 1, "the words before the command");
        assert_eq!(next_turn(&q(&["/review main", "more"])), 1, "the command alone");
        assert_eq!(next_turn(&q(&["/compact", "/review"])), 1);
    }

    #[test]
    fn a_take_over_is_carried_on_by_a_launcher_that_holds_its_agents_though_the_usual_one_does_not() {
        let held = serde_json::json!({ "by": "lines", "fresh": [], "resume": [], "line": "{text}", "stop": "{id}" });
        let cfg = |usual: &str, launchers: serde_json::Value| crate::tower::http::tests::app_with("holder", serde_json::json!({ "launcher": usual, "launchers": launchers })).cfg();
        // his usual hands its agents off: the one that holds them carries it on
        let one = cfg("mine", serde_json::json!({ "mine": { "harness": "tool-one", "argv": ["true"] }, "held-one": { "harness": "tool-one", "argv": ["true"], "held": held } }));
        assert_eq!(holder_for(&one, "tool-one"), launch::Starts::This(LauncherId::new("held-one")));
        // his usual holds them: that one, whichever others do
        let usual = cfg("b", serde_json::json!({ "a": { "harness": "tool-one", "argv": ["true"], "held": held }, "b": { "harness": "tool-one", "argv": ["true"], "held": held } }));
        assert_eq!(holder_for(&usual, "tool-one"), launch::Starts::This(LauncherId::new("b")));
        // several hold them and none is usual: he is asked
        let several = cfg("other", serde_json::json!({ "other": { "harness": "tool-two", "argv": ["true"] }, "a": { "harness": "tool-one", "argv": ["true"], "held": held }, "b": { "harness": "tool-one", "argv": ["true"], "held": held } }));
        assert_eq!(holder_for(&several, "tool-one"), launch::Starts::Which(vec![LauncherId::new("a"), LauncherId::new("b")]));
        // none of another tool's launchers, however they are held
        assert_eq!(holder_for(&several, "tool-three"), launch::Starts::Nobody);
    }

    /// A take-over he asked for is said on the roster while it is under way, and what came of it after: a
    /// failure with its typed reason, until the next one is asked.
    #[tokio::test]
    async fn a_take_over_says_on_the_roster_how_it_ended() {
        use airband_core::radio::{TakeOverFailed, TakingOver};
        let app = crate::tower::http::tests::app("take-over");
        app.change().check_in(&airband_core::agent::Agent { cwd: Some("/w/shop".into()), ..crate::adapters::agent_with("a", "no-such-tool") }).unwrap();
        let roster = |app: &Arc<App>| app.read().roster_entries(&Holding::default()).into_iter().find(|r| r.id.as_str() == "a").and_then(|r| r.taking_over);
        assert_eq!(roster(&app), None);
        // no launcher here runs this tool's agents
        assert_eq!(take_over(&app, "a").await, Err(TakeOverFailed::NoLauncher { tool: "no-such-tool".into() }));
        assert_eq!(roster(&app), Some(TakingOver::Failed { why: TakeOverFailed::NoLauncher { tool: "no-such-tool".into() } }));
        // one that is not running is said as that
        assert_eq!(take_over(&app, "gone").await, Err(TakeOverFailed::NotRunning));
        // under way, it says so
        app.change().taking_over.insert("a".into(), TakingOver::Taking);
        assert_eq!(roster(&app), Some(TakingOver::Taking));
    }

    #[test]
    fn a_line_taken_back_from_one_agent_still_stands_for_another_it_reached() {
        let app = crate::tower::http::tests::app("unsend-some");
        {
            let mut inner = app.change();
            for id in ["a", "b"] {
                inner.check_in(&airband_core::agent::Agent { cwd: Some("/w/shop".into()), ..crate::adapters::agent_with(id, "test") }).unwrap();
            }
            inner.session("a").unwrap().queue = vec![Queued { line: "l1".into(), words: "words".into() }, Queued { line: "l2".into(), words: "more".into() }];
            inner.log.push(Entry { id: "l1".into(), his: true, to_agents: vec!["a".into(), "b".into()], held: Some(Held::Queued), ..Entry::default() });
            inner.log.push(Entry { id: "l2".into(), his: true, to_agents: vec!["a".into()], held: Some(Held::Queued), ..Entry::default() });
        }
        unsend(&app, "l1").unwrap();
        unsend(&app, "l2").unwrap();
        let inner = app.read();
        let held = |id: &str| inner.log.iter().find(|e| e.id == id).unwrap().held;
        assert_eq!(held("l1"), None, "b has it: it stands as said to b");
        assert_eq!(held("l2"), Some(Held::Cancelled));
        assert!(inner.find("a").unwrap().queue.is_empty());
    }

    /// Whom he can stop from his phone is one rule: the roster says it of every agent, and a stop asked of one
    /// it says no of is refused for the same reason.
    #[tokio::test(flavor = "current_thread")]
    async fn the_roster_says_whom_he_can_stop_by_the_rule_a_stop_keeps_to() {
        let held = |stop: bool| {
            let mut h = serde_json::json!({ "by": "lines", "fresh": [], "resume": [], "line": "{text}" });
            if stop {
                h["stop"] = "{id}".into();
            }
            serde_json::json!({ "harness": "test", "argv": ["true"], "held": h })
        };
        let app = crate::tower::http::tests::app_with("stops", serde_json::json!({ "launchers": { "stops": held(true), "no-stop": held(false) } }));
        {
            let mut inner = app.change();
            for (id, launcher) in [("a", Some("stops")), ("b", Some("no-stop")), ("c", None)] {
                let deliver = launcher.map(|_| Deliver::Held);
                inner.check_in(&airband_core::agent::Agent { cwd: Some("/w/shop".into()), deliver, ..crate::adapters::agent_with(id, "test") }).unwrap();
                if let Some(launcher) = launcher {
                    inner.held.push(Kept { id: id.into(), cwd: "/w/shop".into(), launcher: launcher.into(), model: None, effort: None, session: None, mode: None });
                }
            }
        }
        let says = |app: &Arc<App>| app.read().roster_entries(&Holding::of(&app.cfg())).into_iter().map(|r| (r.id, r.stops)).collect::<Vec<_>>();
        assert_eq!(says(&app), [("a".into(), Some(true)), ("b".into(), Some(false)), ("c".into(), Some(false))]);
        use airband_core::radio::rules::CannotStop;
        assert_eq!(stop(&app, "b").await, Err(CannotStop::NoWayToStop.said().to_string()));
        assert_eq!(stop(&app, "c").await, Err(CannotStop::NotRunHere.said().to_string()));
        // one that has finished its turn is doing nothing to stop
        app.change().session("a").unwrap().waiting = true;
        assert_eq!(says(&app)[0], ("a".into(), Some(false)));
        assert_eq!(stop(&app, "a").await, Err(CannotStop::NotWorking.said().to_string()));
    }

    use edges::folders::FakeFolders;

    fn kept(id: &str, cwd: &str) -> Kept {
        Kept { id: id.into(), cwd: cwd.into(), launcher: "l".into(), model: None, effort: None, session: None, mode: None }
    }

    #[test]
    fn only_held_agents_whose_folder_is_still_there_are_carried_on() {
        let disk = FakeFolders(vec!["/work/shop".into()]);
        let carried = to_carry_on(vec![kept("a", "/work/shop"), kept("b", "/work/gone")], &disk);
        assert_eq!(carried.iter().map(|k| k.id.as_str()).collect::<Vec<_>>(), ["a"]);
    }

    #[test]
    fn a_holder_is_told_its_socket_folder_and_program_and_the_agent_its_id_when_the_program_does_not_know_it() {
        let held = airband_core::tools::Held::Lines { fresh: vec!["--new".into()], resume: vec!["--again".into()], line: "{text}".into(), stop: None, settings: Default::default() };
        let launcher = airband_core::tools::Launcher { name: "l".into(), harness: "tool".into(), argv: vec!["tool".into(), "--in".into(), "{cwd}".into()], held: Some(held), ..Default::default() };
        let mut cfg: config::Config = serde_json::from_str(r#"{"token":"own","radio_token":"radio"}"#).unwrap();
        cfg.launchers = [("l".to_string(), launcher)].into();
        let (run, program) = holder_run(&cfg, "/bin/airband".into(), std::path::Path::new("/s/a.sock"), &kept("a", "/work/shop"), true).unwrap();
        assert_eq!(program, ["tool", "--in", "/work/shop", "--new"]);
        let words = run.words();
        assert_eq!(&words[..9], ["hold", "--sock", "/s/a.sock", "--cwd", "/work/shop", "--id", "a", "--harness", "tool"]);
        assert_eq!(words[words.len() - 5..], ["--", "tool", "--in", "/work/shop", "--new"]);
        assert!(run.set.contains(&("AIRBAND_HELD_ID".into(), "a".into())), "the program was not given the id");
        assert!(run.unset.contains(&INTERNAL_ENV.into()));
        let procs = edges::procs::FakeProcs::ending_after(None);
        edges::procs::Procs::start_apart(&procs, run.clone()).unwrap();
        assert_eq!(crate::lock::held(&procs.started).as_slice(), [run]);
        // carried on, a program with no launcher of that name is never started
        let unknown = Kept { launcher: "gone".into(), ..kept("b", "/work/shop") };
        assert!(holder_run(&cfg, "/bin/airband".into(), std::path::Path::new("/s/b.sock"), &unknown, false).is_err());
    }

    /// A Claude Code session he ran in a terminal is carried on in the permission mode it ran in, as its transcript
    /// or its last hook says, and at its effort; one in the usual mode with no flag; never in a mode airband picks.
    #[test]
    fn a_session_taken_over_is_carried_on_in_the_permission_mode_it_ran_in() {
        let mut cfg: config::Config = serde_json::from_str(r#"{"token":"own","radio_token":"radio"}"#).unwrap();
        // the launchers that come with airband, as a tower reads them
        cfg.launchers = airband_core::catalog::built().tools.iter().flat_map(|t| t.launchers.iter()).map(|l| (l.name.clone(), l.clone())).collect();
        let launcher = cfg.launchers.values().find(|l| l.harness == "claude-code" && l.held.is_some()).unwrap().name.clone();
        let session = |meta: Vec<(&str, &str)>, effort: Option<&str>| {
            let meta = meta.into_iter().map(|(k, v)| (k.to_string(), serde_json::Value::String(v.into()))).collect();
            let agent = airband_core::agent::Agent { cwd: Some("/w/shop".into()), meta, ..crate::adapters::agent_with("s1", "claude-code") };
            Session { effort: effort.map(String::from), ..Session::new(agent, Callsign { project: "shop".into(), number: "1".into(), named: false }, TeamId::new("/w/shop")) }
        };
        let program = |mode: Option<String>, effort: Option<String>| {
            let kept = Kept { launcher: launcher.clone(), mode, effort, ..kept("s1", "/w/shop") };
            holder_run(&cfg, "/bin/airband".into(), std::path::Path::new("/s/a.sock"), &kept, false).map(|(_, program)| program)
        };
        let transcript = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/adapters/tools/claude_code/fixtures/modes/bypass.jsonl").display().to_string();
        // its transcript says it ran with no prompts: it is carried on so, at the effort it ran at
        let (mode, effort) = carried_as(&cfg, &launcher, &session(vec![("transcript", &transcript)], Some("max"))).unwrap();
        assert_eq!((mode.as_deref(), effort.as_deref()), (Some("bypassPermissions"), Some("max")));
        let bypass = program(mode, effort).unwrap();
        assert!(bypass.windows(2).any(|w| w == ["--permission-mode", "bypassPermissions"]) && bypass.windows(2).any(|w| w == ["--effort", "max"]), "{bypass:?}");
        // its last hook says the usual mode, after its transcript: no flag
        let (mode, _) = carried_as(&cfg, &launcher, &session(vec![("transcript", &transcript), ("permission_mode", "default")], None)).unwrap();
        assert_eq!(mode.as_deref(), Some("default"));
        assert!(!program(mode, None).unwrap().iter().any(|a| a == "--permission-mode"));
        // a mode its launcher does not carry, or none known: left running in its terminal
        assert!(carried_as(&cfg, &launcher, &session(vec![("permission_mode", "someday")], None)).is_err());
        assert!(carried_as(&cfg, &launcher, &session(vec![], None)).is_err());
        assert!(program(Some("someday".into()), None).is_err(), "a kept mode no longer listed is not carried on in another");
    }

    /// A holder that is started, and answers in a version of `airband.hold` newer than this tower reads.
    #[cfg(unix)]
    struct NewerHolder(edges::procs::FakeProcs);

    #[cfg(unix)]
    impl edges::procs::Procs for NewerHolder {
        fn alive(&self, pid: u32) -> bool {
            self.0.alive(pid)
        }
        fn terminate(&self, pid: u32) {
            self.0.terminate(pid)
        }
        fn start_apart(&self, run: edges::procs::Run) -> Result<(), String> {
            use std::io::{Read, Write};
            let words = run.words();
            let at = words.iter().position(|w| w == "--sock").map(|n| words[n + 1].clone()).ok_or("no socket given")?;
            let listener = std::os::unix::net::UnixListener::bind(at).map_err(|e| e.to_string())?;
            std::thread::spawn(move || {
                for mut stream in listener.incoming().flatten() {
                    let mut asked = String::new();
                    drop(stream.read_to_string(&mut asked));
                    drop(stream.write_all(b"{\"schema\":\"airband.hold/99\",\"state\":\"starting\"}\n"));
                }
            });
            self.0.start_apart(run)
        }
        fn run(&self, run: edges::procs::Run) -> edges::Boxed<'static, std::io::Result<std::process::Output>> {
            self.0.run(run)
        }
        fn run_here(&self, run: edges::procs::Run) -> bool {
            self.0.run_here(run)
        }
    }

    /// A holder that speaks no version of the tower's is told as that, with which side is older, at once: never
    /// waited out and said to have not started.
    #[cfg(unix)]
    #[tokio::test(flavor = "multi_thread")]
    async fn a_holder_of_another_version_is_told_as_which_side_is_older_at_once() {
        let held = serde_json::json!({ "by": "lines", "fresh": [], "resume": [], "line": "{text}" });
        let app = crate::tower::http::tests::app_with("holder-newer", serde_json::json!({ "launchers": { "l": { "harness": "tool-one", "argv": ["true"], "held": held } } }));
        let procs = NewerHolder(edges::procs::FakeProcs::ending_after(None));
        let began = Instant::now();
        let started = spawn_with(&app, &procs, &kept(&new_id(), "/work/shop"), true).await;
        assert_eq!(started.err(), Some(NotStarted::OtherVersion(airband_core::schema::Older::Asker)));
        assert!(began.elapsed() < Duration::from_secs(10), "told at once, not after {} seconds", STARTS_WITHIN.as_secs());
    }

    #[test]
    fn a_folder_no_team_could_hold_is_never_one_an_agent_is_started_or_taken_over_in() {
        let inner = Inner::default();
        assert!(!a_team_can_hold(&inner, "/"));
    }
}
