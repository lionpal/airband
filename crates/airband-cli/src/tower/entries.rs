//! The chat log's lines: what a line holds, how one is written down and changed, and how a radio is shown it.
use super::*;

/// Why a line is part of an exchange between agents.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PeerTurn {
    /// A message to another agent, including the answer to its task.
    Between,
    /// The agent asked for help on its own turn and has heard back. Its next words go to no other agent.
    AfterReply,
}

/// What the tower actually kept with this line. A video's first frame is not a second attachment.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct Attachments {
    pub(super) images: usize,
    pub(super) videos: usize,
    pub(super) files: usize,
}

impl Entry {
    pub(super) fn attachments(&self) -> Attachments {
        let videos = self.pictures.iter().filter(|p| p.video.is_some()).count();
        Attachments { images: self.pictures.len() - videos, videos, files: self.files.len() }
    }
}

/// What the judge is given to read: one thing an agent said, as it stands in the log.
#[derive(Clone)]
pub(super) struct Item {
    /// It needs him at the keyboard; a spoken reply cannot help.
    pub(super) notice: bool,
    pub(super) full: String,
    pub(super) kind: Option<Kind>,
    pub(super) say: Option<String>,
    /// The last thing he told this agent, if anything: what the judge needs to tell "done what you asked" from
    /// chatter along the way.
    pub(super) asked: Option<String>,
    /// It is the first thing the agent said after his words reached it: its answer to them
    /// ([`Inner::answers_him`]), told from the log's order. It is never routine.
    pub(super) answers: bool,
    pub(super) attachments: Attachments,
    pub(super) peer: Option<PeerTurn>,
}
/// What a message of his is shown as coming from. Only a label: whether a message is his is `Entry::his`.
pub(super) const HIM: &str = "you";

