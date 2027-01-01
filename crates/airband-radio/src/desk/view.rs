//! What he sees: every computer's chat as one, and which of it he has read.
use super::*;

/// How many lines of the feed a view carries.
const FEED_SHOWN: usize = 80;
/// How many lines newer than where he scrolled back from a view carries besides, at most.
const FEED_SINCE: usize = 400;
/// What he has read: for each agent, by its id, the time of the last thing it said that was on screen in
/// front of him. Kept on the device in one small file, so it holds across launches. Something said after that
/// time is unread, wherever he is looking now.
#[derive(Default)]
pub(super) struct ReadMarks {
    pub(super) marks: Marks,
    /// `read.json`. Its `opened` is what he is to be told about it when the desk opens: it could not be read.
    pub(super) file: crate::kept::File<Marks>,
}

/// What `read.json` holds.
#[derive(Default, Clone, serde::Serialize, serde::Deserialize)]
pub(super) struct Marks {
    /// When this device began keeping count: what an agent said before then is not counted against him.
    pub(super) since: u64,
    pub(super) upto: HashMap<String, u64>,
    /// His main computer, once he has chosen one: where his words go when nothing says which
    /// computer they are for, by its [`DeskComputer::id`]. It works out who they are for and passes them on.
    #[serde(default)]
    pub(super) main: Option<StationId>,
    /// The picture he picked for each computer, by its [`DeskComputer::id`]. One he has not picked for is
    /// drawn by its shape. Only pictures an older build reads: one it does not is here as a plain computer, and
    /// in `newer_pictures` as it is, so the app put back to an older version still reads this file.
    #[serde(default)]
    pub(super) pictures: BTreeMap<String, ComputerPicture>,
    /// His picks an older build does not read ([`ComputerPicture::read_by_older`]), over `pictures`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(super) newer_pictures: BTreeMap<String, ComputerPicture>,
    /// The name he gave each computer on this device, by its [`DeskComputer::id`], over the one it gives itself.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(super) names: BTreeMap<String, String>,
}

/// `read.json` (`airband.kept.read/1`; version 0, from before versions, has the same shape).
impl airband_core::schema::Versioned for Marks {
    const SPEAKS: airband_core::schema::Speaks = airband_core::schema::Speaks { name: "airband.kept.read", oldest: 0, newest: 1 };
}
impl airband_io::kept::Keepable for Marks {}

impl Marks {
    /// A device that has kept no count yet: it begins now.
    fn begun() -> Marks {
        Marks { since: airband_core::clock::now_ms(), ..Marks::default() }
    }
    /// The picture he picked for a computer, by its [`DeskComputer::id`].
    pub(super) fn picture(&self, computer: &str) -> Option<ComputerPicture> {
        self.newer_pictures.get(computer).or_else(|| self.pictures.get(computer)).copied()
    }
    pub(super) fn set_picture(&mut self, computer: String, picture: ComputerPicture) {
        if picture.read_by_older() {
            self.newer_pictures.remove(&computer);
            self.pictures.insert(computer, picture);
        } else {
            self.pictures.insert(computer.clone(), ComputerPicture::Plain);
            self.newer_pictures.insert(computer, picture);
        }
    }
}

impl crate::kept::Rejoin for Marks {
    /// What was read since is kept over what the file held, and so is a main computer chosen since.
    fn rejoin(&mut self, since: Marks) {
        // his picks since, each as he made it, whichever of the two maps it is kept in
        for computer in since.pictures.keys() {
            if let Some(picture) = since.picture(computer) {
                self.set_picture(computer.clone(), picture);
            }
        }
        // names he gave since, and names he took back (kept as empty until written)
        for (computer, name) in since.names {
            self.names.insert(computer, name);
        }
        for (agent, at) in since.upto {
            let mine = self.upto.entry(agent).or_insert(at);
            *mine = (*mine).max(at);
        }
        self.since = self.since.min(since.since);
        if since.main.is_some() {
            self.main = since.main;
        }
    }
}

/// What this file holds, for him when it could not be read.
pub(crate) const READ_WHAT: &str = "What you have read, and your main computer,";
/// What a save of this file that failed costs him.
pub(crate) const READ_LOST: &str = "What you have read, your main computer and its picture are not kept if the app closes.";
impl ReadMarks {
    pub(super) fn load(dir: &str) -> Self {
        // nothing read yet, or what was read not known: the count begins now
        let (kept, file, loaded) = crate::kept::File::opened(dir, "read.json", READ_WHAT, READ_LOST);
        ReadMarks { marks: if loaded == airband_io::kept::Loaded::Read { kept } else { Marks::begun() }, file }
    }
    /// Keep them on the device: the save, to write once the desk's lock is let go.
    pub(super) fn keep(&mut self) -> crate::kept::Save {
        self.file.again_as(&mut self.marks, |found| found.unwrap_or_else(Marks::begun));
        self.file.save(&self.marks)
    }
    /// Let go of where he read up to for agents not in `agents`: no computer has them, nor anything they said.
    /// The save, when any was let go.
    pub(super) fn keep_only(&mut self, agents: &HashSet<String>) -> Option<crate::kept::Save> {
        let had = self.marks.upto.len();
        // his own lines and those of no agent are read up to under no agent's id, which always stays
        self.marks.upto.retain(|agent, _| agent.is_empty() || agents.contains(agent));
        (self.marks.upto.len() < had).then(|| self.keep())
    }
    pub(super) fn unread(&self, m: &ChatMessage) -> bool {
        !m.his && !m.fyi && m.at > self.marks.upto.get(m.agent.as_deref().unwrap_or_default()).copied().unwrap_or(self.marks.since)
    }
}
#[uniffi::export]
impl Desk {
    /// Make one of his computers the main one, by its [`DeskComputer::id`]: where his words go when nothing
    /// says which computer they are for. Kept on the device.
    pub fn set_main_computer(&self, computer: String) {
        let lost = {
            let mut state = self.shared.state.lock().unwrap();
            state.read.marks.main = Some(StationId::new(computer));
            state.read.keep()
        };
        if let Some(lost) = lost.write(self.shared.chooser.kind()) {
            self.shared.host.note(lost, NoteLevel::Error);
        }
        self.shared.host.changed();
    }

    /// Call one of his computers, by its [`DeskComputer::id`], by this name on this device from now on, wherever
    /// it is named. An empty name gives it back its own.
    pub fn rename_computer(&self, computer: String, name: String) {
        let lost = {
            let mut state = self.shared.state.lock().unwrap();
            state.read.marks.names.insert(computer, name.trim().to_string());
            state.read.keep()
        };
        if let Some(lost) = lost.write(self.shared.chooser.kind()) {
            self.shared.host.note(lost, NoteLevel::Error);
        }
        self.shared.host.changed();
    }

    /// Draw one of his computers, by its [`DeskComputer::id`], with this picture from now on, whatever its shape.
    pub fn set_computer_picture(&self, computer: String, picture: ComputerPicture) {
        let lost = {
            let mut state = self.shared.state.lock().unwrap();
            state.read.marks.set_picture(computer, picture);
            state.read.keep()
        };
        if let Some(lost) = lost.write(self.shared.chooser.kind()) {
            self.shared.host.note(lost, NoteLevel::Error);
        }
        self.shared.host.changed();
    }

    /// Open or close the list of his agents: by its button, or a swipe from the edge on the view of everyone.
    pub fn show_agents(&self, open: bool) {
        let mut state = self.shared.state.lock().unwrap();
        state.agents_open = open;
        // its order is worked out afresh each time it opens, then kept while it is open
        state.listed_as = None;
        drop(state);
        self.shared.host.changed();
    }

    /// The agent he now looks at has its newest lines asked of its computer ([`Radio::catch_up`]), so its chat
    /// holds its last words even when the others have said far more since than the phone keeps of them all.
    fn fetch_agents_lines(&self) {
        let (id, radio) = {
            let state = self.shared.state.lock().unwrap();
            let Some(id) = state.focus.agent.clone() else { return };
            let Some(computer) = state.with_agent(&id).filter(|c| c.online) else { return };
            (id, computer.radio.clone())
        };
        let shared = self.shared.clone();
        std::thread::spawn(move || {
            if radio.catch_up(&id).unwrap_or(false) {
                let mut state = shared.state.lock().unwrap();
                if let Some(computer) = state.computers.iter_mut().find(|c| Arc::ptr_eq(&c.radio, &radio)) {
                    computer.messages = radio.history();
                }
                drop(state);
                shared.host.changed();
            }
        });
    }

    /// Look at one team (its room id), one agent (its id), or with neither, everyone. Whatever he was looking at
    /// before is let go, and a turn he is in the middle of goes to the agent he looks at now, when he looks at
    /// one (back to everyone's, it goes where it went). The next [`Desk::view`] shows it.
    pub fn look(&self, room: Option<String>, agent: Option<String>) {
        let named = {
            let mut state = self.shared.state.lock().unwrap();
            let made = state.focus.made.clone();
            // a notification names the room its team had before teams were keyed
            let room = room.filter(|r| !r.is_empty()).map(|r| state.room_now(&r).unwrap_or(r));
            let agent = agent.filter(|a| !a.is_empty());
            // he looks somewhere else: a message opened from a notification is no longer what he is on, and the
            // message he picked may no longer be in view. Looking again where he is changes nothing of it
            let moved = (&state.focus.room, &state.focus.agent) != (&room, &agent);
            // only a chat that names an agent takes what he is saying: back to everyone's or a team's, it keeps going
            // to whoever it went to
            let named = moved && agent.is_some();
            if moved {
                state.keep_named();
                state.set_picked(None);
            }
            state.focus = Focus { room, agent, made };
            state.opening = None;
            // he picked from the list of his agents: it has done its job
            state.agents_open = false;
            named
        };
        // he opens another agent's chat while he talks: what he is saying goes there
        if named {
            self.shared.aim_turn_here();
        }
        super::agent_menu::due(&self.shared);
        self.fetch_agents_lines();
        self.shared.host.changed();
    }

