//! Each radio's place in a call, the steps of one (the next line, heard, not heard, ready for more), and what
//! came of what he said from it.
use super::*;

/// Words he said that the tower could not place, with their files, held until he says who they are for.
#[derive(Clone, PartialEq)]
pub(super) struct Asked {
    /// The question asked him back ("Who is that for?"); only an answer to it takes these words.
    pub(super) question: airband_core::ids::QuestionId,
    pub(super) words: String,
    pub(super) files: String,
    /// The agents his words were read as for, by id, when that was several he did not call on together: "all
    /// of them" in his answer means these. Empty when he was asked because nobody could tell.
    pub(super) group: Vec<airband_core::ids::AgentId>,
    /// The agents offered to him in the question, in the exact order they were spoken ("first", "second", ...).
    pub(super) offered: Vec<airband_core::ids::AgentId>,
}

/// His words and his files' names are never in a Debug form: their lengths only.
impl std::fmt::Debug for Asked {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Asked").field("question", &self.question).field("words", &crate::unshown(&self.words)).field("files", &crate::unshown(&self.files)).field("group", &self.group).finish()
    }
}

/// An idea for a new agent held until he says which project it is for.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Unplaced {
    /// The question asked him back ("Which project?").
    pub(super) question: airband_core::ids::QuestionId,
    pub(super) idea: Idea,
}

/// An idea for a new agent held until he says which of several ways of starting one should start it.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Unstarted {
    /// The question asked him back, and its words ("Which should start it on …?").
    pub(super) question: airband_core::ids::QuestionId,
    pub(super) asked: String,
    pub(super) place: Place,
    pub(super) idea: Idea,
    /// Each launcher he was offered, with the name he was offered it by.
    pub(super) among: Vec<(LauncherId, String)>,
}

/// One radio's place in a call. Each radio has its own, so a phone and a desktop app on a call at the same time
/// do not take each other's transmissions or answer each other's questions.
#[derive(Default)]
pub(super) struct Call {
    /// The transmission the next `GET next` from this radio will take.
    pub(super) outbox: Option<Transmission>,
    pub(super) ready: bool,
    pub(super) epoch: u64,
    /// He said "stand by".
    pub(super) held: bool,
    /// The agent that last spoke on this radio or was last addressed from it.
    pub(super) focus: Option<String>,
    /// Whether it is there.
    pub(super) presence: Presence,
    /// What it took to read out and has not answered for yet (heard, not heard, or ready for the next). If the
    /// answer that carried it was lost on the way, it is given the same thing again.
    pub(super) handed: Option<Transmission>,
    /// When this radio last did anything at all: a radio that only reads the feed and types never polls.
    pub(super) seen: Option<Instant>,
    /// Words he said that the tower could not place, with their files, each held under the id of the question
    /// it asked him back ("Who is that for?"). Only an utterance that answers that id takes them; a later
    /// question never puts an earlier one out.
    asked: Vec<Asked>,
    /// The "Who is that for?" questions settled lately, by id, with what became of their words: a later answer
    /// to one (from a notification, after he answered in the app) sends nothing, and says why.
    settled_asked: std::collections::VecDeque<(airband_core::ids::QuestionId, airband_core::radio::Stale)>,
    /// Ideas for a new agent whose project the tower could not work out, each held under the id of the
    /// question it asked him back ("Which project?").
    unplaced: Vec<Unplaced>,
    /// Ideas for a new agent with no place to start in at all, each held under the id of the question it asked
    /// him back ("What should I call the new project?").
    unnamed: Vec<Unplaced>,
    /// Ideas for a new agent several launchers could start, each held under the id of the question it asked
    /// him back ("Which should start it?").
    unstarted: Vec<Unstarted>,
    /// Ideas for a new agent with no task yet, each held under the id of the question it asked him back
    /// ("What should it do?").
    untasked: Vec<Unplaced>,
    /// How far this radio has the chat on screen: the highest change count it has asked for what follows of,
    /// while it was showing the chat. A line changed after this is one he may not have seen.
    pub(super) has: u64,
    /// When he last joined (turned listening on), in milliseconds since 1970. A call starts from there: he is
    /// not read what was asked before it.
    pub(super) began: u64,
    /// It was handed something and no sound came out of it: nothing more is handed to it before this moment,
    /// so a voice that is not answering does not run the whole queue past him in silence.
    pub(super) quiet_until: Option<Instant>,
}
/// Whether a radio is there: what it last said of itself (the radio protocol's `Presence`, which every request
/// of its carries), and when. The tower infers nothing from which requests it makes. Every rule that turns on
/// "is he there" reads this, by the one clock [`THERE`]: who can be handed something to read out, whether there
/// is anyone to ask for leave, whether a notification is needed, whether it is worth asking the harnesses what
/// their agents are doing.
#[derive(Default)]
pub(super) struct Presence {
    said: airband_core::radio::Presence,
    /// When it last said so. A radio that stops (the app is closed, the connection is gone) says nothing more,
    /// and what it last said stops counting.
    at: Option<Instant>,
}
impl Presence {
    /// It has been heard from lately: there is a radio to put a question to.
    pub(super) fn there(&self) -> bool {
        self.at.is_some_and(|t| t.elapsed() < THERE)
    }
    /// It is on a call: reading aloud is on.
    pub(super) fn on_call(&self) -> bool {
        self.there() && self.said.on_call
    }
    /// The chat is in front of him on it.
    pub(super) fn showing_chat(&self) -> bool {
        self.there() && self.said.showing_chat
    }
    /// The radio says where it stands. True when that puts it on a call it was not on.
    pub(super) fn says(&mut self, said: airband_core::radio::Presence) -> bool {
        let was = self.on_call();
        (self.said, self.at) = (said, Some(Instant::now()));
        !was && self.on_call()
    }
}
/// How many questions put back to him one radio holds answers open for. Past that the oldest is let go.
const OPEN_QUESTIONS: usize = 8;
/// How many settled "Who is that for?" questions one radio remembers, to say why a late answer sends nothing.
const SETTLED_QUESTIONS: usize = 64;