/// One line of the chat log. For an agent's message, `aloud` says where it stands with being read out.
#[derive(Clone, Default, Serialize, Deserialize)]
pub(super) struct Entry {
    pub(super) seq: u64,
    pub(super) id: String,
    pub(super) at: u64,
    /// What the sender was called when it said this. For showing a message whose agent has gone.
    pub(super) from: String,
    /// He said it. Nothing is told from the sender's name: an agent could be called anything.
    #[serde(default)]
    pub(super) his: bool,
    /// The team it belongs to, by the team's id. None for something he said to agents of several teams.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) team: Option<TeamId>,
    /// For his messages: what the agents it went to were called.
    pub(super) to: Vec<String>,
    pub(super) kind: Option<Kind>,
    /// The short version, once it has been made.
    pub(super) short: Option<String>,
    /// The short version leaves more to read in the original, including formatting.
    #[serde(default)]
    pub(super) more: bool,
    /// The tower chose the original for the chat, so the phone opens it whole.
    #[serde(default)]
    pub(super) whole: bool,
    pub(super) full: String,
    pub(super) detail: Option<String>,
    /// Answers he can give with one tap, when the judge found some.
    #[serde(default)]
    pub(super) options: Vec<String>,
    /// Which of them the agent itself recommended, if it did.
    #[serde(default)]
    pub(super) recommended: Option<u32>,
    /// What it holds that he should be able to read whole, by name, if the judge found something.
    #[serde(default)]
    pub(super) read: Option<String>,
    /// The agent said it takes this answer only from him in its own session (the judge read that in it).
    #[serde(default)]
    pub(super) own_session: bool,
    /// The agent that said this had stopped only to wait for work of its own still running. While this is the
    /// last thing it said, it counts as at work.
    #[serde(default)]
    pub(super) background: bool,
    /// For his words: when the agent took them in, once its harness shows that.
    #[serde(default)]
    pub(super) seen: Option<u64>,
    /// Where it stands when it is held back: a question he let go, or his words waiting for the agent to stop,
    /// or taken back before they went. Only one at a time.
    #[serde(default)]
    pub(super) held: Option<Held>,
    /// Pictures that go with it.
    #[serde(default)]
    pub(super) pictures: Vec<airband_core::radio::Picture>,
    /// For his messages: the files he attached that have no picture, by name and size.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(super) files: Vec<airband_core::radio::SentFile>,
    /// The id of the agent that said it. Nothing for his own messages.
    #[serde(default)]
    pub(super) agent: Option<String>,
    /// For his messages: the ids of the agents it went to.
    #[serde(default)]
    pub(super) to_agents: Vec<String>,
    /// The permission request this line puts to him, while it is waiting for his answer.
    #[serde(default, skip)]
    pub(super) permit: Option<String>,
    /// This line is, or was, a request for leave to do something on his computer. It stays true after the
    /// request has ended, so a late answer to it is known for what it is and never goes to the agent as words.
    #[serde(default)]
    pub(super) leave: Option<super::permit::Request>,
    /// When this line last changed, as a count that only goes up across the whole log. A radio asks for
    /// everything changed since the count it last saw.
    #[serde(default)]
    pub(super) rev: u64,
    /// Where it stands with being read out on a call.
    #[serde(default)]
    pub(super) aloud: Aloud,
    /// It is a notice from the harness that the agent needs him at the keyboard: read to him as it is.
    #[serde(default)]
    pub(super) notice: bool,
    /// What airband says about the agent around the tool's words (`full`), when it says something.
    #[serde(default)]
    pub(super) note: Option<airband_core::radio::Note>,
    /// It tells him of a failed turn that is the account's, which switching accounts fixes.
    #[serde(default)]
    pub(super) account: Option<airband_core::failure::AccountProblem>,
    /// It is a message between agents on two of his computers: its conversation and the agent here it is about.
    /// Kept only while the tower runs, as the conversations themselves are (`peers::State`).
    #[serde(default, skip)]
    pub(super) peer: Option<airband_core::radio::PeerLine>,
    /// The files a message between agents carried, who sent them and to whom (`peers::files`). Kept only while the
    /// tower runs, as the line's conversation is.
    #[serde(default, skip)]
    pub(super) transfer: Option<airband_core::peer::files::PeerTransfer>,
    /// It is the card that asks him to let one secret file go to another agent: what it names, typed.
    #[serde(default, skip)]
    pub(super) secret_send: Option<airband_core::peer::files::SecretSend>,
    /// What started this turn. Like the thread, kept only while the tower runs. Its verdict is kept.
    #[serde(default, skip)]
    pub(super) peer_turn: Option<PeerTurn>,
    /// A late summary must not restore an internal helper's report. Only an in-flight summary
    /// needs this flag. The quiet line itself is saved with its kind and short text.
    #[serde(skip)]
    pub(super) retired_helper: bool,
}
/// Where a line stands, as the `waiting` column keeps it.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Held {
    /// He let this question go.
    Dismissed,
    /// His words, waiting for the agent to stop.
    Queued,
    /// His words, taken back before they went.
    Cancelled,
    /// His words, held at his computer by the agent's tool until he lets them in there.
    There,
    /// His words, turned away by the tool of every agent they went to.
    TurnedAway,
}
impl Entry {
    /// The agents whose chat this line is in: who said it, and whom he said it to ([`Inner::in_view`]).
    pub(super) fn agents(&self) -> Vec<String> {
        self.agent.iter().chain(&self.to_agents).cloned().collect()
    }

    pub(super) fn exchange(&self) -> Option<PeerTurn> {
        if self.peer.is_some() { Some(PeerTurn::Between) } else { self.peer_turn }
    }

    /// Something this agent said that was worth his attention (not a passing note).
    pub(super) fn worth_from(&self, agent_id: &str) -> bool {
        self.agent.as_deref() == Some(agent_id) && self.kind != Some(Kind::Fyi)
    }
    /// Words its agent wrote itself: not his, not a request for leave or a question put through that door, not
    /// a notice from its tool, and not airband's own note about it (one is never read out, so its reading stays
    /// at [`Aloud::No`], where everything its agent says starts at [`Aloud::Waiting`]).
    pub(super) fn agents_own_words(&self) -> bool {
        !self.his && self.agent.is_some() && !self.notice && self.leave.is_none() && self.permit.is_none() && self.aloud != Aloud::No
    }
    /// The line in a few words: its summary, else the opening of what it says.
    pub(super) fn line(&self) -> String {
        self.short.clone().unwrap_or_else(|| opening(&self.said_whole()))
    }
    /// Whether there is more to the message than its line. A line with no short version yet is the message's
    /// opening: the words read out of it taken up to a place, so there is more exactly when that place comes
    /// before their end. Where it was cut is counted, never its words compared.
    pub(super) fn more_to_read(&self) -> bool {
        match &self.short {
            Some(_) => self.more,
            None => {
                let whole = self.said_whole();
                opening(&whole).chars().count() < spoken(&whole).chars().count()
            }
        }
    }
    /// The words as they are read and shown: the tool's, after airband's own note when there is one.
    pub(super) fn said_whole(&self) -> String {
        self.note.map_or_else(|| self.full.clone(), |n| n.said(&self.full))
    }
    /// Mask any credential in the words this line keeps. Returns whether there was one.
    pub(super) fn scrub(&mut self) -> bool {
        use airband_core::redact::redact;
        let mut changed = false;
        let mut clean = |t: &mut String| {
            let r = redact(t);
            if r != *t {
                *t = r;
                changed = true;
            }
        };
        clean(&mut self.full);
        if let Some(t) = self.short.as_mut() {
            clean(t);
        }
        if let Some(t) = self.detail.as_mut() {
            clean(t);
        }
        changed
    }

