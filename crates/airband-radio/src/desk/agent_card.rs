//! An agent's card: who it is, what it does, how it's doing (docs/design/ux.md, Agent cards). One card for every
//! agent, worked out here so every host says the same: compact as its row in the agents list, whole at the top of
//! its chat and on the Agents page. An agent defined in memory says more (what it is for, when it runs, what it
//! may decide); a session he started says who and where it is.
use super::defined::{DefinedAgent, DefinedRun, DefinedRunState, DefinedState, DefinedWhen};

/// One agent's card.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize, uniffi::Record)]
pub struct DeskAgentCard {
    /// What it is called: its name in memory, else its callsign.
    pub name: String,
    /// Two characters for it, shown when it has no picture.
    pub badge: String,
    /// Its picture's version, for an agent defined in memory that has one ([`Desk::defined_avatar`]).
    pub avatar: Option<String>,
    /// Its name in memory, for one defined there: what the Agents page and its picture are asked by.
    pub defined_as: Option<String>,
    /// What it is for, one line. Nothing for a session he started.
    pub purpose: Option<String>,
    /// The coding tool, then the model and effort it runs with when known: "Codex · gpt-6.2 · high".
    pub tool: String,
    /// The computer it is on, by name, when known.
    pub computer: Option<String>,
    /// The team it works in.
    pub team: Option<String>,
    /// When it runs, in words: "every 2 hours, and when asked". Nothing for a session he started.
    pub runs: Option<String>,
    /// Its last run and the next one due (milliseconds since 1970), with the last in words: "Done", "Failed".
    pub last_run: Option<DefinedRun>,
    pub last_run_line: Option<String>,
    pub next_run: Option<u64>,
    /// Its state, in words, only when it is not simply on: paused, waiting for his Allow, can't run and why.
    pub state_line: Option<String>,
    /// The one it reports to, and those that report to it, by name.
    pub reports_to: Option<String>,
    pub workers: Vec<String>,
    /// What it may decide alone, asks him first, and never does.
    pub may: Vec<String>,
    pub asks: Vec<String>,
    pub never: Vec<super::defined::DefinedNever>,
    /// The compact card's second line, after its name: when it runs, else its tool, and where.
    pub line: String,
    /// What it is working on, in a few words: what it is doing now, else what he last asked it. Shown after
    /// "Working on".
    pub working_on: Option<String>,
    /// What it has done lately, in a few words: the start of the newest thing it said, else how its last run
    /// ended. Shown after "Lately".
    pub lately: Option<String>,
}

/// What a card's parts are called, word for word.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct DeskAgentCardWords {
    pub tool: String,
    pub place: String,
    pub runs: String,
    pub last_run: String,
    pub next_run: String,
    pub reports_to: String,
    pub workers: String,
    pub may: String,
    pub asks: String,
    pub never: String,
    /// Before what it is working on, and what it did lately.
    pub working_on: String,
    pub lately: String,
    /// Beside a "never" airband stops, for a screen reader: the lock says it to the eye.
    pub enforced: String,
}

/// The words of every agent's card.
#[uniffi::export]
pub fn agent_card_words() -> DeskAgentCardWords {
    DeskAgentCardWords {
        tool: "Tool".into(),
        place: "Where".into(),
        runs: "Runs".into(),
        last_run: "Last run".into(),
        next_run: "Next run".into(),
        reports_to: "Reports to".into(),
        workers: "Helpers".into(),
        may: "Decides on its own".into(),
        asks: "Asks you first".into(),
        never: "Never".into(),
        working_on: "Working on".into(),
        lately: "Lately".into(),
        enforced: "airband makes sure of this".into(),
    }
}

/// How long until something due, as a card says its next run: "in 5 minutes", "in 2 hours", "tomorrow", "in 3
/// days"; "now" once it is due. `at` is milliseconds since 1970, by the clock on the wall.
#[uniffi::export]
pub fn until_words(at: u64) -> String {
    until(at.saturating_sub(super::live::now_ms()))
}

