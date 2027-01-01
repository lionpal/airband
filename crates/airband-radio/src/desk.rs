//! The desk: every computer he is paired with, as one. A host that shows a chat talks to this and to nothing
//! else. It keeps one [`Radio`] per computer and owns everything that is the same on any platform: merging
//! their messages, what counts as waiting on him and what as done, which computer a message of his goes to,
//! which computer has the floor on a call, and marking what he has read. What is left for a host is to draw
//! the [`DeskView`], make and capture sound, and keep the pairing links somewhere safe.
use super::*;
use airband_core::routing::{Callsign, parse_utterance};
use crate::services::CodingTool;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Condvar;
pub(crate) use airband_core::ids::StationId;
mod agent_menu;
mod team_menu;
pub use team_menu::*;
mod team_menus;
pub use team_menus::*;
mod host_words;
pub use host_words::*;
mod alerts;
mod presence;
pub use presence::*;
pub use alerts::*;
mod account_fix;
pub use account_fix::*;
mod agent_words;
mod attach_words;
pub use attach_words::*;
pub use agent_words::*;
mod agents;
mod agent_card;
pub use agent_card::{DeskAgentCard, DeskAgentCardWords, agent_card_words, until_words};
mod defined;
mod began;
pub(crate) use began::Began;
mod call_card;
pub use call_card::*;
mod car;
mod client_release;
pub(crate) mod colours;
mod command_pile;
pub use command_pile::{DeskCommandAgent, DeskCommandRow};
mod compose;
pub use compose::{DeskComposer, DeskIntoBox, DeskMicHint, DeskSendTo};
mod composer_words;
pub use composer_words::*;
mod computer_move;
pub use computer_move::*;
mod demo;
mod desktop;
pub use desktop::*;
mod desktop_sound;
pub use desktop_sound::*;
mod fanout;
mod feed;
pub use feed::*;
mod follow;
mod ink;
pub use ink::*;
mod ids;
mod intents;
mod joining;
pub use joining::{JoinComputer, JoinQr, JoinStage, JoinView};
mod clients;
pub use clients::{ClientRow, ClientsView, Disconnect};
mod kept_shared;
mod live;
pub use live::{LiveItem, LiveKind};
mod lock;
use lock::{DeskLock, Unlocked};
pub(crate) use lock::not_held;
mod looking;
pub use kept_shared::DeskTile;
mod mention;
mod new_agents;
mod notice;
mod notices;
mod opening;
mod search;
mod handoff;
pub use handoff::DeskHandoffNow;
pub use search::{DeskFound, DeskFoundLine};
mod opened;
pub use opened::*;
mod paste;
pub use paste::DeskPasted;
mod peers;
mod peer_files;
pub use peer_files::*;
mod pins;
mod pairing;
pub use pairing::{KeptLinks, LinksNow};
mod reading;
mod reading_back;
pub use reading_back::*;
mod recent;
mod removed;
mod records;
mod rules;
mod send;
mod settings;
pub use settings::{DeskJob, DeskSettings, FirstRun, FirstRunGo, FirstRunNext, FirstRunPage};
mod settings_words;
pub use settings_words::*;
mod slash;
mod speaking;
pub use speaking::*;
mod spoken;
pub use spoken::*;
pub use mention::{MentionOffer, MentionsView};
pub use slash::{AgentPick, CommandOffer, CommandsView};
mod talk;
pub use talk::{MicState, MicTap};
use talk::Mic;
mod station_host;
mod take_clip;
pub use take_clip::DeskTakeClip;
mod takes;
pub(crate) use takes::hear_held_back;
mod takeover;
mod voice_host;
pub use voice_host::*;
mod poke;
pub use poke::DeskPoking;
pub use takeover::{DeskEndMode, DeskTakeOver};
mod tell;
mod conversation;
mod tile;
mod toast;
pub use toast::*;
#[cfg(test)]
mod tests;
mod unstarted;
mod uploads;
mod view;

pub use notice::*;
pub use opening::*;
pub use car::*;
use demo::*;
use ids::*;

pub use rules::*;
pub use records::*;
use colours::Colours;
use follow::*;
use send::*;
use station_host::*;
pub use airband_core::relay::PushService;
use tell::*;
pub(crate) use fanout::{fan_out, Reach};
pub(crate) use intents::{Intent, Standing};
#[cfg(test)]
use intents::Delivery;
use uploads::*;
use view::*;

