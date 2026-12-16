//! One script of what a radio asks and what any computer that answers it must answer, as typed answers: run
//! against the tower on his computer and against the demo's computer on the phone, so the two answer the
//! same. Each side sets up the same [`World`] its own way and answers [`Answers::answer`] with what it would
//! send back on the wire; [`run`] asks each step and checks each answer.
//!
//! What is checked is only what both decide by the rules in [`super::rules`]: what the demo cannot do the same
//! (read his words with a model, deliver them, keep anything) is not asked here.

use super::wire::{self, Endpoint, Refusal, at};
use super::{AgentState, Dismiss, Feed, Outcome, Reading, Reply, Seen, Undelivered, Utterance};
use serde_json::Value;

/// An agent the computer has. Its callsign is `shop` and its number, in the order given.
pub struct WorldAgent {
    pub id: &'static str,
    /// Its number in project `shop`, as the tower numbers agents in one project: "one", then "two".
    pub number: &'static str,
    /// It is at work (true) or has finished its turn (false). Both are run by the computer itself, by a way
    /// that can stop them.
    pub working: bool,
}

/// A line an agent has said, there when the script starts.
pub struct WorldLine {
    pub id: &'static str,
    pub agent: &'static str,
    /// It asks him something, with these answers to tap; otherwise it reports.
    pub asks: Option<&'static [&'static str]>,
}

/// What the computer has when the script starts.
pub struct World {
    pub project: &'static str,
    pub agents: &'static [WorldAgent],
    pub lines: &'static [WorldLine],
}

/// The world every side sets up: two agents in one project, one at work and one that asked him something.
pub const WORLD: World = World {
    project: "shop",
    agents: &[WorldAgent { id: "agent-a", number: "one", working: true }, WorldAgent { id: "agent-b", number: "two", working: false }],
    lines: &[WorldLine { id: "line-r", agent: "agent-a", asks: None }, WorldLine { id: "line-q", agent: "agent-b", asks: Some(&["Yes", "No"]) }],
};