impl Call {
    /// Hold words he said under the question asked about them.
    pub(super) fn ask(&mut self, asked: Asked) {
        self.asked.push(asked);
        let extra = self.asked.len().saturating_sub(OPEN_QUESTIONS);
        self.asked.drain(..extra);
    }
    /// The words held for "Who is that for?" when these words answer that question, by its id. Read, not
    /// taken: they stay until what he said is settled ([`Call::resolve_asked`]).
    pub(super) fn asked_for(&self, answers: Option<&str>) -> Option<Asked> {
        self.asked.iter().find(|a| answers == Some(a.question.as_str())).cloned()
    }
    /// The question is settled, and its words went (`Stale::Sent`) or were let go: what it held is let go, and
    /// what became of it is remembered for a later answer to it.
    pub(super) fn resolve_asked(&mut self, question: &airband_core::ids::QuestionId, became: airband_core::radio::Stale) {
        let before = self.asked.len();
        self.asked.retain(|a| a.question != *question);
        if self.asked.len() < before {
            self.settled_asked.push_back((question.clone(), became));
            while self.settled_asked.len() > SETTLED_QUESTIONS {
                self.settled_asked.pop_front();
            }
        }
    }
    /// Why an answer to this question finds no words held under it: what became of them when it was settled, or
    /// not held, when this radio has no record of it. Nothing while it still holds them, or holds an idea under
    /// it (an answer to "Which project?", "What should it do?" or "Which should start it?").
    pub(super) fn stale(&self, question: &airband_core::ids::QuestionId) -> Option<airband_core::radio::Stale> {
        let held = self.asked.iter().any(|a| a.question == *question)
            || self.unplaced.iter().chain(&self.unnamed).chain(&self.untasked).any(|u| u.question == *question)
            || self.unstarted.iter().any(|u| u.question == *question);
        if held {
            return None;
        }
        Some(self.settled_asked.iter().rev().find(|(q, _)| q == question).map_or(airband_core::radio::Stale::NotHeld, |(_, became)| *became))
    }
    /// Hold an idea under the question asked about where it goes.
    pub(super) fn hold_unplaced(&mut self, unplaced: Unplaced) {
        self.unplaced.push(unplaced);
        let extra = self.unplaced.len().saturating_sub(OPEN_QUESTIONS);
        self.unplaced.drain(..extra);
    }
    /// The idea held for "Which project?" when these words answer that question, by its id. Read, not taken.
    pub(super) fn unplaced_for(&self, answers: Option<&str>) -> Option<Unplaced> {
        self.unplaced.iter().find(|u| answers == Some(u.question.as_str())).cloned()
    }
    /// The question is settled: the idea is let go.
    pub(super) fn resolve_unplaced(&mut self, question: &airband_core::ids::QuestionId) {
        self.unplaced.retain(|u| u.question != *question);
    }
    /// Hold an idea under the question asked about what its new project is called.
    pub(super) fn hold_unnamed(&mut self, unnamed: Unplaced) {
        self.unnamed.push(unnamed);
        let extra = self.unnamed.len().saturating_sub(OPEN_QUESTIONS);
        self.unnamed.drain(..extra);
    }
    /// The idea held for "What should I call the new project?" when these words answer it, by its id. Read,
    /// not taken.
    pub(super) fn unnamed_for(&self, answers: Option<&str>) -> Option<Unplaced> {
        self.unnamed.iter().find(|u| answers == Some(u.question.as_str())).cloned()
    }
    /// The question is settled: the idea is let go.
    pub(super) fn resolve_unnamed(&mut self, question: &airband_core::ids::QuestionId) {
        self.unnamed.retain(|u| u.question != *question);
    }
    /// Hold an idea under the question asked about which launcher starts it.
    pub(super) fn hold_unstarted(&mut self, unstarted: Unstarted) {
        self.unstarted.push(unstarted);
        let extra = self.unstarted.len().saturating_sub(OPEN_QUESTIONS);
        self.unstarted.drain(..extra);
    }
    /// The idea held for "Which should start it?" when these words answer that question, by its id. Read, not taken.
    pub(super) fn unstarted_for(&self, answers: Option<&str>) -> Option<Unstarted> {
        self.unstarted.iter().find(|u| answers == Some(u.question.as_str())).cloned()
    }
    /// The question is settled: the idea is let go.
    pub(super) fn resolve_unstarted(&mut self, question: &airband_core::ids::QuestionId) {
        self.unstarted.retain(|u| u.question != *question);
    }
    /// Hold an idea under the question asked about what the new agent should do.
    pub(super) fn hold_untasked(&mut self, untasked: Unplaced) {
        self.untasked.push(untasked);
        let extra = self.untasked.len().saturating_sub(OPEN_QUESTIONS);
        self.untasked.drain(..extra);
    }
    /// The idea held for "What should it do?" when these words answer that question, by its id. Read, not taken.
    pub(super) fn untasked_for(&self, answers: Option<&str>) -> Option<Unplaced> {
        self.untasked.iter().find(|u| answers == Some(u.question.as_str())).cloned()
    }
    /// The question is settled: the idea is let go.
    pub(super) fn resolve_untasked(&mut self, question: &airband_core::ids::QuestionId) {
        self.untasked.retain(|u| u.question != *question);
    }
    /// Every launch follow-up question this radio still holds open, by its id.
    pub(super) fn launch_question_ids(&self) -> impl Iterator<Item = &str> {
        self.unplaced
            .iter()
            .chain(&self.unnamed)
            .chain(&self.untasked)
            .map(|u| u.question.as_str())
            .chain(self.unstarted.iter().map(|u| u.question.as_str()))
    }
    /// Drop any held launch follow-up question with this id (e.g. when dismissed from the chat).
    pub(super) fn clear_launch_question(&mut self, id: &str) {
        self.unplaced.retain(|u| u.question.as_str() != id);
        self.unnamed.retain(|u| u.question.as_str() != id);
        self.untasked.retain(|u| u.question.as_str() != id);
        self.unstarted.retain(|u| u.question.as_str() != id);
    }
    pub(super) fn connected(&self) -> bool {
        self.presence.on_call()
    }
    pub(super) fn can_send(&self) -> bool {
        self.connected() && self.ready && !self.held && self.outbox.is_none() && self.quiet_until.is_none_or(|t| Instant::now() >= t)
    }
}
/// How many outcomes are kept for the feed. One that has gone from here is still told to a radio that asks
/// again under its id: the database has every answer.
pub(super) const SETTLED_KEEP: usize = 200;
impl Inner {
    /// Launch follow-up questions still held open on any radio, by id.
    pub(super) fn open_launch_questions(&self) -> Vec<String> {
        self.calls.values().flat_map(Call::launch_question_ids).map(str::to_string).collect()
    }
    /// Whether this utterance answers a held launch follow-up question (by `answers` or `re`).
    pub(super) fn has_launch_question_for(&self, said: &airband_core::radio::Utterance) -> bool {
        let id = said.answers.as_ref().map(airband_core::ids::QuestionId::as_str).or(said.re.as_deref());
        let Some(id) = id else { return false };
        self.calls.values().any(|c| c.launch_question_ids().any(|q| q == id))
    }
    /// Look up a held "Which project?" question on `radio`, or on any radio when replying by card id (`re`).
    pub(super) fn unplaced_for_any(&self, radio: &str, answers: Option<&str>, re: Option<&str>) -> Option<Unplaced> {
        let id = answers.or(re)?;
        self.calls.get(radio).and_then(|c| c.unplaced_for(Some(id))).or_else(|| {
            re.and_then(|r| self.calls.values().find_map(|c| c.unplaced_for(Some(r))))
        })
    }
    pub(super) fn resolve_unplaced_any(&mut self, question: &airband_core::ids::QuestionId) {
        for c in self.calls.values_mut() {
            c.resolve_unplaced(question);
        }
    }
    /// Look up a held "What should I call the new project?" question on `radio`, or on any radio by card id (`re`).
    pub(super) fn unnamed_for_any(&self, radio: &str, answers: Option<&str>, re: Option<&str>) -> Option<Unplaced> {
        let id = answers.or(re)?;
        self.calls.get(radio).and_then(|c| c.unnamed_for(Some(id))).or_else(|| {
            re.and_then(|r| self.calls.values().find_map(|c| c.unnamed_for(Some(r))))
        })
    }
    pub(super) fn resolve_unnamed_any(&mut self, question: &airband_core::ids::QuestionId) {
        for c in self.calls.values_mut() {
            c.resolve_unnamed(question);
        }
    }
    /// Look up a held "Which should start it?" question on `radio`, or on any radio by card id (`re`).
    pub(super) fn unstarted_for_any(&self, radio: &str, answers: Option<&str>, re: Option<&str>) -> Option<Unstarted> {
        let id = answers.or(re)?;
        self.calls.get(radio).and_then(|c| c.unstarted_for(Some(id))).or_else(|| {
            re.and_then(|r| self.calls.values().find_map(|c| c.unstarted_for(Some(r))))
        })
    }
    pub(super) fn resolve_unstarted_any(&mut self, question: &airband_core::ids::QuestionId) {
        for c in self.calls.values_mut() {
            c.resolve_unstarted(question);
        }
    }
    /// Look up a held "What should it do?" question on `radio`, or on any radio by card id (`re`).
    pub(super) fn untasked_for_any(&self, radio: &str, answers: Option<&str>, re: Option<&str>) -> Option<Unplaced> {
        let id = answers.or(re)?;
        self.calls.get(radio).and_then(|c| c.untasked_for(Some(id))).or_else(|| {
            re.and_then(|r| self.calls.values().find_map(|c| c.untasked_for(Some(r))))
        })
    }
    pub(super) fn resolve_untasked_any(&mut self, question: &airband_core::ids::QuestionId) {
        for c in self.calls.values_mut() {
            c.resolve_untasked(question);
        }
    }
    /// Is any radio there?
    pub(super) fn connected(&self) -> bool {
        self.calls.values().any(Call::connected)
    }
    /// Is any radio there at all? Then there is someone to put a question to, and someone to see what the
    /// agents are doing.
    pub(super) fn following(&self) -> bool {
        self.calls.values().any(|c| c.presence.there())
    }
    /// What came of something he said: told to the radio that said it, in its feed.
    pub(super) fn settle(&mut self, radio: &str, id: &str, outcome: airband_core::radio::Outcome) {
        let rev = self.next_rev();
        self.settled.push_back(SettledFor { rev, radio: radio.to_string(), settled: airband_core::radio::Settled { id: id.into(), outcome } });
        while self.settled.len() > SETTLED_KEEP {
            self.settled.pop_front();
        }
    }
    /// The outcomes a radio has not been told: those since the change count it asks from, or all that are
    /// kept for one starting from nothing.
    pub(super) fn settled_for(&self, radio: &str, since: Option<u64>) -> Vec<airband_core::radio::Settled> {
        self.settled.iter().filter(|s| s.radio == radio && s.rev > since.unwrap_or(0)).map(|s| s.settled.clone()).collect()
    }
    /// The change count at which what came of `id` was put in this radio's feed: nothing before it is.
    pub(super) fn settled_at(&self, radio: &str, id: &str) -> Option<u64> {
        self.settled.iter().find(|s| s.radio == radio && s.settled.id.as_str() == id).map(|s| s.rev)
    }
    /// A radio says where it stands, as it does with every request. One that has just come on a call is free
    /// to be handed something, and what it had when it was last on one is still to be heard.
    /// A radio says where it stands, as it does with every request. True when it stands differently than it did:
    /// only then has anyone waiting on the tower something new to look at.
    pub(super) fn radio_says(&mut self, radio: &str, said: airband_core::radio::Presence) -> bool {
        let stands = |p: &Presence| (p.there(), p.on_call(), p.showing_chat());
        let was = stands(&self.call(radio).presence);
        let joined = self.call(radio).presence.says(said);
        let moved = was != stands(&self.call(radio).presence);
        if joined {
            log(format!("{} is on a call", radio_tag(radio)));
            // Drop stale news before marking this radio ready, so pump never hands out an hours-old report
            // only for next_line(joined=true) to drop it stale a moment later.
            self.leave_old_news();
            let call = self.call(radio);
            (call.began, call.ready, call.outbox) = (now_ms(), true, None);
            self.give_back(radio);
        }
        moved
    }
    /// The agent this radio last heard or spoke to, while it is still on the radio.
    pub(super) fn focused(&self, radio: &str) -> Option<&Session> {
        self.calls.get(radio).and_then(|c| c.focus.as_deref()).and_then(|f| self.find(f))
    }
    pub(super) fn call(&mut self, radio: &str) -> &mut Call {
        let call = self.calls.entry(radio.to_string()).or_default();
        call.seen = Some(Instant::now());
        call
    }
    /// A radio that is on a call and free to take a transmission: of several, the one heard from most lately
    /// (`seen`, which any request from it moves), never one picked by the order of their names.
    pub(super) fn free_radio(&self) -> Option<String> {
        self.calls.iter().filter(|(_, c)| c.can_send()).max_by_key(|(_, c)| c.seen).map(|(id, _)| id.to_string())
    }
}

