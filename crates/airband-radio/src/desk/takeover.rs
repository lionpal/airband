//! Taking over an agent he started in a terminal: its computer ends that session and carries it on run by
//! airband, which takes some seconds. From the moment he confirms, the desk says so on the agent
//! ([`DeskTakeOver::Taking`]); when his computer has it, what he wanted to say to it goes, once, and his
//! computer's chat says it is on airband now; when it does not, why replaces it on the agent and what he wanted
//! to say stays where it was. His computer answers as soon as it is under way, and says how it ended on its
//! roster; one that has said nothing of it after [`TAKE_OVER_WITHIN`] is said to have failed, in the desk's words
//! ([`NOT_HEARD`]), so the agent never says it is being taken over for ever.
use super::*;
use airband_core::radio::{TakeOverAnswer, TakingOver};
use std::time::Instant;

/// How long a take-over is given to be done or to fail, as his computer's roster says, before the desk says it
/// failed. Longer than his computer takes at most: its terminal session is given 20 seconds to end, and the
/// program that carries it on a little over two minutes to start.
pub(crate) const TAKE_OVER_WITHIN: Duration = Duration::from_secs(240);

/// Why a take-over failed when his computer said nothing of how it went in time.
pub(crate) const NOT_HEARD: &str = "Its computer didn\u{2019}t say if it was taken over. Check there, then try again.";

/// A take-over as the screens show it on the agent.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum DeskTakeOver {
    /// He confirmed it, and his computer has not done it yet.
    Taking,
    /// It was not taken over, and why, in words for him. Shown until he asks again.
    Failed { why: String },
}

/// What goes once an agent has been taken over: what he was trying to say to it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Then {
    End,
    /// A message of his that did not reach it, by its id: sent again, to it.
    Send { outgoing: String },
    /// His answer to its question: the button he tapped.
    Answer { message: String, tapped: Tapped },
}

/// One take-over he asked for, by the agent's id.
#[derive(Debug, Clone)]
pub(crate) struct Attempt {
    /// Which of his take-overs this is: what is learnt late of an older one changes nothing.
    n: u64,
    /// What goes once it is done.
    then: Vec<Then>,
    /// His computer has answered the request for it (or the request was lost): from then on a failure the
    /// roster says is this one's.
    answered: bool,
    /// Why it was not done, once it was not.
    failed: Option<String>,
}

/// Every take-over he has asked for that has not been done, by the agent's id.
#[derive(Default)]
pub(crate) struct TakeOvers {
    asked: u64,
    by_agent: HashMap<String, Attempt>,
}