    /// Something an agent said.
    pub(super) fn said(id: String, s: &Session, kind: Option<Kind>, full: String) -> Entry {
        Entry { id, from: s.callsign.text(), team: Some(s.team.clone()), kind, full, agent: Some(s.agent.id.clone()), ..Entry::default() }
    }
    /// Something he said, to these agents.
    pub(super) fn his(id: String, to: &[Session], text: String) -> Entry {
        let teams: HashSet<&TeamId> = to.iter().map(|s| &s.team).collect();
        let team = if teams.len() == 1 { teams.into_iter().next().cloned() } else { None };
        Entry { id, from: HIM.into(), his: true, team, to: to.iter().map(|s| s.callsign.text()).collect(), to_agents: to.iter().map(|s| s.agent.id.clone()).collect(), short: Some(text.clone()), full: text, ..Entry::default() }
    }
}
/// The chat's id for something he typed at an agent's own keyboard: made from the agent and the harness's id
/// for it, whole, so two the harness tells apart are never one line here. Nothing without the harness's id.
fn typed_line_id(agent: &str, harness_id: &str) -> Option<String> {
    use sha2::Digest;
    if harness_id.is_empty() {
        return None;
    }
    let sum = sha2::Sha256::new().chain_update(agent.as_bytes()).chain_update([0]).chain_update(harness_id.as_bytes()).finalize();
    Some(format!("typed-{}", sum.iter().take(16).map(|b| format!("{b:02x}")).collect::<String>()))
}

/// With no chat yet, what he typed at an agent's own keyboard is taken in from this far back.
const TYPED_SINCE_MS: u64 = 24 * 3600 * 1000;
/// Something he typed that is longer than this (a pasted log) is shown by its opening, and kept whole.
const TYPED_SHOWN: usize = 1500;

/// How many log lines the tower keeps in memory. The database keeps them all.
pub(super) const LOG_KEEP: usize = 1000;
impl Inner {
    /// The chat line with this id, while the chat has it.
    pub(super) fn entry(&self, id: &str) -> Option<&Entry> {
        self.log.iter().find(|e| e.id == id)
    }

    /// The coding tools he uses, as a radio says: kept as they are, and changed only when they are other ones.
    pub(super) fn uses_tools(&mut self, tools: Vec<String>) {
        if self.tools != tools {
            self.tools = tools;
            self.remove_unselected_sessions();
        }
    }

    /// Before a phone has chosen its coding tools, keep the previous discovery behavior.
    pub(super) fn follows_tool(&self, name: &str) -> bool {
        self.tools.is_empty() || self.tools.iter().any(|tool| tool == name)
    }

    /// Drop automatic roster entries for disconnected tools without touching their processes or history.
    pub(super) fn remove_unselected_sessions(&mut self) {
        let ids: Vec<_> = self.sessions.iter().filter(|s| (s.listed || s.hooked) && s.agent.deliver != Some(Deliver::Held) && !self.follows_tool(&s.agent.harness)).map(|s| s.agent.id.clone()).collect();
        for id in ids {
            self.remove(&id);
        }
    }

    /// He let the question `message` go without answering it: it is not read out either. False when it is gone.
    pub(super) fn dismiss(&mut self, message: &str) -> bool {
        let Some(e) = self.log.iter_mut().find(|e| e.id == message) else { return false };
        e.held = Some(Held::Dismissed);
        if e.aloud.unheard() {
            self.set_aloud(message, Aloud::dropped(Dropped::Dismissed));
        }
        for c in self.calls.values_mut() {
            c.clear_launch_question(message);
        }
        self.touch(message);
        true
    }

