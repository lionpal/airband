//! What an agent runs to ask an agent on another of his computers, or on this one (`airband.peer/1`): `airband send
//! <computer>/<agent> "..."`, `airband task`, `airband cancel`, `airband peers`. Each asks the tower on this
//! computer with its own token, as `airband report` does, and names the agent asking by what its command can tell
//! ([`sender`]); the tower refuses one it does not know. `airband peers off|on` is his switch for this computer.
use crate::config::Config;
use airband_core::agent::at;
use airband_core::peer::{self, Address, Refused, a2a::TaskState, local};
use airband_io::http::Said;
use std::time::Duration;

/// What an agent is told while messages between agents are turned off here (`airband peers off`).
pub(crate) const OFF: &str = "Messages between agents are off. Turn them on with airband peers on or in airband's Settings.";


/// What `airband peers move on` says: his other computers can take sessions from this one.
const MOVES_ON: &str = "Your other computers can take a session from this one (airband move on that computer): it carries on there and ends here. This is experimental: airband peers move off turns it off.";
/// And `airband peers move off`.
const MOVES_OFF: &str = "Your other computers can't take sessions from this one.";

/// How long a held request may take: longer than the tower holds one.
const HELD_WITHIN: Duration = Duration::from_secs(40);
/// How long the tower has to answer one that is not held (a send, which reaches the other computer first).
const ASK_WITHIN: Duration = Duration::from_secs(60);
/// How long the tower has to copy the files a message carries before it answers.
const FILES_WITHIN: Duration = Duration::from_secs(120);

/// Which agent is asking, as this command can tell: the id its holder gave it, the id its delivery command runs
/// with, and the processes it runs under.
pub(crate) fn sender() -> local::Sender {
    local::Sender { held: crate::adapters::env(crate::vars::HELD_ID), agent: crate::adapters::env(crate::vars::AGENT_ID), ancestors: crate::platform::ancestors() }
}

/// Whether a command issued by a coding session must carry its agent identity.
pub(crate) fn command_sender(cfg: &Config) -> Result<Option<local::Sender>, String> {
    let caller = sender();
    if crate::adapters::held() || caller.agent.is_some() || crate::adapters::env(crate::vars::INTERNAL).is_some() {
        return Ok(Some(caller));
    }
    let checked = tower(cfg, Duration::from_secs(2)).call::<at::Caller>(None, &Default::default(), Some(&caller));
    let agent = match checked {
        // A human can send to a pairing link or queue a message while the local tower is stopped.
        // Older towers also keep session PIDs, though they don't answer the caller endpoint.
        Err(airband_io::http::Error::NotThere | airband_io::http::Error::TimedOut) | Ok(Said::Trouble(404 | 405)) => {
            crate::tower::saved_caller(&crate::config::dir().join("airband.db"), &caller.ancestors)?
        }
        other => read(other)?,
    };
    Ok(agent.then_some(caller))
}

/// Whether `airband send`'s words are a message for another computer's agent rather than his own words from
/// this terminal: two words of which the first is `<computer>/<agent>`, or a task to wait on.
pub(crate) fn is_for_another_computer(args: &[String]) -> bool {
    let plain: Vec<&String> = args.iter().filter(|a| !a.starts_with("--")).collect();
    args.iter().any(|a| a == "--wait" || a == "--thread" || a == "--start") || (plain.len() == 2 && Address::parse(plain[0]).is_some())
}

fn tower(cfg: &Config, within: Duration) -> crate::adapters::TowerHere {
    crate::adapters::TowerHere::here(cfg, within)
}

/// What a route answered, or why it said nothing that can be read.
pub(crate) fn read<A>(said: Result<Said<A>, airband_io::http::Error>) -> Result<A, String> {
    match said {
        Ok(Said::Took(a)) => Ok(a),
        Ok(Said::No(no)) => Err(no.reason().map(String::from).unwrap_or_else(|| format!("the tower refused it ({})", no.status()))),
        // a route this tower does not have: it is older than this command
        Ok(Said::Trouble(404)) => Err("airband on this computer is older than this command: restart it (airband install)".into()),
        Ok(Said::Trouble(status)) => Err(format!("the tower answered {status}")),
        Err(e) => Err(format!("airband is not running here ({e})")),
    }
}

