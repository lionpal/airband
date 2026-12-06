//! `GET /v1/radio/thread/{id}`: one conversation between agents on his computers, whole, for his phone. Made from
//! the tower's own records of each task, both ways, and the chat's lines for them: who asked whom, each message
//! in the order it was said, and where each task stands. A message is in it exactly when the chat has its line.
use super::*;
use airband_core::radio::{PeerParty, PeerThread, PeerTurn};

/// A message of the conversation as the tasks have it, before its line and the name of the agent here are
/// looked up.
struct Said {
    line: String,
    task: String,
    /// The agent on the other computer.
    there: PeerParty,
    /// The agent here, by id once one has it, and what it was called when it had none yet.
    here: (Option<String>, String),
    /// The agent here sent it: an asking of its own, or its answer.
    from_here: bool,
    answer: bool,
    state: TaskState,
}

/// Each message of the tasks in conversation `id`, both ways: the asking, and the answer once there is one.
fn said_in(st: &State, id: &str) -> Vec<Said> {
    let mut said = Vec::new();
    for (task, t) in st.inbound.iter().filter(|(_, t)| t.thread == id) {
        let there = PeerParty { computer: t.from.computer.clone(), agent: t.from.callsign.clone() };
        let here = (t.agent.clone(), t.note.agent.clone().unwrap_or_default());
        if let Some(reply) = &t.reply {
            said.push(Said { line: reply.message_id.clone(), task: task.clone(), there: there.clone(), here: here.clone(), from_here: true, answer: true, state: t.state });
        }
        said.push(Said { line: t.message.clone(), task: task.clone(), there, here, from_here: false, answer: false, state: t.state });
    }
    for (task, t) in st.outbound.iter().filter(|(_, t)| t.thread == id) {
        let there = PeerParty { computer: t.to.computer.clone(), agent: t.to.agent.clone() };
        let here = (Some(t.asker.clone()), String::new());
        if let Some(reply) = &t.reply_line {
            said.push(Said { line: reply.clone(), task: task.clone(), there: there.clone(), here: here.clone(), from_here: false, answer: true, state: t.state });
        }
        if let Some(line) = &t.line {
            said.push(Said { line: line.clone(), task: task.clone(), there, here, from_here: true, answer: false, state: t.state });
        }
    }
    said
}

/// The conversation `id`, or nothing when this computer has no message of it.
pub(in crate::tower) fn thread(app: &App, id: &str) -> Option<PeerThread> {
    settle_receipts(app);
    let station = config::station(&app.cfg());
    // the peers' state, then the tower's: never both held at once
    let said = app.peers.look(|st| said_in(st, id));
    if said.is_empty() {
        return None;
    }
    let inner = app.read();
    // between two agents here, a task is both one this computer asked and one it was asked: each line once
    let mut seen = HashSet::new();
    let mut turns: Vec<PeerTurn> = said
        .into_iter()
        .filter(|s| seen.insert(s.line.clone()))
        .filter_map(|s| {
            let e = inner.entry(&s.line)?;
            let (agent, was) = s.here;
            let here = PeerParty { computer: station.clone(), agent: agent.and_then(|a| here_name(&inner, &a)).unwrap_or(was) };
            let (from, to) = if s.from_here { (here, s.there) } else { (s.there, here) };
            Some(PeerTurn { id: s.line.as_str().into(), task: s.task, at: e.at, from, to, answer: s.answer, text: e.full.clone(), state: s.state.into() })
        })
        .collect();
    // in the order they were said; an answer after what it answers, even said within the same millisecond
    turns.sort_by_key(|t| (t.at, t.answer));
    Some(PeerThread { id: id.into(), turns })
}
