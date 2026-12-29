//! The approved definition each local session runs. A fresh session has a role too, even though the
//! next run starts a different session. Stopping a schedule or losing its lead never lifts that role.
use super::*;
use airband_core::engine::AgentHead;
use crate::tower::state::Reporting;
use rusqlite::params;

pub(super) fn lead(head: &AgentHead) -> Option<String> {
    head.reports_to.as_deref().map(str::trim).filter(|lead| !lead.is_empty()).map(String::from)
}

fn apply(inner: &mut Inner, agent: String, name: String, lead: Option<String>, charter_id: String) {
    match lead {
        Some(lead) => { inner.reporting.insert(agent.clone(), Reporting { worker: name.clone(), lead }); }
        None => { inner.reporting.remove(&agent); }
    }
    inner.defined_id.insert(agent.clone(), charter_id);
    inner.defined_as.insert(agent.clone(), name);
    if inner.find(&agent).is_some() {
        inner.restore_put_away(&agent);
    }
}

/// Save before the holder starts or a named session is sent a prompt. A failed write starts no work.
pub(in crate::tower) async fn attach(app: &Arc<App>, agent: &str, path: &str, body: &str, head: &AgentHead, dispatching: bool) -> Result<(), String> {
    let mut attached = app.engine.ownership.lock().await;
    let version = (path.to_string(), memory::digest(body));
    if attached.get(agent) == Some(&version) {
        return Ok(());
    }
    let name = head.name.trim().to_string();
    let lead = lead(head);
    // Several independently approved root schedules may deliberately share one terminal. The
    // scheduled turn picks its current definition; merely listing those roots must not rotate it,
    // UNLESS the previously attached charter file was removed from memory.
    if !dispatching && lead.is_none() {
        let inner = app.read();
        let still_exists = attached
            .get(agent)
            .is_some_and(|(current, _)| current != path && app.engine.dir().join(current).exists());
        if inner.defined_as.get(agent).is_some_and(|current| current != &name)
            && !inner.reporting.contains_key(agent)
            && still_exists
        {
            return Ok(());
        }
    }
    let agent = agent.to_owned();
    let row = (agent.clone(), name.clone(), lead.clone(), version.0.clone(), version.1.clone());
    let written = app.db(move |store| store.conn().execute(
        "insert into engine_sessions(agent,path,name,lead)
         select ?1,?4,?2,?3 from allowed_body b join allowed a using(path,digest)
         where b.path=?4 and b.digest=?5 and a.refused=0
         on conflict(agent) do update set path=excluded.path,name=excluded.name,lead=excluded.lead
         where engine_sessions.path=excluded.path or (engine_sessions.lead is null and excluded.lead is null)",
        params![row.0,row.1,row.2,row.3,row.4])).await.map_err(|e| e.to_string())?;
    if written != 1 {
        return Err("This session belongs to another agent or its approved definition changed.".into());
    }
    attached.insert(agent.clone(), version);
    let charter_id = airband_core::engine::charter_id(path, body);
    let mut inner = app.change();
    apply(&mut inner, agent, name, lead, charter_id);
    inner.tell();
    Ok(())
}

/// The charter and the session’s role come from the same approved version, including while
/// an edit waits for a decision. A schedule from a superseded approval cannot start a new turn.
pub(in crate::tower) async fn prepare(app: &Arc<App>, s: &airband_core::schedule::Schedule, agent: &str) -> Result<Option<(String, String)>, String> {
    let Some(path) = s.agent_file.clone() else { return Ok(None) };
    let at = s.allowed_at;
    let file = path.clone();
    let body = app.db(move |store| store.conn().query_row(
        "select b.body from allowed_body b join allowed a using(path,digest) where b.path=?1 and a.at=?2 and a.refused=0",
        rusqlite::params![file, at], |r| r.get::<_, String>(0))).await.map_err(|_| "Its approved definition changed before the run.".to_string())?;
    let (head, charter) = agents::read(&body)?;
    // Approvals can share a second. Check the prompt against the same approved
    // body as the charter now that a cron's id survives edits to its words.
    let stale_cron = matches!(s.when, airband_core::schedule::When::Cron { .. })
        && !head.when.iter().enumerate().any(|(i, t)| t.cron.is_some()
            && agents::trigger_id(&path, i, t) == s.id && t.prompt.as_deref().unwrap_or_default() == s.prompt);
    if head.name.trim() != s.callsign || head.paused || stale_cron {
        return Err("Its approved definition changed before the run.".into());
    }
    attach(app, agent, &path, &body, &head, true).await?;
    let digest = memory::digest(&charter);
    Ok(Some((charter, digest)))
}