    /// What he is looking at ([`Desk::look`]) is in front of him: the messages it shows are read. What agents
    /// he is not looking at have said stays unread. Nothing while the chat is not in front of him. Call it
    /// before [`Desk::view`], each time the screen is drawn.
    pub fn shown(&self) {
        // asked of the host before the lock is taken: a host may ask the desk anything while it answers
        let watching = self.shared.host.watching();
        let lost = {
            let mut state = self.shared.state.lock().unwrap();
            state.keep_focus();
            if !watching {
                return;
            }
            let (room, agent) = (state.focus.room.clone(), state.focus.agent.clone());
            let all = state.merged();
            let mut moved = false;
            for m in all.iter().filter(|m| room.as_ref().is_none_or(|r| m.room == *r) && agent.as_ref().is_none_or(|a| m.agent.as_ref() == Some(a))) {
                if state.read.unread(m) {
                    state.read.marks.upto.insert(m.agent.clone().unwrap_or_default(), m.at);
                    moved = true;
                }
            }
            moved.then(|| state.read.keep())
        };
        // written and told once the screen's state is let go: the host may ask for a view again when told
        if let Some(lost) = lost.and_then(|s| s.write(self.shared.chooser.kind())) {
            self.shared.host.note(lost, NoteLevel::Error);
        }
    }

    /// What to show, for what he is looking at ([`Desk::look`]): one team, one agent, or everything. Changes
    /// nothing: what it shows is marked read by [`Desk::shown`].
    pub fn view(&self) -> DeskView {
        let mut view = self.view_now();
        self.looking(&mut view);
        // the colours and the tile, kept where the app's extensions read them, as this view has them
        let paired = view.stations.iter().map(|s| s.id.clone()).collect();
        (view.tile, view.badge) = self.keep_shared(&view.colours, &view.waiting_on_you, paired);
        view
    }
}

/// How many agents wait on him on each computer of his that has answered since the app started: the ones he
/// has not put away whose state is [`AgentState::Asking`], as the list of his agents shows them.
fn waiting_on_you(state: &State) -> HashMap<String, u32> {
    state
        .computers
        .iter()
        .filter(|s| !s.is_demo() && s.answered_at.is_some())
        .map(|s| (s.id().to_string(), s.agents.iter().filter(|a| !a.archived && !a.hidden && a.reports_to.is_none() && a.state == AgentState::Asking).count().try_into().unwrap_or(u32::MAX)))
        .collect()
}

/// How many of the last lines of everyone's chat are drawn behind a team's or an agent's as he swipes back.
const BEHIND_SHOWN: usize = 12;