/// A send: answered at once with the task.
pub(crate) fn send_message(cfg: &Config, to: Address, text: String, thread: Option<String>, send_now: bool) -> Result<local::TaskView, String> {
    send_with(cfg, local::Send { send_now, from: sender(), to, text, thread, start: false, start_as: None, files: Vec::new(), reason: None, secret: false })
}

/// The same, as it is asked: with files, and a reason for one from where his secrets live. The tower copies the
/// files before it answers, so it has as long as it has to keep files he is sent.
pub(crate) fn send_with(cfg: &Config, ask: local::Send) -> Result<local::TaskView, String> {
    let within = if ask.files.is_empty() { ASK_WITHIN } else { ASK_WITHIN + FILES_WITHIN };
    read(tower(cfg, within).call::<at::Send>(None, &Default::default(), Some(&ask)))
}

/// Files to go back with the answer this agent is writing to another agent's task.
pub(crate) fn answer_files_as(cfg: &Config, from: local::Sender, files: Vec<String>) -> Result<peer::files::AnswerTaken, String> {
    let ask = peer::files::AnswerFiles { from, files };
    read(tower(cfg, FILES_WITHIN).call::<at::AnswerFiles>(None, &Default::default(), Some(&ask)))
}

/// A new agent started in a team or folder on this computer or another (`to`'s agent part names the team, or
/// blank for the asking agent's own team on this computer), with `text` as its first message and optional
/// tool/model/effort/name (`start_as`): answered at once with the task.
pub(crate) fn start_agent(cfg: &Config, to: Address, text: String, start_as: Option<peer::StartOptions>) -> Result<local::TaskView, String> {
    start_agent_as(cfg, sender(), to, text, start_as)
}
pub(crate) fn start_agent_as(cfg: &Config, from: local::Sender, to: Address, text: String, start_as: Option<peer::StartOptions>) -> Result<local::TaskView, String> {
    let ask = local::Send { send_now: false, from, to, text, thread: None, start: true, start_as, files: Vec::new(), reason: None, secret: false };
    read(tower(cfg, ASK_WITHIN).call::<at::Send>(None, &Default::default(), Some(&ask)))
}

/// A task as it stands, or as it next changes within `wait` seconds.
pub(crate) fn task(cfg: &Config, id: &str, wait: u64) -> Result<local::TaskView, String> {
    match tower(cfg, HELD_WITHIN).call::<at::Task>(Some(id), &local::TaskQuery { wait }, None) {
        Ok(Said::No(no)) if no.status() == 404 && no.reason().is_none() => Err(GONE.into()),
        said => read(said),
    }
}

/// A task airband here has no record of: it keeps one until it has ended and airband has restarted since.
const GONE: &str = "airband on this computer has no task by that id: the id is wrong, or the task ended before airband here last restarted. An answer that came before then was delivered to you as a message.";

/// A task once it has ended.
pub(crate) fn wait_for(cfg: &Config, id: &str) -> Result<local::TaskView, String> {
    loop {
        let t = task(cfg, id, 25)?;
        if t.state.ended() {
            return Ok(t);
        }
    }
}

pub(crate) fn cancel_task(cfg: &Config, id: &str) -> Result<local::TaskView, String> {
    read(tower(cfg, ASK_WITHIN).call::<at::Cancel>(Some(id), &Default::default(), None))
}

/// Manage another agent on this computer or a linked computer (stop, end, archive, hide, remove, rename, restart).
pub(crate) fn manage_agent_as(cfg: &Config, from: local::Sender, to: Address, action: peer::ManageAction, name: Option<String>) -> Result<peer::Managed, String> {
    let ask = local::Manage { from, to, action, name };
    read(tower(cfg, ASK_WITHIN).call::<at::Manage>(None, &Default::default(), Some(&ask)))
}

/// How long a move may take: its files pulled through the relay a part at a time, and a clone when it needs one.
const MOVE_WITHIN: Duration = Duration::from_secs(20 * 60);

