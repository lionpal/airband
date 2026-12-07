//! Schedules and questions he answers on purpose (docs/design/schedules.md): what an agent on this computer asks
//! its own tower for (`/v1/agent/schedule`, `/v1/agent/ask`), and the five-field cron the tower reads a schedule's
//! times by. Time zones are the tower's: a cron here matches the fields of a moment already in his local time.
use crate::peer::local::Sender;
use serde::{Deserialize, Serialize};

/// When a schedule runs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum When {
    /// A five-field cron in his computer's local time (`7,37 7-22 * * *`), or `@hourly`, `@daily`, `@weekly`,
    /// `@monthly`.
    Cron { cron: String },
    /// Every so many minutes, counted from when the last run ended: for work of no set length.
    Every { minutes: u32 },
    /// Once, at this moment (seconds since 1970).
    Once { at: u64 },
}

impl When {
    /// Is it one the tower can run? A cron that does not read, or no minutes, is not.
    pub fn check(&self) -> Result<(), String> {
        match self {
            When::Cron { cron } => Cron::parse(cron).map(drop),
            When::Every { minutes: 0 } => Err("every takes at least one minute".into()),
            When::Every { .. } | When::Once { .. } => Ok(()),
        }
    }

    /// In words, for his card and the list.
    pub fn said(&self) -> String {
        match self {
            When::Cron { cron } => format!("cron {cron} (local time)"),
            When::Every { minutes: 1 } => "every minute after the last run ends".into(),
            When::Every { minutes } if minutes % 60 == 0 => format!("every {} hours after the last run ends", minutes / 60),
            When::Every { minutes } => format!("every {minutes} minutes after the last run ends"),
            When::Once { at } => format!("once, at {at} (seconds since 1970)"),
        }
    }
}

/// A command run before the agent is woken, in its folder: exit 0 wakes it with what the command printed, exit 1
/// means there is nothing to do, and anything else (or taking longer than `within_seconds`) fails the run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Gate {
    pub command: String,
    #[serde(default = "Gate::usual_within")]
    pub within_seconds: u32,
}

impl Gate {
    pub const USUAL_WITHIN: u32 = 300;
    fn usual_within() -> u32 {
        Self::USUAL_WITHIN
    }
}

/// Where a schedule stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScheduleState {
    /// Waiting on his card: nothing runs until he allows it.
    Asking,
    On,
    Paused,
    /// He refused it, or it was not answered: it never runs.
    Refused,
    /// A one-off that has run.
    Over,
}

/// One schedule, as kept and as listed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Schedule {
    pub id: String,
    pub name: String,
    pub when: When,
    /// What the agent is told each run. With `prompt_file`, what is said before the file's words.
    #[serde(default)]
    pub prompt: String,
    /// A file whose words the agent is told each run, read then: a path from the agent's folder, or whole.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt_file: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gate: Option<Gate>,
    /// The agent it runs in, by id: the one that made it. Nothing for one that starts a new agent each run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
    /// That agent's name as it was when the schedule was made, for the list when it is not on the radio.
    #[serde(default)]
    pub callsign: String,
    /// Its coding tool, and its folder: what carries its session on when it has ended, and where the gate runs.
    #[serde(default)]
    pub harness: String,
    pub cwd: String,
    /// A new agent each run, in `cwd`, by his usual launcher.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub fresh: bool,
    /// How long a run may take before it is called failed.
    #[serde(default = "Schedule::usual_within")]
    pub within_minutes: u32,
    pub state: ScheduleState,
    /// Who made it, by name, and the agent that asked for it, by id.
    #[serde(default)]
    pub made_by: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asker: Option<String>,
    pub made_at: u64,
    /// When he allowed it: what its first time is counted from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub allowed_at: Option<u64>,
    /// When it last ran, if it has, and when that run ended.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_run: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_ended: Option<u64>,
}

impl Schedule {
    pub const USUAL_WITHIN: u32 = 60;
    fn usual_within() -> u32 {
        Self::USUAL_WITHIN
    }
}

