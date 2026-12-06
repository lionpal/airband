//! A line that stops being news keeps its notification on his phone: what he was woken with stays in his
//! notification history, whatever ended the line (heard, read on another device, a newer line, his answer, the
//! request over). The tower only stops counting it as shown, so it is never sent again in newer words.
use super::*;

/// Lines that stopped being news: each is no longer counted as shown on any phone. Runs for the tower's life.
pub(in crate::tower) async fn forget_ended(app: Arc<App>) {
    let mut changes = app.watch_changes();
    loop {
        forget_now(&app);
        if changes.changed().await.is_err() {
            return;
        }
    }
}

/// The lines that stopped being news since this was last done: none is counted as shown any more by the time this
/// returns, but one whose notification is still on its way, which is let go once that is sent (`sent`).
pub(super) fn forget_now(app: &App) {
    // looked at first: taking a hold to change wakes everyone who watches the tower, this loop too, so one is
    // taken only when there is something to take
    if app.read().ended.is_empty() {
        return;
    }
    let ended = std::mem::take(&mut app.change().ended);
    let mut shown = crate::lock::held(&app.push.shown);
    let before = shown.len();
    for id in ended {
        match shown.get_mut(&id) {
            None => {}
            Some(w) if w.sending => w.over = true,
            Some(_) => {
                shown.remove(&id);
            }
        }
    }
    if shown.len() != before {
        app.push.keep_shown(&shown);
    }
}

/// This radio has the chat on screen up to its change count: the lines it was woken for that it has now in
/// their current form are not sent to it again in newer words. Its notifications stay where they are, as they do
/// on his other phones.
pub(in crate::tower) fn read_on(app: &App, inner: &Inner, radio: &str) {
    let Some(has) = inner.calls.get(radio).map(|c| c.has) else { return };
    let mut shown = crate::lock::held(&app.push.shown);
    let read: Vec<String> = shown.iter().filter(|(id, w)| !w.over && w.radios.iter().any(|r| r == radio) && inner.log.iter().any(|e| e.id == **id && e.rev <= has)).map(|(id, _)| id.clone()).collect();
    if read.is_empty() {
        return;
    }
    for id in read {
        let Some(w) = shown.get_mut(&id) else { continue };
        w.radios.retain(|r| r != radio);
        // on no phone now: let go, once it is sent if it is on its way
        match (w.radios.is_empty(), w.sending) {
            (true, false) => {
                shown.remove(&id);
            }
            (true, true) => w.over = true,
            (false, _) => {}
        }
    }
    app.push.keep_shown(&shown);
}
