//! `airband radio`: a radio host for a terminal. It is the smallest complete host: the same loop the phone apps
//! run (airband-radio), with printing for speaking and typed lines for listening. It makes no sound and reads
//! no microphone: what speaks and what listens are chosen on a phone and run there, and a terminal has neither.
use crate::config::Config;
use std::io::BufRead;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use airband_core::pairing::Pairing;
use airband_radio::{Outgoing, Radio, RadioHost, RadioStatus};

struct Terminal {
    lines: Mutex<Receiver<String>>,
    listening: Arc<AtomicBool>,
    window: Duration,
}

/// What a radio in a terminal does with sound: nothing. No sound is played or recorded, no model is run on
/// this side, and no words are shown as they are heard. The same for every terminal host.
macro_rules! no_sound {
    () => {
        fn play(&self, _: u32, _: Vec<u8>, _: bool) {}
        fn record_start(&self, _: u32) -> bool {
            false
        }
        fn record_read(&self) -> Vec<u8> {
            Vec::new()
        }
        fn record_stop(&self) {}
        fn hearing(&self, _: String) {}
        fn words(&self, _: String, _: Vec<u32>, _: Vec<u32>) {}
        fn run_model(&self, _: String, _: String, _: airband_radio::ChoiceJob, _: Vec<u8>) -> Option<Vec<u8>> {
            None
        }
    };
}

impl RadioHost for Terminal {
    fn told(&self, text: String) {
        println!("{text}");
    }
    fn speak(&self, text: String) {
        println!("Said: {text}");
    }
    fn listen(&self) -> Option<String> {
        self.listening.store(true, Ordering::SeqCst);
        let heard = self.lines.lock().unwrap().recv_timeout(self.window).ok();
        self.listening.store(false, Ordering::SeqCst);
        heard.filter(|l| !l.trim().is_empty())
    }
    fn outbox(&self, _: Vec<Outgoing>, _: Option<String>) {}
    // a terminal prints what is said and takes a typed line as what he said
    no_sound!();
    fn unplaced(&self, message: airband_radio::Outgoing, elsewhere: Option<String>, ask: Vec<String>) {
        match elsewhere {
            Some(callsign) => println!("Not sent: “{}” is for {callsign}, on another computer.", message.text),
            None => println!("Who is that for? {}. Say the name.", ask.join(", or ")),
        }
    }
    fn status(&self, status: RadioStatus) {
        match status {
            RadioStatus::Offline => println!("airband is not answering."),
            RadioStatus::Listening => println!("Type a reply, or press Enter for none."),
            _ => {}
        }
    }
}

pub(crate) fn run(cfg: &Config, args: &[String]) -> Result<(), String> {
    let read = crate::words("radio", args, &["--link", "--window"], &[])?;
    let link = link_from(cfg, read.flag("link"))?;
    let route = match Pairing::parse(&link).map_err(|e| e.to_string())? {
        Pairing::Relay { relay, .. } => format!("through the relay at {relay}"),
        Pairing::Near { at, .. } => format!("directly to {}, encrypted", at.join(" or ")),
        Pairing::Direct { url, .. } => format!("directly to {url}"),
    };
    // how long a typed reply is waited for; one he typed that is not a number is said, never taken as the usual one
    let window = match read.flag("window") {
        Some(s) => s.parse().map_err(|_| format!("--window takes a number of seconds, not {s}"))?,
        None => 20,
    };
    let (tx, rx) = channel();
    let listening = Arc::new(AtomicBool::new(false));
    let host = Arc::new(Terminal {
        lines: Mutex::new(rx),
        listening: listening.clone(),
        window: Duration::from_secs(window),
    });
    // said once it is started, never before: the radio has reached nothing yet, and says when it cannot
    let radio = Radio::start(link, String::new(), host).map_err(|e| e.to_string())?;
    println!("{}", started_line(&route));
    radio.set_call_mode(true);
    for line in std::io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        if listening.load(Ordering::SeqCst) {
            tx.send(line).ok();
        } else if !line.trim().is_empty() {
            // nobody asked: this line is him starting a conversation
            tx.send(line).ok();
            radio.talk(None, None);
        }
    }
    // standard input closed (run from a script): keep the radio on
    loop {
        std::thread::park();
    }
}

