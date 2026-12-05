//! A notification lives as long as its line is news: what takes it down, from every phone woken for it but one
//! that has the line done with already.
use super::*;

/// Lines that stopped being news: each phone woken for one is sent what takes its notification down, all but a
/// radio that has it done with already. Runs for the tower's life.
pub(in crate::tower) async fn withdraw_ended(app: Arc<App>) {
    let mut changes = app.watch_changes();
    loop {
        withdraw_now(&app).await;
        if changes.changed().await.is_err() {
            return;
        }
    }
}

/// The lines that stopped being news since this was last done: each one's notification taken down, every send
/// for it done, by the time this returns.
pub(super) async fn withdraw_now(app: &Arc<App>) {
    // looked at first: taking a hold to change wakes everyone who watches the tower, this loop too, so one is
    // taken only when there is something to take
    if app.read().ended.is_empty() {
        return;
    }
    let ended = std::mem::take(&mut app.change().ended);
    for ending in ended {
        let now = {
            let mut shown = crate::lock::held(&app.push.shown);
            let now = match shown.get_mut(&ending.id) {
                None => None,
                // its notification is still on its way: taken down once that is sent (`consider`)
                Some(w) if w.sending => {
                    w.ended = Some(ending);
                    None
                }
                Some(_) => shown.remove(&ending.id).map(|w| (w, ending)),
            };
            if now.is_some() {
                app.push.keep_shown(&shown);
            }
            now
        };
        if let Some((w, ending)) = now {
            take_down(app, w, ending).await;
        }
    }
}

/// Send what takes a line's notification down to the radios woken for it, but the one that has it done with.
pub(super) async fn take_down(app: &Arc<App>, w: Woken, ending: Ending) {
    let to: Vec<(String, Vec<PushTarget>)> = {
        let targets = crate::lock::held(&app.push.targets);
        w.radios.into_iter().filter(|r| ending.by.as_ref() != Some(r)).filter_map(|r| targets.get(&r).map(|t| (r, t.clone()))).collect()
    };
    if to.is_empty() {
        return;
    }
    // the line coming down no longer waits on him, though its agent may not have taken the answer yet
    let asking = Some(u32::try_from(app.read().asking().values().filter(|line| **line != ending.id).count()).unwrap_or(u32::MAX));
    let pushed = Pushed::Withdraw { id: ending.id, why: ending.why, asking };
    for (radio, targets) in to {
        let (app, pushed) = (app.clone(), pushed.clone());
        tokio::task::spawn_blocking(move || send(&app, &radio, &targets, pushed)).await.ok();
    }
}

/// The lines that stopped being news since the `since`-th ending did so by what he did on this radio (he
/// answered there): that radio has them done with, and is sent nothing to take them down.
pub(in crate::tower) fn done_on(inner: &mut Inner, since: usize, radio: &str) {
    inner.ended.iter_mut().skip(since).for_each(|e| e.by = Some(radio.to_string()));
}

/// This radio has the chat on screen up to its change count: the lines it was woken for that it has now in
/// their current form are done with there (its app takes their notifications down itself), and every other
/// phone woken for them has theirs taken down.
pub(in crate::tower) fn read_on(app: &App, inner: &mut Inner, radio: &str) {
    let Some(has) = inner.calls.get(radio).map(|c| c.has) else { return };
    let mut shown = crate::lock::held(&app.push.shown);
    let read: Vec<String> = shown.iter().filter(|(id, w)| w.ended.is_none() && w.radios.iter().any(|r| r == radio) && inner.log.iter().any(|e| e.id == **id && e.rev <= has)).map(|(id, _)| id.clone()).collect();
    if read.is_empty() {
        return;
    }
    for id in read {
        let Some(w) = shown.get_mut(&id) else { continue };
        w.radios.retain(|r| r != radio);
        if w.radios.is_empty() && !w.sending {
            shown.remove(&id);
        } else {
            inner.ended.push(Ending { id, why: Withdrawn::Read, by: Some(radio.to_string()) });
        }
    }
    app.push.keep_shown(&shown);
}
