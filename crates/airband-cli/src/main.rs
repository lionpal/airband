//! airband: one channel for every coding agent on this machine.
//!
//!   airband run                  the tower itself, in the foreground
//!   airband setup [--no-start]   choose the coding tools and what reads, then install
//!   airband start                install, and show the code a phone scans when none is paired
//!   airband install              add the hooks of the coding tools he uses and start the tower at login
//!   airband uninstall            remove both
//!   airband status [--json]      agents, and what is waiting to be heard (`--json`: as the tower's own page has it)
//!   airband relay <url>          reach radios through this relay (`airband relay off` to stop)
//!   airband lan [on | off]       whether a phone on the same network may reach this computer straight
//!   airband model [<provider>]   what reads your agents' messages (listening and voice are chosen on the phone)
//!   airband pair [name]          print the link that sets up a radio (default name: phone)
//!   airband unpair <name>        cut a paired radio off
//!   airband quick [add | remove] the quick messages a phone offers
//!   airband accounts             the logins of a coding tool, and which one its agents run under
//!   airband radio [--link <pairing link>]
//!                              a radio in this terminal: transmissions are printed, typed lines are replies
//!                              (it makes no sound: voice is the phone's)
//!   airband feed [--team <team> | --agent "<callsign>"] [--once] [--json]
//!                              the chat in this terminal: every message, cut to a line or two (`--json`: one
//!                              message a line, as data)
//!   airband send "@shop2 ..."    say something; @group and @all work too (`--keep-trying --json`: what came of it, as data)
//!   airband launch <team> [--tool <id>] [--model <name>] [--effort <name>] [task…]
//!                              start a new agent in one of his teams that has an agent here (`airband status` lists them)
//!   airband keys [add <provider> | remove <name>]
//!                              the keys he gave, one per provider
//!   airband hook <tool>          run by a coding tool's own hooks, as its row names them
//!   airband report ...           put any other agent on the radio from a script (see `airband report` with no arguments)
//!   airband hold ...             run by the tower: drive a coding tool's program it holds
//!   airband catalog ...          the catalogue built into this program: export, sign, check, stamp
//!   airband triage | progress    try what reads messages by hand, on standard input
//!   airband --version            which version this is (`airband version --json`: and what it was built with)
//!   airband wire                 the protocols' schemas, headers, routes and key labels, as JSON (for the test suites)
#![warn(clippy::let_underscore_must_use)]
// test code may touch files and build JSON by hand to stand in for the outside
#![cfg_attr(test, allow(clippy::disallowed_methods, clippy::disallowed_macros, clippy::let_underscore_must_use))]
mod acp;
mod adapters;
mod catalog;
mod config;
mod hold;
mod commands;
mod install;
mod lock;
mod platform;
mod programs;
mod providers;
mod terminal;
mod tower;
mod vault;
#[cfg(windows)]
mod win;
mod setup;

/// What a Debug form shows of text that is his (his words, a task, an email): its length, never the text.
pub(crate) fn unshown(text: &str) -> String {
    format!("<{} characters>", text.chars().count())
}

/// A command's words, read by [`words`].
pub(crate) struct Words {
    /// Each flag it was given, without its dashes, with the value after it.
    pub(crate) flags: std::collections::BTreeMap<String, String>,
    /// Each switch it was given (a flag with no value), without its dashes.
    pub(crate) on: std::collections::BTreeSet<String>,
    /// Every other word, in order.
    pub(crate) rest: Vec<String>,
    /// Everything after a lone `--`, as it is.
    pub(crate) after: Vec<String>,
}

impl Words {
    /// The value given after a flag, without its dashes.
    pub(crate) fn flag(&self, name: &str) -> Option<&str> {
        self.flags.get(name).map(String::as_str)
    }
    /// Whether a switch was given, without its dashes.
    pub(crate) fn is_on(&self, name: &str) -> bool {
        self.on.contains(name)
    }
}

/// Read a command's words: each flag of `takes` (as written, `--model`) with the value after it, each switch of
/// `switches` (`--once`), everything after a lone `--` as it is, and every other word in order. A flag that is
/// neither, or one with no value, is refused, so a mistyped one is never passed over: the one way a command's
/// words are read.
pub(crate) fn words(command: &str, args: &[String], takes: &[&str], switches: &[&str]) -> Result<Words, String> {
    let mut read = Words { flags: Default::default(), on: Default::default(), rest: Vec::new(), after: Vec::new() };
    let mut it = args.iter();
    while let Some(word) = it.next() {
        match word.as_str() {
            "--" => read.after = it.by_ref().cloned().collect(),
            flag if takes.contains(&flag) => {
                read.flags.insert(flag[2..].to_string(), it.next().cloned().ok_or_else(|| format!("airband {command}: {flag} needs a value"))?);
            }
            switch if switches.contains(&switch) => {
                read.on.insert(switch[2..].to_string());
            }
            flag if flag.starts_with("--") => return Err(format!("airband {command} does not take \"{flag}\"")),
            plain => read.rest.push(plain.to_string()),
        }
    }
    Ok(read)
}

/// What `airband wire` prints: the protocols' fixed facts ([`airband_core::facts`]), and the tower's own page.
fn wire() -> String {
    #[derive(serde::Serialize)]
    struct Wire {
        #[serde(flatten)]
        facts: airband_core::facts::Facts,
        tower: Tower,
    }
    #[derive(serde::Serialize)]
    struct Tower {
        status: &'static str,
    }
    serde_json::to_string(&Wire { facts: airband_core::facts::table(), tower: Tower { status: tower::STATUS_PATH } }).expect("the facts write as JSON")
}

