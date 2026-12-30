//! What his phone shows and changes of the agents defined in memory: each one's file, whole, with the notes kept
//! in the folder of memory named for it, and pausing one or letting it run again. Pausing is his own change to a
//! file he allowed, made from his phone, so it is allowed as he made it: no second card.
use super::*;
use airband_core::engine::{AgentFile, AgentState, Allowed, Note, PauseAgent};

/// How many of an agent's notes are listed, newest first.
const NOTES_MOST: usize = 200;

pub(in crate::tower) async fn file(app: &Arc<App>, id: Option<&str>, name: &str) -> Result<AgentFile, String> {
    tick(app).await;
    let listed = app.engine.resolve_listed(id, name).ok_or_else(|| format!("There's no agent called {name}."))?;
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
    let listed = app.engine.resolve_listed(ask.id.as_deref(), &ask.name).ok_or_else(|| format!("There's no agent called {}.", ask.name.trim()))?;
    let name = listed.name.as_str();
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

/// An agent's file with its `name` or `reports_to` updated in its TOML head, leaving the rest as written.
fn head_string_as(body: &str, key: &str, value: &str) -> Result<String, String> {
    let (head, charter) = airband_core::engine::split_agent_file(body)?;
    let mut doc: toml_edit::DocumentMut = head.parse().map_err(|e: toml_edit::TomlError| format!("Its settings could not be read: {}", airband_core::prose::clip(e.to_string().lines().next().unwrap_or_default(), 80)))?;
    doc[key] = toml_edit::value(value);
    let mut head = doc.to_string();
    if !head.ends_with('\n') {
        head.push('\n');
    }
    Ok(format!("+++\n{head}+++\n{charter}"))
}

/// Move the whole folder or leave it alone. A folder from a previous agent can contain
/// different notes with the same names, even when no agent has that name now.
fn move_memory_folder(dir: &std::path::Path, old_name: &str, new_name: &str) -> Result<bool, String> {
    use airband_core::engine::{AGENTS_FOLDER, FINISHED_FOLDER};
    use airband_io::files;
    for name in [old_name, new_name] {
        if name.eq_ignore_ascii_case(AGENTS_FOLDER) || name.eq_ignore_ascii_case(FINISHED_FOLDER)
            || name.contains(['/', '\\', ':']) || !airband_core::engine::path_reads(&format!("{name}/{}", airband_core::engine::AVATAR))
        {
            return Err("That name cannot be used for an agent’s memory folder.".into());
        }
    }
    let from = dir.join(old_name);
    let to = dir.join(new_name);
    let failed = |e: std::io::Error| format!("The memory folder could not be moved: {e}");
    let folder = |path: &std::path::Path| match files::link_metadata(path) {
        Ok(meta) if meta.is_dir() => Ok(true),
        Ok(_) => Err("An agent’s memory must be a folder of its own.".to_string()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(failed(e)),
    };
    let present = folder(&from)?;
    // On a case-insensitive disk the two spellings may already name the same folder.
    if folder(&to)? && (!present || !old_name.eq_ignore_ascii_case(new_name)
        || files::real_path(&from).map_err(failed)? != files::real_path(&to).map_err(failed)?)
    {
        return Err("That name already has a memory folder. Pick another name.".into());
    }
    if present {
        files::move_to(&from, &to).map_err(failed)?;
    }
    Ok(present)
}

/// Rename an agent defined in memory from his phone: resolves it by immutable charter id, live session id, or
/// current name; stamps its immutable id comment; preserves its id-keyed avatar; updates its file (`name`),
/// memory folder, workers' `reports_to`, and session bindings, keeping everything allowed with no second card.
#[cfg(test)]
pub(in crate::tower) async fn rename(app: &Arc<App>, old_name: &str, typed: &str, session_id: &str) -> Result<String, String> {
    rename_by_id(app, None, old_name, typed, session_id).await
}

pub(in crate::tower) async fn rename_by_id(app: &Arc<App>, id: Option<&str>, old_name: &str, typed: &str, session_id: &str) -> Result<String, String> {
    let new_name = typed.split_whitespace().collect::<Vec<_>>().join(" ");
    if new_name.is_empty() || new_name.chars().count() > 64 || new_name.contains(['/', '\\']) || !airband_core::engine::path_reads(&format!("{new_name}/{}", airband_core::engine::AVATAR)) {
        return Err("An agent\u{2019}s name must be 1 to 64 characters without slashes.".into());
    }
    tick(app).await;
    let all = app.engine.with(|k| k.listed.clone());
    let listed = resolve(&all, id, session_id)
        .or_else(|| resolve(&all, id, old_name))
        .cloned()
        .ok_or_else(|| format!("No agent charter named {} was found in memory (it may have been removed or replaced by another charter on this session).", old_name.trim()))?;
    if listed.name == new_name {
        return Ok(new_name);
    }
    if let Some(conflict) = all.iter().find(|a| a.path != listed.path && a.name.eq_ignore_ascii_case(&new_name)) {
        return Err(format!("Another agent charter ({}) is already called {new_name}. Merge or remove it first.", conflict.path));
    }
    let dir = app.engine.dir();
    let file = dir.join(&listed.path);
    let body = airband_io::files::read_text(&file).map_err(|e| e.to_string())?.ok_or_else(|| format!("{} is not in memory on this computer", listed.path))?;
    let (head, _) = agents::read(&body)?;
    let (cid, with_id) = airband_core::engine::ensure_charter_id(&listed.path, &body)?;
    let changed = head_string_as(&with_id, "name", &new_name)?;
    // Ensure the id-keyed avatar exists before moving the legacy notes folder so the badge never vanishes on rename.
    let id_avatar = dir.join(airband_core::engine::avatar_path_for_id(&cid));
    let legacy_avatar = dir.join(&listed.name).join(airband_core::engine::AVATAR);
    if !id_avatar.exists()
        && let Ok(Some(raw)) = airband_io::files::read_bytes(&legacy_avatar)
        && let Some(parent) = id_avatar.parent()
        && airband_io::files::make_folder(parent).is_ok()
    {
        airband_io::files::write_atomic(&id_avatar, &raw).ok();
    }
    let moved = move_memory_folder(&dir, &listed.name, &new_name)?;
    if let Err(e) = airband_io::files::write_atomic(&file, changed.as_bytes()) {
        if moved && let Err(why) = move_memory_folder(&dir, &new_name, &listed.name) {
            return Err(format!("The agent file could not be saved. Its memory is under {new_name}. {why}"));
        }
        return Err(format!("Its file could not be saved: {}", airband_core::prose::clip(&e.to_string(), 80)));
    }
    let station = config::station(&app.cfg());
    if !matches!(listed.state, AgentState::Broken | AgentState::Asking | AgentState::Refused) {
        let allowed = Allowed { path: listed.path.clone(), digest: memory::digest(&changed), at: now_secs(), by: format!("{station}, renamed from the user's phone") };
        app.db(move |store| sync::keep_allowed(store, &allowed, false)).await;
    }
    // Keep any workers reporting to this lead pointing at its new name.
    for worker in all.iter().filter(|a| a.path != listed.path && a.reports_to.as_deref().is_some_and(|r| r.trim().eq_ignore_ascii_case(&listed.name))) {
        let wfile = dir.join(&worker.path);
        let Ok(Some(wbody)) = airband_io::files::read_text(&wfile) else { continue };
        let Ok((_, wbody)) = airband_core::engine::ensure_charter_id(&worker.path, &wbody) else { continue };
        let Ok(wchanged) = head_string_as(&wbody, "reports_to", &new_name) else { continue };
        if airband_io::files::write_atomic(&wfile, wchanged.as_bytes()).is_ok()
            && !matches!(worker.state, AgentState::Broken | AgentState::Asking | AgentState::Refused)
        {
            let allowed = Allowed { path: worker.path.clone(), digest: memory::digest(&wchanged), at: now_secs(), by: format!("{station}, lead renamed from the user's phone") };
            app.db(move |store| sync::keep_allowed(store, &allowed, false)).await;
        }
    }
    let id_key = agents::bound_id_key(&cid, head.session.as_deref());
    let old_key = agents::bound_key(&listed.name, head.session.as_deref());
    let new_key = agents::bound_key(&new_name, head.session.as_deref());
    let (old_n, new_n, sid, path) = (listed.name.clone(), new_name.clone(), session_id.to_string(), listed.path.clone());
    app.db(move |store| {
        use rusqlite::params;
        drop(store.conn().execute("delete from bound where name = ?1", [&old_key]));
        drop(store.conn().execute("insert or replace into bound (name, agent) values (?1, ?2)", params![id_key, sid]));
        drop(store.conn().execute("insert or replace into bound (name, agent) values (?1, ?2)", params![new_key, sid]));
        drop(store.conn().execute("update engine_sessions set name = ?2 where path = ?3 or lower(name) = lower(?1)", params![old_n, new_n, path]));
        drop(store.conn().execute("update engine_sessions set lead = ?2 where lower(lead) = lower(?1)", params![old_n, new_n]));
    }).await;
    tick(app).await;
    sync::share_later(app);
    Ok(new_name)
}

/// What the agent that helps the user hand off work is told first: airband's own, the same everywhere.
const BUILDER: &str = include_str!("builder.md");

/// He tapped New agent: a chat starts in the folder he picked (or the memory folder when he picked none), a new
/// session of his usual coding tool on his defaults (or the tool and settings he changed them to), with an agent
/// told how to help him hand off one piece of ongoing work, and what he said, if anything. When started from an
/// existing open agent (`ask.from`), it matches that agent's coding tool, folder and settings. Nothing else of his
/// coding tool is touched.
pub(in crate::tower) async fn new_agent(app: &Arc<App>, ask: airband_core::engine::NewAgent) -> airband_core::radio::Reply {
    let _launch_guard = app.engine.builder_starts.lock().await;
    let memory = app.engine.dir();
    if let Err(e) = airband_io::files::make_folder(&memory) {
        return airband_core::radio::Reply { say: format!("The memory folder could not be made: {}", airband_core::prose::clip(&e.to_string(), 80)), ..Default::default() };
    }
    let source_id = ask.from.as_deref().map(str::trim).filter(|s| !s.is_empty()).map(str::to_string);
    if let Some(src) = source_id.as_deref()
        && let Some((existing, team)) = existing_builder_for(app, src).await
    {
        return airband_core::radio::Reply {
            say: "Agent Builder is already open for this chat.".into(),
            effect: Some(Box::new(airband_core::radio::Effect::Launching(airband_core::radio::Launching {
                agent: Some(existing),
                team,
                model: None,
                effort: None,
                task: false,
            }))),
            ..Default::default()
        };
    }
    let inherited = match source_id.as_deref() {
        Some(id) => from_agent(app, id, &memory, &ask).await,
        None => SourceAgent::default(),
    };
    let chosen = match ask.folder.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(f) => match super::agents::folder_of(app, Some(f)) {
            Ok(path) => Some(path),
            Err(say) => return airband_core::radio::Reply { say, ..Default::default() },
        },
        None => inherited.folder,
    };
    let said = ask.said.as_deref().map(str::trim).filter(|s| !s.is_empty());
    let changing = match ask.change.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(name) => {
            tick(app).await;
            let found = app.engine.resolve_listed(None, name);
            let Some(found) = found else { return airband_core::radio::Reply { say: format!("There's no agent called {name} any more."), ..Default::default() } };
            Some(format!("\nThe user tapped Change on the agent \"{}\": its file is {} in memory. Read it, then ask in one short line what they'd like different, and change only that (keep everything else as it is). The changed file waits for their tap, like a new one; say so in one line.", found.name, found.path))
        }
        None => None,
    };
    let from = source_id.as_deref().and_then(|id| conversation(app, id));
    tick(app).await;
    let known = match chosen.as_deref() {
        Some(cwd) => in_folder_context(app, &memory, cwd),
        None => what_they_have(app, &memory),
    };
    let opening = if chosen.is_some() { OPENING_IN_FOLDER } else { OPENING };
    let builder_id = crate::tower::held::new_id();
    let session_note = format!("\nYour session id is \"{builder_id}\". Always set `session = \"{builder_id}\"` in the agent's frontmatter so THIS chat immediately becomes the agent when the user taps Allow (never write `session = \"keep\"` unless they explicitly asked for a separate session).");
    let task = match (changing, from, said) {
        (Some(change), _, Some(said)) => format!("{BUILDER}{change}\nThe user said: {said}"),
        (Some(change), _, None) => format!("{BUILDER}{change}"),
        (None, Some((name, project, lines)), _) => format!("{BUILDER}{known}{session_note}{FROM_CHAT}\n\nThe project: {project}.\n\nThe conversation with {name}, its latest part:\n\n{lines}"),
        (None, None, Some(said)) => format!("{BUILDER}{known}{session_note}\nThe user said: {said}"),
        (None, None, None) => format!("{BUILDER}{known}{session_note}{opening}"),
    };
    let place = match chosen {
        Some(cwd) => {
            let team = app.read().folder_called(&cwd).0.unwrap_or_else(|| AGENTS_TEAM.into());
            crate::tower::teams::Place { name: team, folder: cwd }
        }
        None => crate::tower::teams::Place { name: AGENTS_TEAM.into(), folder: memory.to_string_lossy().into_owned() },
    };
    let tool = ask.tool.clone().or(inherited.tool);
    let mut settings = inherited.settings;
    for (k, v) in &ask.settings {
        settings.insert(k.clone(), v.clone());
    }
    let idea = crate::tower::launch::Idea { tool, settings, project: Some(place.clone()), task, id: Some(builder_id), ..Default::default() };
    let shown = said.unwrap_or(if ask.change.is_some() {
        "Change an agent"
    } else if ask.from.is_some() {
        "Create an agent from this chat"
    } else {
        "New agent"
    });
    match crate::tower::launch::launch_showing(app, &place, &idea, inherited.launcher.as_ref(), crate::tower::launch::LaunchSource::User, shown).await {
        Ok(reply) => {
            // a chat that can become the agent it makes (see `agents::becomes`): one airband holds, by its id
            if let Some(airband_core::radio::Effect::Launching(l)) = reply.effect.as_deref()
                && let Some(id) = l.agent.clone()
            {
                {
                    let mut inner = app.change();
                    inner.pre_name_builder(&id, &place.name);
                    if let Some(src) = source_id.clone() {
                        inner.builder_for.insert(id.clone(), src);
                    }
                    inner.tell();
                }
                let src = source_id;
                let created_at = now_secs() as i64;
                app.db(move |store| drop(store.conn().execute("insert or replace into builders (agent, source, created_at) values (?1, ?2, ?3)", rusqlite::params![id, src, created_at]))).await;
            }
            reply
        }
        Err(reply) => reply,
    }
}