impl TakeOvers {
    /// As the screens show it on that agent.
    pub(super) fn shown(&self, agent: &str) -> Option<DeskTakeOver> {
        self.by_agent.get(agent).map(|a| match &a.failed {
            None => DeskTakeOver::Taking,
            Some(why) => DeskTakeOver::Failed { why: why.clone() },
        })
    }
    /// One for this agent is under way and has not failed. Its terminal session has ended and the one carried on
    /// here has not reported in yet, so for a moment the agent is on no roster.
    pub(super) fn under_way(&self, agent: &str) -> bool {
        self.by_agent.get(agent).is_some_and(|a| a.failed.is_none())
    }
    /// A new one for this agent, in place of any before it.
    fn start(&mut self, agent: &str, then: Vec<Then>) -> u64 {
        self.asked += 1;
        self.by_agent.insert(agent.to_string(), Attempt { n: self.asked, then, answered: false, failed: None });
        self.asked
    }
    /// It is done: what was to go then, taken so it goes once. Nothing when there was none under way.
    fn done(&mut self, agent: &str) -> Option<Vec<Then>> {
        match self.by_agent.get(agent) {
            Some(a) if a.failed.is_none() => self.by_agent.remove(agent).map(|a| a.then),
            _ => None,
        }
    }
    /// What his computer answered to take-over `n` of this agent. Under way: the roster says how it ends. Ok
    /// from a computer from before that is done; a no is a failure; when the answer did not come (no
    /// connection, trouble that may pass) the roster says how it ended. Nothing to do for an older one, or one
    /// that is over.
    pub(super) fn answered(&mut self, agent: &str, n: u64, answer: Result<TakeOverAnswer, RadioError>) -> Option<Vec<Then>> {
        let a = self.by_agent.get_mut(agent).filter(|a| a.n == n && a.failed.is_none())?;
        a.answered = true;
        match answer {
            Ok(TakeOverAnswer { under_way: true }) => None,
            Ok(TakeOverAnswer { under_way: false }) => self.done(agent),
            Err(e @ (RadioError::Told { .. } | RadioError::BadLink { .. })) => {
                a.failed = Some(e.said());
                None
            }
            Err(RadioError::Offline | RadioError::Trouble { .. }) => None,
        }
    }
    /// Take-over `n` of this agent has had [`TAKE_OVER_WITHIN`]: if nothing has said how it went, it failed, in
    /// the desk's words. Whether that changed what is shown.
    pub(super) fn timed_out(&mut self, agent: &str, n: u64) -> bool {
        let Some(a) = self.by_agent.get_mut(agent).filter(|a| a.n == n && a.failed.is_none()) else { return false };
        a.failed = Some(NOT_HEARD.into());
        true
    }
    /// What a computer's roster says of its agents: one that is held now has been taken over; one whose
    /// take-over failed, once its computer has answered for this one, failed. Returns what is to go for each
    /// done, by agent.
    pub(super) fn roster(&mut self, agents: &[ChatAgent]) -> Vec<(String, Vec<Then>)> {
        let mut done = Vec::new();
        for agent in agents {
            let Some(a) = self.by_agent.get_mut(&agent.id) else { continue };
            // The new holder can check in before the tower finishes the handoff.
            if agent.held && agent.taking_over.is_none() {
                if let Some(then) = self.done(&agent.id) {
                    done.push((agent.id.clone(), then));
                }
                // held, after a failure: it is run by airband now all the same
                self.by_agent.remove(&agent.id);
                continue;
            }
            if let (Some(TakingOver::Failed { why }), true, None) = (&agent.taking_over, a.answered, &a.failed) {
                a.failed = Some(why.said());
            }
        }
        done
    }
}

/// The confirmation an agent's advertised capabilities allow.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum DeskEndMode {
    Direct,
    TakeOver,
}

fn end_mode(agent: &ChatAgent) -> Option<DeskEndMode> {
    if agent.archived || agent.taking_over == Some(TakingOver::Taking) {
        None
    } else if agent.ends {
        Some(DeskEndMode::Direct)
    } else if agent.take_over && !agent.held {
        Some(DeskEndMode::TakeOver)
    } else {
        None
    }
}

fn end_unavailable(agent: &ChatAgent, online: bool) -> Option<String> {
    if agent.archived {
        None
    } else if !online {
        Some("Reconnect to this computer to check whether you can end this session.".into())
    } else if agent.taking_over == Some(TakingOver::Taking) {
        Some("Wait for Airband to finish taking over this session.".into())
    } else if end_mode(agent).is_some() {
        None
    } else if agent.held {
        Some("This computer isn’t offering End for this session.".into())
    } else {
        Some("Airband can’t end this session remotely. Close it in its original app or terminal. Archiving it here leaves it running.".into())
    }
}

#[uniffi::export]
impl Desk {
    pub fn end_unavailable(&self, agent: String) -> Option<String> {
        let state = self.shared.state.lock().unwrap();
        let computer = state.with_agent(&agent)?;
        end_unavailable(computer.agents.iter().find(|a| a.id == agent)?, computer.online)
    }

    pub fn end_mode(&self, agent: String) -> Option<DeskEndMode> {
        let state = self.shared.state.lock().unwrap();
        let computer = state.with_agent(&agent).filter(|c| c.online)?;
        end_mode(computer.agents.iter().find(|a| a.id == agent)?)
    }

