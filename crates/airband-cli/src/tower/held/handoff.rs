//! Handing an agent's work to a new session: what is done to the old one (asked for a note, stopped, put away)
//! and how the new one starts, of any tool, account and settings a launcher here holds. Which computer the
//! new one is on, and what goes between two of them, is `peers::moving::handoff`.
use super::*;
use recorded::Recorded;

/// How long an agent is waited on to be between turns, and then to write its note. A rule of this product: a
/// note is a short turn, and he is waiting to carry on.
const NOTE_WITHIN: Duration = Duration::from_secs(15 * 60);
const LOOK_EVERY: Duration = Duration::from_secs(2);
/// How long one that was stopped is waited on to be between turns.
const STOPPED_WITHIN: Duration = Duration::from_secs(30);

/// What an agent is asked before its work is handed off. It answers in its own words, which are the note.
fn note_ask(to: &str) -> String {
    format!(
        "Your work in this conversation is being handed off to a new session ({to}), and this session ends after your reply. \
         Get it ready now:\n\
         1. Stop where you are. Do not start anything new.\n\
         2. Save the work: if this folder is a git repository, commit what is worth keeping to a branch and push that branch when it has a remote; leave the rest in the working tree and say what it is.\n\
         3. Reply with a handoff note for the session that takes over, and nothing else: what is done, what is in progress and exactly where it stopped, what comes next, the branch and the files that matter, the commands to build and test, and anything it must not do or repeat.\n\
         The new session is given everything the user said to you, word for word, and your note; nothing else of this conversation. So do not restate or reinterpret what the user asked for: where the user's words matter, quote them exactly. Say what you know that the user's words do not: the state of the work."
    )
}

/// Ask the agent for its note and wait for it. None when it could not write one: it is not held, was never free,
/// its turn failed (it is out of usage), or it did not answer in time. Why is in the log.
pub(in crate::tower) async fn note_from(app: &Arc<App>, id: &str, to: &str) -> Option<String> {
    take_back(app, id).await;
    if app.read().kept_held(id).is_none() {
        log(format!("{}: handed off without a note: airband does not hold it", short_id(id)));
        return None;
    }
    let until = Instant::now() + NOTE_WITHIN;
    while !app.read().free_for_turn(id) {
        if Instant::now() >= until || app.read().find(id).is_none() {
            log(format!("{}: handed off without a note: it was never between turns", short_id(id)));
            return None;
        }
        tokio::time::sleep(LOOK_EVERY).await;
    }
    let before = app.read().last_said(id).map(|e| e.id.clone());
    if let Err(why) = tell(app, id, &note_ask(to), &[]).await {
        log(format!("{}: handed off without a note: it could not be asked ({why})", short_id(id)));
        return None;
    }
    loop {
        tokio::time::sleep(LOOK_EVERY).await;
        let answered = {
            let inner = app.read();
            let s = inner.find(id)?;
            match inner.last_said(id) {
                Some(e) if Some(&e.id) != before.as_ref() && s.waiting => Some((e.account.is_none() && e.agents_own_words()).then(|| e.full.clone())),
                _ => None,
            }
        };
        match answered {
            Some(Some(note)) if !note.trim().is_empty() => return Some(note),
            Some(_) => {
                log(format!("{}: handed off without a note: its turn failed", short_id(id)));
                return None;
            }
            None if Instant::now() >= until => {
                log(format!("{}: handed off without a note: it did not answer in time", short_id(id)));
                return None;
            }
            None => {}
        }
    }
}

/// An agent at work that is handed off without a note is stopped first, and waited on to be between turns.
/// One the tower cannot stop is left as it is.
pub(in crate::tower) async fn stopped(app: &Arc<App>, id: &str) {
    if app.read().find(id).is_none_or(|s| s.waiting) || app.read().kept_held(id).is_none() {
        return;
    }
    if let Err(why) = stop(app, id, None).await {
        log(format!("{}: handed off while at work: it could not be stopped ({why})", short_id(id)));
        return;
    }
    let until = Instant::now() + STOPPED_WITHIN;
    while Instant::now() < until && app.read().find(id).is_some_and(|s| !s.waiting) {
        tokio::time::sleep(Duration::from_millis(300)).await;
    }
}