fn until(left_ms: u64) -> String {
    const MINUTE: u64 = 60_000;
    const HOUR: u64 = 60 * MINUTE;
    const DAY: u64 = 24 * HOUR;
    let of = |n: u64, unit: &str| if n == 1 { format!("in 1 {unit}") } else { format!("in {n} {unit}s") };
    match left_ms {
        l if l < MINUTE => "now".into(),
        l if l < HOUR => of(l.div_ceil(MINUTE), "minute"),
        l if l < DAY => of(l / HOUR, "hour"),
        l if l < 2 * DAY => "tomorrow".into(),
        l => of(l / DAY, "day"),
    }
}

/// Minutes, in words: "every 30 minutes", "every 2 hours", "every day".
fn every(minutes: u32) -> String {
    let (n, unit) = match minutes {
        m if m % 1440 == 0 => (m / 1440, "day"),
        m if m % 60 == 0 => (m / 60, "hour"),
        m => (m, "minute"),
    };
    if n == 1 { format!("every {unit}") } else { format!("every {n} {unit}s") }
}

/// When it runs, in words, each way joined: "every 2 hours, and when asked".
pub(super) fn runs_line(when: &[DefinedWhen]) -> Option<String> {
    let mut said: Vec<String> = Vec::new();
    for w in when {
        let s = match w {
            DefinedWhen::Every { minutes } => every(*minutes),
            DefinedWhen::Cron { .. } => "on a schedule".to_string(),
            DefinedWhen::Once { .. } => "once".to_string(),
            DefinedWhen::Asked => "when asked".to_string(),
            DefinedWhen::On { topic } if topic.starts_with(airband_core::engine::REPORTS) => "when its workers report".to_string(),
            DefinedWhen::On { topic } if topic.starts_with(airband_core::engine::NEEDS) => "when its workers need it".to_string(),
            DefinedWhen::On { topic } => format!("on {topic}"),
        };
        if !said.contains(&s) {
            said.push(s);
        }
    }
    match said.len() {
        0 => None,
        1 => said.pop(),
        _ => {
            let last = said.pop().unwrap_or_default();
            Some(format!("{}, and {last}", said.join(", ")))
        }
    }
}

/// How a run ended, in words.
fn run_line(run: &DefinedRun) -> String {
    match run.state {
        DefinedRunState::Waiting => "Waiting to start",
        DefinedRunState::Running => "Running now",
        DefinedRunState::Done => "Done",
        DefinedRunState::Quiet => "Nothing to do",
        DefinedRunState::Skipped => "Skipped",
        DefinedRunState::Failed => "Failed",
    }
    .to_string()
}

/// Its state, in words, when it is not simply on.
fn state_line(d: &DefinedAgent) -> Option<String> {
    let why = d.why.as_deref().map(str::trim).filter(|w| !w.is_empty());
    match d.state {
        DefinedState::Running => None,
        DefinedState::Paused => Some("Paused".into()),
        DefinedState::Asking => Some("Waiting for your Allow".into()),
        DefinedState::Refused => Some("You refused this version".into()),
        DefinedState::Broken => Some(match why {
            Some(why) => format!("Can't run: {why}"),
            None => "Can't run: its file does not read".into(),
        }),
    }
}

/// The tool, model and effort, those known, joined.
fn tool_line(tool: &str, model: &str, effort: &str) -> String {
    [tool, model, effort].iter().map(|s| s.trim()).filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ")
}