/// How a run went.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RunState {
    /// Its agent is mid-turn; it goes when the turn ends.
    Waiting,
    /// The agent has it, and its turn has not ended.
    Running,
    /// The turn it started ended.
    Done,
    /// Its gate said there is nothing to do: nobody was woken.
    Quiet,
    /// Not run: the last run had not ended.
    Skipped,
    Failed,
}

impl RunState {
    pub fn ended(self) -> bool {
        !matches!(self, RunState::Waiting | RunState::Running)
    }
}

/// One run of a schedule.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Run {
    pub id: String,
    pub schedule: String,
    pub at: u64,
    pub state: RunState,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ended: Option<u64>,
    /// The agent it went to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
    /// The opening of what the agent said at the end of its turn.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub said: Option<String>,
    /// Why it failed or was skipped.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
}

/// `POST /v1/agent/schedule`: an agent asks for a schedule. One of its own with the same name is replaced, and
/// either way nothing runs until he allows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MakeSchedule {
    pub from: Sender,
    pub name: String,
    pub when: When,
    #[serde(default)]
    pub prompt: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt_file: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gate: Option<Gate>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub fresh: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub within_minutes: Option<u32>,
}

/// What came of a [`MakeSchedule`]: the schedule, waiting on his card, or why not.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "made", rename_all = "snake_case")]
pub enum Made {
    Asking { schedule: Box<Schedule> },
    Refused { why: String },
}

/// A schedule with its newest runs, newest first, and when it runs next.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Listed {
    #[serde(flatten)]
    pub schedule: Schedule,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next: Option<u64>,
    #[serde(default)]
    pub runs: Vec<Run>,
}

/// `GET /v1/agent/schedules`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Schedules {
    /// Schedules are on here (`airband schedules on`): off, none of them runs.
    pub on: bool,
    pub schedules: Vec<Listed>,
}

/// `POST /v1/agent/schedule/{id}`: what to do to one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Act {
    Pause,
    Resume,
    /// Run it now, as if its time had come.
    Run,
    Remove,
}

/// The body of an [`Act`]: which, and who asks (nothing from his own command line).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Acting {
    pub act: Act,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<Sender>,
}

/// `POST /v1/agent/ask`: a question put to him on his phone as a card. His answer comes back to the agent as a
/// message under the question's id.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ask {
    pub from: Sender,
    pub question: String,
    /// The exact text the question is about (a draft, a list), shown whole beneath it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    /// Up to four short answers, as buttons. With none, he answers in words.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<String>,
    /// How long it stays open, in hours (at most a day).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hours: Option<u32>,
}

/// Where a question stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Asked {
    Waiting,
    Answered,
    /// Not answered in time, or withdrawn.
    Unanswered,
    /// It could not be put to him: why is said.
    NotAsked,
}

/// A question and its answer, as kept.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Question {
    pub id: String,
    pub state: Asked,
    /// The agent that asked, by id.
    pub agent: String,
    pub question: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<String>,
    pub asked: u64,
    /// His answer, as he gave it: a button's words, or his own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answer: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answered: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
}

impl Question {
    /// How many answers can be buttons, and how long each may be.
    pub const OPTIONS: usize = 4;
    pub const OPTION_LONGEST: usize = 28;
    /// How long a question stays open unless the agent says, and at most.
    pub const USUAL_HOURS: u32 = 12;
    pub const MOST_HOURS: u32 = 24;
}

/// A five-field cron: minute, hour, day of the month, month, day of the week (0 or 7 is Sunday). Each field is
/// `*`, a number, a range `a-b`, a step `*/n` or `a-b/n`, or a list of those; months and days may be named by
/// their first three letters. As cron has it, a day matches when either day field does, when both are given.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cron {
    minutes: u64,
    hours: u32,
    days: u32,
    months: u16,
    weekdays: u8,
    any_day: bool,
    any_weekday: bool,
}

