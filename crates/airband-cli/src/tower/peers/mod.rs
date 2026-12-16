//! Agents on his other computers asking agents here, and agents here asking them (`airband.peer/1`).
//!
//! His phone introduced the computers (`POST /v1/radio/peer`, `http/peers.rs`); the relay link serves the
//! channel toward this one (`relay_link`, `Wanted::Peer`) and hands what it opens to `inbound`, which answers
//! A2A's methods and nothing else. `outbound` is the other way: an agent here sends (`airband send`), the tower
//! says the hop, calls the other computer, follows the task and brings the answer back. `cards` is the card on his
//! phone before an agent that is not running is started for another computer.
//!
//! The rules kept here, each from the tower's own records and never from words: the hop of what an agent sends
//! is one more than the message that started its turn (`State::turns`); each pair has its limits, both ways; a
//! thread he stopped stays stopped; an agent the tower runs that is mid-turn gets a message when its turn ends.
//! The log has ids, sizes, hops and states; never a message's words.
use super::*;
use airband_core::peer::{self, Limits, Note, Refused, Teammate, Waiting, a2a};
use a2a::TaskState;
use airband_core::radio::{PeerEnd, PeerLine};

mod cards;
pub(super) mod defaults;
pub(super) mod files;
pub(super) mod inbound;
pub(super) mod kept;
pub(super) mod moving;
pub(super) mod outbound;
mod thread;
pub(super) use outbound::{cancel, list, manage, send, sender, view};
pub(super) use thread::thread;

/// What the log calls another computer: the start of the pair's name, never the computer's.
pub(super) fn tag(pair: &str) -> String {
    format!("peer {}", short_id(pair))
}

/// A message from another computer to an agent here, under the task id this tower gave it.
pub(super) struct Inbound {
    pair: String,
    thread: String,
    from: Teammate,
    /// What it says, kept in memory for as long as it waits to be delivered, and never written down here.
    words: String,
    /// Its A2A `messageId`: the chat's line for it here, under the same id as on the asking computer.
    message: String,
    /// The agent here that has it, by id, once it is known.
    agent: Option<String>,
    state: TaskState,
    note: Note,
    reply: Option<a2a::Message>,
    /// The id a tool that says what came of it took it under.
    receipt: Option<String>,
    /// The card on his phone that asks to start an agent for it.
    permit: Option<String>,
    /// Files the agent here put with its answer (`attach_to_answer`): they go with it when its turn ends.
    answer_files: Vec<airband_core::peer::files::PeerFile>,
    /// Counts each change, so a held request knows when it moved.
    rev: u64,
}

/// A message an agent here sent to another computer, under the task id that computer gave it.
pub(super) struct Outbound {
    pair: String,
    to: peer::Address,
    /// The agent it went to, by its id on its computer, when that was known as it went.
    to_id: Option<String>,
    thread: String,
    /// The agent here that sent it.
    asker: String,
    /// The chat's line for what it sent (its A2A `messageId`, the same on the other computer). Nothing for one
    /// that never went.
    line: Option<String>,
    state: TaskState,
    note: Note,
    reply: Option<String>,
    /// The reply line's id, the same as on the other computer.
    reply_line: Option<String>,
    reply_from: Option<Teammate>,
    /// Its end was read by the agent that asked (`airband task`): it is not also delivered to it.
    told: bool,
    /// How many requests are held open on it now: one waiting when it ends is told it there.
    waiters: u32,
    /// Its end was delivered to the agent that asked.
    back: bool,
    /// The files its answer carried, kept here, and whether some of them could not be had.
    answer_files: Vec<files::Kept>,
    files_failed: bool,
    rev: u64,
}

/// What is waiting to be delivered to an agent the tower runs that is mid-turn.
pub(super) struct Pending {
    agent: String,
    words: String,
    line: String,
    /// The turn it starts: the hop of the message that started it, and its thread. A hop of 0 is a turn of the
    /// agent's own (an answer to what it sent on its own).
    turn: Turn,
    /// The inbound task it is for; nothing for a reply going back to the agent that asked.
    task: Option<String>,
    /// For a reply waiting to be delivered, the original peer and its responding session.
    reply_from: Option<(String, Teammate)>,
}

/// The turn a delivery starts: what an agent sends in it is one hop further, in the same thread.
#[derive(Clone)]
pub(super) struct Turn {
    hop: u8,
    thread: String,
}

