//! What a desk hands a host to draw: plain records, made new each time they are asked for.
use super::*;

/// One team: a project and the agents working in it.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct DeskRoom {
    /// The room's id: one team on one computer. What every call about the room takes.
    pub id: String,
    /// What the team is called, to show.
    pub name: String,
    /// What the team is doing: the state of whichever of its agents most needs him.
    pub state: AgentState,
    pub agents: u32,
    /// Subagents running under its agents.
    pub subagents: u32,
    /// What one of its working agents is doing right now, as "callsign: a few words". Changes often; show it
    /// small and in passing, and never read it aloud.
    pub doing: Option<String>,
    /// Its agents, each known by its id: for a list he can pick one from.
    pub members: Vec<DeskMember>,
    /// Its place in the host's list of team colours. Nothing until the phone has given its team one.
    pub colour: Option<u8>,
    /// How many things its agents have said that he has not had in front of him.
    pub unread: u32,
    /// Some agent in it is working, whatever the team's own state says.
    pub working: bool,
}
/// Where his latest message stands with the agents it went to, for the line under it.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct DeskLatest {
    /// The message, by its id.
    pub message: String,
    /// When an agent it went to took it in (milliseconds since 1970); nothing while it is only delivered.
    pub read_at: Option<u64>,
    /// It is still on its way ([`ChatMessage::sending`]).
    pub sending: bool,
}
/// An agent waiting on him while he is on a call: a banner on the lock screen and the car's screen.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct DeskBanner {
    pub agent: String,
    pub callsign: String,
    pub badge: String,
    /// The banner's line: what it asks, or how to answer when it said nothing to show.
    pub line: String,
}
/// An agent at work, at the foot of the chat: who it is, its team's colour, and what it is doing now.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct DeskWorker {
    pub id: String,
    pub callsign: String,
    pub badge: String,
    pub colour: Option<u8>,
    pub doing: Option<String>,
    /// How many subagents it has running, as its computer last said.
    pub subagents: u32,
    /// A worker reporting to a lead, counted after the plus.
    pub managed: bool,
}

/// One agent, as a row in a list of them.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct DeskMember {
    pub id: String,
    pub callsign: String,
    /// For an agent defined in memory: its name there, its immutable charter id, and its picture's version when
    /// it has one, shown in place of its badge ([`super::defined`]).
    pub defined_as: Option<String>,
    pub defined_id: Option<String>,
    pub avatar: Option<String>,
    pub state: AgentState,
    pub subagents: u32,
    pub doing: Option<String>,
    /// Two characters to stand for it: "S3", "CP".
    pub badge: String,
    /// The model it runs on ("Opus 4.7") and how hard it is set to think ("high"). Each empty when not known.
    pub model: String,
    pub effort: String,
    /// What tells it from the others of its team, for a place that already shows the team: "two", "removals".
    pub number: String,
    /// The computer it is on, by its [`DeskComputer::id`], when he is paired with more than one; nothing otherwise.
    pub station: Option<String>,
    /// The tower runs it itself, so his words reach it as his own. One that is not was started outside it
    /// and is only left messages from outside; the tower can take it over.
    pub held: bool,
    /// It is known to run in a terminal of his.
    pub terminal: bool,
    /// He can end it from here: the computer runs it, or its tool can put a session away.
    pub ends: bool,
    /// He can stop what it is doing now, as its computer says ([`crate::ChatAgent::stops`]). False when its
    /// computer does not say (its airband is older): no Stop is offered for it, and it can be stopped there.
    pub can_stop: bool,
    /// He can give it back to a terminal of his own ([`Desk::give_back`]), as its computer says.
    pub gives_back: bool,
    /// He can give it a name of its own ([`Desk::rename_agent`]): its computer says so and is there.
    pub renames: bool,
    /// He can put it away ([`Desk::archive_agent`]): its computer is there.
    pub archives: bool,
    /// The teams it can be moved to, by their [`DeskRoom::id`], in the order they are shown: the others on its
    /// computer.
    pub move_to: Vec<String>,
    /// Why it cannot move to any team shown, in one sentence, when that is so: every other team is on another
    /// computer, and an agent joins only a team of its own computer's. Empty otherwise.
    pub cannot_move: String,
    /// His other computers it can be moved to, session and all ([`Desk::move_to_computer`]): those there now,
    /// while his computers may talk to each other. Each says yes or no for itself when asked.
    pub move_to_computers: Vec<DeskComputer>,
    /// How many things it has said that he has not had in front of him.
    pub unread: u32,
    /// What it is waiting on him for: the short form of its newest question still open. Empty when it is
    /// not waiting.
    pub question: String,
    /// The message that asked it, to answer or to have read out. Empty when it is not waiting.
    pub question_id: String,
    /// The coding tool it is, by the id its row in the catalogue gives. A host shows that tool's mark.
    pub harness: String,
    /// What that tool is called, from the catalogue; empty for a tool it does not list.
    pub tool_name: String,
    /// Its computer can take it over: his words cannot reach it as it runs now, and would then.
    pub take_over: bool,
    /// A take-over he asked for: under way, or why it failed ([`Desk::take_over`]).
    pub taking_over: Option<DeskTakeOver>,
    /// Its task list, in order, when its tool keeps one: how far along it is. Empty when there is none, and
    /// then nothing of it is shown.
    pub tasks: Vec<AgentTask>,
    /// He pinned it to the top of the view of everyone ([`Desk::pin`]).
    pub pinned: bool,
    /// Its card: compact as its row in a list, whole at the top of its chat ([`DeskAgentCard`]).
    pub agent_card: DeskAgentCard,
}

