//! What his phone shows and changes of the agents defined in memory: each one's file, whole, with the notes kept
//! in the folder of memory named for it, and pausing one or letting it run again. Pausing is his own change to a
//! file he allowed, made from his phone, so it is allowed as he made it: no second card.
use super::*;
use airband_core::engine::{AgentFile, AgentState, Allowed, Note, PauseAgent};

/// How many of an agent's notes are listed, newest first.
const NOTES_MOST: usize = 200;

pub(in crate::tower) async fn file(app: &Arc<App>, name: &str) -> Result<AgentFile, String> {
    tick(app).await;
    let listed = app.engine.with(|k| k.listed.iter().find(|a| a.name == name.trim()).cloned()).ok_or_else(|| format!("There's no agent called {name}."))?;
    let dir = app.engine.dir();
    let file = airband_io::files::read_text(&dir.join(&listed.path)).map_err(|e| e.to_string())?.ok_or_else(|| format!("{} is not in memory on this computer", listed.path))?;
    let mut notes = Vec::new();
    let mut folders = vec![dir.join(&listed.name)];
    while let Some(folder) = folders.pop() {
        let Ok(entries) = airband_io::files::entries(&folder) else { continue };
        for entry in entries {
            if entry.file_name().and_then(|n| n.to_str()).is_none_or(|n| n.starts_with('.')) {
                continue;
            }
            let Ok(meta) = airband_io::files::metadata(&entry) else { continue };
            if meta.is_dir() {
                folders.push(entry);
                continue;
            }
            let at = meta.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs());
            let path = entry.strip_prefix(&dir).unwrap_or(&entry).to_string_lossy().replace('\\', "/");
            notes.push(Note { path, at, size: meta.len() });
        }
    }
    notes.sort_by(|a, b| b.at.cmp(&a.at).then_with(|| a.path.cmp(&b.path)));
    notes.truncate(NOTES_MOST);
    Ok(AgentFile { name: listed.name, path: listed.path, file, notes })
}

pub(in crate::tower) async fn pause(app: &Arc<App>, ask: PauseAgent) -> Result<(), String> {
    tick(app).await;
    let name = ask.name.trim();
    let listed = app.engine.with(|k| k.listed.iter().find(|a| a.name == name).cloned()).ok_or_else(|| format!("There's no agent called {name}."))?;
    match listed.state {
        AgentState::Paused if ask.paused => return Ok(()),
        AgentState::Here | AgentState::Elsewhere if !ask.paused => return Ok(()),
        AgentState::Broken | AgentState::Asking | AgentState::Refused => {
            return Err(format!("{name}'s file is not one you allowed as it is now: allow it first"));
        }
        _ => {}
    }
    let file = app.engine.dir().join(&listed.path);
    let body = airband_io::files::read_text(&file).map_err(|e| e.to_string())?.ok_or_else(|| format!("{} is not in memory on this computer", listed.path))?;
    let changed = paused_as(&body, ask.paused)?;
    airband_io::files::write_atomic(&file, changed.as_bytes()).map_err(|e| format!("Its file could not be saved: {}", airband_core::prose::clip(&e.to_string(), 80)))?;
    let allowed = Allowed { path: listed.path.clone(), digest: memory::digest(&changed), at: now_secs(), by: format!("{}, from the user's phone", config::station(&app.cfg())) };
    app.db(move |store| sync::keep_allowed(store, &allowed, false)).await;
    let words = if ask.paused { format!("Paused {name}: nothing of it runs until it is let run again.") } else { format!("{name} runs again.") };
    log(format!("engine: {words}"));
    {
        let mut inner = app.change();
        inner.record(Entry { id: config::random_hex(8), from: name.to_string(), kind: Some(Kind::Fyi), short: Some(words.clone()), full: words, ..Entry::default() });
        inner.tell();
    }
    tick(app).await;
    sync::share_later(app);
    Ok(())
}

/// An agent's file with `paused` set as asked in its head, and the rest exactly as written.
pub(in crate::tower) fn paused_as(body: &str, paused: bool) -> Result<String, String> {
    let (head, charter) = airband_core::engine::split_agent_file(body)?;
    let mut doc: toml_edit::DocumentMut = head.parse().map_err(|e: toml_edit::TomlError| format!("Its settings could not be read: {}", airband_core::prose::clip(e.to_string().lines().next().unwrap_or_default(), 80)))?;
    if paused {
        doc["paused"] = toml_edit::value(true);
    } else {
        doc.remove("paused");
    }
    let mut head = doc.to_string();
    if !head.ends_with('\n') {
        head.push('\n');
    }
    Ok(format!("+++\n{head}+++\n{charter}"))
}

