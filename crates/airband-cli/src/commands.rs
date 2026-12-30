//! The commands that change how this computer's tower is set up, and say how it is: `relay`, `model`, `lan`,
//! `pair`, `unpair`, `quick`, `status`.
use crate::config::{self, Config};
use serde::Serialize;
use airband_core::pairing::Pairing;

/// How long the tower has to answer with its page.
const STATUS_WITHIN: std::time::Duration = std::time::Duration::from_secs(5);

/// `airband relay <url> [--admission <key>]` / `airband relay off`
pub(crate) fn relay(cfg: Config, args: &[String]) -> Result<(), String> {
    let read = crate::words("relay", args, &["--admission"], &[])?;
    match read.rest.first().map(String::as_str) {
        None => println!("{}", cfg.relay.as_deref().map(|r| format!("Your phone reaches this computer through {r}.")).unwrap_or("No relay: your phone reaches this computer at its own addresses, on the same network or over a private network.".into())),
        Some("off") => {
            config::change(|now| {
                now.relay = None;
                now.relay_admission = None;
                Ok(())
            })?;
            println!("No relay from now on. A phone paired through it must be paired again:  airband pair");
        }
        Some("on") => {
            config::change(|now| {
                now.relay = Some(config::RELAY.into());
                now.relay_admission = None;
                Ok(())
            })?;
            println!("Relay set to {}. A phone paired without it must be paired again:  airband pair", config::RELAY);
        }
        Some(url) => {
            if airband_core::links::web(url).is_none() {
                return Err(format!("a relay address is a web address, like {}", config::RELAY));
            }
            config::change(|now| {
                now.relay = Some(url.trim_end_matches('/').to_string());
                now.relay_admission = read.flag("admission").map(config::Secret::from);
                Ok(())
            })?;
            println!("Relay set to {url}. If airband is running it picks this up within ten seconds. Next: airband pair");
        }
    }
    Ok(())
}