    /// Execute only the operation the user confirmed, against the current roster.
    pub fn end_session(&self, agent: String, mode: DeskEndMode) -> Result<(), RadioError> {
        match (self.end_mode(agent.clone()), mode) {
            (Some(DeskEndMode::Direct), _) => self.end_agent(agent),
            (Some(DeskEndMode::TakeOver), DeskEndMode::TakeOver) => self.take_over_then(agent, vec![Then::End]),
            _ => Err(crate::choices::told("This session cannot be ended from here.")),
        }
    }

    /// Have its computer take over an agent he started in a terminal. Returns at once: the agent shows it is
    /// being taken over until it has been ([`DeskMember::taking_over`]). Anything of his that did not reach it
    /// because nothing could send it messages goes to it once it has been taken over. Err when no computer
    /// has the agent now.
    pub fn take_over(&self, agent: String) -> Result<(), RadioError> {
        self.take_over_then(agent, Vec::new())
    }
    /// Take over the agent he answers, then send his answer: the button he tapped under its question. Err when
    /// no computer has the agent now.
    pub fn take_over_and_answer(&self, message_id: String, tapped: Tapped) -> Result<(), RadioError> {
        let agent = self.shared.state.lock().unwrap().message(&message_id).and_then(|(_, m)| m.agent.clone()).ok_or_else(|| RadioError::gone("message"))?;
        self.take_over_then(agent, vec![Then::Answer { message: message_id, tapped }])
    }
    /// He tapped "Take over and send" on a message that did not reach an agent with no way in
    /// ([`DeskOutgoing::take_over`]): its computer takes that agent over, and then the message goes to it, once.
    /// When the take-over does not happen the message stays as it was, not delivered, and the agent says why.
    pub fn take_over_and_send(&self, id: String) -> Result<(), RadioError> {
        let agent = self.view().sending.into_iter().find(|o| o.id == id).and_then(|o| o.take_over).ok_or_else(|| RadioError::gone("message"))?;
        self.take_over_then(agent, Vec::new())
    }
}