/// A slow launch failed after we answered the phone. Wait until new_agent has
/// finished saving its reservation, even if the tool failed just as we answered.
pub(in crate::tower) async fn builder_failed(app: &Arc<App>, id: String) {
    let _launch_guard = app.engine.builder_starts.lock().await;
    app.db({
        let id = id.clone();
        move |store| drop(store.conn().execute("delete from builders where agent = ?1", [id]))
    }).await;
    let mut inner = app.change();
    inner.builder_for.remove(&id);
    inner.given.remove(&AgentId::new(id));
    inner.tell();
}

/// An open (or still-starting) Agent Builder chat already started from `source`, if one exists.
async fn existing_builder_for(app: &Arc<App>, source: &str) -> Option<(String, String)> {
    let src = source.to_string();
    let known: Vec<String> = app.db(move |store| {
        store.conn().prepare("select agent from builders where source = ?1").ok()
            .and_then(|mut q| q.query_map([src], |r| r.get::<_, String>(0)).ok().map(|rows| rows.flatten().collect()))
            .unwrap_or_default()
    }).await;
    let now = now_ms();
    let mut stale: Vec<String> = Vec::new();
    let mut live: Option<(String, String)> = None;
    {
        let inner = app.read();
        for bid in known {
            if let Some(s) = inner.find(&bid) {
                if !s.archived {
                    let team = inner.team_name(&s.team).unwrap_or(AGENTS_TEAM).to_string();
                    live = Some((bid, team));
                    break;
                }
                stale.push(bid);
            } else if inner.kept_held(&bid).is_some()
                || inner.given.get(&AgentId::new(bid.as_str())).is_some_and(|g| now.saturating_sub(g.at) < 180_000)
            {
                live = Some((bid, AGENTS_TEAM.into()));
                break;
            } else {
                stale.push(bid);
            }
        }
    }
    if !stale.is_empty() {
        {
            let mut inner = app.change();
            for s in &stale {
                inner.builder_for.remove(s);
            }
            inner.tell();
        }
        app.db(move |store| {
            for s in stale {
                drop(store.conn().execute("delete from builders where agent = ?1", [s]));
            }
        }).await;
    }
    live
}