/// `airband model`: show or change what reads. Everything it knows about providers comes from the catalogue
/// (`providers::offering`). What listens and what speaks are chosen on the phone, not here.
///
///   airband model                      what is set, and what can be
///   airband model none                 nothing reads
///   airband model <provider> [<offer>] [--key-env VARIABLE] [--<setting> <value> …]
///   airband model test                 one real call to what is set
///
/// A key is never given on the command line, where the shell and other programs can see it: it comes from an
/// environment variable, or is one already kept for that provider (`airband keys`). What reads decides what
/// of each agent's message is worth showing, and who his words are for.
pub(crate) fn model(cfg: Config, args: &[String]) -> Result<(), String> {
    use crate::providers::{self, Use};
    let (job, cmd, what, without) = (providers::Job::Summary, "model", "Model", "You get every message in full, and with several agents you are asked who yours is for.");
    let offered = || providers::offering(job).iter().map(|p| p.id.clone()).collect::<Vec<_>>().join(", ");
    let chosen = match args.first().map(String::as_str) {
        None => {
            let now = cfg.summarizer.clone();
            println!("{what}: {}.{}", now.describe(job), if now.is_none() { format!(" {without}") } else { String::new() });
            println!("Change it:  airband {cmd} <provider> [<offer>] [--key-env VARIABLE] [--setting value]  |  airband {cmd} none  |  airband {cmd} test");
            for (p, o) in providers::in_order(job) {
                let asks: Vec<String> = o.asks.iter().map(|a| if a.usual.is_empty() { format!("--{}", a.field) } else { format!("--{} ({})", a.field, a.usual) }).collect();
                println!("  {:<11} {:<15} {}{}", p.id, o.id, o.label, if asks.is_empty() { String::new() } else { format!(": {}", asks.join(", ")) });
            }
            return Ok(());
        }
        // one real call to what is set
        Some("test") => {
            println!("{}", crate::tower::try_model(&cfg)?);
            return Ok(());
        }
        Some(word) if word == Use::NONE => Use::default(),
        Some(id) => {
            let p = providers::offering(job).into_iter().find(|p| p.id == id).ok_or_else(|| format!("nothing called \"{id}\" does this: {} or none", offered()))?;
            // which of its offers: the one named after it, or the only one it has for this job. With several
            // and none named, he is asked which.
            let ways: Vec<_> = providers::in_order(job).into_iter().filter(|(q, _)| q.id == p.id).map(|(_, o)| o).collect();
            // every flag this provider's offers ask for, and the key's: any other is refused, never passed over
            let fields: Vec<String> = ways.iter().flat_map(|o| o.asks.iter().map(|a| format!("--{}", a.field))).chain(["--key-env".to_string()]).collect();
            let read = crate::words(cmd, args, &fields.iter().map(String::as_str).collect::<Vec<_>>(), &[])?;
            if read.rest.len() > 2 || !read.after.is_empty() {
                return Err(format!("airband {cmd} takes a provider, one of its ways, and flags; not \"{}\"", read.rest.get(2).or(read.after.first()).cloned().unwrap_or_default()));
            }
            let o = match (read.rest.get(1), ways.as_slice()) {
                (Some(name), _) => ways.iter().find(|o| o.id == **name).ok_or_else(|| format!("{} has nothing called \"{name}\" for this: {}", p.name, ways.iter().map(|o| o.id.as_str()).collect::<Vec<_>>().join(", ")))?,
                (None, [only]) => only,
                (None, _) => return Err(format!("{} does this more than one way. Say which:  airband {cmd} {id} <{}>", p.name, ways.iter().map(|o| o.id.as_str()).collect::<Vec<_>>().join(" | "))),
            };
            let mut u = Use::of(&p.id, &o.id);
            if p.key {
                u.key = match read.flag("key-env") {
                    Some(var) => std::env::var(var).ok().filter(|k| !k.is_empty()).ok_or_else(|| format!("{var} is not set"))?,
                    // one he already gave for this provider will do
                    None => cfg.key_of(&p.id).ok_or_else(|| format!("{} needs a key: --key-env <VARIABLE>, or give one first with  airband keys add {id}", p.name))?,
                };
            }
            for a in &o.asks {
                if let Some(said) = read.flag(&a.field) {
                    u.set.insert(a.field.clone(), serde_json::Value::String(said.to_string()));
                }
            }
            u
        }
    };
    config::change(|now| {
        if !chosen.key.is_empty() && now.key_of(&chosen.kind).as_ref() != Some(&chosen.key) {
            now.keep_key(&chosen.kind, chosen.key.clone());
        }
        now.choose_reader(chosen);
        Ok(())
    })?;
    // the tower reads its settings again whenever the file changes
    println!("Saved. airband uses it from now on.");
    Ok(())
}

/// `airband lan [on | off]`: whether a paired phone on the same network may reach this computer straight.
pub(crate) fn lan(cfg: Config, args: &[String]) -> Result<(), String> {
    let read = crate::words("lan", args, &[], &[])?;
    let on = match read.rest.as_slice() {
        [] => None,
        [one] if one == "on" => Some(true),
        [one] if one == "off" => Some(false),
        _ => return Err("airband lan takes on or off".into()),
    };
    let Some(on) = on else {
        println!("{}", if cfg.lan { "On: a paired phone on the same network reaches this computer directly, encrypted. Away from that network it goes through the relay." } else { "Off: a paired phone always goes through the relay." });
        println!("Change it:  airband lan on  |  airband lan off");
        return Ok(());
    };
    config::change(|now| {
        now.lan = on;
        Ok(())
    })?;
    println!("Saved. If airband is running it uses this from its next start: airband install");
    Ok(())
}

/// `airband resume [on | off]`: whether the chats in his terminals come back, run by airband, after the computer
/// restarts.
pub(crate) fn resume(cfg: Config, args: &[String]) -> Result<(), String> {
    let read = crate::words("resume", args, &[], &[])?;
    let on = match read.rest.as_slice() {
        [] => None,
        [one] if one == "on" => Some(true),
        [one] if one == "off" => Some(false),
        _ => return Err("airband resume takes on or off".into()),
    };
    let Some(on) = on else {
        println!("{}", if cfg.resume_terminal_chats { "On: after this computer restarts, the chats that were open in your terminals come back, run by airband, and schedules and other agents can start airband's own chats again." } else { "Off: after this computer restarts, nothing starts by itself. The chats that were open in your terminals stay ended, and airband's own start when you message them." });
        println!("Change it:  airband resume on  |  airband resume off");
        return Ok(());
    };
    config::change(|now| {
        now.resume_terminal_chats = on;
        Ok(())
    })?;
    println!("Saved. airband uses it the next time this computer restarts.");
    Ok(())
}

