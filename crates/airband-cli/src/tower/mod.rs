//! `airband run`: the tower.
//!
//! Agents → him: adapters post `airband.agent/1` events. When an agent finishes a turn, the tower cuts what it
//! wrote down to one or two spoken sentences, puts the agent's callsign in front, and hands it to the radio,
//! one transmission at a time, blocking questions first. A message is summarised when a radio asks for it, or as
//! it comes when a phone can be woken and nobody is reading the chat.
//! Him → agents: the radio posts what he said as text, with what a button did as typed data. A tag, the message
//! he tapped or the agents he picked say who it is for; otherwise a model reads his words, and when none
//! answers he is asked (`route`). The tower delivers it the way that agent said it can be reached.
//!
//! Radios reach it through a relay (`relay_link`), sealed end to end, or directly. It listens on 127.0.0.1,
//! where every route is served and each needs a token; on this machine's address on a private network laid over
//! the internet, if it has one (`config::overlay_addrs`); and with `airband lan` on its local network addresses.
//! Those network addresses take only sealed requests (`relay_link::on_a_network`), so the pairing key is what
//! opens them, and a token opens nothing there.
//!
//! Where things are:
//! - this file: the pieces every module shares; `serve` starts the tower up and runs its background loops
//! - `state`: what the tower remembers, all of it in one place (`Inner`), the tables of it that are kept, and
//!   what is asked of the whole
//! - `sessions`: the agents on the radio, what each is called and which team it is in
//! - `follow`: the chat as a radio follows it, a page at a time from the change it last had
//! - `walk`: his folders as a radio walks them to choose where a new team works, and the team made there
//! - `teams`: his teams by id, how each is named, made, renamed and settled at the start, and the places a new
//!   agent can be started in
//! - `entries`: the chat log's lines
//! - `aloud`: where each thing said stands on its way to being heard on a call
//! - `calls`: each radio's place in a call
//! - `intake`: agents' events coming in, the one way in for every source
//! - `judge`: what is worth his attention, and in how few words (asks the model), and the short versions made
//!   behind the requests that want them
//! - `place`: whether an agent is in the right team
//! - `route`: who a reply is for, and the controls the tower answers itself (`understand` also reads his answer
//!   to "Who is that for?")
//! - `deliver`: getting his words to an agent; `handed`: what a tool that took them says later of them (held at
//!   his computer, let in, turned away)
//! - `edges`: what the tower reaches outside itself through (the model, processes, folders, the ways to an
//!   agent), each a trait
//! - `defaults`: his defaults for new agents, kept the same on each of his computers and used when airband
//!   starts one
//! - `launch` and `held`: starting a new agent, and the ones the tower runs itself; `new_project`: a repo cloned,
//!   or a folder made, in the projects folder for one to start in
//! - `pump`: call mode's one-at-a-time queue
//! - `http`: the routes
//! - `permit`: permission an agent's tool asks for, put to him and answered from the phone
//! - `pictures` and `attachments`: copies of the pictures agents look at, and the files he sends
//! - `store`: the database: the chat log, the raw event record, receipts, delivery attempts, the kept tables
//! - `saver`: the one writer of the state to the database, off the lock
//! - `relay_link`: the outbound connection to the relay, one per paired radio, and one per other computer of his
//!   it was introduced to
//! - `engine`: memory kept on every one of his computers, events between them, and the agents defined in memory
//!   that he allowed, each held by one computer (docs/design/agents.md)
//! - `schedules`: running those agents' triggers, each run as it went, and the questions agents put to him on
//!   purpose
//! - `peers`: agents on his other computers asking agents here, and agents here asking them (`airband.peer/1`)
//! - `push`: waking his phone with a sealed notification when a message deserves it and he is not looking
//! - `tasks`: everything the tower keeps doing while it runs, each job by name and how often, started and
//!   stopped in one place
//! - `serve`: starting the tower up: its keys settled, its state opened, its jobs started, its addresses served
//! - `settings`: the settings while it runs, read again when the file changes and changed by writing it first
//! - `commands`: the commands and skills each agent's tool takes, kept until a file they were read from changes
//! - `agent_settings`: an agent's own settings (its model, effort, permissions), read from its tool and changed
//!   only when he asks from his phone
//! - `reached`: which paired radios have reached this tower
//! - `say`: every sentence it tells him that is said from more than one place
//! - `accounts`, `local`, `links`, `access`, `loops`, `probe`, `status`: a tool's accounts, a model run on this
//!   computer, links in messages, the locks on the tower's state, the jobs that watch agents at work, the
//!   commands that try a model, and the tower's page about itself
mod accounts;
mod agent_settings;
mod aloud;
mod attachments;
mod calls;
mod commands;
mod defaults;
mod deliver;
pub(crate) use deliver::framed_delivery;
mod edges;
mod entries;
mod follow;
pub(crate) mod org;
mod handed;
mod held;
mod http;
mod intake;
pub(crate) mod judge;
mod launch;
mod local;
mod new_project;
mod peers;
mod remote;
mod permit;
mod place;
mod links;
mod pictures;
mod pump;
mod push;
mod reached;
mod relay_link;
mod route;
mod sent;
mod sessions;
mod state;
mod saver;
mod say;
mod engine;
mod schedules;
mod store;
mod teams;
mod access;
mod loops;
mod probe;
mod serve;
mod settings;
use settings::Settings;
mod status;
mod tasks;
mod updates;
mod walk;
pub(crate) use probe::{progress, triage, try_model};
pub(crate) use reached::unanswered;
pub(crate) use serve::run;
pub(crate) use store::saved_caller;
pub(crate) use status::{ALIVE_PATH, Alive, STATUS_PATH, Status};
pub(crate) use relay_link::{RelaySaid, close_channel};
use loops::*;