impl Turn {
    /// The turn a message from another computer starts.
    fn of(from: &Teammate, thread: &str) -> Turn {
        Turn { hop: from.hop, thread: thread.into() }
    }
    /// The turn an answer to a message of `hop` starts in the agent that asked: the turn it asked from again, so
    /// a conversation of asking and being answered never climbs by itself, and a loop of agents passing a message
    /// on still does.
    fn back(hop: u8, thread: &str) -> Turn {
        Turn { hop: hop.saturating_sub(1), thread: thread.into() }
    }
}

#[derive(Default)]
pub(super) struct State {
    inbound: HashMap<String, Inbound>,
    outbound: HashMap<String, Outbound>,
    limits_in: HashMap<String, Limits>,
    limits_out: HashMap<String, Limits>,
    /// For each agent here whose turn a peer's message (or an answer to its own) started, that turn.
    turns: HashMap<String, Turn>,
    /// Answers to an agent's own messages its tool said it would let in later, by the tool's receipt: the agent,
    /// and the turn the answer starts once it is let in ([`settle_receipts`]). An answer has no task here to
    /// follow it, so this is how its turn is known to be the peer's.
    replies: HashMap<String, (String, Turn)>,
    /// Threads he stopped.
    stopped: HashSet<String>,
    waiting: Vec<Pending>,
    /// Offers of agents here to his other computers, by ticket ([`moving`]).
    away: HashMap<String, moving::Away>,
    rev: u64,
    /// For each other computer, the tasks there followed at once ([`peer::FOLLOWING_MOST`]).
    following: HashMap<String, Arc<tokio::sync::Semaphore>>,
    /// Files this computer offered another (or an agent here), by id ([`files`]).
    offered: HashMap<String, files::Offered>,
    /// What his answers to the cards for secret files allow, each once ([`airband_core::peer::files::Grants`]).
    grants: airband_core::peer::files::Grants,
    /// Messages held for his approval of a secret file, by the task id the agent was given ([`files::Hold`]).
    held: HashMap<String, files::Hold>,
    /// A message held for his approval went once he allowed it: the id the agent was given, and the task's own.
    aliases: HashMap<String, String>,
    /// Where each linked computer takes the pair's sealed calls straight, on his own networks, as its cards said
    /// ([`outbound::call`] tries these before the relay), by pair.
    direct: HashMap<String, outbound::Direct>,
    /// How the calls to each linked computer have gone since this tower started, by pair ([`links`]).
    links: HashMap<String, airband_core::radio::PeerLink>,
}

impl State {
    fn next_rev(&mut self) -> u64 {
        self.rev += 1;
        self.rev
    }
    /// The hop a message this agent sends now has.
    pub(super) fn hop_for(&self, agent: &str) -> u8 {
        peer::hop_after(self.turns.get(agent).map(|t| t.hop).filter(|h| *h > 0))
    }
    /// The thread what this agent sends now goes in, when it names none: that of the message that started its
    /// turn, so a back-and-forth is one thread, and one thread's limit holds a loop.
    pub(super) fn thread_for(&self, agent: &str) -> Option<String> {
        self.turns.get(agent).map(|t| t.thread.clone())
    }
    /// The tasks on the computer of this pair that may be followed at once.
    pub(super) fn following(&mut self, pair: &str) -> Arc<tokio::sync::Semaphore> {
        self.following.entry(pair.to_string()).or_insert_with(|| Arc::new(tokio::sync::Semaphore::new(peer::FOLLOWING_MOST))).clone()
    }
}

/// The peers' state and its changes. Held only for short sections, never while the tower's own state is held.
pub(super) struct Peers {
    state: Mutex<State>,
    changed: tokio::sync::watch::Sender<u64>,
}

impl Default for Peers {
    fn default() -> Peers {
        Peers { state: Mutex::default(), changed: tokio::sync::watch::channel(0).0 }
    }
}

impl Peers {
    /// Change the state; whoever waits on a task is woken.
    fn with<R>(&self, f: impl FnOnce(&mut State) -> R) -> R {
        let r = f(&mut crate::lock::held(&self.state));
        self.changed.send_modify(|n| *n += 1);
        r
    }
    /// A subscriber checks receipts every time it wakes. An unchanged receipt must not wake it again.
    fn change_if(&self, f: impl FnOnce(&mut State) -> bool) {
        let changed = f(&mut crate::lock::held(&self.state));
        if changed {
            self.changed.send_modify(|n| *n += 1);
        }
    }
    fn look<R>(&self, f: impl FnOnce(&State) -> R) -> R {
        f(&crate::lock::held(&self.state))
    }
    fn watch(&self) -> tokio::sync::watch::Receiver<u64> {
        self.changed.subscribe()
    }
}