    /// What the judge reads of a line.
    pub(super) fn item(&self, e: &Entry) -> Item {
        let peer = e.exchange();
        let instruction = self.instruction_before(&e.id);
        let asked = instruction.map(|(words, _)| words.to_owned());
        let answers = peer.is_none() && instruction.is_some_and(|(_, first)| first);
        Item { asked, answers, attachments: e.attachments(), notice: e.notice, full: e.said_whole(), kind: e.kind, say: e.short.clone(), peer }
    }
    /// The agent has taken in what was delivered under `receipt`: the lines that delivery carried are marked read,
    /// and a tool that had yet to say whether it lets it in has.
    pub(super) fn took(&mut self, receipt: &str, at: u64) {
        self.came(receipt, airband_core::agent::Came::Delivered);
        for line in self.receipts.remove(receipt).unwrap_or_default() {
            if let Some(e) = self.log.iter_mut().find(|e| e.id == line) {
                if e.seen.is_none() && !matches!(e.held, Some(Held::Cancelled | Held::TurnedAway)) {
                    e.seen = Some(at);
                    self.touch(&line);
                }
            } else if self.early_reads.len() < LOG_KEEP {
                self.early_reads.entry(line).or_insert(at);
            }
        }
    }
    /// What he said to an agent at its own keyboard, as its harness kept it: added to the chat as his words to
    /// it, each once, at the time he said it. `upto` is how far the harness's record has now been read.
    /// `pictures` are the ones that came with each thing told, already kept, in the same order.
    pub(super) fn told(&mut self, agent_id: &str, told: Vec<crate::adapters::Told>, pictures: Vec<Vec<airband_core::radio::Picture>>, upto: u64) {
        // a transcript-only session whose native conversation is held by the tower gets all input through its held
        // owner; scraping its transcript would echo the owner's flushed messages onto the old roster entry
        if super::held::holds(self, agent_id) {
            return;
        }
        let Some(to) = self.find(agent_id).cloned() else { return };
        // nothing from before the chat he has; with no chat yet, the last day
        let oldest = self.log.first().map(|e| e.at).unwrap_or_else(|| now_ms().saturating_sub(TYPED_SINCE_MS));
        // What the tower passed on, now taken in by the agent: the agent's record names the id the delivery went
        // under, and the lines that delivery carried are marked read. Nothing is told from the words.
        for t in told.iter().filter(|t| !t.his) {
            self.took_from(agent_id, &t.id, t.at);
        }
        for (t, pictures) in told.into_iter().zip(pictures.into_iter().chain(std::iter::repeat_with(Vec::new))).filter(|(t, _)| t.his && t.at >= oldest) {
            // the harness's own id for it, so the same words are never added twice; one without an id is not
            // known to be new, and is left out
            let Some(id) = typed_line_id(agent_id, &t.id) else { continue };
            if self.log.iter().any(|e| e.id == id) {
                continue;
            }
            // his words as he typed them. Something very long (a pasted log) is shown by its opening and kept whole
            let (short, more) = (airband_core::prose::clip(&t.text, TYPED_SHOWN), t.text.chars().count() > TYPED_SHOWN);
            self.record_at(Entry { short: Some(short), more, pictures, ..Entry::his(id, std::slice::from_ref(&to), t.text) }, t.at);
        }
        if let Some(s) = self.session(agent_id) {
            s.told_upto = upto;
        }
    }
    /// The id his line in the chat takes for something he said from a radio: the id the radio gave it, when it
    /// is not in use, so the radio can tell that the message it still shows as on its way has arrived and swap
    /// one for the other. A new one otherwise.
    pub(super) fn his_line_id(&self, said: &str) -> String {
        Some(said).filter(|id| !id.is_empty() && id.len() <= 40 && id.bytes().all(|b| b.is_ascii_alphanumeric()) && !self.log.iter().any(|e| e.id == *id)).map(str::to_string).unwrap_or_else(|| config::random_hex(8))
    }
    /// Add a line to the log.
    pub(super) fn record(&mut self, e: Entry) {
        self.record_at(e, now_ms());
    }
    /// Add a line that was said at a time already past: it takes its place among the others by that time.
    pub(super) fn record_at(&mut self, mut e: Entry, at: u64) {
        if e.his && let Some(seen) = self.early_reads.remove(&e.id)
            && !self.mail.waiting(&e.id) && !self.sessions.iter().any(|s| s.queue.iter().any(|q| q.line == e.id)) {
            if e.held == Some(Held::Queued) { e.held = None; }
            e.seen = Some(seen);
        }
        e.seq = self.next_seq();
        e.rev = self.next_rev();
        e.at = at.min(now_ms());
        // a key or a token in what was said is not kept in the chat (the agent it went to has it as he said it)
        e.scrub();
        self.unsaved.borrow_mut().insert(e.id.clone());
        // nothing an agent he hid says is for his ears: it is not read out, on a call or after
        // nor anything an agent that reports to another says, unless it is answering him
        if (self.is_hidden(e.agent.as_deref()) || crate::tower::engine::reporting::not_aloud(self, &e)) && e.aloud.unheard() {
            e.aloud = Aloud::dropped(super::aloud::Dropped::Routine);
        }
        // an agent he put away that asks him something is back, so nothing waiting on him is hidden
        if e.kind == Some(Kind::NeedsYou)
            && let Some(agent) = e.agent.clone()
            && self.is_archived(Some(&agent))
        {
            self.archive(&agent, false);
        }
        let place = self.log.partition_point(|have| have.at <= e.at);
        self.log.insert(place, e);
        self.trim_log();
    }
    /// The log is kept to its newest lines, and each agent's own newest stay with them
    /// ([`airband_core::radio::rules::keep_chat`]): a chat he opens has its last words in it however much the
    /// others said since.
    pub(super) fn trim_log(&mut self) {
        airband_core::radio::rules::keep_chat(&mut self.log, LOG_KEEP, airband_core::radio::rules::EACH_KEEPS, |e| {
            let mut ids = e.agents();
            // As on the phone, each queued line stays until it can no longer be withdrawn.
            if e.his && e.held == Some(Held::Queued) {
                ids.push(format!("queued:{}", e.id));
            }
            ids
        });
    }
    /// A logged line changed: every radio should see it again, and it should be written.
    pub(super) fn touch(&mut self, id: &str) {
        let rev = self.next_rev();
        if let Some(e) = self.log.iter_mut().find(|e| e.id == id) {
            e.rev = rev;
            self.unsaved.borrow_mut().insert(id.to_string());
        }
    }
    /// What he told the agent before this line, and whether this is its first answer. A summary can
    /// be made later, when he has already asked something else. A scheduled run has its own instructions.
    fn instruction_before(&self, id: &str) -> Option<(&str, bool)> {
        let at = self.log.iter().position(|e| e.id == id)?;
        let line = &self.log[at];
        let agent = line.agent.as_deref()?;
        let mut first = line.agents_own_words();
        for e in self.log[..at].iter().rev() {
            if e.held.is_none() && e.to_agents.iter().any(|a| a == agent) {
                return e.his.then_some((&e.full, first));
            }
            // A request for leave or a notice from its tool does not count as its answer. Nor does a line found
            // routine, which his chat leaves out: words it wrote as its turn was stopped for what he said next,
            // or to another agent, leave his question with no answer on his screen.
            if e.agent.as_deref() == Some(agent) && e.agents_own_words() && e.kind != Some(Kind::Fyi) {
                first = false;
            }
        }
        None
    }
    pub(super) fn answers_him(&self, id: &str) -> bool {
        self.instruction_before(id).is_some_and(|(_, first)| first)
    }
    /// The short version of a message is ready: for the call queue and for the chat alike.
    pub(super) fn fill(&mut self, id: &str, j: &judge::Judged) {
        self.judging.remove(id);
        // His question is never left unanswered on his screen: what the agent said back to him is at least a
        // report, whatever the model made of it (a "yes, still at it" reads as routine on its own). The chat and
        // the feed leave routine lines out.
        let answers = j.kind == Kind::Fyi && self.answers_him(id);
        let Some(e) = self.log.iter_mut().find(|e| e.id == id) else { return };
        // A helper may have been identified and retired while its words were being read.
        if e.retired_helper {
            return;
        }
        let kind = match e.peer_turn {
            // Once it has reported back to him, keep the result in his conversation.
            Some(PeerTurn::AfterReply) if j.kind == Kind::Report => {
                e.peer_turn = None;
                Kind::Report
            }
            // a decision it asked of him in what it wrote to another agent: a card in its own chat. The copy the
            // other agent was sent stays as quiet as the rest of their exchange.
            Some(PeerTurn::Between) if j.kind == Kind::NeedsYou && e.peer.is_none() => Kind::NeedsYou,
            Some(_) => Kind::Fyi,
            None if e.peer.is_some() && j.kind == Kind::NeedsYou => Kind::Fyi,
            None if answers => Kind::Report,
            None => j.kind,
        };
        e.kind = Some(kind);
        e.short = Some(airband_core::redact::redact(&j.say));
        e.more = j.cut;
        e.whole = j.whole;
        (e.options, e.recommended) = if kind == Kind::Fyi { (Vec::new(), None) } else { (j.options.clone(), j.recommended) };
        e.read = j.read.clone().filter(|_| kind != Kind::Fyi);
        e.background = j.background;
        e.own_session = j.own_session;
        let (is_peer_pair, full_copy, short_copy, more_copy, whole_copy) = (e.peer.is_some() || e.peer_turn == Some(PeerTurn::Between), e.full.clone(), e.short.clone(), e.more, e.whole);
        self.touch(id);
        // A quiet note goes in the live panel and is not read out, and neither is what agents say to each other.
        if (kind == Kind::Fyi || is_peer_pair) && self.log.iter().any(|e| e.id == id && e.aloud.unheard()) {
            self.set_aloud(id, Aloud::dropped(Dropped::Routine));
        }
        // A peer reply creates both the worker's own turn (`peer_turn == Between`) and the peer line (`peer.is_some()`)
        // with identical text: reuse the single summary on any unjudged sibling so we never pay the summarizer twice.
        if is_peer_pair && short_copy.is_some() {
            let siblings: Vec<String> = self
                .log
                .iter()
                .rev()
                .take(24)
                .filter(|s| s.id != id && s.short.is_none() && (s.peer.is_some() || s.peer_turn == Some(PeerTurn::Between)) && s.full == full_copy)
                .map(|s| s.id.clone())
                .collect();
            for sib in siblings {
                if let Some(s) = self.log.iter_mut().find(|s| s.id == sib) {
                    // the question is a card on the asking agent's own line and on no other
                    let asks_him = j.kind == Kind::NeedsYou && s.peer.is_none() && s.peer_turn == Some(PeerTurn::Between);
                    s.kind = Some(if asks_him { Kind::NeedsYou } else if s.peer_turn.is_some() || j.kind == Kind::NeedsYou { Kind::Fyi } else { kind });
                    if asks_him {
                        (s.options, s.recommended) = (j.options.clone(), j.recommended);
                    }
                    s.short = short_copy.clone();
                    s.more = more_copy;
                    s.whole = whole_copy;
                }
                self.touch(&sib);
                if self.log.iter().any(|s| s.id == sib && s.aloud.unheard()) {
                    self.set_aloud(&sib, Aloud::dropped(Dropped::Routine));
                }
            }
        }
    }
    /// The team a line belongs to now, by id: its sender's, or for something he said, the team of the agents it
    /// went to while they are all here and in one team; otherwise the team it was written down under.
    pub(super) fn line_team(&self, e: &Entry) -> Option<TeamId> {
        if let Some(s) = self.sender(e) {
            return Some(s.team.clone());
        }
        let teams: HashSet<&TeamId> = e.to_agents.iter().filter_map(|id| self.find(id)).map(|s| &s.team).collect();
        match teams.into_iter().collect::<Vec<_>>()[..] {
            [team] if e.to_agents.iter().all(|id| self.find(id).is_some()) => Some(team.clone()),
            _ => e.team.clone(),
        }
    }
    /// What the agents of the team in this folder last said, newest first, in a few words each: for a model
    /// choosing where new work goes. Nothing for a folder with no team yet.
    pub(super) fn lately(&self, folder: &str) -> Vec<String> {
        let Some(id) = self.team_at(folder) else { return Vec::new() };
        self.log.iter().rev().filter(|e| e.team.as_ref() == Some(&id) && !e.his && e.peer.is_none() && e.kind != Some(Kind::Fyi)).take(2).map(Entry::line).collect()
    }
    /// A logged line as a radio sees it. The sender's name is what it is called now, if it is still here.
    pub(super) fn message(&self, e: &Entry) -> Message {
        let text = e.line();
        let sender = self.sender(e);
        // a callsign is shown from its parts while its agent is here; one that has gone keeps what it was called
        let to = if e.to_agents.is_empty() { e.to.clone() } else { e.to_agents.iter().zip(&e.to).map(|(id, was)| self.find(id).map(|s| self.called(s).shown).unwrap_or_else(|| was.clone())).collect() };
        let badge = match (sender, e.to_agents.as_slice()) {
            // worked out from the name it is shown by, as the phone works it out
            (Some(s), _) => self.called(s).badge,
            (None, [one]) if e.his => self.find(one).map(|s| self.called(s).badge).unwrap_or_default(),
            _ => String::new(),
        };
        Message {
            seq: e.seq,
            his: e.his,
            id: e.id.as_str().into(),
            at: e.at,
            from: sender.map(|s| self.called(s).shown).unwrap_or_else(|| e.from.clone()),
            badge,
            to_agents: e.to_agents.clone(),
            // a line whose team has gone has no team name to show
            group: self.line_team(e).and_then(|t| self.team_name(&t)).unwrap_or_default().to_string(),
            team: self.line_team(e),
            to,
            kind: e.kind,
            long: e.more_to_read(),
            text,
            options: e.options.clone(),
            recommended: e.recommended,
            // several of its answers can be picked while its tool still waits on him
            multiple: e.permit.as_ref().is_some_and(|id| self.permits.get(id).is_some_and(|p| p.multiple && p.decided.is_none())),
            read: e.read.clone(),
            own_session: e.own_session,
            seen: e.seen,
            delivery: match e.held {
                None | Some(Held::Dismissed) => airband_core::radio::Delivery::Free,
                Some(Held::Queued) => airband_core::radio::Delivery::Queued,
                Some(Held::There) => airband_core::radio::Delivery::HeldThere,
                Some(Held::Cancelled | Held::TurnedAway) => airband_core::radio::Delivery::Cancelled,
            },
            // a question put through the same door is an ordinary question to him: any answer will do
            // only while the harness is still waiting on it
            permission: e.leave.is_some() && e.permit.as_ref().is_some_and(|id| self.permits.get(id).is_some_and(|p| p.decided.is_none())),
            always: e.leave.as_ref().and(e.permit.as_ref()).and_then(|id| self.permits.get(id)).filter(|p| p.decided.is_none()).and_then(|p| p.always.clone()),
            pictures: e.pictures.clone(),
            files: e.files.clone(),
            links: if e.his { Vec::new() } else { self.links.links(&airband_core::catalog::current().links, &e.id, &e.full) },
            agent: e.agent.as_deref().map(Into::into),
            rev: e.rev,
            open: false,
            not_read: e.aloud.not_read(),
            note: e.note,
            news: super::push::news(e),
            peer: e.peer.clone(),
            whole: e.whole,
            // a request for leave that is over: how it ended, typed, for every radio to fold it
            ended: e.leave.as_ref().and_then(|r| r.over()),
            transfer: e.transfer.clone(),
            secret_send: e.secret_send.clone(),
            call: e.leave.as_ref().and_then(|r| r.call.clone()),
            account: e.account,
        }
    }
    /// Does this line belong in one team's view (`team`), or one agent's (`agent`, its id)? With neither, every
    /// line does. His words belong with the agents they went to.
    pub(super) fn in_view(&self, e: &Entry, team: Option<&TeamId>, agent: Option<&str>) -> bool {
        let of = |id: &String| self.find(id).map(|s| &s.team);
        let by_agent = agent.is_none_or(|a| e.agent.as_deref() == Some(a) || e.to_agents.iter().any(|t| t == a));
        let by_team = team.is_none_or(|t| self.line_team(e).as_ref() == Some(t) || e.to_agents.iter().any(|id| of(id) == Some(t)));
        by_agent && by_team
    }
    /// The messages that need him and that nothing has answered yet. One at most per agent: its latest, while
    /// it has said nothing since, he has sent it nothing since, and it is still on the radio.
    pub(super) fn open_ids(&self) -> HashSet<String> {
        // A question stays open until he says something to the agent that asked it, or it asks a newer one.
        // What the agent goes on to report does not close it at once: he still has not answered. But one it
        // has spoken past three times, or that is six hours old, is let go: by then it has decided for itself
        // or asked again, and it should not keep calling for him.
        // That last part is a rule of this product and not a fact about the agent: nothing an agent's tool
        // reports says that a question no longer stands.
        const SPOKEN_PAST: u32 = 3;
        const TOO_OLD_MS: u64 = 6 * 3600 * 1000;
        let mut latest: HashMap<&str, (&str, u64, u32)> = HashMap::new();
        for e in &self.log {
            // Transfers have their own permits below. They neither replace nor answer a chat question.
            if e.secret_send.is_some() {
                continue;
            }
            if let Some(agent) = e.agent.as_deref() {
                if e.kind == Some(Kind::NeedsYou) {
                    // a request for leave that is over waits on nobody: answered, or its tool stopped waiting
                    if e.held == Some(Held::Dismissed) || e.leave.as_ref().is_some_and(|r| r.ended.is_some()) {
                        latest.remove(agent);
                    } else {
                        latest.insert(agent, (&e.id, e.at, 0));
                    }
                } else if e.kind != Some(Kind::Fyi)
                    && let Some(q) = latest.get_mut(agent) {
                        q.2 += 1;
                    }
            } else {
                for to in &e.to_agents {
                    latest.remove(to.as_str());
                }
            }
        }
        let now = now_ms();
        // Explicit requests can coexist, including a background question alongside a blocking approval.
        let permits: HashSet<String> = self.permits.values().filter(|p| p.decided.is_none() && (p.asker.is_some() || self.find(&p.agent_id).is_some())).map(|p| p.entry.clone()).collect();
        // An agent with a question of its own open (one it asked with answers to tap) is waiting on that: what it
        // says after, that it waits on him, is not asked again beside it.
        let asking: HashSet<&str> = self.permits.values()
            .filter(|p| p.decided.is_none() && p.question.is_some())
            .filter_map(|p| if p.agent_id.is_empty() { self.log.iter().rev().find(|e| e.id == p.entry).and_then(|e| e.agent.as_deref()) } else { Some(p.agent_id.as_str()) })
            .collect();
        let mut open: HashSet<String> = latest
            .into_iter()
            .filter(|(agent, (id, _, _))| !asking.contains(agent) || permits.contains(*id))
            .filter(|(agent, (_, at, past))| self.find(agent).is_some() && *past < SPOKEN_PAST && now.saturating_sub(*at) <= TOO_OLD_MS)
            .map(|(_, (id, _, _))| id.to_string())
            .collect();
        open.extend(permits);
        // Launch follow-up questions put by airband itself stay open until answered or dismissed.
        for q in self.open_launch_questions() {
            if self.log.iter().any(|e| e.id == q && e.held != Some(Held::Dismissed)) {
                open.insert(q);
            }
        }
        open
    }
    /// The last thing an agent said that was worth his attention.
    pub(super) fn last_said(&self, agent_id: &str) -> Option<&Entry> {
        self.log.iter().rev().find(|e| e.secret_send.is_none() && e.worth_from(agent_id))
    }
}

