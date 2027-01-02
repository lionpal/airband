//! What the tower remembers, and the rules about it: who is on the radio and what they are called, the chat log,
//! what is unheard, and each radio's place in a call. No I/O and no model here; everything that changes these
//! goes through a method below, and the rules are tested at the bottom of this file.
//!
//! An agent is known by its id, which never changes. Its callsign is only what it is called: it can change (he
//! names the session), and a later agent can be given a callsign an earlier one had. So a message records the id
//! of the agent that said it, and every question about "which agent" is answered by id.
use super::*;
#[derive(Default)]
pub(super) struct Inner {
    /// The id of the chat the database keeps ([`super::store::Store::log_id`]), said to radios in each feed.
    pub(super) log_id: String,
    /// The disk folders are asked about on: this computer's, or a stand-in in tests. Each folder is made real on
    /// it once, the first time it is seen ([`super::edges::folders::Disks::real`]).
    pub(super) disk: super::edges::folders::Disks,
    /// His teams' folders that were not on the disk when it was last looked at ([`Looked`]): looked at with the
    /// state let go, every time agents that have gone are let go. None until then.
    pub(super) missing: BTreeSet<String>,
    /// By the id each delivery of his words went out under, the chat lines it carried. The agent's own record
    /// names that id when it takes the words in: that, and nothing about the words, is how a line is marked read.
    pub(super) receipts: HashMap<String, Vec<String>>,
    /// Waiting phone lines follow the original agent across holder and session replacement.
    pub(super) mail: held::mail::Mail,
    /// A holder may take a message before the tower has finished recording its chat line.
    pub(super) early_reads: HashMap<String, u64>,
    /// Menus read off agents' screens and put to him as lines with their choices ([`super::loops::not_taken_in`]),
    /// by the line's id: whose screen, and the menu as he was shown it. Never kept.
    pub(super) screen_menus: HashMap<String, (String, crate::screen::Menu)>,
    /// By the id each went under, his messages handed to a tool that has yet to say whether it lets them in
    /// ([`handed`]).
    pub(super) handed: HashMap<String, super::handed::Handed>,
    /// By utterance, the answer that still waits on such a tool, and the radio it is told to.
    pub(super) due: HashMap<String, Due>,
    /// What is known about the things at the web addresses in the chat.
    pub(super) links: links::Book,
    pub(super) sessions: Vec<Session>,
    pub(super) log: Vec<Entry>,
    /// The last changes to what is read out, as the log has them: for `airband status`.
    pub(super) aloud_trail: std::collections::VecDeque<super::status::AloudChange>,
    /// How many lines the chat has had: the position of the newest ([`Inner::seq`]).
    seq: Count,
    /// The change count ([`Inner::rev`], and see [`Entry::rev`]).
    rev: Count,
    /// His teams on this computer, by id: a folder's team by the folder as it really is on disk, one with no
    /// folder by an id made when it was. What a team is called is only shown and said; everything kept or sent
    /// about a team goes by its id.
    pub(super) teams: BTreeMap<TeamId, Team>,
    /// This computer's name, as a phone paired with several shows it. Never kept.
    pub(super) here: String,
    /// The agents the tower runs itself.
    pub(super) held: Vec<held::Kept>,
    /// Words for a holder being replaced wait until the same conversation is ready.
    pub(super) restarting: HashSet<String>,
    /// Take-overs he asked for, by the agent's id: under way, or the last one, when it failed
    /// ([`held::take_over`]).
    pub(super) taking_over: HashMap<String, airband_core::radio::TakingOver>,
    /// Agents in his terminals that were running when the computer restarted, as they were kept: carried on,
    /// held, once the tower is up ([`super::held::carry_on_ended_by_restart`]). Never kept.
    pub(in crate::tower) ended_by_restart: Vec<Session>,
    /// What an agent of each launcher that says so itself last said it can be set to, by the launcher's name
    /// (`held::offers`).
    pub(super) menus: BTreeMap<String, airband_core::tools::Offers>,
    /// The coding tools he uses, by their rows' ids, as his phone last said. Their order decides nothing.
    pub(super) tools: Vec<String>,
    /// Names agents go by on his other computers, and the teams there, each with which project it is, as a
    /// radio last told it ([`airband_core::radio::Taken`]): no new number here is one of them, and a team here
    /// of the same project as one there is the same team, and may have the same name. Kept, so a tower that
    /// starts again does not give a number in use there before a radio tells it again.
    pub(super) elsewhere: airband_core::radio::Taken,
    /// The numbers of agents that have gone, by the agent's id, with when each was given: one that comes back
    /// (carried on in a new process, resumed) has its own again while nobody has taken it. Not kept; the
    /// oldest few are let go.
    pub(super) numbers_left: BTreeMap<AgentId, (Callsign, u64)>,
    /// What each agent he can see is called, short, as last worked out ([`Inner::called`]): worked out again
    /// only when the callsigns here or on his other computers change.
    pub(super) names: std::cell::RefCell<airband_core::routing::Names>,
    /// Where each agent that was moved to another team was put (the team's id), by the agent's id. A session
    /// that goes away and comes back (the computer restarted, he resumed it) is put back there, not in its
    /// folder's team again.
    pub(super) placed: BTreeMap<AgentId, Placed>,
    /// The names he gave agents from a radio, by the agent's id ([`sessions::Given`]): one that goes away and
    /// comes back is called it again.
    pub(super) given: BTreeMap<AgentId, sessions::Given>,
    /// His choices about his teams, the same for every computer, as his radios last told them
    /// ([`airband_core::radio::TeamChoices`]): what each team is called, and where the agents of a folder go.
    pub(super) team_choices: airband_core::radio::TeamChoices,
    /// The agents he put away, each as it was when he did: one that has since ended is still listed for him
    /// to find, until he brings it back.
    pub(super) archived: Vec<sessions::Archived>,
    /// The agents he hid, each as it was when he did: not followed at all until he follows it again, and still
    /// listed once it has ended.
    pub(super) hidden: Vec<sessions::Archived>,
    /// Session ids and immutable charter ids (`charter:<id>`) he hid, remembered even after an ended snapshot
    /// leaves the Hidden drawer, so returning sessions or restarted named agents stay hidden until he shows them.
    pub(super) hidden_ids: BTreeMap<String, u64>,
    /// Session ids and immutable charter ids (`charter:<id>`) he archived, remembered even after an ended
    /// snapshot leaves the Archived drawer, so returning sessions stay archived until he unarchives them.
    pub(super) archived_ids: BTreeMap<String, u64>,
    /// The agents in memory that report to another (`reports_to`), by the id of the agent on the radio each runs
    /// in: what each would tell him goes to the one it reports to, and its lines wake nobody
    /// (`engine::reporting`). Set by the engine as it reads memory.
    pub(super) reporting: HashMap<String, Reporting>,
    /// Per-team org and communication policies (`org/<team>.json` in synced memory), keyed by lowercase team name.
    pub(in crate::tower) orgs: HashMap<String, airband_core::org::TeamOrg>,
    /// The agents defined in memory that run here, by their name in memory (lowercase): the session each runs in.
    /// A message to an agent by that name reaches it, whatever its session is called.
    pub(super) engine_names: HashMap<String, String>,
    /// The other way: the name in memory of the agent each session here runs, by the session's id (the roster's
    /// `defined_as`).
    pub(super) defined_as: HashMap<String, String>,
    /// The immutable charter id of the agent each session here runs, by the session's id (the roster's
    /// `defined_id`). Stable across renames, restarts, and handoffs.
    pub(super) defined_id: HashMap<String, String>,
    /// Open Agent Builder sessions started from another chat: builder session id -> source chat id (the roster's
    /// `builder_for`).
    pub(super) builder_for: HashMap<String, String>,
    /// The lines that were a run's words to its agent (`schedules::fire`), by id: what an agent says after one of
    /// these is the record of a run it did on its own, not words to him (`engine::reporting::on_its_own`).
    pub(super) run_lines: HashSet<String>,
    /// Lines an agent sent him on purpose (`send_to_user`), by id: these reach him whoever started its turn.
    pub(super) meant: HashSet<String>,
    /// Each radio that has been heard from, by the id it gives.
    pub(super) calls: HashMap<String, Call>,
    /// When each open message was last put in front of him on a call, and how many times: for reminders.
    pub(super) offered: HashMap<String, Offering>,
    /// Ids of messages that are new or changed since they were last written to the database.
    pub(super) unsaved: std::cell::RefCell<HashSet<String>>,
    /// The roster as last made for a radio's feed ([`Inner::roster_seen`]), never written.
    pub(super) roster_seen: std::cell::RefCell<Option<Arc<agents::RosterSeen>>>,
    /// What each kept table held when it was last handed to be written, as a sum of its writing: a table is
    /// written again only when this differs (see [`Inner::changes`]).
    pub(super) written: HashMap<&'static str, u64>,
    /// Whether any session's listed tool commands changed since `session_commands` was last written.
    pub(super) tool_commands_dirty: bool,
    /// Ids of messages whose short version is being made right now, so none is made twice.
    pub(super) judging: HashSet<String>,
    /// Incoming messages waiting to share a call to Claude.
    pub(super) summaries: std::sync::OnceLock<judge::batch::Queue>,
    /// Requests for permission that are waiting for his answer, or have just had it, by id.
    pub(super) permits: HashMap<String, Permit>,
    /// Ids of the lines a notification has been decided for, so each is decided once.
    pub(super) pushed: super::push::Decided,
    /// Lines that stopped being news, by id: their notifications stay on his phones, and are no longer counted
    /// as shown (`push::forget_ended`).
    pub(super) ended: Vec<String>,
    /// Ids of things he said that this tower is working out an answer to right now.
    pub(super) answering: Answering,
    /// What he said that has just been answered, by its id, with the answer: written by the saver with the
    /// chat lines that came of it, in one go, so an answer is never on record while its line is not.
    pub(super) answered: Vec<Answered>,
    /// What has come of the last things he said, for telling the radio that said each in its feed.
    pub(super) settled: VecDeque<SettledFor>,
}

