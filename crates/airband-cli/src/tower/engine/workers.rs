//! An agent that manages others (`manages = true` in its file, which the user allowed, or one that already has an
//! agent reporting to it, which he allowed too): it makes, changes and retires the agents that report to it, through the tower (`set_worker`), and what it writes for them runs
//! without his card. The tower knows which agent asks, so only that one can: a file written into memory any other
//! way waits for his Allow as always. Each such change is in his chat, quietly, and can be undone by him.
//!
//! What it may not do: change its own file, take over an agent that reports to another or to nobody, or make a
//! worker that manages others. Those wait for him.
use super::*;
use airband_core::engine::{AGENTS_FOLDER, Allowed, FINISHED_FOLDER, SetWorker, WorkerSet, topic_word};

pub(in crate::tower) async fn set(app: &Arc<App>, ask: SetWorker) -> WorkerSet {
    match set_or_why(app, ask).await {
        Ok(path) => WorkerSet::Done { path },
        Err(why) => WorkerSet::Refused { why },
    }
}

async fn set_or_why(app: &Arc<App>, ask: SetWorker) -> Result<String, String> {
    if !app.cfg().engine_on {
        return Err(OFF.into());
    }
    tick(app).await;
    // which agent in memory asks: the one whose session this is
    let from = from_of(app, ask.from.as_ref()).await?;
    let lead = from.split_once('/').map(|(_, name)| name.to_string()).ok_or("only an agent defined in memory can manage others")?;
    let listed = app.engine.with(|k| k.listed.clone());
    let me = listed.iter().find(|a| a.name == lead).ok_or_else(|| format!("{lead} is not an agent defined in memory"))?;
    // a lead: its file says so, or an agent he allowed already reports to it
    if !me.manages && !listed.iter().any(|a| a.reports_to.as_deref() == Some(lead.as_str())) {
        return Err(format!("no agent reports to {lead}, and its file does not say it manages others (manages = true); the user allows that in its file"));
    }
    let name = ask.name.trim().to_string();
    if name.is_empty() || name == lead {
        return Err("a worker has a name of its own, not its lead's".into());
    }
    // the file it changes is its worker's: where that one is, or a new one named for it
    let existing = listed.iter().find(|a| a.name == name);
    if let Some(a) = existing
        && a.reports_to.as_deref() != Some(lead.as_str())
    {
        return Err(format!("{name} does not report to {lead}; only the user changes it"));
    }
    let path = existing.map_or_else(|| format!("{AGENTS_FOLDER}/{}.md", topic_word(&name)), |a| a.path.clone());
    let file = app.engine.dir().join(&path);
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
    if head.manages {
        return Err("a worker cannot manage others; only the user allows that".into());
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
    bus::tower_says(app, "agent.allowed", format!("{name}: {verb} by {lead}, which manages it"), None);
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
    if !app.cfg().engine_on {
        return Err(OFF.into());
    }
    let why = ask.why.trim().to_string();
    if why.is_empty() {
        return Err("say why it is done, in a few words the user will read".into());
    }
    tick(app).await;
    let from = ask.from.as_ref().ok_or("only the agent itself, or its lead, ends it")?;
    let session = {
        let inner = app.read();
        peers::sender(&inner, from).map(|(id, _, _)| id).ok_or("airband does not know this session as one of its agents")?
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
    bus::tower_says(app, "agent.finished", words, None);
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