// What a radio on a call does, step by step: asks for the next line, reads it out or cannot, and is ready for
// another.

/// The next transmission for this radio, held open up to [`HOLD`]: none (`null`) when nothing came.
pub(super) async fn next_line(app: &Arc<App>, radio: &str, q: airband_core::radio::wire::NextQuery) -> Option<Transmission> {
    {
        let mut inner = app.change();
        // He has just turned reading aloud on, and the radio says so (`joined`). What was said long before is
        // in the chat for him to read: it is not read out now, hours late. A radio that only went quiet for a
        // while and is back says no such thing, and nothing is taken from the queue for it.
        if q.joined {
            inner.leave_old_news();
            inner.call(radio).began = now_ms();
        }
        // The radio says which transmission it last got (`have`). If the tower gave it another since and has
        // heard nothing about it, the answer that carried it was lost on the way: it is given again now, not
        // after two minutes of silence.
        let call = inner.call(radio);
        if let (Some(have), Some(lost)) = (q.have.as_ref(), call.handed.clone())
            && *have != lost.id && call.outbox.is_none() && !call.ready {
                log(format!("{} never got line {} it was handed; handing it over again", radio_tag(radio), lost.id));
                call.outbox = Some(lost);
            }
    }
    // watched from before the pump is woken, so what it hands this radio is never missed
    let mut changes = app.watch_changes();
    app.kick.notify_one();
    // tokio's clock, so the hold can be run with time paused
    let until = tokio::time::Instant::now() + HOLD;
    loop {
        if app.read().calls.get(radio).is_some_and(|c| c.outbox.is_some()) {
            let mut inner = app.change();
            let call = inner.call(radio);
            if let Some(t) = call.outbox.take() {
                call.handed = Some(t.clone());
                return Some(t);
            }
        }
        // woken when the state changes, and only then looked at again
        if tokio::time::timeout_at(until, changes.changed()).await.is_err() {
            return None;
        }
    }
}

