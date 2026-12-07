//! His words to an agent stopped on a choice at its own keyboard ([`Session::at_keyboard`]): they wait here, in
//! its queue, where he sees them held and can take them back, and go once it has moved on. Typed into its tool
//! while the choice is on screen they would be taken as the answer, or lost; and its tool holds nothing for it
//! that the tower can see.
use super::*;

/// Keep words of his for an agent on a choice at its keyboard, to go once it has moved on ([`after_keyboard`],
/// and an event of its own that shows it). Whether it is on one, and so they were kept.
pub(in crate::tower) fn kept_at_keyboard(app: &Arc<App>, id: &str, line: &str, words: &str) -> bool {
    let mut inner = app.change();
    let Some(s) = inner.session(id).filter(|s| s.at_keyboard.is_some()) else { return false };
    s.queue.push(Queued { line: line.to_string(), words: words.to_string() });
    log(format!("{}: words held while it is on a choice at the keyboard", short_id(id)));
    true
}

/// The agent has moved on from its choice at the keyboard, as its tool's record of the call shows: what waited
/// for that goes now. One the tower runs itself takes it as its next turn when its turn ends, as anything kept
/// for it while it works does ([`flush`]).
pub(in crate::tower) fn after_keyboard(app: &Arc<App>, inner: &Inner, id: &str) {
    if inner.find(id).is_none_or(|s| s.queue.is_empty() || s.agent.deliver == Some(Deliver::Held)) {
        return;
    }
    let (app2, id) = (app.clone(), id.to_string());
    app.tasks.now("words kept while an agent was on a choice at the keyboard", async move { pass_on(&app2, &id).await });
}