/// Says nothing but what he has to be told about something he sent.
struct Silent;
impl RadioHost for Silent {
    fn told(&self, _: String) {}
    fn speak(&self, _: String) {}
    fn listen(&self) -> Option<String> {
        None
    }
    fn status(&self, _: RadioStatus) {}
    no_sound!();
    fn outbox(&self, _: Vec<Outgoing>, note: Option<String>) {
        if let Some(n) = note.filter(|n| !n.is_empty()) {
            println!("{n}");
        }
    }
    fn unplaced(&self, message: airband_radio::Outgoing, elsewhere: Option<String>, ask: Vec<String>) {
        match elsewhere {
            Some(callsign) => eprintln!("Not sent: “{}” is for {callsign}, on another computer.", message.text),
            None => eprintln!("Not sent: “{}” could be for {}. Tag one: @name.", message.text, ask.join(", or ")),
        }
    }
}

/// What he is told once the terminal's radio has started: which way it goes, never that it has reached anything.
fn started_line(route: &str) -> String {
    format!("Started, {route}. Type a line to talk; start it with an agent's name to pick who gets it.")
}

/// The pairing link he gave with `--link`, or with none, straight to the tower on this machine.
fn link_from(cfg: &Config, link: Option<&str>) -> Result<String, String> {
    if let Some(link) = link {
        return Ok(link.to_string());
    }
    // a link he gives needs none of the kept keys
    if let Err(why) = cfg.keys_read() {
        eprintln!("airband: {why}");
        std::process::exit(2);
    }
    Pairing::Direct { url: format!("http://127.0.0.1:{}", cfg.port), token: cfg.radio_token.clone() }.link(&crate::config::station(cfg), &crate::config::model()).map_err(|_| NO_NAME.to_string())
}

/// Why this computer gives no pairing link: the system gives it no name a phone could call it by.
pub(crate) const NO_NAME: &str = "this computer has no name a phone could call it by: give it one in its system settings (or its host name), then try again";

/// An agent as the feed's roster has it, for finding by name: its id, its team's id, and its callsign as shown
/// and as its parts.
struct Named {
    id: String,
    team: String,
    shown: String,
    parts: airband_core::routing::Callsign,
}

/// The agents on the radio now, as the feed's roster has them.
fn roster(radio: &Radio) -> Result<Vec<Named>, String> {
    Ok(radio.feed(None, None, u64::MAX, 0).map_err(|e| e.to_string())?.agents.iter().map(|a| Named { id: a.id.clone(), team: a.team.clone(), shown: a.callsign.clone(), parts: a.parts() }).collect())
}

/// The id of the one team whose agents are called by exactly `named`. Two teams whose agents' callsigns begin with
/// the same word (folders that end alike) are not told apart by which agent is listed first: he is told.
fn team_named(roster: &[Named], named: &str) -> Result<String, String> {
    let mut teams: Vec<&str> = roster.iter().filter(|a| a.parts.project == named).map(|a| a.team.as_str()).collect();
    teams.sort_unstable();
    teams.dedup();
    match teams.as_slice() {
        [] => Err(format!("No team called {named} has an agent here.")),
        [one] => Ok((*one).to_string()),
        _ => Err(format!("More than one team has agents called {named}.")),
    }
}

/// The id of the one agent called exactly `named`. Two called alike are not told apart by a guess: he is told,
/// and nothing is shown.
fn agent_named(roster: &[Named], named: &str) -> Result<String, String> {
    match roster.iter().filter(|a| a.shown == named || a.parts.text() == named).collect::<Vec<_>>().as_slice() {
        [] => Err(format!("No agent is called {named}.")),
        [one] => Ok(one.id.clone()),
        _ => Err(format!("More than one agent is called {named}.")),
    }
}

