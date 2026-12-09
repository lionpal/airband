//! Any agent defined in memory makes, changes and retires the agents that report to it, through the tower
//! (`set_worker`), and what it writes for them runs without his card: his Allow of the root agent above them is
//! the approval. The tower knows which agent asks, so only that one can: a file written into memory any other way
//! waits for his Allow as always. Each such change is in his chat, quietly, and can be undone by him.
//!
//! What it may not do: change its own file, take over an agent that reports to another or to nobody. A root agent
//! (one that reports to nobody) is made and changed only with his Allow.
use super::*;
use airband_core::engine::{AGENTS_FOLDER, Allowed, FINISHED_FOLDER, SetWorker, WorkerSet, topic_word};

pub(in crate::tower) async fn set(app: &Arc<App>, ask: SetWorker) -> WorkerSet {
    match set_or_why(app, ask).await {
        Ok(path) => WorkerSet::Done { path },
        Err(why) => WorkerSet::Refused { why },
    }
}

async fn set_or_why(app: &Arc<App>, ask: SetWorker) -> Result<String, String> {
    let _editing = app.engine.worker_edits.lock().await;
    tick(app).await;
    // which agent in memory asks: the one whose session this is
    let (lead, family) = {
        let inner = app.read();
        let family = ask.from.as_ref().and_then(|from| peers::sender(&inner, from)).map(|(id, _, _)| peers::family(&inner, &id)).unwrap_or_default();
        (family.name.clone().ok_or("only an agent bound to an approved definition can manage its workers")?, family)
    };
    let listed = app.engine.with(|k| k.listed.clone());
    if !listed.iter().any(|a| a.name == lead && a.state == airband_core::engine::AgentState::Here) {
        return Err(format!("{lead} is not an active agent defined on this computer"));
    }
    let name = ask.name.trim().to_string();
    if name.is_empty() || name == lead {
        return Err("a worker has a name of its own, not its lead's".into());
    }
    // the file it changes is its worker's: where that one is, or a new one named for it
    let existing = listed.iter().find(|a| a.name == name);
    let path = existing.map_or_else(|| format!("{AGENTS_FOLDER}/{}.md", topic_word(&name)), |a| a.path.clone());
    let file = app.engine.dir().join(&path);
    // Only the approved file can grant this lead control. A pending edit, or a different
    // name that normalizes to the same filename, cannot transfer a worker.
    let approved = if existing.is_some() || file.exists() {
        let path = path.clone();
        let body: Option<String> = app.db(move |store| store.conn().query_row(
            "select body from allowed_body join allowed using (path, digest) where path = ?1 and refused = 0",
            [path], |row| row.get(0),
        ).ok()).await;
        let old = body.as_deref().and_then(|body| agents::read(body).ok()).map(|(head, _)| head);
        if !old.as_ref().is_some_and(|head| head.name.trim() == name && head.reports_to.as_deref().map(str::trim) == Some(lead.as_str())) {
            return Err(format!("{name} has no approved definition reporting to {lead}; only the user can assign it"));
        }
        old
    } else {
        None
    };
    let Some(body) = ask.file.filter(|b| !b.trim().is_empty()) else {
        // retired: its file goes, and with it its triggers
        if existing.is_none() {
            return Err(format!("no agent called {name} reports to {lead}"));
        }
        airband_io::files::remove(&file).map_err(|e| format!("its file could not be removed: {e}"))?;
        said(app, &lead, format!("{lead} retired {name}, which reported to it."), None);
        tick(app).await;
        return Ok(path);
    };
    let (head, _) = agents::read(&body)?;
    if head.name.trim() != name {
        return Err(format!("the file names {}, not {name}", head.name.trim()));
    }
    if head.reports_to.as_deref().map(str::trim) != Some(lead.as_str()) {
        return Err(format!("a worker {lead} manages says so in its file: reports_to = \"{lead}\""));
    }
    if let Some(session) = head.session.as_deref().map(str::trim)
        && !matches!(session, "" | "keep" | "fresh")
        && approved.as_ref().and_then(|old| old.session.as_deref()).map(str::trim) != Some(session)
    {
        return Err("only the user can assign an existing session to a worker; choose keep or fresh".into());
    }
    if let Some(dir) = file.parent() {
        airband_io::files::make_folder(dir).map_err(|e| e.to_string())?;
    }
    let was = airband_io::files::read_text(&file).ok().flatten();
    airband_io::files::write_atomic(&file, body.as_bytes()).map_err(|e| format!("its file could not be written: {e}"))?;
    // allowed as his Allow of the lead's file says, for this version alone
    let allowed = Allowed { path: path.clone(), digest: memory::digest(&body), at: now_secs(), by: format!("{lead}, which manages its workers") };
    app.db(move |store| sync::keep_allowed(store, &allowed, false)).await;
    let verb = if existing.is_some() { "changed" } else { "made" };
    let (summary, lines) = was.as_deref().map(|was| changed_lines(was, &body)).unwrap_or_default();
    said(app, &lead, format!("{lead} {verb} {name}, which reports to it{summary}. Its file is {path} in memory."), Some(lines).filter(|l| !l.is_empty()));
    bus::tower_says(app, "agent.allowed", format!("{name}: {verb} by {lead}, which manages it"), Some((&lead, family)));
    tick(app).await;
    sync::share_later(app);
    Ok(path)
}

