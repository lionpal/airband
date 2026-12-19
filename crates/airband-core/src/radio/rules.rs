//! What the answering side of the radio protocol does and says, kept the same by every computer that answers it:
//! the tower on his computer, and the demo's computer on the phone (`airband-radio/src/demo.rs`). Each rule and
//! each sentence is here once, and both call it.

use super::Kind;
use std::time::Duration;

/// Who his words reached and who they did not, by what each is called: "Sent to shop one.", "Sent to all 4.",
/// "Sent to shop one. Could not reach shop two."
pub fn sent_to<S: AsRef<str>>(sent: &[S], failed: &[S]) -> String {
    match (sent.len(), failed.len()) {
        (0, _) => format!("Could not reach {}.", list(failed)),
        (n, 0) if n > 3 => format!("Sent to all {n}."),
        (_, 0) => format!("Sent to {}.", list(sent)),
        _ => format!("Sent to {}. Could not reach {}.", list(sent), list(failed)),
    }
}

/// A name he typed for an agent is another agent's, here or on another of his computers (`POST agent/rename`).
pub fn agent_name_taken(name: &str) -> String {
    format!("You already have an agent called {name}.")
}

/// He is asked who his words are for, among these, by what each is called.
pub fn who_for<S: AsRef<str>>(names: &[S]) -> String {
    format!("Who is that for? {}.", either(names))
}

/// Eyes-free "Who is that for?": quotes the opening of the message that is waiting so a listener who cannot see
/// the screen knows which message is held, names the top choices, and notes when other agents are available too.
pub fn who_for_about<S: AsRef<str>>(words: &str, names: &[S], more: bool) -> String {
    let snippet: String = words.split_whitespace().take(6).collect::<Vec<_>>().join(" ");
    let choices = if more { format!("{}, or someone else", either(names)) } else { either(names) };
    if snippet.is_empty() {
        format!("Who is that for? {choices}?")
    } else {
        format!("Your message starting with \"{snippet}\" — who is that for? {choices}?")
    }
}

/// What he is asked when his words read as for several agents he did not call on together: all of them, or one.
pub fn who_for_all(count: usize) -> String {
    format!("Send to all {count}, or which one?")
}

/// His answer to a request for leave, taken: allowed or refused.
pub fn answered(allow: bool) -> &'static str {
    if allow { "Allowed." } else { "Refused." }
}

/// What he is told when he answers a request for leave that no longer waits on him.
pub const REQUEST_OVER: &str = "That request isn't waiting anymore. Nothing was allowed.";

/// What he is told when what he acts on is not there (any more).
pub const GONE: &str = "That message is gone.";

/// The most one file he attaches may be, in bytes: the tower takes nothing larger, and the phone refuses it before
/// sending any of it.
pub const ATTACHMENT_MOST: u64 = 600 * 1024 * 1024;

/// Why a file of `bytes` cannot be attached, in words for him: it is larger than [`ATTACHMENT_MOST`]. Nothing when
/// it can.
pub fn too_large(bytes: u64) -> Option<String> {
    (bytes > ATTACHMENT_MOST).then(|| format!("This file is over {} MB, too big to send.", ATTACHMENT_MOST / (1024 * 1024)))
}

/// A line as it is read out: who said it, then the line in the very words the chat shows.
pub fn aloud(from: &str, line: &str) -> String {
    format!("{}. {line}", crate::prose::capital(from))
}

/// Which of the lines waiting to be read out goes first: the one with the least of this. What needs him goes
/// before the rest, and among those the oldest first.
pub fn reading_order(kind: Option<Kind>, at: u64) -> (bool, u64) {
    (kind != Some(Kind::NeedsYou), at)
}

/// How long a line stays news for reading aloud: when he turns reading aloud on, what was said longer ago than
/// this is left for him to read in the chat, not read out now.
pub const STILL_NEWS: Duration = Duration::from_secs(600);

/// Whether a line said at `at` (milliseconds since 1970) is still news to read out at `now`.
pub fn still_news(at: u64, now: u64) -> bool {
    at >= now.saturating_sub(STILL_NEWS.as_millis() as u64)
}

