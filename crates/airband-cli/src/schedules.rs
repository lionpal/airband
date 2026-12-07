//! `airband schedules`: his schedules on this computer, each with its newest runs, and his switch for them. An
//! agent makes them with the `schedule` tool of `airband mcp`, and he allows each on his phone; here he can see
//! them all and pause, resume, run now or remove any (docs/design/schedules.md). The same calls are what the MCP
//! tools make, with the agent asking named by what its command can tell (`teammates::sender`).
use crate::config::Config;
use crate::teammates::{read, sender};
use airband_core::agent::at;
use airband_core::schedule::{Act, Acting, Ask, Listed, Made, MakeSchedule, Question, RunState, Schedules};
use std::time::Duration;

/// How long the tower has to answer.
const WITHIN: Duration = Duration::from_secs(30);

fn tower(cfg: &Config) -> crate::adapters::TowerHere {
    crate::adapters::TowerHere::here(cfg, WITHIN)
}

pub(crate) fn make(cfg: &Config, mut ask: MakeSchedule) -> Result<Made, String> {
    ask.from = sender();
    read(tower(cfg).call::<at::MakeSchedule>(None, &Default::default(), Some(&ask)))
}

pub(crate) fn list(cfg: &Config) -> Result<Schedules, String> {
    read(tower(cfg).call::<at::Schedules>(None, &Default::default(), None))
}

/// `by_agent`: asked by an agent, which may change only its own; else his own command line.
pub(crate) fn act(cfg: &Config, id: &str, act: Act, by_agent: bool) -> Result<Listed, String> {
    let acting = Acting { act, from: by_agent.then(sender) };
    read(tower(cfg).call::<at::ActOn>(Some(id), &Default::default(), Some(&acting)))
}

pub(crate) fn ask(cfg: &Config, mut ask: Ask) -> Result<Question, String> {
    ask.from = sender();
    read(tower(cfg).call::<at::Ask>(None, &Default::default(), Some(&ask)))
}

pub(crate) fn asked(cfg: &Config, id: &str) -> Result<Question, String> {
    read(tower(cfg).call::<at::Asked>(Some(id), &Default::default(), None))
}

/// When, in his local time, as the list says it.
fn local(secs: u64) -> String {
    jiff::Timestamp::from_second(i64::try_from(secs).unwrap_or(0)).map(|t| t.to_zoned_datetime(jiff::tz::TimeZone::system()).strftime("%a %d %b %H:%M").to_string()).unwrap_or_else(|_| secs.to_string())
}

const ON: &str = "Schedules are on here. Agents can make them with their schedule tool, and you allow each one on your phone. This is experimental: airband schedules off turns it off.";
const OFF_SAID: &str = "Schedules are off here: none runs, and agents don't have the tools to make them. Those you have are kept.";

/// `airband schedules [on | off | pause <id> | resume <id> | run <id> | remove <id>] [--json]`.
pub(crate) fn command(cfg: Config, args: &[String]) -> Result<(), String> {
    let w = crate::words("schedules", args, &[], &["--json"])?;
    let rest: Vec<&str> = w.rest.iter().map(String::as_str).collect();
    match rest.as_slice() {
        [switch @ ("on" | "off")] => {
            let on = *switch == "on";
            crate::config::change(|c| {
                c.schedules_on = on;
                Ok(())
            })?;
            println!("{}", if on { ON } else { OFF_SAID });
            if on {
                println!("Agents see the new tools once their coding tool starts airband's tools again (a new session, or /mcp).");
            }
            Ok(())
        }
        [verb @ ("pause" | "resume" | "run" | "remove"), id] => {
            let act = match *verb {
                "pause" => Act::Pause,
                "resume" => Act::Resume,
                "run" => Act::Run,
                _ => Act::Remove,
            };
            let done = act_of(&cfg, id, act)?;
            if w.is_on("json") {
                println!("{}", serde_json::to_string(&done).expect("a schedule writes"));
            } else {
                println!("{}: {}", done.schedule.name, if act == Act::Remove { "removed".to_string() } else { format!("{:?}", done.schedule.state).to_lowercase() });
            }
            Ok(())
        }
        [] => {
            let all = list(&cfg)?;
            if w.is_on("json") {
                println!("{}", serde_json::to_string(&all).expect("the list writes"));
                return Ok(());
            }
            if !all.on {
                println!("{OFF_SAID} airband schedules on turns them on.");
            }
            if all.schedules.is_empty() {
                println!("No schedules. Ask an agent: \"every weekday at 9, ...\"");
            }
            for l in &all.schedules {
                let s = &l.schedule;
                let whom = if s.fresh { format!("a new agent in {}", s.cwd) } else { s.callsign.clone() };
                println!("{}  {}  [{}]", s.id, s.name, format!("{:?}", s.state).to_lowercase());
                println!("    {} in {whom}{}", s.when.said(), s.gate.as_ref().map(|g| format!(", after: {}", g.command)).unwrap_or_default());
                if let Some(next) = l.next {
                    println!("    next: {}", local(next));
                }
                for r in &l.runs {
                    let how = match r.state {
                        RunState::Done => r.said.as_deref().map(|s| format!("done: {}", s.lines().next().unwrap_or_default())).unwrap_or_else(|| "done".into()),
                        RunState::Quiet => "nothing to do".into(),
                        state => format!("{}{}", format!("{state:?}").to_lowercase(), r.why.as_deref().map(|w| format!(": {w}")).unwrap_or_default()),
                    };
                    println!("    {}  {how}", local(r.at));
                }
            }
            Ok(())
        }
        _ => Err("airband schedules [on | off | pause <id> | resume <id> | run <id> | remove <id>] [--json]".into()),
    }
}

/// Acting on one named by the start of its id, as the list shows it.
fn act_of(cfg: &Config, id: &str, a: Act) -> Result<Listed, String> {
    let all = list(cfg)?;
    let found: Vec<&Listed> = all.schedules.iter().filter(|l| l.schedule.id.starts_with(id) || l.schedule.name.eq_ignore_ascii_case(id)).collect();
    match found.as_slice() {
        [one] => act(cfg, &one.schedule.id, a, false),
        [] => Err(format!("no schedule is called {id}")),
        _ => Err(format!("{id} could mean {} schedules: give more of its id", found.len())),
    }
}
