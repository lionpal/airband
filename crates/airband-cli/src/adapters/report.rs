//! `airband report`: the adapter for everything that has no adapter of its own. Any script can put an agent on
//! the radio with it.
use super::{Posted, post};
use airband_core::agent::{AgentEvent, Deliver, Event};
use std::io::Read;

/// `airband report`: the adapter for everything else. Any script can put an agent on the radio:
///
///   airband report --id build-7 --harness my-tool --cwd . --terminal tmux --pane %3 said "Tests pass. Ship it?"
///   echo "long message" | airband report --id build-7 --harness my-tool said -
///   airband report --id build-7 --harness my-tool show chart.png      (a picture for him, shown with what it says next)
///   airband report --id build-7 --harness my-tool permission "run the production migration"   (waits for his yes or no)
///   airband report --id build-7 --harness my-tool --within 120 permission "run it"   (the script stops waiting after 120 seconds)
///   airband report --id build-7 --harness my-tool made https://example.com/preview/7 "Checkout preview"   (a card for it)
///   airband report --id build-7 --harness my-tool signoff
///
/// `--meta key=value` (repeatable) records anything else about the agent: its model, a branch, a ticket.
pub(crate) fn run(args: &[String]) -> Result<Answer, String> {
    let read = crate::words("report", args, &["--id", "--harness", "--cwd", "--name", "--title", "--pid", "--meta", "--within", "--terminal", "--pane", "--deliver-command"], &["--held"])?;
    let mut agent = airband_core::agent::Agent { cwd: std::env::current_dir().ok().map(|p| p.display().to_string()), ..crate::adapters::agent_with(read.flag("id").unwrap_or_default(), read.flag("harness").unwrap_or_default()) };
    if let Some(cwd) = read.flag("cwd") {
        agent.cwd = Some(std::path::absolute(cwd).map_err(|e| e.to_string())?.display().to_string());
    }
    agent.name = read.flag("name").map(String::from);
    agent.title = read.flag("title").map(String::from);
    agent.pid = read.flag("pid").map(|p| p.parse().map_err(|_| "--pid needs a number")).transpose()?;
    for pair in read.all("meta") {
        let (k, v) = pair.split_once('=').ok_or("--meta takes key=value")?;
        agent.meta.insert(k.to_string(), v.into());
    }
    // how long a script waits on a request for leave before it settles it itself, if it says
    let within: Option<u64> = read.flag("within").map(|s| s.parse().ok().filter(|s| *s > 0).ok_or("--within needs a number of seconds")).transpose()?;
    let (terminal, pane) = (read.flag("terminal").map(String::from), read.flag("pane").map(String::from));
    // the tower started this agent and holds its input
    if read.is_on("held") {
        agent.deliver = Some(Deliver::Held);
    }
    // the program and its words as a JSON list, so a word may hold spaces or quotes
    if let Some(list) = read.flag("deliver-command") {
        let argv: Vec<String> = serde_json::from_str(list).map_err(|_| "--deliver-command takes the program and its words as a JSON list: [\"notify\", \"--to\", \"me\"]".to_string())?;
        if argv.is_empty() {
            return Err("--deliver-command needs a program to run".into());
        }
        agent.deliver = Some(Deliver::Command { argv });
    }
    // his words, and after a lone `--` words that start with dashes
    let rest: Vec<String> = read.rest.iter().chain(&read.after).cloned().collect();
    match (terminal, pane) {
        (Some(terminal), Some(pane)) => {
            if airband_core::catalog::terminal(&terminal).is_none() {
                let known: Vec<String> = airband_core::catalog::current().terminals.iter().map(|t| t.id.clone()).collect();
                return Err(format!("no terminal called \"{terminal}\" is known; these are: {}", known.join(", ")));
            }
            agent.deliver = Some(Deliver::Keys { terminal, pane });
        }
        (None, None) => {}
        _ => return Err("--terminal and --pane go together: the terminal, and its pane".into()),
    }
    if agent.id.is_empty() {
        return Err("--id is required: any name that stays the same for this agent's session".into());
    }
    if agent.harness.is_empty() {
        return Err(format!("--harness is required: the coding tool the agent runs in, by its id ({}, or your own)", super::names().join(", ")));
    }
    let body = || -> Result<String, String> {
        let words = rest[1..].join(" ");
        if words == "-" {
            let mut s = String::new();
            std::io::stdin().read_to_string(&mut s).map_err(|e| e.to_string())?;
            return Ok(s.trim().to_string());
        }
        if words.is_empty() { Err("say what it said: text, or - to read standard input".into()) } else { Ok(words) }
    };
    // Asking permission is not an event: it waits for his answer and says it with the exit status
    // ([`Answer::code`]), so a script can write
    //   airband report --id build-7 permission "run the production migration" && ./migrate
    if rest.first().map(String::as_str) == Some("permission") {
        let what = rest[1..].join(" ");
        if what.is_empty() {
            return Err("say what it wants to do: permission \"run the production migration\"".into());
        }
        let until = within.map(|s| airband_core::clock::now_secs() + s);
        let ask = airband_core::agent::PermissionAsk { always: None, question_behavior: None, schema: airband_core::schema::Schema::newest(), agent, what, detail: String::new(), question: None, until, settled_in: None, call: None };
        return Ok(match super::ask_him(&ask) {
            Some((true, _)) => Answer::Allowed,
            Some((false, reason)) => Answer::Refused(reason),
            None => Answer::Unanswered,
        });
    }
    let event = match rest.first().map(String::as_str) {
        Some("checkin") => Event::Checkin,
        Some("working") => Event::Working,
        Some("took") => Event::Took { receipt: body()? },
        Some("said") => Event::Said { text: body()?, kind: None, turn: None },
        Some("asked") => Event::Said { text: body()?, kind: Some(airband_core::agent::Attention::NeedsYou), turn: None },
        Some("notice") => Event::Notice { text: body()?, leave: false },
        // a picture goes with the next thing the agent says: `show` for one he should see, `picture` for one it only looked at
        Some(word @ ("picture" | "show")) => Event::Picture { path: std::path::absolute(rest.get(1).ok_or("give the picture's file")?).map_err(|e| e.to_string())?.display().to_string(), shown: word == "show" },
        // something it made that lives at a web address, shown with the next thing it says: `made <address> [title]`
        Some("made") => Event::Made { address: rest.get(1).filter(|a| airband_core::links::web(a).is_some()).ok_or("give the web address of what was made")?.clone(), title: rest.get(2).cloned(), kind: None },
        Some("doing") => Event::Activity { commentary: false, text: body()? },
        // what it runs on: `model "<its name>" high`; the effort is left off where the harness has none
        Some("model") => Event::Model { name: rest.get(1).ok_or("give the model's name")?.clone(), effort: rest.get(2).cloned() },
        Some("signoff") => Event::Signoff,
        _ => return Err("expected one of: checkin, took <receipt>, working, doing <text>, model <name> [effort], said <text>, asked <text>, notice <text>, show <picture file>, picture <picture file>, made <address> [title], signoff".into()),
    };
    said(post(&AgentEvent::new(agent, event))).map(|()| Answer::Done)
}