/// Bring a session here from another computer: answered once it runs here, or with why not.
pub(crate) fn move_session(cfg: &Config, from: Address, workspace: bool, into: Option<String>) -> Result<local::Moved, String> {
    let ask = local::Move { from, workspace, into };
    read(tower(cfg, MOVE_WITHIN).call::<at::Move>(None, &Default::default(), Some(&ask)))
}

/// `airband move <computer>/<agent> [--workspace] [--into <folder>] [--json]`.
pub(crate) fn move_command(cfg: &Config, args: &[String]) -> Result<(), String> {
    let w = crate::words("move", args, &["--into"], &["--workspace", "--json"])?;
    let [from] = w.rest.as_slice() else { return Err("airband move <computer>/<agent> [--workspace] [--into <folder>]".into()) };
    let from = Address::parse(from).ok_or("name the agent as <computer>/<agent>, as airband peers lists them")?;
    let into = w.flags.get("into").and_then(|v| v.last().cloned());
    let moved = move_session(cfg, from, w.is_on("workspace"), into)?;
    if w.is_on("json") {
        println!("{}", serde_json::to_string(&moved).expect("what came of it writes as JSON"));
        return Ok(());
    }
    match moved {
        local::Moved::Here { callsign, folder, work, .. } => {
            println!("{callsign} runs here now, in {folder}.");
            if let Some(work) = work {
                println!("{work}");
            }
            Ok(())
        }
        local::Moved::NotMoved { why, .. } => Err(why),
    }
}

/// This computer and his other computers, and their agents, as the agent asking sees them: not itself among this
/// computer's. A tower older than this command lists them without leaving it out.
pub(crate) fn peers_list(cfg: &Config) -> Result<local::Peers, String> {
    peers_list_as(cfg, &sender())
}
pub(crate) fn peers_list_as(cfg: &Config, from: &local::Sender) -> Result<local::Peers, String> {
    match tower(cfg, ASK_WITHIN).call::<at::Agents>(None, &Default::default(), Some(from)) {
        Ok(Said::Trouble(404 | 405)) => read(tower(cfg, ASK_WITHIN).call::<at::Peers>(None, &Default::default(), None)),
        said => read(said),
    }
}

/// A task's state in a word.
fn state_word(state: TaskState) -> &'static str {
    match state {
        TaskState::Submitted => "submitted",
        TaskState::Working => "working",
        TaskState::InputRequired => "waiting for the user",
        TaskState::AuthRequired => "waiting for the user's permission",
        TaskState::Completed => "completed",
        TaskState::Failed => "failed",
        TaskState::Canceled => "canceled",
        TaskState::Rejected => "rejected",
    }
}

/// Why it was refused, in words for an agent.
fn refused_words(r: &Refused) -> String {
    match r {
        Refused::Off => OFF.into(),
        Refused::HopLimit { hop } => format!("it would be hop {hop}, past the limit of {}", peer::HOP_MOST),
        Refused::Paused { why: peer::Paused::Thread } => format!("this thread has carried {} messages", peer::THREAD_MOST),
        Refused::Paused { why: peer::Paused::Hour } => "an older Airband tower reached its hourly message limit".into(),
        Refused::NoSuchAgent { names } => format!("no agent there has that name (there: {})", list(names)),
        Refused::SelfAddress => "that address is your own session; an agent cannot send a message to itself".into(),
        Refused::Several { names } => format!("several agents have that name: {}", list(names)),
        Refused::UnknownSender => "airband here does not know which of its agents is asking".into(),
        Refused::Stopped => "the user stopped this thread".into(),
        Refused::NoSuchComputer { names } => format!("no computer of that name is linked (linked: {})", list(names)),
        Refused::Unreachable => "the other computer could not be reached".into(),
        Refused::OtherVersion => "the other computer's airband does not speak this".into(),
        Refused::NotStarted => "the user did not start an agent there".into(),
        Refused::CannotInterrupt => "Send Now is off for this agent. The user can turn on Can interrupt other agents in its agent menu.".into(),
        Refused::TurnedAway => "the agent's tool could not accept the message".into(),
        Refused::File { file, why: NotShared::TooLarge } => format!("{file} is larger than the {} MB one file may be", airband_core::peer::files::FILE_MOST / (1024 * 1024)),
        Refused::File { file, why: NotShared::TooMany } => format!("{file} is past the {} files a message carries", airband_core::agent::SHARE_MOST),
        Refused::File { file, why } => format!("{file} cannot be sent ({})", serde_json::to_value(why).ok().and_then(|v| v.as_str().map(String::from)).unwrap_or_default()),
        Refused::TooMuch { bytes, most } => format!("its files are {} MB together, past the {} MB one message carries", bytes.div_ceil(1024 * 1024), most / (1024 * 1024)),
        Refused::NeedsReason => "its files are secret: send them again with a reason, and the user is asked on their phone to allow them".into(),
        Refused::Empty => "it has no words and no files".into(),
        Refused::NotApproved => "the user did not allow the secret files to be sent".into(),
    }
}

