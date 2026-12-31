//! airband: one channel for every coding agent on this machine. Its commands, with how each is written and
//! what it does, are one list: [`COMMANDS`].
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
mod projects;
mod providers;
mod release;
mod teammates;
mod engine;
mod update;
mod mcp;
mod screen;
mod terminal;
mod tower;
mod vars;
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
    /// Each flag it was given, without its dashes, with the value after it each time it was given.
    pub(crate) flags: std::collections::BTreeMap<String, Vec<String>>,
    /// Each switch it was given (a flag with no value), without its dashes.
    pub(crate) on: std::collections::BTreeSet<String>,
    /// Every other word, in order.
    pub(crate) rest: Vec<String>,
    /// Everything after a lone `--`, as it is.
    pub(crate) after: Vec<String>,
}

impl Words {
    /// The value given after a flag, without its dashes: the last, when it was given more than once.
    pub(crate) fn flag(&self, name: &str) -> Option<&str> {
        self.flags.get(name).and_then(|v| v.last()).map(String::as_str)
    }
    /// Every value given after a flag that may be given more than once, in order.
    pub(crate) fn all(&self, name: &str) -> &[String] {
        self.flags.get(name).map(Vec::as_slice).unwrap_or_default()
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
                let value = it.next().cloned().ok_or_else(|| format!("airband {command}: {flag} needs a value"))?;
                read.flags.entry(flag[2..].to_string()).or_default().push(value);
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
    /// The versions of each protocol it reads: what the release workflow checks against every app build that
    /// is out, and writes into latest.json.
    speaks: Speaks,
}

/// The versions of each protocol a build reads, oldest to newest.
#[derive(Debug, serde::Serialize, PartialEq, Eq)]
struct Speaks {
    radio: airband_core::schema::Range,
    agent: airband_core::schema::Range,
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
    Build { version: env!("CARGO_PKG_VERSION"), features, speaks: Speaks { radio: airband_core::radio::SPEAKS.range(), agent: airband_core::agent::SPEAKS.range() } }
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

/// A command of this program.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Command {
    Run,
    Setup,
    Start,
    Restart,
    Install,
    Startup,
    Uninstall,
    Status,
    Relay,
    Lan,
    Resume,
    Projects,
    Model,
    Pair,
    Unpair,
    Quick,
    Accounts,
    Radio,
    Feed,
    Send,
    Launch,
    Keys,
    Hook,
    Report,
    Hold,
    Catalog,
    Release,
    Update,
    Triage,
    Progress,
    Version,
    Help,
    Wire,
    Peers,
    Engine,
    Task,
    Cancel,
    Move,
    Mcp,
    Screen,
}

/// How commands are grouped when listed in help output.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Group {
    Service,
    Pairing,
    Chat,
    Peers,
    Tools,
}

impl Group {
    const ALL: [Group; 5] = [Group::Service, Group::Pairing, Group::Chat, Group::Peers, Group::Tools];
    fn title(self) -> &'static str {
        match self {
            Group::Service => "Service & setup",
            Group::Pairing => "Pairing & settings",
            Group::Chat => "Chat & agents",
            Group::Peers => "Other computers",
            Group::Tools => "Tools & plumbing",
        }
    }
}

/// Which copy of the catalogue a command reads, and what is said of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Catalogue {
    /// None but the one built in: a command a harness runs many times a minute, or one about the built-in copy.
    BuiltIn,
    /// The newest signed copy this computer has kept, and what it had to say said first.
    Kept,
    /// A newer one fetched first, for he is about to choose from it, and what it had to say said first.
    Fresh,
    /// The newest kept, with what it had to say left to the tower's log.
    Logged,
}

/// One command: what it is, the words that call it (the first is its name), how it is written, and what it does.
struct Listed {
    command: Command,
    group: Group,
    names: &'static [&'static str],
    usage: &'static str,
    does: &'static str,
    catalogue: Catalogue,
}