/// What a host provides to a desk. Sound calls arrive on a radio's own thread, one computer at a time, and may
/// block; `changed`, `status` and `note` arrive on any thread and must return quickly. None of them may call
/// back into the desk on the thread it was called on: the desk may be in the middle of something it would wait
/// for. A host asks for what changed ([`Desk::update`]) on a turn of its own (the phone's main queue).
#[uniffi::export(with_foreign)]
pub trait DeskHost: Send + Sync {
    /// Play 16-bit little-endian mono PCM at `rate`, queued after anything already playing. Returns at once,
    /// except with `last`: then it returns when everything queued has been heard.
    /// Return a reason if playback failed, or None on success or when stopped by the listener.
    fn play(&self, rate: u32, pcm: Vec<u8>, last: bool) -> Option<String>;
    /// Start capturing the microphone as 16-bit little-endian mono PCM at `rate`. False if this host cannot.
    fn record_start(&self, rate: u32) -> bool;
    /// The next captured audio. Blocks until there is some; empty once the microphone has been stopped.
    fn record_read(&self) -> Vec<u8>;
    fn record_stop(&self);
    /// What the desk shows has changed: ask for [`Desk::view`] again.
    fn changed(&self);
    /// For a call screen: what is happening.
    fn status(&self, status: RadioStatus);
    /// Something he must be told: a message could not be placed, or expired unsent, or an agent is ready.
    /// `level` says how to take it, for the host to draw it so: only an [`NoteLevel::Error`] is a failure.
    fn note(&self, text: String, level: NoteLevel);
    /// What he has said so far, while he is still speaking, revised as more is heard. Empty when he has stopped.
    fn hearing(&self, text: String);
    /// What the voice is saying in the clip now starting to play, and when each word is said: where each word
    /// starts in `text` (in characters) and how many milliseconds into the clip. With empty `text`: more of the
    /// same clip's timings. For showing the words as they are spoken.
    fn words(&self, text: String, starts: Vec<u32>, at_ms: Vec<u32>);
    /// Is the chat on screen in front of him right now? What arrives while it is counts as read, so a call
    /// started later does not read it out.
    fn watching(&self) -> bool;
    /// What this device can do: the engines the host itself runs models with, by the names the catalogue's
    /// model rows give, and which operating system this is. A model is offered only when its engine is in the
    /// core or named here, and the system is one its row allows. Asked once, when the desk is made.
    fn device(&self) -> HostDevice;
    /// Run a model with one of the engines `device` named. `folder` is where the model's files are. For
    /// listening `input` is a recording (16-bit little-endian mono PCM at 16 kHz) and the answer is the
    /// words, as UTF-8. For a voice it is JSON, `{"text": the words, "voice": the voice's name}`, and
    /// the answer is the sound (16-bit little-endian mono PCM at the rate the model's row gives). Nothing when
    /// the host cannot. May block for as long as it takes.
    fn run_model(&self, engine: String, folder: String, job: ChoiceJob, input: Vec<u8>) -> Option<Vec<u8>>;
    /// Where the host keeps secrets, on this device only: the core keeps his keys there ([`crate::vault`]).
    /// A key is read only to use it: it is never handed to a screen.
    fn vault(&self) -> Arc<dyn crate::Vault>;
}
/// One computer he is paired with, for as long as he is: what was last seen of it, and the connection to it
/// now. The computer outlives its connections: asking it afresh (`reconnect`, `wake`) replaces only the
/// connection, and what is kept for him on its behalf (the radio's [`Kept`]) passes to the next one.
pub(crate) struct Computer {
    /// How it came to be in his list.
    origin: Origin,
    /// The connection to it now: replaced on every reconnect, with what it keeps handed on.
    pub(crate) radio: Arc<Radio>,
    /// Which connection this is: a thread of an older one finds it changed and stops.
    epoch: u64,
    name: String,
    /// The identifier of its model, as its system gave it: the one it last said, and from the moment it was
    /// paired, the one its pairing link carried. Empty when neither said one.
    model: String,
    /// Last full account answer, for matching allowances already read on another paired computer.
    account_usage: Option<(std::time::Instant, airband_core::radio::Accounts)>,
    pub(crate) online: bool,
    /// It answered, and the answer was that it will not talk to this phone as things are (no version of airband's
    /// in common, or it no longer knows this phone): why, as the link said it. Nothing while it talks.
    refused: Option<crate::link::LinkError>,
    /// It has been asked at least once and has answered or failed.
    tried: bool,
    /// When it last answered, and how many times in a row it has not since.
    answered_at: Option<std::time::Instant>,
    /// The same moment by the clock on the wall. The other clock stands still while the phone sleeps, so an
    /// hour in his pocket is a few seconds by it; this one says how long ago it really was.
    answered_wall: Option<std::time::SystemTime>,
    /// When its connection was made, by the clock on the wall: one made a moment ago is the one asking now.
    connected: std::time::SystemTime,
    fails: u32,
    failing_since: Option<std::time::Instant>,
    /// What reads the agents' messages there, by its ids. Nothing while that computer has not said.
    reading: Option<airband_core::radio::Reading>,
    /// Why it could not, the last time that computer asked it. Nothing while it works.
    reads_failed: Option<airband_core::providers::Trouble>,
    /// How its calls to his other computers go, as it last said.
    peer_links: Vec<airband_core::radio::PeerLink>,
    agents: Vec<ChatAgent>,
    open: HashSet<String>,
    /// Sent, and not yet seen in the chat that comes back from the tower: shown as on their way until they are.
    landing: Vec<(Outgoing, std::time::Instant)>,
    quick: Vec<QuickMessage>,
    /// This computer's recent chat, oldest first.
    messages: Vec<ChatMessage>,
    /// Which project each of its teams is, by the team's id, as its roster has said since the app opened: a
    /// line of a team no agent of it is in now is still in that project's room.
    team_keys: HashMap<String, airband_core::routing::TeamKey>,
}
/// What he is told when what he acted on is on a computer he is no longer paired with.
pub(super) const UNPAIRED: &str = "That computer is no longer paired.";
/// How long something sent stays on screen as on its way while the chat does not have it yet: it leaves as soon
/// as the chat has it. A timer standing in for a fact: the tower does not tell the phone when it has dropped a
/// message it took (say one its agent left before it was delivered). An answer to `airband.radio` saying so
/// would replace it. Long, because a chat that is slow to bring his line back (a computer re-sending many lines
/// at once) must never leave him looking at no line at all; a dropped one showing a while longer costs little.
pub(super) const LANDING: Duration = Duration::from_secs(10 * 60);
/// An open request waits up to [`airband_core::HOLD`] for news, so a computer not heard from for longer than
/// that and a margin has a dead line. A timer standing in for a fact: iOS does not say which of the app's
/// requests it cut when it put the app away.
const DEAD_LINE: Duration = Duration::from_secs(airband_core::HOLD.as_secs() + 7);
/// A connection made this recently is still making its first request: asking afresh would only start it again.
const FRESH: Duration = Duration::from_secs(5);
/// What he is told when the team he picked has no agents left, so no computer has it.
pub(super) const NO_TEAM: &str = "That team has no agents now.";
impl Computer {
    /// One just put in his list, with what its radio kept of it: nothing has been asked of it yet.
    fn new(origin: Origin, epoch: u64, radio: Arc<Radio>, name: String, model: String) -> Computer {
        let mut computer = Computer {
            messages: radio.history(),
            origin,
            radio,
            epoch,
            name,
            model,
            online: false,
            account_usage: None,
            refused: None,
            tried: false,
            answered_at: None,
            answered_wall: None,
            connected: std::time::SystemTime::now(),
            fails: 0,
            failing_since: None,
            reading: None,
            reads_failed: None,
            peer_links: Vec::new(),
            agents: Vec::new(),
            open: HashSet::new(),
            landing: Vec::new(),
            quick: Vec::new(),
            team_keys: HashMap::new(),
        };
        // the lines kept on the phone are in their rooms before any computer answers
        computer.settle_rooms();
        computer
    }
    /// What this computer is known by on this device ([`station_id`]).
    pub(crate) fn id(&self) -> StationId {
        self.origin.id()
    }
    /// It is the demo's, and no computer of his ([`Origin::his`]).
    pub(crate) fn is_demo(&self) -> bool {
        !self.origin.his()
    }
    /// It is a computer of his ([`Origin::his`]).
    pub(crate) fn his(&self) -> bool {
        self.origin.his()
    }
    /// Each of its agents and messages is put in its room on his screen: its team's project, the same room as
    /// that project's team on his other computers, or, from a computer older than keys, this computer and its
    /// team as one id.
    pub(crate) fn settle_rooms(&mut self) {
        let sid = self.id();
        for a in &self.agents {
            if let Some(key) = &a.team_key {
                self.team_keys.insert(a.team.clone(), key.clone());
            }
        }
        let keys = &self.team_keys;
        for a in &mut self.agents {
            a.room = room_of(&sid, &a.team, keys);
        }
        for m in &mut self.messages {
            m.room = room_of(&sid, &m.team, keys);
        }
    }
    /// The room a team of this computer was in before teams were keyed: this computer and the team, as one id.
    /// What a notification names it by, and what its colour was kept under.
    pub(crate) fn own_room(&self, team: &str) -> String {
        room_id(&self.id(), team)
    }
}
/// Words of his that no tower could place, with who the asked tower thought they might be for.
struct Asking {
    message: Outgoing,
    guesses: Vec<String>,
    /// His computer read the words as for every one of `guesses` and held them to check: he can send them to all.
    all: bool,
    /// The computer the words reached, which has the files they took with them, by its id.
    at: StationId,
}
#[derive(Default)]
pub(crate) struct State {
    /// What he said that is waiting to be told who it is for.
    asking: Option<Asking>,
    /// His turn at the microphone ([`talk`]).
    mic: Mic,
    /// The number of his last turn at the microphone.
    turns: u64,
    /// His last turn at the microphone and the take it is written to, once there is one: what his cancel lets
    /// go of ([`Desk::cancel_talk`]).
    turn_take: Option<(u64, String)>,
    /// The latest live partial words heard for his open turn at the microphone, carried straight into its inline
    /// sending bubble when he taps Send.
    turn_hearing: Option<(u64, String)>,
    /// Voice turns he tapped Send on whose words are still being finalized by the listening engine before
    /// entering an outbox: drawn inline in the target chat as sending bubbles under each take's id.
    finalizing: Vec<talk::Finalizing>,
    /// His turn at the microphone now was opened for someone already: a message he answers, or the agent he is
    /// looking at. Then nobody needs naming, and no hint says to ([`DeskComposer::hint`]).
    turn_aimed: bool,
    /// Development and UI tests only: the demo opens with no agents and nothing said ([`Desk::open_empty_demo`]).
    demo_empty: bool,
    /// A turn he cancelled before its take was made: let go of as soon as it is ([`Desk::talk`]).
    cancelled_turn: Option<u64>,
    /// A turn he moved to the keyboard while it recorded: its words go into the box he types in, not to an
    /// agent ([`Desk::record_to_keyboard`]). Set until they are made out.
    to_keyboard: Option<u64>,
    /// Words of a turn he moved to the keyboard, made out, for the box; with their recording, kept until the
    /// app says they are in the box ([`Desk::in_box`]).
    into_box: Option<talk::IntoBox>,
    /// Whether the host's microphone is recording, and for what: the one thing the screens draw of it
    /// ([`State::mic_shown`]), whichever way it was opened.
    recording: talk::Recording,
    /// How many whole seconds of what he is saying have not reached the live listening service yet, while it is
    /// catching up ([`crate::Screen::behind`]).
    behind: Option<u32>,
    pub(crate) computers: Vec<Computer>,
    /// Answered here a moment ago: hidden from "waiting" before the tower confirms.
    answered: HashSet<String>,
    /// The last connection's number: each connection to a computer gets the next ([`Computer::epoch`]).
    epochs: u64,
    calling: bool,
    uploads: Vec<Upload>,
    /// The files that went, or wait to go, with each of his messages, by its id, as they look on the phone
    /// ([`uploads::keep_looks`]).
    looks: HashMap<String, Vec<uploads::Going>>,
    /// Words of his waiting for the files he sent with them, oldest first: each goes once all of its files have
    /// got there ([`uploads::settled`]).
    after_files: Vec<AfterFiles>,
    /// Each team's colour, chosen here across every computer.
    pub(crate) colours: Colours,
    /// What every computer is to be told about this device, with how each stands with it.
    pub(crate) intents: intents::KeptIntents,
    /// What is being sent to which computer now, so the same is never sent to it twice at once.
    pub(crate) telling: Vec<(IntentKind, StationId)>,
    read: ReadMarks,
    /// What he is looking at: kept here so it stays valid as teams come and go ([`Desk::look`]).
    focus: Focus,
    /// The message he opened the app from a notification for, while he is still on it.
    opening: Option<Opening>,
    /// What the notifications that arrived while the app was away said ([`Desk::arrived`]).
    arrived: Vec<crate::Arrived>,
    /// Whether he is trying the demo, as this device keeps it.
    demo: KeptDemo,
    /// The agents he pinned to the top of the view of everyone ([`Desk::pin`]).
    pins: pins::KeptPins,
    /// The lines he deleted from his chat on this phone ([`Desk::delete_line`]).
    removed: removed::KeptRemoved,
    /// What he pasted to go with his next message, and whether the clipboard holds something to paste ([`Desk::paste`]).
    paste: paste::KeptPaste,
    /// The box he types in, as far as the commands it can offer go.
    slash: slash::Slash,
    /// The message he picked to answer, by id ([`Desk::pick`]). It stays picked after he sends, until he lets go
    /// of it.
    picked: Option<String>,
    /// His words have gone to the message he picked already: what he sends next goes to its agent.
    pick_used: bool,
    /// When he began the words in the box he types in, and the agent's message to him that was the newest then
    /// ([`began`]). Nothing while the box is empty.
    began: Option<Began>,
    /// The agent he last named while words of his were in the making (in the box, or said into the open
    /// microphone), by id, once he looked away from it: they still go to it, and the card above the box says so
    /// ([`State::named_agent`]). Let go of once nothing is in the making.
    kept: Option<String>,
    /// A screen that chooses things is open ([`Desk::settings_open`]).
    settings: bool,
    /// When a newer catalogue was last asked for.
    catalogue_asked: Option<std::time::Instant>,
    /// Which screen of the first run he is on, while he is going through it.
    first_run: Option<settings::FirstRunAt>,
    /// The pairing links the host keeps have been read: until they are, nothing is written over them.
    links_read: bool,
    /// The question whose context is open on his screen, by its message id ([`Desk::context_open`]).
    context: Option<String>,
    /// He scrolled back in the chat: the newest line it had when he did ([`Desk::reading_back`]).
    reading_from: Option<String>,
    /// The connection page is open ([`Desk::connection_open`]).
    connection: bool,
    /// Take-overs he asked for that have not been done ([`takeover`]).
    take_overs: takeover::TakeOvers,
    /// Agents he restarted, by id, and since when: one is on no roster between its old process signing off and
    /// its new one checking in, and the screen stays on it meanwhile ([`RESTART_WITHIN`]).
    /// Whether it has been off the roster yet: once it has and is back, it is done.
    pub(crate) restarting: HashMap<String, (std::time::Instant, bool)>,
    /// The agents not started that he put away ([`Desk::close_unstarted`]), each by its id and when it last
    /// worked: not shown again until it has worked and its computer restarts once more.
    unstarted_closed: HashSet<String>,
    /// The agent he asked to stop, by id, until he says yes or no ([`Desk::ask_stop`]).
    stopping: Option<String>,
    /// The poke he sent last ([`Desk::poke`]).
    poke: Option<poke::Poke>,
    /// The list of his agents is open beside the chat ([`Desk::show_agents`]).
    agents_open: bool,
    /// The order the list of his agents was shown in when it opened, teams and each team's agents by id: kept
    /// while it is open, so nothing moves under his finger ([`super::view::listed`]).
    listed_as: Option<Vec<(String, Vec<String>)>>,
    /// Long messages he opened, by id: all of what each wrote, or how fetching it stands
    /// ([`Desk::open_whole`]).
    whole: HashMap<String, DeskWhole>,
    /// The conversation between agents he opened, while it is open ([`Desk::open_thread`]).
    thread: Option<DeskThread>,
    /// Videos he played, by their id on his computer: the file, or how fetching it stands ([`Desk::open_video`]).
    videos: HashMap<String, DeskVideo>,
    /// Files agents sent him that he opened, by their id on his computer: the file, or how fetching it stands, as
    /// for a video ([`Desk::open_file`]).
    files: HashMap<String, DeskVideo>,
    /// Each agent's settings as last fetched ([`agent_menu`]).
    fetched: agent_menu::Fetched,
    /// The agents defined in memory that run in a session, by name in memory (lowercase): that session's id, as
    /// the Agents page last found them ([`defined`]). What puts a worker under its lead in the agents list.
    leads: HashMap<String, String>,
    /// The pictures of the agents defined in memory, by name (lowercase): each one's version, as the Agents page
    /// last found them, or as fetched when a chat member said it is one of them ([`defined::avatars_due`]).
    avatars: HashMap<String, String>,
    /// Computers whose defined agents and avatars have been synced since this desk started, lowercase named
    /// agents already checked against those computers, and whether a sync is currently in flight.
    avatars_asked: (HashSet<StationId>, HashSet<String>, bool),
    /// Local disk cache path (`defined.json`) inside `data_dir`, when persistence is enabled.
    defined_path: Option<std::path::PathBuf>,
    /// The agents defined in memory, as the Agents page last found them: what their cards are made from.
    defined: Vec<defined::DefinedAgent>,
    /// Agent Builder chats started from a specific chat (`source_id -> StartingBuilder`), while starting or until
    /// replaced by the roster's `builder_for`.
    builders_from: HashMap<String, StartingBuilder>,
    /// What his computers last said of the settings a new agent can be started with, and the question put
    /// before a default lets new agents do everything ([`new_agents`]).
    new_agents: new_agents::Held,
    /// The latest activity received during this desk session.
    live: live::Live,
    live_open: bool,
    /// Historical messages fetched by [`Desk::agent_media`] that may fall outside `computer.messages`, mapped
    /// to the computer that holds their pictures, videos, and files.
    pub(super) media_station: HashMap<String, StationId>,
    /// Every computer's messages merged, as [`State::merged`] last made them: kept until something they are
    /// made from changes ([`State::changed`]).
    merged: std::cell::OnceCell<Arc<Vec<ChatMessage>>>,
}
/// What he is looking at: everyone, one team, or one agent; and a team he has just made, which stays open
/// while it waits for its first agent.
#[derive(Default)]
pub(crate) struct Focus {
    room: Option<String>,
    agent: Option<String>,
    made: Option<String>,
}
/// An Agent Builder launch initiated from a specific chat, tracked locally while starting (and as a fallback for
/// towers older than `RosterEntry::builder_for`).
#[derive(Debug, Clone, Default)]
pub(crate) struct StartingBuilder {
    pub(crate) agent: Option<String>,
}
/// How long a restarted agent may be on no roster before the screen lets go of it.
pub(crate) const RESTART_WITHIN: std::time::Duration = std::time::Duration::from_secs(60);