/// `airband feed [--team <team> | --agent "<callsign>"] [--once]`: the chat, in a terminal. Each message is the
/// short version.
pub(crate) fn feed(cfg: &Config, args: &[String]) -> Result<(), String> {
    let read = crate::words("feed", args, &["--team", "--agent", "--link"], &["--once", "--json"])?;
    let json = read.is_on("json");
    let radio = Radio::start(link_from(cfg, read.flag("link"))?, String::new(), Arc::new(Silent)).map_err(|e| e.to_string())?;
    let once = read.is_on("once");
    // the team and the agent he named, by their ids: the feed goes by ids, and a name is only shown
    let (team, agent) = match (read.flag("team"), read.flag("agent")) {
        (None, None) => (None, None),
        (team, agent) => {
            let roster = roster(&radio)?;
            (team.map(|named| team_named(&roster, named)).transpose()?, agent.map(|named| agent_named(&roster, named)).transpose()?)
        }
    };
    let (mut after, mut first) = (0, true);
    loop {
        let f = radio.feed(team.clone(), agent.clone(), after, if once { 0 } else { airband_core::radio::wire::FeedQuery::WAIT_MOST }).map_err(|e| e.to_string())?;
        // who is on the radio is said with the first answer only, never again with each long wait that follows
        if std::mem::take(&mut first) && !json {
            let who: Vec<String> = f.agents.iter().map(|a| format!("{}{}", a.callsign, if a.waiting { " (waiting)" } else { "" })).collect();
            println!("Your agents: {}", if who.is_empty() { "nobody".into() } else { who.join(", ") });
        }
        for m in &f.messages {
            after = after.max(m.seq);
            // as data, one message a line: for what reads it rather than him
            if json {
                let line = FeedLine { seq: m.seq, from: &m.from, to: &m.to, text: &m.text, needs_you: m.needs_you, long: m.long, pictures: m.pictures.len() };
                println!("{}", serde_json::to_string(&line).expect("a message writes as JSON"));
                continue;
            }
            let to = if m.to.is_empty() { String::new() } else { format!(" to {}", m.to.join(", ")) };
            let mark = if m.needs_you { "Needs you. " } else { "" };
            println!("[{}{to}] {mark}{}{}", m.from, m.text, if m.long { " (more to read)" } else { "" });
            if !m.pictures.is_empty() {
                println!("    {} picture{}", m.pictures.len(), if m.pictures.len() == 1 { "" } else { "s" });
            }
        }
        if once {
            return Ok(());
        }
    }
}

/// One message, as `airband feed --json` prints it.
#[derive(serde::Serialize)]
struct FeedLine<'a> {
    seq: u64,
    from: &'a str,
    to: &'a [String],
    text: &'a str,
    needs_you: bool,
    long: bool,
    pictures: usize,
}

/// `airband launch <team> [--tool <id>] [--model <name>] [--effort <name>] [task…]`: start a new agent in one of
/// his teams. The flags are this command's own; the task is everything else, in his words.
pub(crate) fn launch(cfg: &Config, args: &[String]) -> Result<(), String> {
    let crate::Words { mut flags, rest, .. } = crate::words("launch", args, &["--tool", "--model", "--effort", "--link"], &[])?;
    let Some((project, task)) = rest.split_first() else {
        return Err("say which team: airband launch <team> [--tool <id>] [--model <name>] [--effort <name>] [task]".into());
    };
    let radio = Radio::start(link_from(cfg, flags.get("link").map(String::as_str))?, String::new(), Arc::new(Silent)).map_err(|e| e.to_string())?;
    // the tower starts it in a team by the team's id: the name he typed only finds it
    let team = team_named(&roster(&radio)?, project)?;
    println!("{}", radio.launch(team, flags.remove("tool"), flags.remove("model"), flags.remove("effort"), task.join(" ")).map_err(|e| e.to_string())?);
    Ok(())
}

/// What came of something sent with `--keep-trying`, as `--json` prints it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(tag = "sent", rename_all = "snake_case")]
enum Sent {
    /// His computer has dealt with it: the phone holds it no longer.
    Delivered,
    /// His computer is away: the relay keeps it for when it is back.
    Left,
    /// It did not reach everyone it was for.
    NotDelivered,
}

