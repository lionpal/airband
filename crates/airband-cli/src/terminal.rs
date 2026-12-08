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
use airband_core::routing::{self, Found, Listed};
use airband_radio::{Engine, Microphone, Outgoing, Radio, RadioStatus, Screen, Speaker, Typed, Waited};

struct Terminal {
    lines: Mutex<Receiver<String>>,
    listening: Arc<AtomicBool>,
    window: Duration,
    known: Known,
}

// What a radio in a terminal does with sound: nothing. No sound is played or recorded and no model is run on
// this side: each part's methods say, as they are, that it has none.
impl Microphone for Terminal {}
impl Speaker for Terminal {}
impl Engine for Terminal {}
impl Microphone for Silent {}
impl Speaker for Silent {}
impl Engine for Silent {}
impl Typed for Silent {}

// a terminal prints what is said and takes a typed line as what he said
impl Typed for Terminal {
    fn speak(&self, text: String) {
        println!("Said: {text}");
    }
    fn listen(&self) -> Option<String> {
        self.listening.store(true, Ordering::SeqCst);
        let heard = crate::lock::held(&self.lines).recv_timeout(self.window).ok();
        self.listening.store(false, Ordering::SeqCst);
        heard.filter(|l| !l.trim().is_empty())
    }
}
impl Screen for Terminal {
    fn told(&self, text: String) {
        println!("{text}");
    }
    fn hearing(&self, _: String) {}
    fn outbox(&self, _: Vec<Outgoing>, _: Option<airband_radio::Note>) {}
    fn unplaced(&self, message: airband_radio::Outgoing, elsewhere: Option<String>, ask: Vec<String>) {
        match elsewhere {
            Some(_) => println!("{}", for_elsewhere(&message.text)),
            None => println!("Who is that for? {}. Say the name.", self.known.who_of(&ask)),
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

/// How many seconds a typed reply is waited for, unless he says (`--window`).
const WINDOW: u64 = 20;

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
        None => WINDOW,
    };
    let (tx, rx) = channel();
    let listening = Arc::new(AtomicBool::new(false));
    let host = Arc::new(Terminal {
        lines: Mutex::new(rx),
        listening: listening.clone(),
        window: Duration::from_secs(window),
        known: Known::default(),
    });
    // said once it is started, never before: the radio has reached nothing yet, and says when it cannot
    let radio = Radio::start(link, String::new(), host.clone()).map_err(|e| e.to_string())?;
    println!("{}", started_line(&route));
    // who is on the radio, for naming the agents the tower names by id; none yet when it cannot be reached
    host.known.are(roster(&radio).unwrap_or_default());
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
#[derive(Default)]
struct Silent {
    known: Known,
    /// Its standard output is data (`send --keep-trying --json`): what he is told goes to standard error.
    data_out: bool,
}
impl Screen for Silent {
    fn told(&self, _: String) {}
    fn status(&self, _: RadioStatus) {}
    fn hearing(&self, _: String) {}
    fn outbox(&self, _: Vec<Outgoing>, note: Option<airband_radio::Note>) {
        match note.map(|n| n.text).filter(|n| !n.is_empty()) {
            Some(n) if self.data_out => eprintln!("{n}"),
            Some(n) => println!("{n}"),
            None => {}
        }
    }
    fn unplaced(&self, message: airband_radio::Outgoing, elsewhere: Option<String>, ask: Vec<String>) {
        match elsewhere {
            Some(_) => eprintln!("{}", for_elsewhere(&message.text)),
            None => eprintln!("Not sent: “{}” could be for {}. Tag one: @name.", message.text, self.known.who_of(&ask)),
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
    Pairing::Direct { url: format!("http://127.0.0.1:{}", cfg.port), token: cfg.radio_token.to_string() }.link(&crate::config::station(cfg), &crate::config::model()).map_err(|_| NO_NAME.to_string())
}

/// Why this computer gives no pairing link: the system gives it no name a phone could call it by.
pub(crate) const NO_NAME: &str = "this computer has no name a phone could call it by: give it one in its system settings (or its host name), then try again";

/// The agents on the radio now, as the feed's roster has them, for finding by name and for naming by id.
fn roster(radio: &Radio) -> Result<Vec<Listed>, String> {
    Ok(radio.feed(None, None, u64::MAX, 0).map_err(|e| e.to_string())?.agents.iter().map(|a| Listed { id: a.id.clone(), team: a.team.clone(), shown: a.callsign.clone(), callsign: a.parts() }).collect())
}

/// The id of the team he named ([`routing::team_called`]), or what he is told.
fn team_named(roster: &[Listed], named: &str) -> Result<String, String> {
    match routing::team_called(roster, named) {
        Found::One(id) => Ok(id),
        Found::Nobody => Err(format!("No team called {named} has an agent here.")),
        Found::Several => Err(format!("More than one team has agents called {named}.")),
    }
}

/// The id of the agent he named ([`routing::agent_called`]), or what he is told: two called alike are not told
/// apart by a guess, and nothing is shown.
fn agent_named(roster: &[Listed], named: &str) -> Result<String, String> {
    match routing::agent_called(roster, named) {
        Found::One(id) => Ok(id),
        Found::Nobody => Err(format!("No agent is called {named}.")),
        Found::Several => Err(format!("More than one agent is called {named}.")),
    }
}

/// The agents a host has seen on the radio, by id: what it names the ones the radio gives it by id.
#[derive(Default)]
struct Known(Mutex<Vec<Listed>>);

impl Known {
    fn are(&self, roster: Vec<Listed>) {
        *crate::lock::held(&self.0) = roster;
    }
    /// What he is asked when the tower could not tell who his words are for: the agents it might be, by name,
    /// likeliest first. One this terminal has not seen on the radio is said to be one it does not know.
    fn who_of(&self, ids: &[String]) -> String {
        let known = crate::lock::held(&self.0);
        let names: Vec<String> = ids.iter().map(|id| known.iter().find(|a| a.id == *id).map_or_else(|| "an agent this terminal has not seen".to_string(), |a| a.shown.clone())).collect();
        names.join(", or ")
    }
}

/// What he is told of words for an agent another of his computers has: the tower names it by id, and that
/// computer's agents are not on this terminal's radio.
fn for_elsewhere(text: &str) -> String {
    format!("Not sent: “{text}” is for an agent on another of your computers.")
}

/// `airband feed [--team <team> | --agent "<callsign>"] [--once]`: the chat, in a terminal. Each message is the
/// short version.
pub(crate) fn feed(cfg: &Config, args: &[String]) -> Result<(), String> {
    let read = crate::words("feed", args, &["--team", "--agent", "--link"], &["--once", "--json"])?;
    let json = read.is_on("json");
    let radio = Radio::start(link_from(cfg, read.flag("link"))?, String::new(), Arc::new(Silent::default())).map_err(|e| e.to_string())?;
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
    let read = crate::words("launch", args, &["--tool", "--model", "--effort", "--link"], &[])?;
    let (rest, given) = (&read.rest, |flag: &str| read.flag(flag).map(String::from));
    let Some((project, task)) = rest.split_first() else {
        return Err("say which team: airband launch <team> [--tool <id>] [--model <name>] [--effort <name>] [task]".into());
    };
    let radio = Radio::start(link_from(cfg, read.flag("link"))?, String::new(), Arc::new(Silent::default())).map_err(|e| e.to_string())?;
    // the tower starts it in a team by the team's id: the name he typed only finds it
    let team = team_named(&roster(&radio)?, project)?;
    println!("{}", radio.launch(team, given("tool"), given("model"), given("effort"), task.join(" ")).map_err(|e| e.to_string())?);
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
    if crate::adapters::held() || crate::adapters::env(crate::vars::AGENT_ID).is_some() || crate::adapters::env(crate::vars::INTERNAL).is_some() {
        return Err("This form of airband send speaks as the user. From an agent, use send_to_agent or airband send '<computer>/<agent>' '<message>' so the tower can identify the sender.".into());
    }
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
        let host = Arc::new(Silent { data_out: json, ..Silent::default() });
        let radio = Radio::start(link_from(cfg, read.flag("link"))?, dir.display().to_string(), host.clone()).map_err(|e| e.to_string())?;
        host.known.are(roster(&radio).unwrap_or_default());
        // until the radio says there is nothing more to wait for; the relay keeping it for a computer that is
        // away has been told already
        return match radio.deliver_and_wait(words.join(" "), None) {
            Waited::Delivered => {
                if !json {
                    println!("Delivered.");
                }
                said(Sent::Delivered);
                Ok(())
            }
            Waited::KeptByRelay => {
                said(Sent::Left);
                Ok(())
            }
            Waited::NotDelivered { message } => {
                said(Sent::NotDelivered);
                Err(format!("Not delivered. {}", message.why_not_delivered().unwrap_or_default()))
            }
        };
    }
    let host = Arc::new(Silent::default());
    let radio = Radio::start(link_from(cfg, read.flag("link"))?, String::new(), host.clone()).map_err(|e| e.to_string())?;
    host.known.are(roster(&radio).unwrap_or_default());
    println!("{}", radio.send(words.join(" "), None).map_err(|e| e.to_string())?);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_held_or_delivered_agent_cannot_send_on_the_users_radio() {
        use crate::adapters::test_env;
        let cfg = serde_json::from_str(r#"{"token":"own","radio_token":"radio"}"#).unwrap();
        for marker in [crate::vars::HELD, crate::vars::HELD_ID, crate::vars::AGENT_ID, crate::vars::INTERNAL] {
            test_env::clear();
            test_env::set(marker, "agent");
            let error = send(&cfg, &["@worker hello".into(), "--keep-trying".into()]).unwrap_err();
            assert!(error.contains("send_to_agent"));
        }
        test_env::clear();
        assert!(send(&cfg, &[]).unwrap_err().contains("say what to send"));
    }

    #[test]
    fn what_came_of_something_sent_is_printed_as_a_tag() {
        let said = |sent: Sent| serde_json::to_value(sent).unwrap();
        assert_eq!(said(Sent::Delivered), serde_json::json!({ "sent": "delivered" }));
        assert_eq!(said(Sent::Left), serde_json::json!({ "sent": "left" }));
        assert_eq!(said(Sent::NotDelivered), serde_json::json!({ "sent": "not_delivered" }));
    }

    fn named(id: &str, team: &str, project: &str, number: &str) -> Listed {
        let callsign = airband_core::routing::Callsign { project: project.into(), number: number.into(), named: false, with_team: false };
        Listed { id: id.into(), team: team.into(), shown: callsign.shown(), callsign }
    }

    #[test]
    fn the_agents_the_tower_names_by_id_are_said_by_name_and_never_by_id() {
        let known = Known::default();
        known.are(vec![named("a1b2", "/w/shop", "shop", "one"), named("c3d4", "/w/shop", "shop", "two")]);
        assert_eq!(known.who_of(&["c3d4".into(), "a1b2".into()]), "shop 2, or shop 1");
        assert_eq!(known.who_of(&["e5f6".into()]), "an agent this terminal has not seen");
        assert!(!for_elsewhere("hello").contains("e5f6"));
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