impl State {
    /// Keep what he is looking at valid. A team he has just made stays open until its first agent shows; any
    /// other team or agent that is no longer there is let go, once a computer can be reached to say so.
    fn keep_focus(&mut self) {
        // a room he made or looked at by the id it had before its team was keyed is the room it is in now
        for room in [self.focus.made.as_mut(), self.focus.room.as_mut()].into_iter().flatten() {
            if let Some(now) = Self::room_now_in(&self.computers, room) {
                *room = now;
            }
        }
        let rooms: HashSet<String> = self.computers.iter().flat_map(|s| s.agents.iter().map(|a| a.room.clone())).collect();
        if self.focus.made.as_ref().is_some_and(|m| rooms.contains(m)) {
            self.focus.made = None;
        }
        if !self.computers.iter().any(|s| s.online) {
            return;
        }
        if let Some(room) = &self.focus.room
            && !rooms.contains(room)
            && self.focus.made.as_ref() != Some(room)
            && !self.focus.agent.as_ref().is_some_and(|a| self.take_overs.under_way(a))
        {
            self.focus = Focus { made: self.focus.made.take(), ..Focus::default() };
        }
        // an agent being taken over or restarted is on no roster between its old process ending and its new one
        // reporting in, under the same id: the screen stays on it, and does not go back to everyone
        let listed = |id: &str| self.computers.iter().any(|s| s.agents.iter().any(|a| a.id == id));
        self.restarting.retain(|id, (since, gone)| {
            let here = listed(id);
            let back = here && *gone;
            *gone |= !here;
            !back && since.elapsed() < RESTART_WITHIN
        });
        if let Some(agent) = &self.focus.agent
            && !listed(agent)
            && !self.take_overs.under_way(agent)
            && !self.restarting.contains_key(agent)
        {
            self.focus.agent = None;
        }
        self.keep_picked();
    }
    /// Every computer's radio, in the computers' order.
    fn radios(&self) -> Vec<Arc<Radio>> {
        self.computers.iter().map(|s| s.radio.clone()).collect()
    }
    /// A computer by its id ([`Computer::id`]).
    pub(super) fn computer(&self, id: &StationId) -> Option<&Computer> {
        self.computers.iter().find(|s| s.id() == *id)
    }
    /// Something [`State::merged`] is made from has changed, or may have: the computers, their messages,
    /// agents and names, the teams' colours, or his files. Called by everything that changes one of them; the
    /// next `merged` is made afresh.
    pub(crate) fn changed(&mut self) {
        self.merged.take();
    }
    /// The state, to change by hand in a test: what is merged is made afresh after ([`State::changed`]).
    #[cfg(test)]
    pub(crate) fn changing(&mut self) -> &mut State {
        self.changed();
        self
    }
    /// The videos he played, to change: a video kept on the phone changes what the merged messages say, so they
    /// are made afresh after ([`State::changed`]).
    pub(crate) fn videos_mut(&mut self) -> &mut HashMap<String, DeskVideo> {
        self.changed();
        &mut self.videos
    }
    /// Every computer, to change: what is merged is made afresh after ([`State::changed`]).
    pub(crate) fn computers_mut(&mut self) -> std::slice::IterMut<'_, Computer> {
        self.changed();
        self.computers.iter_mut()
    }
    /// His files, to change ([`State::changed`]).
    fn uploads_mut(&mut self) -> &mut Vec<Upload> {
        self.changed();
        &mut self.uploads
    }
    /// How his files look by the message they went with, to change ([`State::changed`]).
    fn looks_mut(&mut self) -> &mut HashMap<String, Vec<uploads::Going>> {
        self.changed();
        &mut self.looks
    }
    /// A computer by its id, whatever its connection now: for what an old connection reports about the outbox
    /// every connection of the computer shares, which stays true after a reconnect.
    fn paired(&mut self, id: &StationId) -> Option<&mut Computer> {
        self.computers_mut().find(|s| s.id() == *id)
    }
    /// A computer by its id, while `epoch` is still its connection: for the threads of one connection.
    pub(crate) fn live(&mut self, id: &StationId, epoch: u64) -> Option<&mut Computer> {
        self.computers_mut().find(|s| s.epoch == epoch && s.id() == *id)
    }
    /// The computer that has this agent, by the agent's id.
    fn with_agent(&self, id: &str) -> Option<&Computer> {
        self.computers.iter().find(|s| s.agents.iter().any(|a| a.id == id))
    }
    /// The radio of the computer that has this agent, by the agent's id.
    fn radio_with_agent(&self, id: &str) -> Option<Arc<Radio>> {
        self.with_agent(id).map(|s| s.radio.clone())
    }
    /// What a computer is called wherever one is named to him, by its id: the name he gave it on this device,
    /// else the name it last gave itself, kept on the phone, and from the moment it was paired, the name its
    /// pairing link gave it.
    pub(super) fn computer_name(&self, id: &StationId) -> String {
        // the name he gave it on this device, else its own
        let given = self.read.marks.names.get(id.as_str()).filter(|n| !n.is_empty()).cloned();
        given.or_else(|| self.computer(id).map(|c| c.name.clone())).unwrap_or_default()
    }
    /// A computer as the screens show it: its id, what it is called, and its shape.
    pub(super) fn shown(&self, computer: &Computer) -> DeskComputer {
        let shape = MachineShape::of(&computer.model);
        // his pick, else its shape, else a plain computer
        let picture = self.read.marks.picture(computer.id().as_str()).unwrap_or_else(|| ComputerPicture::of(shape));
        DeskComputer { id: computer.id().to_string(), name: self.computer_name(&computer.id()), shape, picture }
    }
    /// Every computer's radio with its id and what it is called.
    fn named_radios(&self) -> Vec<(DeskComputer, Arc<Radio>)> {
        self.computers.iter().map(|s| (self.shown(s), s.radio.clone())).collect()
    }
    /// The colour a team is shown in.
    fn colour(&self, group: &str) -> Option<u8> {
        self.colours.of(group)
    }
    /// His main computer: the only one, or the one he chose, while it is still paired.
    pub(crate) fn main(&self) -> Option<&Computer> {
        match self.computers.as_slice() {
            [] => None,
            [only] => Some(only),
            _ => self.read.marks.main.as_ref().and_then(|id| self.computer(id)),
        }
    }
    /// A room on his screen ([`DeskRoom::id`]): the radio of the computer that has it, the team's id there,
    /// and what the team is called. Nothing for a room no agent is in now.
    fn room(&self, room: &str) -> Option<(Arc<Radio>, String, String)> {
        self.computers.iter().find_map(|s| s.agents.iter().find(|a| a.room == room).map(|a| (s.radio.clone(), a.team.clone(), a.group.clone())))
    }
    /// The files that have arrived on this computer have gone with something he sent: they leave the tray,
    /// all but those its radio still holds for the next thing (`still`). True when any left.
    pub(super) fn files_went(&mut self, computer: &StationId, still: &[String]) -> bool {
        let before = self.uploads.len();
        self.uploads_mut().retain(|u| !(u.message.is_none() && u.station == *computer && u.shown.state == UploadState::Ready && !still.contains(&u.shown.id)));
        self.uploads.len() != before
    }
    /// The room on his screen a room id means now: itself, or, for the id a room had before teams were keyed
    /// (a notification's, a team just made), the room its team is in now. Nothing for a room no agent is in.
    pub(crate) fn room_now(&self, room: &str) -> Option<String> {
        Self::room_now_in(&self.computers, room)
    }
    pub(crate) fn room_now_in(computers: &[Computer], room: &str) -> Option<String> {
        let all = || computers.iter().flat_map(|s| s.agents.iter().map(move |a| (s, a)));
        if all().any(|(_, a)| a.room == room) {
            return Some(room.to_string());
        }
        all().find(|(s, a)| s.own_room(&a.team) == room).map(|(_, a)| a.room.clone())
    }
    /// The computer a message is in (including historical messages loaded for an agent's shared media gallery).
    fn owner(&self, message: &str) -> Option<&Computer> {
        self.computers
            .iter()
            .find(|s| s.messages.iter().any(|m| m.id == message))
            .or_else(|| self.media_station.get(message).and_then(|st| self.computer(st)))
    }
    fn message(&self, id: &str) -> Option<(&Computer, &ChatMessage)> {
        self.computers.iter().find_map(|s| s.messages.iter().find(|m| m.id == id).map(|m| (s, m)))
    }
    /// Every message, oldest first, each labelled with its computer when there are several. Made once for each
    /// change to what it is made from ([`State::changed`]): the screens, the tile and the car all ask for it, many
    /// times a second while he scrolls.
    fn merged(&self) -> Arc<Vec<ChatMessage>> {
        let kept = self.merged.get_or_init(|| Arc::new(self.merge()));
        // in a debug build every change that missed `changed` is caught: what was kept is what is there now
        debug_assert!(*kept.as_ref() == self.merge(), "what the merged messages are made from changed without State::changed");
        kept.clone()
    }
    /// Every message, merged afresh ([`State::merged`]).
    fn merge(&self) -> Vec<ChatMessage> {
        let several = self.computers.len() > 1;
        let agents = self.everyone();
        let by_id: HashMap<&str, &ChatAgent> = agents.iter().map(|a| (a.id.as_str(), *a)).collect();
        let apart = |m: &ChatMessage| m.own_session && m.agent.as_deref().and_then(|id| by_id.get(id)).is_some_and(|a| !a.held);
        // what each agent is called now, by id, and its badge
        let called = |id: &String| by_id.get(id.as_str()).map(|a| a.callsign.clone());
        let badge = |id: &String| by_id.get(id.as_str()).map(|a| a.badge.clone());
        let mut all: Vec<ChatMessage> = self
            .computers
            .iter()
            .flat_map(|s| {
                // the computer's own, the same for each of its lines: worked out once
                let station = several.then(|| s.id().to_string());
                let computer_name = several.then(|| self.computer_name(&s.id()));
                // a line he deleted on this phone is not shown, whichever computer has it
                s.messages.iter().filter(|m| !self.removed.has(&m.id)).map(move |m| {
                    let mut line = ChatMessage {
                        answer_apart: apart(m),
                        station: station.clone(),
                        computer_name: computer_name.clone(),
                        colour: self.colours.of(&m.room),
                        // who said it and who it went to, by what each is called now
                        from: m.agent.as_ref().and_then(called).unwrap_or_else(|| m.from.clone()),
                        // his own line carries the badge of the one agent it went to
                        badge: m.agent.as_ref().or(if m.his { m.to_agents.first().filter(|_| m.to_agents.len() == 1) } else { None }).and_then(badge).unwrap_or_else(|| m.badge.clone()),
                        to: if m.to_agents.len() == m.to.len() { m.to_agents.iter().zip(&m.to).map(|(id, was)| called(id).unwrap_or_else(|| was.clone())).collect() } else { m.to.clone() },
                        // his files, as they looked from the moment he sent them
                        // and a video kept on this phone plays from here
                        pictures: if m.his { uploads::looks_of(self, &m.id, &m.pictures) } else { None }.unwrap_or_else(|| uploads::videos_on_phone(&s.radio, &m.pictures)),
                        // and those with no picture, by name and size
                        files: if m.his { uploads::files_of(self, &m.id) } else { None }.unwrap_or_else(|| m.files.clone()),
                        ..m.clone()
                    };
                    // of a message between agents, the end that is on this computer is on it, whatever else is
                    // known of it: the end whose agent this computer said wrote it, or else the one written to
                    if let Some(writer_here) = line.peer.as_ref().map(|p| p.writer.is_some()) {
                        let here = if writer_here { Some(&mut line.writer) } else { line.reader.as_mut() };
                        if let Some(end) = here {
                            end.computer = several.then(|| s.id().to_string());
                        }
                    }
                    line
                })
            })
            .collect();
        all.sort_by_key(|m| m.at);
        // the badge and team colour each agent at an end of a line between agents was drawn in when its tower
        // made the line, from any copy: what is shown for one no computer he has knows any more
        let mut marked: HashMap<String, (String, Option<u8>)> = HashMap::new();
        for who in all.iter().filter(|m| m.peer.is_some()).flat_map(|m| std::iter::once(&m.writer).chain(m.reader.as_ref())) {
            if let (Some(id), false) = (&who.agent, who.badge.is_empty()) {
                marked.entry(id.clone()).or_insert_with(|| (who.badge.clone(), who.colour));
            }
        }
        // a message between agents on two computers is on both, under the same id: shown once, in the chat of
        // the agent on each that asked or was asked
        // and who wrote it, as the computer that has its writer says
        let mut peers: HashMap<String, (Vec<String>, Option<String>)> = HashMap::new();
        for (id, p) in all.iter().filter_map(|m| Some((&m.id, m.peer.as_ref()?))) {
            let (agents, writer) = peers.entry(id.clone()).or_default();
            agents.extend(p.agents.iter().filter(|a| !agents.contains(a)).cloned().collect::<Vec<_>>());
            if writer.is_none() {
                *writer = p.writer.clone();
            }
        }
        // one computer paired by two links (one through the relay, one straight to it) is still one computer:
        // each of its messages is shown once. Of a message between agents, the copy a model summed up is the
        // one shown, over a copy the other computer has as written. Before that, the copy with the pictures
        // sent with it, which only the computer that sent them has: a picture he has seen under a line never
        // goes away because the other computer's copy was summed up first.
        let as_written = |m: &ChatMessage| m.marks.contains(&LineMark::Unjudged);
        let better = |m: &ChatMessage| (!m.pictures.is_empty(), !as_written(m));
        let mut shown: HashMap<String, usize> = HashMap::new();
        for (at, m) in all.iter().enumerate() {
            let kept = shown.entry(m.id.clone()).or_insert(at);
            if better(m) > better(&all[*kept]) {
                *kept = at;
            }
        }
        // his words sent to several computers under one id (a poke, say) went to everyone each copy names: the
        // one copy shown names them all
        let mut sent_to: HashMap<String, (Vec<String>, Vec<String>)> = HashMap::new();
        for m in all.iter().filter(|m| m.his) {
            let (to, to_agents) = sent_to.entry(m.id.clone()).or_default();
            for t in &m.to {
                if !to.contains(t) {
                    to.push(t.clone());
                }
            }
            for t in &m.to_agents {
                if !to_agents.contains(t) {
                    to_agents.push(t.clone());
                }
            }
        }
        let mut at = 0;
        all.retain(|m| {
            at += 1;
            shown.get(&m.id) == Some(&(at - 1))
        });
        for m in all.iter_mut().filter(|m| m.his) {
            if let Some((to, to_agents)) = sent_to.remove(&m.id) {
                (m.to, m.to_agents) = (to, to_agents);
            }
        }
        for m in &mut all {
            if let (Some(p), Some((agents, writer))) = (m.peer.as_mut(), peers.remove(&m.id)) {
                p.agents = agents;
                p.writer = writer;
            }
            self.head(m, &agents, &marked);
        }
        all
    }
    /// Who a line's header shows, as the desk knows them now. A line not between agents is headed by whoever
    /// said it. A message between agents, by the agent that wrote it and the one it was written to: each by
    /// its id, from the computer that made the line, or else from what the computers that have the line say
    /// (the one who wrote it, and the other of the agents it is about), drawn as that agent is now. One no
    /// computer he has knows any more is drawn in the badge and colour a copy of the line was made with
    /// (`marked`, by id), when one was.
    fn head(&self, m: &mut ChatMessage, agents: &[&ChatAgent], marked: &HashMap<String, (String, Option<u8>)>) {
        let Some(p) = &m.peer else {
            m.writer = m.said_by(agents);
            // his own line to one agent names it as a header does
            let one = if m.his && m.to_agents.len() == 1 { agents.iter().find(|a| a.id == m.to_agents[0]) } else { None };
            m.reader = one.map(|a| self.who(a, None));
            return;
        };
        // from a computer whose airband is older there are no ends: its words are all there is
        if m.reader.is_none() {
            return;
        }
        let writer = m.writer.agent.clone().or_else(|| p.writer.clone());
        let reader = m.reader.as_ref().and_then(|r| r.agent.clone()).or_else(|| p.agents.iter().find(|a| Some(*a) != writer.as_ref()).cloned());
        // An end the line's computer knows only by name (an agent on another computer) is that agent when one
        // agent he has is called just that, whole. Without it the header was only its name in words: no
        // badge, no colour, and no chat to open, though the agent was there and had the message.
        let named = |known: Option<String>, was: &ChatWho, other: Option<&String>| known.or_else(|| {
            let want = was.name.trim();
            let mut called = agents.iter().filter(|a| {
                Some(&a.id) != other
                    && (a.parts().text().eq_ignore_ascii_case(want)
                        || a.defined_as.as_deref().is_some_and(|d| d.trim().eq_ignore_ascii_case(want)))
            });
            called.next().filter(|_| called.next().is_none()).map(|a| a.id.clone())
        });
        let writer = named(writer, &m.writer, reader.as_ref());
        let reader = m.reader.as_ref().and_then(|r| named(reader.clone(), r, writer.as_ref()));
        let now = |id: Option<String>, was: ChatWho| match id.as_ref().and_then(|id| agents.iter().find(|a| a.id == *id)) {
            Some(a) => self.who(a, was.computer),
            None => {
                let (badge, colour) = id.as_ref().and_then(|id| marked.get(id)).cloned().unwrap_or_default();
                let count = self.colours.count();
                ChatWho { agent: id, badge, colour: colour.filter(|_| count > 0).map(|c| c % count), ..was }
            }
        };
        m.writer = now(writer, std::mem::take(&mut m.writer));
        m.reader = m.reader.take().map(|r| now(reader, r));
    }
    /// An agent the desk has, at the head of a line as it is now: its name, its team's name, its badge on its
    /// team's colour, and its computer when he has several (else the one the line said, when it is not known).
    pub(crate) fn who(&self, a: &ChatAgent, was: Option<String>) -> ChatWho {
        let computer = (self.computers.len() > 1).then(|| self.with_agent(&a.id).map(|c| c.id().to_string())).flatten().or(was);
        ChatWho::agent(a, self.colours.of(&a.room), computer)
    }
    /// What every agent on every computer is called, short, worked out across all of them: its name of its own
    /// alone when that tells it apart ([`airband_core::routing::short_names`]). A session running an agent
    /// defined in memory (`defined_as`) goes by that agent's name and initials everywhere on this device, while
    /// keeping its underlying callsign parts for tower tags and peer matching. Done each time the agents
    /// change; everything shown or said of an agent on this device takes its name from here.
    pub(crate) fn name_everyone(&mut self) {
        self.changed();
        let mut seen = HashSet::new();
        let all: Vec<(String, airband_core::routing::Callsign)> = self.computers.iter().flat_map(|s| s.agents.iter()).filter(|a| seen.insert(a.id.clone())).map(|a| (a.id.clone(), a.parts())).collect();
        let callsigns: Vec<airband_core::routing::Callsign> = all.iter().map(|(_, c)| c.clone()).collect();
        let short: HashMap<String, airband_core::routing::Called> = all.into_iter().map(|(id, _)| id).zip(airband_core::routing::short_names(&callsigns)).collect();
        for a in self.computers.iter_mut().flat_map(|s| s.agents.iter_mut()) {
            if let Some(name) = a.defined_as.as_deref().map(str::trim).filter(|n| !n.is_empty()) {
                let name = name.to_string();
                let badge = agent_card::initials(&name);
                a.callsign = name.clone();
                a.number = name;
                if !badge.is_empty() {
                    a.badge = badge;
                }
            } else if let Some(called) = short.get(&a.id) {
                // its badge is worked out from the name it is shown by, never from its whole callsign
                (a.callsign, a.badge) = (called.shown.clone(), called.badge.clone());
            }
        }
    }
    /// Every agent on every computer, each once.
    fn everyone(&self) -> Vec<&ChatAgent> {
        let mut seen = HashSet::new();
        self.computers.iter().flat_map(|s| s.agents.iter()).filter(|a| seen.insert(a.id.clone())).collect()
    }
    fn is_open(&self, id: &str) -> bool {
        !self.answered.contains(id) && self.computers.iter().any(|s| s.open.contains(id))
    }
}
pub(crate) struct Shared {
    /// Everything the desk knows, behind its one lock ([`lock`]): nothing that tells the host or writes a file
    /// is done while it is held.
    pub(crate) state: DeskLock,
    /// Told whenever a computer's connection is replaced or let go: a connection waiting on a refusal for a
    /// fact (he paired again, he asked for it afresh) looks again then ([`follow`]).
    pub(crate) moved: Condvar,
    floor: Floor,
    pub(crate) host: Arc<dyn DeskHost>,
    /// What he chose to read, listen and speak with.
    pub(crate) chooser: crate::choices::Chooser,
    /// What listens and speaks on this device, with the models loaded for it: every radio of this desk's
    /// uses the same.
    pub(crate) senses: Arc<Senses>,
    /// How a key he gives is tested before it is kept: one request to its service (`keys::check`).
    pub(crate) key_test: crate::keys::Test,
    /// What reaches a computer in place of the network, by its pairing link: a stand-in tower in tests.
    /// Nothing in the app, where every computer is reached the way its link says.
    pub(crate) dial: Option<Dial>,
    /// The folder shared with the app's extensions, and what was last kept there ([`Desk::use_shared`]).
    pub(crate) kept_shared: Mutex<kept_shared::KeptShared>,
    /// What a desktop app's notifications were last told ([`Desk::alerts`]).
    pub(crate) alerted: Mutex<alerts::Alerted>,
    /// What the host was last given of what the screens show ([`Desk::update`]): the next update gives it again
    /// only when it is different.
    pub(crate) given: Mutex<Option<DeskView>>,
    /// The notifications a host that follows the chat itself was given ([`Desk::notices`]).
    pub(crate) noticed: Mutex<notices::Noticed>,
    /// A device being added, from its code to its end ([`joining`]).
    pub(crate) joining: Mutex<Option<joining::Joining>>,
    /// How many addings there have been: a thread of an older one finds it is not the one now.
    pub(crate) join_turns: std::sync::atomic::AtomicU64,
    /// How a meeting is reached: the relay's routes, or a stand-in in tests.
    pub(crate) meet: std::sync::OnceLock<Arc<dyn joining::Meet>>,
    /// This device's id ([`Desk::device_id`]), told to each computer once per connection.
    pub(crate) device_id: std::sync::OnceLock<String>,
    /// Which connections were told it, by computer and connection.
    pub(crate) told_me: Mutex<HashSet<(StationId, u64)>>,
    /// The rows of the list of his clients last made ([`clients`]), by their ids.
    pub(crate) clients_made: Mutex<HashMap<String, clients::Made>>,
    /// The demo's pretend clients are listed ([`Desk::demo_join`]), less those disconnected since, by name.
    /// Nothing outside development builds and UI tests.
    pub(crate) demo_clients: Mutex<Option<Vec<String>>>,
}
impl Shared {
    /// What a desk shares between its threads, starting from `state`, with the host checked on each callback
    /// ([`Unlocked`]).
    pub(crate) fn new(state: State, host: Arc<dyn DeskHost>, chooser: crate::choices::Chooser, senses: Arc<Senses>, key_test: crate::keys::Test, dial: Option<Dial>) -> Shared {
        Shared { kept_shared: Mutex::default(), alerted: Mutex::default(), state: DeskLock::new(state), floor: Floor::default(), moved: Condvar::new(), host: Arc::new(Unlocked(host)), chooser, senses, key_test, dial, given: Mutex::default(), noticed: Mutex::default(), joining: Mutex::default(), join_turns: Default::default(), meet: Default::default(), device_id: Default::default(), told_me: Mutex::default(), clients_made: Mutex::default(), demo_clients: Mutex::default() }
    }
}
/// What is kept on this device about computers not in `paired` goes: the picture he chose for each, and how
/// each stood with what every computer is to be told. The saves, to write once the lock is let go.
fn forget_unpaired(state: &mut State, paired: &HashSet<StationId>) -> Vec<crate::kept::Save> {
    let marks = &mut state.read.marks;
    let had = marks.pictures.len();
    marks.pictures.retain(|id, _| paired.contains(&StationId::new(id.as_str())));
    let read = (marks.pictures.len() < had).then(|| state.read.keep());
    let (let_go, save) = state.intents.change(|i| i.paired_only(paired));
    let intents = let_go.then_some(save);
    read.into_iter().chain(intents).collect()
}
/// A stand-in for the network to a computer, by its pairing link ([`Shared::dial`]).
pub(crate) type Dial = Arc<dyn Fn(&str) -> Arc<dyn crate::link::Transport> + Send + Sync>;
/// Every computer he is paired with, as one. A host may call it from any thread. It must not call it from inside
/// a [`DeskHost`] callback on the thread the callback came on: a callback can come from a radio or a choice in
/// the middle of its own work. What the desk holds of everything ([`State`]) is never locked while the host is
/// told something or a file is written ([`lock`]), and a debug build stops on any call that breaks that.
#[derive(uniffi::Object)]
pub struct Desk {
    pub(crate) shared: Arc<Shared>,
    data_dir: String,
}
#[cfg(test)]
impl Desk {
    /// A desk with no computers, keeping what it keeps in `data_dir`.
    pub(crate) fn alone(data_dir: &str, host: Arc<dyn DeskHost>) -> Desk {
        let chooser = crate::choices::Chooser::open(data_dir, host.device());
        Desk { shared: Arc::new(Shared::new(State::default(), host, chooser, Arc::default(), crate::keys::pretend, None)), data_dir: data_dir.into() }
    }
}
/// The pass for the live listening service he chose is fetched before he first needs it, and again when the
/// pass itself says it ends, so opening the microphone never waits on it: once for the device, whichever
/// computers are paired. With no pass kept (nothing to fetch ahead, or none could be had) it
/// waits for him to choose again. It ends with the desk.
fn warm_passes(shared: std::sync::Weak<Shared>) {
    thread::spawn(move || {
        while let Some(senses) = shared.upgrade().map(|s| s.senses.clone()) {
            let turn = senses.ears.turn();
            let until = crate::ears::Ears::new(senses.clone()).warm();
            senses.ears.wait_past(turn, until);
        }
    });
}
#[uniffi::export]
impl Desk {
    /// `data_dir` is a folder of the app's own; each computer's unsent messages, recent chat and pictures are
    /// kept in a folder under it. Nothing is connected until [`Desk::set_links`].
    #[uniffi::constructor]
    pub fn open(data_dir: String, host: Arc<dyn DeskHost>) -> Arc<Self> {
        let device = host.device();
        let on = device.kind;
        // what an error says this device is, wherever it is made
        crate::link::runs_on(on);
        let (defined_path, cached_defined) = defined::load_cached(&data_dir);
        let mut state = State { read: ReadMarks::load(&data_dir), colours: Colours::open(&data_dir, device.team_colours), intents: intents::KeptIntents::open(&data_dir), demo: KeptDemo::open(&data_dir), pins: pins::KeptPins::open(&data_dir), removed: removed::KeptRemoved::open(&data_dir), paste: paste::KeptPaste::open(&data_dir), slash: slash::Slash::open(&data_dir), defined_path, ..State::default() };
        if !cached_defined.is_empty() {
            defined::apply_defined(&mut state, cached_defined);
        }
        let chooser = crate::choices::Chooser::open(&data_dir, device);
        // a file of his that could not be read is told once, as the app opens
        let damaged = [state.read.file.opened.take(), state.colours.file.opened.take(), state.intents.file.opened.take(), state.demo.file.opened.take(), state.pins.file.opened.take(), state.paste.file.opened.take()];
        damaged.into_iter().flatten().for_each(|d| host.note(d.told(on), NoteLevel::Error));
        if let Some(told) = chooser.opened.lock().unwrap_or_else(|e| e.into_inner()).take() {
            host.note(told, NoteLevel::Error);
        }
        // what he said and has not gone yet, kept from before: what was left partway is shown again
        let (takes, damaged) = crate::takes::Takes::open(&data_dir, on);
        if let Some(told) = damaged {
            host.note(told, NoteLevel::Error);
        }
        let tell = host.clone();
        takes.told_by(Arc::new(move |text| tell.note(text, NoteLevel::Error)));
        let senses: Arc<Senses> = Arc::new(Senses { takes, ..Senses::default() });
        // what he chose to listen and speak with is in use from the start
        chooser.apply(&*host, &senses);
        let desk = Arc::new(Desk { shared: Arc::new(Shared::new(state, host, chooser, senses, crate::keys::check, None)), data_dir });
        // what tells his computers which device this is, so its pairings are one row in his list of clients
        drop(desk.shared.device_id.set(desk.device_id()));
        warm_passes(Arc::downgrade(&desk.shared));
        takes::when_back_on_calls(&desk.shared);
        settings::watch_work(Arc::downgrade(&desk.shared));
        // a model chosen here that came down while the app was away, or was not got ready before it closed, is
        // got ready now, behind everything else, so it is ready before he first uses it
        // A model chosen here that was got ready on this build of the system is loaded, quietly. One that was
        // not (fetched while the app was away, a system update since, a try that failed) is got ready now, on
        // its own, shown as being got ready from the start.
        let todo = desk.shared.chooser.queue_chosen();
        let shared = Arc::downgrade(&desk.shared);
        thread::spawn(move || {
            if let Some(shared) = shared.upgrade() {
                shared.chooser.load_chosen(&*shared.host, &shared.senses);
                shared.chooser.prepare_chosen(todo, &*shared.host, &shared.senses);
                // what he said while it was getting ready, before the app last closed, is heard now
                hear_held_back(&shared);
                // what the app closed on while he spoke is heard now, once
                takes::hear_cut_off(&shared);
                // and what the listening service could not be reached for is heard once it can be
                takes::hear_when_back(&shared);
            }
        });
        desk
    }
    /// The computers he is paired with, as the links `airband pair` printed, one each. Replaces whatever set
    /// was there: a computer that stays is left as it is, connection and all; one no longer listed is let go;
    /// a new one is connected. Returns the links that were taken, and what he is told of any that could not be:
    /// one that is not a pairing link this build reads is left out. What was last seen from each is on screen at
    /// once, before any connection.
    pub fn set_links(&self, links: Vec<String>) -> PairedLinks {
        let mut wanted: Vec<String> = Vec::new();
        links.into_iter().for_each(|l| if !wanted.contains(&l) { wanted.push(l) });
        let (calling, new): (bool, Vec<(String, u64)>) = {
            let mut state = self.shared.state.lock().unwrap();
            let fresh: Vec<String> = wanted.iter().filter(|l| !state.computers.iter().any(|s| s.origin.link() == Some(l.as_str()))).cloned().collect();
            let numbered = fresh.into_iter().map(|l| { state.epochs += 1; (l, state.epochs) }).collect();
            (state.calling, numbered)
        };
        // each new computer is connected outside the lock: what it last showed is read from this device
        let mut made: Vec<Computer> = Vec::new();
        let mut unread = 0;
        for (link, epoch) in new {
            // a link that does not say what its computer is called is not a pairing link: left out
            let Ok(named) = airband_core::pairing::Pairing::computer(&link) else {
                unread += 1;
                continue;
            };
            let origin = Origin::Paired(link.clone());
            let Ok(radio) = self.connect(&origin, None) else {
                unread += 1;
                continue;
            };
            radio.set_call_mode(calling);
            // what it last said it is called, kept on the phone; until it has said, what its link calls it
            let (kept, kept_model) = { let saved = radio.store.saved.lock().unwrap(); (saved.computer.clone(), saved.model.clone()) };
            let name = if kept.is_empty() { named } else { kept };
            let model = if kept_model.is_empty() { airband_core::pairing::Pairing::model(&link) } else { kept_model };
            made.push(Computer::new(origin, epoch, radio, name, model));
        }
        let started: Vec<(StationId, u64, Arc<Radio>)> = made.iter().map(|s| (s.id(), s.epoch, s.radio.clone())).collect();
        let (taken, gone, forgotten) = {
            let mut state = self.shared.state.lock().unwrap();
            state.changed();
            let mut was = std::mem::take(&mut state.computers);
            let mut kept: Vec<Computer> = Vec::new();
            for link in &wanted {
                if let Some(at) = was.iter().position(|s| s.origin.link() == Some(link)) {
                    kept.push(was.remove(at));
                } else if let Some(at) = made.iter().position(|s| s.origin.link() == Some(link)) {
                    kept.push(made.remove(at));
                }
            }
            let taken: Vec<String> = kept.iter().filter_map(|s| s.origin.link().map(String::from)).collect();
            // with no computer of his paired the demo stays as it is; with one it goes
            if taken.is_empty() {
                let (demo, others) = was.into_iter().partition(Computer::is_demo);
                (kept, was) = (demo, others);
            }
            let paired: HashSet<StationId> = kept.iter().map(|s| s.id()).collect();
            // files in the tray on a computer he no longer has, and words that reached it, go nowhere else. Files
            // that went with a message stay that message's: it says it was not delivered, to try again or delete
            state.uploads_mut().retain(|u| {
                let keep = paired.contains(&u.station) || u.message.is_some();
                if !keep {
                    u.dropped.store(true, Ordering::SeqCst);
                }
                keep
            });
            if state.asking.as_ref().is_some_and(|a| !paired.contains(&a.at)) {
                state.asking = None;
            }
            state.computers = kept;
            // what is kept about a computer he is no longer paired with goes, once his links say which he has
            let forgotten = if taken.is_empty() { Vec::new() } else { forget_unpaired(&mut state, &paired) };
            (taken, was, forgotten)
        };
        for lost in forgotten.into_iter().filter_map(|s| s.write(self.shared.chooser.kind())) {
            self.shared.host.note(lost, NoteLevel::Error);
        }
        if !taken.is_empty() {
            self.demo_over(gone.iter().find(|s| s.is_demo()));
        }
        self.shared.moved.notify_all();
        gone.iter().for_each(|s| s.radio.stop());
        for (id, epoch, radio) in started {
            let shared = self.shared.clone();
            thread::spawn(move || follow(shared, radio, id, epoch));
        }
        // he was trying the demo when the app last closed: it opens again
        if taken.is_empty() {
            self.resume_demo();
        }
        self.shared.host.changed();
        PairedLinks { links: taken, unread: unread_links(unread, self.shared.chooser.kind()) }
    }
    /// The app is in front of him again. A request that was open when it went to the background is dead and
    /// would not be noticed for most of a minute, so a computer that has not answered lately is asked afresh,
    /// now, unless its connection was made a moment ago and is asking already (the app has just been launched).
    /// Cheap to call whenever the app comes forward.
    pub fn wake(&self) {
        let stale: Vec<StationId> = {
            let state = self.shared.state.lock().unwrap();
            // by the clock on the wall: the phone slept while the app was away, and the other clock did not count it
            let past = |t: Option<std::time::SystemTime>, by: Duration| t.is_none_or(|t| t.elapsed().map_or(true, |gone| gone > by));
            state.computers.iter().filter(|s| past(s.answered_wall, DEAD_LINE) && past(Some(s.connected), FRESH)).map(|s| s.id()).collect()
        };
        self.reconnect_these(stale);
    }
    /// The phone was woken behind the lock screen because something was said (a notification's arrival): ask
    /// every computer afresh and wait, for `seconds` at most, until each has answered once, so the chat is
    /// current when he opens the app. Whether all of them did. The chat is not in front of him, and the towers
    /// are told so: nothing fetched this way counts as seen. Blocks: call it off the main thread.
    pub fn catch_up(&self, seconds: u32) -> bool {
        let began = std::time::Instant::now();
        self.reconnect();
        // answered on the connection just made: an answer to the one before, landing as it was replaced, says
        // nothing of now
        let all_answered = || self.shared.state.lock().unwrap().computers.iter().all(|s| s.answered_at.is_some_and(|t| t >= began) && s.answered_wall.is_some_and(|t| t >= s.connected));
        // a timer standing in for a fact: the system gives a woken app a few seconds and does not say how many are left
        while !all_answered() {
            if began.elapsed() >= Duration::from_secs(seconds.into()) {
                return false;
            }
            thread::sleep(Duration::from_millis(100));
        }
        true
    }
    /// He asked for it: ask every computer afresh, now, whatever was last heard from them.
    pub fn reconnect(&self) {
        let all: Vec<StationId> = self.shared.state.lock().unwrap().computers.iter().map(|s| s.id()).collect();
        self.reconnect_these(all);
    }
}