/// A task's A2A shape.
fn task_of(id: &str, thread: &str, state: TaskState, reply: Option<a2a::Message>, note: &Note) -> a2a::Task {
    a2a::Task { id: id.into(), context_id: Some(thread.into()), status: a2a::TaskStatus { state, message: reply, timestamp: None }, history: Vec::new(), metadata: None }.with(peer::TEAMMATE, note)
}

/// What an agent here is called on this computer, for a teammate's line.
fn here_name(inner: &Inner, agent: &str) -> Option<String> {
    inner.find(agent).map(|s| s.callsign.text())
}

/// A quiet line in the chat for a message between computers: under its A2A id, in the team it is about, read by
/// nobody aloud and waking nobody, and carrying its conversation, so his phone opens all of it from there.
/// One that carried files also has who sent what to whom, and the pictures among them to show.
fn line_with(inner: &mut access::Changing<'_>, id: &str, team: Option<TeamId>, words: &str, mut peer: PeerLine, transfer: Option<airband_core::peer::files::PeerTransfer>, pictures: Vec<airband_core::radio::Picture>) {
    if inner.entry(id).is_some() {
        return;
    }
    // each end that is an agent here, in the badge and team colour it is drawn in now: what his phone shows for
    // it once it has ended and no computer has it
    for end in [peer.writer.as_mut(), peer.reader.as_mut()].into_iter().flatten().filter(|e| e.here) {
        if let Some(s) = end.id.as_ref().and_then(|a| inner.find(a.as_str())) {
            (end.badge, end.colour) = (Some(inner.called(s).badge), inner.colour_of(&s.team));
        }
    }
    // who it is from and to, in words, for what is said of it rather than drawn
    let from = match (&peer.writer, &peer.reader) {
        (Some(writer), Some(reader)) => PeerLine::said(writer, reader),
        _ => String::new(),
    };
    // Narrate summarized agent-to-agent exchanges once (from the writer's computer, so cross-computer messages
    // are not read twice on the same phone). Push notifications still ignore Kind::Fyi; call mode reads them aloud
    // once shortened.
    let aloud = if peer.writer.as_ref().is_some_and(|w| w.here) { Aloud::Waiting } else { Aloud::No };
    inner.record(Entry { id: id.into(), from, team, kind: Some(Kind::Fyi), full: words.into(), peer: Some(peer), transfer, pictures, aloud, ..Entry::default() });
    inner.tell();
}

/// What a line of a conversation carries: the conversation, the agent here it is about, and who wrote it to whom.
fn peer_line(thread: &str, agent: Option<&str>, own_answer: bool, writer: PeerEnd, reader: PeerEnd) -> PeerLine {
    PeerLine { thread: thread.into(), agent: agent.map(Into::into), own_answer, wrote: false, writer: Some(writer), reader: Some(reader) }
}

pub(in crate::tower) fn family(inner: &Inner, agent: &str) -> peer::Family {
    peer::Family {
        name: inner.defined_as.get(agent).cloned(),
        parent: inner.named_parent(agent).map(String::from),
        worker: inner.is_worker(agent),
    }
}

/// A harness parent lives on the same computer. Named agents can run on different
/// ones: both the named relationship and the station holding the other agent matter.
pub(in crate::tower) fn remote_allowed(app: &App, local: &peer::Family, station: &str, other: Option<&peer::Family>) -> bool {
    if !local.worker && !other.is_some_and(|f| f.worker) {
        return true;
    }
    let Some(other) = other else { return false };
    let Some(name) = &other.name else { return false };
    let is_parent = local.parent.as_ref() == Some(name);
    let is_child = local.name.as_ref().is_some_and(|me| other.parent.as_ref() == Some(me));
    (is_parent || is_child) && app.engine.held_elsewhere(name, station, if is_parent { None } else { local.name.as_deref() })
}

/// An agent here, as one end of a line: this computer, what the agent is called, and its id once there is one.
fn here_end(station: &str, name: &str, agent: Option<&str>) -> PeerEnd {
    PeerEnd { computer: station.into(), agent: name.into(), id: agent.map(Into::into), here: true, ..PeerEnd::default() }
}