/// The open agent's own coding tool, launcher, folder and settings, matched when he taps Create agent from its chat.
#[derive(Default)]
pub(super) struct SourceAgent {
    pub(super) tool: Option<String>,
    pub(super) launcher: Option<crate::tower::LauncherId>,
    pub(super) folder: Option<String>,
    pub(super) settings: std::collections::BTreeMap<String, Option<String>>,
}

pub(super) async fn from_agent(app: &Arc<App>, source_id: &str, memory: &std::path::Path, ask: &airband_core::engine::NewAgent) -> SourceAgent {
    let (harness, kept, cwd, model, effort) = {
        let inner = app.read();
        let Some(s) = inner.find(source_id) else { return SourceAgent::default() };
        let harness = (!s.agent.harness.is_empty()).then(|| s.agent.harness.clone());
        let kept = inner.kept_held(source_id);
        let cwd = s.agent.cwd.clone().or_else(|| kept.as_ref().map(|k| k.cwd.clone()));
        (harness, kept, cwd, s.model.clone(), s.effort.clone())
    };
    let cfg = app.cfg();
    let mut out = SourceAgent::default();
    if ask.tool.is_none()
        && let Some(h) = harness.as_ref()
        && cfg.launchers.values().any(|l| l.harness == *h)
    {
        out.tool = Some(h.clone());
        if let Some(k) = kept.as_ref()
            && cfg.launchers.get(&k.launcher).is_some_and(|l| l.harness == *h)
        {
            out.launcher = Some(crate::tower::LauncherId::new(k.launcher.as_str()));
        }
    }
    if ask.folder.is_none()
        && let Some(dir) = cwd.as_deref().map(str::trim).filter(|d| !d.is_empty())
        && let Ok(path) = super::agents::folder_of(app, Some(dir))
        && !same_dir(std::path::Path::new(&path), memory)
    {
        out.folder = Some(path);
    }
    let effective_tool = ask.tool.as_deref().or(out.tool.as_deref());
    if effective_tool.is_none() || effective_tool != harness.as_deref() {
        return out;
    }
    let probe = crate::tower::launch::Idea { tool: effective_tool.map(str::to_string), ..Default::default() };
    let Ok((launcher_name, target_launcher)) = crate::tower::launch::starter(app, &probe, out.launcher.as_ref()) else {
        return out;
    };
    let rows = crate::tower::agent_settings::declared(&target_launcher.harness, Some(&target_launcher));
    let mut raw: std::collections::BTreeMap<String, String> = std::collections::BTreeMap::new();
    if let Ok(live) = crate::tower::agent_settings::of(app, source_id).await {
        for s in live.settings {
            if let Some(val) = s.now.filter(|v| !v.trim().is_empty()) {
                raw.insert(s.id, val);
            }
        }
    }
    use airband_core::settings::Role;
    for row in &rows {
        if raw.contains_key(&row.id) {
            continue;
        }
        let fallback = match row.role {
            Role::Model => kept.as_ref().and_then(|k| k.model.clone()).or_else(|| model.clone()),
            Role::Effort => kept.as_ref().and_then(|k| k.effort.clone()).or_else(|| effort.clone()),
            Role::Access => kept.as_ref().and_then(|k| k.mode.clone()),
            _ => None,
        };
        if let Some(val) = fallback.filter(|v| !v.trim().is_empty()) {
            raw.insert(row.id.clone(), val);
        }
    }
    let menu = crate::tower::held::offers(&app.read(), &launcher_name, &target_launcher);
    for row in &rows {
        if ask.settings.contains_key(&row.id) {
            continue;
        }
        let Some(val) = raw.get(&row.id) else { continue };
        let resolved = match row.role {
            Role::Model => {
                if target_launcher.says_its_settings() {
                    Some(val.clone())
                } else {
                    match_choice(val, &menu.models)
                }
            }
            Role::Effort => {
                if target_launcher.says_its_settings() {
                    Some(val.clone())
                } else {
                    match_choice(val, &menu.efforts)
                }
            }
            Role::Access => (target_launcher.says_its_settings() || target_launcher.in_mode(val).is_ok()).then(|| val.clone()),
            _ => (target_launcher.held.is_some() && crate::tower::agent_settings::tool_takes(row, Some(&target_launcher))).then(|| val.clone()),
        };
        if let Some(val) = resolved {
            out.settings.insert(row.id.clone(), Some(val));
        }
    }
    out
}