impl Desk {
    /// The desk, for what is done on its behalf on a thread of its own: nothing done there keeps anything in
    /// its folder.
    pub(super) fn on(shared: Arc<Shared>) -> Desk {
        Desk { shared, data_dir: String::new() }
    }
    /// Take over `agent`, and once it is done, `then`, and every message of his that it was not reached with
    /// for want of a way in.
    pub(super) fn take_over_then(&self, agent: String, mut then: Vec<Then>) -> Result<(), RadioError> {
        if !then.contains(&Then::End) {
            let held: Vec<String> = self.view().sending.into_iter().filter(|o| o.take_over.as_deref() == Some(agent.as_str())).map(|o| o.id).collect();
            then.extend(held.into_iter().map(|outgoing| Then::Send { outgoing }));
        }
        let (radio, n) = {
            let mut state = self.shared.state.lock().unwrap();
            if state.take_overs.by_agent.get(&agent).is_some_and(|a| a.failed.is_none() && (a.then.contains(&Then::End) || then.contains(&Then::End))) {
                return Err(crate::choices::told("A takeover is already in progress."));
            }
            let radio = state.radio_with_agent(&agent).ok_or_else(|| RadioError::gone("agent"))?;
            (radio, state.take_overs.start(&agent, then))
        };
        self.shared.host.changed();
        let desk = Desk::on(self.shared.clone());
        let began = Instant::now();
        thread::spawn(move || {
            let answer = radio.take_over(agent.clone());
            let then = desk.shared.state.lock().unwrap().take_overs.answered(&agent, n, answer);
            desk.then(&agent, then);
            desk.shared.host.changed();
            // what his computer says next is on its roster; if that says nothing in time, it is said here
            thread::sleep(TAKE_OVER_WITHIN.saturating_sub(began.elapsed()));
            if desk.shared.state.lock().unwrap().take_overs.timed_out(&agent, n) {
                desk.shared.host.changed();
            }
        });
        Ok(())
    }
    /// What was to go once `agent` was taken over goes now, once.
    pub(super) fn then(&self, agent: &str, then: Option<Vec<Then>>) {
        for then in then.into_iter().flatten() {
            match then {
                Then::End => {
                    if let Err(e) = self.end_agent(agent.to_string()) { self.shared.host.note(e.said(), NoteLevel::Error); }
                }
                Then::Send { outgoing } => {
                    // the computer that has it again is the one the message did not reach it on
                    let radio = self.senders_of(&outgoing).into_iter().find(|r| r.unsent_one(&outgoing).and_then(|o| o.undelivered).is_some_and(|u| u.missed().iter().any(|m| m.agent == agent)));
                    if let Some(radio) = radio {
                        radio.send_again(&outgoing, &random_hex(12), Some(agent.to_string()));
                    }
                }
                Then::Answer { message, tapped } => {
                    if let Err(e) = self.tap(message, tapped) {
                        self.shared.host.note(e.said(), NoteLevel::Error);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn agent(id: &str, held: bool, taking_over: Option<TakingOver>) -> ChatAgent {
        ChatAgent { renames: false, settings: 0, archived: false, hidden: false, reports_to: None, defined_as: None, defined_id: None, builder_for: None, unstarted: false, was_working: false, gives_back: false, id: id.into(), callsign: id.into(), badge: String::new(), group: String::new(), team: String::new(), room: String::new(), number: String::new(), named: false, with_team: false, number_kept: String::new(), harness: "h".into(), waiting: true, state: AgentState::Idle, subagents: 0, doing: None, held, terminal: true, ends: false, stops: None, model: None, effort: None, reaches: held, take_over: !held, commands: 0, tasks: Vec::new(), taking_over, team_key: None, folder_key: None, team_colour: None, active_at: None, numbered_at: None }
    }
    #[test]
    fn why_end_is_unavailable_depends_on_the_session_and_connection() {
        let mut a = agent("a", false, None);
        assert_eq!(end_unavailable(&a, true), None);
        assert!(end_unavailable(&a, false).unwrap().contains("Reconnect"));
        a.take_over = false;
        assert!(end_unavailable(&a, true).unwrap().contains("leaves it running"));
        a.taking_over = Some(TakingOver::Taking);
        assert!(end_unavailable(&a, true).unwrap().contains("Wait"));
        a.archived = true;
        assert_eq!(end_unavailable(&a, false), None);
    }

    #[test]
    fn ending_requires_a_supported_session_and_a_successful_takeover() {
        let mut a = agent("a", false, None);
        assert_eq!(end_mode(&a), Some(DeskEndMode::TakeOver));
        a.take_over = false;
        assert_eq!(end_mode(&a), None);
        a.ends = true;
        assert_eq!(end_mode(&a), Some(DeskEndMode::Direct));
        let mut t = TakeOvers::default();
        let n = t.start("a", vec![Then::End]);
        assert_eq!(t.answered("a", n, Ok(UNDER_WAY)), None);
        assert!(t.roster(&[a]).is_empty());
        let changing = ChatAgent { ends: true, ..agent("a", true, Some(TakingOver::Taking)) };
        assert_eq!(end_mode(&changing), None);
        assert!(t.roster(&[changing]).is_empty());
        assert!(t.under_way("a"));
        assert_eq!(t.roster(&[agent("a", true, None)]), vec![("a".into(), vec![Then::End])]);
        assert!(t.roster(&[agent("a", true, None)]).is_empty());
        let n = t.start("a", vec![Then::End]);
        t.timed_out("a", n);
        assert!(t.roster(&[agent("a", true, None)]).is_empty());
    }
    fn send(id: &str) -> Then {
        Then::Send { outgoing: id.into() }
    }
    /// The answer of a computer from before a take-over was answered while under way: it was done.
    fn done() -> TakeOverAnswer {
        TakeOverAnswer { under_way: false }
    }
    const UNDER_WAY: TakeOverAnswer = TakeOverAnswer { under_way: true };

    /// His computer answers as soon as it is under way: the agent says it is being taken over until the roster
    /// says how it ended, and what he wanted to say goes only once it is held.
    #[test]
    fn a_take_over_under_way_shows_until_the_roster_says_it_is_held() {
        let mut t = TakeOvers::default();
        let n = t.start("a", vec![Then::Answer { message: "q1".into(), tapped: Tapped::Allow }]);
        assert_eq!(t.shown("a"), Some(DeskTakeOver::Taking), "shown from the tap, before any answer");
        assert_eq!(t.answered("a", n, Ok(UNDER_WAY)), None, "nothing goes while it is only under way");
        assert_eq!(t.shown("a"), Some(DeskTakeOver::Taking));
        assert!(t.roster(&[agent("a", false, Some(TakingOver::Taking))]).is_empty());
        assert_eq!(t.shown("a"), Some(DeskTakeOver::Taking));
        assert_eq!(t.roster(&[agent("a", true, None)]), vec![("a".to_string(), vec![Then::Answer { message: "q1".into(), tapped: Tapped::Allow }])]);
        assert_eq!(t.shown("a"), None, "cleared once it is held");
    }

    /// Under way until it is held or has failed: the screen stays on the agent meanwhile, though it is on no
    /// roster for a moment.
    #[test]
    fn a_take_over_is_under_way_until_it_is_held_or_failed() {
        let mut t = TakeOvers::default();
        assert!(!t.under_way("a"));
        let n = t.start("a", Vec::new());
        assert!(t.under_way("a"), "from the tap");
        t.answered("a", n, Ok(UNDER_WAY));
        assert!(t.roster(&[]).is_empty());
        assert!(t.under_way("a"), "still, while it is on no roster");
        t.roster(&[agent("a", true, None)]);
        assert!(!t.under_way("a"), "held: done");
        let n = t.start("b", Vec::new());
        t.timed_out("b", n);
        assert!(!t.under_way("b"), "failed: over");
    }

    /// The answer reads both ways across versions: a radio from before reads "under way" as the `Done` it
    /// expected, and the `Done` of a computer from before reads as done, not under way.
    #[test]
    fn the_answer_to_a_take_over_reads_across_versions() {
        let under_way = serde_json::to_string(&UNDER_WAY).unwrap();
        assert!(serde_json::from_str::<airband_core::wire::Done>(&under_way).is_ok());
        assert_eq!(serde_json::from_str::<TakeOverAnswer>("{}").unwrap(), done());
    }

    /// Under way, then failed: the roster's reason, in its words, and nothing goes.
    #[test]
    fn a_take_over_under_way_that_fails_says_the_rosters_reason() {
        let mut t = TakeOvers::default();
        let n = t.start("a", vec![send("o1")]);
        t.answered("a", n, Ok(UNDER_WAY));
        let why = airband_core::radio::TakeOverFailed::DidNotEnd;
        assert!(t.roster(&[agent("a", false, Some(TakingOver::Failed { why: why.clone() }))]).is_empty());
        assert_eq!(t.shown("a"), Some(DeskTakeOver::Failed { why: why.said() }));
    }

    /// When nothing says how it went in time, it failed in the desk's words; a later word changes nothing of
    /// that, and a newer take-over is not timed out by an older one's clock.
    #[test]
    fn a_take_over_nothing_is_heard_of_times_out_to_a_failure() {
        let mut t = TakeOvers::default();
        let n = t.start("a", vec![send("o1")]);
        t.answered("a", n, Err(RadioError::Offline));
        assert!(t.timed_out("a", n));
        assert_eq!(t.shown("a"), Some(DeskTakeOver::Failed { why: NOT_HEARD.into() }));
        assert!(!t.timed_out("a", n), "said once");
        // one that ended in time is not timed out
        let n = t.start("b", Vec::new());
        t.answered("b", n, Ok(UNDER_WAY));
        assert_eq!(t.roster(&[agent("b", true, None)]), vec![("b".to_string(), Vec::new())]);
        assert!(!t.timed_out("b", n));
        assert_eq!(t.shown("b"), None);
        // an older one's time running out is not the newer one's
        let old = t.start("c", Vec::new());
        let new = t.start("c", Vec::new());
        assert!(!t.timed_out("c", old));
        assert_eq!(t.shown("c"), Some(DeskTakeOver::Taking));
        assert!(t.timed_out("c", new));
    }

    #[test]
    fn a_take_over_shows_until_it_is_done_and_what_he_wanted_to_say_goes_once() {
        let mut t = TakeOvers::default();
        let n = t.start("a", vec![send("o1"), Then::Answer { message: "q1".into(), tapped: Tapped::Allow }]);
        assert_eq!(t.shown("a"), Some(DeskTakeOver::Taking));
        // a refresh that says nothing of it yet changes nothing
        assert!(t.roster(&[agent("a", false, None)]).is_empty());
        assert!(t.roster(&[agent("a", false, Some(TakingOver::Taking))]).is_empty());
        assert_eq!(t.shown("a"), Some(DeskTakeOver::Taking));
        // his computer says it is done: what was to go goes, and only then
        assert_eq!(t.answered("a", n, Ok(done())), Some(vec![send("o1"), Then::Answer { message: "q1".into(), tapped: Tapped::Allow }]));
        assert_eq!(t.shown("a"), None);
        // the roster saying so after is not a second time
        assert!(t.roster(&[agent("a", true, None)]).is_empty());
        assert_eq!(t.answered("a", n, Ok(done())), None);
    }

    #[test]
    fn a_take_over_that_failed_says_why_and_nothing_goes() {
        let mut t = TakeOvers::default();
        let n = t.start("a", vec![send("o1")]);
        assert_eq!(t.answered("a", n, Err(RadioError::Told { reason: "It is in the middle of something.".into() })), None);
        assert_eq!(t.shown("a"), Some(DeskTakeOver::Failed { why: "It is in the middle of something.".into() }));
        // a later roster that has it held does not send what was held back by the failure
        assert!(t.roster(&[agent("a", true, None)]).is_empty());
        assert_eq!(t.shown("a"), None);
    }

    #[test]
    fn with_no_answer_the_roster_says_how_it_ended() {
        let mut t = TakeOvers::default();
        let n = t.start("a", vec![send("o1")]);
        // a failure the roster still holds from before is not this one's until his computer has been asked
        assert!(t.roster(&[agent("a", false, Some(TakingOver::Failed { why: airband_core::radio::TakeOverFailed::Busy }))]).is_empty());
        assert_eq!(t.shown("a"), Some(DeskTakeOver::Taking));
        // the answer was lost on the way: it may still be under way
        assert_eq!(t.answered("a", n, Err(RadioError::Offline)), None);
        assert_eq!(t.shown("a"), Some(DeskTakeOver::Taking));
        let failed = TakingOver::Failed { why: airband_core::radio::TakeOverFailed::Busy };
        assert!(t.roster(&[agent("a", false, Some(failed))]).is_empty());
        assert_eq!(t.shown("a"), Some(DeskTakeOver::Failed { why: airband_core::radio::TakeOverFailed::Busy.said() }));
        // asked again, and this time the roster has it held: done, and what was to go goes
        t.start("a", vec![send("o2")]);
        assert_eq!(t.roster(&[agent("a", true, None)]), vec![("a".to_string(), vec![send("o2")])]);
    }

    #[test]
    fn what_comes_late_of_an_older_take_over_changes_nothing_of_a_newer_one() {
        let mut t = TakeOvers::default();
        let old = t.start("a", vec![send("o1")]);
        let new = t.start("a", vec![send("o2")]);
        assert_eq!(t.answered("a", old, Ok(done())), None);
        assert_eq!(t.answered("a", old, Err(RadioError::Told { reason: "No.".into() })), None);
        assert_eq!(t.shown("a"), Some(DeskTakeOver::Taking));
        assert_eq!(t.answered("a", new, Ok(done())), Some(vec![send("o2")]));
    }
}