impl Desk {
    fn view_now(&self) -> DeskView {
        // before the state is held: the choices ask the host for its keys
        let settings = self.settings_shown();
        let backup = self.shared.senses.ears.has_backup();
        let mic_readying = self.shared.chooser.mic_readying().map(|r| if backup { r.with_backup() } else { r });
        let mic_opens = !self.shared.mic_waits();
        let mut state = self.shared.state.lock().unwrap();
        let (room, agent) = (state.focus.room.clone(), state.focus.agent.clone());
        let all = state.merged();
        let mut unread_from: HashMap<&str, u32> = HashMap::new();
        let mut unread_in: HashMap<&str, u32> = HashMap::new();
        for m in all.iter().filter(|m| state.read.unread(m)) {
            *unread_from.entry(m.agent.as_deref().unwrap_or_default()).or_default() += 1;
            *unread_in.entry(m.room.as_str()).or_default() += 1;
        }
        // the ones he hid, and the ones he put away, are each listed apart, and left out of everything else
        let (hidden, followed): (Vec<&ChatAgent>, Vec<&ChatAgent>) = state.everyone().into_iter().partition(|a| a.hidden);
        let (archived, followed): (Vec<&ChatAgent>, Vec<&ChatAgent>) = followed.into_iter().partition(|a| a.archived);
        // a worker of an agent team is its lead's: left out of the list and the chips, and its lines out of the
        // chat of everyone and its team's, as one put away is. Its own chat opens as any other's
        let (workers, agents): (Vec<&ChatAgent>, Vec<&ChatAgent>) = followed.into_iter().partition(|a| a.reports_to.is_some());
        let put_away: HashSet<&str> = archived.iter().chain(hidden.iter()).chain(workers.iter()).map(|a| a.id.as_str()).collect();
        // his own messages belong to the room or agent they went to
        let here = |m: &ChatMessage, room: Option<&String>, agent: Option<&String>| {
            let about = |id: &String| agent.is_none_or(|a| id == a) && room.is_none_or(|r| agents.iter().any(|x| x.id == *id && x.room == *r));
            // what one he put away said is in its own chat alone
            let from_archived = m.agent.as_deref().is_some_and(|a| put_away.contains(a)) && agent != m.agent.as_ref();
            // in a room, his words said there too, by the room they were sent from: on their way they are for
            // nobody yet, until his computer works out who
            if m.his { (room.is_none() && agent.is_none()) || m.to_agents.iter().any(about) || (agent.is_none() && room.is_some_and(|r| m.room == *r)) } else {
                // an agent's chat has what it said, and what another agent of his said to it: both sides of a
                // conversation between two of his agents show in each one's chat
                let to_it = |a: &String| m.to_agents.contains(a);
                !from_archived && (agent.is_some_and(to_it) || room.is_none_or(|r| m.room == *r)) && agent.is_none_or(|a| m.agent.as_ref() == Some(a) || to_it(a))
            }
        };
        // a question his answer to is on its way is answered: the card and his answer change together, once
        let answering = state.answering();
        // a message between agents on two computers: in the chat of each agent it is about, and their teams'
        let worker_ids: HashSet<&str> = workers.iter().chain(&archived).chain(&hidden)
            .filter(|a| a.reports_to.is_some()).map(|a| a.id.as_str()).collect();
        // Pre-index own non-peer answers for the focused agent once, avoiding an O(M^2) scan per peer message.
        let own_answer_times: Vec<u64> = match agent.as_deref() {
            Some(a) => all
                .iter()
                .filter(|x| x.peer.is_none() && !x.his && !x.fyi && x.agent.as_deref() == Some(a))
                .map(|x| x.at)
                .collect(),
            None => Vec::new(),
        };
        let shown = |m: &ChatMessage, room: Option<&String>, agent: Option<&String>| match &m.peer {
            Some(p) => {
                // A tower can supply only its half of the exchange. Either end can still identify a worker,
                // even when the writer's own copy is already shown as its normal answer.
                let reader = m.reader.as_ref().and_then(|r| r.agent.as_ref());
                let participants = || p.agents.iter().chain(&m.writer.agent).chain(reader);
                // What an agent answered another agent is its own line too, and that line is a note kept out
                // of its chat unless it was a result for him. Its chat then has the answer as this line, so
                // both sides of the exchange are in the chat of each agent.
                let answered_here = |a: &String| {
                    p.writer.as_ref() == Some(a)
                        && !own_answer_times.iter().any(|&t| t.abs_diff(m.at) <= OWN_ANSWER_WITHIN)
                };
                if p.agents.is_empty() {
                    false // the author's own answer is already in its chat
                } else if let Some(a) = agent {
                    p.agents.contains(a) || reader == Some(a) || (p.writer.is_none() && m.writer.agent.as_ref() == Some(a)) || answered_here(a)
                } else {
                    !participants().chain(&p.writer).any(|id| worker_ids.contains(id.as_str()))
                        && room.is_none_or(|r| m.room == *r || agents.iter().any(|x| x.room == *r && participants().any(|a| a == &x.id)))
                }
            }
            None => !m.fyi && here(m, room, agent),
        };
        // Walk back from the newest so old messages outside the screen's window are never cloned.
        let opened = |m: &ChatMessage| m.clone().opened(state.is_open(&m.id) && !answering.contains(&m.id));
        let is_shown = |i: usize| shown(&all[i], room.as_ref(), agent.as_ref());
        // While he reads further back ([`Desk::reading_back`]) the lines are counted from the newest there was
        // when he scrolled away, and what came since is carried after them: the chat's first line stays its
        // first line, so nothing leaves the top of it and moves what he is reading.
        let from = state.reading_from.as_deref().and_then(|id| all.iter().position(|m| m.id.as_str() == id)).filter(|&at| is_shown(at));
        let mut newest: Vec<usize> = Vec::new();
        let (mut since, mut counted, mut full) = (from.is_some(), 0, false);
        for i in (0..all.len()).rev().filter(|&i| is_shown(i)) {
            if since && Some(i) <= from {
                since = false;
            }
            if (since && newest.len() == FEED_SINCE) || (!since && counted == FEED_SHOWN) {
                full = true;
                break;
            }
            if !since {
                counted += 1;
            }
            newest.push(i);
        }
        let mut feed: Vec<_> = newest.iter().rev().map(|&i| opened(&all[i])).collect();
        if let Some(agent) = agent.as_ref() {
            where_taken(&mut feed, agent);
        }
        // Older than those and still in the chat, before them and in their order:
        // - what waits on him still (a question, a request for leave, a turn that failed): the number on the icon
        //   counts its agent for as long as it waits, so he can always get to it and answer it or put it away;
        // - a line he opened (one found by searching), with what was said on either side of it and nothing of
        //   what was said between.
        // Only when there are older lines at all. Of everything kept, few lines wait on him and one is opened:
        // those are picked out first, and only they are asked whether this chat shows them, so a long history
        // costs a look at each line and no more, every time the screen is drawn again.
        let before = if full { newest.last().copied().unwrap_or(0) } else { 0 };
        let mut older: Vec<usize> = (0..before).filter(|&i| all[i].needs_you && state.is_open(&all[i].id) && !answering.contains(&all[i].id) && is_shown(i)).collect();
        if let Some(at) = state.opening.as_ref().and_then(|o| all[..before].iter().position(|m| m.id == o.message)).filter(|&at| is_shown(at)) {
            let each = airband_core::radio::wire::AroundQuery::EACH_SIDE as usize;
            older.extend((0..at).rev().filter(|&i| is_shown(i)).take(each));
            older.extend((at..before).filter(|&i| is_shown(i)).take(each + 1));
            older.sort_unstable();
            older.dedup();
        }
        if !older.is_empty() {
            let mut first: Vec<_> = older.into_iter().map(|i| opened(&all[i])).collect();
            first.append(&mut feed);
            feed = first;
        }
        // what the notifications brought while the app was away, in their words until the chat has it
        feed.extend(brought(&state, &all).into_iter().filter(|m| here(m, room.as_ref(), agent.as_ref())));
        // the message he opened from its notification, in the notification's words until the chat has it
        feed.extend(state.opening.as_ref().and_then(|o| stand_in(&state, &all, o)));
        // what he sent that his computer's chat does not have yet, as it will show there, under its own id
        feed.extend(on_its_way(&state, &agents).into_iter().filter(|m| here(m, room.as_ref(), agent.as_ref())));
        // the chat of every agent, the way back from one team or agent: its end, drawn behind as he swipes back
        let behind: Vec<ChatMessage> = if room.is_none() && agent.is_none() {
            Vec::new()
        } else {
            let pending = on_its_way(&state, &agents);
            let mut behind: Vec<_> = pending.into_iter().rev().chain(
                all.iter().rev().filter(|m| shown(m, None, None)).map(opened)
            ).take(BEHIND_SHOWN).collect();
            behind.reverse();
            behind
        };
        let line_index = AgentLineIndex::build(&state, &all);
        let rooms = rooms(&state, &agents, &line_index, &unread_from, &unread_in);
        let listed = listed(&rooms);
        // the list just opened: the order it is shown in now is the one it keeps while it is open
        let keep: Option<Vec<(String, Vec<String>)>> = (state.agents_open && state.listed_as.is_none()).then(|| listed.iter().map(|r| (r.id.clone(), r.members.iter().map(|m| m.id.clone()).collect())).collect());
        // only for the one agent he is looking at alone: from anywhere else it is never clear whom it stops
        let stoppable = agent.as_ref().and_then(|a| rooms.iter().flat_map(|r| r.members.iter()).find(|m| m.can_stop && m.id == *a)).cloned();
        let stopping = state.stopping.as_ref().and_then(|id| stop_ask(&state, &agents, id));
        let agent_menu = state.agent_menu(&rooms);
        let team_menu = state.team_menu(&rooms);
        let pinned = state.pinned(&rooms);
        let archived: Vec<DeskArchived> = archived.iter().map(|a| DeskArchived { id: a.id.clone(), callsign: a.callsign.clone(), badge: a.badge.clone() }).collect();
        let hidden: Vec<DeskArchived> = hidden.iter().map(|a| DeskArchived { id: a.id.clone(), callsign: a.callsign.clone(), badge: a.badge.clone() }).collect();
        let mut reported = reports(&agents, &workers, &state.leads);
        // the agents in what he is looking at that are in this state, each with its team's colour
        let in_state = |state: AgentState, one: Option<&String>| -> Vec<DeskWorker> {
            rooms
                .iter()
                .filter(|r| room.as_ref().is_none_or(|x| r.id == *x))
                .flat_map(|r| r.members.iter().map(move |m| (r.colour, m)))
                .filter(|(_, m)| m.state == state && one.is_none_or(|a| m.id == *a))
                .map(|(colour, m)| DeskWorker { id: m.id.clone(), callsign: m.callsign.clone(), badge: m.badge.clone(), colour, doing: m.doing.clone(), subagents: m.subagents, managed: false })
                .collect()
        };
        let mut working = in_state(AgentState::Working, agent.as_ref());
        // The reports list already places each worker once, even a worker of a worker.
        // Count it with its lead's team even when the lead is idle. In its own chat show just it.
        for report in &mut reported {
            let Some(a) = workers.iter().find(|a| a.id == report.id) else { continue };
            report.agent_card = card_of(&state, a, &line_index);
            if report.state != AgentState::Working {
                continue;
            }
            let team = report.under.as_ref().and_then(|id| agents.iter().find(|lead| lead.id == *id)).map_or(&a.room, |lead| &lead.room);
            let here = match agent.as_ref() {
                Some(id) => id == &a.id || report.under.as_ref() == Some(id),
                None => room.as_ref().is_none_or(|r| r == team),
            };
            if here {
                working.push(DeskWorker { id: a.id.clone(), callsign: a.callsign.clone(), badge: a.badge.clone(), colour: state.colour(team), doing: a.doing.clone(), subagents: a.subagents, managed: true });
            }
        }
        let workers = reported;
        // Top-level named agents (no reports_to) that have no live visible session on any computer's roster,
        // so he can always see them in the list and tap one to wake/start a new conversation.
        let put_away_match = |d: &super::defined::DefinedAgent, a: &ChatAgent| {
            (!d.id.is_empty() && a.defined_id.as_deref() == Some(d.id.as_str()))
                || a.defined_as.as_deref().is_some_and(|n| n.eq_ignore_ascii_case(&d.name))
                || d.agent.as_deref() == Some(a.id.as_str())
        };
        let mut dormant: Vec<super::defined::DefinedAgent> = state
            .defined
            .iter()
            .filter(|d| {
                d.reports_to.is_none()
                    && d.state != super::defined::DefinedState::Refused
                    && !rooms.iter().flat_map(|r| r.members.iter()).any(|m| {
                        (!d.id.is_empty() && m.defined_id.as_deref() == Some(d.id.as_str()))
                            || m.defined_as.as_deref().is_some_and(|n| n.eq_ignore_ascii_case(&d.name))
                            || d.agent.as_deref() == Some(m.id.as_str())
                    })
                    && !state.everyone().iter().any(|a| (a.hidden || a.archived) && put_away_match(d, a))
            })
            .cloned()
            .collect();
        dormant.sort_by_key(|d| d.name.to_lowercase());
        // Inside an agent's own chat, Poke targets just that agent whenever it is live, reachable, and not
        // actively working; in a team or all, it targets every top-level agent there that stopped without finishing.
        let poked = match agent.as_ref() {
            Some(id) => state
                .everyone()
                .into_iter()
                .find(|a| a.id == *id && !a.archived && a.reaches && a.state != AgentState::Working)
                .map(|a| {
                    let team = workers
                        .iter()
                        .find(|w| w.id == a.id)
                        .and_then(|w| w.under.as_ref())
                        .and_then(|lead| agents.iter().find(|x| x.id == *lead))
                        .map_or(&a.room, |lead| &lead.room);
                    DeskWorker {
                        id: a.id.clone(),
                        callsign: a.callsign.clone(),
                        badge: a.badge.clone(),
                        colour: state.colour(team),
                        doing: a.doing.clone(),
                        subagents: a.subagents,
                        managed: a.reports_to.is_some(),
                    }
                })
                .into_iter()
                .collect(),
            None => in_state(AgentState::Stalled, None),
        };
        // the same quick messages from every computer, each once
        let mut quick: Vec<QuickMessage> = Vec::new();
        for q in state.computers.iter().flat_map(|s| s.quick.iter()) {
            if !quick.iter().any(|have| have.label == q.label && have.text == q.text) {
                quick.push(q.clone());
            }
        }
        let tools = crate::services::coding_tools();
        let used: Vec<crate::services::CodingTool> = self.shared.chooser.tools().iter().filter_map(|id| tools.iter().find(|t| t.id == *id).cloned()).collect();
        let banners = if state.calling { rooms.iter().flat_map(|r| r.members.iter()).filter(|m| m.state == AgentState::Asking).map(|m| DeskBanner { agent: m.id.clone(), callsign: m.callsign.clone(), badge: m.badge.clone(), line: if m.question.is_empty() { tap_to_answer(self.shared.chooser.kind()) } else { m.question.clone() } }).collect() } else { Vec::new() };
        let latest = feed.iter().rev().find(|m| m.his).filter(|m| !m.queued && !m.held_there && (m.sending || !m.to.is_empty())).map(|m| DeskLatest { message: m.id.clone(), read_at: m.seen, sending: m.sending });
        let composer = super::compose::composer(&state, &all, &rooms, &listed, &agents, self.shared.chooser.kind());
        let whole = feed.iter().filter_map(|m| state.whole.get(&m.id).map(|w| (m.id.clone(), w.clone()))).collect();
        let view = DeskView {
            mic: state.mic_shown(),
            calling: state.calling,
            banners,
            latest,
            opening: state.opening.as_ref().map(|o| opening_state(&state, &all, o)),
            focus: DeskFocus { room: room.clone(), agent: agent.clone() },
            stoppable,
            stopping,
            agent_menu,
            team_menu,
            archived,
            hidden,
            workers,
            dormant,
            poking: super::poke::poking(&state),
            behind,
            agents_open: state.agents_open,
            listed,
            whole,
            videos: state.videos.clone(),
            files: state.files.clone(),
            working,
            live: if state.live_open { state.live.shown(&state, room.as_deref(), agent.as_deref()) } else { Vec::new() },
            new_agent: NewAgentDefaults { computer: (state.computers.len() == 1).then(|| state.computers[0].id().to_string()), tool: (used.len() == 1).then(|| used[0].clone()) },
            tools: used,
            cannot_reach: cannot_reach(&state),
            update: to_update(&state),
            colours: state.colours.all(),
            paired: !state.computers.is_empty(),
            online: state.computers.iter().any(|s| s.online),
            connecting: !state.computers.iter().any(|s| s.online) && state.computers.iter().any(|s| !s.tried),
            no_agents: rooms.is_empty() && state.computers.iter().any(|s| s.online) && state.computers.iter().all(|s| s.tried),
            demo: state.computers.iter().any(Computer::is_demo),
            near: !state.computers.iter().any(Computer::is_demo) && state.computers.iter().any(|s| s.online) && state.computers.iter().filter(|s| s.online).all(|s| s.radio.near()),
            unreachable: unreachable(&state),
            poked,
            feed,
            rooms,
            pinned,
            unread: unread_from.values().sum(),
            several_computers: state.computers.len() > 1,
            waiting_on_you: waiting_on_you(&state),
            unread_elsewhere: {
                // the team he is in: the one he picked, or the one of the agent he is looking at
                let team = room.clone().or_else(|| agent.as_ref().and_then(|id| agents.iter().find(|a| a.id == *id)).map(|a| a.room.clone()));
                unread_from.values().sum::<u32>() - team.and_then(|t| unread_in.get(t.as_str()).copied()).unwrap_or(0)
            },
            quick,
            sending: sending(&state, &self.shared.senses.takes, room.as_deref(), agent.as_deref()),
            unstarted: Vec::new(),
            no_way_in: agent.as_ref().and_then(|id| agents.iter().find(|a| a.id == *id)).filter(|a| !a.reaches).map(|a| DeskNoWayIn { agent: a.id.clone(), line: no_way_in(&a.callsign), take_over: a.take_over }),
            takes: takes_shown(&state, &self.shared.senses.takes),
            stations: state.computers.iter().map(|s| state.shown(s)).collect(),
            links: state.computers.iter().map(|c| DeskLink { to_others: c.peer_links.iter().map(peer_line).collect(), ..link_line(c.id().to_string(), c.online, c.radio.link.is_direct(), c.failing_since.map(|t| t.elapsed().as_secs())) }).collect(),
            main_computer: state.main().map(|s| s.id().to_string()),
            // asked only once every computer can be named to him: each is, from its pairing link on
            choose_main: state.computers.len() > 1 && state.main().is_none() && state.computers.iter().all(|s| !state.computer_name(&s.id()).trim().is_empty()),
            // the tray: only what is attached and not yet sent. What went with a message is that message's
            uploads: state.uploads.iter().filter(|u| u.message.is_none()).map(|u| DeskUpload { part: (u.shown.total > 0).then(|| (u.shown.sent as f64 / u.shown.total as f64).min(1.0)), look: u.look.clone(), ..u.shown.clone() }).collect(),
            held: state.uploads.iter().filter(|u| u.message.is_some()).map(|u| u.shown.id.clone()).collect(),
            intents: self.intents_view(&state),
            commands: super::slash::view(&state),
            mentions: super::mention::view(&state),
            asking: state.asking.as_ref().map(|asking| asked(&state, &agents, asking)),
            composer,
            mic_readying,
            mic_opens,
            settings,
            tile: DeskTile::default(),
            badge: None,
            context: None,
            reach: None,
            thread: state.thread.clone(),
            builder: agent.as_deref().and_then(|source| builder_link(&state, &agents, source)),
        };
        if keep.is_some() {
            state.listed_as = keep;
        }
        let mut view = view;
        view.unstarted = super::unstarted::view(&mut state, &view.rooms);
        view
    }
}