/// What a computer sends back to one request of a radio, as it goes on the wire: its status and its body.
pub trait Answers {
    /// `method path` (with `{id}` filled in by `id`), with this query and this body.
    fn answer(&mut self, method: wire::Method, path: &'static str, id: Option<&str>, query: Value, body: Value) -> (u16, Value);
}

fn ask<E: Endpoint>(on: &mut impl Answers, id: Option<&str>, query: E::Query, body: &E::Body) -> Result<E::Answer, Refusal> {
    let (status, sent) = on.answer(E::METHOD, E::PATH, id, serde_json::to_value(query).expect("a query writes"), serde_json::to_value(body).expect("a body writes"));
    if (200..300).contains(&status) {
        Ok(serde_json::from_value(sent.clone()).unwrap_or_else(|e| panic!("{} {} answered what is not its answer ({e}): {sent}", E::METHOD, E::PATH)))
    } else {
        Err(serde_json::from_value(sent.clone()).unwrap_or_else(|e| panic!("{} {} refused with what is not a refusal ({e}): {sent}", E::METHOD, E::PATH)))
    }
}

fn said(id: &str, text: &str) -> Utterance {
    Utterance { id: id.into(), text: text.into(), ..Utterance::default() }
}

/// What came of words of his: answered at once, or taken and answered in the feed, as the computer does it.
fn reply(on: &mut impl Answers, u: &Utterance) -> Reply {
    let taken = ask::<at::Utterance>(on, None, wire::Nothing {}, u).unwrap_or_else(|r| panic!("{:?} is answered, not refused: {r:?}", u.id));
    match taken {
        Outcome::Answered { reply } => return reply,
        Outcome::Taken => {}
        Outcome::Rejected { why } => panic!("{:?} is answered, not rejected: {why:?}", u.id),
    }
    // Each ask after the first goes from the change count the last answer had, so it waits up to a second for
    // something new as a radio's does. Asked from nothing every time, the feed answers at once with what is
    // already in it, and fifty asks can be over before a slow disk has written the answer down.
    let mut since = 0;
    for _ in 0..50 {
        let feed = ask::<at::Feed>(on, None, wire::FeedQuery { since: Some(since), wait: 1, ..Default::default() }, &wire::Nothing {}).expect("the feed answers");
        since = feed.rev;
        if let Some(Outcome::Answered { reply }) = feed.answers.into_iter().find(|s| s.id == u.id).map(|s| s.outcome) {
            return reply;
        }
    }
    panic!("{:?} was taken and never answered", u.id)
}

fn feed(on: &mut impl Answers) -> Feed {
    ask::<at::Feed>(on, None, wire::FeedQuery { wait: 0, ..Default::default() }, &wire::Nothing {}).expect("the feed answers")
}

/// Asks each step of the script of `on`, which has set up [`WORLD`], and checks what it answers. Panics, saying
/// which step, at the first answer that is not the one every computer gives.
pub fn run(on: &mut impl Answers) {
    let world = &WORLD;
    let callsign = |a: &WorldAgent| crate::routing::Callsign { project: world.project.into(), number: a.number.into(), named: false, with_team: false };

    // the chat and roster: whom he can stop is said of each agent by the one rule, and what reads there
    let first = feed(on);
    for a in world.agents {
        let entry = first.roster.iter().find(|r| r.id == a.id).unwrap_or_else(|| panic!("{} is on the roster", a.id));
        assert_eq!(entry.callsign.shown(), callsign(a).shown());
        assert_eq!(entry.stops, Some(a.working && entry.state == AgentState::Working), "which agents can be stopped, of {}", a.id);
        assert_eq!(entry.stops, Some(super::rules::stops(true, true, a.working).is_ok()), "{} by the rule", a.id);
    }
    assert_eq!(first.reading, Some(Reading::Nothing), "nothing reads there, and that is said");
    for l in world.lines {
        assert!(first.messages.iter().any(|m| m.id == l.id), "{} is in the chat", l.id);
    }
    assert!(first.open.iter().any(|id| id == "line-q"), "a question is open");

    // words that do not say whom they are for, with more than one there: he is asked whom, by name, never
    // guessed
    let who = reply(on, &said("u-1", "how is it going"));
    let mut asked: Vec<&str> = who.ask.iter().map(|a| a.as_str()).collect();
    asked.sort_unstable();
    assert_eq!(asked, ["agent-a", "agent-b"]);
    // each by what it is called, as it is said
    let names: Vec<String> = who.ask.iter().map(|id| callsign(world.agents.iter().find(|a| a.id == id).expect("asked among its agents")).text()).collect();
    assert_eq!((who.say.as_str(), who.listen, (who.came == crate::radio::Came::Done), who.undelivered.as_deref()), (super::rules::who_for_about("how is it going", &names, false).as_str(), true, false, None::<&Undelivered>));
    // the same words again, by the same id: answered the same, and nothing done twice
    let again = reply(on, &said("u-1", "how is it going"));
    assert_eq!((again.say, again.ask), (who.say, who.ask));

    // stopping one that is doing nothing is refused, by the rule's reason
    let idle = world.agents.iter().find(|a| !a.working).expect("one is idle");
    assert_eq!(ask::<at::Stop>(on, None, wire::Nothing {}, &super::StopAgent { agent: idle.id.into(), queued: None }).map(|_| ()), Err(Refusal::told(super::rules::CannotStop::NotWorking.said())));

    // letting go of a line that is not there is refused: it is gone
    assert_eq!(ask::<at::Dismiss>(on, None, wire::Nothing {}, &Dismiss { message: "line-gone".into() }).map(|_| ()), Err(Refusal::told(super::rules::GONE)));

    // what is on screen in front of him is taken, whatever it is
    assert!(ask::<at::Seen>(on, None, wire::Nothing {}, &Seen { ids: vec!["line-r".into(), "line-q".into(), "line-gone".into()] }).is_ok());
    // the question is still open: seeing it does not answer it
    assert!(feed(on).open.iter().any(|id| id == "line-q"), "a question on screen is still open");

    // a line that is not there is gone
    assert_eq!(ask::<at::Message>(on, Some("line-gone"), wire::MessageQuery::default(), &wire::Nothing {}).map(|_| ()), Err(Refusal::Gone));
}
