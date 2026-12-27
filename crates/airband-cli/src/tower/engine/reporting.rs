//! What an agent says that is not for him.
//!
//! An agent in memory that reports to another (`reports_to`): what it would tell him goes to the one it reports
//! to instead, which decides what reaches him. Its lines stay in his chat, quietly: they wake no phone and are not
//! read out on a call. Something it needs him for runs its lead at once (`needs.<lead>`); its other reports go
//! with the lead's next run (`reports.<lead>`), each with the paths of the files it sent, so the lead can send them
//! on; its chatter goes nowhere.
//!
//! Any agent, in a turn a run of the engine started: what it ends with is the record of a run it did on its own
//! (`run.done` has it), kept in his chat quietly. It reaches him when it needs him, or when it sends him words on
//! purpose (`send_to_user`).
//!
//! What stays his: a request for leave to do something on his computer (only he can give it), a notice that it
//! needs him at its keyboard, and anything it says in a turn he started by writing to it himself.
use super::*;
use crate::tower::state::Reporting;

/// How many line ids each set of them keeps: the newest, by far more than are ever waiting on an answer.
const REMEMBERED: usize = 2000;

/// Remember a line in one of these sets, forgetting all once it is far larger than any is waiting on.
pub(in crate::tower) fn remember(set: &mut HashSet<String>, id: &str) {
    if set.len() >= REMEMBERED {
        set.clear();
    }
    set.insert(id.to_string());
}

/// The last thing said to the agent of this line before it: his words, a run's, or another agent's.
fn asked_by<'a>(inner: &'a Inner, e: &Entry, agent: &str) -> Option<&'a Entry> {
    inner.log.iter().rev().filter(|l| l.at <= e.at && l.id != e.id).find(|l| l.to_agents.iter().any(|a| a == agent))
}

/// A line that only he can be told: his own, a request for leave, a notice that it needs him at its keyboard.
fn always_his(e: &Entry) -> bool {
    e.his || e.leave.is_some() || e.notice
}

/// Whether this line, of an agent that reports to another, goes to that one rather than to him: who it reports
/// to, when it does.
pub(in crate::tower) fn quiet(inner: &Inner, e: &Entry) -> Option<Reporting> {
    if always_his(e) {
        return None;
    }
    let agent = e.agent.as_deref()?;
    let reporting = inner.effective_reporting(agent)?;
    // the last thing said to it before this: when it was his, this is its answer to him
    let asked_by_him = asked_by(inner, e, agent).is_some_and(|l| l.his);
    (!asked_by_him).then_some(reporting)
}

/// Whether this line ends a turn a run of the engine started, and is not something it sent him on purpose: the
/// record of a run, not words to him.
pub(in crate::tower) fn on_its_own(inner: &Inner, e: &Entry) -> bool {
    if always_his(e) || inner.meant.contains(&e.id) {
        return false;
    }
    let Some(agent) = e.agent.as_deref() else { return false };
    asked_by(inner, e, agent).is_some_and(|l| inner.run_lines.contains(&l.id))
}

/// Whether a line just recorded is one that goes to a lead: then it is not for his ears.
pub(in crate::tower) fn not_aloud(inner: &Inner, e: &Entry) -> bool {
    quiet(inner, e).is_some()
}

/// A line, once it has been read for what it is: one of an agent that reports to another is passed to that one
/// as it deserves, and one that is the record of a run kept quiet unless it needs him. Each is decided once. True
/// when nothing of it is for him: no notification.
pub(in crate::tower) fn divert(app: &Arc<App>, inner: &mut Inner, id: &str) -> bool {
    let Some(at) = inner.log.iter().position(|e| e.id == id) else { return false };
    let e = &inner.log[at];
    let reporting = quiet(inner, e);
    let record = reporting.is_none() && on_its_own(inner, e) && e.kind != Some(Kind::NeedsYou);
    if reporting.is_none() && !record {
        return false;
    }
    // not yet read for what it is: it is decided once it has been
    let (Some(kind), Some(_)) = (e.kind, e.short.as_ref()) else { return true };
    if record && kind == Kind::NeedsYou {
        return false;
    }
    if !inner.pushed.insert(id) {
        return true;
    }
    let e = &mut inner.log[at];
    if e.aloud.unheard() {
        e.aloud = Aloud::dropped(crate::tower::aloud::Dropped::Routine);
    }
    let Some(reporting) = reporting else {
        log(format!("line {id}: the record of a run its agent did on its own; no notification"));
        return true;
    };
    let urgent = match kind {
        Kind::NeedsYou => true,
        Kind::Report | Kind::Stalled | Kind::Unjudged => false,
        Kind::Fyi => return true,
    };
    let mut text = format!("{}: {}", reporting.worker, e.full.trim());
    let files = attachments(e);
    if !files.is_empty() {
        text.push_str(&format!("\nIt sent these files with it (send them on with send_to_user when the user needs them): {}", files.join(", ")));
    }
    if reporting.lead.is_empty() {
        log(format!("line {id} of {} kept quiet (no lead configured)", reporting.worker));
        return true;
    }
    log(format!("line {id} of {} goes to {}, not to him", reporting.worker, reporting.lead));
    crate::tower::org::deliver_diverted(app, &reporting.lead, &reporting.worker, urgent, text, reporting.family());
    true
}

/// Where this computer keeps the pictures and files a line carries, as paths another agent here can send on.
fn attachments(e: &Entry) -> Vec<String> {
    let own = config::dir();
    let pictures = e.pictures.iter().map(|p| own.join("pictures").join(format!("{}.jpg", p.id))).filter(|p| p.is_file());
    let files = e.files.iter().filter_map(|f| f.id.as_ref()).filter_map(|id| {
        let dir = own.join("attachments").join(id);
        airband_io::files::entries(&dir).ok()?.into_iter().find(|p| p.is_file() && !p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with('.')))
    });
    pictures.chain(files).map(|p| p.display().to_string()).collect()
}