/// An Agent Builder chat started from `source`: ready to open if live on the roster, else starting while its
/// coding tool boots.
fn builder_link(state: &State, agents: &[&ChatAgent], source: &str) -> Option<DeskBuilderLink> {
    if let Some(live) = agents.iter().find(|a| !a.archived && a.builder_for.as_deref() == Some(source)) {
        return Some(DeskBuilderLink { agent: Some(live.id.clone()), ready: true, name: Some(live.callsign.clone()) });
    }
    if let Some(starting) = state.builders_from.get(source) {
        if let Some(id) = starting.agent.as_deref() {
            if let Some(live) = agents.iter().find(|a| !a.archived && a.id == id) {
                return Some(DeskBuilderLink { agent: Some(live.id.clone()), ready: true, name: Some(live.callsign.clone()) });
            }
            if state.computers.iter().flat_map(|c| c.agents.iter()).any(|a| a.id == id && a.archived) {
                return None;
            }
        }
        return Some(DeskBuilderLink { agent: starting.agent.clone(), ready: false, name: None });
    }
    None
}

#[uniffi::export]
impl Desk {
    /// What was said between him and an agent just before one of its messages, oldest first: the context for
    /// a question, the last [`THREAD_BEFORE`] of it.
    pub fn thread(&self, message_id: String) -> Vec<ChatMessage> {
        let state = self.shared.state.lock().unwrap();
        let Some((computer, m)) = state.message(&message_id) else { return Vec::new() };
        let Some(agent) = m.agent.as_ref() else { return Vec::new() };
        let before: Vec<ChatMessage> = computer.messages.iter().filter(|b| b.seq < m.seq && (b.agent.as_ref() == Some(agent) || (b.his && b.to_agents.contains(agent)))).cloned().collect();
        before[before.len().saturating_sub(THREAD_BEFORE)..].to_vec()
    }
}

/// Each team, in one state for all its agents, with its agents: waiting on him when one of them is (a question
/// open); otherwise working when one of them is, so a team with anyone at work shows at work; then stopped
/// without finishing; then done.
/// The teams for the list of his agents ([`DeskView::listed`]): teams by name, and each team's agents by name, case
/// left aside, so nothing moves while he looks for one. (It was by activity, and he lost his place as agents
/// spoke.)
fn listed(rooms: &[DeskRoom]) -> Vec<DeskRoom> {
    let mut listed: Vec<DeskRoom> = rooms.to_vec();
    for r in listed.iter_mut() {
        r.members.sort_by_cached_key(|m| (m.callsign.to_lowercase(), m.id.clone()));
    }
    listed.sort_by_cached_key(|r| (r.name.to_lowercase(), r.id.clone()));
    listed
}

/// Pre-computed per-agent message and station lookups built in one single reverse pass over `all`,
/// replacing repeated O(M) scans for every agent and worker on every view refresh.
pub(super) struct AgentLineIndex<'a> {
    open_question: HashMap<&'a str, &'a ChatMessage>,
    last_said: HashMap<&'a str, &'a str>,
    last_asked: HashMap<&'a str, &'a str>,
    station_of: HashMap<&'a str, (StationId, bool)>,
    defined_by_id: HashMap<&'a str, &'a super::defined::DefinedAgent>,
    defined_by_name: HashMap<String, &'a super::defined::DefinedAgent>,
}

impl<'a> AgentLineIndex<'a> {
    pub(super) fn build(state: &'a State, all: &'a [ChatMessage]) -> Self {
        let mut open_question = HashMap::new();
        let mut last_said = HashMap::new();
        let mut last_asked = HashMap::new();
        for m in all.iter().rev() {
            if m.his {
                for id in &m.to_agents {
                    last_asked.entry(id.as_str()).or_insert(m.text.as_str());
                }
            } else if let Some(id) = m.agent.as_deref() {
                if m.needs_you {
                    if !open_question.contains_key(id) && state.is_open(&m.id) {
                        open_question.insert(id, m);
                    }
                } else {
                    last_said.entry(id).or_insert(m.text.as_str());
                }
            }
        }
        let mut station_of = HashMap::new();
        for c in &state.computers {
            let cid = c.id();
            for a in &c.agents {
                station_of.entry(a.id.as_str()).or_insert_with(|| (cid.clone(), c.online));
            }
        }
        let mut defined_by_id = HashMap::with_capacity(state.defined.len());
        let mut defined_by_name = HashMap::with_capacity(state.defined.len());
        for d in &state.defined {
            if !d.id.is_empty() {
                defined_by_id.entry(d.id.as_str()).or_insert(d);
            }
            defined_by_name.entry(d.name.to_lowercase()).or_insert(d);
        }
        Self { open_question, last_said, last_asked, station_of, defined_by_id, defined_by_name }
    }
}