/// Every command, grouped in the order they are listed to him. The one list of them.
const COMMANDS: &[Listed] = &[
    // Service & setup
    Listed { command: Command::Start, group: Group::Service, names: &["start"], usage: "start [--no-start-at-login]", does: "install, start the tower, and show the code a phone scans when none is paired", catalogue: Catalogue::Kept },
    Listed { command: Command::Setup, group: Group::Service, names: &["setup"], usage: "setup [--no-start] [--no-start-at-login]", does: "choose the coding tools and what reads, then install", catalogue: Catalogue::Fresh },
    Listed { command: Command::Restart, group: Group::Service, names: &["restart"], usage: "restart", does: "restart the local background tower daemon", catalogue: Catalogue::BuiltIn },
    Listed { command: Command::Status, group: Group::Service, names: &["status"], usage: "status [--json]", does: "agents, and what is waiting to be heard (`--json`: as the tower's own page has it)", catalogue: Catalogue::Kept },
    Listed { command: Command::Startup, group: Group::Service, names: &["startup"], usage: "startup [on | off]", does: "whether the tower starts each time you log in", catalogue: Catalogue::Kept },
    Listed { command: Command::Install, group: Group::Service, names: &["install"], usage: "install [--no-start-at-login]", does: "add the hooks of the coding tools you use and start the tower", catalogue: Catalogue::Kept },
    Listed { command: Command::Uninstall, group: Group::Service, names: &["uninstall"], usage: "uninstall", does: "remove hooks and stop the background service", catalogue: Catalogue::Kept },
    Listed { command: Command::Update, group: Group::Service, names: &["update"], usage: "update [status | on | off | now]", does: "whether airband updates itself here (on unless turned off); now: check now", catalogue: Catalogue::BuiltIn },
    Listed { command: Command::Run, group: Group::Service, names: &["run"], usage: "run", does: "the tower itself, in the foreground (also with no command)", catalogue: Catalogue::Logged },

    // Pairing & settings
    Listed { command: Command::Pair, group: Group::Pairing, names: &["pair"], usage: "pair [name]", does: "print the link and QR code that pairs a phone (default name: phone)", catalogue: Catalogue::Kept },
    Listed { command: Command::Unpair, group: Group::Pairing, names: &["unpair"], usage: "unpair <name>", does: "cut a paired radio off", catalogue: Catalogue::Kept },
    Listed { command: Command::Accounts, group: Group::Pairing, names: &["accounts"], usage: "accounts", does: "the logins of a coding tool, and which one its agents run under", catalogue: Catalogue::Kept },
    Listed { command: Command::Keys, group: Group::Pairing, names: &["keys"], usage: "keys [add <provider> | remove <name>]", does: "the keys you gave, one per provider", catalogue: Catalogue::Kept },
    Listed { command: Command::Model, group: Group::Pairing, names: &["model"], usage: "model [<provider>]", does: "what reads your agents' messages (listening and voice are chosen on the phone)", catalogue: Catalogue::Fresh },
    Listed { command: Command::Projects, group: Group::Pairing, names: &["projects"], usage: "projects [<folder>]", does: "the folder new projects are made and cloned in (~/airband unless set)", catalogue: Catalogue::Kept },
    Listed { command: Command::Quick, group: Group::Pairing, names: &["quick"], usage: "quick [add | remove]", does: "the quick messages a phone offers", catalogue: Catalogue::Kept },
    Listed { command: Command::Relay, group: Group::Pairing, names: &["relay"], usage: "relay <url> | off", does: "reach radios through this relay, or through none", catalogue: Catalogue::Kept },
    Listed { command: Command::Lan, group: Group::Pairing, names: &["lan"], usage: "lan [on | off]", does: "whether a phone on the same network may reach this computer straight", catalogue: Catalogue::Kept },
    Listed { command: Command::Resume, group: Group::Pairing, names: &["resume"], usage: "resume [on | off]", does: "whether the chats in your terminals come back after this computer restarts", catalogue: Catalogue::Kept },

    // Chat & agents
    Listed { command: Command::Radio, group: Group::Chat, names: &["radio"], usage: "radio [--link <pairing link>]", does: "a radio in this terminal: transmissions are printed, typed lines are replies", catalogue: Catalogue::Kept },
    Listed { command: Command::Feed, group: Group::Chat, names: &["feed"], usage: "feed [--team <team> | --agent \"<callsign>\"] [--once] [--json]", does: "the chat in this terminal: every message, cut to a line or two", catalogue: Catalogue::Kept },
    Listed { command: Command::Send, group: Group::Chat, names: &["send"], usage: "send \"@shop2 ...\" [--keep-trying [--json]]", does: "say something; @group and @all work too", catalogue: Catalogue::Kept },
    Listed { command: Command::Launch, group: Group::Chat, names: &["launch"], usage: "launch <team> [--tool <id>] [--model <name>] [--effort <name>] [task…]", does: "start a new chat in one of your teams (`airband status` lists them)", catalogue: Catalogue::Kept },
    Listed { command: Command::Engine, group: Group::Chat, names: &["engine"], usage: "engine [on | off | run <agent> [words] | event <topic> [words] | recall <words>] [--json]", does: "the agents in airband's memory and their runs", catalogue: Catalogue::BuiltIn },

    // Other computers
    Listed { command: Command::Peers, group: Group::Peers, names: &["peers"], usage: "peers [off | on | start off | start on | move off | move on] [--json]", does: "your other computers and their agents", catalogue: Catalogue::BuiltIn },
    Listed { command: Command::Send, group: Group::Peers, names: &[], usage: "send <computer>/<agent> \"...\" [--wait] [--json]", does: "run by an agent: ask an agent on another of your computers (answered with a task)", catalogue: Catalogue::BuiltIn },
    Listed { command: Command::Task, group: Group::Peers, names: &["task"], usage: "task <task> [--wait] [--json]", does: "run by an agent: how a task it sent stands, and its answer", catalogue: Catalogue::BuiltIn },
    Listed { command: Command::Cancel, group: Group::Peers, names: &["cancel"], usage: "cancel <task>", does: "run by an agent: take back a task it sent", catalogue: Catalogue::BuiltIn },
    Listed { command: Command::Move, group: Group::Peers, names: &["move"], usage: "move <computer>/<agent> [--workspace] [--into <folder>] [--json]", does: "bring a session here from another computer (--workspace: branch and edits too)", catalogue: Catalogue::BuiltIn },

    // Tools & plumbing
    Listed { command: Command::Report, group: Group::Tools, names: &["report"], usage: "report ...", does: "put any other agent on the radio from a script (run `airband report` for usage)", catalogue: Catalogue::BuiltIn },
    Listed { command: Command::Triage, group: Group::Tools, names: &["triage"], usage: "triage [--json]", does: "try what reads messages by hand, on standard input", catalogue: Catalogue::Kept },
    Listed { command: Command::Progress, group: Group::Tools, names: &["progress"], usage: "progress", does: "try what reads progress notes by hand, on standard input", catalogue: Catalogue::Kept },
    Listed { command: Command::Mcp, group: Group::Tools, names: &["mcp"], usage: "mcp", does: "run by a coding tool: MCP server on standard input and output", catalogue: Catalogue::BuiltIn },
    Listed { command: Command::Hook, group: Group::Tools, names: &["hook"], usage: "hook <tool>", does: "run by a coding tool's own hooks, as its row names them", catalogue: Catalogue::BuiltIn },
    Listed { command: Command::Hold, group: Group::Tools, names: &["hold"], usage: "hold ...", does: "run by the tower: drive a coding tool's program it holds", catalogue: Catalogue::BuiltIn },
    Listed { command: Command::Screen, group: Group::Tools, names: &["screen"], usage: "screen ...", does: "run by the tower: read or answer a menu on an agent's console", catalogue: Catalogue::BuiltIn },
    Listed { command: Command::Catalog, group: Group::Tools, names: &["catalog"], usage: "catalog ...", does: "the catalog built into this program: export, sign, check, stamp", catalogue: Catalogue::BuiltIn },
    Listed { command: Command::Release, group: Group::Tools, names: &["release"], usage: "release ...", does: "the signed list of a release's files: list, sign, key, check", catalogue: Catalogue::BuiltIn },
    Listed { command: Command::Wire, group: Group::Tools, names: &["wire"], usage: "wire", does: "the protocols' schemas, headers, routes and key labels, as JSON", catalogue: Catalogue::BuiltIn },
    Listed { command: Command::Version, group: Group::Tools, names: &["version", "--version", "-V"], usage: "--version", does: "which version this is (`airband version --json`: and what it was built with)", catalogue: Catalogue::BuiltIn },
    Listed { command: Command::Help, group: Group::Tools, names: &["help", "--help", "-h"], usage: "help", does: "show this command summary", catalogue: Catalogue::BuiltIn },
];