/// Whether having a line on screen in front of him means he has read it, so it is no longer to be read out to
/// him: anything but a question. A question waits on his answer, and a call still puts it to him.
pub fn seen_is_read(kind: Option<Kind>) -> bool {
    kind != Some(Kind::NeedsYou)
}

/// Whether what a radio has on screen counts as seen at all: not while it is on a call, where what he sees is
/// still read out to him.
pub fn on_screen_counts(on_call: bool) -> bool {
    !on_call
}

/// Why what an agent is doing cannot be stopped from a radio.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CannotStop {
    /// Its computer does not run it: it runs in a terminal of his, or in its tool's own app.
    NotRunHere,
    /// Its computer runs it, and the way it was started has no way to stop it.
    NoWayToStop,
    /// It is not doing anything.
    NotWorking,
}

impl CannotStop {
    /// Why, in words for him.
    pub fn said(self) -> &'static str {
        match self {
            CannotStop::NotRunHere => "Take it over to stop it from here.",
            CannotStop::NoWayToStop => "Its launcher has no way to stop it.",
            CannotStop::NotWorking => "It is not doing anything.",
        }
    }
}

/// Whether he can stop what an agent is doing from a radio: only one its computer runs itself, started in a way
/// that can be stopped, and only while it is doing something. The roster says it of each agent
/// ([`super::RosterEntry::stops`]), and `POST stop` keeps to it.
pub fn stops(run_here: bool, has_a_stop: bool, working: bool) -> Result<(), CannotStop> {
    match (run_here, has_a_stop, working) {
        (false, _, _) => Err(CannotStop::NotRunHere),
        (true, false, _) => Err(CannotStop::NoWayToStop),
        (true, true, false) => Err(CannotStop::NotWorking),
        (true, true, true) => Ok(()),
    }
}

/// Names as said in English, all of them: "a, b and c".
pub fn list<S: AsRef<str>>(names: &[S]) -> String {
    joined(names, "and")
}
/// Names as said in English, one of them: "a, b or c".
pub fn either<S: AsRef<str>>(names: &[S]) -> String {
    joined(names, "or")
}
fn joined<S: AsRef<str>>(names: &[S], word: &str) -> String {
    match names {
        [] => String::new(),
        [one] => one.as_ref().to_string(),
        [init @ .., last] => format!("{} {word} {}", init.iter().map(AsRef::as_ref).collect::<Vec<_>>().join(", "), last.as_ref()),
    }
}

/// How many of each agent's own newest lines a chat keeps whatever else is said: what an agent told him, and
/// what he told it. Without it a few busy agents push a quiet one's last words out of a chat kept to a total.
pub const EACH_KEEPS: usize = 40;