pub(crate) fn pair(cfg: Config, name: &str) -> Result<(), String> {
    // a slip like `airband pair --help` must not make a pairing called "--help"
    if name.starts_with('-') {
        return Err(format!("\"{name}\" is not a name for a phone. Use:  airband pair [name]"));
    }
    // one secret for a radio, whichever way it reaches the tower
    // read and, for a new one, added while the file is held: a pairing made meanwhile elsewhere is kept, and
    // two made at once under one name share one secret
    let secret = config::change(|now| {
        Ok(match now.pairings.iter().find(|p| p.name == name) {
            Some(p) => p.secret.to_string(),
            None => {
                let secret = airband_core::relay::new_secret();
                now.pairings.push(config::PairedRadio { name: name.into(), secret: secret.clone().into() });
                secret
            }
        })
    })?;
    let link = pairing_link(&cfg, secret.clone())?;
    let qr_link = pairing_camera_link(&cfg, secret).unwrap_or_else(|_| link.clone());
    match &cfg.relay {
        Some(relay) => println!("Pairing \"{name}\", through the relay at {relay}. Works from any network."),
        None => println!("Pairing \"{name}\" with no relay. It works where the phone can reach this computer: on its network, or over a private network both are on. Notifications need the relay, so none are sent."),
    }
    // on a terminal, the link as a picture to point the phone's camera at; piped somewhere, only the link
    if std::io::IsTerminal::is_terminal(&std::io::stdout())
        && let Some(picture) = render_qr(&qr_link)
    {
        println!("\nPoint your iPhone's Camera or airband at this:\n\n{picture}");
    }
    println!("\nOr open this on your phone, or paste it into the app. It is the key to your agents: treat it like a password.\n\n{link}");
    Ok(())
}

/// High-contrast terminal QR code (true black on bright white with medium error correction so screen glare and
/// terminal font rendering stay scannable).
fn render_qr(link: &str) -> Option<String> {
    let code = qrcode::QrCode::with_error_correction_level(link.as_bytes(), qrcode::EcLevel::M).ok()?;
    let picture = code.render::<qrcode::render::unicode::Dense1x2>().quiet_zone(true).build();
    let lines: Vec<String> = picture.lines().map(|l| format!("\x1b[107;30m{l}\x1b[0m")).collect();
    Some(lines.join("\n"))
}

fn pairing_of(cfg: &Config, secret: String) -> Result<Pairing, String> {
    Ok(match &cfg.relay {
        Some(relay) => Pairing::Relay { relay: relay.clone(), secret },
        None => {
            // where a radio can find this computer: its private network, and its own when that is allowed
            let at: Vec<String> = config::direct_addrs(cfg.lan).into_iter().map(|a| config::direct_url(a, cfg.port)).collect();
            if at.is_empty() {
                return Err("with no relay a phone must reach this computer itself, and it has no address a phone could use: join a network (and `airband lan on`), join a private network that the phone is on too, or `airband relay on`".into());
            }
            Pairing::Near { at, secret }
        }
    })
}

/// The pairing link for a radio with this secret, as `airband pair` shows it: through the relay when there is
/// one, else straight to this computer's own addresses. The phone shows this computer by its name from the start,
/// before it has reached it. Also what a client added from another is handed (`tower::http::clients`).
pub(crate) fn pairing_link(cfg: &Config, secret: String) -> Result<String, String> {
    pairing_of(cfg, secret)?.link(&config::station(cfg), &config::model()).map_err(|_| crate::terminal::NO_NAME.to_string())
}