/// What the agent that helps the user hand off work is told first: airband's own, the same everywhere.
const BUILDER: &str = include_str!("builder.md");

/// He tapped New agent: a chat starts in the folder he picked (or the memory folder when he picked none), a new
/// session of his usual coding tool on his defaults (or the tool and settings he changed them to), with an agent
/// told how to help him hand off one piece of ongoing work, and what he said, if anything. Nothing else of his
/// coding tool is touched.
pub(in crate::tower) async fn new_agent(app: &Arc<App>, ask: airband_core::engine::NewAgent) -> airband_core::radio::Reply {
    let memory = app.engine.dir();
    if let Err(e) = airband_io::files::make_folder(&memory) {
        return airband_core::radio::Reply { say: format!("The memory folder could not be made: {}", airband_core::prose::clip(&e.to_string(), 80)), ..Default::default() };
    }
    let chosen = match ask.folder.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(f) => match super::agents::folder_of(app, Some(f)) {
            Ok(path) => Some(path),
            Err(say) => return airband_core::radio::Reply { say, ..Default::default() },
        },
        None => None,
    };
    let said = ask.said.as_deref().map(str::trim).filter(|s| !s.is_empty());
    let changing = match ask.change.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(name) => {
            tick(app).await;
            let path = app.engine.with(|k| k.listed.iter().find(|a| a.name == name).map(|a| a.path.clone()));
            let Some(path) = path else { return airband_core::radio::Reply { say: format!("There's no agent called {name} any more."), ..Default::default() } };
            Some(format!("\nThe user tapped Change on the agent \"{name}\": its file is {path} in memory. Read it, then ask in one short line what they'd like different, and change only that (keep everything else as it is). The changed file waits for their tap, like a new one; say so in one line."))
        }
        None => None,
    };
    let from = ask.from.as_deref().and_then(|id| conversation(app, id));
    tick(app).await;
    let known = match chosen.as_deref() {
        Some(cwd) => in_folder_context(app, &memory, cwd),
        None => what_they_have(app, &memory),
    };
    let opening = if chosen.is_some() { OPENING_IN_FOLDER } else { OPENING };
    let task = match (changing, from, said) {
        (Some(change), _, Some(said)) => format!("{BUILDER}{change}\nThe user said: {said}"),
        (Some(change), _, None) => format!("{BUILDER}{change}"),
        (None, Some((name, project, lines)), _) => format!("{BUILDER}{known}{FROM_CHAT}\n\nThe project: {project}.\n\nThe conversation with {name}, its latest part:\n\n{lines}"),
        (None, None, Some(said)) => format!("{BUILDER}{known}\nThe user said: {said}"),
        (None, None, None) => format!("{BUILDER}{known}{opening}"),
    };
    let place = match chosen {
        Some(cwd) => {
            let team = app.read().folder_called(&cwd).0.unwrap_or_else(|| AGENTS_TEAM.into());
            crate::tower::teams::Place { name: team, folder: cwd }
        }
        None => crate::tower::teams::Place { name: AGENTS_TEAM.into(), folder: memory.to_string_lossy().into_owned() },
    };
    let idea = crate::tower::launch::Idea { tool: ask.tool.clone(), settings: ask.settings.clone(), project: Some(place.clone()), task, ..Default::default() };
    let shown = said.unwrap_or(if ask.change.is_some() {
        "Change an agent"
    } else if ask.from.is_some() {
        "Create an agent from this chat"
    } else {
        "New agent"
    });
    match crate::tower::launch::launch_showing(app, &place, &idea, None, crate::tower::launch::LaunchSource::User, shown).await {
        Ok(reply) => {
            // a chat that can become the agent it makes (see `agents::becomes`): one airband holds, by its id
            if let Some(airband_core::radio::Effect::Launching(l)) = reply.effect.as_deref()
                && let Some(id) = l.agent.clone()
            {
                app.db(move |store| drop(store.conn().execute("insert or ignore into builders (agent) values (?1)", [id]))).await;
            }
            reply
        }
        Err(reply) => reply,
    }
}