/// An answer to something he said that still waits on a tool to say whether it let his words in, and the
/// radio it is told to.
#[derive(Debug, Clone)]
pub(super) struct Due {
    pub(super) radio: String,
    pub(super) reply: Reply,
}

/// How many times an open message has been put in front of him on a call, and when it last was.
#[derive(Debug, Clone, Copy)]
pub(super) struct Offering {
    pub(super) times: u32,
    pub(super) last: Instant,
}

/// Something he said that has been answered, by the id it came with, and the answer: written to its receipt.
/// What he said that the tower is working out an answer to right now, by id.
#[derive(Debug, Default)]
pub(in crate::tower) struct Answering(HashMap<String, BeingAnswered>);

/// One of them: when it was taken, and whether it was asked after again meanwhile (a radio that asks again every
/// moment is said in the log once, not each time).
#[derive(Debug)]
struct BeingAnswered {
    since: Instant,
    asked_after: bool,
}

/// What came of taking an id to answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::tower) enum Taking {
    /// It was not being answered: the one asking now answers it.
    First,
    /// It is being answered already; `first_time` the first time it was asked after meanwhile.
    Again { first_time: bool },
}

impl Answering {
    /// Take this id to answer, unless it is being answered already.
    pub(in crate::tower) fn take(&mut self, id: &str) -> Taking {
        match self.0.get_mut(id) {
            None => {
                self.0.insert(id.to_string(), BeingAnswered { since: Instant::now(), asked_after: false });
                Taking::First
            }
            Some(one) => Taking::Again { first_time: !std::mem::replace(&mut one.asked_after, true) },
        }
    }
    /// It is no longer being answered.
    pub(in crate::tower) fn done(&mut self, id: &str) {
        self.0.remove(id);
    }
    #[cfg(test)]
    pub(in crate::tower) fn has(&self, id: &str) -> bool {
        self.0.contains_key(id)
    }
    pub(in crate::tower) fn len(&self) -> usize {
        self.0.len()
    }
    /// How many were taken less than `within` ago.
    pub(in crate::tower) fn taken_within(&self, within: Duration) -> usize {
        self.0.values().filter(|one| one.since.elapsed() < within).count()
    }
}