/// An agent on the other computer, as one end of a line: that computer's name, what the agent is called there,
/// and its id there when this computer was told it.
fn there_end(computer: &str, name: &str, agent: Option<&str>) -> PeerEnd {
    PeerEnd { computer: computer.into(), agent: name.into(), id: agent.map(Into::into), here: false, ..PeerEnd::default() }
}

/// How a delivery to an agent here went.
enum Handed {
    Has,
    /// Its tool took it under this id and will say what came of it.
    Saying(String),
    /// It is mid-turn: it gets it when the turn ends.
    Queued,
    /// It could not be given it, and why, in words the computer that sent it is answered with.
    Failed(String),
}

/// Get a teammate's words, or a reply, to an agent here. One the tower runs that is mid-turn gets them when its
/// turn ends. The hop is written down before they go, since what they start can send at once.
async fn hand(app: &Arc<App>, p: Pending) -> Handed {
    let (how, busy) = match app.read().find(&p.agent) {
        // Between the end of a turn and the flush of the user's queue the agent already
        // looks idle. Do not put a peer message into the holder ahead of that queue.
        Some(s) => (s.agent.deliver.clone(), s.agent.deliver == Some(Deliver::Held) && (!s.waiting || !s.queue.is_empty())),
        None => (None, false),
    };
    // nor while a message from another computer (or an answer to its own) has started a turn not yet over: the
    // turn is one at a time, so what it sends in it has that turn's hop, and its answer is that message's
    let busy = busy || app.peers.look(|st| st.turns.contains_key(&p.agent));
    let Some(how) = how else { return Handed::Failed("the agent it was for is no longer on this computer".into()) };
    if busy {
        log(format!("agent {}: a message from another computer waits for its turn to end", short_id(&p.agent)));
        app.peers.with(|st| st.waiting.push(p));
        return Handed::Queued;
    }
    // the task is the agent's from before its words go: one quick enough to answer before delivery returns has
    // its answer taken as the task's
    app.peers.with(|st| {
        st.turns.insert(p.agent.clone(), p.turn.clone());
        if let Some(t) = p.task.as_ref().and_then(|id| st.inbound.get_mut(id)).filter(|t| t.state == TaskState::Submitted) {
            t.state = TaskState::Working;
        }
    });
    let got = deliver::deliver(app, &how, &p.agent, &p.words, std::slice::from_ref(&p.line)).await;
    match got {
        Ok(Took::Has) => {
            log(format!("agent {}: delivered a message from another computer ({} characters, hop {})", short_id(&p.agent), p.words.chars().count(), p.turn.hop));
            Handed::Has
        }
        // its tool says later whether it lets it in: the turn is the peer's only once it has
        Ok(Took::Saying(receipt)) => {
            app.peers.with(|st| {
                st.turns.remove(&p.agent);
                // an answer to its own message: its turn is the peer's once the tool lets it in
                if p.task.is_none() {
                    st.replies.insert(receipt.clone(), (p.agent.clone(), p.turn.clone()));
                }
            });
            app.change().stands(&receipt, &format!("peer {receipt}"));
            Handed::Saying(receipt)
        }
        Err(e) => {
            app.peers.with(|st| st.turns.remove(&p.agent));
            log(format!("agent {}: a message from another computer could not be delivered: {}", short_id(&p.agent), airband_core::prose::clip(&e, 120)));
            Handed::Failed(airband_core::prose::clip(&e, 80))
        }
    }
}

/// An inbound task's delivery went this way.
fn handed(app: &App, task: &str, how: Handed) {
    app.peers.with(|st| {
        let rev = st.next_rev();
        let Some(t) = st.inbound.get_mut(task) else { return };
        t.rev = rev;
        match how {
            Handed::Has => {
                // an agent quick enough may have answered before this is written down: an ended task stays ended
                if t.state == TaskState::Submitted {
                    t.state = TaskState::Working;
                }
                t.note.waiting = None;
                t.words.clear();
            }
            Handed::Saying(receipt) => {
                // its tool lets it in later, or not: until then it is not the agent's
                if t.state == TaskState::Working {
                    t.state = TaskState::Submitted;
                }
                t.receipt = Some(receipt);
                t.words.clear();
            }
            Handed::Queued => t.note.waiting = Some(Waiting::Queued),
            // why goes back as its answer: a computer of any version shows an answer's words
            Handed::Failed(why) => {
                t.state = TaskState::Failed;
                t.note.waiting = None;
                let words = format!("Not delivered: {}.", why.trim_end_matches('.'));
                t.reply = Some(a2a::Message { message_id: airband_core::encode::uuid_v4(), context_id: Some(t.thread.clone()), task_id: Some(task.to_string()), role: a2a::Role::Agent, parts: vec![a2a::Part::text(words)], metadata: None, extensions: Vec::new(), reference_task_ids: Vec::new() });
            }
        }
    });
}

