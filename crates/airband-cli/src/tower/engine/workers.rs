//! An agent that manages others (`manages = true` in its file, which the user allowed): it makes, changes and
//! retires the agents that report to it, through the tower (`set_worker`), and what it writes for them runs
//! without his card. The tower knows which agent asks, so only that one can: a file written into memory any other
//! way waits for his Allow as always. Each such change is in his chat, quietly, and can be undone by him.
//!
//! What it may not do: change its own file, take over an agent that reports to another or to nobody, or make a
//! worker that manages others. Those wait for him.
use super::*;
use airband_core::engine::{AGENTS_FOLDER, Allowed, SetWorker, WorkerSet, topic_word};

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
    if !me.manages {
        return Err(format!("{lead}'s file does not say it manages others (manages = true); the user allows that in its file"));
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
        said(app, &lead, format!("{lead} retired {name}, which reported to it."));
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
    airband_io::files::write_atomic(&file, body.as_bytes()).map_err(|e| format!("its file could not be written: {e}"))?;
    // allowed as his Allow of the lead's file says, for this version alone
    let allowed = Allowed { path: path.clone(), digest: memory::digest(&body), at: now_secs(), by: format!("{lead}, which manages its workers") };
    app.db(move |store| sync::keep_allowed(store, &allowed, false)).await;
    let verb = if existing.is_some() { "changed" } else { "made" };
    said(app, &lead, format!("{lead} {verb} {name}, which reports to it. Its file is {path} in memory."));
    bus::tower_says(app, "agent.allowed", format!("{name}: {verb} by {lead}, which manages it"), None);
    tick(app).await;
    sync::share_later(app);
    Ok(path)
}

/// A line in his chat, quietly: what a lead did to its team.
fn said(app: &Arc<App>, lead: &str, words: String) {
    log(format!("engine: {words}"));
    let mut inner = app.change();
    let id = config::random_hex(8);
    inner.record(Entry { id, from: lead.to_string(), kind: Some(Kind::Fyi), short: Some(words.clone()), full: words, ..Entry::default() });
    inner.tell();
}