/// An agent he pinned, at the top of the view of everyone beside "all": its badge on its team's colour, and the
/// dot for what it is doing. A tap goes to its chat.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct DeskPin {
    pub agent: String,
    pub callsign: String,
    pub badge: String,
    pub colour: Option<u8>,
    pub state: AgentState,
    /// How many things it has said that he has not had in front of him.
    pub unread: u32,
}
/// What he is looking at: one team, one agent in it, or (both empty) everyone. The desk keeps it valid: a team
/// that has gone is let go of once the computers can say so.
#[derive(Debug, Clone, PartialEq, Eq, Default, uniffi::Record)]
pub struct DeskFocus {
    pub room: Option<String>,
    pub agent: Option<String>,
}
/// What a new agent starts on without his choosing: the computer and the coding tool, each when there is only
/// one to choose. Nothing where he must choose.
#[derive(Debug, Clone, PartialEq, Default, uniffi::Record)]
pub struct NewAgentDefaults {
    pub computer: Option<String>,
    pub tool: Option<CodingTool>,
}
/// Everything a chat screen shows, for the team or the agent he is looking at (or all of them).
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct DeskView {
    /// The microphone: shut, open, open for his reply on a call, or closing. The host draws it and opens its
    /// audio only when [`Desk::talk`] says so.
    pub mic: MicState,
    /// He is on a call: what arrives is read aloud ([`Desk::set_call_mode`]).
    pub calling: bool,
    /// The agents waiting on him, each with a banner, while he is on a call; none otherwise.
    pub banners: Vec<DeskBanner>,
    /// Where his latest message in the feed stands, when it went to agents and is neither waiting its turn
    /// nor held on his computer: delivered, or read and when.
    pub latest: Option<DeskLatest>,
    /// At least one computer is paired.
    pub paired: bool,
    /// What is paired is the pretend computer he is trying the app with, and none of his own.
    pub demo: bool,
    /// At least one of them can be reached.
    pub online: bool,
    /// None has answered yet and at least one is still being tried for the first time: show that it is
    /// loading, not that the computer cannot be reached.
    pub connecting: bool,
    /// Every computer has answered or failed at least once, one of them answers, and none runs an agent he has
    /// not put away: the chat of everyone shows how to start one. False while a computer has not been heard
    /// from yet, so it never shows on the way to agents that are there.
    pub no_agents: bool,
    /// Every computer that can be reached is being reached straight, on its own network: he is at home with
    /// them, and nothing is going by the relay.
    pub near: bool,
    /// Which of his computers cannot be reached right now, and whether any can: how loudly the screens say so.
    pub unreachable: DeskUnreachable,
    /// The feed: reports, questions and what he said, oldest first, without the chatter not worth his attention.
    /// A message with `open` is a question still waiting on him; one with `stalled` is from an agent that stopped.
    pub feed: Vec<ChatMessage>,
    /// One per team with an agent on the radio, each known by its room id ([`DeskRoom::id`]). Not narrowed by what he is looking at.
    pub rooms: Vec<DeskRoom>,
    /// The agents he pinned, in the order he pinned them, while he is looking at everyone; none inside a team or
    /// one agent's chat. One archived or not on any computer now is left out.
    pub pinned: Vec<DeskPin>,
    /// The same teams, for the list of his agents: the team whose agent was active last first, and in each the
    /// agent active last first (by the newest line in the chat from it or to it). The order it had when the list
    /// opened is kept while it is open; a team or agent new since then comes after.
    pub listed: Vec<DeskRoom>,
    /// How many things agents have said that he has not had in front of him, over all of them. While the chat
    /// is on screen none of these are in what he is looking at.
    pub unread: u32,
    /// How many agents wait on him (a question, a request for leave, or blocked on his reply), on each of his
    /// computers that has answered since the app started, by its [`DeskComputer::id`]: what the host keeps for
    /// the icon badge ([`crate::SharedFolder::keep_asking`]). None he put away, and none on the pretend computer.
    pub waiting_on_you: HashMap<String, u32>,
    /// The number on the app's icon: the agents waiting on him over all his computers, each computer not heard
    /// from yet as last kept ([`crate::SharedFolder::keep_asking`]). Nothing before the desk has the shared
    /// folder ([`Desk::use_shared`]) or when it could not be kept there: the icon is left as it is.
    pub badge: Option<u32>,
    /// He has more than one computer: the screens say which one a thing is on, and ask which when it matters.
    pub several_computers: bool,
    /// How many of those are outside the team he is in (the one he picked, or the team of the agent he is
    /// looking at): shown on the way back to all of them.
    pub unread_elsewhere: u32,
    /// Who a poke would set going again, in what he is looking at: every agent that stopped without finishing,
    /// each with its team's colour. Empty when a poke would do nothing.
    pub poked: Vec<DeskWorker>,
    /// The quick messages to offer.
    pub quick: Vec<QuickMessage>,
    /// His messages still on their way.
    pub sending: Vec<DeskOutgoing>,
    /// What he said aloud that did not get to be a message on its way, oldest first: shown where his message
    /// would be, to play, try again or discard.
    pub takes: Vec<DeskTake>,
    /// Each paired computer, in the order they were paired.
    pub stations: Vec<DeskComputer>,
    /// Each team's place in the host's list of team colours, the same on every computer. A host keeps a copy
    /// where its notification extension can read it, and hands it to [`open_notice`].
    pub colours: std::collections::HashMap<String, u8>,
    /// His main computer, by its [`DeskComputer::id`]: the only one, or the one he chose. Nothing while he has
    /// several and has not chosen.
    pub main_computer: Option<String>,
    /// He has several computers and has not said which is the main one: ask him before anything is sent.
    pub choose_main: bool,
    /// Files he has attached and not yet sent, in the order he added them: on their way to the computer, there
    /// and waiting for his words, or failed.
    pub uploads: Vec<DeskUpload>,
    /// Files, by id, that went with a message of his that has not left the phone yet: still being made ready,
    /// on their way, or failed. Each is that message's alone, and the phone keeps its file until the message goes.
    pub held: Vec<String>,
    /// Something he said that could not be placed: who is it for? Shown until he picks one or lets it go.
    pub asking: Option<DeskAsk>,
    /// What his computers are to be told and not all have yet, each with the computers still without it.
    pub intents: Vec<DeskIntent>,
    /// While the box he types in holds `/` and the start of a name: the commands and skills of the agent his
    /// words would go to that he can pick ([`Desk::typing`]).
    pub commands: Option<CommandsView>,
    /// While the word he is typing starts with `@`: the agents he can pick, to take his words to.
    pub mentions: Option<MentionsView>,
    /// What he is looking at now.
    pub focus: DeskFocus,
    /// The message he opened the app from a notification for, and where it stands: still being caught up to,
    /// in the feed (scroll to it and mark it), or not in the chat and why.
    pub opening: Option<DeskOpening>,
    /// The agent he can stop from the top of the chat: only while he is looking at that one agent alone, it is
    /// at work, and its computer can stop it. Nothing on every other view: stopping from there is the agents
    /// list's, one named agent at a time.
    pub stoppable: Option<DeskMember>,
    /// He asked to stop an agent and has not said yes yet ([`Desk::ask_stop`]): who, named so he cannot mistake
    /// it.
    pub stopping: Option<DeskStopAsk>,
    /// The menu at the top of the one agent's chat he is looking at alone ([`DeskAgentMenu`]).
    pub agent_menu: Option<super::agent_menu::DeskAgentMenu>,
    /// The menu on the chip of the team he is looking at, while he is not looking at one of its agents alone
    /// ([`DeskTeamMenu`]).
    pub team_menu: Option<super::team_menu::DeskTeamMenu>,
    /// The agents he put away, listed apart at the foot of the agents list.
    pub archived: Vec<DeskArchived>,
    /// The agents he hid: not followed at all, listed apart from the ones he put away, for him to follow again.
    pub hidden: Vec<DeskArchived>,
    /// How the phone reaches each of his computers ([`DeskLink`]).
    pub links: Vec<DeskLink>,
    /// The workers of agent teams, each under its lead in the agents list (closed until he opens it), parents
    /// before their own workers. Out of the chips and the chats of everyone and the teams.
    pub workers: Vec<DeskReport>,
    /// Top-level agents defined in memory (no `reports_to`) that are not currently running on any active roster,
    /// so he can still see them in the agents list and tap one to wake or start a new conversation.
    pub dormant: Vec<super::defined::DefinedAgent>,
    /// Looking at one team or agent: the end of everyone's chat, the way back, drawn behind as he swipes back
    /// to it. Empty on the view of everyone.
    pub behind: Vec<ChatMessage>,
    /// How his last poke went ([`Desk::poke`]): on its way, done, or why not. Nothing before his first.
    pub poking: Option<DeskPoking>,
    /// The list of his agents is open ([`Desk::show_agents`]), however he opened it.
    pub agents_open: bool,
    /// For each long message in the feed he opened: all of what it wrote, or how fetching it stands.
    pub whole: HashMap<String, DeskWhole>,
    /// Each video he played, by its id on his computer ([`ChatVideo::id`]): the file, or how fetching it stands.
    pub videos: HashMap<String, DeskVideo>,
    /// Each file an agent sent him that he opened, by its id on his computer ([`ChatFile::id`]): the file on this
    /// phone, or how fetching it stands.
    pub files: HashMap<String, DeskVideo>,
    /// Who is at work now in what he is looking at, each with its team's colour: shown at the foot of the chat,
    /// where a chat shows who is typing.
    pub working: Vec<DeskWorker>,
    /// What every agent said and did lately, oldest first, as it came in: the panel he slides up from the line
    /// of who is at work. Only while it is open ([`Desk::show_live`]); empty otherwise.
    pub live: Vec<LiveItem>,
    /// What a new agent starts on when he is not asked.
    pub new_agent: NewAgentDefaults,
    /// The coding tools he uses, as the catalogue describes them, the one he uses most first.
    pub tools: Vec<CodingTool>,
    /// What to say when a computer cannot be reached: which ones, when he has several.
    pub cannot_reach: String,
    /// The computers that will not talk to this phone until one of the two is updated, and which one:
    /// `cannot_reach` says the same in words.
    pub update: Vec<DeskUpdate>,
    /// He is looking at an agent his words cannot reach: said where he types, before he does. What he sends it
    /// anyway is kept in the chat as not delivered.
    pub no_way_in: Option<DeskNoWayIn>,
    /// For each computer that restarted and has agents it runs still not started: which they are, to choose
    /// the ones to start. Empty when every computer's agents are running.
    pub unstarted: Vec<DeskUnstarted>,
    /// Where his next words go, and what the place he types and talks says of it.
    pub composer: DeskComposer,
    /// The listening model he chose is getting ready, and how far it has got: the ring around the microphone
    /// and the line above it. Nothing once it is ready, or when what listens is not a model on this phone.
    pub mic_readying: Option<crate::choices::Readying>,
    /// A tap on the shut microphone opens it, or says why it cannot. False while the listening model he chose
    /// is getting ready and no backup can hear him meanwhile: the button shows how far, and opens nothing.
    pub mic_opens: bool,
    /// What Settings and the first run show, while one of them is open ([`Desk::settings_open`]).
    pub settings: Option<DeskSettings>,
    /// What became of the tile's file in the shared folder, which the desk keeps ([`Desk::use_shared`]).
    pub tile: DeskTile,
    /// What was said between him and an agent before the question whose context is open, oldest first. Nothing
    /// while no context is open ([`Desk::context_open`]).
    pub context: Option<Vec<ChatMessage>>,
    /// How each computer was last reached, while the connection page is open ([`Desk::connection_open`]).
    pub reach: Option<Vec<DeskReach>>,
    /// The conversation between agents on his computers he opened from one of its messages, while it is open
    /// ([`Desk::open_thread`]).
    pub thread: Option<DeskThread>,
    /// An Agent Builder chat started from the chat he is looking at now: starting, or ready to open with a tap.
    pub builder: Option<DeskBuilderLink>,
}
/// An Agent Builder chat started from the chat he is looking at: either still starting, or ready to open.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct DeskBuilderLink {
    /// The Agent Builder's agent id, once its computer has assigned it.
    pub agent: Option<String>,
    /// Ready on the roster to tap and open now; false while its coding tool is still starting.
    pub ready: bool,
    /// Its callsign once ready (e.g. "shop Agent Builder").
    pub name: Option<String>,
}
/// A conversation between agents on two of his computers, open on his screen ([`Desk::open_thread`]).
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct DeskThread {
    pub id: String,
    pub state: DeskThreadState,
}
/// How a conversation he opened stands on his screen.
#[derive(Debug, Clone, PartialEq, uniffi::Enum)]
pub enum DeskThreadState {
    /// Being fetched from his computers.
    Loading,
    /// Each message, oldest first.
    Here { turns: Vec<ThreadTurn> },
    /// It could not be had: why. He can ask again.
    Failed { why: String },
}
/// One message of a conversation between agents: one asking another, or its answer.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ThreadTurn {
    pub id: String,
    /// Milliseconds since 1970.
    pub at: u64,
    pub from: airband_core::radio::PeerParty,
    pub to: airband_core::radio::PeerParty,
    /// It answers what was asked before it.
    pub answer: bool,
    /// Its words, whole.
    pub text: String,
    /// Where its task stands, under the last message of a task that has no answer: still waiting or at work,
    /// or ended without one. Nothing under the rest.
    pub state: Option<airband_core::radio::PeerState>,
}
/// How a file he attaches looks, as the phone made it ready: what the chat shows of it from the moment he sends
/// it, at its own shape.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct DeskLook {
    /// A picture of it on this phone: the photo itself, or a video's first frame.
    pub still: String,
    pub width: u32,
    pub height: u32,
    /// For a video: how long it is, in seconds.
    pub seconds: Option<f64>,
    /// It is a video: the file is kept on this phone once he sends it, to play.
    pub video: bool,
}

