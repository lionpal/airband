//! A coding tool's accounts: listing them for every tool that has them, switching, and `airband accounts`; and
//! who an account is, read the way its tool's row says.
use airband_core::radio::wire;
use super::*;
use airband_core::identity::{AccountIdentity, IdSource, Place, Under};

/// A local comparison for programs that keep their login until they exit. A token
/// refresh leaves the person and workspace unchanged. Never send the login itself.
pub(crate) fn launch_login(tool: &str) -> Option<String> {
    if !harness(tool)?.acp?.login_at_start { return None; }
    current_login(tool)
}

/// A local comparison of the active login for any tool that supports saved logins,
/// whether driven by ACP or lines. Never sends credentials or account identifiers.
pub(crate) fn current_login(tool: &str) -> Option<String> {
    login_fingerprint(tool, &local_identity(tool)).or_else(|| super::logins::live_fingerprint(tool))
}

/// Whether this tool's catalog row defines saved logins that airband can switch between.
pub(crate) fn has_logins(tool: &str) -> bool {
    super::logins::shape(tool).is_some()
}

pub(crate) fn login_fingerprint(tool: &str, identity: &AccountIdentity) -> Option<String> {
    if matches!(identity, AccountIdentity::None) { return None; }
    Some(airband_core::identity::fingerprint(tool, &serde_json::to_string(identity).ok()?))
}

pub(crate) fn local_identity(tool: &str) -> AccountIdentity {
    let at = Looking { tool_home: tool_home(tool), user_home: config::home(), env: &|_| None, keychain: &|_| None };
    identity_of(tool, &at)
}

pub(crate) fn account_resume_option(tool: &str, launcher: &str, argv: &[String], session: &str) -> Option<&'static str> {
    harness(tool)?.account_resume?(launcher, argv, session)
}

/// Every account of every tool whose row says where it keeps its login.
pub(crate) fn accounts() -> Accounts {
    read_accounts(false)
}

/// A first look in Settings reads only local records. The full check also asks the providers.
pub(crate) fn read_accounts(names_only: bool) -> Accounts {
    read_accounts_each(names_only, false, &|_| {})
}

/// Tools run together. Each account can answer before the rest of its tool.
/// When `force_fresh` is true (user explicitly tapped Refresh), bypasses the local usage cache freshness window.
pub(crate) fn read_accounts_each(names_only: bool, force_fresh: bool, done: &(dyn Fn(&airband_core::radio::Account) + Sync)) -> Accounts {
    let tools = super::logins::tools();
    let read: Vec<(Vec<airband_core::radio::Account>, Option<String>)> = std::thread::scope(|s| {
        let reading: Vec<_> = tools
            .iter()
            .map(|tool| {
                s.spawn(move || super::logins::list(tool, names_only, force_fresh, done))
            })
            .collect();
        // one whose reading failed inside is said, not left off as if it had no accounts
        reading.into_iter().map(|r| r.join().unwrap_or_else(|_| (Vec::new(), Some("One tool's accounts could not be checked: airband ran into trouble with it.".into())))).collect()
    });
    let (mut all, mut notes) = (Vec::new(), Vec::new());
    for (accounts, note) in read {
        all.extend(accounts);
        notes.extend(note);
    }
    let checked_at = if names_only { 0 } else { airband_core::clock::now_ms() };
    Accounts { schema: airband_core::schema::Schema::newest(), accounts: all, note: (!notes.is_empty()).then(|| notes.join(" ")), checked_at }
}

/// The tool's accounts, when its row says where it keeps its login.
fn kept(tool: &str) -> Result<String, String> {
    super::logins::shape(tool).map(|_| tool.to_string()).ok_or_else(|| format!("{} has no accounts to switch between.", called(tool).0))
}

pub(crate) fn use_account(harness: &str, id: &str) -> Result<std::thread::JoinHandle<()>, String> {
    super::logins::switch(&kept(harness)?, id)
}