/// The HTTPS fragment link encoded in the terminal QR code so the phone's own Camera app opens airband directly.
fn pairing_camera_link(cfg: &Config, secret: String) -> Result<String, String> {
    pairing_of(cfg, secret)?.camera_link(&config::station(cfg), &config::model()).map_err(|_| crate::terminal::NO_NAME.to_string())
}

/// The last step of `airband start` and `airband setup`: with no phone that has ever connected, show the code and
/// wait until one does, so he is told it worked. A code shown before and never used is shown again.
pub(crate) fn first_phone() -> Result<(), String> {
    let cfg = config::load()?;
    /// The tower was only just started: it is asked this often, this many times (twenty seconds in all), until it
    /// answers. Then whether a phone has connected is asked every `PHONE_ASKED_EVERY`.
    const ASKED_EVERY: std::time::Duration = std::time::Duration::from_millis(500);
    const ASKED_TIMES: u32 = 40;
    const PHONE_ASKED_EVERY: std::time::Duration = std::time::Duration::from_secs(1);
    let here = || crate::adapters::TowerHere::here(&cfg, STATUS_WITHIN).status();
    // the tower was only just started: until it answers there is nothing a phone could reach
    let mut status = here();
    for _ in 0..ASKED_TIMES {
        if status.is_some() {
            break;
        }
        std::thread::sleep(ASKED_EVERY);
        status = here();
    }
    let Some(status) = status else {
        return Err(format!("airband was started and does not answer. Its log: {}", config::dir().join("airband.log").display()));
    };
    if status.paired.iter().any(|p| p.reached) {
        println!("\nA phone is already paired. To pair another:  airband pair <a name for it>");
        return Ok(());
    }
    // the code of the pairing that waits for its phone, when there is one
    let name = status.paired.first().map_or("phone".to_string(), |p| p.name.clone());
    println!("\nOpen airband on your phone and scan this.");
    pair(config::load()?, &name)?;
    if !std::io::IsTerminal::is_terminal(&std::io::stdout()) {
        return Ok(());
    }
    println!("\nWaiting for your phone. Ctrl-C stops waiting; airband keeps running.");
    loop {
        std::thread::sleep(PHONE_ASKED_EVERY);
        if here().is_some_and(|s| s.paired.iter().any(|p| p.reached)) {
            println!("Your phone is connected.");
            return Ok(());
        }
    }
}

pub(crate) fn unpair(cfg: Config, name: Option<&str>) -> Result<(), String> {
    let name = name.ok_or_else(|| format!("which one? paired: {}", cfg.pairings.iter().map(|p| p.name.as_str()).collect::<Vec<_>>().join(", ")))?;
    let gone = config::change(|now| {
        let gone = now.pairings.iter().find(|p| p.name == name).cloned().ok_or_else(|| format!("no phone is paired as \"{name}\""))?;
        now.pairings.retain(|p| p.name != name);
        now.clients.remove(name);
        Ok(gone)
    })?;
    // tell the relay the channel is finished with, so it does not keep it on record for ever. If the relay
    // cannot be reached the radio is cut off all the same: the tower no longer answers on that channel.
    if let (Some(relay), Ok(keys)) = (&cfg.relay, airband_core::relay::Keys::derive(&gone.secret)) {
        use crate::tower::RelaySaid;
        match crate::tower::close_channel(relay, &keys) {
            // already closed is closed
            Ok(RelaySaid::Done | RelaySaid::Nothing | RelaySaid::Unknown | RelaySaid::Closed) => {}
            Ok(said) => eprintln!("{relay} did not close its channel ({said:?}). The phone is cut off all the same."),
            Err(e) => eprintln!("Could not reach {relay} to close its channel ({e}). The phone is cut off all the same."),
        }
    }
    println!("\"{name}\" is cut off. airband stops answering it within a minute.");
    Ok(())
}

