//! What his phone shows and changes of the agents defined in memory: each one's file, whole, with the notes kept
//! in the folder of memory named for it, and pausing one or letting it run again. Pausing is his own change to a
//! file he allowed, made from his phone, so it is allowed as he made it: no second card.
use super::*;
use airband_core::engine::{AgentFile, AgentState, Allowed, Note, PauseAgent};

/// How many of an agent's notes are listed, newest first.
const NOTES_MOST: usize = 200;

pub(in crate::tower) async fn file(app: &Arc<App>, name: &str) -> Result<AgentFile, String> {
    if !app.cfg().engine_on {
        return Err(OFF.into());
    }
    tick(app).await;
    let listed = app.engine.with(|k| k.listed.iter().find(|a| a.name == name.trim()).cloned()).ok_or_else(|| format!("no agent called {name} is defined in memory"))?;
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
    if !app.cfg().engine_on {
        return Err(OFF.into());
    }
    tick(app).await;
    let name = ask.name.trim();
    let listed = app.engine.with(|k| k.listed.iter().find(|a| a.name == name).cloned()).ok_or_else(|| format!("no agent called {name} is defined in memory"))?;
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
    airband_io::files::write_atomic(&file, changed.as_bytes()).map_err(|e| format!("its file could not be written: {e}"))?;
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
    let mut doc: toml_edit::DocumentMut = head.parse().map_err(|e| format!("its settings do not read: {e}"))?;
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

/// He tapped New agent: a chat starts, by his usual coding tool and his defaults, in the memory folder, with an
/// agent told how to help him hand off one piece of ongoing work, and what he said, if anything.
pub(in crate::tower) async fn new_agent(app: &Arc<App>, ask: airband_core::engine::NewAgent) -> airband_core::radio::Reply {
    if !app.cfg().engine_on {
        return airband_core::radio::Reply { say: "Turn on agent teams first, in Settings.".into(), ..Default::default() };
    }
    let folder = app.engine.dir();
    if let Err(e) = airband_io::files::make_folder(&folder) {
        return airband_core::radio::Reply { say: format!("The memory folder could not be made: {e}"), ..Default::default() };
    }
    let said = ask.said.as_deref().map(str::trim).filter(|s| !s.is_empty());
    let task = match said {
        Some(said) => format!("{BUILDER}\nThe user said: {said}"),
        None => format!("{BUILDER}\nThe user has not said anything yet: start by looking, then greet them with your proposals."),
    };
    let place = crate::tower::teams::Place { name: AGENTS_TEAM.into(), folder: folder.to_string_lossy().into_owned() };
    let idea = crate::tower::launch::Idea { project: Some(place.clone()), task, ..Default::default() };
    match crate::tower::launch::launch(app, &place, &idea).await {
        Ok(reply) | Err(reply) => reply,
    }
}

/// The team the chats that make agents are in: the memory folder, by this name.
pub(in crate::tower) const AGENTS_TEAM: &str = "agents";