/// A video he plays, as the viewer shows it ([`Desk::open_video`]).
#[derive(Debug, Clone, PartialEq, uniffi::Enum)]
pub enum DeskVideo {
    /// Being fetched from his computer: how much of it has come, from 0 to 1.
    Loading { got: f64 },
    /// The video, as a file on this phone.
    Here { path: String },
    /// It could not be had: why, in his computer's words or the phone's. He can ask again.
    Failed { why: String },
}

/// One byte range of a video being streamed ([`Desk::video_slice`]), from the offset asked for.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct DeskVideoSlice {
    /// Bytes starting at the requested offset (empty only when the offset is at or past the end).
    pub data: Vec<u8>,
    /// Total length of the video in bytes.
    pub total: u64,
    /// Local path once every part of the video has landed and been promoted to the cache.
    pub cached_path: Option<String>,
}

/// All of what an agent wrote, for a long message he opened ([`Desk::open_whole`]).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum DeskWhole {
    /// Being fetched from its computer.
    Loading,
    /// Exactly what the agent wrote.
    Here { text: String },
    /// It could not be had: why, in his computer's words or the phone's. He can ask again.
    Failed { why: String },
}

/// A worker of an agent team, as the agents list shows it under its lead.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct DeskReport {
    pub id: String,
    pub callsign: String,
    pub badge: String,
    pub state: AgentState,
    /// The lead it reports to, by its name in memory.
    pub lead: String,
    /// The row in the agents list it goes under: the agent at the top of its chain that is listed. Nothing when
    /// no lead of its is listed: then it goes under its lead's name, apart.
    pub under: Option<String>,
    /// How far under that row: 1 for a worker of it, 2 for a worker of a worker.
    pub depth: u32,
    /// He can stop what it is doing now, as its computer says ([`crate::ChatAgent::stops`]).
    pub can_stop: bool,
    /// Its card, as a listed agent's: its picture, computer, what it is working on and what it did lately.
    pub agent_card: super::agent_card::DeskAgentCard,
}