/// What each tool that took a message under an id has said of it since: held at his keyboard, let in, turned
/// away. Read from the tower's own records of those ids, never from words.
fn settle_receipts(app: &App) {
    settle_replies(app);
    let open: Vec<(String, String, String)> = app.peers.look(|st| st.inbound.iter().filter(|(_, t)| t.state == TaskState::Submitted).filter_map(|(id, t)| Some((id.clone(), t.receipt.clone()?, t.message.clone()))).collect());
    if open.is_empty() {
        return;
    }
    let read: Vec<(String, Option<TaskState>, Option<Waiting>)> = {
        let inner = app.read();
        open.into_iter()
            .map(|(id, receipt, line)| match inner.handing(&receipt) {
                Some(true) => (id, None, Some(Waiting::AtKeyboard)),
                Some(false) => (id, None, None),
                None => {
                    let away = inner.settled(&receipt).is_some_and(|s| s.is_err()) || inner.entry(&line).is_some_and(|e| e.held == Some(Held::TurnedAway));
                    (id, Some(if away { TaskState::Rejected } else { TaskState::Working }), None)
                }
            })
            .collect()
    };
    app.peers.change_if(|st| {
        let mut changed = false;
        for (id, state, waiting) in read {
            let Some(t) = st.inbound.get(&id) else { continue };
            if t.state != TaskState::Submitted || (state.is_none() && t.note.waiting == waiting) {
                continue;
            }
            let rev = st.next_rev();
            let Some(t) = st.inbound.get_mut(&id) else { continue };
            changed = true;
            t.rev = rev;
            t.note.waiting = waiting;
            match state {
                Some(TaskState::Rejected) => {
                    t.state = TaskState::Rejected;
                    t.note.refused = Some(Refused::TurnedAway);
                }
                Some(state) => {
                    t.state = state;
                    // let in: the turn it starts is the peer's
                    if let Some(agent) = t.agent.clone() {
                        let turn = Turn::of(&t.from, &t.thread);
                        st.turns.insert(agent, turn);
                    }
                }
                None => {}
            }
        }
        changed
    });
}

/// How an agent's turn ended, as its event said.
pub(super) enum TurnEnd {
    Said(String),
    Stopped { failed: bool },
}