/// Whether airband keeps a saved login of this tool, from its own folder alone.
pub(crate) fn any_saved_login(tool: &str) -> bool {
    super::logins::any_saved(tool)
}

/// Saved logins sealed by this machine's id alone, sealed again under a secret of his own where this run has one.
/// True when they were.
pub(crate) fn strengthen_saved_logins() -> Result<bool, String> {
    super::logins::strengthen()
}

/// Where a tool row's identity sources are looked for on this computer, and how its tool's environment and
/// keychain items are read. Tests give throwaway folders and stand-ins.
pub(crate) struct Looking<'a> {
    /// The tool's own folder (`Under::Home`).
    pub(crate) tool_home: std::path::PathBuf,
    /// His home folder (`Under::User`).
    pub(crate) user_home: std::path::PathBuf,
    pub(crate) env: &'a dyn Fn(&str) -> Option<String>,
    /// A keychain item's value. The one way in is the keychain read a tool's accounts already use; with none,
    /// keychain sources give nothing.
    pub(crate) keychain: &'a dyn Fn(&str) -> Option<String>,
}

/// Who the account a tool is signed in with is, as its row says to find out: the first of its `account_id`
/// sources that gives anything. A source that holds several (a table of credentials) gives one only when it holds
/// exactly one: with several, nothing says which is the one in use.
pub(crate) fn identity_of(tool: &str, at: &Looking) -> AccountIdentity {
    let Some(row) = super::tool_row(tool) else { return AccountIdentity::None };
    let Ok(sources) = airband_core::identity::sources(&row.with) else { return AccountIdentity::None };
    for src in &sources {
        let mut found = found_at(src, at);
        if found.len() == 1 {
            return found.remove(0);
        }
        if !found.is_empty() {
            return AccountIdentity::None;
        }
    }
    AccountIdentity::None
}

/// Who an account is, from a copy of one of its tool's own files that airband keeps (a saved login keeps the
/// account record its tool wrote). `file` is the file's name as the row gives it; only the row's sources in a
/// file of that name are read from the copy.
pub(crate) fn identity_in_copy(tool: &str, file: &str, doc: &Value) -> AccountIdentity {
    let Some(row) = super::tool_row(tool) else { return AccountIdentity::None };
    let Ok(sources) = airband_core::identity::sources(&row.with) else { return AccountIdentity::None };
    sources
        .iter()
        .filter(|s| matches!(&s.place, Place::File { file: f, .. } if f == file))
        .find_map(|s| s.identity(doc, None))
        .unwrap_or_default()
}

/// Every identity one source gives: none, one, or one per row of a table. What is read stays in here: a key is
/// turned into its fingerprint and last four characters and goes no further.
fn found_at(src: &IdSource, at: &Looking) -> Vec<AccountIdentity> {
    let folder = |under: &Under| match under {
        Under::Home => at.tool_home.clone(),
        Under::User => at.user_home.clone(),
    };
    let one = |doc: Option<Value>| doc.and_then(|d| src.identity(&d, None)).into_iter().collect();
    match &src.place {
        Place::File { file, under } => one(airband_io::files::read_bytes(&folder(under).join(file)).ok().flatten().and_then(|b| serde_json::from_slice(&b).ok())),
        Place::Env { name } => one((at.env)(name).map(Value::String)),
        Place::Keychain { service } => one((at.keychain)(service).map(|v| serde_json::from_str(&v).unwrap_or(Value::String(v)))),
        Place::Sqlite { file, under, table, column, provider_column } => table_rows(&folder(under).join(file), table, column, provider_column)
            .into_iter()
            .filter_map(|(provider, doc)| src.identity(&doc, Some(&provider)))
            .collect(),
    }
}