/// An agent he put away, as the agents list shows it.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct DeskArchived {
    pub id: String,
    pub callsign: String,
    pub badge: String,
}
/// Asking him before an agent is stopped: whom, by the name the chat shows and its computer.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct DeskStopAsk {
    /// The agent, by id.
    pub agent: String,
    /// The question: "Stop airband on Mac mini?"
    pub title: String,
    /// What stopping does, under it.
    pub line: String,
}
/// A computer that reads no version of airband's radio protocol that this phone reads.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct DeskUpdate {
    /// The computer, by its [`DeskComputer::id`].
    pub computer: String,
    pub update: Update,
}
/// Which is to be updated so a computer and this phone can talk again.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum Update {
    /// This app: the computer runs a newer airband.
    App,
    /// airband on the computer: it is older than this app.
    Computer,
}
impl Update {
    /// From which side of the conversation is older: this phone asks, the computer answers.
    pub(crate) fn of(older: airband_core::schema::Older) -> Update {
        match older {
            airband_core::schema::Older::Asker => Update::App,
            airband_core::schema::Older::Answerer => Update::Computer,
        }
    }
    /// What he is told, with the computer's name.
    pub(crate) fn said(self, computer: &str) -> String {
        match self {
            Update::App => format!("Update the app to reach {computer}."),
            Update::Computer => format!("Update airband on {computer}."),
        }
    }
}
/// The agents one computer runs that it has not started since it restarted.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct DeskUnstarted {
    /// The computer, by its [`DeskComputer::id`].
    pub computer: String,
    /// "MacBook restarted".
    pub title: String,
    /// "12 chats are not running. 3 were working.", or that each starts when he messages it when none was.
    pub line: String,
    /// Show the card in the chat. One he closed is no longer in this list at all.
    pub card: bool,
    /// The agents, the one that worked latest first.
    pub agents: Vec<DeskUnstartedAgent>,
}
/// One agent a computer has not started since it restarted.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct DeskUnstartedAgent {
    pub id: String,
    /// Its name within its team, and its team's name.
    pub name: String,
    pub team: String,
    pub badge: String,
    /// The coding tool it is: its id, and what it is called.
    pub harness: String,
    pub tool: String,
    /// When its computer last saw it working, in milliseconds since 1970, when that is known.
    pub active_at: Option<u64>,
    /// It was in the middle of work when its computer restarted.
    pub working: bool,
    /// It was at work then, or worked in the two hours before the latest of them did: taken as one he is using,
    /// listed first and chosen to start unless he says otherwise. The rest are taken as idle.
    pub active: bool,
}
/// An agent his words cannot reach, as the place he types says so.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct DeskNoWayIn {
    /// The agent, by id.
    pub agent: String,
    /// The line to show: "airband can’t send messages to shop two."
    pub line: String,
    /// Its computer can take it over ([`Desk::take_over`]).
    pub take_over: bool,
}
/// Which thing his computers are to be told.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum IntentKind {
    /// What writes his summaries.
    Reads,
    /// Where this device can be woken.
    Push,
    /// The coding tools he uses.
    Tools,
    /// How his summaries are to be written, in his words.
    Brief,
    /// Whether agents on his computers can message each other (experimental).
    Peers,
    /// Whether an agent can have one started on another of his computers without asking him (experimental).
    PeersStart,
    /// Whether one of his computers can take a session from another (experimental).
    PeersMove,
    /// Whether every request for leave is allowed by itself (experimental).
    ApproveAll,
    /// Whether every question an agent asks him is left to that agent (experimental).
    YourCallAll,
    /// Whether his computers switch accounts and resume automatically on a usage limit (experimental).
    AutoSwitchAccounts,
    /// His choices about his teams: what he called each, and where he put the agents of a folder. Never listed
    /// among what his computers do not have yet.
    Teams,
}
/// Which of his computers cannot be reached right now. With some of them still answering he can go on with
/// their agents, so it is a small sign he can open; with none answering he can do nothing, so it is said aloud.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum DeskUnreachable {
    /// Every computer that has been asked answers, or none has been asked yet (still connecting).
    Reached,
    /// These cannot be reached, by name, and at least one other can.
    SomeAway { computers: Vec<String> },
    /// None can be reached: these, by name. One paired computer that is down is all of them.
    AllAway { computers: Vec<String> },
}
/// One thing his computers are to be told, and the computers that do not have it yet.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct DeskIntent {
    pub kind: IntentKind,
    pub computers: Vec<DeskReachLine>,
}
/// One computer that does not have it yet, by id and name, and why.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct DeskReachLine {
    pub computer: String,
    pub name: String,
    pub state: DeskDelivery,
}
#[derive(Debug, Clone, PartialEq, uniffi::Enum)]
pub enum DeskDelivery {
    /// It is sent when that computer is reached.
    Waiting,
    /// That computer said no, or could not take it: why, in words for him.
    Refused { reason: String },
}
/// His words, waiting to be told who they are for.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct DeskAsk {
    /// What he said (or the words on the button, for a quick message).
    pub text: String,
    /// Who it could be for: the tower's guesses first, then everyone else he can see.
    pub choices: Vec<DeskChoice>,
    /// Agents he messaged or heard from in the last five minutes that are not already at the front of `choices`.
    pub recent: Vec<DeskChoice>,
    /// How many agents "Send to all" sends it to ([`Desk::choose_all`]): every one his computer read it as for.
    /// 0 when it offered no such choice.
    pub all: u32,
}
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct DeskChoice {
    /// The agent's id: what [`Desk::choose`] takes.
    pub id: String,
    pub callsign: String,
    pub badge: String,
    pub colour: Option<u8>,
}
/// One file he attached: how far it has got ([`UploadState`]), with `sent` of `total` bytes there so far.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct DeskUpload {
    pub id: String,
    pub name: String,
    pub sent: u64,
    pub total: u64,
    pub state: UploadState,
    /// Why it did not get there, in words for him, when it failed.
    pub why: Option<String>,
    /// How much of it has reached his computer, from 0 to 1, for the ring over it. Nothing while its size is
    /// not known.
    pub part: Option<f64>,
    /// How it looks on the phone (still picture, dimensions, video flag/duration), when it is a photo or video.
    /// Lets a host show restored tray items after taking a queued message back.
    pub look: Option<DeskLook>,
}
/// How far a file he attached has got.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum UploadState {
    /// The phone is still making it ready to send (shrinking a photo, making a video smaller, copying a file).
    Preparing,
    /// On its way to his computer.
    Sending,
    /// His computer has it: it goes with the next thing he says.
    Ready,
    /// It did not get there.
    Failed,
}
/// How one computer can be reached each way, as this phone has seen it since the app opened: through the relay,
/// and straight to it on the network the phone is on.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct DeskReach {
    /// The computer, by its [`DeskComputer::id`], and what it is called to him.
    pub id: String,
    pub computer_name: String,
    pub relay: DeskPath,
    pub near: DeskPath,
    /// The way the last request that worked went: the one in use now. Nothing when none has worked yet.
    pub now: Option<DeskWay>,
}
/// How one way to a computer stands.
#[derive(Debug, Clone, PartialEq, uniffi::Enum)]
pub enum DeskPath {
    /// The last try this way was answered.
    Working,
    /// The last try this way failed, and why, as a sentence of its own ("Your computer did not answer in time.").
    Failed { why: String },
    /// It is being tried now, and has not answered yet.
    Trying,
    /// Not tried since the app opened.
    Untried,
    /// This pairing has no such way: paired without the relay.
    Off,
}
/// One of the two ways to a computer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum DeskWay {
    /// Through the relay.
    Relay,
    /// Straight to the computer, on the network the phone is on.
    Near,
}
/// One folder inside another: its name, and its whole path to pass back.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct DeskFolder {
    pub name: String,
    pub path: String,
}
/// The folders inside one of his on a computer.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct DeskFolders {
    /// This folder's whole path, to pass back.
    pub path: String,
    /// The same as he would read it: "~/Companies".
    pub shown: String,
    /// The folder above, to pass back; nothing at his home folder.
    pub up: Option<String>,
    /// The folders inside, each with its whole path to pass back.
    pub folders: Vec<DeskFolder>,
    /// The team that works in this folder, or the name the computer would give one there.
    pub team: String,
    /// A team works here already: a new agent joins it.
    pub has_team: bool,
}
/// Where a new agent can be started on a computer: the folders its coding tools have had sessions in, and the
/// folder new projects are made in.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct DeskRecents {
    pub folders: Vec<DeskRecent>,
    /// The projects folder, whole, to pass back as the folder a new one is made inside. Empty when the
    /// computer's airband is older than this: nothing is offered then.
    pub projects: String,
    /// The same as he would read it: "~/airband".
    pub projects_shown: String,
}