/// What `airband report` came to, as a script reads it from the exit status.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Answer {
    /// The report was taken, or kept for the tower.
    Done,
    /// He allowed what it asked leave for.
    Allowed,
    /// He refused it, with his reason when he gave one.
    Refused(String),
    /// Nobody answered in time, or there was nobody to ask: it asks some other way.
    Unanswered,
}

impl Answer {
    /// The exit status for what came of it: 0 done or allowed; 1 he refused; 2 no answer; and
    /// [`Answer::FAILED`] when it could not be done or asked at all.
    pub(crate) fn code(&self) -> i32 {
        match self {
            Answer::Done | Answer::Allowed => 0,
            Answer::Refused(_) => 1,
            Answer::Unanswered => 2,
        }
    }
    /// The exit status when the report could not be made or the question not asked (a mistake in the command,
    /// a report the tower refused or lost): never one a script could take for his answer.
    pub(crate) const FAILED: i32 = 3;
}

/// `airband report` run: what it came to said, and the exit status for it.
pub(crate) fn exit_code(args: &[String]) -> i32 {
    match run(args) {
        Ok(answer) => {
            if let Answer::Refused(reason) = &answer
                && !reason.is_empty()
            {
                println!("{reason}");
            }
            answer.code()
        }
        Err(e) => {
            eprintln!("airband: {e}");
            Answer::FAILED
        }
    }
}

/// What `airband report` comes to: done when the tower took the event or it is kept for the tower, so a
/// script that tries again on failure does not send it twice; a failure only when it is lost.
fn said(posted: Posted) -> Result<(), String> {
    match posted {
        Posted::Taken => Ok(()),
        Posted::Kept => {
            eprintln!("airband did not answer; the report is kept and handed over when it is back.");
            Ok(())
        }
        Posted::Refused(why) => Err(format!("airband refused the report: {why}")),
        Posted::Lost => Err("airband did not answer, and the report could not be kept (is it running? `airband status`)".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_script_tells_his_no_from_a_command_that_could_not_ask() {
        let args = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!([Answer::Done, Answer::Allowed, Answer::Refused("not now".into()), Answer::Unanswered].map(|a| a.code()), [0, 0, 1, 2]);
        // a mistake in the command is no refusal of his
        assert_eq!(exit_code(&args(&["--id", "b", "--harness", "t", "--within", "soon", "permission", "deploy"])), Answer::FAILED);
        assert_eq!(exit_code(&args(&["--harness", "t", "permission", "deploy"])), Answer::FAILED);
        assert_ne!(Answer::FAILED, Answer::Refused(String::new()).code());
    }

    #[test]
    fn its_words_are_read_as_every_command_reads_its_words() {
        let args = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        // a mistyped flag is refused, never taken for what the agent said
        assert!(run(&args(&["--id", "b", "--harness", "t", "--hrness", "x", "said", "hi"])).unwrap_err().contains("--hrness"));
        assert!(run(&args(&["--id", "b", "--harness", "t", "--meta", "nokey", "said", "hi"])).unwrap_err().contains("key=value"));
    }

    #[test]
    fn a_report_kept_for_the_tower_is_done_and_only_a_lost_one_fails() {
        assert!(said(Posted::Taken).is_ok());
        assert!(said(Posted::Kept).is_ok());
        assert!(said(Posted::Lost).is_err());
        assert!(said(Posted::Refused("not an agent".into())).is_err());
    }
}