/// The fields of one moment in his local time, as a cron reads them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Moment {
    pub minute: u8,
    pub hour: u8,
    /// 1 to 31.
    pub day: u8,
    /// 1 to 12.
    pub month: u8,
    /// 0 is Sunday.
    pub weekday: u8,
}

const MONTHS: [&str; 12] = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];
const WEEKDAYS: [&str; 7] = ["sun", "mon", "tue", "wed", "thu", "fri", "sat"];

impl Cron {
    pub fn parse(text: &str) -> Result<Cron, String> {
        let text = match text.trim() {
            "@hourly" => "0 * * * *",
            "@daily" | "@midnight" => "0 0 * * *",
            "@weekly" => "0 0 * * 0",
            "@monthly" => "0 0 1 * *",
            other => other,
        };
        let fields: Vec<&str> = text.split_whitespace().collect();
        let [minute, hour, day, month, weekday] = fields[..] else {
            return Err(format!("a cron has five fields (minute hour day month weekday), not {}: \"{text}\"", fields.len()));
        };
        let weekdays = field(weekday, 0, 7, &WEEKDAYS, "weekday")?;
        // 7 is Sunday too
        let weekdays = (weekdays | (weekdays >> 7)) & 0x7f;
        Ok(Cron {
            minutes: field(minute, 0, 59, &[], "minute")?,
            hours: field(hour, 0, 23, &[], "hour")? as u32,
            days: field(day, 1, 31, &[], "day")? as u32,
            months: field(month, 1, 12, &MONTHS, "month")? as u16,
            weekdays: weekdays as u8,
            any_day: day.starts_with('*'),
            any_weekday: weekday.starts_with('*'),
        })
    }

    pub fn matches(&self, m: Moment) -> bool {
        let bit = |set: u64, n: u8| set & (1u64 << n) != 0;
        let day = bit(u64::from(self.days), m.day);
        let weekday = bit(u64::from(self.weekdays), m.weekday);
        let day_ok = match (self.any_day, self.any_weekday) {
            (true, true) => true,
            (true, false) => weekday,
            (false, true) => day,
            (false, false) => day || weekday,
        };
        bit(self.minutes, m.minute) && bit(u64::from(self.hours), m.hour) && bit(u64::from(self.months), m.month) && day_ok
    }
}