/// A folder the coding tools on a computer have had sessions in.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct DeskRecent {
    /// Its whole path, to pass back.
    pub folder: String,
    /// The same as he would read it: "~/Companies/shop".
    pub shown: String,
    /// The team an agent started there is in: the one that already works there, or the folder's own name.
    pub name: String,
    /// There is a team in this folder already.
    pub team: bool,
    /// The coding tools that have had sessions there, as they are called.
    pub tools: Vec<String>,
    /// When the last of those sessions was, in milliseconds since 1970; 0 when no tool has a record of one.
    pub at: u64,
}

/// Which team he moved an agent to: a room on his screen ([`DeskRoom::id`]), or a new team of a name he gave.
#[derive(Debug, Clone, PartialEq, uniffi::Enum)]
pub enum DeskTeamPick {
    Room { room: String },
    New { name: String },
}

/// How the phone reaches one of his computers, in words for under its name in Settings: straight on his own
/// network, through the relay, or not at all and for how long.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct DeskLink {
    /// The computer, by [`DeskComputer::id`].
    pub computer: String,
    pub line: String,
    /// It is not answering.
    pub down: bool,
    /// How its own calls to his other computers go, as it says (0.9.42 on): one line each.
    pub to_others: Vec<DeskPeerLine>,
}

