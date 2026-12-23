//! The tasks between his computers that are still open, kept from one run of the tower to the next, so a restart
//! (an update, most often, which a message may itself have asked for) neither loses an answer an agent here is
//! still to give nor one an agent here is still waiting on.
//!
//! Keep the order and chat line ids of messages and replies waiting on a busy agent. Only the chat
//! stores the words. Work already handed to an agent is followed, never sent again.
use super::*;
use airband_core::peer::files::PeerFile;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The key they are kept under in the database's state table.
const KEY: &str = "peer_tasks";

#[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
pub(super) struct Kept {
    #[serde(default)]
    recent: std::collections::VecDeque<Finished>,
    #[serde(default)]
    waiting: Vec<Pending>,
    #[serde(default)]
    awaiting: BTreeMap<String, Pending>,
    #[serde(default)]
    inbound: BTreeMap<String, KeptIn>,
    #[serde(default)]
    outbound: BTreeMap<String, KeptOut>,
}

/// A finished task can still be polled. Its answer is in the chat, just
/// like the body of a queued message. Do not repeat the task to get it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(super) struct Finished {
    id: String,
    answer: Option<(a2a::Message, [u8; 32])>,
}

impl Finished {
    pub(super) fn new(id: &str, reply: Option<&a2a::Message>) -> Self {
        let answer = reply.map(|reply| {
            let mut header = reply.clone();
            header.parts.clear();
            (header, Framed::digest(&reply.words()))
        });
        Self { id: id.into(), answer }
    }
}

fn body(app: &App, line: &str, digest: [u8; 32]) -> Option<String> {
    app.store.peer_body(line).filter(|b| Framed::digest(b) == digest)
}

/// A message from another computer, without its words.
#[derive(Debug, PartialEq, Serialize, Deserialize)]
struct KeptIn {
    pair: String,
    thread: String,
    from: Teammate,
    message: String,
    agent: String,
    state: TaskState,
    note: Note,
    #[serde(default)]
    receipt: Option<String>,
    #[serde(default)]
    answer_files: Vec<PeerFile>,
}

/// A message an agent here sent, without its words.
#[derive(Debug, PartialEq, Serialize, Deserialize)]
struct KeptOut {
    #[serde(default)]
    send_now: bool,
    pair: String,
    to: peer::Address,
    #[serde(default)]
    to_id: Option<String>,
    thread: String,
    asker: String,
    line: String,
    state: TaskState,
    note: Note,
}

/// What is open now and can be carried on after a restart.
fn open_now(st: &State) -> Kept {
    let queued: HashSet<_> = st.waiting.iter().chain(st.awaiting.values()).filter_map(|p| p.task.as_ref()).collect();
    let recent: HashSet<_> = st.recent.iter().map(|r| &r.id).collect();
    let inbound = st.inbound.iter().filter_map(|(id, t)| {
        // A one-turn client belongs to this process. After a restart it cannot
        // answer. Never replay its prompt or accept another turn as its reply.
        if t.state == TaskState::Working && t.agent.as_ref().is_none_or(|agent| st.direct_turns.contains(agent) || st.answering(agent).map(|(key, _)| key) != Some(id)) { return None }
        let open = t.state == TaskState::Working || (t.state == TaskState::Submitted && (t.receipt.is_some() || queued.contains(id)));
        let agent = t.agent.clone().filter(|_| open || recent.contains(id))?;
        Some((id.clone(), KeptIn { pair: t.pair.clone(), thread: t.thread.clone(), from: t.from.clone(), message: t.message.clone(), agent, state: t.state, note: t.note.clone(), receipt: t.receipt.clone(), answer_files: t.answer_files.clone() }))
    });
    let outbound = st.outbound.iter().filter(|(_, t)| !t.state.ended()).filter_map(|(id, t)| {
        // one held for his approval never went: there is nothing on the other computer to follow
        let line = t.line.clone().filter(|_| t.note.waiting != Some(Waiting::Approval))?;
        Some((id.clone(), KeptOut { send_now: t.send_now, pair: t.pair.clone(), to: t.to.clone(), to_id: t.to_id.clone(), thread: t.thread.clone(), asker: t.asker.clone(), line, state: t.state, note: t.note.clone() }))
    });
    Kept { awaiting: st.awaiting.clone(), recent: st.recent.clone(), waiting: st.waiting.clone(), inbound: inbound.collect(), outbound: outbound.collect() }
}