#[derive(Debug, Clone)]
pub(in crate::tower) struct Answered {
    pub(in crate::tower) id: String,
    pub(in crate::tower) reply: Reply,
}

/// What came of something he said, kept for the radio that said it: the change count it was settled at, the
/// radio, and the outcome under the utterance's id.
#[derive(Debug, Clone)]
pub(super) struct SettledFor {
    pub(super) rev: u64,
    pub(super) radio: String,
    pub(super) settled: airband_core::radio::Settled,
}

/// What was found on the computer, with the state let go, for letting go of what has gone: the processes that
/// have ended, and the folders of his teams that are not on the disk.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(in crate::tower) struct Looked {
    pub(in crate::tower) ended: HashSet<u32>,
    pub(in crate::tower) missing: BTreeSet<String>,
}

impl Looked {
    /// Ask the computer about these processes and folders. Never called with the state held.
    pub(in crate::tower) fn at(pids: Vec<u32>, folders: Vec<String>, procs: &dyn super::edges::procs::Procs, disk: &dyn super::edges::folders::Folders) -> Looked {
        Looked { ended: pids.into_iter().filter(|p| !procs.alive(*p)).collect(), missing: folders.into_iter().filter(|f| !disk.exists(f)).collect() }
    }
    /// What the state asks to be looked at, looked at on this computer: for a start, when nothing else holds the
    /// state, and for tests.
    pub(in crate::tower) fn now(inner: &Inner) -> Looked {
        let (pids, folders) = inner.to_look_at();
        Looked::at(pids, folders, &super::edges::procs::SystemProcs, &*inner.disk)
    }
}

mod agents;
mod counts;
mod tables;
pub(super) use counts::Count;
pub(super) use tables::*;

impl Inner {
    /// The position of the newest line the chat has had.
    pub(super) fn seq(&self) -> u64 {
        self.seq.now()
    }
    /// The change count: the number of the last change to the chat (see [`Entry::rev`]).
    pub(super) fn rev(&self) -> u64 {
        self.rev.now()
    }
    /// A change is being made to the chat: its number, never given before.
    pub(super) fn next_rev(&mut self) -> u64 {
        self.rev.next()
    }
    /// A line is being added to the chat: its position, never given before.
    pub(super) fn next_seq(&mut self) -> u64 {
        self.seq.next()
    }
    /// The counts an earlier run reached, as the database keeps them: neither count goes back to below them.
    pub(super) fn counted_before(&mut self, seq: u64, rev: u64) {
        self.seq.at_least(seq);
        self.rev.at_least(rev);
    }
}

#[cfg(test)]
mod tests;

/// An agent in memory that reports to another: its name, and the name of the one it reports to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::tower) struct Reporting {
    pub(in crate::tower) worker: String,
    pub(in crate::tower) lead: String,
}

impl Reporting {
    pub(in crate::tower) fn family(&self) -> airband_core::peer::Family {
        airband_core::peer::Family { name: Some(self.worker.clone()), parent: Some(self.lead.clone()), worker: true }
    }
}