use airband_core::agent::NotShared;

fn list(names: &[String]) -> String {
    if names.is_empty() { "none".into() } else { names.join(", ") }
}

fn print_task(t: &local::TaskView, json: bool) {
    if json {
        println!("{}", serde_json::to_string(t).expect("a task writes as JSON"));
        return;
    }
    let waiting = match t.note.waiting {
        Some(peer::Waiting::AtKeyboard) => " (held at the keyboard for the user)",
        Some(peer::Waiting::Queued) => " (waiting for the agent's turn to end)",
        Some(peer::Waiting::StartCard) => " (asking the user to start an agent there)",
        Some(peer::Waiting::Approval) => " (asking the user to allow a file that holds secrets)",
        None => "",
    };
    println!("task {} to {}: {}{waiting}", t.id, t.to, state_word(t.state));
    if let Some(hint) = &t.send_now_hint {
        println!("{hint}");
    }
    if let Some(r) = &t.note.refused {
        println!("{}", refused_words(r));
    }
    if let Some(reply) = &t.reply {
        println!("\n{reply}");
    }
}

/// `airband send <computer>/<agent> "..." [--thread <id>] [--send-now] [--wait] [--json]`, `airband send --start
/// [<computer>/]<team> "..." [--tool <tool>] [--model <model>] [--effort <effort>] [--name <name>]`, or `airband send --wait <task>`.
pub(crate) fn send(cfg: &Config, args: &[String]) -> Result<(), String> {
    let w = crate::words("send", args, &["--thread", "--tool", "--model", "--effort", "--name"], &["--wait", "--json", "--start", "--send-now"])?;
    if w.is_on("send-now") && (w.is_on("start") || w.rest.len() != 2) {
        return Err("--send-now needs an existing agent and a message".into());
    }
    let json = w.is_on("json");
    let opts = peer::StartOptions {
        tool: w.flag("tool").map(String::from),
        model: w.flag("model").map(String::from),
        effort: w.flag("effort").map(String::from),
        name: w.flag("name").map(String::from),
        bypass: false,
    };
    let start_as = (!opts.is_empty()).then_some(opts);
    let t = match w.rest.as_slice() {
        [task] if w.is_on("wait") => wait_for(cfg, task)?,
        [text] if w.is_on("start") => {
            let t = start_agent(cfg, Address::anywhere(""), text.clone(), start_as)?;
            if w.is_on("wait") && !t.state.ended() { wait_for(cfg, &t.id)? } else { t }
        }
        [to, text] if w.is_on("start") => {
            let to = if to.contains('/') { Address::parse(to).ok_or("name the place as <computer>/<team or folder>")? } else { Address::anywhere(to) };
            let t = start_agent(cfg, to, text.clone(), start_as)?;
            if w.is_on("wait") && !t.state.ended() { wait_for(cfg, &t.id)? } else { t }
        }
        [to, text] => {
            let to = Address::parse(to).ok_or("name the agent as <computer>/<agent>, as airband peers lists them")?;
            let t = send_message(cfg, to, text.clone(), w.flag("thread").map(String::from), w.is_on("send-now"))?;
            if w.is_on("wait") && !t.state.ended() { wait_for(cfg, &t.id)? } else { t }
        }
        _ => return Err("airband send <computer>/<agent> \"...\" [--wait], airband send --start [<computer>/]<team> \"...\" [--tool <tool>] [--model <model>] [--name <name>], or airband send --wait <task>".into()),
    };
    print_task(&t, json);
    Ok(())
}