/// `airband quick`: his own quick messages, offered on every radio after the standard ones.
///   airband quick                                  list them
///   airband quick add "Make no mistakes"           the label is also what is sent
///   airband quick add "Anti-AI" "Reread the writing style guide and fix what breaks it."
///   airband quick remove "Make no mistakes"
pub(crate) fn quick(cfg: Config, args: &[String]) -> Result<(), String> {
    let read = crate::words("quick", args, &[], &[])?;
    let words: Vec<&str> = read.rest.iter().map(String::as_str).collect();
    match words.as_slice() {
        [] => {
            for q in airband_core::radio::quick_defaults().iter().chain(&cfg.quick) {
                println!("{:<18} {}", q.label, q.text);
            }
            return Ok(());
        }
        ["add", label, text @ ..] if text.len() <= 1 => {
            let label = label.to_string();
            let text = text.first().map_or_else(|| format!("{}.", label.trim_end_matches('.')), |t| t.to_string());
            config::change(|now| {
                now.quick.retain(|q| q.label != label);
                now.quick.push(airband_core::radio::Quick { label: label.clone(), text });
                Ok(())
            })?;
        }
        ["remove", label] => config::change(|now| {
            let before = now.quick.len();
            now.quick.retain(|q| q.label != *label);
            if now.quick.len() == before { Err(format!("no quick message of yours is called \"{label}\"")) } else { Ok(()) }
        })?,
        _ => return Err("airband quick  |  airband quick add \"<label>\" [\"<what to send>\"]  |  airband quick remove \"<label>\"".into()),
    }
    println!("Saved. Your phone shows it within a moment.");
    Ok(())
}

/// A state or a kind as the wire writes it ("waiting", "needs-you").
fn word<T: Serialize>(t: &T) -> String {
    serde_json::to_value(t).ok().and_then(|v| v.as_str().map(String::from)).unwrap_or_default()
}

/// What `airband status --json` prints: whether the tower answers with its page, and the page when it does.
#[derive(Serialize)]
struct Standing<'a> {
    answers: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    status: Option<&'a crate::tower::Status>,
}

pub(crate) fn status(cfg: &Config, json: bool) {
    let status = crate::adapters::TowerHere::here(cfg, STATUS_WITHIN).status();
    if json {
        println!("{}", serde_json::to_string(&Standing { answers: status.is_some(), status: status.as_ref() }).expect("the tower's page writes as JSON"));
        return;
    }
    let Some(status) = status else {
        println!("airband is not running, or is a version that says how it stands another way.");
        return;
    };
    println!("airband is running.{}", if status.phone { format!(" On a call{}.", if status.held { " (standing by)" } else { "" }) } else { String::new() });
    for p in &status.paired {
        println!("  paired: {}{}", p.name, if p.reached { "" } else { ", which has not connected yet. Show its code again with  airband pair" });
    }
    // what it is set up to run and cannot find: each fails every time it is needed
    for p in &status.unfound {
        println!("  cannot find {}. Install it, or add its folder to PATH in your shell's startup files, then run `airband install` again.", p.words());
    }
    for s in &status.sessions {
        println!("  {:<26} {:<8} {}", s.callsign, word(&s.state), s.cwd.as_deref().unwrap_or("no folder"));
    }
    if status.sessions.is_empty() {
        println!("  no sessions have checked in yet");
    }
    // how its keys are kept, read here: the weaker form is said wherever they are
    println!("  keys: {}", crate::vault::place());
    if let Some(weaker) = crate::vault::weaker() {
        println!("  {weaker}");
    }
    match &status.kept {
        Some(kept) => println!("  kept: {} messages, {} raw events", kept.messages, kept.events),
        None => println!("  the database could not say how much it keeps"),
    }
    if !status.projects.is_empty() {
        println!("  can launch in: {}", status.projects.keys().cloned().collect::<Vec<_>>().join(", "));
    }
    for p in &status.pending {
        match p.kind {
            Some(kind) => println!("  waiting to be heard: {} ({})", p.callsign, word(&kind)),
            None => println!("  waiting to be heard: {}, not read yet", p.callsign),
        }
    }
    // the last changes to what is read out, each with what it was and what it became: why something was not read
    if !status.aloud.is_empty() {
        println!("  read aloud, lately:");
        for change in &status.aloud {
            println!("    {}", change.words());
        }
    }
}
