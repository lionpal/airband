//! His phone's icon badge: how many agents wait on him (`AgentState::Asking`, as the roster says it). Each
//! notification carries how many wait here (`Notice::asking`), and the phone adds that to the last count of each
//! of his other computers. When fewer wait on him, each phone that may still show more is sent the new count
//! alone (`Pushed::Count`), sealed, to its app in the background: nothing is shown for it, so the badge comes
//! down with the app closed and no notification stands in for it. The phone's system decides when the app gets
//! one of these (it holds them back when it likes), so the badge may come down late; it is right again the next
//! time a notification arrives or the app opens.
use super::*;

/// How long a drop has to last before a phone is told of it: he answers, and the agent often asks again at
/// once. A rule of this product, not a fact: shorter costs a push he did not need, longer a badge that is wrong
/// for a moment longer.
const SETTLE: Duration = Duration::from_secs(3);

/// A notification carrying this count was sent to this radio: its badge shows it now.
pub(super) fn told(app: &App, radio: &str, asking: u32) {
    crate::lock::held(&app.push.badges).insert(radio.to_string(), asking);
}

/// The radios whose badge may show more than `now` agents waiting on him, each with where it is woken. A radio
/// showing the chat sets its badge itself: it is not sent one, and its badge is taken as `now`. Every radio's
/// count is raised to `now` first: one that has not been told of more may still show more.
pub(super) fn behind(app: &App, inner: &Inner, now: u32) -> Vec<(String, Vec<PushTarget>)> {
    let targets = crate::lock::held(&app.push.targets);
    let mut badges = crate::lock::held(&app.push.badges);
    badges.retain(|radio, _| targets.contains_key(radio));
    let mut to = Vec::new();
    for (radio, t) in targets.iter() {
        let shows = badges.entry(radio.clone()).or_insert(now);
        let sets_its_own = inner.calls.get(radio).is_some_and(|c| c.presence.showing_chat());
        if *shows > now && !sets_its_own {
            to.push((radio.clone(), t.clone()));
        } else {
            *shows = now;
        }
    }
    to
}

/// Fewer agents wait on him: each phone that may show more is sent the count, once the drop has lasted
/// [`SETTLE`]. Runs for the tower's life.
pub(in crate::tower) async fn badge_drops(app: Arc<App>) {
    let mut changes = app.watch_changes();
    loop {
        if changes.changed().await.is_err() {
            return;
        }
        if !app.push.any() {
            continue;
        }
        let looked = std::time::Instant::now();
        let behind_now = {
            let inner = app.read();
            !behind(&app, &inner, asking_now(&inner)).is_empty()
        };
        if !behind_now {
            // Counting looks at every agent with the state held, and this runs at every change. On a loaded
            // computer with hundreds of agents that kept the state from everything else: the next look is no
            // sooner than ten times as long as this one took. A drop waits [`SETTLE`] before it is sent anyway.
            tokio::time::sleep((looked.elapsed() * 10).min(Duration::from_secs(2))).await;
            continue;
        }
        tokio::time::sleep(SETTLE).await;
        let (count, to) = {
            let inner = app.read();
            let count = asking_now(&inner);
            (count, behind(&app, &inner, count))
        };
        for (radio, targets) in to {
            let app = app.clone();
            tokio::task::spawn_blocking(move || send(&app, &radio, &targets, Pushed::Count { asking: count })).await.ok();
        }
    }
}