/// Organized help text listing every command by group.
fn format_help() -> String {
    const COL: usize = 36;
    let mut out = format!("airband {} — one channel for every coding agent on this machine\n", env!("CARGO_PKG_VERSION"));
    for group in Group::ALL {
        out.push('\n');
        out.push_str(group.title());
        out.push_str(":\n");
        for c in COMMANDS.iter().filter(|c| c.group == group) {
            if c.usage.len() <= COL {
                out.push_str(&format!("  airband {:<COL$}  {}\n", c.usage, c.does));
            } else {
                out.push_str(&format!("  airband {}\n{:indent$}{}\n", c.usage, "", c.does, indent = COL + 12));
            }
        }
    }
    out.trim_end().to_string()
}

/// The command these words call, if any; no words at all run the tower.
fn command(first: Option<&str>) -> Result<&'static Listed, String> {
    let name = first.unwrap_or("run");
    COMMANDS.iter().find(|c| c.names.contains(&name)).ok_or_else(|| format!("unknown command \"{name}\".\n\n{}", format_help()))
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let listed = match command(args.first().map(String::as_str)) {
        Ok(listed) => listed,
        Err(e) => {
            eprintln!("airband: {e}");
            std::process::exit(1);
        }
    };
    let rest = args.get(1..).unwrap_or_default();
    // The catalogue: the newest signed copy this computer has kept, for everything but the small commands a
    // harness runs many times a minute. Where he is about to choose from it, a newer one is fetched first.
    match listed.catalogue {
        Catalogue::BuiltIn => {}
        Catalogue::Fresh => {
            catalog::load();
            // what the copy had to say (one refused, rows this build cannot use) is said before he chooses
            catalog::refresh().1.iter().for_each(|line| eprintln!("{line}"));
        }
        // the tower says it in its log, with what fetching a newer copy had to say
        Catalogue::Logged => catalog::load(),
        Catalogue::Kept => {
            catalog::load();
            catalog::said().iter().for_each(|line| eprintln!("{line}"));
        }
    }
    // the settings, read by a command that needs them: settings that cannot be read are said like any failure
    let cfg = config::load;
    let result = match listed.command {
        Command::Version => version(rest),
        Command::Help => {
            println!("{}", format_help());
            Ok(())
        }
        Command::Hook => adapters::hook(rest.first().map(String::as_str)),
        // a script reads what came of it from the exit status alone (`report::Answer::code`)
        Command::Report => std::process::exit(adapters::report::exit_code(rest)),
        Command::Hold => hold::run(rest),
        Command::Screen => {
            let result = screen::command(rest);
            #[cfg(windows)]
            if rest.first().is_some_and(|cmd| cmd == "send-agy")
                && let Err(reason) = &result
                && let Some((code, _)) = screen::SEND_ERRORS.iter().find(|(_, text)| text == reason)
            {
                eprintln!("airband: {reason}");
                std::process::exit(*code);
            }
            result
        }
        Command::Run => cfg().and_then(tower::run),
        Command::Install => words("install", rest, &[], &install::START_FLAGS).and_then(|w| install::start_flag(&w)).and_then(install::install),
        Command::Startup => cfg().and_then(|cfg| install::startup(cfg, rest)),
        // what a new computer runs: start the tower, keep it running, and show the code a phone scans. What
        // reads, speaks and listens is chosen on the phone.
        Command::Start => words("start", rest, &[], &install::START_FLAGS).and_then(|w| install::start_flag(&w)).and_then(install::install).and_then(|()| commands::first_phone()),
        Command::Restart => words("restart", rest, &[], &[]).and_then(|w| no_args("restart", &w)).and_then(|()| install::restart()),
        Command::Uninstall => install::uninstall(),
        Command::Status => words("status", rest, &[], &["--json"]).and_then(|w| cfg().map(|cfg| commands::status(&cfg, w.is_on("json")))),
        Command::Pair => words("pair", rest, &[], &[]).and_then(|w| one_at_most("pair", &w)).and_then(|name| cfg().and_then(|cfg| commands::pair(cfg, name.as_deref().unwrap_or("phone")))),
        Command::Unpair => words("unpair", rest, &[], &[]).and_then(|w| one_at_most("unpair", &w)).and_then(|name| cfg().and_then(|cfg| commands::unpair(cfg, name.as_deref()))),
        Command::Quick => cfg().and_then(|cfg| commands::quick(cfg, rest)),
        Command::Accounts => cfg().and_then(|cfg| adapters::accounts_command(&cfg, rest)),
        Command::Relay => cfg().and_then(|cfg| commands::relay(cfg, rest)),
        Command::Lan => cfg().and_then(|cfg| commands::lan(cfg, rest)),
        Command::Resume => cfg().and_then(|cfg| commands::resume(cfg, rest)),
        Command::Projects => cfg().and_then(|cfg| projects::command(cfg, rest)),
        Command::Keys => setup::keys(rest),
        Command::Catalog => catalog::command(rest),
        Command::Release => release::command(rest),
        Command::Update => update::command(rest),
        Command::Setup => words("setup", rest, &[], &["--no-start", install::START_FLAGS[0], install::START_FLAGS[1]]).and_then(|w| install::start_flag(&w).and_then(|at_login| cfg().and_then(|cfg| setup::setup(cfg, !w.is_on("no-start"), at_login)))),
        Command::Model => cfg().and_then(|cfg| commands::model(cfg, rest)),
        Command::Radio => cfg().and_then(|cfg| terminal::run(&cfg, rest)),
        Command::Launch => cfg().and_then(|cfg| terminal::launch(&cfg, rest)),
        Command::Triage => cfg().and_then(|cfg| tower::triage(cfg, rest)),
        Command::Progress => cfg().and_then(tower::progress),
        Command::Feed => cfg().and_then(|cfg| terminal::feed(&cfg, rest)),
        // to an agent on another computer when the words are `<computer>/<agent> "..."`; else his own words
        Command::Send if teammates::is_for_another_computer(rest) => cfg().and_then(|cfg| teammates::send(&cfg, rest)),
        Command::Send => cfg().and_then(|cfg| terminal::send(&cfg, rest)),
        Command::Task => cfg().and_then(|cfg| teammates::task_command(&cfg, rest)),
        Command::Cancel => cfg().and_then(|cfg| teammates::cancel(&cfg, rest)),
        Command::Peers => cfg().and_then(|cfg| teammates::peers(cfg, rest)),
        Command::Move => cfg().and_then(|cfg| teammates::move_command(&cfg, rest)),
        Command::Engine => cfg().and_then(|cfg| engine::command(cfg, rest)),
        Command::Mcp => words("mcp", rest, &[], &[crate::adapters::hooks::OURS]).and_then(|_| cfg().and_then(|cfg| mcp::run(&cfg))),
        Command::Wire => words("wire", rest, &[], &[]).map(|_| println!("{}", wire())),
    };
    if let Err(e) = result {
        eprintln!("airband: {e}");
        std::process::exit(1);
    }
}