/// A radio that could not read a line aloud is sent nothing more for this long.
const QUIET_AFTER_UNHEARD: Duration = Duration::from_secs(60);

/// A radio was handed something to read out and no sound came of it. It goes back in the queue, the reason is
/// written down, and that radio is handed nothing more for a minute.
pub(super) fn not_heard(app: &App, radio: &str, u: airband_core::radio::Unheard) {
    let mut inner = app.change();
    let id = u.id.as_str();
    // a speech service's words for why can echo what it was given: the log has their length only. The line is
    // named by its id, never by who said it
    log(format!("{} could not read line {id} aloud ({} characters said why); it stays queued, and nothing more goes to that radio for a minute", radio_tag(radio), u.why.chars().count()));
    if inner.log.iter().any(|e| e.id == id && matches!(&e.aloud, Aloud::Handed { radio: r, .. } if r == radio)) {
        inner.set_aloud(id, Aloud::Waiting);
    }
    let call = inner.call(radio);
    call.quiet_until = Some(Instant::now() + QUIET_AFTER_UNHEARD);
    call.ready = true;
    call.outbox = None;
    call.handed = None;
}

/// A radio read the line `id` out to the end: it is heard, he was told it now (an unanswered question comes
/// round again later, not at once), and the agent that said it is the one he is in touch with.
pub(super) fn read_out(app: &App, radio: &str, id: &str) {
    let mut inner = app.change();
    // remember when he was last told, so an unanswered question comes round again later and not at once
    let times = inner.offered.get(id).map(|o| o.times).unwrap_or(0);
    inner.offered.insert(id.to_string(), Offering { times: times + 1, last: Instant::now() });
    let call = inner.call(radio);
    if call.handed.as_ref().is_some_and(|t| t.id == id) {
        call.handed = None;
    }
    // a reminder of a question he has heard before is not in the queue; what was is now heard
    if let Some(said_by) = inner.log.iter().find(|e| e.id == id && e.aloud.unheard()).map(|e| e.agent.clone()) {
        inner.set_aloud(id, Aloud::Heard { radio: radio.to_string(), at: now_ms() });
        // a line no agent said (airband's own note) has no agent to put him in touch with
        if let Some(agent_id) = said_by
            && let Some(s) = inner.session(&agent_id)
        {
            s.last_heard = Some(id.to_string());
            inner.call(radio).focus = Some(agent_id);
        }
    }
}