/// Each row's provider and JSON value, read from a database the tool may be writing: opened read-only. Names
/// come from the built-in row and are quoted whole; one with a quote in it reads nothing.
fn table_rows(path: &std::path::Path, table: &str, column: &str, provider_column: &str) -> Vec<(String, Value)> {
    use rusqlite::{Connection, OpenFlags};
    if [table, column, provider_column].iter().any(|n| n.contains('"')) || !path.is_file() {
        return Vec::new();
    }
    let Ok(db) = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX) else { return Vec::new() };
    let Ok(mut q) = db.prepare(&format!("SELECT \"{provider_column}\", \"{column}\" FROM \"{table}\"")) else { return Vec::new() };
    let rows = q.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)));
    rows.map(|it| it.filter_map(Result::ok).filter_map(|(p, v)| Some((p, serde_json::from_str(&v).ok()?))).collect()).unwrap_or_default()
}

/// What came of asking the tower on this computer.
#[derive(Debug)]
enum ByTower {
    /// Nothing is listening: no tower runs here, so the command does the work itself.
    NotRunning,
    /// The tower took it: its answer, or why there is none. A tower that took the request and did not answer in
    /// time may still be doing it, so the work is never done a second time here.
    Said(Result<Accounts, String>),
}

fn by_tower(sent: Result<airband_io::http::Said<Accounts>, airband_io::http::Error>) -> ByTower {
    use airband_io::http::{Error, Said};
    ByTower::Said(match sent {
        Err(Error::NotThere) => return ByTower::NotRunning,
        Err(Error::TimedOut) => Err("airband on this computer did not answer in time. It may still be doing it: look again with: airband accounts".into()),
        Err(e) => Err(format!("airband on this computer could not be asked: {e}")),
        Ok(Said::Took(now)) => Ok(now),
        Ok(Said::No(no)) => Err(no.reason().map_or_else(|| format!("airband refused ({}).", no.status()), String::from)),
        Ok(Said::Trouble(n)) => Err(format!("airband's answer could not be read ({n}).")),
    })
}

/// The tool a command is for: the one he named, the only one that has accounts, or the one he picks when asked.
fn chosen_tool(named: Option<&str>, to: &str) -> Result<String, String> {
    if let Some(named) = named {
        return which_tool(Some(named));
    }
    let with = tools_with_accounts();
    if let [only] = with.as_slice() {
        return Ok(only.clone());
    }
    use std::io::IsTerminal;
    if !std::io::stdin().is_terminal() {
        return Err(format!("Say which tool to {to}: airband accounts add <{}>", with.join("|")));
    }
    ask_which(&format!("Which tool do you want to {to}?"), &with)
}

/// He is asked at the terminal which of these tools he means, each with a number: he types the number, or the
/// tool's own name.
fn ask_which(question: &str, tools: &[String]) -> Result<String, String> {
    use std::io::{BufRead, Write};
    println!("{question}");
    for (n, tool) in tools.iter().enumerate() {
        println!("  {}. {} ({tool})", n + 1, called(tool).0);
    }
    print!("Number: ");
    std::io::stdout().flush().ok();
    let mut line = String::new();
    std::io::stdin().lock().read_line(&mut line).map_err(|e| e.to_string())?;
    picked(line.trim(), tools).ok_or_else(|| format!("{} is not one of them: nothing was done.", line.trim()))
}

/// Which of the tools listed to him he answered with: its number in the list, or its name.
fn picked(answer: &str, tools: &[String]) -> Option<String> {
    answer.parse::<usize>().ok().and_then(|n| tools.get(n.wrapping_sub(1))).or_else(|| tools.iter().find(|t| t.as_str() == answer)).cloned()
}