/// The conversation with an agent, as the tower recorded it, to give a new session with its first message.
pub(in crate::tower) fn conversation(app: &App, id: &str) -> Recorded {
    Recorded::read(&app.read(), id).whole()
}

/// How much of what he said goes to the new session word for word.
const HIS_WORDS_MOST: usize = 48 * 1024;

/// What he said to an agent, each message exactly as he wrote it, oldest first: given to the session that takes
/// over beside the agent's note, which is that agent's reading of them and can lose what he asked for.
pub(in crate::tower) fn his_words(app: &App, id: &str) -> Vec<String> {
    Recorded::read(&app.read(), id).his_words(HIS_WORDS_MOST)
}

/// A new session for work handed off: where, and of what.
pub(in crate::tower) struct Fresh {
    pub(in crate::tower) cwd: String,
    pub(in crate::tower) tool: Option<String>,
    pub(in crate::tower) account: Option<String>,
    pub(in crate::tower) settings: BTreeMap<String, Option<String>>,
    /// The conversation it is given with its first message, when it has no note to start from.
    pub(in crate::tower) conversation: Option<Recorded>,
}

/// The launcher here that starts `tool` (with `account`, switched to first) and what it starts a new agent
/// with: asked before anything is done to the old session, so a handoff that cannot start is refused whole.
pub(in crate::tower) fn starts(app: &App, tool: Option<&str>, settings: &BTreeMap<String, Option<String>>) -> Result<(String, New), String> {
    let idea = launch::Idea { tool: tool.map(String::from), ..launch::Idea::default() };
    let (named, launcher) = launch::starter(app, &idea, None).map_err(|e| match e {
        launch::Unsettled::Say(_, said) => said,
        which @ launch::Unsettled::Which { .. } => which.words(),
    })?;
    if launcher.held.is_none() {
        return Err("Agents of that tool are started in a terminal here, and airband cannot hand work to one. Choose another tool.".into());
    }
    let new = defaults::for_launcher(app, &named, &launcher, settings)?;
    Ok((named, new))
}

/// Start the new session, waiting for its first message. Its id. Err is words for him, and nothing is left running.
pub(in crate::tower) async fn start_fresh(app: &Arc<App>, fresh: Fresh) -> Result<String, String> {
    let Fresh { cwd, mut tool, account, settings, conversation } = fresh;
    if let Some(account) = &account {
        tool = Some(accounts::start_as(app, tool.as_deref(), account).await?);
    }
    let (named, new) = starts(app, tool.as_deref(), &settings)?;
    let id = start_as(app, new_id(), &named, &cwd, new, "", "").await.map_err(|e| format!("The new session did not start: {}", e.said()))?;
    if let Some(conversation) = conversation {
        let mut inner = app.change();
        if let Some(s) = inner.session(&id) {
            s.recorded = Some(conversation);
        }
    }
    Ok(id)
}

/// Give the new session its first message: the note, or word that the conversation above is what it carries on.
pub(in crate::tower) async fn begin(app: &Arc<App>, id: &str, words: &str) -> Result<(), String> {
    tell(app, id, words, &[]).await
}

/// The old session, now that the new one carries its work on: ended when the tower holds it, and put away.
/// One in a terminal of his is put away and goes on running there until he closes it.
pub(in crate::tower) async fn put_away(app: &Arc<App>, id: &str) {
    stopped(app, id).await;
    if let Err(why) = archive_replaced(app, id).await {
        log(format!("{}: handed off, and could not be put away ({why})", short_id(id)));
    }
}

/// The new session that did not get as far as carrying the work on is ended: nothing is left running for it.
pub(in crate::tower) async fn let_go(app: &Arc<App>, id: &str) {
    end(app, id).await;
    let mut inner = app.change();
    inner.remove(id);
    inner.tell();
}