/// A radio has these lines on screen in front of him. Each of an agent's that is still to be read out, and that
/// counts as read once he has it in front of him ([`airband_core::radio::rules::seen_is_read`]: not a question,
/// which still waits on his answer), is not read out now, and is no longer news; its notifications stay on his
/// phones. On a call what he sees is still read out to him: from a radio on one this does nothing.
pub(super) fn on_screen(app: &App, radio: &str, ids: &[String]) {
    let mut inner = app.change();
    if !airband_core::radio::rules::on_screen_counts(inner.calls.get(radio).is_some_and(|c| c.presence.on_call())) {
        return;
    }
    let read: Vec<String> = inner.log.iter().filter(|e| ids.contains(&e.id) && e.aloud.unheard() && airband_core::radio::rules::seen_is_read(e.kind)).map(|e| e.id.clone()).collect();
    for id in read {
        inner.set_aloud(&id, Aloud::Seen { radio: radio.to_string(), at: now_ms() });
    }
}

/// A radio is ready for the next line. How many are waiting to be read out comes back.
pub(super) fn ready_for_more(app: &App, radio: &str) -> usize {
    let waiting = {
        let mut inner = app.change();
        let call = inner.call(radio);
        call.ready = true;
        // ready for the next with no word about the last (he turned reading off part way, or its own voice
        // failed): the last is still to be heard
        inner.give_back(radio);
        inner.unheard().count()
    };
    app.kick.notify_one();
    waiting
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn his_words_and_tasks_and_keyboard_lines_are_never_in_a_debug_form() {
        let asked = Asked { question: airband_core::ids::QuestionId::new("q"), words: "buy the umbrella".into(), files: "holiday.mov".into(), group: Vec::new(), offered: Vec::new() };
        let idea = Idea { task: "buy the umbrella".into(), ..Idea::default() };
        let told = crate::adapters::Told { id: "t".into(), at: 0, text: "buy the umbrella".into(), images: Vec::new(), his: true };
        for shown in [format!("{asked:?}"), format!("{idea:?}"), format!("{told:?}")] {
            assert!(!shown.contains("umbrella") && !shown.contains("holiday"), "{shown}");
        }
    }
    use airband_core::ids::QuestionId;

    #[test]
    fn a_later_question_never_puts_out_one_still_waiting_for_his_answer() {
        let mut call = Call::default();
        let idea = |task: &str| Idea { task: task.into(), ..Idea::default() };
        call.hold_unplaced(Unplaced { question: QuestionId::new("q1"), idea: idea("fix login") });
        call.hold_unplaced(Unplaced { question: QuestionId::new("q2"), idea: idea("write docs") });
        assert_eq!(call.unplaced_for(Some("q1")).unwrap().idea.task, "fix login", "the first is still there to answer");
        call.resolve_unplaced(&QuestionId::new("q1"));
        assert!(call.unplaced_for(Some("q1")).is_none());
        assert_eq!(call.unplaced_for(Some("q2")).unwrap().idea.task, "write docs");
        call.ask(Asked { question: QuestionId::new("a1"), words: "ship it".into(), files: String::new(), group: Vec::new(), offered: Vec::new() });
        call.ask(Asked { question: QuestionId::new("a2"), words: "hold on".into(), files: String::new(), group: Vec::new(), offered: Vec::new() });
        assert_eq!(call.asked_for(Some("a1")).unwrap().words, "ship it");
        assert!(call.asked_for(None).is_none(), "words that answer no question take nothing");
    }

    /// A line a radio could not read out goes back to wait its turn, that radio is handed nothing for a while,
    /// and a line no radio has is not touched; one read out is heard, by that radio.
    #[tokio::test]
    async fn a_line_not_heard_waits_again_and_one_read_out_is_heard() {
        let app = super::super::http::tests::app("call-steps");
        {
            let mut inner = app.change();
            inner.log.push(Entry { id: "l1".into(), full: "The deploy is done.".into(), ..Entry::default() });
            inner.log.push(Entry { id: "l2".into(), full: "The tests pass.".into(), ..Entry::default() });
            inner.set_aloud("l1", Aloud::Handed { radio: "phone".into(), at: 1 });
            inner.set_aloud("l2", Aloud::Waiting);
        }
        not_heard(&app, "other", airband_core::radio::Unheard { id: "l1".into(), why: "no voice".into() });
        assert!(matches!(app.read().log[0].aloud, Aloud::Handed { .. }), "another radio cannot put back what this one has");
        not_heard(&app, "phone", airband_core::radio::Unheard { id: "l1".into(), why: "no voice".into() });
        let inner = app.read();
        assert!(matches!(inner.log[0].aloud, Aloud::Waiting));
        let call = inner.calls.get("phone").unwrap();
        assert!(call.quiet_until.is_some() && call.ready && call.outbox.is_none());
        drop(inner);
        read_out(&app, "phone", "l2");
        assert!(matches!(&app.read().log[1].aloud, Aloud::Heard { radio, .. } if radio == "phone"));
        assert_eq!(ready_for_more(&app, "phone"), 1, "one still waits to be read out");
    }

    /// What is on screen in front of him is read, but a question, which still waits on his answer: it is not
    /// read out later, and is no longer news. On a call it is still read out.
    #[test]
    fn a_line_he_has_on_screen_is_not_read_out_unless_it_waits_on_him_or_he_is_on_a_call() {
        let app = super::super::http::tests::app("on-screen");
        {
            let mut inner = app.change();
            inner.log.push(Entry { id: "r1".into(), kind: Some(Kind::Report), ..Entry::default() });
            inner.log.push(Entry { id: "q1".into(), kind: Some(Kind::NeedsYou), ..Entry::default() });
            inner.log.push(Entry { id: "r2".into(), kind: Some(Kind::Report), ..Entry::default() });
            for id in ["r1", "q1", "r2"] {
                inner.set_aloud(id, Aloud::Waiting);
            }
            inner.radio_says("car", airband_core::radio::Presence { on_call: true, showing_chat: true });
            inner.ended.clear();
        }
        on_screen(&app, "car", &["r2".into()]);
        assert!(matches!(app.read().log[2].aloud, Aloud::Waiting), "on a call it is still read out");
        on_screen(&app, "phone", &["r1".into(), "q1".into(), "gone".into()]);
        let inner = app.read();
        assert!(matches!(&inner.log[0].aloud, Aloud::Seen { radio, .. } if radio == "phone"));
        assert!(matches!(inner.log[1].aloud, Aloud::Waiting), "a question still waits on him");
        assert_eq!(inner.ended, ["r1"], "no longer news: its notifications stay, and are not counted as shown");
    }
}
