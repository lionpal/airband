//! `airband engine`: the agents defined in airband's memory, as this computer sees them, with their triggers and
//! newest runs; his switch for the engine; running one now; publishing an event; and searching memory
//! (docs/design/agents.md). The same calls are what the MCP tools make, with the agent asking named by what its
//! command can tell (`teammates::sender`).
use crate::config::Config;
use crate::teammates::{read, sender};
use airband_core::agent::at;
use airband_core::engine::{AgentState, EngineListed, Publish, Published, Ran, Recall, Recalled, RunNow};
use airband_core::schedule::{Ask, Question, RunState};
use std::time::Duration;

/// How long the tower has to answer.
const WITHIN: Duration = Duration::from_secs(30);

fn tower(cfg: &Config) -> crate::adapters::TowerHere {
    crate::adapters::TowerHere::here(cfg, WITHIN)
}

pub(crate) fn list(cfg: &Config) -> Result<EngineListed, String> {
    read(tower(cfg).call::<at::Engine>(None, &Default::default(), None))
}

/// `by_agent`: asked by an agent; else his own command line.
pub(crate) fn run(cfg: &Config, name: &str, prompt: Option<String>, by_agent: bool) -> Result<Ran, String> {
    let from = if by_agent { Some(sender()) } else { crate::teammates::command_sender(cfg)? };
    run_as(cfg, from, name, prompt)
}
pub(crate) fn run_as(cfg: &Config, from: Option<airband_core::peer::local::Sender>, name: &str, prompt: Option<String>) -> Result<Ran, String> {
    let ask = RunNow { id: None, name: name.to_string(), prompt, from };
    read(tower(cfg).call::<at::RunAgent>(None, &Default::default(), Some(&ask)))
}

pub(crate) fn set_worker_as(cfg: &Config, from: airband_core::peer::local::Sender, name: &str, file: Option<String>) -> Result<airband_core::engine::WorkerSet, String> {
    let ask = airband_core::engine::SetWorker { name: name.to_string(), file, from: Some(from) };
    read(tower(cfg).call::<at::SetWorker>(None, &Default::default(), Some(&ask)))
}

pub(crate) fn finish_as(cfg: &Config, from: airband_core::peer::local::Sender, name: &str, why: &str) -> Result<airband_core::engine::WorkerSet, String> {
    let ask = airband_core::engine::Finish { name: name.to_string(), why: why.to_string(), from: Some(from) };
    read(tower(cfg).call::<at::Finish>(None, &Default::default(), Some(&ask)))
}

pub(crate) fn publish(cfg: &Config, topic: &str, text: &str, by_agent: bool) -> Result<Published, String> {
    let from = if by_agent { Some(sender()) } else { crate::teammates::command_sender(cfg)? };
    publish_as(cfg, from, topic, text)
}
pub(crate) fn publish_as(cfg: &Config, from: Option<airband_core::peer::local::Sender>, topic: &str, text: &str) -> Result<Published, String> {
    let ask = Publish { topic: topic.to_string(), text: text.to_string(), from };
    read(tower(cfg).call::<at::PublishEvent>(None, &Default::default(), Some(&ask)))
}

pub(crate) fn recall(cfg: &Config, query: &str, most: Option<u32>) -> Result<Recalled, String> {
    let ask = Recall { query: query.to_string(), most };
    read(tower(cfg).call::<at::Recall>(None, &Default::default(), Some(&ask)))
}

pub(crate) fn ask_as(cfg: &Config, from: airband_core::peer::local::Sender, mut ask: Ask) -> Result<Question, String> {
    ask.from = from;
    read(tower(cfg).call::<at::Ask>(None, &Default::default(), Some(&ask)))
}

pub(crate) fn asked(cfg: &Config, id: &str) -> Result<Question, String> {
    read(tower(cfg).call::<at::Asked>(Some(id), &Default::default(), None))
}

/// When, in his local time, as the list says it.
pub(crate) fn local(secs: u64) -> String {
    jiff::Timestamp::from_second(i64::try_from(secs).unwrap_or(0)).map(|t| t.to_zoned_datetime(jiff::tz::TimeZone::system()).strftime("%a %d %b %H:%M").to_string()).unwrap_or_else(|_| secs.to_string())
}

const USAGE: &str = "airband engine [run <agent> [words] | event <topic> [words] | recall <words> | git <remote> | git off] [--json]";