/// One field of a cron, as the set of the numbers it matches (bit n for n).
fn field(text: &str, lo: u8, hi: u8, names: &[&str], what: &str) -> Result<u64, String> {
    let bad = || format!("the {what} field of a cron does not read: \"{text}\"");
    let number = |s: &str| -> Result<u8, String> {
        let s = s.to_ascii_lowercase();
        let n = match names.iter().position(|n| *n == s) {
            // named from the first: months from 1, weekdays from 0
            Some(at) => at as u8 + if lo == 1 { 1 } else { 0 },
            None => s.parse::<u8>().map_err(|_| bad())?,
        };
        if (lo..=hi).contains(&n) { Ok(n) } else { Err(format!("{n} is not a {what} ({lo} to {hi})")) }
    };
    let mut set = 0u64;
    for part in text.split(',') {
        let (range, step) = match part.split_once('/') {
            Some((r, s)) => (r, s.parse::<u8>().ok().filter(|s| *s > 0).ok_or_else(bad)?),
            None => (part, 1),
        };
        let (from, to) = match range {
            "*" => (lo, hi),
            r => match r.split_once('-') {
                Some((a, b)) => (number(a)?, number(b)?),
                // `5/15` is from 5 to the end, as cron has it
                None if step > 1 => (number(r)?, hi),
                None => {
                    let n = number(r)?;
                    (n, n)
                }
            },
        };
        if from > to {
            return Err(bad());
        }
        let mut n = from;
        while n <= to {
            set |= 1u64 << n;
            n = match n.checked_add(step) {
                Some(next) => next,
                None => break,
            };
        }
    }
    if set == 0 { Err(bad()) } else { Ok(set) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(minute: u8, hour: u8, day: u8, month: u8, weekday: u8) -> Moment {
        Moment { minute, hour, day, month, weekday }
    }

    #[test]
    fn a_cron_reads_its_fields_and_matches_by_them() {
        let c = Cron::parse("7,37 7-22 * * *").unwrap();
        assert!(c.matches(at(7, 7, 1, 1, 3)) && c.matches(at(37, 22, 9, 12, 0)));
        assert!(!c.matches(at(8, 7, 1, 1, 3)) && !c.matches(at(7, 23, 1, 1, 3)) && !c.matches(at(7, 6, 1, 1, 3)));
        let c = Cron::parse("47 8-22/2 * * *").unwrap();
        assert!(c.matches(at(47, 8, 1, 1, 1)) && c.matches(at(47, 22, 1, 1, 1)) && !c.matches(at(47, 9, 1, 1, 1)));
        let c = Cron::parse("*/10 * * * *").unwrap();
        assert!(c.matches(at(0, 3, 1, 1, 1)) && c.matches(at(50, 3, 1, 1, 1)) && !c.matches(at(55, 3, 1, 1, 1)));
        let c = Cron::parse("4,14,24,34,44,54 * * * *").unwrap();
        assert!(c.matches(at(54, 0, 1, 1, 1)) && !c.matches(at(5, 0, 1, 1, 1)));
    }

    #[test]
    fn weekdays_and_months_read_by_number_or_name_and_seven_is_sunday() {
        let weekday_mornings = Cron::parse("0 9 * * mon-fri").unwrap();
        assert!(weekday_mornings.matches(at(0, 9, 7, 12, 1)) && weekday_mornings.matches(at(0, 9, 11, 12, 5)));
        assert!(!weekday_mornings.matches(at(0, 9, 6, 12, 0)) && !weekday_mornings.matches(at(0, 9, 12, 12, 6)));
        let sundays = Cron::parse("17 10 * * 7").unwrap();
        assert!(sundays.matches(at(17, 10, 6, 12, 0)));
        assert_eq!(Cron::parse("0 0 1 jan *").unwrap(), Cron::parse("0 0 1 1 *").unwrap());
        assert_eq!(Cron::parse("@daily").unwrap(), Cron::parse("0 0 * * *").unwrap());
    }

    /// Both day fields given: a day matches when either does, as cron has it.
    #[test]
    fn with_both_day_fields_either_one_matches() {
        let c = Cron::parse("0 0 1 * 1").unwrap();
        assert!(c.matches(at(0, 0, 1, 5, 3)) && c.matches(at(0, 0, 9, 5, 1)) && !c.matches(at(0, 0, 9, 5, 3)));
    }

    #[test]
    fn a_cron_that_does_not_read_says_why() {
        for bad in ["", "* * * *", "60 * * * *", "* 24 * * *", "* * 0 * *", "*/0 * * * *", "5-1 * * * *", "x * * * *", "* * * * 8"] {
            assert!(Cron::parse(bad).is_err(), "{bad}");
        }
        assert!(When::Every { minutes: 0 }.check().is_err());
        assert!(When::Cron { cron: "7,37 7-22 * * *".into() }.check().is_ok());
    }

    #[test]
    fn a_schedule_and_its_answer_keep_their_shape() {
        let made = MakeSchedule { from: Sender::default(), name: "check".into(), when: When::Cron { cron: "@hourly".into() }, prompt: "Look".into(), prompt_file: None, gate: Some(Gate { command: "./check.sh".into(), within_seconds: 60 }), fresh: false, within_minutes: None };
        let text = serde_json::to_string(&made).unwrap();
        assert!(text.contains(r#""when":{"kind":"cron","cron":"@hourly"}"#), "{text}");
        assert_eq!(serde_json::from_str::<MakeSchedule>(&text).unwrap(), made);
        let gate: Gate = serde_json::from_str(r#"{"command":"true"}"#).unwrap();
        assert_eq!(gate.within_seconds, Gate::USUAL_WITHIN);
    }
}