/// An agent here ended a turn. What it said after it took a teammate's message is that message's answer; its
/// turn is no longer a peer's; and what waited for the turn to end goes to it.
pub(super) fn turn_ended(app: &Arc<App>, agent: &str, end: TurnEnd) {
    settle_receipts(app);
    let cfg = app.cfg();
    let station = config::station(&cfg);
    let current = app.peers.look(|st| st.inbound.iter().filter(|(_, t)| t.agent.as_deref() == Some(agent) && t.state == TaskState::Working).max_by_key(|(_, t)| t.rev).map(|(id, t)| (id.clone(), t.pair.clone(), t.from.clone())));
    let local = family(&app.read(), agent);
    let permitted = current.as_ref().is_some_and(|(_, pair, from)| {
        if pair == outbound::HERE {
            return app.read().may_message(&from.agent, agent);
        }
        cfg.peers.iter().find(|p| p.pair() == *pair).is_some_and(|p| remote_allowed(app, &local, &p.name, from.family.as_ref()))
    });
    let name = here_name(&app.read(), agent).unwrap_or_default();
    let answered = app.peers.with(|st| {
        st.turns.remove(agent);
        let rev = st.next_rev();
        let (id, _, _) = current.as_ref()?;
        let t = st.inbound.get_mut(id).filter(|t| t.state == TaskState::Working)?;
        t.rev = rev;
        if !permitted {
            t.state = TaskState::Rejected;
            t.note.refused = Some(Refused::NoSuchAgent { names: Vec::new() });
            return Some((id.clone(), t.state, None, t.from.clone(), t.thread.clone(), std::mem::take(&mut t.answer_files)));
        }
        let (state, words) = match &end {
            TurnEnd::Said(text) => (TaskState::Completed, Some(text.clone())),
            TurnEnd::Stopped { failed: true } => (TaskState::Failed, None),
            TurnEnd::Stopped { failed: false } => (TaskState::Completed, None),
        };
        t.state = state;
        // the files it put with its answer go with it, even when it said nothing more
        let files = std::mem::take(&mut t.answer_files);
        let words = words.or_else(|| (!files.is_empty() && state == TaskState::Completed).then(String::new));
        t.reply = words.map(|w| {
            let source = Teammate { computer: station.clone(), agent: agent.into(), callsign: name.clone(), hop: t.from.hop, to: Some(t.from.callsign.clone()), start: false, start_as: None, to_id: Some(t.from.agent.clone()), family: Some(local.clone()) };
            let reply = a2a::Message { message_id: airband_core::encode::uuid_v4(), context_id: Some(t.thread.clone()), task_id: Some(id.clone()), role: a2a::Role::Agent, parts: vec![a2a::Part::text(w)], metadata: None, extensions: Vec::new(), reference_task_ids: Vec::new() }.with(peer::TEAMMATE, &source);
            if files.is_empty() { reply } else { reply.with(airband_core::peer::files::FILES, &airband_core::peer::files::Attached { files: files.clone() }) }
        });
        Some((id.clone(), state, t.reply.clone(), t.from.clone(), t.thread.clone(), files))
    });
    if let Some((id, state, reply, from, thread, files)) = answered {
        log(format!("{}: task {} {state:?}{}{}", short_id(agent), short_id(&id), reply.as_ref().map(|r| format!(", answered in {} characters", r.words().chars().count())).unwrap_or_default(), files::count(&files)));
        if !permitted {
            files::take_back(app, &files);
        }
        if let Some(reply) = reply {
            let mut inner = app.change();
            let (name, team) = (here_name(&inner, agent).unwrap_or_default(), inner.find(agent).map(|s| s.team.clone()));
            let (writer, reader) = (here_end(&station, &name, Some(agent)), there_end(&from.computer, &from.callsign, Some(&from.agent)));
            let transfer = files::transfer(&writer, &reader, &files, true);
            line_with(&mut inner, &reply.message_id, team, &reply.words(), peer_line(&thread, Some(agent), true, writer, reader), transfer, Vec::new());
        }
    }
    // Intake calls us before it flushes the user's next turn. Leave the peers in order
    // until that turn ends, even when this one was interrupted by Send now.
    if app.read().find(agent).is_some_and(|s| s.agent.deliver == Some(Deliver::Held) && !s.queue.is_empty()) {
        return;
    }
    let next = app.peers.with(|st| st.waiting.iter().position(|p| p.agent == agent).map(|at| st.waiting.remove(at)));
    if let Some(p) = next {
        let app = app.clone();
        app.clone().tasks.now("a message from another computer that waited for a turn to end", async move {
            let task = p.task.clone();
            if let Some(id) = &task {
                let sender = app.peers.look(|st| st.inbound.get(id).map(|t| (t.pair.clone(), t.from.clone())));
                let Some((pair, from)) = sender else { return };
                if !inbound::allowed(&app, &pair, &from, Some(&p.agent)).await {
                    app.peers.with(|st| {
                        let rev = st.next_rev();
                        if let Some(t) = st.inbound.get_mut(id) {
                            t.state = TaskState::Rejected;
                            t.note.refused = Some(Refused::NoSuchAgent { names: Vec::new() });
                            t.note.waiting = None;
                            t.words.clear();
                            t.rev = rev;
                        }
                    });
                    return;
                }
            }
            if task.is_none() {
                let permitted = match &p.reply_from {
                    Some((pair, from)) => inbound::allowed(&app, pair, from, Some(&p.agent)).await,
                    None => !app.read().is_worker(&p.agent),
                };
                if !permitted { return; }
            }
            let how = hand(&app, p).await;
            if let Some(task) = task {
                handed(&app, &task, how);
            }
        });
    }
}