/// The one word a command takes, if it was given: a second is refused, never passed over.
fn one_at_most(command: &str, w: &Words) -> Result<Option<String>, String> {
    match (w.rest.as_slice(), w.after.is_empty()) {
        ([], true) => Ok(None),
        ([one], true) => Ok(Some(one.clone())),
        _ => Err(format!("airband {command} takes one name at most")),
    }
}

/// Refuse stray positional arguments on a command that takes none.
fn no_args(command: &str, w: &Words) -> Result<(), String> {
    if w.rest.is_empty() && w.after.is_empty() {
        Ok(())
    } else {
        Err(format!("airband {command} takes no arguments"))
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
    fn every_command_is_called_by_its_own_words_and_no_word_calls_two() {
        let mut seen = std::collections::BTreeSet::new();
        for listed in super::COMMANDS {
            for name in listed.names {
                assert!(seen.insert(*name), "{name} calls two commands");
                assert_eq!(super::command(Some(name)).unwrap().command, listed.command);
            }
        }
        assert_eq!(super::command(None).unwrap().command, super::Command::Run);
        // an unknown one lists every command, organized by group, from the same list
        let unknown = super::command(Some("strat")).map(|_| ()).unwrap_err();
        assert!(super::COMMANDS.iter().all(|c| unknown.contains(c.usage)), "{unknown}");
        for group in super::Group::ALL {
            assert!(unknown.contains(group.title()), "missing section header {}: {unknown}", group.title());
        }
        assert_eq!(super::command(Some("--help")).unwrap().command, super::Command::Help);
        assert_eq!(super::command(Some("-h")).unwrap().command, super::Command::Help);
        assert_eq!(super::command(Some("help")).unwrap().command, super::Command::Help);
        assert_eq!(super::command(Some("restart")).unwrap().command, super::Command::Restart);
    }

    #[test]
    fn the_build_states_its_features_by_their_names_in_cargo_toml() {
        let build = super::build();
        assert_eq!(build.features.contains(&super::Feature::StandIns), cfg!(feature = "stand-ins"));
        let read: serde_json::Value = serde_json::from_str(&serde_json::to_string(&build).unwrap()).unwrap();
        assert_eq!(read["version"].as_str(), Some(env!("CARGO_PKG_VERSION")));
        let named: Vec<&str> = read["features"].as_array().unwrap().iter().filter_map(|f| f.as_str()).collect();
        assert_eq!(named.contains(&"stand-ins"), cfg!(feature = "stand-ins"));
        // and what it speaks, as the release workflow reads it (scripts/release-speaks.py)
        assert_eq!(read["speaks"]["radio"], serde_json::json!({ "oldest": airband_core::radio::SPEAKS.oldest, "newest": airband_core::radio::SPEAKS.newest }));
        assert_eq!(read["speaks"]["agent"]["newest"], airband_core::agent::SPEAKS.newest);
    }
}