impl Desk {
    /// A new connection to this computer, handed what the last one kept for him (`kept`), or
    /// opening it from this device when there was none.
    fn connect(&self, origin: &Origin, kept: Option<Kept>) -> Result<Arc<Radio>, RadioError> {
        let host: Arc<dyn RadioHost> = Arc::new(ComputerHost { shared: self.shared.clone(), station: origin.id() });
        let link = match origin {
            Origin::Paired(link) => link,
            // the demo keeps nothing of its chat on this device
            Origin::Demo(demo) => {
                let kept = kept.unwrap_or_else(|| Kept::open("", host.clone()));
                return Ok(Radio::start_demo(demo.clone(), host, self.shared.senses.clone(), kept));
            }
        };
        let dir = if self.data_dir.is_empty() { String::new() } else { std::path::Path::new(&self.data_dir).join(folder(link)).display().to_string() };
        let kept = kept.unwrap_or_else(|| Kept::open(&dir, host.clone()));
        let transport = self.shared.dial.as_ref().map(|dial| dial(link));
        Radio::start_with(link.to_string(), host, self.shared.senses.clone(), kept, transport)
    }
    /// A new connection for each of these computers, by id. Everything else about each computer stays: what was
    /// last seen of it, and what is kept for him on its behalf.
    fn reconnect_these(&self, ids: Vec<StationId>) {
        if ids.is_empty() {
            return;
        }
        let (calling, plan): (bool, Vec<(StationId, Origin, u64, Kept)>) = {
            let mut state = self.shared.state.lock().unwrap();
            let plan = ids.iter().filter_map(|id| state.computer(id).map(|s| (id.clone(), s.origin.clone(), s.radio.kept()))).collect::<Vec<_>>();
            let plan = plan.into_iter().map(|(id, origin, kept)| { state.epochs += 1; (id, origin, state.epochs, kept) }).collect();
            (state.calling, plan)
        };
        // a computer asked afresh gives up the floor; one that keeps its connection keeps the floor it has
        self.shared.floor.clear_for(&ids);
        for (id, origin, epoch, kept) in plan {
            let Ok(radio) = self.connect(&origin, Some(kept)) else { continue };
            radio.set_call_mode(calling);
            let old = {
                let mut state = self.shared.state.lock().unwrap();
                let Some(computer) = state.computers_mut().find(|s| s.id() == id) else {
                    radio.stop();
                    continue;
                };
                computer.epoch = epoch;
                computer.connected = std::time::SystemTime::now();
                std::mem::replace(&mut computer.radio, radio.clone())
            };
            self.shared.moved.notify_all();
            old.stop();
            let shared = self.shared.clone();
            thread::spawn(move || follow(shared, radio, id, epoch));
        }
        self.shared.host.changed();
    }
    /// Stop for good.
    #[cfg(test)]
    pub(crate) fn stop(&self) {
        let mut state = self.shared.state.lock().unwrap();
        state.epochs += 1;
        state.changed();
        state.computers.drain(..).for_each(|s| s.radio.stop());
        self.shared.moved.notify_all();
    }
    /// The computer with this id. With none it is the one computer he has; with several he has to say which,
    /// and none is picked for him. One that refuses this phone is refused with what it said; one that is not
    /// answering is out of reach.
    fn station_radio(&self, computer: Option<&StationId>) -> Result<Arc<Radio>, RadioError> {
        self.station_of(computer).map(|(radio, _)| radio)
    }
    /// The same, with what the computer is known by in the rooms of his screen.
    fn station_of(&self, computer: Option<&StationId>) -> Result<(Arc<Radio>, StationId), RadioError> {
        let state = self.shared.state.lock().unwrap();
        let found = match (computer, state.computers.as_slice()) {
            (None, [only]) => Some(only),
            (None, [_, _, ..]) => return Err(crate::choices::told("Choose which computer first.")),
            (None, []) => None,
            (Some(id), _) => state.computers.iter().find(|s| s.id() == *id),
        };
        // a computer this phone does not have is gone; one it has that is not answering is out of reach
        let found = found.ok_or_else(|| crate::choices::told(UNPAIRED))?;
        // one that answered and will not talk to this phone says what he is to do, not that it is out of reach
        if let Some(why) = &found.refused {
            return Err(crate::choices::told(why.said()));
        }
        if !found.online {
            return Err(RadioError::Offline);
        }
        Ok((found.radio.clone(), found.id()))
    }
    fn radio_of(&self, message: &str) -> Option<Arc<Radio>> {
        self.shared.state.lock().unwrap().owner(message).map(|s| s.radio.clone())
    }
    /// The radio of the computer that has this agent, or a refusal when none does.
    fn agent_radio(&self, agent: &str) -> Result<Arc<Radio>, RadioError> {
        self.shared.state.lock().unwrap().radio_with_agent(agent).ok_or_else(|| RadioError::gone("agent"))
    }
    /// The radios of the computers that a message still waiting to go, or given up on, belongs to: what each
    /// keeps on this device says, so it is known from launch. Several for words sent to several computers at
    /// once under one id.
    fn senders_of(&self, id: &str) -> Vec<Arc<Radio>> {
        self.shared.state.lock().unwrap().computers.iter().filter(|s| s.radio.unsent().iter().any(|o| o.id == id)).map(|s| s.radio.clone()).collect()
    }
}

/// What came of pairing a set of links ([`Desk::set_links`]).
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct PairedLinks {
    /// The links taken: the ones to keep.
    pub links: Vec<String>,
    /// What he is told of the links that could not be used, counted right; nothing when every one could.
    pub unread: Option<String>,
}

/// What he is told of `n` pairing links this build could not use, on this kind of device: each of those
/// computers is to be paired again.
fn unread_links(n: usize, on: DeviceKind) -> Option<String> {
    let this = on.this();
    match (n, on) {
        (0, _) => None,
        // on a PC "that computer" and "the computer" could be this one: it is said as the one it links to
        (1, DeviceKind::Pc) => Some("A pairing link on this PC can't be used. Pair again from the computer it links to.".into()),
        (n, DeviceKind::Pc) => Some(format!("{n} pairing links on this PC can't be used. Pair again from each computer they link to.")),
        (1, _) => Some(format!("A pairing link on {this} can't be used. Pair that computer again from the computer.")),
        (n, _) => Some(format!("{n} pairing links on {this} can't be used. Pair each of those computers again from the computer.")),
    }
}