/// An agent defined in memory whose job is done ends, asked by its own session or by the lead it reports to: its
/// file is set aside in memory (`finished/`), its triggers stop, and his chat says why in one line.
pub(in crate::tower) async fn finish(app: &Arc<App>, ask: airband_core::engine::Finish) -> WorkerSet {
    match finish_or_why(app, ask).await {
        Ok(path) => WorkerSet::Done { path },
        Err(why) => WorkerSet::Refused { why },
    }
}

async fn finish_or_why(app: &Arc<App>, ask: airband_core::engine::Finish) -> Result<String, String> {
    let why = ask.why.trim().to_string();
    if why.is_empty() {
        return Err("say why it is done, in a few words the user will read".into());
    }
    tick(app).await;
    let from = ask.from.as_ref().ok_or("only the agent itself, or its lead, ends it")?;
    let (session, callsign, family) = {
        let inner = app.read();
        let (id, callsign, _) = peers::sender(&inner, from).ok_or("airband does not know this session as one of its agents")?;
        let family = peers::family(&inner, &id);
        (id, callsign, family)
    };
    let listed = app.engine.with(|k| k.listed.clone());
    let name = ask.name.trim();
    let me = listed.iter().find(|a| a.name == name).ok_or_else(|| format!("no agent defined in memory is called {name}"))?;
    let its_own = me.agent.as_deref() == Some(session.as_str());
    let its_lead = me.reports_to.as_deref().is_some_and(|lead| listed.iter().any(|a| a.name == lead && a.agent.as_deref() == Some(session.as_str())));
    if !its_own && !its_lead {
        return Err(format!("only {name} itself, in its own session, or the agent it reports to, ends it"));
    }
    let dir = app.engine.dir();
    let file_name = me.path.rsplit('/').next().unwrap_or(&me.path).to_string();
    let kept = format!("{FINISHED_FOLDER}/{file_name}");
    let body = airband_io::files::read_text(&dir.join(&me.path)).map_err(|e| format!("its file could not be read: {e}"))?.ok_or("its file is gone")?;
    airband_io::files::make_folder(&dir.join(FINISHED_FOLDER)).map_err(|e| e.to_string())?;
    airband_io::files::write_atomic(&dir.join(&kept), body.as_bytes()).map_err(|e| format!("its file could not be set aside: {e}"))?;
    airband_io::files::remove(&dir.join(&me.path)).map_err(|e| format!("its file could not be removed: {e}"))?;
    let words = format!("{name} is done: {why}");
    {
        let mut inner = app.change();
        inner.record(Entry { id: config::random_hex(8), from: name.to_string(), kind: Some(Kind::Fyi), short: Some(words.clone()), full: format!("{words}\n\nIts file is kept in memory as {kept}; to have it run again, ask an agent to move it back to {}.", me.path), ..Entry::default() });
        inner.tell();
    }
    log(format!("engine: {words}"));
    let author = family.name.clone().unwrap_or(callsign);
    bus::tower_says(app, "agent.finished", words, Some((&author, family)));
    tick(app).await;
    sync::share_later(app);
    Ok(kept)
}

/// What changed between two versions of a file, by line: " (2 lines added, 1 removed)" for his chat line, and the
/// lines themselves (`+ ` added, `- ` removed) for when he opens it. Lines are compared as a whole, in order of the
/// new file; one that moved counts as neither.
fn changed_lines(was: &str, now: &str) -> (String, String) {
    let mut left: Vec<&str> = was.lines().collect();
    let mut added = Vec::new();
    for line in now.lines() {
        match left.iter().position(|l| *l == line) {
            Some(i) => drop(left.remove(i)),
            None => added.push(line),
        }
    }
    if added.is_empty() && left.is_empty() {
        return (" (nothing in it changed)".into(), String::new());
    }
    let count = |n: usize, what: &str| format!("{n} line{} {what}", if n == 1 { "" } else { "s" });
    let summary = match (added.len(), left.len()) {
        (a, 0) => count(a, "added"),
        (0, r) => count(r, "removed"),
        (a, r) => format!("{}, {r} removed", count(a, "added")),
    };
    let lines = added.iter().map(|l| format!("+ {l}")).chain(left.iter().map(|l| format!("- {l}"))).collect::<Vec<_>>().join("\n");
    (format!(" ({summary})"), lines)
}

/// A line in his chat, quietly: what a lead did to its team, and when there is one, what changed, for when he opens it.
fn said(app: &Arc<App>, lead: &str, words: String, more: Option<String>) {
    log(format!("engine: {words}"));
    let mut inner = app.change();
    let id = config::random_hex(8);
    let full = more.map_or_else(|| words.clone(), |more| format!("{words}\n\n{more}"));
    inner.record(Entry { id, from: lead.to_string(), kind: Some(Kind::Fyi), short: Some(words), full, ..Entry::default() });
    inner.tell();
}