pub(super) fn rooms(state: &State, agents: &[&ChatAgent], index: &AgentLineIndex<'_>, unread_from: &HashMap<&str, u32>, unread_in: &HashMap<&str, u32>) -> Vec<DeskRoom> {
    let rank = |s: AgentState| match s {
        AgentState::Idle => 1,
        AgentState::Stalled => 2,
        AgentState::Working => 3,
        AgentState::Asking => 4,
    };
    let mut rooms: Vec<DeskRoom> = Vec::new();
    let several_computers = state.computers.len() > 1;
    for a in agents {
        let station_info = index.station_of.get(a.id.as_str());
        let online = station_info.is_some_and(|(_, on)| *on);
        let asked = index.open_question.get(a.id.as_str()).copied();
        let member = DeskMember { defined_as: a.defined_as.clone(), defined_id: a.defined_id.clone(), avatar: super::defined::avatar_version(state, a.defined_id.as_deref(), a.defined_as.as_deref()), pinned: state.pins.has(&a.id), tasks: a.tasks.clone(), take_over: a.take_over, taking_over: state.take_overs.shown(&a.id), tool_name: crate::services::tool_name(&a.harness).unwrap_or_default(), id: a.id.clone(), callsign: a.callsign.clone(), state: a.state, subagents: a.subagents, doing: a.doing.clone(), held: a.held, can_stop: a.stops == Some(true), gives_back: a.gives_back, renames: a.renames && online, archives: online, move_to: Vec::new(), cannot_move: String::new(), move_to_computers: Vec::new(), terminal: a.terminal, ends: a.ends, unread: unread_from.get(a.id.as_str()).copied().unwrap_or(0), question: asked.map(|m| m.text.clone()).unwrap_or_default(), question_id: asked.map(|m| m.id.clone()).unwrap_or_default(), harness: a.harness.clone(), badge: a.badge.clone(), model: a.model.clone().unwrap_or_default(), effort: a.effort.clone().unwrap_or_default(), number: a.number.clone(), station: if several_computers { station_info.map(|(id, _)| id.to_string()) } else { None }, agent_card: DeskAgentCard::default() };
        let member = DeskMember { agent_card: card_of(state, a, index), ..member };
        // what the team is doing is said in the name of whoever is doing it, without the team's own name
        let doing = a.doing.as_ref().map(|d| match Some(a.number.as_str()).filter(|rest| !rest.is_empty()) {
            Some(who) => format!("{who}: {d}"),
            None => d.clone(),
        });
        match rooms.iter_mut().find(|r| r.id == a.room) {
            Some(r) => {
                r.agents += 1;
                r.subagents += a.subagents;
                if rank(a.state) > rank(r.state) {
                    r.state = a.state;
                }
                r.doing = r.doing.take().or(doing);
                r.working |= a.state == AgentState::Working;
                r.members.push(member);
            }
            None => rooms.push(DeskRoom { id: a.room.clone(), name: a.group.clone(), state: a.state, agents: 1, subagents: a.subagents, doing, members: vec![member], unread: unread_in.get(a.room.as_str()).copied().unwrap_or(0), working: a.state == AgentState::Working, colour: state.colour(&a.room) }),
        }
    }
    rooms.sort_by(|a, b| a.name.cmp(&b.name));
    rooms.iter_mut().for_each(|r| r.members.sort_by(|a, b| a.callsign.cmp(&b.callsign)));
    // an agent moves to another team on its own computer, and to a project's team on any computer when its own
    // computer knows projects
    let on: Vec<(String, Vec<Option<String>>)> = rooms.iter().map(|r| (r.id.clone(), r.members.iter().map(|m| m.station.clone()).collect())).collect();
    let projects: HashSet<&str> = agents.iter().filter(|a| a.team_key.is_some()).map(|a| a.room.as_str()).collect();
    let roams: HashSet<&str> = agents.iter().filter(|a| a.folder_key.is_some()).map(|a| a.id.as_str()).collect();
    // his other computers there now, while they may talk to each other: where a session can move to
    let peers = state.intents.now.peers.as_ref().is_some_and(|i| i.wanted);
    let there: Vec<(String, DeskComputer)> = if peers { state.computers.iter().filter(|c| c.online && c.refused.is_none()).map(|c| (c.id().to_string(), state.shown(c))).collect() } else { Vec::new() };
    for r in rooms.iter_mut() {
        let id = r.id.clone();
        for m in r.members.iter_mut() {
            let own = index.station_of.get(m.id.as_str()).map(|(cid, _)| cid.as_str());
            if own.is_some() {
                m.move_to_computers = there.iter().filter(|(c, _)| Some(c.as_str()) != own).map(|(_, shown)| shown.clone()).collect();
            }
            let roaming = roams.contains(m.id.as_str());
            m.move_to = on.iter().filter(|(other, stations)| *other != id && (stations.contains(&m.station) || (roaming && projects.contains(other.as_str())))).map(|(other, _)| other.clone()).collect();
            // other teams are shown and none is on its computer: he is told why it goes to none of them
            if m.move_to.is_empty() && on.len() > 1
                && let Some(computer) = m.station.as_deref()
            {
                m.cannot_move = moves_only_on(&m.callsign, &state.computer_name(&StationId::new(computer)));
            }
        }
    }
    rooms
}

/// An agent's card, from its row and, when it is defined in memory, what the Agents page last found of it.
fn card_of(state: &State, a: &ChatAgent, index: &AgentLineIndex<'_>) -> DeskAgentCard {
    let defined = a
        .defined_id
        .as_deref()
        .and_then(|id| index.defined_by_id.get(id).copied())
        .or_else(|| a.defined_as.as_ref().and_then(|d| index.defined_by_name.get(&d.to_lowercase()).copied()));
    let computer = index.station_of.get(a.id.as_str()).map(|(cid, _)| state.computer_name(cid));
    super::agent_card::card(super::agent_card::Of {
        callsign: &a.callsign,
        badge: &a.badge,
        tool_name: &crate::services::tool_name(&a.harness).unwrap_or_default(),
        model: a.model.as_deref().unwrap_or_default(),
        effort: a.effort.as_deref().unwrap_or_default(),
        computer,
        team: Some(a.group.clone()),
        defined,
        workers: defined.map(|d| super::agent_card::workers_of(&d.name, &state.defined)).unwrap_or_default(),
        avatar: super::defined::avatar_version(state, a.defined_id.as_deref(), a.defined_as.as_deref()),
        // what it is doing while it works; the newest thing it said that is not a question to him; what he last asked it
        doing: a.doing.as_deref().filter(|_| a.state == AgentState::Working),
        said: index.last_said.get(a.id.as_str()).copied(),
        asked: (a.state == AgentState::Working).then(|| index.last_asked.get(a.id.as_str()).copied()).flatten(),
    })
}

/// Why an agent does not move to a team on another computer: its session runs on its own, and a team is one
/// computer's.
pub(super) fn moves_only_on(callsign: &str, computer: &str) -> String {
    format!("{callsign} can only join a team on {computer}.")
}

/// A banner's line for an agent that asked nothing it can show: tapped on a phone, clicked on a computer.
fn tap_to_answer(on: DeviceKind) -> String {
    format!("{} to answer", on.tap_capital())
}

/// What the place he types says of an agent his words cannot reach.
/// The agent he asked to stop, named as the chat shows it and with its computer: nothing once it has left.
fn stop_ask(state: &State, agents: &[&ChatAgent], id: &str) -> Option<DeskStopAsk> {
    let agent = agents.iter().find(|a| a.id == id)?;
    let computer = state.with_agent(id).map(|c| state.computer_name(&c.id()))?;
    Some(DeskStopAsk { agent: id.to_string(), title: format!("Stop {} on {computer}?", agent.callsign), line: "It stops what it is doing now and stays on the radio.".into() })
}

pub(super) fn no_way_in(callsign: &str) -> String {
    format!("airband can\u{2019}t send messages to {callsign}.")
}