/// Restore before the tower serves a single caller. Earlier towers saved a binding for named and
/// kept sessions, and a run for fresh ones. Backfill only associations the approved file can identify.
pub(in crate::tower) fn restore(store: &Store, inner: &mut Inner) -> Result<(), String> {
    let mut db = store.conn();
    let tx = db.transaction().map_err(|e| e.to_string())?;
    restore_tx(&tx, inner).and_then(|()| tx.commit()).map_err(|e| e.to_string())
}

fn restore_tx(tx: &rusqlite::Transaction<'_>, inner: &mut Inner) -> rusqlite::Result<()> {
    // That the sessions from before were filled in once is the engine's own mark, not one of the kept tables in
    // `state` (each of which is read whole, and set aside when it does not read): a tower that kept it there moves
    // it over.
    if tx.execute("delete from state where key='engine_sessions_backfilled'", [])? > 0 {
        tx.execute("insert or ignore into engine_done(step) values ('sessions backfilled')", [])?;
    }
    let backfilled: bool = tx.query_row("select exists(select 1 from engine_done where step='sessions backfilled')", [], |r| r.get(0))?;
    if !backfilled {
        let mut query = tx.prepare("select b.path,b.body,a.at,(select min(v.at) from allowed v where v.path=b.path and v.refused=0)
            from allowed_body b join allowed a using(path,digest) where a.refused=0 order by b.path")?;
        let rows = query.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?, r.get::<_, i64>(3)?)))?;
        let mut definitions = Vec::new();
        for row in rows {
            let (path, body, at, first) = row?;
            if let Ok((head, _)) = agents::read(&body) { definitions.push((path, head, at, first)); }
        }
        // An old session claimed by both a worker and a root remains under the worker's restriction.
        definitions.sort_by_key(|(_, head, _, _)| lead(head).is_none());
        for (path, head, at, first) in definitions {
            let name = head.name.trim();
            let lead = lead(&head);
            let key = agents::bound_key(name, head.session.as_deref());
            tx.execute("insert or ignore into engine_sessions(agent,path,name,lead) select agent,?4,?1,?2 from bound where name=?3", params![name, lead, key, path])?;
            for (i, trigger) in agents::triggers_of(&head).iter().enumerate() {
                // A retained trigger identifies its older runs across charter edits. Apply the
                // current worker restriction; a newer root approval cannot release an older worker.
                let since = if lead.is_some() { first } else { at };
                let id = agents::original_id(&path, i, trigger);
                tx.execute("insert or ignore into engine_sessions(agent,path,name,lead)
                    select json_extract(doc,'$.agent'),?5,?1,?2 from runs where schedule=?3 and at>=?4
                    and case when json_valid(doc) then json_type(doc,'$.agent') end='text'",
                    params![name, lead, id, since, path])?;
            }
        }
        tx.execute("insert into engine_done(step) values ('sessions backfilled')", [])?;
    }
    keep_cron_history(tx)?;
    let mut rows = tx.prepare("select e.agent,e.name,e.lead,e.path,b.body from engine_sessions e left join allowed_body b on b.path=e.path")?;
    for row in rows.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, Option<String>>(2)?, r.get::<_, String>(3)?, r.get::<_, Option<String>>(4)?)))? {
        let (agent, name, lead, path, body) = row?;
        let cid = airband_core::engine::charter_id(&path, body.as_deref().unwrap_or_default());
        apply(inner, agent, name, lead, cid);
    }
    Ok(())
}

/// Older towers included the prompt in a cron's id. Keep the last tick and its
/// runs together when changing ids, before the scheduler loads either table.
fn keep_cron_history(tx: &rusqlite::Transaction<'_>) -> rusqlite::Result<()> {
    if tx.execute("insert or ignore into engine_done(step) values ('cron prompt ids')", [])? == 0 {
        return Ok(());
    }
    let mut query = tx.prepare("select path,body from allowed_body")?;
    for row in query.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))? {
        let (path, body) = row?;
        let Ok((head, _)) = agents::read(&body) else { continue };
        for (i, t) in head.when.iter().enumerate().filter(|(_, t)| t.cron.is_some() && t.prompt.is_some()) {
            let old = agents::original_id(&path, i, t);
            let new = agents::trigger_id(&path, i, t);
            if tx.execute("update or ignore schedules set id=?2,doc=json_set(doc,'$.id',?2) where id=?1 and json_valid(doc)", params![old,new])? == 1 {
                tx.execute("update runs set schedule=?2,doc=json_set(doc,'$.schedule',?2) where schedule=?1 and json_valid(doc)", params![old,new])?;
            }
        }
    }
    Ok(())
}