/// What Agent Builder is told when he tapped New agent and said nothing yet.
const OPENING: &str = "\nThe user has not said anything yet. Look briefly at what you can reach, then open by asking what they'd \
like taken off their hands, as three or four choices of a few words each (ask_user, with a choice of their own words): ongoing work \
in their projects where an agent would help, and things outside code that their tools can reach, such as their email, calendar or \
an account they run. Not every agent is for a project. Nothing else in that message.";

/// What Agent Builder is told when he tapped New agent with a folder already picked and said nothing yet.
const OPENING_IN_FOLDER: &str = "\nThe user has not said anything yet and chose this folder for the new agent. Look briefly at this folder \
and what you can reach, then open by asking what ongoing work here they'd like taken off their hands, as three or four choices of a few \
words each (ask_user, with a choice of their own words). Nothing else in that message.";

/// The folder he picked for Agent Builder to run in, the memory folder where its agent file goes, and the agents he
/// already has.
fn in_folder_context(app: &Arc<App>, memory: &std::path::Path, cwd: &str) -> String {
    let shown = app.read().disk.shown(std::path::Path::new(cwd));
    let agents: Vec<String> = app.engine.with(|k| k.listed.iter().map(|a| {
        let under = a.reports_to.as_deref().map(|lead| format!(", works for {lead}")).unwrap_or_default();
        format!("- {}{under}: {}", a.name, a.purpose.as_deref().unwrap_or("no purpose written"))
    }).collect());
    let agents = if agents.is_empty() { "- none yet".to_string() } else { agents.join("\n") };
    format!("\nThe user chose the folder {shown} ({cwd}) for this agent to operate in. Set `folder = {cwd:?}` in the agent's file \
under airband's memory folder ({}).\n\
Agents they already have (don't make one that does the same work; offer to give it to that one instead):\n{agents}\n", memory.display())
}

/// The user's projects (the folders their coding tools have worked in, newest first) and the agents they already
/// have, for Agent Builder: it asks what the agent is for rather than guessing from where it runs, and gives work
/// to an agent that does it already. The memory folder it runs in is not one of them.
fn what_they_have(app: &Arc<App>, memory: &std::path::Path) -> String {
    let worked = app.worked();
    let memory = memory.to_string_lossy();
    let projects: Vec<String> = app.read().recent(&worked).into_iter()
        .filter(|f| !f.folder.starts_with(memory.as_ref()) && f.name != AGENTS_TEAM)
        .take(PROJECTS_SHOWN)
        .map(|f| format!("- {} ({})", f.name, f.shown))
        .collect();
    let agents: Vec<String> = app.engine.with(|k| k.listed.iter().map(|a| {
        let under = a.reports_to.as_deref().map(|lead| format!(", works for {lead}")).unwrap_or_default();
        format!("- {}{under}: {}", a.name, a.purpose.as_deref().unwrap_or("no purpose written"))
    }).collect());
    let projects = if projects.is_empty() { "- none found".to_string() } else { projects.join("\n") };
    let agents = if agents.is_empty() { "- none yet".to_string() } else { agents.join("\n") };
    format!("\nThis folder is airband's memory, not a project of theirs: never take what an agent is for from what is in it.\n\
Their projects, newest first (an agent works in one only when its job is in that folder's files; any other agent, for their \
personal life or anything else, works in its own memory folder):\n{projects}\n\
Agents they already have (don't make one that does the same work; offer to give it to that one instead):\n{agents}\n")
}

/// How many of his projects Agent Builder is told of.
const PROJECTS_SHOWN: usize = 8;

/// What Agent Builder is told when he tapped Create agent in a chat's menu.
const FROM_CHAT: &str = "\nThe user tapped Create agent in the menu of one of their chats; its latest part is below. Read it for \
what they keep doing or asking for there: steps they repeat, checks they come back to, feedback they gave on how they want things done. \
Suggest one to three agents that would take ongoing work off their hands, each in one plain line saying what it would do and when \
(\"Each morning, check the checkout tests and tell you only if one fails\"), grounded in that conversation and in what their tools can \
actually reach. Don't claim more than that: if the chat holds nothing that repeats or keeps going, say so in one line and ask what \
they'd like to hand off. Don't continue the chat's own work, and don't repeat its contents back to them.";

/// The most of a chat Agent Builder is given to read, in characters, newest kept; and of any one line of it.
const CHAT_MOST: usize = 12_000;
const LINE_MOST: usize = 3_000;