/// What is on its way and needs saying: still being tried a while, and what was not delivered, which stays until he lets it go or sends it again and it is. Each is shown where
/// he sent it from, and with any agent it was for: looking at everyone, all of it.
/// Words sent to several computers at once (a tag on agents of each) are one line under one id: shown once,
/// and not at all once the chat has them from one of those computers, unless a copy was not delivered, which
/// is shown so he can send it again or let it go, with why for every copy that was not.
fn sending(state: &State, takes: &crate::takes::Takes, room: Option<&str>, agent: Option<&str>) -> Vec<DeskOutgoing> {
    let agents = state.everyone();
    let room_of = |id: &str| agents.iter().find(|a| a.id == id).map(|a| a.room.clone());
    let named = |id: &str| agents.iter().find(|a| a.id == id).map(|a| a.callsign.clone()).unwrap_or_else(|| "an agent that has gone".into());
    // the agents it is about: the ones it was for, the question it replies to, and the ones it did not reach
    let about = |o: &Outgoing| -> Vec<String> {
        o.to.iter().cloned()
            .chain(o.sent_from.agent.clone())
            .chain(o.re.as_deref().and_then(|id| state.message(id)).and_then(|(_, m)| m.agent.clone()))
            .chain(o.undelivered.iter().flat_map(|u| u.missed().into_iter().map(|m| m.agent.to_string())))
            .collect()
    };
    let here = |o: &Outgoing| match (room, agent) {
        (None, None) => true,
        (_, Some(a)) => about(o).iter().any(|x| x == a),
        (Some(r), None) => o.sent_from.room.as_deref() == Some(r) || about(o).iter().any(|x| room_of(x).as_deref() == Some(r)),
    };
    let mut shown: Vec<(Outgoing, Vec<String>)> = Vec::new();
    // only what is still waiting: one that has gone (landing) is neither being tried nor undelivered, and its
    // line in the chat stands for it until the chat has it
    let waiting = state.computers.iter().flat_map(|s| s.radio.unsent());
    // one handed over is in the chat already, as his line, and shown there as held or not
    // one on its way is in the feed already, as it will be in the chat ([`on_its_way`]): here is only one that
    // was not delivered, with what he can do about it, and one whose tries have gone on a while, with how they
    // go (which leaves `on_its_way` while shown here so it is never drawn twice)
    for o in waiting.filter(|o| (o.undelivered.is_some() || super::records::still_trying(o)) && here(o)) {
        let why = o.undelivered.is_some().then(|| crate::outbox::not_delivered_why(&o, &named));
        match shown.iter_mut().find(|(have, _)| have.id == o.id) {
            // the copy not delivered is the one he has to act on, and every such copy says why
            Some((have, whys)) => {
                if let Some(why) = why.filter(|w| !whys.contains(w)) {
                    whys.push(why);
                }
                if have.undelivered.is_none() && o.undelivered.is_some() {
                    *have = o;
                }
            }
            None => shown.push((o, why.into_iter().collect())),
        }
    }
    shown
        .iter()
        .map(|(o, whys)| {
            // the agent it did not reach for want of a way in, when its computer can take it over
            let take_over = o.undelivered.iter().flat_map(|u| u.missed()).filter(|m| m.why == airband_core::radio::NotReachable::NoWayIn).map(|m| m.agent.to_string()).find(|id| agents.iter().any(|a| a.id == *id && a.take_over));
            let not_delivered = o.undelivered.is_some().then(|| format!("Not delivered. {}", whys.join(" ")).trim_end().to_string());
            let pick = matches!(o.undelivered, Some(crate::NotDelivered::WhoFor { .. } | crate::NotDelivered::Elsewhere { .. }));
            DeskOutgoing { recording: takes.kept(&o.id), not_delivered, take_over, pick, pictures: super::uploads::looks_of(state, &o.id, &[]).unwrap_or_default(), files: super::uploads::files_of(state, &o.id).unwrap_or_default(), ..DeskOutgoing::from(o) }
        })
        // words waiting for a file of theirs that did not get there: not delivered, with why, to try again
        .chain(state.after_files.iter().filter(|w| here(&w.out)).filter_map(|w| {
            let not_delivered = super::uploads::why_held(state, &w.id)?;
            Some(DeskOutgoing { recording: takes.kept(&w.id), not_delivered: Some(not_delivered), pictures: super::uploads::looks_of(state, &w.id, &[]).unwrap_or_default(), files: super::uploads::files_of(state, &w.id).unwrap_or_default(), ..DeskOutgoing::from(&w.out) })
        }))
        .collect()
}

/// What he sent that is on its way and his computers' chats do not have yet, each as his line in the chat will
/// be, under the same id: the chat's own line takes its place when it comes, and nothing moves. One not
/// delivered, or still being tried long enough to show in [`DeskView::sending`], is not here so the chat never
/// draws two bubbles for the same message.
fn on_its_way(state: &State, agents: &[&ChatAgent]) -> Vec<ChatMessage> {
    let in_chat = |id: &str| state.computers.iter().any(|s| s.messages.iter().any(|m| m.id == id));
    let mut seen: Vec<String> = Vec::new();
    let waiting = state.computers.iter().flat_map(|s| {
        s.radio.unsent().into_iter().map(|o| (o, true)).chain(
            s.landing.iter().filter(|(_, at)| at.elapsed() < super::LANDING).map(|(o, _)| (o.clone(), false)),
        )
    });
    let mut out: Vec<ChatMessage> = Vec::new();
    for (o, in_outbox) in waiting {
        let in_sending = o.undelivered.is_some() || (in_outbox && super::records::still_trying(&o));
        if seen.contains(&o.id) {
            // a copy of it for another computer: one shown in `sending` wins, so it is not also drawn in the feed
            if in_sending {
                out.retain(|m| m.id != o.id);
            }
            continue;
        }
        seen.push(o.id.clone());
        if in_sending || in_chat(&o.id) {
            continue;
        }
        // to the agents he picked, the one he was looking at, or the agent whose question he is answering
        let to_agents: Vec<String> = if o.to.is_empty() {
            o.sent_from.agent.clone()
                .or_else(|| o.re.as_deref().and_then(|id| state.message(id)).and_then(|(_, m)| m.agent.clone()))
                .into_iter().collect()
        } else {
            o.to.clone()
        };
        out.push(his_line(state, agents, &o.id, o.at, o.shown(), to_agents, o.sent_from.room.clone()));
    }
    // words waiting for his files to get there: his line all the same, with the files as they look on the phone.
    // One whose file did not get there is not delivered, in [`DeskView::sending`]
    for w in state.after_files.iter().filter(|w| super::uploads::why_held(state, &w.id).is_none()) {
        if seen.contains(&w.id) || in_chat(&w.id) {
            continue;
        }
        seen.push(w.id.clone());
        let o = &w.out;
        let to_agents: Vec<String> = if o.to.is_empty() {
            o.sent_from.agent.iter().filter(|_| o.re.is_none()).cloned()
                .chain(o.re.as_deref().and_then(|id| state.message(id)).and_then(|(_, m)| m.agent.clone()))
                .collect()
        } else {
            o.to.clone()
        };
        out.push(his_line(state, agents, &o.id, o.at, o.shown(), to_agents, o.sent_from.room.clone()));
    }
    // voice turns he tapped Send on whose words are still being finalized by the listening engine: shown inline
    // under the take's id so the chat transitions smoothly into the outbox line without blocking the mic bar
    for f in &state.finalizing {
        if seen.contains(&f.take) || in_chat(&f.take) {
            continue;
        }
        seen.push(f.take.clone());
        let to_agents: Vec<String> = if let Some(a) = &f.aim.agent {
            vec![a.clone()]
        } else if let Some(re) = &f.aim.re {
            state.message(re).and_then(|(_, m)| m.agent.clone()).into_iter().collect()
        } else {
            Vec::new()
        };
        let shown = if f.text.trim().is_empty() { "Transcribing\u{2026}".into() } else { f.text.clone() };
        out.push(his_line(state, agents, &f.take, f.at, shown, to_agents, f.aim.room.clone()));
    }
    out.sort_by_key(|m| m.at);
    out
}

/// His line, before his computer's chat has it, as it will be when it does.
fn his_line(state: &State, agents: &[&ChatAgent], id: &str, at: u64, text: String, to_agents: Vec<String>, room: Option<String>) -> ChatMessage {
    let named: Vec<&&ChatAgent> = to_agents.iter().filter_map(|id| agents.iter().find(|a| a.id == *id)).collect();
    let one = (named.len() == 1).then(|| named[0]);
    ChatMessage {
        seq: u64::MAX,
        id: id.to_string(),
        at,
        from: String::new(),
        his: true,
        group: String::new(),
        team: String::new(),
        // the room it was said in, as that room is now
        room: room.map(|r| state.room_now(&r).unwrap_or(r)).unwrap_or_default(),
        to: named.iter().map(|a| a.callsign.clone()).collect(),
        to_agents,
        needs_you: false,
        fyi: false,
        stalled: false,
        marks: Vec::new(),
        text,
        long: false,
        queued: false,
        held_there: false,
        seen: None,
        options: Vec::new(),
        recommended: None,
        multiple: false,
        permission: false,
        always: None,
        pictures: super::uploads::looks_of(state, id, &[]).unwrap_or_default(),
        files: super::uploads::files_of(state, id).unwrap_or_default(),
        links: Vec::new(),
        agent: None,
        station: None,
        computer_name: None,
        open: false,
        badge: one.map(|a| a.badge.clone()).unwrap_or_default(),
        colour: one.and_then(|a| state.colours.of(&a.room)),
        read: None,
        own_session: false,
        answer_apart: false,
        news: false,
        sending: true,
        peer: None,
        writer: ChatWho::default(),
        reader: one.map(|a| state.who(a, None)),
        starts: Fold::Folded,
        call: None,
        account: None,
    }
}

/// What he said aloud that is not on its way, each in a line: not heard, being heard again, or heard and not
/// sent. Words in an outbox are shown by it ([`sending`]); words whose outbox is gone (that computer was
/// unpaired) are not sent.
fn takes_shown(state: &State, takes: &crate::takes::Takes) -> Vec<DeskTake> {
    use crate::takes::Stage;
    const NOT_SENT: &str = "Not sent.";
    let waiting = |id: &str| state.computers.iter().any(|s| s.radio.unsent().iter().any(|o| o.id == id));
    takes
        .all()
        .into_iter()
        .filter_map(|t| {
            let line = match &t.stage {
                // heard by itself once the model is ready: nothing went wrong
                Stage::Unheard { why: why @ crate::takes::Unheard::NotReady { .. } } => why.told(),
                Stage::Unheard { why } => format!("Not heard. {}", why.told()),
                Stage::Hearing { .. } => "Listening again.".into(),
                Stage::Unsent { .. } => NOT_SENT.into(),
                Stage::Sent { .. } if !waiting(&t.id) => NOT_SENT.into(),
                Stage::Recording | Stage::Heard { .. } | Stage::Sent { .. } => return None,
            };
            Some(DeskTake { busy: matches!(t.stage, Stage::Hearing { .. }), id: t.id, line })
        })
        .collect()
}