/// One computer's calls to another of his, in words: "To pc-bb: directly, on your network".
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct DeskPeerLine {
    pub to: String,
    pub line: String,
    /// The last call did not get through.
    pub down: bool,
}

/// One paired computer: what every call that names a computer takes (`id`), and what it is called to him.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct DeskComputer {
    /// The same every time, from its pairing; nothing secret.
    pub id: String,
    /// Its own name once it has said one; until then what its pairing link calls it.
    pub name: String,
    /// What shape it is, by its model.
    pub shape: MachineShape,
    /// What to draw it as: the picture he picked, else its shape, else a plain computer.
    pub picture: ComputerPicture,
}

/// A picture a computer is drawn with: one for each shape, a plain computer, a few more computers, and fun ones
/// he can pick (animals, faces, space, food, things). A name this build does not know (from a newer one) reads as a plain computer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize, uniffi::Enum)]
#[serde(rename_all = "snake_case")]
pub enum ComputerPicture {
    Laptop,
    Mini,
    Studio,
    Imac,
    Pro,
    Pc,
    Server,
    Chip,
    /// An upright PC case.
    Tower,
    Cat,
    Alien,
    Paw,
    Game,
    Flame,
    Bolt,
    Star,
    Leaf,
    Dog,
    Fox,
    Rabbit,
    Panda,
    Owl,
    Frog,
    Fish,
    Octopus,
    Ghost,
    Robot,
    Skull,
    Smiley,
    Rocket,
    Ufo,
    Planet,
    Moon,
    Sun,
    Cloud,
    Rainbow,
    Tree,
    Flower,
    Mushroom,
    Cactus,
    Pizza,
    Coffee,
    Donut,
    Crown,
    Gem,
    Heart,
    Music,
    Headphones,
    Dice,
    Anchor,
    /// Also what a picture this build does not know reads as: serde has that only for the last.
    #[serde(other)]
    Plain,
}