/// `airband send "@shop2 leave them"`: say something from the terminal.
pub(crate) fn send(cfg: &Config, args: &[String]) -> Result<(), String> {
    // his words, and after a lone `--` words of his that start with dashes
    let read = crate::words("send", args, &["--link"], &["--keep-trying", "--json"])?;
    let words: Vec<&str> = read.rest.iter().chain(&read.after).map(String::as_str).collect();
    if words.is_empty() {
        return Err("say what to send: airband send \"@shop2 leave them\"  (@group and @all work too)".into());
    }
    let json = read.is_on("json");
    if json && !read.is_on("keep-trying") {
        return Err("--json says what came of it as the phone keeps it: with --keep-trying".into());
    }
    let said = |came: Sent| {
        if json {
            println!("{}", serde_json::to_string(&came).expect("what came of it writes as JSON"));
        }
    };
    if read.is_on("keep-trying") {
        // what the phone app does: hand it over and let the radio get it through whenever it can
        let dir = crate::config::dir().join("radio");
        let radio = Radio::start(link_from(cfg, read.flag("link"))?, dir.display().to_string(), Arc::new(Silent)).map_err(|e| e.to_string())?;
        // the tower says what came of it in the feed, which the radio follows as the app does
        {
            let radio = radio.clone();
            std::thread::spawn(move || loop {
                if radio.follow(airband_core::radio::wire::FeedQuery::WAIT_MOST).is_err() {
                    std::thread::sleep(Duration::from_secs(1));
                }
            });
        }
        let id = radio.queue(words.join(" "), None, None, None);
        // until there is nothing more for this command to wait for: his computer has dealt with it, the relay
        // is keeping it for a computer that is away (he has been told), or it was given up on
        loop {
            match radio.unsent().into_iter().find(|o| o.id == id) {
                None => {
                    if !json {
                        println!("Delivered.");
                    }
                    said(Sent::Delivered);
                    return Ok(());
                }
                Some(o) if o.undelivered.is_some() => {
                    said(Sent::NotDelivered);
                    return Err(format!("Not delivered. {}", o.why_not_delivered().unwrap_or_default()));
                }
                Some(o) if o.stage == airband_radio::Stage::Left => {
                    said(Sent::Left);
                    return Ok(());
                }
                Some(_) => std::thread::sleep(Duration::from_millis(200)),
            }
        }
    }
    let radio = Radio::start(link_from(cfg, read.flag("link"))?, String::new(), Arc::new(Silent)).map_err(|e| e.to_string())?;
    println!("{}", radio.send(words.join(" "), None).map_err(|e| e.to_string())?);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_came_of_something_sent_is_printed_as_a_tag() {
        let said = |sent: Sent| serde_json::to_value(sent).unwrap();
        assert_eq!(said(Sent::Delivered), serde_json::json!({ "sent": "delivered" }));
        assert_eq!(said(Sent::Left), serde_json::json!({ "sent": "left" }));
        assert_eq!(said(Sent::NotDelivered), serde_json::json!({ "sent": "not_delivered" }));
    }

    fn named(id: &str, team: &str, project: &str, number: &str) -> Named {
        let parts = airband_core::routing::Callsign { project: project.into(), number: number.into(), named: false };
        Named { id: id.into(), team: team.into(), shown: parts.shown(), parts }
    }

    #[test]
    fn the_terminal_never_says_it_is_connected_before_anything_was_reached() {
        let said = started_line("through the relay at r");
        assert!(!said.contains("Connected") && said.starts_with("Started"));
    }

    #[test]
    fn the_feed_is_asked_for_a_team_and_an_agent_by_their_ids() {
        let roster = [named("a", "/w/shop", "shop", "one"), named("b", "/w/garden", "garden", "one"), named("c", "/w/garden", "garden", "two")];
        // the name he typed is never what the feed is asked for
        assert_eq!(team_named(&roster, "garden"), Ok("/w/garden".to_string()));
        assert!(team_named(&roster, "orchard").is_err());
        assert_eq!(agent_named(&roster, "garden two"), Ok("c".to_string()));
        assert!(agent_named(&roster, "garden three").is_err());
        // two answering to one name are not told apart by which came first
        let twins = [named("a", "/w/shop", "shop", "one"), named("b", "/v/shop", "shop", "one")];
        assert!(agent_named(&twins, "shop one").is_err());
        // nor are two teams whose agents are called by the same word
        assert!(team_named(&twins, "shop").is_err());
        let one_team = [named("a", "/w/shop", "shop", "one"), named("b", "/w/shop", "shop", "two")];
        assert_eq!(team_named(&one_team, "shop"), Ok("/w/shop".to_string()));
    }
}