/// What he is told of the computers that cannot be talked to: each that refuses this phone by what it said,
/// and the ones that do not answer as out of reach.
fn cannot_reach(state: &State) -> String {
    let several = state.computers.len() > 1;
    let refusing: Vec<String> = state
        .computers
        .iter()
        .filter(|c| c.tried && !c.online)
        .filter_map(|c| {
            let why = c.refused.as_ref()?;
            let name = state.computer_name(&c.id());
            // which side to update is said from its type, with the computer's name
            Some(match why {
                crate::link::LinkError::NoCommonVersion(Some(older)) => Update::of(*older).said(&name),
                _ if several => format!("{name}: {}", why.said()),
                _ => why.said(),
            })
        })
        .collect();
    let silent: Vec<String> = state.computers.iter().filter(|c| c.tried && !c.online && c.refused.is_none()).map(|c| state.computer_name(&c.id())).collect();
    let silent = match (several, silent.is_empty()) {
        (_, true) if !refusing.is_empty() => None,
        (true, false) => Some(format!("Can\u{2019}t reach {}.", silent.join(", "))),
        _ => Some(crate::UNREACHED.to_string()),
    };
    refusing.into_iter().chain(silent).collect::<Vec<_>>().join(" ")
}

/// Which of his computers cannot be reached, and whether another still can. Nothing while none has answered and
/// one is still being asked for the first time: that is connecting, not out of reach.
fn unreachable(state: &State) -> DeskUnreachable {
    let away: Vec<String> = state.computers.iter().filter(|c| c.tried && !c.online).map(|c| state.computer_name(&c.id())).collect();
    let connecting = state.computers.iter().any(|c| !c.tried);
    match (away.is_empty(), state.computers.iter().any(|c| c.online)) {
        (true, _) => DeskUnreachable::Reached,
        (false, true) => DeskUnreachable::SomeAway { computers: away },
        (false, false) if connecting => DeskUnreachable::Reached,
        (false, false) => DeskUnreachable::AllAway { computers: away },
    }
}

/// The computers that cannot talk to this phone until one of the two is updated, and which.
fn to_update(state: &State) -> Vec<DeskUpdate> {
    state
        .computers
        .iter()
        .filter(|c| c.tried && !c.online)
        .filter_map(|c| match c.refused {
            Some(crate::link::LinkError::NoCommonVersion(Some(older))) => Some(DeskUpdate { computer: c.id().to_string(), update: Update::of(older) }),
            _ => None,
        })
        .collect()
}

/// How many messages before a question are shown with it, as what led to it.
const THREAD_BEFORE: usize = 5;

/// How recent an exchange must be (milliseconds) to show in the "Recent" row when not at the front of `choices`.
const RECENT_ASK_MS: u64 = 5 * 60 * 1000;
/// How many leading items in `choices` count as already at the front of the auto list.
const FRONT_ASK_CHOICES: usize = 3;

/// Who his words that reached no agent may be for. Said in a team's room, its agents alone: the tower's guesses
/// among them first, in its order, then the rest of them (a tag reaches anyone else). Said anywhere else, every
/// agent he has, so the one he meant is always there: the tower's guesses first, then the agents of the team he
/// is in, then everyone else. Within each, whoever he last exchanged messages with first. Anyone exchanged with
/// in the last five minutes who is not already at the front of `choices` also appears in `recent`.
fn asked(state: &State, agents: &[&ChatAgent], asking: &Asking) -> DeskAsk {
    asked_at(state, agents, asking, now_ms())
}

fn asked_at(state: &State, agents: &[&ChatAgent], asking: &Asking, now: u64) -> DeskAsk {
    // the room his words were said in, as it is now, when any agent is in it
    let said_in = asking.message.sent_from.room.as_deref().and_then(|r| state.room_now(r)).filter(|r| agents.iter().any(|a| a.room == *r));
    let agents: Vec<&ChatAgent> = agents.iter().copied().filter(|a| said_in.as_ref().is_none_or(|r| a.room == *r)).collect();
    let mut rest: Vec<&ChatAgent> = agents.iter().copied().filter(|a| !asking.guesses.contains(&a.id)).collect();
    let exchanged = |a: &ChatAgent| {
        state
            .computers
            .iter()
            .flat_map(|s| s.messages.iter())
            .filter(|m| (!m.fyi && m.agent.as_deref() == Some(a.id.as_str())) || (m.his && m.to_agents.iter().any(|id| id == &a.id)))
            .map(|m| m.at)
            .max()
            .unwrap_or(0)
    };
    // the team he is in: the one he picked, or the one of the agent he is looking at
    let here = state.focus.room.clone().or_else(|| state.focus.agent.as_ref().and_then(|id| agents.iter().find(|a| a.id == *id)).map(|a| a.room.clone()));
    rest.sort_by_key(|a| (here.as_ref() != Some(&a.room), std::cmp::Reverse(exchanged(a))));
    let guessed = asking.guesses.iter().filter_map(|id| agents.iter().copied().find(|a| a.id == *id));
    let choice_of = |a: &ChatAgent| DeskChoice { id: a.id.clone(), callsign: a.callsign.clone(), badge: a.badge.clone(), colour: state.colour(&a.room) };
    let choices: Vec<DeskChoice> = guessed.chain(rest).map(choice_of).collect();
    let front: HashSet<&str> = choices.iter().take(FRONT_ASK_CHOICES).map(|c| c.id.as_str()).collect();
    let mut recent_agents: Vec<(&ChatAgent, u64)> = agents
        .iter()
        .copied()
        .filter(|a| !front.contains(a.id.as_str()))
        .filter_map(|a| {
            let at = exchanged(a);
            (at > 0 && now.saturating_sub(at) <= RECENT_ASK_MS).then_some((a, at))
        })
        .collect();
    recent_agents.sort_by_key(|(_, at)| std::cmp::Reverse(*at));
    let recent: Vec<DeskChoice> = recent_agents.into_iter().map(|(a, _)| choice_of(a)).collect();
    // everyone his computer read it as for that it still has: sent to all of them together
    let all = if asking.all { asking.guesses.iter().filter(|id| state.computer(&asking.at).is_some_and(|c| c.agents.iter().any(|a| a.id == **id))).count() } else { 0 };
    DeskAsk {
        all: if all > 1 { u32::try_from(all).unwrap_or(u32::MAX) } else { 0 },
        text: asking.message.shown(),
        choices,
        recent,
    }
}

/// What the screens show, when it is different from what the host was last given ([`Desk::update`]), so the
/// host draws it then and at no other time. Everything on them is in the view: the chat, and while a screen of
/// choices is open what it chooses among ([`DeskView::settings`]), how far the listening is from ready, and
/// the tile's counts.
#[derive(Debug, Clone, uniffi::Record)]
pub struct DeskChange {
    /// The screens ([`Desk::view`]), when anything on them changed.
    pub view: Option<DeskView>,
}

#[uniffi::export]
impl Desk {
    /// What has changed on the screens since the host last asked: the host asks when it is told something
    /// changed ([`DeskHost::changed`]), and draws only when it is given something. The first time, it is given
    /// everything. Whatever the host draws, it draws from this, so the core alone says what changed.
    pub fn update(&self) -> DeskChange {
        let view = self.view();
        let mut given = self.shared.given.lock().unwrap();
        DeskChange { view: newer(&mut given, view) }
    }
}

/// `now`, when it is not what was last given, which it becomes.
fn newer<T: PartialEq + Clone>(given: &mut Option<T>, now: T) -> Option<T> {
    (given.as_ref() != Some(&now)).then(|| {
        *given = Some(now.clone());
        now
    })
}