/// Trims a chat kept oldest first: a line stays when it is among the newest `total` of them all, or among the
/// newest `each` of one of the agents it belongs to (`of` names them: who said it, or whom he said it to).
/// Every computer that keeps a chat, and the phone, trim by this one rule.
pub fn keep_chat<T, A: std::hash::Hash + Eq>(lines: &mut Vec<T>, total: usize, each: usize, of: impl Fn(&T) -> Vec<A>) {
    if lines.len() <= total {
        return;
    }
    let old = lines.len() - total;
    let mut kept: std::collections::HashMap<A, usize> = std::collections::HashMap::new();
    let mut stays = vec![true; lines.len()];
    for (at, line) in lines.iter().enumerate().rev() {
        let mut own = false;
        for agent in of(line) {
            let n = kept.entry(agent).or_insert(0);
            own |= *n < each;
            *n += 1;
        }
        stays[at] = at >= old || own;
    }
    let mut stays = stays.into_iter();
    lines.retain(|_| stays.next().unwrap_or(true));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn who_his_words_reached_is_said_by_how_many_and_who() {
        let (one, four, two) = (["shop one"].as_slice(), ["a", "b", "c", "d"].as_slice(), ["a", "b"].as_slice());
        assert_eq!(sent_to(one, &[]), "Sent to shop one.");
        assert_eq!(sent_to(four, &[]), "Sent to all 4.");
        assert_eq!(sent_to(&[], two), "Could not reach a and b.");
        assert_eq!(sent_to(one, two), "Sent to shop one. Could not reach a and b.");
        assert_eq!(who_for(&["shop one", "shop two", "site one"]), "Who is that for? shop one, shop two or site one.");
    }

    #[test]
    fn a_file_over_the_most_is_refused_in_plain_words() {
        assert_eq!(too_large(ATTACHMENT_MOST), None, "exactly the most is taken");
        assert_eq!(too_large(ATTACHMENT_MOST + 1).as_deref(), Some("This file is over 600 MB, too big to send."));
        assert_eq!(too_large(0), None);
    }

    #[test]
    fn a_question_goes_first_and_then_the_oldest() {
        let mut lines = [(Some(Kind::Report), 1), (Some(Kind::NeedsYou), 5), (None, 0), (Some(Kind::NeedsYou), 3)];
        lines.sort_by_key(|(kind, at)| reading_order(*kind, *at));
        assert_eq!(lines, [(Some(Kind::NeedsYou), 3), (Some(Kind::NeedsYou), 5), (None, 0), (Some(Kind::Report), 1)]);
    }

    #[test]
    fn a_line_on_screen_is_read_unless_it_waits_on_him() {
        assert!(seen_is_read(Some(Kind::Report)) && seen_is_read(Some(Kind::Unjudged)) && seen_is_read(None));
        assert!(!seen_is_read(Some(Kind::NeedsYou)));
        let now = 10_000_000;
        assert!(still_news(now - 599_000, now) && !still_news(now - 601_000, now));
    }

    #[test]
    fn only_an_agent_run_here_with_a_way_to_stop_it_and_at_work_can_be_stopped() {
        assert_eq!(stops(true, true, true), Ok(()));
        assert_eq!(stops(false, true, true), Err(CannotStop::NotRunHere));
        assert_eq!(stops(true, false, true), Err(CannotStop::NoWayToStop));
        assert_eq!(stops(true, true, false), Err(CannotStop::NotWorking));
    }

    #[test]
    fn a_quiet_agents_last_lines_stay_when_busy_ones_fill_the_chat() {
        // (number, agents): the quiet agent spoke first, then two busy ones said much more than the chat keeps
        let mut lines: Vec<(u32, Vec<&str>)> = (0..4).map(|n| (n, vec!["quiet"])).collect();
        lines.extend((4..40).map(|n| (n, vec![if n % 2 == 0 { "busy" } else { "busier" }])));
        keep_chat(&mut lines, 10, 3, |l| l.1.clone());
        let numbers: Vec<u32> = lines.iter().map(|l| l.0).collect();
        // the quiet one's newest three, the busy ones' newest three each (inside the newest ten anyway), in order
        assert_eq!(numbers, [1, 2, 3, 30, 31, 32, 33, 34, 35, 36, 37, 38, 39]);
    }

    #[test]
    fn a_chat_within_its_total_and_lines_of_no_agent_are_trimmed_as_before() {
        let mut few: Vec<(u32, Vec<&str>)> = (0..5).map(|n| (n, vec!["a"])).collect();
        keep_chat(&mut few, 10, 1, |l| l.1.clone());
        assert_eq!(few.len(), 5);
        // lines that belong to no agent (a note of the computer's) only stay by being among the newest
        let mut notes: Vec<(u32, Vec<&str>)> = (0..20).map(|n| (n, vec![])).collect();
        keep_chat(&mut notes, 6, 3, |l| l.1.clone());
        assert_eq!(notes.iter().map(|l| l.0).collect::<Vec<_>>(), [14, 15, 16, 17, 18, 19]);
        // his words to two agents count for both
        let mut both: Vec<(u32, Vec<&str>)> = vec![(0, vec!["a", "b"]), (1, vec!["c"]), (2, vec!["c"]), (3, vec!["c"])];
        keep_chat(&mut both, 2, 1, |l| l.1.clone());
        assert_eq!(both.iter().map(|l| l.0).collect::<Vec<_>>(), [0, 2, 3]);
    }
}