/// What a card is made from: the session (when it runs in one), and its definition in memory (when it has one).
pub(super) struct Of<'a> {
    pub callsign: &'a str,
    pub badge: &'a str,
    pub tool_name: &'a str,
    pub model: &'a str,
    pub effort: &'a str,
    pub computer: Option<String>,
    pub team: Option<String>,
    pub defined: Option<&'a DefinedAgent>,
    /// Its workers, by name, when it is defined in memory.
    pub workers: Vec<String>,
    pub avatar: Option<String>,
    /// What it is doing now, as its computer says; the newest thing it said; and the newest thing he asked it.
    pub doing: Option<&'a str>,
    pub said: Option<&'a str>,
    pub asked: Option<&'a str>,
}

/// The longest a "Working on" or "Lately" line is, in characters.
const SHORT: usize = 90;

/// The start of something said, as one short line: its first sentence or line, without the marks Markdown puts
/// at a line's start, cut at a word with an ellipsis when it is still too long. Nothing when there are no words.
pub(super) fn short(text: &str) -> Option<String> {
    let line = text.lines().map(|l| l.trim().trim_start_matches(['#', '*', '-', '>', ' ']).trim()).find(|l| !l.is_empty())?;
    let line = line.replace("**", "").replace('`', "");
    // the first sentence: up to a full stop, question or exclamation mark that ends a word
    let end = line.char_indices().find(|&(i, c)| matches!(c, '.' | '?' | '!') && line[i + c.len_utf8()..].starts_with(' ')).map(|(i, c)| i + c.len_utf8());
    let first = end.map_or(line.as_str(), |e| &line[..e]).trim();
    if first.chars().count() <= SHORT {
        return Some(first.to_string());
    }
    let cut: String = first.chars().take(SHORT).collect();
    let at_word = cut.rfind(' ').filter(|&i| i > SHORT / 2).map_or(cut.as_str(), |i| &cut[..i]);
    Some(format!("{}\u{2026}", at_word.trim_end_matches([',', ';', ':', ' '])))
}

pub(super) fn card(of: Of) -> DeskAgentCard {
    let d = of.defined;
    let tool = tool_line(of.tool_name, of.model, of.effort);
    let tool = if tool.is_empty() { d.map(|d| tool_line(d.harness.as_ref().map(|h| crate::services::tool_name(h).unwrap_or_else(|| h.clone())).unwrap_or_default().as_str(), d.model.as_deref().unwrap_or(""), "")).unwrap_or_default() } else { tool };
    let computer = of.computer.or_else(|| d.and_then(|d| d.computer.clone().or_else(|| d.computers.first().cloned())));
    let runs = d.and_then(|d| runs_line(&d.when));
    let first = runs.clone().or_else(|| Some(tool.clone()).filter(|t| !t.is_empty()));
    let line = [first, computer.as_ref().map(|c| format!("on {c}"))].into_iter().flatten().collect::<Vec<_>>().join(" · ");
    DeskAgentCard {
        name: d.map(|d| d.name.clone()).unwrap_or_else(|| of.callsign.to_string()),
        badge: of.badge.to_string(),
        avatar: of.avatar.or_else(|| d.and_then(|d| d.avatar.clone())),
        defined_as: d.map(|d| d.name.clone()),
        purpose: d.and_then(|d| d.purpose.clone()).filter(|p| !p.trim().is_empty()),
        tool,
        computer,
        team: of.team.filter(|t| !t.trim().is_empty()),
        runs,
        last_run: d.and_then(|d| d.last_run.clone()),
        last_run_line: d.and_then(|d| d.last_run.as_ref()).map(run_line),
        next_run: d.and_then(|d| d.next_run),
        state_line: d.and_then(state_line),
        reports_to: d.and_then(|d| d.reports_to.clone()),
        workers: of.workers,
        may: d.map(|d| d.may.clone()).unwrap_or_default(),
        asks: d.map(|d| d.asks.clone()).unwrap_or_default(),
        never: d.map(|d| d.never.clone()).unwrap_or_default(),
        line,
        working_on: of.doing.and_then(short).or_else(|| of.asked.and_then(short)),
        lately: of.said.and_then(short).or_else(|| d.and_then(|d| d.last_run.as_ref()).and_then(|r| r.said.as_deref()).and_then(short)),
    }
}

