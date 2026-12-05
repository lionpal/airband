//! His phone's icon badge: how many agents wait on him (`AgentState::Asking`, as the roster says it). Each
//! notification carries how many wait here (`Notice::asking`, on a withdrawal too), and the phone adds that to
//! the last count of each of his other computers. When fewer wait on him and nothing else was sent to say so,
//! each phone that may still show more is sent a withdrawal of the line that stopped asking, carrying the new
//! count: the quiet push that already takes a notification down, so the badge goes down with the app closed.
use super::*;

/// How long a drop has to last before a phone is told of it: he answers, and the agent often asks again at
/// once, or the line he answered is being taken down with the count on it. A rule of this product, not a fact:
/// shorter costs a push he did not need, longer a badge that is wrong for a moment longer.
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

/// Why the line stopped asking, as a withdrawal says it: its agent has gone, he let the question go, or (every
/// other way) he spoke to it or it went back to work.
fn why_over(inner: &Inner, agent: &str, line: &str) -> Withdrawn {
    use airband_core::radio::NotRead;
    let reason = if inner.find(agent).is_none() {
        NotRead::AgentGone
    } else if inner.log.iter().any(|e| e.id == line && e.held == Some(Held::Dismissed)) {
        NotRead::Dismissed
    } else {
        NotRead::Answered
    };
    Withdrawn::NotRead { reason }
}

/// Fewer agents wait on him: each phone that may show more is told, once the drop has lasted [`SETTLE`]. Runs
/// for the tower's life.
pub(in crate::tower) async fn badge_drops(app: Arc<App>) {
    let mut changes = app.watch_changes();
    let mut before = app.read().asking();
    // the agents that stopped asking since phones were last told, each with the line it asked in
    let mut over: Vec<(String, String)> = Vec::new();
    loop {
        if changes.changed().await.is_err() {
            return;
        }
        if !app.push.any() {
            before = app.read().asking();
            over.clear();
            continue;
        }
        let behind_now = {
            let inner = app.read();
            let now = inner.asking();
            over.extend(before.iter().filter(|(agent, line)| now.get(*agent) != Some(line)).map(|(a, l)| (a.clone(), l.clone())));
            over.retain(|(a, l)| now.get(a) != Some(l));
            before = now;
            !behind(&app, &inner, asking_now(&inner)).is_empty()
        };
        if !behind_now {
            continue;
        }
        tokio::time::sleep(SETTLE).await;
        let (pushed, to) = {
            let inner = app.read();
            let now = inner.asking();
            over.extend(before.iter().filter(|(agent, line)| now.get(*agent) != Some(line)).map(|(a, l)| (a.clone(), l.clone())));
            over.retain(|(a, l)| now.get(a) != Some(l));
            before = now;
            let count = asking_now(&inner);
            let to = behind(&app, &inner, count);
            // the line that stopped asking last: what a phone shows for it, if anything, goes too
            let Some((agent, line)) = over.last().cloned() else { continue };
            (Pushed::Withdraw { why: why_over(&inner, &agent, &line), id: line, asking: Some(count) }, to)
        };
        if to.is_empty() {
            continue;
        }
        over.clear();
        for (radio, targets) in to {
            let (app, pushed) = (app.clone(), pushed.clone());
            tokio::task::spawn_blocking(move || send(&app, &radio, &targets, pushed)).await.ok();
        }
    }
}