/// `airband task <id> [--wait] [--json]`.
pub(crate) fn task_command(cfg: &Config, args: &[String]) -> Result<(), String> {
    let w = crate::words("task", args, &[], &["--wait", "--json"])?;
    let [id] = w.rest.as_slice() else { return Err("airband task <task>".into()) };
    let t = if w.is_on("wait") { wait_for(cfg, id)? } else { task(cfg, id, 0)? };
    print_task(&t, w.is_on("json"));
    Ok(())
}

/// `airband cancel <id>`.
pub(crate) fn cancel(cfg: &Config, args: &[String]) -> Result<(), String> {
    let w = crate::words("cancel", args, &[], &["--json"])?;
    let [id] = w.rest.as_slice() else { return Err("airband cancel <task>".into()) };
    print_task(&cancel_task(cfg, id)?, w.is_on("json"));
    Ok(())
}

/// `airband peers [off | on] [--json]`: his other computers and their agents, or his switch for this one.
pub(crate) fn peers(cfg: Config, args: &[String]) -> Result<(), String> {
    let w = crate::words("peers", args, &[], &["--json"])?;
    match w.rest.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        [switch @ ("off" | "on")] => {
            let off = *switch == "off";
            crate::config::change(|c| {
                c.peers_on = !off;
                Ok(())
            })?;
            println!("{}", if off { OFF } else { "Agents here can message agents on your other computers. This is experimental: airband peers off turns it off." });
            Ok(())
        }
        ["start", "off" | "on"] => {
            println!("Agents always start agents now, as any agent can start subagents of its own: there is no switch for it. When an agent on another of your computers asks for one here, it starts at once and your chat says so.");
            Ok(())
        }
        ["move", switch @ ("off" | "on")] => {
            let on = *switch == "on";
            crate::config::change(|c| {
                c.peers_move = on;
                Ok(())
            })?;
            println!("{}", if on { MOVES_ON } else { MOVES_OFF });
            Ok(())
        }
        [] => {
            let list = peers_list(&cfg)?;
            if w.is_on("json") {
                println!("{}", serde_json::to_string(&list).expect("the list writes as JSON"));
                return Ok(());
            }
            if list.off {
                println!("{OFF}");
                return Ok(());
            }
            if let Some(hint) = &list.send_now_hint {
                println!("{hint}");
            }
            if !list.computers.iter().any(|c| !c.here) {
                println!("No other computer is linked. Your phone links them.");
            }
            for c in &list.computers {
                let name = if c.here { format!("{} (this computer)", c.name) } else { c.name.clone() };
                match &c.agents {
                    None => println!("{name}: not answering"),
                    Some(agents) if agents.is_empty() => println!("{name}: no agents"),
                    Some(agents) => {
                        println!("{name}:");
                        for a in agents {
                            println!("  {}/{:<24} {:<10} {}", c.name, a.callsign, if a.working { "working" } else { "waiting" }, a.team);
                        }
                    }
                }
            }
            Ok(())
        }
        _ => Err("airband peers [off | on | start off | start on]".into()),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_message_for_another_computer_is_told_from_his_own_words_by_its_form() {
        let a = |w: &[&str]| w.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert!(super::is_for_another_computer(&a(&["mac/airband", "Package 0.9.19"])));
        assert!(super::is_for_another_computer(&a(&["--wait", "t-1"])));
        assert!(super::is_for_another_computer(&a(&["mac/airband", "hi", "--wait"])));
        // his own words from this terminal, as before
        assert!(!super::is_for_another_computer(&a(&["@shop2 ship it"])));
        assert!(!super::is_for_another_computer(&a(&["@shop2 ship it", "--keep-trying", "--json"])));
        assert!(!super::is_for_another_computer(&a(&["one/two"])));
    }
}