#[cfg(test)]
mod typed_tests {
    use super::typed_line_id;

    #[test]
    fn a_queued_line_stays_in_a_busy_chat_until_it_is_taken_back() {
        use super::{Entry, Held, Inner, LOG_KEEP};
        let mut inner = Inner::default();
        inner.log.push(Entry { id: "queued".into(), his: true, held: Some(Held::Queued), ..Entry::default() });
        inner.log.extend((0..LOG_KEEP).map(|i| Entry { id: i.to_string(), ..Entry::default() }));
        inner.trim_log();
        assert_eq!(inner.log.len(), LOG_KEEP + 1);
        inner.log[0].held = Some(Held::Cancelled);
        inner.trim_log();
        assert_eq!(inner.log.len(), LOG_KEEP);
    }

    #[test]
    fn two_things_the_harness_tells_apart_are_never_one_line() {
        // the same once letters and digits are kept, and the same in their first forty
        let long = "a".repeat(40);
        assert_ne!(typed_line_id("a1", "msg-1_2"), typed_line_id("a1", "msg-12"));
        assert_ne!(typed_line_id("a1", &format!("{long}x")), typed_line_id("a1", &format!("{long}y")));
        assert_ne!(typed_line_id("a1", "m1"), typed_line_id("a2", "m1"), "two agents' records are their own");
        assert_eq!(typed_line_id("a1", "m1"), typed_line_id("a1", "m1"), "the same one read again is the same line");
        assert_eq!(typed_line_id("a1", ""), None);
    }

    #[test]
    fn held_native_session_does_not_echo_flushed_words_onto_shadow_entry() {
        let mut inner = super::Inner::default();
        let now = super::now_ms();
        let shadow = airband_core::agent::Agent { cwd: Some("/tmp/proj".into()), ..crate::adapters::agent_with("native-1", "antigravity") };
        inner.check_in(&shadow).expect("shadow checked in");
        inner.held.push(crate::tower::held::Kept {
            id: "held-1".into(),
            launcher: "antigravity".into(),
            cwd: "/tmp/proj".into(),
            session: Some("native-1".into()),
            model: None,
            effort: None,
            mode: None,
            back: None,
            deny: Vec::new(),
            sleeping: false,
            extra: std::collections::BTreeMap::new(),
        });
        inner.told(
            "native-1",
            vec![crate::adapters::Told { id: "u1".into(), at: now, text: "keep working\n\nsecond queued message".into(), his: true, images: Vec::new() }],
            Vec::new(),
            now,
        );
        assert!(inner.log.is_empty(), "a held native conversation must not echo flushed turns onto its shadow session");
    }
}