/// Before signing in to another account: his accounts in airband, then the logins his tools here are signed in
/// to that airband keeps no copy of, to keep one of those instead. Reading those logins is the one time this
/// reads another tool's keychain item, and only at a terminal, where he is there to answer macOS. The label of
/// the one kept, or nothing to sign in to another.
fn attach_found() -> Result<Option<String>, String> {
    use std::io::{BufRead, IsTerminal, Write};
    if !std::io::stdin().is_terminal() {
        return Ok(None);
    }
    let mut found = super::logins::unattached();
    if found.is_empty() {
        return Ok(None);
    }
    let have = read_accounts(true);
    if !have.accounts.is_empty() {
        println!("In airband:");
        for a in &have.accounts {
            println!("     {} ({})", a.label, called(&a.harness).0);
        }
    }
    println!("Signed in on this computer, not yet in airband:");
    for (n, f) in found.iter().enumerate() {
        println!("  {}. {} ({})", n + 1, f.label, called(&f.tool).0);
    }
    let other = found.len() + 1;
    println!("  {other}. Sign in to another account");
    print!("Number: ");
    std::io::stdout().flush().ok();
    let mut line = String::new();
    std::io::stdin().lock().read_line(&mut line).map_err(|e| e.to_string())?;
    match line.trim().parse::<usize>() {
        Ok(n) if (1..other).contains(&n) => super::logins::attach(found.swap_remove(n - 1)).map(Some),
        Ok(n) if n == other => Ok(None),
        _ => Err(format!("{} is not one of them: nothing was done.", line.trim())),
    }
}

/// The tool an account named in a command is of: the one he named, else the one tool that has an account by that
/// id, number or label. When several tools have one by that name he is asked which, by number, at a terminal;
/// anything else that runs the command (a script, an agent) is told to name the tool.
fn tool_with(named: Option<&str>, account: &str) -> Result<String, String> {
    if let Some(named) = named {
        return which_tool(Some(named));
    }
    // Resolving a name needs only the saved list. Checking every allowance here
    // would hold up the switch before the tower even hears about it.
    let all = read_accounts(true);
    let of: Vec<&str> = all.accounts.iter().filter(|a| a.id == account || a.label.eq_ignore_ascii_case(account)).map(|a| a.harness.as_str()).collect();
    match of.as_slice() {
        [one] => Ok(one.to_string()),
        [] => which_tool(None).map_err(|_| format!("No saved account is {account}. Say which tool: airband accounts --tool <{}> â€¦", tools_with_accounts().join("|"))),
        several => {
            let mut tools: Vec<String> = Vec::new();
            for tool in several {
                if !tools.iter().any(|t| t == tool) {
                    tools.push(tool.to_string());
                }
            }
            if std::io::IsTerminal::is_terminal(&std::io::stdin()) {
                ask_which(&format!("Several tools have an account {account}. Which one?"), &tools)
            } else {
                Err(format!("Several tools have an account {account}. Say which: airband accounts --tool <{}> …", tools.join("|")))
            }
        }
    }
}

/// Every tool airband can keep accounts of.
fn tools_with_accounts() -> Vec<String> {
    super::logins::tools()
}

/// The tool whose accounts the command is about: the one he names with `--tool`, or the only one that has
/// accounts.
fn which_tool(named: Option<&str>) -> Result<String, String> {
    let with = tools_with_accounts();
    if let Some(named) = named {
        return with.iter().find(|t| *t == named).cloned().ok_or_else(|| format!("{named} has no accounts to switch between here. These do: {}.", with.join(", ")));
    }
    match with.as_slice() {
        [] => Err("None of your coding tools has accounts to switch between here.".into()),
        [only] => Ok(only.clone()),
        many => Err(format!("Say which tool: airband accounts --tool <{}>", many.join("|"))),
    }
}