use aloud::*;
use calls::*;
use deliver::*;
use entries::*;
use judge::*;
use launch::*;
use permit::Permit;
use pump::*;
use route::*;
use sessions::*;
use teams::*;
use state::*;
use store::*;
pub(crate) use store::installed_tools;
use say::{Say, Shut, Unteamed, Waiting};

use crate::config::{self, Config, Summarizer};
use axum::extract::{Path, Query, Request, State};
use axum::http::{HeaderMap, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use airband_core::clock::{now_ms, now_secs};
use std::time::{Duration, Instant};
use tokio::io::AsyncWriteExt;
use tokio::sync::Notify;
use airband_core::agent::{self, Agent, AgentEvent, Deliver, Event};
use airband_core::radio::{PRESENCE_HEADER, RADIO_HEADER, VIA_HEADER};
use airband_core::radio::{Act, AgentState, Feed, Kind, Message, Effect, Missed, NotReachable, Reach, Reply, RosterEntry, Transmission, Undelivered};
use airband_core::routing::{Callsign, Control, TeamKey, TeamName, parse_utterance};
use airband_core::ids::{AgentId, LauncherId, TeamId};
use airband_core::prose::{opening, plain as spoken};


/// How long `GET next` is held open: the one hold every long wait shares.
use airband_core::HOLD;
/// How long after a radio last showed it was there it is still taken to be: the one clock for that (see
/// [`state::Presence`]). Longer than a radio waits for an answer before it asks again (50 seconds), so one
/// request lost on the way does not make it gone.
const THERE: Duration = Duration::from_secs(60);
/// A radio that took a transmission and never said "ready" is assumed free again after this.
const READY_TIMEOUT: Duration = Duration::from_secs(120);
/// How long an agent that stopped to wait for background work of its own still counts as working. A product
/// rule: no tool says whether that work is still running.
const STILL_ITS_OWN_WORK_MS: u64 = 20 * 60 * 1000;
/// What the tower keeps of what has happened goes after this long: the records of raw events, deliveries and
/// what he said (`Store::prune_some`), the copies of pictures, and what it knows of an address nothing has named since.
const KEPT_FOR: Duration = Duration::from_secs(30 * 24 * 3600);
/// How long what an agent is doing right now may be, in characters: up to about eight lines in the panel of what
/// his agents are doing, where a step is read whole. A holder cuts its agent's steps to it before they are sent,
/// and the tower cuts whatever comes; a screen with room for one line ends it there.
pub(crate) const DOING_LONGEST: usize = 400;

/// The variable an agent airband itself runs (a model on this computer) carries (`vars::INTERNAL`): whatever
/// starts an agent for him takes it out, so the new agent reports to the tower.
const INTERNAL_ENV: &str = crate::vars::INTERNAL;

/// An answer that says `s`, and waits for his next words when `listen`.
fn reply(s: impl Into<String>, listen: bool) -> Reply {
    Reply { say: s.into(), listen, ..Reply::default() }
}

/// The first eight characters of an id, for the log. An agent is logged by this, never by its callsign, which
/// carries its team's name.
fn short_id(id: &str) -> &str {
    id.get(..8).unwrap_or(id)
}

/// A radio as the log names it: the start of its id (its pairing's relay channel), never the name he gave it.
fn radio_tag(radio: &str) -> String {
    format!("radio {}", short_id(radio))
}

/// A team as the log names it. Its id is its folder's path and its name is usually the folder's, so neither is
/// ever logged: a short digest of the id, the same each time, tells its lines apart.
fn team_tag(team: &TeamId) -> String {
    use sha2::{Digest, Sha256};
    airband_core::encode::hex(&Sha256::digest(team.as_str().as_bytes())[..4])
}

/// A folder one of his coding tools has had sessions in, as their records say (`adapters::worked_all`): the
/// folder, the tools, when.
type Worked = (String, Vec<String>, u64);

/// One radio's line: what it said is worked on in the order it was put here.
type Line = tokio::sync::mpsc::UnboundedSender<std::pin::Pin<Box<dyn std::future::Future<Output = ()> + Send>>>;

pub(crate) struct App {
    /// The settings while it runs: the only way to them ([`settings::Settings`]).
    pub(crate) settings: settings::Settings,
    store: Arc<Store>,
    /// Writes what changes in the state, off the lock.
    saver: saver::Saver,
    inner: Mutex<Inner>,
    /// The folders his coding tools have had sessions in, as last read from their records: read again every
    /// minute, never kept, and apart from the state, so reading them again changes nothing else.
    worked: Mutex<Vec<Worked>>,
    /// The events lately taken in, by their own ids: one sent again is taken once (see [`intake::Taken`]).
    events_taken: Mutex<intake::Taken>,
    /// How many requests for the whole chat are open right now: while there is one, it reads what agents say.
    readers: std::sync::atomic::AtomicU32,
    kick: Notify,
    /// Counts every change to the state, once it is let go: what a request held open waits on to look again,
    /// in place of looking every few hundred milliseconds. A waiter looks only, never changes, while it waits.
    changed: tokio::sync::watch::Sender<u64>,
    /// What each radio has said and the tower has yet to answer, in the order it came: one is finished before
    /// the next of the same radio is begun, so an agent gets what he said in the order he said it.
    said: Mutex<HashMap<String, Line>>,
    accounts: accounts::Kept,
    /// What each agent's tool takes as a command, as last found.
    commands: commands::Kept,
    /// Where each paired phone can be woken with a notification.
    push: push::Wake,
    /// Which paired radios have reached it.
    reached: reached::Reached,
    /// Every pairing being served, by its channel.
    served: relay_link::Served,
    /// What happened lately, as data, for `/v1/status`.
    trail: status::Trail,
    /// Held for a held agent while its holder is started again, so two deliveries to one whose holder has gone
    /// never start two holders on one session. One agent's never waits on another's.
    reviving: tasks::PerAgent<()>,
    /// Everything the tower keeps doing while it runs ([`tasks::Tasks`]).
    tasks: tasks::Tasks,
    /// The tools' records of the requests for leave still open, looked at by one job ([`permit::look_at_records`]).
    watching: permit::Watching,
    /// The processes on this computer, as the tower asks after them and starts and ends them.
    procs: Arc<dyn edges::procs::Procs + Send>,
    /// The files he attaches, as they arrive and are kept ([`attachments::Attachments`]).
    attachments: Arc<attachments::Attachments>,
    /// The way his words get to agents in place of the real ones ([`edges::deliver::AgentWays`]), when a test
    /// puts one there; the real ones need the tower itself, so they are made from it.
    deliverer: Option<Arc<dyn edges::deliver::Deliverer + Send>>,
    /// The addresses besides 127.0.0.1 the tower is listening on now: what a radio is told it can reach
    /// directly, so it is never told of one that is not served.
    listening: Mutex<Vec<std::net::Ipv4Addr>>,
    /// The sockets of its own on which sessions say what came of the messages they took
    /// ([`edges::replies::Replies`]).
    replies: edges::replies::Replies,
    /// What his other computers asked of agents here, and what agents here asked of them ([`peers::Peers`]).
    peers: peers::Peers,
    /// The triggers run here, their runs, and the questions agents put to him on purpose ([`schedules::Book`]).
    schedules: schedules::Book,
    /// What the engine keeps while the tower runs: who of his other computers is there, leases, cards out.
    engine: engine::Engine,
    /// Short-lived MCP sender claims from pre-tool hooks of multi-conversation harness daemons.
    mcp_claims: Mutex<Vec<http::McpClaimEntry>>,
}

impl App {
    /// The settings now.
    pub(crate) fn cfg(&self) -> Arc<Config> {
        self.settings.current()
    }
    /// The folders his coding tools have had sessions in, as last read.
    fn worked(&self) -> Vec<Worked> {
        crate::lock::held(&self.worked).clone()
    }
    /// Where a new agent can be started ([`Inner::launchable`]).
    fn launchable(&self) -> Vec<Place> {
        let worked = self.worked();
        self.read().launchable(&worked)
    }
}

/// The time of day as the log stamps it.
fn clock() -> String {
    let s = now_secs();
    format!("{:02}:{:02}:{:02}Z", s / 3600 % 24, s / 60 % 60, s % 60)
}
fn log(msg: impl AsRef<str>) {
    #[cfg(test)]
    logged::push(msg.as_ref());
    println!("{} {}", clock(), msg.as_ref());
}


/// What was written to the tower's log by any thread (a tokio worker, a blocking task, a link's own thread), for
/// a test to see that something is, or is never, written there. Kept for the whole run and never emptied, so one
/// test taking its lines never takes another's.
#[cfg(test)]
pub(crate) mod logged {
    static LINES: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
    thread_local!(static READ: std::cell::Cell<usize> = const { std::cell::Cell::new(0) });
    pub(super) fn push(line: &str) {
        crate::lock::held(&LINES).push(line.to_string());
    }
    /// Every line written, by any thread, since this thread last took them (since the run began, the first time).
    pub(crate) fn take() -> Vec<String> {
        let lines = crate::lock::held(&LINES);
        let from = READ.with(|r| r.replace(lines.len()));
        lines[from.min(lines.len())..].to_vec()
    }

    #[test]
    fn a_line_written_on_another_thread_is_seen() {
        take();
        std::thread::spawn(|| super::log("written off the test thread: k1-off-thread")).join().unwrap();
        assert!(take().iter().any(|l| l == "written off the test thread: k1-off-thread"));
    }
}