/// What was open when the tower last stopped, back in the peers' state: each message an agent here has is its
/// turn's again, and each one an agent here sent is followed again. Before anything is served.
pub(in crate::tower) fn restore(app: &Arc<App>) {
    let kept: Kept = match app.store.kept_value(KEY) {
        Ok(k) => k,
        Err(e) => {
            log(format!("tasks between computers kept from before could not be read ({e}); starting without them"));
            return;
        }
    };
    let (ins, outs) = (kept.inbound.values().filter(|t| !t.state.ended()).count(), kept.outbound.len());
    let mut replies = HashMap::new();
    for finished in &kept.recent {
        if let Some((header, digest)) = &finished.answer {
            let reply = body(app, &header.message_id, *digest).map(|text| a2a::Message {
                parts: vec![a2a::Part::text(text)], ..header.clone()
            });
            replies.insert(finished.id.clone(), reply);
        }
    }
    // The chat in memory has only the most recent lines. Check the saved row
    // even for an older request, and never substitute another line's words.
    let mut missing = Vec::new();
    let mut wake_up = HashSet::new();
    let mut failures = HashMap::<String, usize>::new();
    let waiting = kept.waiting.into_iter().filter_map(|mut p| {
        // Older towers queued the tower's own failure status as if it were
        // a reply. Only this exact, unsent, bodyless status is a notice.
        if p.task.is_none() && p.sent_at.is_none() && p.words.digest.is_none()
            && p.line.starts_with("peer-") && p.words.tail == "It did not get to it (TASK_STATE_FAILED)." {
            *failures.entry(p.agent).or_default() += 1;
            return None;
        }
        if let Some(digest) = p.words.digest {
            let Some(body) = body(app, &p.line, digest) else {
                log(format!("cannot recover queued peer line {} from chat", short_id(&p.line)));
                if let Some(id) = p.task { missing.push(id); }
                return None;
            };
            p.words.body = body.into();
        }
        wake_up.insert(p.agent.clone());
        Some(p)
    }).collect();
    if !failures.is_empty() {
        let mut inner = app.change();
        for (id, count) in failures {
            if inner.find(&id).is_some() {
                let notice = format!("Peer tasks without confirmed results: {count}. Check their history before sending more work.");
                intake::enqueue(&mut inner, &id, true, notice, Some(Kind::Fyi), Vec::new(), None);
            }
        }
        inner.tell();
    }
    let follow: Vec<String> = app.peers.with(|st| {
        st.recent = kept.recent;
        for (id, mut k) in kept.inbound {
            let reply = match replies.remove(&id) {
                Some(None) => {
                    k.state = TaskState::Failed;
                    None
                }
                reply => reply.flatten(),
            };
            if k.state == TaskState::Working {
                st.turns.insert(k.agent.clone(), Turn { task: Some(id.clone()), ..Turn::of(&k.from, &k.thread) });
            }
            if matches!(k.state, TaskState::Working | TaskState::Completed) {
                files::restore_answer(st, &k.pair, &k.answer_files, reply.as_ref());
            }
            st.inbound.insert(id, Inbound { pair: k.pair, thread: k.thread, from: k.from, message: k.message, agent: Some(k.agent), state: k.state, note: k.note, reply, receipt: k.receipt, permit: None, answer_files: k.answer_files, rev: 0 });
        }
        st.waiting = waiting;
        st.awaiting = kept.awaiting;
        kept.outbound.into_iter().map(|(id, k)| {
            st.outbound.insert(id.clone(), Outbound { send_now: k.send_now, pair: k.pair, to: k.to, to_id: k.to_id, thread: k.thread, asker: k.asker, line: Some(k.line), state: k.state, note: k.note, reply: None, reply_line: None, reply_from: None, told: false, waiters: 0, back: false, answer_files: Vec::new(), files_failed: false, rev: 0 });
            id
        }).collect()
    });
    for id in missing {
        handed(app, &id, Handed::Failed("its queued chat line could not be verified".into()));
    }
    for agent in wake_up {
        wake(app, &agent);
    }
    if ins + outs > 0 {
        log(format!("carried on {ins} task{} from another computer and {outs} to one, from before the restart", if ins == 1 { "" } else { "s" }));
    }
    for id in follow {
        let app2 = app.clone();
        app.tasks.now("following a task on another computer", async move { outbound::follow(&app2, &id).await });
    }
}

/// Write what is open whenever it changes, and once more when the tower stops ([`write`]).
pub(in crate::tower) async fn keep_loop(app: Arc<App>) {
    let mut changes = app.peers.watch();
    loop {
        let tower = app.clone();
        tokio::task::spawn_blocking(move || save(&tower)).await.ok();
        if changes.changed().await.is_err() {
            return;
        }
        // a burst of changes is written once
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}

/// Write the chat first. The queue stores a digest, so a snapshot ahead of
/// its chat can make a valid message impossible to restore. Serialize with
/// the pre-dispatch save so an older snapshot cannot resurrect a delivery.
pub(super) fn save(app: &App) -> bool {
    let mut last = crate::lock::held(&app.peers.saved);
    let Ok(text) = serde_json::to_string(&app.peers.look(open_now)) else { return false };
    if last.as_deref() == Some(text.as_str()) { return true }
    if !app.saver.flush() || !app.store.keep_text(KEY, &text) { return false }
    *last = Some(text);
    true
}

pub(in crate::tower) fn write(app: &App) {
    if !save(app) { log("could not save peer tasks"); }
}

/// What a tower kept as it stopped, in the database of the tower started in its place.
#[cfg(test)]
pub(super) fn carried_for_test(from: &App, to: &App) -> String {
    write(from);
    let text = from.store.kept_text(KEY).unwrap_or_default();
    to.store.keep_text(KEY, &text);
    let lines = from.read().log.to_vec();
    to.store.put_messages(&lines);
    text
}

#[cfg(test)]
#[tokio::test]
async fn restart_sets_unreadable_tasks_aside_before_writing_new_ones() {
    let app = crate::tower::http::tests::app("damaged-peer-tasks");
    let damaged = r#"{"inbound":"unfinished""#;
    app.store.keep_text(KEY, damaged);
    restore(&app);
    write(&app);
    assert_eq!(app.store.kept_text("peer_tasks.unreadable").as_deref(), Some(damaged));
    assert_eq!(app.store.kept_value::<Kept>(KEY).unwrap(), Kept::default());
}