/// `airband engine ...`.
pub(crate) fn command(cfg: Config, args: &[String]) -> Result<(), String> {
    let w = crate::words("engine", args, &[], &["--json"])?;
    let rest: Vec<&str> = w.rest.iter().map(String::as_str).collect();
    let json = w.is_on("json");
    let print = |v: &dyn erased::Json| println!("{}", v.json());
    match rest.as_slice() {
        // agent teams are always on now: the old switch says so, and changes nothing
        ["on" | "off"] => {
            println!("Agent teams are always on: an agent in memory runs once you allow it on your phone, and you pause each on its card (or all from the Agents page).");
            Ok(())
        }
        ["git", "off"] => {
            crate::config::change(|c| {
                c.memory_git = None;
                Ok(())
            })?;
            println!("Memory is no longer backed up to git from this computer. What was pushed stays where it is.");
            Ok(())
        }
        ["git", remote] => {
            crate::config::change(|c| {
                c.memory_git = Some(remote.to_string());
                Ok(())
            })?;
            println!("Memory will be backed up to {remote} from this computer, as one repo, a few minutes after it changes. It goes with your own git sign-in. A file that holds what looks like a secret is never pushed (nor copied to your other computers); airband engine lists any it leaves out, with why. Turn it on for one computer only.");
            Ok(())
        }
        ["run", name, words @ ..] => {
            let prompt = (!words.is_empty()).then(|| words.join(" "));
            let ran = run(&cfg, name, prompt, false)?;
            if json {
                print(&ran);
                return Ok(());
            }
            match ran {
                Ran::Started { run } => println!("{name}: run {} started", run.id),
                Ran::Refused { why } => return Err(why),
            }
            Ok(())
        }
        ["event", topic, words @ ..] => {
            let published = publish(&cfg, topic, &words.join(" "), false)?;
            if json {
                print(&published);
                return Ok(());
            }
            match published {
                Published::Done { event } => println!("published {} ({})", event.topic, event.id),
                Published::Refused { why } => return Err(why),
            }
            Ok(())
        }
        ["recall", words @ ..] if !words.is_empty() => {
            let found = recall(&cfg, &words.join(" "), None)?;
            if json {
                print(&found);
                return Ok(());
            }
            if found.found.is_empty() {
                println!("Nothing found in memory ({}) or the newest events.", found.memory);
            }
            for f in &found.found {
                println!("{}  ({})\n    {}", f.path, local(f.at), f.text.replace('\n', " "));
            }
            Ok(())
        }
        [] => {
            let all = list(&cfg)?;
            if json {
                print(&all);
                return Ok(());
            }
            shown(&all);
            Ok(())
        }
        _ => Err(USAGE.into()),
    }
}

fn shown(all: &EngineListed) {
    if !all.on {
        println!("The tower here is older, and its agent teams are off: update it (airband update).");
    }
    println!("Memory: {}", all.memory);
    if all.agents.is_empty() {
        println!("No agents in memory yet. Ask an agent: \"watch research, and every couple of hours ...\"; it writes the agent's file in agents/, and you allow it on your phone.");
    }
    for a in &all.agents {
        let state = match a.state {
            AgentState::Here => "runs here".to_string(),
            AgentState::Elsewhere => format!("runs on {}", a.holder.as_deref().unwrap_or("another computer")),
            other => format!("{other:?}").to_lowercase(),
        };
        println!("{}  [{state}]  {}", a.name, a.path);
        if let Some(why) = &a.why {
            println!("    {why}");
        }
        for l in &a.triggers {
            let s = &l.schedule;
            println!("    {}{}", s.when.said(), s.gate.as_ref().map(|g| format!(", after: {}", g.command)).unwrap_or_default());
            if let Some(next) = l.next {
                println!("        next: {}", local(next));
            }
            for r in &l.runs {
                let how = match r.state {
                    RunState::Done => r.said.as_deref().map(|s| format!("done: {}", s.lines().next().unwrap_or_default())).unwrap_or_else(|| "done".into()),
                    RunState::Quiet => "nothing to do".into(),
                    state => format!("{}{}", format!("{state:?}").to_lowercase(), r.why.as_deref().map(|w| format!(": {w}")).unwrap_or_default()),
                };
                println!("        {}  {how}", local(r.at));
            }
        }
    }
    if !all.events.is_empty() {
        println!("Newest events:");
        for e in all.events.iter().take(10) {
            println!("    {}  {} from {}: {}", local(e.at), e.topic, e.from, e.text.lines().next().unwrap_or_default());
        }
    }
}

/// Anything the command prints as JSON.
mod erased {
    pub(super) trait Json {
        fn json(&self) -> String;
    }
    impl<T: serde::Serialize> Json for T {
        fn json(&self) -> String {
            serde_json::to_string(self).expect("it writes")
        }
    }
}
