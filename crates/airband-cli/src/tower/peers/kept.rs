//! The tasks between his computers that are still open, kept from one run of the tower to the next, so a restart
//! (an update, most often, which a message may itself have asked for) neither loses an answer an agent here is
//! still to give nor one an agent here is still waiting on.
//!
//! Kept: a message from another computer that its agent here already has (it is answered when that agent's turn
//! ends, after the restart as before it), and a message an agent here sent that has not been answered (it is
//! followed again). Never kept: anyone's words. A message from another computer still waiting to be given to its
//! agent is not kept, since its words would be needed; the computer that sent it is told the task is gone.
use super::*;
use airband_core::peer::files::PeerFile;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The key they are kept under in the database's state table.
const KEY: &str = "peer_tasks";

#[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
pub(super) struct Kept {
    #[serde(default)]
    inbound: BTreeMap<String, KeptIn>,
    #[serde(default)]
    outbound: BTreeMap<String, KeptOut>,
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
    let inbound = st.inbound.iter().filter_map(|(id, t)| {
        // its agent has it, or its tool took it under a receipt: nothing more of its words is needed
        let had = t.state == TaskState::Working || (t.state == TaskState::Submitted && t.receipt.is_some());
        let agent = t.agent.clone().filter(|_| had)?;
        Some((id.clone(), KeptIn { pair: t.pair.clone(), thread: t.thread.clone(), from: t.from.clone(), message: t.message.clone(), agent, state: t.state, note: t.note.clone(), receipt: t.receipt.clone(), answer_files: t.answer_files.clone() }))
    });
    let outbound = st.outbound.iter().filter(|(_, t)| !t.state.ended()).filter_map(|(id, t)| {
        // one held for his approval never went: there is nothing on the other computer to follow
        let line = t.line.clone().filter(|_| t.note.waiting != Some(Waiting::Approval))?;
        Some((id.clone(), KeptOut { pair: t.pair.clone(), to: t.to.clone(), to_id: t.to_id.clone(), thread: t.thread.clone(), asker: t.asker.clone(), line, state: t.state, note: t.note.clone() }))
    });
    Kept { inbound: inbound.collect(), outbound: outbound.collect() }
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
    let (ins, outs) = (kept.inbound.len(), kept.outbound.len());
    let follow: Vec<String> = app.peers.with(|st| {
        for (id, k) in kept.inbound {
            if k.state == TaskState::Working {
                st.turns.insert(k.agent.clone(), Turn::of(&k.from, &k.thread));
            }
            st.inbound.insert(id, Inbound { pair: k.pair, thread: k.thread, from: k.from, words: String::new(), message: k.message, agent: Some(k.agent), state: k.state, note: k.note, reply: None, receipt: k.receipt, permit: None, answer_files: k.answer_files, rev: 0 });
        }
        kept.outbound.into_iter().map(|(id, k)| {
            st.outbound.insert(id.clone(), Outbound { pair: k.pair, to: k.to, to_id: k.to_id, thread: k.thread, asker: k.asker, line: Some(k.line), state: k.state, note: k.note, reply: None, reply_line: None, reply_from: None, told: false, waiters: 0, back: false, answer_files: Vec::new(), files_failed: false, rev: 0 });
            id
        }).collect()
    });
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
    let mut last = None;
    loop {
        write_if_changed(&app, &mut last);
        if changes.changed().await.is_err() {
            return;
        }
        // a burst of changes is written once
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}

fn write_if_changed(app: &App, last: &mut Option<String>) {
    let text = serde_json::to_string(&app.peers.look(open_now)).unwrap_or_default();
    if last.as_deref() != Some(text.as_str()) {
        app.store.keep_text(KEY, &text);
        *last = Some(text);
    }
}

/// What is open, written as the tower stops.
pub(in crate::tower) fn write(app: &App) {
    write_if_changed(app, &mut None);
}

/// What a tower kept as it stopped, in the database of the tower started in its place.
#[cfg(test)]
pub(super) fn carried_for_test(from: &App, to: &App) -> String {
    write(from);
    let text = from.store.kept_text(KEY).unwrap_or_default();
    to.store.keep_text(KEY, &text);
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