/// `airband accounts`: list them. `save`, `add`, `use <account>`, `forget <account>`. With a tower running,
/// listing and switching go through it, so there is one keeper of the saved logins at a time.
pub(crate) fn accounts_command(cfg: &config::Config, args: &[String]) -> Result<(), String> {
    // `--json`: the list as data, for a program to read, wherever it comes in the command
    let read = crate::words("accounts", args, &["--tool"], &["--json"])?;
    let (json, args) = (read.is_on("json"), &read.rest);
    let named = read.flag("tool");
    /// How long the tower has to answer: a switch or an added login can take it a while.
    const TOWER_WITHIN: Duration = Duration::from_secs(60);
    let here = super::TowerHere::here(cfg, TOWER_WITHIN);
    let show = |a: &Accounts| print!("{}", shown(a, json));
    match args.first().map(String::as_str) {
        None => match by_tower(here.call::<wire::at::Accounts>(None, &wire::AccountsQuery { fresh: true, ..Default::default() }, None)) {
            ByTower::Said(now) => show(&now?),
            ByTower::NotRunning => show(&accounts()),
        },
        Some("use") => {
            let id = args.get(1).ok_or("Which account? airband accounts use <its email or number>")?;
            let harness = tool_with(named, id)?;
            match by_tower(here.call::<wire::at::UseAccount>(None, &wire::Nothing {}, Some(&airband_core::radio::UseAccount { harness: harness.to_string(), id: id.to_string() }))) {
                ByTower::Said(now) => show(&now?),
                ByTower::NotRunning => {
                    use_account(&harness, id)?.join().map_err(|_| "The switch ran into trouble partway; check which account is in use: airband accounts".to_string())?;
                    show(&read_accounts(true));
                }
            }
        }
        Some("save") => {
            let harness = chosen_tool(named.or(args.get(1).map(String::as_str)), "save the login in use of")?;
            println!("Saved {}.", super::logins::save(&kept(&harness)?)?)
        }
        Some("add") => {
            // `airband accounts add codex`, or asked which; asked first whether to keep a login already here
            let tool = named.or(args.get(1).map(String::as_str));
            if tool.is_none() && let Some(label) = attach_found()? {
                println!("Saved {label}. Every account stays signed in; switch with: airband accounts use <account>");
                return Ok(());
            }
            let harness = chosen_tool(tool, "add an account to")?;
            println!("Saved {}. Every account stays signed in; switch with: airband accounts use <account>", super::logins::add(&kept(&harness)?)?)
        }
        Some("forget") => {
            let id = args.get(1).ok_or("Which account? airband accounts forget <its email or number>")?;
            let harness = tool_with(named, id)?;
            println!("Forgot {}.", super::logins::forget(&kept(&harness)?, id)?)
        }
        Some(other) => return Err(format!("unknown: accounts {other}. Try: airband accounts [--json], accounts save, accounts add, accounts use <account>, accounts forget <account>")),
    }
    Ok(())
}