impl ComputerPicture {
    /// Whether a build from before 2026-12 reads it: those know only the first nine, and fail on any other.
    pub(crate) fn read_by_older(self) -> bool {
        use ComputerPicture::*;
        matches!(self, Laptop | Mini | Studio | Imac | Pro | Plain | Pc | Server | Chip)
    }
    /// The picture of a shape; a shape not known is a plain computer.
    pub(crate) fn of(shape: MachineShape) -> ComputerPicture {
        match shape {
            MachineShape::Laptop => ComputerPicture::Laptop,
            MachineShape::Mini => ComputerPicture::Mini,
            MachineShape::Studio => ComputerPicture::Studio,
            MachineShape::Imac => ComputerPicture::Imac,
            MachineShape::Pro => ComputerPicture::Pro,
            MachineShape::Unknown => ComputerPicture::Plain,
        }
    }
}

/// The shape of a computer, by the identifier of its model (`airband_core::catalog::shape_of`). `Unknown` when
/// it gave no identifier, or one the catalogue does not list: drawn as a plain computer, and never guessed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, uniffi::Enum)]
pub enum MachineShape {
    Laptop,
    Mini,
    Studio,
    Imac,
    Pro,
    Unknown,
}

impl MachineShape {
    /// The shape of the computer whose model goes by this identifier, as the catalogue in use lists it.
    pub(crate) fn of(model: &str) -> MachineShape {
        use airband_core::catalog::Shape;
        match airband_core::catalog::shape_of(model) {
            Some(Shape::Laptop) => MachineShape::Laptop,
            Some(Shape::Mini) => MachineShape::Mini,
            Some(Shape::Studio) => MachineShape::Studio,
            Some(Shape::Imac) => MachineShape::Imac,
            Some(Shape::Pro) => MachineShape::Pro,
            None => MachineShape::Unknown,
        }
    }
}