/// Messages between his computers are off here (as they are until he turns them on): nothing waits to be
/// delivered, a task from another computer is let go, and each agent here waiting on another computer's answer
/// is told it is off. Looked at on every look at the settings; nothing to do once all is let go.
pub(super) fn turned_off(app: &Arc<App>) {
    let open = app.peers.look(|st| !st.waiting.is_empty() || !st.turns.is_empty() || st.inbound.values().any(|t| !t.state.ended()) || st.outbound.values().any(|t| !t.state.ended()));
    if !open {
        return;
    }
    let (dropped, asked) = app.peers.with(|st| {
        let dropped = st.waiting.len() + st.inbound.values().filter(|t| !t.state.ended()).count();
        st.waiting.clear();
        st.turns.clear();
        st.replies.clear();
        let rev = st.next_rev();
        for t in st.inbound.values_mut().filter(|t| !t.state.ended()) {
            t.state = TaskState::Canceled;
            t.note.waiting = None;
            t.words.clear();
            t.rev = rev;
        }
        let asked: Vec<String> = st.outbound.iter_mut().filter(|(_, t)| !t.state.ended()).map(|(id, t)| {
            t.state = TaskState::Rejected;
            t.note.refused = Some(Refused::Off);
            t.note.waiting = None;
            t.rev = rev;
            id.clone()
        }).collect();
        (dropped, asked)
    });
    if dropped == 0 && asked.is_empty() {
        return;
    }
    log(format!("messages between his computers are off: {dropped} from another computer let go, {} agents told", asked.len()));
    let permits: Vec<String> = app.peers.look(|st| st.inbound.values().filter_map(|t| t.permit.clone()).collect());
    {
        let mut inner = app.change();
        for p in permits {
            if inner.permits.get(&p).is_some_and(|p| p.decided.is_none()) {
                inner.close_permit(&p, permit::Ended::Gone);
            }
        }
    }
    for id in asked {
        let app2 = app.clone();
        app.tasks.now("telling an agent messages between computers are off", async move { outbound::finish(&app2, &id).await });
    }
}

/// Keep airband's MCP server in each of his coding tools' own settings (by `adapters::mcp_servers`, the one way
/// they are written), so their agents can send him files, and while messages between computers are on, ask agents
/// there: the server itself lists those tools only while they are on (`mcp.rs`), so his switch needs nothing
/// written. Done once as the tower starts, and tried again while a file could not be written. Only the installed
/// tower writes them ([`crate::install::as_installed`]): a build or a scratch copy run as a tower would otherwise
/// point his coding tools at itself. A build for the test suites writes them as it runs, in its throwaway home.
pub(in crate::tower) fn tell_tools(_app: &App, told: &mut ToolsTold) {
    if told.done.is_some() {
        return;
    }
    let exe = if cfg!(feature = "stand-ins") { std::env::current_exe().ok() } else { crate::install::as_installed() };
    tell_tools_as(told, exe);
}

/// [`tell_tools`], with `exe` the installed tower's program, or None when this is not it.
pub(in crate::tower) fn tell_tools_as(told: &mut ToolsTold, exe: Option<std::path::PathBuf>) {
    let on = true;
    if told.done == Some(on) {
        return;
    }
    let Some(exe) = exe else {
        log("airband runs from a copy that is not the installed one, so it leaves the coding tools' settings as they are");
        told.done = Some(on);
        return;
    };
    let mut set = crate::adapters::mcp_servers::set_all(on, &exe);
    if let Err(why) = crate::adapters::set_terminal_plugins(&[], on) {
        set.failed = true;
        set.said.push(format!("The terminal integration could not be set up: {why}"));
    }
    // what it said is logged once, however often a file that cannot be written is tried again
    if set.said != told.said {
        for line in &set.said {
            log(line);
        }
    }
    // a file a tool was writing at that moment is tried again on the next look
    if !set.failed {
        told.done = Some(on);
    }
    told.said = set.said;
}

/// What [`tell_tools`] last did: whether it was done, and what it said.
#[derive(Default)]
pub(in crate::tower) struct ToolsTold {
    done: Option<bool>,
    said: Vec<String>,
}

/// A task still being worked on takes the answer. At hop zero the agent got an answer to its own
/// request instead: it may now have a result for the user. A nested exchange stays between agents.
pub(super) fn answering(app: &App, agent: &str) -> Option<PeerTurn> {
    settle_receipts(app);
    app.peers.look(|st| {
        if st.inbound.values().any(|t| t.agent.as_deref() == Some(agent) && t.state == TaskState::Working) {
            return Some(PeerTurn::Between);
        }
        st.turns.get(agent).map(|turn| if turn.hop == 0 { PeerTurn::AfterReply } else { PeerTurn::Between })
    })
}