/// The latest part of the chat with one agent here, its lines as said ("User: ..." and "<its name>: ..."), its
/// name, and the folder it works in: what Create agent in its menu gives Agent Builder. Nothing for an agent this computer has no lines of.
fn conversation(app: &Arc<App>, id: &str) -> Option<(String, String, String)> {
    let inner = app.read();
    let name = inner.find(id).map(|s| s.callsign.text());
    // the chat's own folder is the project: what its agent works in
    let project = inner.find(id).and_then(|s| s.agent.cwd.clone()).map(|cwd| inner.disk.shown(std::path::Path::new(&cwd))).unwrap_or_else(|| "the one that conversation is about".into());
    let mut lines: Vec<String> = Vec::new();
    let mut size = 0;
    for e in inner.log.iter().rev().filter(|e| e.agent.as_deref() == Some(id) || (e.his && e.to_agents.iter().any(|t| t == id))) {
        let who = if e.his { "User" } else { e.from.as_str() };
        // a long one (a pasted log, a whole diff) is cut, so the rest of the chat still fits
        let line = format!("{who}: {}", e.full.trim().chars().take(LINE_MOST).collect::<String>());
        size += line.len() + 2;
        if size > CHAT_MOST && !lines.is_empty() {
            break;
        }
        lines.push(line);
    }
    if lines.is_empty() {
        return None;
    }
    lines.reverse();
    let name = name.or_else(|| inner.log.iter().rev().find(|e| e.agent.as_deref() == Some(id)).map(|e| e.from.clone())).unwrap_or_else(|| "the agent".into());
    Some((name, project, lines.join("\n\n")))
}

/// The team the chats that make agents are in: the memory folder, by this name.
pub(in crate::tower) const AGENTS_TEAM: &str = "agents";

/// An agent's picture, by its name, from memory here.
pub(in crate::tower) async fn avatar(app: &Arc<App>, name: &str) -> Result<airband_core::engine::Avatar, String> {
    tick(app).await;
    let listed = app.engine.with(|k| k.listed.iter().find(|a| a.name == name.trim()).cloned()).ok_or_else(|| format!("There's no agent called {name}."))?;
    listed.avatar.as_ref().ok_or_else(|| format!("{} has no picture", listed.name))?;
    let raw = airband_io::files::read_bytes(&app.engine.dir().join(&listed.name).join(airband_core::engine::AVATAR)).map_err(|e| e.to_string())?.ok_or_else(|| format!("{}'s picture is not on this computer yet", listed.name))?;
    let jpeg = airband_core::encode::base64(&raw);
    Ok(airband_core::engine::Avatar { name: listed.name, version: airband_core::engine::avatar_version(&jpeg), jpeg })
}

/// He gave an agent a picture, or took it away: kept in the folder named for it in memory, so every computer has
/// it. Only how it looks: nothing it may do changes, so there is no card.
pub(in crate::tower) async fn set_avatar(app: &Arc<App>, ask: airband_core::engine::SetAvatar) -> Result<(), String> {
    use airband_core::engine::{AVATAR, AVATAR_LARGEST};
    tick(app).await;
    let name = app.engine.with(|k| k.listed.iter().find(|a| a.name == ask.name.trim()).map(|a| a.name.clone())).ok_or_else(|| format!("There's no agent called {}.", ask.name.trim()))?;
    let file = app.engine.dir().join(&name).join(AVATAR);
    match ask.jpeg.as_deref() {
        None => match airband_io::files::remove(&file) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(format!("Its picture could not be removed: {}", airband_core::prose::clip(&e.to_string(), 80))),
            _ => {}
        },
        Some(b64) => {
            let raw = airband_core::encode::unbase64(b64).ok_or("The picture came damaged. Send it again.")?;
            if raw.len() > AVATAR_LARGEST {
                return Err(format!("That picture is {} KB. Send one under {} KB.", raw.len() / 1024, AVATAR_LARGEST / 1024));
            }
            if !raw.starts_with(&[0xFF, 0xD8, 0xFF]) && !raw.starts_with(b"\x89PNG\r\n\x1a\n") {
                return Err("Send a JPEG or PNG picture.".into());
            }
            if let Some(dir) = file.parent() {
                airband_io::files::make_folder(dir).map_err(|e| e.to_string())?;
            }
            airband_io::files::write_atomic(&file, &raw).map_err(|e| format!("Its picture could not be saved: {}", airband_core::prose::clip(&e.to_string(), 80)))?;
        }
    }
    tick(app).await;
    sync::share_later(app);
    Ok(())
}