/// One of his messages on its way, as a host shows it.
#[derive(Clone, PartialEq, uniffi::Record)]
pub struct DeskOutgoing {
    /// Its id: what [`Desk::send_again`] and [`Desk::discard_unsent`] are given.
    pub id: String,
    /// What it shows as: a quick message's button words, or what he typed.
    pub shown: String,
    /// How far it has got.
    pub stage: crate::Stage,
    /// The whole of what he wrote, for copying.
    pub text: String,
    /// It is not delivered and no longer being tried: why, in a line ("Not delivered. airband can’t send
    /// messages to shop two."). He can try again, copy it or delete it.
    pub not_delivered: Option<String>,
    /// It did not reach this agent (by id) because nothing could send it messages, and its computer can take
    /// it over: [`Desk::take_over_and_send`] does, then sends it once.
    pub take_over: Option<String>,
    /// It did not go because airband could not tell who it was for, or the agent it was for is gone: he picks
    /// who it is for ([`Desk::pick_for`]) rather than trying it again as it was.
    pub pick: bool,
    /// While it is still being tried and has been for a while: how the last try went, in sentences ("The relay
    /// says your computer is not connected."). Shown after when it started being tried, [`Self::trying_since`].
    pub trying: Option<String>,
    /// With `trying`: when it started being tried, in milliseconds since 1970, for the phone to say in its own
    /// clock ("Trying since 12:17."). How many tries it has been is left out: it waits longer after each, so the
    /// count says nothing he can use.
    pub trying_since: Option<u64>,
    /// He said it aloud and its recording is kept: once it has failed, it can be played ([`Desk::take_sound`]).
    pub recording: bool,
    /// The pictures and files he sent with it, as the phone has them.
    pub pictures: Vec<ChatPicture>,
    pub files: Vec<ChatFile>,
}

/// Something he said aloud that is not on its way: it was not heard, or it was heard and could not be sent.
/// Its recording is kept until it goes or he lets it go.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct DeskTake {
    /// What [`Desk::take_sound`], [`Desk::take_again`] and [`Desk::discard_take`] are given.
    pub id: String,
    /// What came of it, in a line: "Not heard. The line to the listening service dropped."
    pub line: String,
    /// It is being heard again now: it can be played, and nothing else until that is done.
    pub busy: bool,
}

/// How long the tries at sending something go on before how they go is shown to him, in milliseconds.
const TRYING_SHOWN_AFTER_MS: u64 = 10_000;
/// How long an utterance accepted by his computer (`Stage::Taken`) or stalled before a failed try waits
/// before showing a retry/delete row instead of staying stuck in `sending...`.
const TAKEN_SHOWN_AFTER_MS: u64 = 30_000;

/// Whether how the tries at sending it go is worth showing him: tried in vain for
/// [`TRYING_SHOWN_AFTER_MS`], or taken/unsettled for [`TAKEN_SHOWN_AFTER_MS`], while it has not been
/// turned away.
pub(crate) fn still_trying(o: &crate::Outgoing) -> bool {
    if o.undelivered.is_some() {
        return false;
    }
    if !o.trail.is_empty() && o.last_tried >= o.at + TRYING_SHOWN_AFTER_MS {
        return true;
    }
    let now = airband_core::clock::now_ms();
    match o.stage {
        crate::Stage::Taken => o.taken_at.unwrap_or(o.at).saturating_add(TAKEN_SHOWN_AFTER_MS) <= now,
        crate::Stage::Trying => o.at > 0 && o.at.saturating_add(TAKEN_SHOWN_AFTER_MS) <= now,
        crate::Stage::Left | crate::Stage::Handed => false,
    }
}

impl From<&crate::Outgoing> for DeskOutgoing {
    fn from(o: &crate::Outgoing) -> Self {
        let trying = still_trying(o).then(|| {
            if o.trail.is_empty() {
                "Waiting for your computer to finish.".into()
            } else {
                o.trail.join(" ")
            }
        });
        let trying_since = trying.is_some().then_some(o.at);
        DeskOutgoing { id: o.id.clone(), shown: o.shown(), text: o.text.clone(), stage: o.stage, not_delivered: None, take_over: None, pick: false, trying, trying_since, recording: false, pictures: Vec::new(), files: Vec::new() }
    }
}