/// The card of an agent defined in memory, from the Agents page alone: for one with no session to show.
pub(super) fn of_defined(d: &DefinedAgent, all: &[DefinedAgent]) -> DeskAgentCard {
    let badge = super::agent_card::initials(&d.name);
    card(Of { callsign: &d.name, badge: &badge, tool_name: "", model: "", effort: "", computer: d.computer.clone().or_else(|| d.computers.first().cloned()), team: d.team.clone(), defined: Some(d), workers: workers_of(&d.name, all), avatar: d.avatar.clone(), doing: None, said: None, asked: None })
}

/// Who reports to this one straight, by name.
pub(super) fn workers_of(name: &str, all: &[DefinedAgent]) -> Vec<String> {
    all.iter().filter(|w| w.reports_to.as_deref().is_some_and(|r| r.eq_ignore_ascii_case(name))).map(|w| w.name.clone()).collect()
}

/// The first letters of its first two words, as the hosts draw a picture-less agent.
pub(super) fn initials(name: &str) -> String {
    name.split([' ', '-', '_']).filter(|w| !w.is_empty()).take(2).filter_map(|w| w.chars().next()).flat_map(char::to_uppercase).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn defined(name: &str) -> DefinedAgent {
        DefinedAgent {
            id: airband_core::engine::path_charter_id(&format!("agents/{name}.md")),
            name: name.into(),
            team: None,
            depth: 0,
            reports_to: None,
            workers: 0,
            manages: false,
            state: DefinedState::Running,
            why: None,
            purpose: Some("Keeps your shops up.".into()),
            computer: Some("mini".into()),
            agent: None,
            card: None,
            harness: Some("claude-code".into()),
            model: None,
            computers: vec!["mini".into()],
            avatar: Some("v1".into()),
            may: vec!["Reorder its checks".into()],
            asks: Vec::new(),
            never: Vec::new(),
            when: vec![DefinedWhen::Every { minutes: 120 }, DefinedWhen::Asked, DefinedWhen::On { topic: "reports.watchdog".into() }],
            last_run: Some(DefinedRun { at: 1, state: DefinedRunState::Failed, said: None }),
            next_run: Some(2),
            agent_card: DeskAgentCard::default(),
        }
    }

    #[test]
    fn what_it_is_working_on_and_did_lately_is_the_start_of_what_was_said_kept_short() {
        assert_eq!(short("## Done\n\nThe **settings** pages match now. Next the menus.").as_deref(), Some("Done"));
        assert_eq!(short("The settings pages match now. Next the menus.").as_deref(), Some("The settings pages match now."));
        assert_eq!(short("v0.9.47 is out").as_deref(), Some("v0.9.47 is out"));
        assert_eq!(short("  \n "), None);
        let long = "word ".repeat(40);
        let cut = short(&long).unwrap();
        assert!(cut.ends_with('\u{2026}') && cut.chars().count() <= SHORT + 1, "{cut}");
    }

    #[test]
    fn how_long_until_a_run_is_said_in_the_largest_whole_unit() {
        assert_eq!(until(0), "now");
        assert_eq!(until(61_000), "in 2 minutes");
        assert_eq!(until(60_000), "in 1 minute");
        assert_eq!(until(2 * 3_600_000 + 5), "in 2 hours");
        assert_eq!(until(30 * 3_600_000), "tomorrow");
        assert_eq!(until(3 * 86_400_000), "in 3 days");
    }

    #[test]
    fn when_an_agent_runs_is_said_in_words_each_way_once() {
        assert_eq!(runs_line(&[DefinedWhen::Every { minutes: 120 }]).as_deref(), Some("every 2 hours"));
        assert_eq!(runs_line(&[DefinedWhen::Every { minutes: 60 }, DefinedWhen::Asked]).as_deref(), Some("every hour, and when asked"));
        assert_eq!(runs_line(&[DefinedWhen::Every { minutes: 1440 }, DefinedWhen::Every { minutes: 1440 }]).as_deref(), Some("every day"));
        assert_eq!(runs_line(&[DefinedWhen::Every { minutes: 45 }, DefinedWhen::Cron { cron: "0 9 * * *".into() }, DefinedWhen::On { topic: "needs.lead".into() }]).as_deref(), Some("every 45 minutes, on a schedule, and when its workers need it"));
        assert_eq!(runs_line(&[]), None);
    }

    #[test]
    fn a_session_he_started_says_who_and_where_it_is_and_nothing_it_does_not_have() {
        let c = card(Of { callsign: "airband two", badge: "A2", tool_name: "Codex", model: "gpt-6.2", effort: "high", computer: Some("pc".into()), team: Some("airband".into()), defined: None, workers: Vec::new(), avatar: None, doing: Some("running the checks"), said: Some("## Done\n\nThe **settings** pages match now. Next the menus."), asked: Some("make the windows app match") });
        assert_eq!(c.name, "airband two");
        assert_eq!(c.tool, "Codex · gpt-6.2 · high");
        assert_eq!(c.line, "Codex · gpt-6.2 · high · on pc");
        assert_eq!((c.purpose, c.runs, c.state_line, c.defined_as), (None, None, None, None));
        assert_eq!(c.working_on.as_deref(), Some("running the checks"));
        assert_eq!(c.lately.as_deref(), Some("Done"));
    }

    #[test]
    fn an_agent_defined_in_memory_says_what_it_is_for_when_it_runs_and_how_its_last_run_went() {
        let mut d = defined("watchdog");
        let c = card(Of { callsign: "watchdog", badge: "WA", tool_name: "Claude Code", model: "", effort: "", computer: None, team: None, defined: Some(&d), workers: vec!["shop research".into()], avatar: None, doing: None, said: None, asked: None });
        assert_eq!(c.purpose.as_deref(), Some("Keeps your shops up."));
        assert_eq!(c.runs.as_deref(), Some("every 2 hours, when asked, and when its workers report"));
        assert_eq!(c.line, "every 2 hours, when asked, and when its workers report · on mini");
        assert_eq!(c.last_run_line.as_deref(), Some("Failed"));
        assert_eq!((c.working_on.as_deref(), c.lately.as_deref()), (None, None));
        assert_eq!((c.avatar.as_deref(), c.defined_as.as_deref(), c.state_line), (Some("v1"), Some("watchdog"), None));
        d.state = DefinedState::Paused;
        assert_eq!(of_defined(&d, &[]).state_line.as_deref(), Some("Paused"));
        d.state = DefinedState::Broken;
        d.why = Some("no purpose".into());
        assert_eq!(of_defined(&d, &[]).state_line.as_deref(), Some("Can't run: no purpose"));
    }

    /// Made from the Agents page alone, a card still says the computer it is on and carries its picture.
    #[test]
    fn a_card_from_the_agents_page_has_its_computer_and_picture() {
        let d = defined("watchdog");
        let c = of_defined(&d, std::slice::from_ref(&d));
        assert_eq!((c.computer.as_deref(), c.avatar.as_deref(), c.defined_as.as_deref()), (Some("mini"), Some("v1"), Some("watchdog")));
    }

    #[test]
    fn a_card_from_the_agents_page_alone_names_its_tool_and_its_workers() {
        let lead = defined("watchdog");
        let mut worker = defined("shop research");
        worker.reports_to = Some("Watchdog".into());
        let c = of_defined(&lead, &[lead.clone(), worker]);
        assert_eq!(c.workers, vec!["shop research".to_string()]);
        assert_eq!(c.badge, "W");
        assert_eq!(initials("shop research"), "SR");
        assert!(c.tool.starts_with("Claude Code"), "{}", c.tool);
    }
}