/// The workers, each under the row of the listed agent at the top of its chain, parents before their own workers.
/// A lead is found by the name in memory it says it has (`defined_as`, 0.9.40 on), else by its session (`leads`,
/// from the Agents page: its name in memory to its session's id), else by its callsign (any case), else not at
/// all: then its workers go under its name, apart.
pub(super) fn reports(listed: &[&ChatAgent], workers: &[&ChatAgent], leads: &HashMap<String, String>) -> Vec<DeskReport> {
    let is = |a: &ChatAgent, lead: &str| match (&a.defined_as, leads.get(&lead.trim().to_lowercase())) {
        // the name it says it has in memory (0.9.40 on)
        (Some(name), _) => name.trim().eq_ignore_ascii_case(lead.trim()),
        (None, Some(id)) => a.id == *id,
        (None, None) => a.callsign.trim().eq_ignore_ascii_case(lead.trim())
            || (!a.number.trim().is_empty() && a.number.trim().eq_ignore_ascii_case(lead.trim())),
    };
    // the name in memory each listed agent and worker goes by, as its workers name it
    let names_of = |a: &ChatAgent| -> Vec<String> { workers.iter().filter_map(|w| w.reports_to.clone()).filter(|l| is(a, l)).collect() };
    let mut out = Vec::new();
    let mut placed: HashSet<String> = HashSet::new();
    fn put(names: &[String], under: Option<&str>, depth: u32, workers: &[&ChatAgent], names_of: &dyn Fn(&ChatAgent) -> Vec<String>, out: &mut Vec<DeskReport>, placed: &mut HashSet<String>) {
        let mut mine: Vec<&&ChatAgent> = workers.iter().filter(|w| w.reports_to.as_deref().is_some_and(|l| names.iter().any(|n| n.trim().eq_ignore_ascii_case(l.trim())))).collect();
        mine.sort_by_key(|w| w.callsign.to_lowercase());
        for w in mine {
            if !placed.insert(w.id.clone()) {
                continue;
            }
            out.push(DeskReport { id: w.id.clone(), callsign: w.callsign.clone(), badge: w.badge.clone(), state: w.state, lead: w.reports_to.clone().unwrap_or_default(), under: under.map(Into::into), depth, can_stop: w.stops == Some(true), agent_card: DeskAgentCard::default() });
            let theirs = names_of(w);
            if !theirs.is_empty() {
                put(&theirs, under, depth + 1, workers, names_of, out, placed);
            }
        }
    }
    for a in listed {
        let names = names_of(a);
        if !names.is_empty() {
            put(&names, Some(&a.id), 1, workers, &names_of, &mut out, &mut placed);
        }
    }
    // the rest: their lead is not listed here (on no computer he reaches, or put away), so under its name
    let rest: Vec<&ChatAgent> = workers.iter().copied().filter(|w| !placed.contains(&w.id)).collect();
    let mut apart: Vec<String> = rest.iter().filter_map(|w| w.reports_to.clone()).filter(|l| !rest.iter().any(|w| is(w, l))).collect();
    apart.sort_by_key(|l| l.to_lowercase());
    apart.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
    for lead in apart {
        put(std::slice::from_ref(&lead), None, 1, workers, &names_of, &mut out, &mut placed);
    }
    // a ring of workers reporting to each other: each at the foot
    for w in workers.iter().filter(|w| !placed.contains(&w.id)) {
        out.push(DeskReport { id: w.id.clone(), callsign: w.callsign.clone(), badge: w.badge.clone(), state: w.state, lead: w.reports_to.clone().unwrap_or_default(), under: None, depth: 1, can_stop: w.stops == Some(true), agent_card: DeskAgentCard::default() });
    }
    out
}

/// The words for how the phone reaches a computer: `failing_for`, how long it has not answered, in seconds.
pub(super) fn link_line(computer: String, online: bool, direct: bool, failing_for: Option<u64>) -> DeskLink {
    let line = match (online, direct, failing_for) {
        (true, true, _) => "Reached directly, on your network".to_string(),
        (true, false, _) => "Reached through the relay".to_string(),
        (false, _, Some(s)) if s >= 120 => format!("Not answering for {} min", s / 60),
        (false, _, Some(_)) => "Not answering".to_string(),
        (false, _, None) => "Not reached yet".to_string(),
    };
    DeskLink { computer, line, down: !online && failing_for.is_some(), to_others: Vec::new() }
}

/// How one computer's calls to another go, in words.
pub(super) fn peer_line(l: &airband_core::radio::PeerLink) -> DeskPeerLine {
    use airband_core::radio::LinkWay;
    let (line, down) = match (l.reachable, l.way) {
        (None, _) => ("not called yet".to_string(), false),
        (Some(true), Some(LinkWay::Direct)) => ("directly, on your network".to_string(), false),
        (Some(true), _) => ("through the relay".to_string(), false),
        (Some(false), _) => (match l.error.as_deref().filter(|e| !e.trim().is_empty()) {
            Some(why) => format!("not getting through: {why}"),
            None => "not getting through".to_string(),
        }, true),
    };
    DeskPeerLine { to: l.computer.clone(), line, down }
}

/// In one agent's chat, what he said to it stands where the agent took it: a line still waiting its turn under
/// everything the agent has said since, and one it read late under what it said before reading it. In the order
/// they were written, what an agent says in the turn it was already in reads as its answer to words it has not
/// seen yet.
/// How far apart an agent's own line and the line between agents made of the same answer can be, in ms.
const OWN_ANSWER_WITHIN: u64 = 5_000;

fn where_taken(feed: &mut Vec<ChatMessage>, agent: &str) {
    let own = |m: &ChatMessage| m.his && m.to_agents.len() == 1 && m.to_agents[0] == agent;
    // those still waiting go under all there is, in the order he said them
    let (waiting, mut rest): (Vec<_>, Vec<_>) = std::mem::take(feed).into_iter().partition(|m| own(m) && m.queued);
    let mut i = 0;
    while i < rest.len() {
        let m = &rest[i];
        // one read late goes as far down as the agent's lines written before it took this one
        let past = if own(m) {
            let taken = m.seen.map_or(m.at, |seen| seen.max(m.at));
            rest[i + 1..].iter().take_while(|n| !n.his && n.at < taken).count()
        } else {
            0
        };
        if past > 0 {
            let line = rest.remove(i);
            rest.insert(i + past, line);
        }
        i += 1;
    }
    rest.extend(waiting);
    *feed = rest;
}

#[cfg(test)]
mod where_taken_tests {
    use super::*;
    use crate::desk::tests::msg;

    fn his(id: &str, at: u64, queued: bool, seen: Option<u64>) -> ChatMessage {
        ChatMessage { to_agents: vec!["a".into()], queued, seen, ..msg(id, at, "you", "garden", false) }
    }
    fn ids(feed: &[ChatMessage]) -> Vec<&str> {
        feed.iter().map(|m| m.id.as_str()).collect()
    }

    #[test]
    fn a_line_waiting_its_turn_stays_under_what_the_agent_says_meanwhile() {
        let mut feed = vec![msg("before", 1, "a", "garden", false), his("waiting", 2, true, None), msg("meanwhile", 3, "a", "garden", false), his("second", 4, true, None), msg("still", 5, "a", "garden", false)];
        where_taken(&mut feed, "a");
        assert_eq!(ids(&feed), ["before", "meanwhile", "still", "waiting", "second"]);
    }

    #[test]
    fn a_reply_in_the_same_millisecond_stays_after_the_line_it_answers() {
        let reply = ChatMessage { at: 8, ..msg("reply", 9, "a", "garden", false) };
        let mut feed = vec![his("sent", 8, false, Some(8)), reply];
        where_taken(&mut feed, "a");
        assert_eq!(ids(&feed), ["sent", "reply"]);
    }

    #[test]
    fn a_line_read_late_stands_where_it_was_read_and_one_read_at_once_does_not_move() {
        let mut feed = vec![his("late", 2, false, Some(6)), msg("meanwhile", 3, "a", "garden", false), msg("more", 5, "a", "garden", false), msg("answer", 7, "a", "garden", false), his("at once", 8, false, Some(8)), msg("next", 9, "a", "garden", false)];
        where_taken(&mut feed, "a");
        assert_eq!(ids(&feed), ["meanwhile", "more", "late", "answer", "at once", "next"]);
        // what he said to another agent, or to several, is left where it is
        let mut other = vec![ChatMessage { to_agents: vec!["b".into()], ..his("to b", 1, true, None) }, msg("said", 2, "a", "garden", false)];
        where_taken(&mut other, "a");
        assert_eq!(ids(&other), ["to b", "said"]);
    }
}

#[cfg(test)]
mod ask_recent_tests {
    use super::*;
    use crate::desk::tests::{msg, station};

    #[test]
    fn recent_row_shows_agents_exchanged_within_five_minutes_not_in_front_of_auto_list() {
        let now: u64 = 1_000_000_000;
        let mut m1 = msg("m1", 1, "garden one", "garden", false);
        m1.at = now - 120_000; // replied 2 min ago
        let mut m2 = msg("m2", 2, "you", "catalog", false);
        m2.at = now - 60_000; // he sent 1 min ago (most recent!)
        m2.agent = None;
        m2.to_agents = vec!["catalog one".into()];
        let mut m3 = msg("m3", 3, "old one", "old", false);
        m3.at = now - 600_000; // replied 10 min ago (outside 5-min window)
        let mut m4 = msg("m4", 4, "shop one", "shop", false);
        m4.at = now - 30_000; // replied 30s ago (already in front 3 guesses)
        let comp = station(
            "desk",
            1,
            &[
                ("shop one", "shop"),
                ("shop two", "shop"),
                ("shop three", "shop"),
                ("garden one", "garden"),
                ("catalog one", "catalog"),
                ("old one", "old"),
            ],
            vec![m1, m2, m3, m4],
        );
        let at = comp.id();
        let state = State { computers: vec![comp], ..State::default() };
        let agents: Vec<&ChatAgent> = state.computers[0].agents.iter().collect();
        let asking = Asking {
            message: Outgoing::of("check that again".into()),
            guesses: vec!["shop one".into(), "shop two".into(), "shop three".into()],
            all: false,
            at,
        };
        let ask = asked_at(&state, &agents, &asking, now);
        assert_eq!(ask.choices.iter().take(3).map(|c| c.id.as_str()).collect::<Vec<_>>(), vec!["shop one", "shop two", "shop three"]);
        assert_eq!(ask.recent.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), vec!["catalog one", "garden one"]);
    }
}