/// What `airband version --json` prints: this build's version, and the features it was compiled with, so a
/// harness can tell a build that reads the end-to-end suites' stand-ins from one that ignores them.
#[derive(Debug, serde::Serialize, PartialEq, Eq)]
struct Build {
    version: &'static str,
    features: Vec<Feature>,
}

/// A feature a build may be compiled with, by its name in Cargo.toml.
#[derive(Debug, Clone, Copy, serde::Serialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
enum Feature {
    StandIns,
}

/// This build, as `airband version --json` states it.
fn build() -> Build {
    let features = [(Feature::StandIns, cfg!(feature = "stand-ins"))].into_iter().filter(|(_, on)| *on).map(|(f, _)| f).collect();
    Build { version: env!("CARGO_PKG_VERSION"), features }
}

/// `airband version`, plain or as JSON.
fn version(args: &[String]) -> Result<(), String> {
    let w = words("version", args, &[], &["--json"])?;
    if w.is_on("json") {
        println!("{}", serde_json::to_string(&build()).map_err(|e| e.to_string())?);
    } else {
        println!("airband {}", env!("CARGO_PKG_VERSION"));
    }
    Ok(())
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // The catalogue: the newest signed copy this computer has kept, for everything but the small commands a
    // harness runs many times a minute. Where he is about to choose from it, a newer one is fetched first.
    match args.first().map(String::as_str) {
        Some("hook" | "report" | "hold" | "catalog" | "--version" | "-V" | "version") => {}
        Some("setup" | "model") => {
            catalog::load();
            // what the copy had to say (one refused, rows this build cannot use) is said before he chooses
            catalog::refresh().1.iter().for_each(|line| eprintln!("{line}"));
        }
        // the tower says it in its log, with what fetching a newer copy had to say
        Some("run") => catalog::load(),
        _ => {
            catalog::load();
            catalog::said().iter().for_each(|line| eprintln!("{line}"));
        }
    }
    let result = match args.first().map(String::as_str) {
        Some("--version" | "-V" | "version") => version(&args[1..]),
        Some("hook") => adapters::hook(args.get(1).map(String::as_str)),
        Some("report") => adapters::report::run(&args[1..]),
        Some("hold") => hold::run(&args[1..]),
        None | Some("run") => tower::run(config::load()),
        Some("install") => install::install(),
        // what a new computer runs: start the tower, keep it running, and show the code a phone scans. What
        // reads, speaks and listens is chosen on the phone.
        Some("start") => install::install().and_then(|()| commands::first_phone()),
        Some("uninstall") => install::uninstall(),
        Some("status") => words("status", &args[1..], &[], &["--json"]).map(|w| commands::status(&config::load(), w.is_on("json"))),
        Some("pair") => commands::pair(config::load(), args.get(1).map(String::as_str).unwrap_or("phone")),
        Some("unpair") => commands::unpair(config::load(), args.get(1).map(String::as_str)),
        Some("quick") => commands::quick(config::load(), &args[1..]),
        Some("accounts") => adapters::accounts_command(&config::load(), &args[1..]),
        Some("relay") => commands::relay(config::load(), &args[1..]),
        Some("lan") => commands::lan(config::load(), &args[1..]),
        Some("keys") => setup::keys(&args[1..]),
        Some("catalog") => catalog::command(&args[1..]),
        Some("setup") => words("setup", &args[1..], &[], &["--no-start"]).and_then(|w| setup::setup(config::load(), !w.is_on("no-start"))),
        Some("model") => commands::model(config::load(), &args[1..]),
        Some("radio") => terminal::run(&config::load(), &args[1..]),
        Some("launch") => terminal::launch(&config::load(), &args[1..]),
        Some("triage") => tower::triage(config::load()),
        Some("progress") => tower::progress(config::load()),
        Some("feed") => terminal::feed(&config::load(), &args[1..]),
        Some("send") => terminal::send(&config::load(), &args[1..]),
        Some("wire") => {
            println!("{}", wire());
            Ok(())
        }
        Some(other) => Err(format!("unknown command \"{other}\": start, setup, install, uninstall, status, keys, relay, lan, model, pair, unpair, quick, accounts, catalog, radio, feed, send, launch, triage, progress, hook, report, run")),
    };
    if let Err(e) = result {
        eprintln!("airband: {e}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod words_tests {
    #[test]
    fn a_debug_form_of_his_text_says_its_length_only() {
        assert_eq!(super::unshown("buy milk"), "<8 characters>");
    }

    #[test]
    fn a_mistyped_flag_is_refused_and_never_passed_over() {
        let args = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let read = super::words("feed", &args(&["--team", "shop", "--once", "rest"]), &["--team"], &["--once"]).unwrap();
        assert_eq!((read.flag("team"), read.is_on("once"), read.rest.as_slice()), (Some("shop"), true, ["rest".to_string()].as_slice()));
        assert!(super::words("model", &args(&["maker", "--key-evn", "V"]), &["--key-env"], &[]).map(|_| ()).unwrap_err().contains("--key-evn"));
        assert!(super::words("radio", &args(&["--window"]), &["--window"], &[]).map(|_| ()).unwrap_err().contains("needs a value"));
    }

    #[test]
    fn the_build_states_its_features_by_their_names_in_cargo_toml() {
        let build = super::build();
        assert_eq!(build.features.contains(&super::Feature::StandIns), cfg!(feature = "stand-ins"));
        let read: serde_json::Value = serde_json::from_str(&serde_json::to_string(&build).unwrap()).unwrap();
        assert_eq!(read["version"].as_str(), Some(env!("CARGO_PKG_VERSION")));
        let named: Vec<&str> = read["features"].as_array().unwrap().iter().filter_map(|f| f.as_str()).collect();
        assert_eq!(named.contains(&"stand-ins"), cfg!(feature = "stand-ins"));
    }
}
