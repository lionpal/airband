//! The tools' own records of the calls the requests still open are for: a request settled at its tool is taken
//! back, or its line closed, however the hook that asked ended.
use super::*;

/// The tools' records of the calls the requests still open are for: looked at by one job, every
/// [`super::tasks::every::PERMISSION_RECORDS`] ([`look_at_records`]).
#[derive(Default)]
pub(in crate::tower) struct Watching(pub(super) Mutex<Vec<Watched>>);

/// One tool's record of the call a request is for: the request's id, its line, and how to look at it.
pub(in crate::tower) struct Watched {
    request: String,
    line: String,
    watch: crate::adapters::Watch,
}

/// Where a request stands, for watching its tool's record of the call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Open {
    /// It is on his phone.
    pub(super) on_phone: bool,
    /// There is still anything to watch its tool's record for: it is on his phone, or it moved to the keyboard
    /// and is open there.
    pub(super) watched: bool,
}

/// Watch the tool's record of the call request `id` (its line `entry`) is for, until the request is over. Settled
/// at the tool while it is on his phone, it is taken back saying how; settled after it moved to the keyboard
/// (his time to answer from the phone ran out first), its line says how it ended there. Answered from the phone,
/// or replaced, or closed any other way, there is nothing more to watch.
pub(super) fn watch_settled(app: Arc<App>, id: String, entry: String, watch: crate::adapters::Watch) {
    crate::lock::held(&app.watching.0).push(Watched { request: id, line: entry, watch });
}

/// Where the request `request` (its line `line`) stands ([`Open`]).
pub(super) fn still_open(app: &App, request: &str, line: &str) -> Open {
    let inner = app.read();
    let on_phone = inner.permits.get(request).is_some_and(|p| p.decided.is_none());
    // a question of the agent's has no request for leave in its line: its agent being on it at its keyboard says
    let at_keyboard = || inner.sessions.iter().any(|s| s.at_keyboard.as_deref() == Some(line)) || inner.log.iter().any(|e| e.id == line && e.leave.as_ref().is_some_and(|r| r.ended == Some(RequestEnded::AtKeyboard)));
    Open { on_phone, watched: on_phone || at_keyboard() }
}

/// One look at the record of every request still open: each settled at its tool is taken back or closed, each
/// over is no longer watched. Waits on the disk: run by a job of its own.
pub(in crate::tower) fn look_at_records(app: &Arc<App>) {
    use crate::adapters::Settled;
    let watching = std::mem::take(&mut *crate::lock::held(&app.watching.0));
    let mut still = Vec::new();
    for mut w in watching {
        if !still_open(app, &w.request, &w.line).watched {
            continue;
        }
        let Some(how) = (w.watch)() else {
            still.push(w);
            continue;
        };
        let (id, entry) = (w.request, w.line);
        let (why, ended) = match how {
            Settled::There => (airband_core::agent::LeaveWithdrawn::SettledThere, RequestEnded::SettledThere),
            Settled::RefusedByTool => (airband_core::agent::LeaveWithdrawn::RefusedByTool, RequestEnded::RefusedByTool),
        };
        match still_open(app, &id, &entry) {
            Open { on_phone: true, .. } => withdraw(app, &id, why),
            Open { on_phone: false, watched: true } => {
                let mut inner = app.change();
                log(format!("{}: settled at its tool after it moved to the keyboard: {}", short_id(&id), if how == Settled::RefusedByTool { "its tool refused it" } else { "at the keyboard" }));
                inner.close_line(&entry, ended);
                // its agent has moved on from it: what he said to it meanwhile goes now
                let agent = inner.sessions.iter().find(|s| s.at_keyboard.as_deref() == Some(entry.as_str())).map(|s| s.agent.id.clone());
                if let Some(agent) = agent.filter(|a| inner.off_keyboard(a)) {
                    super::super::held::after_keyboard(app, &inner, &agent);
                }
                inner.tell();
            }
            Open { on_phone: false, watched: false } => {}
        }
    }
    // the ones put to him while these were looked at are kept with them
    crate::lock::held(&app.watching.0).extend(still);
}