/// The list as he reads it, or with `json` as data: every account with its allowances, each window's share used
/// and when it starts again. Made from the list itself, which holds who each account is and never a login.
fn shown(a: &Accounts, json: bool) -> String {
    if json {
        return serde_json::to_string_pretty(a).unwrap_or_default() + "\n";
    }
    let mut out = String::new();
    for acct in &a.accounts {
        let limits: Vec<String> = acct.limits.iter().map(|l| {
            let mut label = format!("{} {:.0}%", l.name, l.used * 100.0);
            if let Some(at) = l.resets_at {
                let at = at / 1000;
                let when = airband_core::failure::when(at, airband_core::clock::now_ms() / 1000, crate::platform::zone_offset(at));
                label.push_str(&format!(" (resets {when})"));
            }
            label
        }).collect();
        out += &format!("{:<7}{:<34} {}\n", if acct.live { "in use" } else { "" }, acct.label, acct.problem.clone().unwrap_or_else(|| limits.join(", ")));
    }
    if let Some(note) = &a.note {
        out += &format!("{note}\n");
    }
    out
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    #[test]
    fn a_tool_is_picked_from_the_list_by_its_number_or_its_name() {
        let tools = ["first-tool".to_string(), "second-tool".to_string()];
        assert_eq!(picked("1", &tools).as_deref(), Some("first-tool"));
        assert_eq!(picked("2", &tools).as_deref(), Some("second-tool"));
        assert_eq!(picked("second-tool", &tools).as_deref(), Some("second-tool"));
        // a number not in the list, nothing, or another tool's name picks none: nothing is switched
        assert_eq!(picked("0", &tools), None);
        assert_eq!(picked("3", &tools), None);
        assert_eq!(picked("", &tools), None);
        assert_eq!(picked("third-tool", &tools), None);
    }

    #[test]
    fn the_list_as_data_carries_each_account_and_its_windows() {
        let a = Accounts {
            schema: airband_core::schema::Schema::newest(),
            accounts: vec![airband_core::radio::Account {
                id: "1".into(),
                harness: "some-tool".into(),
                label: "a@example.com".into(),
                identity: Default::default(),
                live: true,
                limits: vec![airband_core::radio::Limit { name: "week".into(), used: 0.62, resets_at: Some(1_800_000_000_000) }],
                problem: None,
            }],
            note: None,
            checked_at: 7,
        };
        let v: serde_json::Value = serde_json::from_str(&shown(&a, true)).unwrap();
        assert_eq!(v["accounts"][0]["label"], "a@example.com");
        assert_eq!(v["accounts"][0]["live"], true);
        assert_eq!(v["accounts"][0]["limits"][0], serde_json::json!({ "name": "week", "used": 0.62, "resets_at": 1_800_000_000_000u64 }));
        assert_eq!(v["checked_at"], 7);
        // read back as the list it was made from
        assert_eq!(serde_json::from_value::<Accounts>(v).unwrap(), a);
        let text = shown(&a, false);
        assert!(text.contains("in use a@example.com") && text.contains("week 62% (resets "), "{text}");
    }

    /// A tower that takes the connection and never answers.
    fn silent_tower() -> (std::net::TcpListener, u16) {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        (l, port)
    }

    #[test]
    fn a_tower_that_took_the_request_and_did_not_answer_in_time_is_not_taken_for_no_tower() {
        let (_held, port) = silent_tower();
        let agent = airband_io::http::Client::new(Duration::from_millis(500));
        match by_tower(airband_io::http::call::<wire::at::UseAccount>(&agent, &format!("http://127.0.0.1:{port}"), &[], None, &wire::Nothing {}, Some(&airband_core::radio::UseAccount { harness: "t".into(), id: "1".into() }))) {
            ByTower::Said(Err(why)) => assert!(why.contains("did not answer in time"), "{why}"),
            other => panic!("a slow tower must not make the switch run here as well: {other:?}"),
        }
    }

    /// A throwaway folder for one test: his home and the tool's own, with nothing of his in it.
    pub(crate) fn folder() -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("airband-identity-{}", config::random_hex(4)));
        std::fs::create_dir_all(&d).unwrap();
        d
    }
    pub(crate) fn looking<'a>(home: &std::path::Path, env: &'a dyn Fn(&str) -> Option<String>, keychain: &'a dyn Fn(&str) -> Option<String>) -> Looking<'a> {
        Looking { tool_home: home.to_path_buf(), user_home: home.to_path_buf(), env, keychain }
    }
    pub(crate) const NOTHING: &dyn Fn(&str) -> Option<String> = &|_| None;

    #[test]
    fn a_keychain_source_reads_only_through_the_keychain_it_is_given() {
        let src: IdSource = serde_json::from_value(serde_json::json!({ "place": { "kind": "keychain", "service": "a-service" }, "take": { "kind": "key", "provider": "p" } })).unwrap();
        let home = folder();
        assert!(found_at(&src, &looking(&home, NOTHING, NOTHING)).is_empty());
        let kc = |s: &str| (s == "a-service").then(|| "fake-kc-4321".to_string());
        assert_eq!(found_at(&src, &looking(&home, NOTHING, &kc)), vec![AccountIdentity::of_key("p", "fake-kc-4321")]);
        let _ = std::fs::remove_dir_all(home);
    }

    #[test]
    fn with_nothing_listening_the_command_does_it_itself() {
        let port = {
            let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            l.local_addr().unwrap().port()
        };
        let agent = airband_io::http::Client::new(Duration::from_secs(5));
        assert!(matches!(by_tower(airband_io::http::call::<wire::at::Accounts>(&agent, &format!("http://127.0.0.1:{port}"), &[], None, &Default::default(), None)), ByTower::NotRunning));
    }
}