/// Match a reported setting value against the launcher's offered choices: exact id, case-insensitive id/name,
/// or a unique word token (so a model id like `claude-opus-4-6` maps to `opus`).
fn match_choice(val: &str, choices: &[airband_core::tools::Choice]) -> Option<String> {
    if let Some(c) = choices.iter().find(|c| c.id == val) {
        return Some(c.id.clone());
    }
    let low = val.trim().to_ascii_lowercase();
    if let Some(c) = choices.iter().find(|c| c.id.eq_ignore_ascii_case(&low) || c.name.eq_ignore_ascii_case(&low)) {
        return Some(c.id.clone());
    }
    let tokens: Vec<&str> = low.split(|ch: char| !ch.is_ascii_alphanumeric()).filter(|t| !t.is_empty()).collect();
    let mut hits = choices.iter().filter(|c| tokens.iter().any(|t| c.id.eq_ignore_ascii_case(t)));
    let first = hits.next()?;
    hits.next().is_none().then(|| first.id.clone())
}

fn same_dir(a: &std::path::Path, b: &std::path::Path) -> bool {
    airband_io::files::real_path(a).ok().zip(airband_io::files::real_path(b).ok()).is_some_and(|(x, y)| x == y)
        || a.to_string_lossy().trim_end_matches(['/', '\\']) == b.to_string_lossy().trim_end_matches(['/', '\\'])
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

/// An agent's picture, by its immutable id or name, from memory here. Reads `avatars/<id>.jpg` first and falls
/// back to the legacy `<name>/avatar.jpg` slot.
pub(in crate::tower) async fn avatar(app: &Arc<App>, id: Option<&str>, name: &str) -> Result<airband_core::engine::Avatar, String> {
    tick(app).await;
    let listed = app.engine.resolve_listed(id, name).ok_or_else(|| format!("There's no agent called {name}."))?;
    listed.avatar.as_ref().ok_or_else(|| format!("{} has no picture", listed.name))?;
    let dir = app.engine.dir();
    let cid = listed.id.clone().unwrap_or_else(|| airband_core::engine::path_charter_id(&listed.path));
    let id_file = dir.join(airband_core::engine::avatar_path_for_id(&cid));
    let legacy_file = dir.join(&listed.name).join(airband_core::engine::AVATAR);
    let raw = airband_io::files::read_bytes(&id_file)
        .ok()
        .flatten()
        .or_else(|| airband_io::files::read_bytes(&legacy_file).ok().flatten())
        .ok_or_else(|| format!("{}'s picture is not on this computer yet", listed.name))?;
    let jpeg = airband_core::encode::base64(&raw);
    Ok(airband_core::engine::Avatar { name: listed.name, version: airband_core::engine::avatar_version(&jpeg), jpeg })
}

/// He gave an agent a picture, or took it away: kept under `avatars/<id>.jpg` (immutable across renames) and
/// mirrored to `<name>/avatar.jpg` for older towers. Only how it looks: nothing it may do changes, so there is
/// no card.
pub(in crate::tower) async fn set_avatar(app: &Arc<App>, ask: airband_core::engine::SetAvatar) -> Result<(), String> {
    use airband_core::engine::{AVATAR, AVATAR_LARGEST};
    tick(app).await;
    let listed = app.engine.resolve_listed(ask.id.as_deref(), &ask.name).ok_or_else(|| format!("There's no agent called {}.", ask.name.trim()))?;
    let dir = app.engine.dir();
    let cid = listed.id.clone().unwrap_or_else(|| airband_core::engine::path_charter_id(&listed.path));
    let id_file = dir.join(airband_core::engine::avatar_path_for_id(&cid));
    let legacy_file = dir.join(&listed.name).join(AVATAR);
    match ask.jpeg.as_deref() {
        None => {
            for file in [&id_file, &legacy_file] {
                match airband_io::files::remove(file) {
                    Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                        return Err(format!("Its picture could not be removed: {}", airband_core::prose::clip(&e.to_string(), 80)));
                    }
                    _ => {}
                }
            }
        }
        Some(b64) => {
            let raw = airband_core::encode::unbase64(b64).ok_or("The picture came damaged. Send it again.")?;
            if raw.len() > AVATAR_LARGEST {
                return Err(format!("That picture is {} KB. Send one under {} KB.", raw.len() / 1024, AVATAR_LARGEST / 1024));
            }
            if !raw.starts_with(&[0xFF, 0xD8, 0xFF]) && !raw.starts_with(b"\x89PNG\r\n\x1a\n") {
                return Err("Send a JPEG or PNG picture.".into());
            }
            for file in [&id_file, &legacy_file] {
                if let Some(parent) = file.parent() {
                    airband_io::files::make_folder(parent).map_err(|e| e.to_string())?;
                }
                airband_io::files::write_atomic(file, &raw).map_err(|e| format!("Its picture could not be saved: {}", airband_core::prose::clip(&e.to_string(), 80)))?;
            }
        }
    }
    tick(app).await;
    sync::share_later(app);
    Ok(())
}