/// The answers to agents' own messages whose tools have said by now whether they let them in: one let in starts
/// that agent's turn as the peer's; one turned away starts nothing.
fn settle_replies(app: &App) {
    let open: Vec<String> = app.peers.look(|st| st.replies.keys().cloned().collect());
    if open.is_empty() {
        return;
    }
    let settled: Vec<(String, bool)> = {
        let inner = app.read();
        open.into_iter().filter(|r| inner.handing(r).is_none()).map(|r| {
            let away = inner.settled(&r).is_some_and(|s| s.is_err());
            (r, !away)
        }).collect()
    };
    app.peers.change_if(|st| {
        let mut changed = false;
        for (receipt, let_in) in settled {
            let Some((agent, turn)) = st.replies.remove(&receipt) else { continue };
            changed = true;
            if let_in {
                st.turns.insert(agent, turn);
            }
        }
        changed
    });
}

/// His radio's own words started a turn of this agent's: that turn is not a peer's.
pub(super) fn his_turn(app: &App, agent: &str) {
    app.peers.with(|st| st.turns.remove(agent));
}

/// How this tower's calls to each computer linked to it go, for the feed: one for each, called or not yet.
pub(in crate::tower) fn links(app: &App) -> Vec<airband_core::radio::PeerLink> {
    let cfg = app.cfg();
    if !cfg.peers_on {
        return Vec::new();
    }
    app.peers.look(|st| {
        cfg.peers
            .iter()
            .map(|p| {
                let known = st.links.get(&p.pair()).cloned();
                airband_core::radio::PeerLink { computer: p.name.clone(), ..known.unwrap_or_else(|| outbound::link_unknown(&p.name)) }
            })
            .collect()
    })
}

/// What `/v1/status` says of the peers: each linked computer, and the tasks both ways.
#[derive(Serialize, Deserialize)]
pub(crate) struct StatusPeer {
    pub(crate) name: String,
    pub(crate) pair: String,
    /// How the channel toward this computer is served.
    pub(crate) link: Option<status::Link>,
    /// How this tower's calls to it have gone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) calls: Option<airband_core::radio::PeerLink>,
}

#[derive(Serialize, Deserialize)]
pub(crate) struct StatusTask {
    pub(crate) id: String,
    /// Asked of an agent here by another computer, or asked by an agent here.
    pub(crate) inbound: bool,
    pub(crate) pair: String,
    pub(crate) thread: String,
    pub(crate) state: TaskState,
    pub(crate) note: Note,
    /// The agent here it is for, or that asked, by id.
    pub(crate) agent: Option<String>,
    /// The chat's line for the message, and for its answer.
    pub(crate) line: Option<String>,
    pub(crate) reply_line: Option<String>,
    /// The agent that asked was told the answer by delivery (not by reading it).
    #[serde(default)]
    pub(crate) delivered_back: bool,
}

pub(super) fn status(app: &App, links: &HashMap<String, status::Link>) -> (Vec<StatusPeer>, Vec<StatusTask>) {
    settle_receipts(app);
    let cfg = app.cfg();
    let calls = app.peers.look(|st| st.links.clone());
    let peers = cfg.peers.iter().map(|p| StatusPeer { name: p.name.clone(), pair: p.pair(), link: relay_link::Wanted::Peer(p.clone()).channel().filter(|_| cfg.peers_on).and_then(|c| links.get(&c).copied()), calls: calls.get(&p.pair()).cloned() }).collect();
    let tasks = app.peers.look(|st| {
        let mut all: Vec<StatusTask> = st.inbound.iter().map(|(id, t)| StatusTask { id: id.clone(), inbound: true, pair: t.pair.clone(), thread: t.thread.clone(), state: t.state, note: t.note.clone(), agent: t.agent.clone(), line: Some(t.message.clone()), reply_line: t.reply.as_ref().map(|r| r.message_id.clone()), delivered_back: false }).collect();
        all.extend(st.outbound.iter().map(|(id, t)| StatusTask { id: id.clone(), inbound: false, pair: t.pair.clone(), thread: t.thread.clone(), state: t.state, note: t.note.clone(), agent: Some(t.asker.clone()), line: None, reply_line: t.reply_line.clone(), delivered_back: t.back }));
        all.sort_by(|a, b| a.id.cmp(&b.id));
        all
    });
    (peers, tasks)
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_files;
#[cfg(test)]
mod tests_kept;
#[cfg(test)]
mod tests_reach;
