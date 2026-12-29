//! What crosses to the host for the chat: its lines, the agents in it, their links and pictures, and the
//! words for why a line was not read aloud.
use super::*;

/// A mark on a line of the chat, for what is true of it beside its words.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum LineMark {
    /// No model read it, so it is shown as the agent wrote it.
    Unjudged,
    /// It was to be read out to him while he had reading aloud on, and was not, for this reason.
    NotRead { why: airband_core::radio::NotRead },
}

/// How a line is first drawn, before he opens or folds it himself: decided here from what is typed of it, and
/// never from its words. His own tap on a line wins, and is kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum Fold {
    /// All of it, laid out as the agent wrote it.
    Open,
    /// Its line: the summary, or the opening of what it says, with all of it a tap away.
    Folded,
}

impl Fold {
    /// How a line starts. A message between agents is for him to follow in passing: folded. A question still
    /// waiting on him is open; one settled (answered, let go, a request for leave that is over) folds. A note
    /// on the way is folded. A message the tower chose to show whole starts open.
    /// Everything else starts as its line.
    pub(crate) fn of(peer: bool, needs_you: bool, open: bool, fyi: bool, whole: bool) -> Fold {
        match () {
            _ if peer => Fold::Folded,
            _ if needs_you => if open { Fold::Open } else { Fold::Folded },
            _ if fyi => Fold::Folded,
            _ if whole => Fold::Open,
            _ => Fold::Folded,
        }
    }
}

/// What a mark says, in a sentence for him: shown when he asks.
#[uniffi::export]
pub fn mark_words(mark: LineMark) -> String {
    match mark {
        LineMark::Unjudged => "Shown as the agent wrote it. No summary was made.",
        LineMark::NotRead { why } => not_read(why),
    }
    .into()
}

/// Why something an agent said was not read out to him while he had reading aloud on, in words for him.
pub(crate) fn not_read(why: airband_core::radio::NotRead) -> &'static str {
    use airband_core::radio::NotRead;
    match why {
        NotRead::Routine => "Not read aloud. There was nothing in it you needed to hear.",
        NotRead::Superseded => "Not read aloud. The agent said something newer first.",
        NotRead::Answered => "Not read aloud. You had already answered the agent, or it had gone back to work.",
        NotRead::Dismissed => "Not read aloud. You let this question go.",
        NotRead::AgentGone => "Not read aloud. The agent had stopped running.",
        NotRead::Stale => "Not read aloud. It was said before you turned reading on.",
        NotRead::PermissionEnded => "Not read aloud. The request was over before its turn came.",
    }
}

impl ChatAgent {
    /// Called this now: every form of its name shown, from the typed parts, as the feed would give them.
    pub(crate) fn call(&mut self, c: airband_core::routing::Callsign) {
        (self.callsign, self.badge, self.number) = (c.shown(), c.badge(), c.shown_rest());
        (self.group, self.number_kept, self.named, self.with_team) = (c.project, c.number, c.named, c.with_team);
    }
    /// Its callsign as the typed parts it was made from.
    pub fn parts(&self) -> airband_core::routing::Callsign {
        airband_core::routing::Callsign { project: self.group.clone(), number: self.number_kept.clone(), named: self.named, with_team: self.with_team }
    }
}

/// How a request for leave ended, in a few words for him: what its line says after what it asked. Made from
/// what is typed of it alone.
pub(crate) fn request_ended(ended: &airband_core::radio::LeaveEnded) -> String {
    use airband_core::join::ClientKind;
    use airband_core::radio::RequestEnded;
    // where he answered it, when the client said
    let on = match ended.on {
        Some(ClientKind::Phone) => " on your phone",
        Some(ClientKind::Mac) => " on your Mac",
        Some(ClientKind::Pc) => " on your PC",
        Some(ClientKind::Other) | None => "",
    };
    // the agent's tool, by the name the catalogue gives it
    let tool = airband_core::catalog::current().tools.iter().find(|t| !ended.harness.is_empty() && t.id == ended.harness).map(|t| t.name.clone());
    match (ended.how, tool) {
        (RequestEnded::Allowed, _) => format!("Allowed{on}."),
        (RequestEnded::Refused, _) => format!("Denied{on}."),
        (RequestEnded::SettledThere, Some(tool)) => format!("Answered in {tool}."),
        (RequestEnded::SettledThere, None) => "Answered on your computer.".into(),
        (RequestEnded::RefusedByTool, Some(tool)) => format!("Denied by {tool}."),
        (RequestEnded::RefusedByTool, None) => "Denied by the agent\u{2019}s tool.".into(),
        (RequestEnded::AtKeyboard, Some(tool)) => format!("Expired: it\u{2019}s asking in {tool} now."),
        (RequestEnded::AtKeyboard, None) => "Expired: it\u{2019}s asking on your computer now.".into(),
        (RequestEnded::RanOut, Some(tool)) => format!("Expired: {tool} stopped waiting."),
        (RequestEnded::RanOut, None) => "Expired: the agent\u{2019}s tool stopped waiting.".into(),
        (RequestEnded::ToolLost, Some(tool)) => format!("Expired: lost touch with {tool}."),
        (RequestEnded::ToolLost, None) => "Expired: lost touch with the agent\u{2019}s tool.".into(),
        (RequestEnded::Replaced, _) => "Expired: the agent asked something newer.".into(),
        (RequestEnded::Gone, _) => "Expired: the agent moved on.".into(),
        (RequestEnded::AgentGone, _) => "Expired: the agent ended.".into(),
        (RequestEnded::TowerRestarted, _) => "Expired: Airband restarted.".into(),
        (RequestEnded::Other, _) => "Expired.".into(),
    }
}

pub(crate) fn chat(mut m: airband_core::radio::Message) -> ChatMessage {
    // A request for leave that is over offers nothing: no answers, never open, folded to what it asked and how
    // it ended, in the words here. Never a card he can act on.
    // the call it asks leave to make is drawn as itself, with what it wants and how it stands under it
    let call = m.call.take().map(|call| match &m.ended {
        Some(ended) => {
            let said = format!("{} {}", call.asked(), request_ended(ended));
            crate::desk::ChatCall::of(call, said)
        }
        None => crate::desk::ChatCall::waiting(call),
    });
    if let Some(ended) = m.ended.take() {
        m.text = format!("{} {}", ended.asked, request_ended(&ended));
        (m.options, m.recommended, m.multiple, m.permission, m.open) = (Vec::new(), None, false, false, false);
    }
    // a message between agents names both ends; any other line, whoever said it
    let ends = m.peer.as_mut().map(|p| (p.writer.take(), p.reader.take()));
    let (writer, reader) = match ends {
        Some((writer, reader)) => (writer.map(ChatWho::end).unwrap_or_else(|| ChatWho { name: m.from.clone(), ..ChatWho::default() }), reader.map(ChatWho::end)),
        None => (ChatWho { agent: m.agent.as_ref().map(|a| a.to_string()), name: m.from.clone(), badge: m.badge.clone(), ..ChatWho::default() }, None),
    };
    let fyi = m.kind == Some(Kind::Fyi) || m.peer.is_some() || (m.delivery == airband_core::radio::Delivery::Cancelled);
    let starts = Fold::of(m.peer.is_some(), m.kind == Some(Kind::NeedsYou), m.open, fyi, m.whole);
    ChatMessage { starts, seq: m.seq, id: m.id.into_string(), at: m.at, his: m.his, from: m.from, badge: m.badge, to_agents: m.to_agents, group: m.group, team: m.team.map(|t| t.to_string()).unwrap_or_default(), room: String::new(), to: m.to, needs_you: m.kind == Some(Kind::NeedsYou), fyi, stalled: m.kind == Some(Kind::Stalled), marks: (m.kind == Some(Kind::Unjudged)).then_some(LineMark::Unjudged).into_iter().chain(m.not_read.map(|why| LineMark::NotRead { why })).collect(), long: m.long, text: m.text, queued: (m.delivery == airband_core::radio::Delivery::Queued), held_there: (m.delivery == airband_core::radio::Delivery::HeldThere), seen: m.seen, options: m.options, recommended: m.recommended, multiple: m.multiple, permission: m.permission, always: m.always.filter(|_| m.permission && m.open), pictures: m.pictures.into_iter().map(|p| ChatPicture { id: p.id, width: p.width, height: p.height, on_phone: None, seconds: None, sent: None, video: p.video.map(|v| ChatVideo { id: v.id, bytes: v.bytes, on_phone: None }) }).collect(), files: m.files.into_iter().map(|f| ChatFile { name: f.name, bytes: f.bytes, sent: None, id: f.id }).collect(), links: m.links.into_iter().map(chat_link).collect(), agent: m.agent.map(|a| a.into_string()), station: None, computer_name: None, open: m.open, colour: None, read: m.read, own_session: m.own_session, answer_apart: false, news: m.news, sending: false, peer: m.peer.map(chat_peer), writer, reader, call, account: m.account }
}

pub(crate) fn chat_feed(mut feed: Feed) -> ChatFeed {
    // a request for leave that is over waits on nobody, whatever a computer says of it
    let over: std::collections::HashSet<String> = feed.messages.iter().filter(|m| m.ended.is_some()).map(|m| m.id.as_str().to_string()).collect();
    feed.open.retain(|id| !over.contains(id));
    ChatFeed {
        seq: feed.seq,
        messages: feed.messages.into_iter().map(chat).collect(),
        agents: feed.roster.into_iter().map(|r| {
            let mut agent = ChatAgent { id: r.id.into_string(), callsign: String::new(), badge: String::new(), group: String::new(), team: r.team.to_string(), room: String::new(), number: String::new(), number_kept: String::new(), named: false, with_team: false, harness: r.harness, waiting: r.waiting, state: r.state.into(), subagents: r.subagents, doing: r.doing, held: r.held, terminal: r.terminal, ends: r.ends, stops: r.stops, model: r.model, effort: r.effort, reaches: r.reach == airband_core::radio::Reach::Reaches, take_over: r.reach == airband_core::radio::Reach::NoWayIn { take_over: true } || (r.reach == airband_core::radio::Reach::Reaches && r.takes_over == Some(true)), commands: r.commands, tasks: r.tasks.into_iter().map(|t| crate::AgentTask { title: t.title, status: t.status.into() }).collect(), taking_over: r.taking_over, gives_back: false, settings: r.settings, archived: r.archived, hidden: r.hidden, reports_to: r.reports_to.filter(|l| !l.trim().is_empty()), defined_as: r.defined_as.filter(|d| !d.trim().is_empty()), defined_id: r.defined_id.filter(|d| !d.trim().is_empty()), builder_for: r.builder_for.filter(|b| !b.trim().is_empty()), unstarted: r.unstarted, was_working: r.was_working, renames: r.renames == Some(true), team_key: r.team_key, folder_key: r.folder_key, team_colour: r.team_colour, active_at: r.active_at, numbered_at: r.numbered_at };
            agent.call(r.callsign);
            agent
        }).collect(),
        quick: feed.quick.into_iter().map(|q| QuickMessage { label: q.label, text: q.text }).collect(),
        open: feed.open,
        reads_failed: feed.reads_failed.map(|trouble| trouble.said(&feed.reads)).unwrap_or_default(),
        reads: feed.reads,
        station: feed.station,
        model: feed.model,
    }
}

/// One line of the chat: something an agent said, cut to a line or two, or something he said.
#[derive(Clone, PartialEq, uniffi::Record)]
pub struct ChatMessage {
    pub seq: u64,
    pub id: String,
    /// Milliseconds since 1970.
    pub at: u64,
    /// What to show it as coming from: a callsign, or a label for him.
    pub from: String,
    /// He said it.
    pub his: bool,
    /// What its team is called, to show.
    pub group: String,
    /// Its team's id on the computer that has it.
    pub team: String,
    /// The room it belongs to on his screen: that computer and that team, as one id. What views and colours
    /// go by. Empty for a message of his to several teams.
    pub room: String,
    /// For his messages: who it went to.
    pub to: Vec<String>,
    /// For his messages: the ids of the agents it went to.
    pub to_agents: Vec<String>,
    /// The agent is stopped until he answers or acts.
    pub needs_you: bool,
    /// Not worth his attention: show it dimmed or folded away. Every message between agents is ([`Self::peer`]).
    pub fyi: bool,
    /// The agent stopped here without finishing or asking: it needs a poke.
    pub stalled: bool,
    /// What is true of it beside its words, each shown as a small mark: no model read it, or it was not read
    /// aloud and why ([`mark_words`]).
    pub marks: Vec<LineMark>,
    pub text: String,
    /// It is shown folded to its first lines, with a tap to open it: there is more than `text` says (`more(id)`
    /// has it), or `text` itself runs past a few lines. The one rule for this.
    pub long: bool,
    /// His own words, waiting for the agent to stop what it is doing. He can still take them back.
    pub queued: bool,
    /// His own words, held at his computer by the agent's tool until he lets them in there.
    pub held_there: bool,
    /// For his own words: when the agent took them in, in milliseconds since 1970. Nothing while that is not known.
    pub seen: Option<u64>,
    /// Answers he can give with one tap: show each as a button and send the one tapped with `re` set to this message.
    pub options: Vec<String>,
    /// Which of `options` the agent itself recommended, if it said. Mark only that one; with none, mark none.
    pub recommended: Option<u32>,
    /// He may pick several of `options`: each toggles a mark, and [`crate::desk::Desk::pick_several`] sends all he
    /// marked at once. His own words still answer it.
    pub multiple: bool,
    /// A request for permission to do one thing on his computer. Offer its two answers and his own words, and
    /// never a "do what you think best".
    pub permission: bool,
    /// With `permission`: its tool also offers to allow it from now on, and this says what that would allow, in
    /// words that finish "Always allow …". Offer it as a third answer ([`crate::Tapped::AlwaysAllow`]); nothing
    /// when the tool offers none.
    pub always: Option<String>,
    /// Pictures that go with it, the ones the agent meant him to see first. `picture(id)` fetches one.
    pub pictures: Vec<ChatPicture>,
    /// For his own line: the files he attached that have no picture (a PDF, a spreadsheet), each shown as a chip
    /// by its name and size.
    pub files: Vec<ChatFile>,
    /// The things at web addresses that go with it (a pull request, an artifact, a plain link). The short text
    /// leaves them out: show each as a card that opens its address.
    pub links: Vec<ChatLink>,
    /// The agent that said it: stable while that agent runs, whatever it is called. Nothing for his own messages.
    pub agent: Option<String>,
    /// Which computer it came from, by its [`crate::DeskComputer::id`], when he is paired with several and a
    /// [`Desk`] merged them. Nothing otherwise.
    pub station: Option<String>,
    /// That computer's name, to show beside who said it, when he is paired with several. Nothing otherwise.
    pub computer_name: Option<String>,
    /// It needs him and nothing has answered it yet. An inbox shows these.
    pub open: bool,
    /// Two characters for who said it ("S3", "CP"), and its team's place in the host's list of team colours.
    /// A [`Desk`] fills these in; empty and 0 otherwise, and always for his own messages.
    pub badge: String,
    pub colour: Option<u8>,
    /// It holds something to read whole, called this ("the refund email"): offer the full message under that
    /// name. [`Desk::full`] fetches it.
    pub read: Option<String>,
    /// The agent takes this answer only from him in its own session. If the tower does not run that agent,
    /// an answer from here will not count: say so, and offer to take it over.
    pub own_session: bool,
    /// It is `own_session`, and the tower does not run the agent that asked: an answer from here would reach
    /// it as a passed-on message, and it would ask again. Show why in place of the answers to tap, and offer to
    /// take it over; his own words, spoken or typed, still go to it as any message does. A [`Desk`] fills this in;
    /// false otherwise.
    pub answer_apart: bool,
    /// It is news: it deserves a notification and is still to be heard. False once it stops being news; its
    /// notification stays on his phone.
    pub news: bool,
    /// His, on its way: his computer's chat does not have it yet. It is drawn as it will be once it does,
    /// under the same id, so nothing moves when it arrives. A [`Desk`] fills this in; false otherwise.
    pub sending: bool,
    /// It is a message between agents on two of his computers: tapping it opens their whole conversation
    /// ([`Desk::open_thread`]). Nothing for any other line.
    pub peer: Option<ChatPeer>,
    /// Who wrote it, as its header draws them: the agent's badge, its name, and the picture of its computer.
    /// For a message between agents, the agent on either computer that wrote it.
    pub writer: ChatWho,
    /// For a message between agents: the agent it was written to, drawn after the writer the same way. For his
    /// own line to one agent the desk has, that agent. Nothing for any other line.
    pub reader: Option<ChatWho>,
    /// How it is first drawn ([`Fold::of`]). A question's follows whether it is still open.
    pub starts: Fold,
    /// A request for leave to call a tool its agent's tool has no words for: the call itself, drawn as its card
    /// in place of `text` ([`crate::desk::ChatCall`]). Never its input as JSON. Nothing for any other line.
    pub call: Option<crate::desk::ChatCall>,
    /// It tells him of a failed turn that is the account's (its usage limit, its sign-in, its bill), which switching
    /// to another account fixes: offer the accounts of the computer it came from ([`Self::station`]) a tap away,
    /// in the words of [`crate::desk::account_fix`]. Nothing for any other line.
    pub account: Option<airband_core::failure::AccountProblem>,
}

/// An agent at the head of a line, by the typed parts its header is drawn from: its badge on its colour, what it
/// is called, and the computer it is on. Every line's header is drawn from these, one way.
#[derive(Debug, Clone, Default, PartialEq, uniffi::Record)]
pub struct ChatWho {
    /// The agent, by id, when it is known.
    pub agent: Option<String>,
    /// What it is called now.
    pub name: String,
    /// What its team is called now, shown after its name: nothing when its team is not known, or when the
    /// agent is called just what its team is.
    pub team: Option<String>,
    /// Its two characters; empty when no computer he is paired with has it now.
    pub badge: String,
    /// Its team's place in the host's list of team colours.
    pub colour: Option<u8>,
    /// The computer it is on, by its [`crate::DeskComputer::id`], to show as that computer's picture: only when
    /// he has several, and that computer is known.
    pub computer: Option<String>,
}

impl ChatWho {
    /// One end of a message between agents as the computer that made the line named it, before the desk knows
    /// more of it: with the badge and team colour it was drawn in then, when that computer said them (the
    /// colour as he chose it, a place in a list of any length: the desk counts it round to its own).
    pub(crate) fn end(e: airband_core::radio::PeerEnd) -> ChatWho {
        ChatWho { agent: e.id.map(|a| a.into_string()), name: e.agent, badge: e.badge.unwrap_or_default(), colour: e.colour, ..ChatWho::default() }
    }
    /// An agent the desk has, as it is now.
    pub(crate) fn agent(a: &ChatAgent, colour: Option<u8>, computer: Option<String>) -> ChatWho {
        ChatWho { agent: Some(a.id.clone()), name: a.callsign.clone(), team: ChatWho::team_of(a), badge: a.badge.clone(), colour, computer }
    }
    /// What an agent's team is called, to show after its name: the one place a header takes it from, so a team
    /// renamed is shown by its new name. Nothing when the agent is called just that.
    pub(crate) fn team_of(a: &ChatAgent) -> Option<String> {
        (!a.group.is_empty() && a.group != a.callsign).then(|| a.group.clone())
    }
}

impl ChatMessage {
    /// Its writer as its own fields say: whoever said a line that is not between agents, with its team as the
    /// desk has that agent now.
    pub(crate) fn said_by(&self, agents: &[&ChatAgent]) -> ChatWho {
        let team = self.agent.as_ref().and_then(|id| agents.iter().find(|a| a.id == *id)).and_then(|a| ChatWho::team_of(a));
        ChatWho { agent: self.agent.clone(), name: self.from.clone(), team, badge: self.badge.clone(), colour: self.colour, computer: self.station.clone() }
    }
    /// The same line, open (waiting on him) or not as the desk now knows it, starting as that makes it.
    pub(crate) fn opened(self, open: bool) -> ChatMessage {
        let starts = if self.needs_you && self.peer.is_none() { Fold::of(false, true, open, self.fyi, false) } else { self.starts };
        ChatMessage { open, starts, ..self }
    }
}

/// What a line that is a message between agents on two computers says of it.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ChatPeer {
    /// The conversation it is part of.
    pub thread: String,
    /// The agents whose chat it shows in, by id: the one on each computer that asked or was asked. None when it
    /// is an agent's own answer, which its chat already has as its own line.
    pub agents: Vec<String>,
    /// The agent that wrote it, by id, when a computer that has that agent says: his answer to the line goes to it.
    pub writer: Option<String>,
}

pub(crate) fn chat_peer(p: airband_core::radio::PeerLine) -> ChatPeer {
    let writer = p.agent.clone().filter(|_| p.wrote || p.own_answer).map(|a| a.into_string());
    ChatPeer { thread: p.thread, agents: p.agent.filter(|_| !p.own_answer).map(|a| a.into_string()).into_iter().collect(), writer }
}

/// Something at a web address that goes with a message. One whose maker's tool said what it is has a `kind`
/// and usually a `title`: show it as a card. One nothing was said about has neither: show it as a small
/// button called by its `host`. A host draws every kind the same way; it has no list of kinds of its own.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ChatLink {
    /// Where a tap goes. Opened as an ordinary address, the phone hands it to the app that owns such
    /// addresses when one is installed, and to the browser otherwise.
    pub address: String,
    /// What kind of thing it is, in his words ("Pull request"). Empty when no tool said.
    pub kind: String,
    /// The name of the mark to show beside it, in the platform's symbol set. Empty when no tool said.
    pub symbol: String,
    /// What it is called, as the tool that made it said. Empty when it did not.
    pub title: String,
    /// The site it is at: "github.com".
    pub host: String,
}

pub(crate) fn chat_link(l: airband_core::links::Link) -> ChatLink {
    ChatLink { address: l.address, kind: l.name, symbol: l.symbol, title: l.title.unwrap_or_default(), host: l.host }
}

/// A picture an agent looked at or made for him. The size is known before the picture is fetched, so a host
/// can lay it out at once.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ChatPicture {
    pub id: String,
    pub width: u32,
    pub height: u32,
    /// A file he attached himself: a picture of it on this phone (the photo, or a video's first frame), shown
    /// from the moment he sends it and in place of the computer's copy, so it never changes size or flashes.
    pub on_phone: Option<String>,
    /// For a video he attached: how long it is, in seconds.
    pub seconds: Option<f64>,
    /// While it is on its way to his computer: how much of it has got there, from 0 to 1.
    pub sent: Option<f64>,
    /// The picture is a video's first frame: the video, to play. Nothing for a picture.
    pub video: Option<ChatVideo>,
}

/// A file he attached that has no picture, as his line shows it: its name and how large it is.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ChatFile {
    /// What it is called: as he picked it while the phone holds his line, then as his computer keeps it.
    pub name: String,
    pub bytes: u64,
    /// While it is on its way to his computer: how much of it has got there, from 0 to 1.
    pub sent: Option<f64>,
    /// For a file an agent sent him: its id on his computer, to open it by ([`crate::Desk::open_file`]).
    pub id: Option<String>,
}

/// A video in the chat, to play ([`crate::Desk::open_video`]).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ChatVideo {
    /// Its id on his computer, which has it.
    pub id: String,
    /// How large it is.
    pub bytes: u64,
    /// The video as a file on this phone, when it is kept here: one he sent from this phone, or one fetched
    /// before. Nothing means it is fetched from his computer when he plays it.
    pub on_phone: Option<String>,
}

/// An agent as a computer's feed tells it, for the desk's own use: the app is shown each as a [`crate::DeskMember`].
#[derive(Debug, Clone, PartialEq)]
pub struct ChatAgent {
    /// Stable while the agent runs.
    pub id: String,
    pub callsign: String,
    /// Its two characters.
    pub badge: String,
    /// What its team is called, to show.
    pub group: String,
    /// Its team's id on the computer that has it.
    pub team: String,
    /// Its room on his screen: that computer and that team, as one id.
    pub room: String,
    /// What tells it from the others of its team: the part of its callsign after the team's name.
    pub number: String,
    /// That part is a name he gave the session, not a number his computer handed out.
    pub named: bool,
    /// He gave that name with its team's in front, so it is shown whole ([`airband_core::routing::Callsign::with_team`]).
    pub with_team: bool,
    /// That part as his computer keeps it (a number as its word), for telling his other computers which names
    /// are taken.
    pub number_kept: String,
    pub harness: String,
    pub waiting: bool,
    pub state: AgentState,
    /// How many subagents it has running.
    pub subagents: u32,
    /// What it is doing right now, in a few words, while it works and its harness can say.
    pub doing: Option<String>,
    /// The tower runs it itself, so his words reach it as his own.
    pub held: bool,
    /// It is known to run in a terminal of his. Not known for an agent in its own tool's app.
    pub terminal: bool,
    /// He can end it from here.
    pub ends: bool,
    /// He can stop what it is doing from here, as its computer says by its own rule. Nothing when its computer
    /// does not say (its airband is older than `airband.radio/9`): then it is not known.
    pub stops: Option<bool>,
    /// He can give it back to a terminal of his own. Always false now: no radio offers Give back to the
    /// terminal, whatever its computer says (`gives_back`), so no menu or list shows it.
    pub gives_back: bool,
    /// The model it runs on ("Opus 4.7") and how hard it is set to think ("high"), when its harness can say.
    pub model: Option<String>,
    pub effort: Option<String>,
    /// His words reach it. When they cannot, its computer has nowhere to send it messages.
    pub reaches: bool,
    /// They cannot reach it, and its computer can take it over, after which they do.
    pub take_over: bool,
    /// How many times its tool has listed its commands anew: its list is asked for again when this changes.
    pub commands: u64,
    /// Its task list, in order, when its tool keeps one; empty when there is none.
    pub tasks: Vec<crate::AgentTask>,
    /// A take-over he asked for, as its computer says it: under way, or failed and why.
    pub taking_over: Option<airband_core::radio::TakingOver>,
    /// How many times its settings have been changed: they are fetched again when this changes.
    pub settings: u64,
    /// He put it away: left out of the chat and its team, and listed apart.
    pub archived: bool,
    /// He hid it: not followed at all. Its lines are left out everywhere, it is never read aloud, and it is listed
    /// apart from the agents he put away. It runs on, and what it asks stays at its own keyboard.
    pub hidden: bool,
    /// The lead it works for, by the name it goes by in airband's memory, when it is a worker of an agent team
    /// ([`airband_core::radio::RosterEntry::reports_to`]): left out of the list of agents and the chips, and found
    /// under its lead. Not the same as hidden: its chat opens as any other's.
    pub reports_to: Option<String>,
    /// Its name in memory, for one defined there (0.9.40 on): what its workers name as their lead.
    pub defined_as: Option<String>,
    /// Its immutable charter id in memory, stable across renames, restarts, and handoffs.
    pub defined_id: Option<String>,
    /// While this session is an open Agent Builder started from another chat, that source chat's id.
    pub builder_for: Option<String>,
    /// Its computer runs it and has not started it since that computer's airband started: it starts when it is
    /// next spoken to, or when he asks ([`crate::Desk::restart_agent`]). False from a computer older than this.
    pub unstarted: bool,
    /// With `unstarted`: it was in the middle of work when its process ended.
    pub was_working: bool,
    /// He can give it a name of its own ([`crate::Desk::rename_agent`]): its computer says so. False when its
    /// computer is older, and then no Rename is offered.
    pub renames: bool,
    /// Which project its team is, the same on every computer ([`airband_core::routing::TeamKey`]): agents of every
    /// computer whose teams have the same one are in one room. Nothing from a computer older than keys.
    pub team_key: Option<airband_core::routing::TeamKey>,
    /// Which project the folder it was opened in is: what a move of his names, so the agents opened there go
    /// where he put it. Nothing from a computer older than keys, and then it moves only on its own computer.
    pub folder_key: Option<airband_core::routing::TeamKey>,
    /// The colour he chose for its team, as its computer keeps it: drawn over the one this device gave it.
    /// Nothing while he chose none, and from a computer older than team colours.
    pub team_colour: Option<u8>,
    /// When its computer gave it the number it goes by ([`airband_core::radio::RosterEntry::numbered_at`]): told
    /// to his other computers, so of two given one number the one that had it first keeps it.
    pub numbered_at: Option<u64>,
    /// When its computer last saw it working, to the minute. Older towers omit this.
    pub active_at: Option<u64>,
}

/// Something he says all the time, as a button: `label` is what the button says, `text` what is sent.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct QuickMessage {
    pub label: String,
    pub text: String,
}

/// What a computer's feed holds, for the radio and the desk: never handed to the app as it is.
#[derive(Debug, Clone, PartialEq)]
pub struct ChatFeed {
    pub messages: Vec<ChatMessage>,
    pub agents: Vec<ChatAgent>,
    /// Pass this as `after` next time.
    pub seq: u64,
    /// The quick messages to offer: the standard ones, then his own.
    pub quick: Vec<QuickMessage>,
    /// Ids of every message still waiting on him, current as of this answer. The inbox is exactly these.
    pub open: Vec<String>,
    /// What the tower's computer is called, for an app paired with more than one.
    pub station: String,
    /// The identifier of its model, as its system gives it. Empty when it gives none.
    pub model: String,
    /// What reads the agents' messages on that computer, by name. Empty when nothing does.
    pub reads: String,
    /// Why what reads there could not, the last time it was asked, in words for him. Empty while it works.
    pub reads_failed: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An agent's task list comes to the desk as its tool keeps it, and a computer that sends none (an older one,
    /// or an agent whose tool keeps no list) gives an empty one.
    #[test]
    fn an_agents_task_list_is_read_from_the_roster_and_none_is_an_empty_list() {
        let entry = |tasks: &str| format!(r#"{{"id":"a1","callsign":{{"project":"shop","number":"2","named":false}},"team":"shop","harness":"claude-code","waiting":false,"state":"working","reach":{{"kind":"reaches"}}{tasks}}}"#);
        let feed = |roster: String| -> Feed { serde_json::from_str(&format!(r#"{{"schema":"airband.radio/8","messages":[],"roster":[{roster}],"seq":1}}"#)).unwrap() };
        let with = chat_feed(feed(entry(r#","tasks":[{"id":"1","title":"write a","status":"done"},{"id":"2","title":"write b","status":"active"},{"id":"3","title":"write c","status":"todo"}]"#)));
        assert_eq!(with.agents[0].tasks, [AgentTask { title: "write a".into(), status: TaskStatus::Done }, AgentTask { title: "write b".into(), status: TaskStatus::Active }, AgentTask { title: "write c".into(), status: TaskStatus::Todo }]);
        assert!(chat_feed(feed(entry(""))).agents[0].tasks.is_empty());
    }

    /// One he started in a terminal that airband reaches can still be taken over when its computer says so; one it
    /// runs, or a computer that says nothing of it, is not offered it.
    #[test]
    fn an_agent_airband_reaches_but_does_not_run_can_be_taken_over_when_its_computer_says_so() {
        let entry = |held: bool, more: &str| format!(r#"{{"id":"a1","callsign":{{"project":"shop","number":"2","named":false}},"team":"shop","harness":"claude-code","waiting":false,"state":"working","held":{held},"reach":{{"kind":"reaches"}}{more}}}"#);
        let feed = |roster: String| -> Feed { serde_json::from_str(&format!(r#"{{"schema":"airband.radio/9","messages":[],"roster":[{roster}],"seq":1}}"#)).unwrap() };
        assert!(chat_feed(feed(entry(false, r#","takes_over":true"#))).agents[0].take_over);
        assert!(!chat_feed(feed(entry(false, r#","takes_over":false"#))).agents[0].take_over);
        assert!(!chat_feed(feed(entry(false, ""))).agents[0].take_over);
    }

    #[test]
    fn what_is_true_of_a_line_crosses_as_marks_and_is_worded_only_when_asked() {
        let mut m: airband_core::radio::Message = serde_json::from_value(serde_json::json!({ "seq": 1, "id": "m1", "at": 1, "from": "shop 1", "group": "shop", "kind": "unjudged", "text": "as written", "not_read": "stale" })).unwrap();
        assert_eq!(chat(m.clone()).marks, [LineMark::Unjudged, LineMark::NotRead { why: airband_core::radio::NotRead::Stale }]);
        assert_eq!(mark_words(LineMark::NotRead { why: airband_core::radio::NotRead::Stale }), "Not read aloud. It was said before you turned reading on.");
        m.kind = Some(Kind::Report);
        m.not_read = None;
        assert!(chat(m).marks.is_empty());
    }

    /// A message between agents is a note however it was summed up: one no model read carries the mark of it,
    /// and is a note all the same.
    #[test]
    fn a_message_between_agents_is_a_note_with_or_without_a_summary() {
        let line = |kind: &str| -> airband_core::radio::Message { serde_json::from_value(serde_json::json!({ "seq": 1, "id": "m1", "at": 1, "from": "windows · site → mac · shop", "group": "shop", "kind": kind, "text": "words", "peer": { "thread": "th1", "agent": "a1" } })).unwrap() };
        let summed = chat(line("fyi"));
        assert!(summed.fyi && summed.marks.is_empty());
        let as_written = chat(line("unjudged"));
        assert!(as_written.fyi && !as_written.needs_you);
        assert_eq!(as_written.marks, [LineMark::Unjudged]);
    }

    /// How a line starts is told from its typed facts alone: the same words start each way.
    #[test]
    fn how_a_line_starts_is_told_from_what_is_typed_of_it() {
        let line = |more: serde_json::Value| -> ChatMessage {
            let mut m = serde_json::json!({ "seq": 1, "id": "m1", "at": 1, "from": "shop 1", "group": "shop", "text": "words", "long": true });
            m.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
            chat(serde_json::from_value(m).unwrap())
        };
        use serde_json::json;
        // the model chose to give him all of it: open
        assert_eq!(line(json!({ "kind": "report", "whole": true })).starts, Fold::Open);
        // a summary, or none made: its line, as before
        assert_eq!(line(json!({ "kind": "report" })).starts, Fold::Folded);
        assert_eq!(line(json!({ "kind": "unjudged" })).starts, Fold::Folded);
        // between agents: folded, whatever the model chose
        assert_eq!(line(json!({ "kind": "fyi", "whole": true, "peer": { "thread": "th1" } })).starts, Fold::Folded);
        assert_eq!(line(json!({ "kind": "unjudged", "peer": { "thread": "th1" } })).starts, Fold::Folded);
        // a note on the way: folded
        assert_eq!(line(json!({ "kind": "fyi", "whole": true })).starts, Fold::Folded);
        // a question waiting on him is open; answered, or a request for leave that is over, it folds
        let asking = line(json!({ "kind": "needs-you", "open": true, "permission": true }));
        assert_eq!(asking.starts, Fold::Open);
        assert_eq!(line(json!({ "kind": "needs-you", "whole": true })).starts, Fold::Folded);
        assert_eq!(asking.clone().opened(false).starts, Fold::Folded, "answered on the phone: it folds");
        assert_eq!(asking.opened(true).starts, Fold::Open);
        // whether a line other than a question waits on him changes nothing
        assert_eq!(line(json!({ "kind": "report", "whole": true })).opened(false).starts, Fold::Open);
    }

    /// A request for leave that is over is a folded line with nothing to tap: what it asked and how it ended, in
    /// the words here, from what is typed of it. Even a computer that still counts it as open, or still sends its
    /// buttons, does not make it a card he can act on.
    #[test]
    fn a_request_for_leave_that_ended_is_a_folded_line_with_no_answers() {
        use serde_json::json;
        let request = |ended: serde_json::Value| -> airband_core::radio::Message {
            serde_json::from_value(json!({ "seq": 1, "id": "m1", "at": 1, "from": "shop 1", "group": "shop", "kind": "needs-you", "text": "Wants to run `make`. Its time ran out.", "options": ["Allow", "Deny"], "permission": true, "open": true, "ended": ended })).unwrap()
        };
        let shown = |how: &str, more: serde_json::Value| {
            let mut ended = json!({ "how": how, "asked": "Wants to run `make`." });
            ended.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
            chat(request(ended))
        };
        let gone = shown("gone", json!({}));
        assert!(!gone.permission && gone.options.is_empty() && !gone.open && !gone.multiple && gone.recommended.is_none());
        assert_eq!(gone.starts, Fold::Folded);
        assert_eq!(gone.text, "Wants to run `make`. Expired: the agent moved on.");
        // not open, so no answers are drawn under it; and were they asked for, never Allow, Deny or its options
        assert!(crate::desk::answer_buttons(gone.permission, gone.options.clone(), gone.recommended).iter().all(|b| b.tapped == crate::desk::Tapped::YourCall));
        assert_eq!(gone.clone().opened(false).starts, Fold::Folded);
        let words = |how: &str, more: serde_json::Value| shown(how, more).text.trim_start_matches("Wants to run `make`. ").to_string();
        assert_eq!(words("allowed", json!({ "on": "mac" })), "Allowed on your Mac.");
        assert_eq!(words("refused", json!({ "on": "phone" })), "Denied on your phone.");
        assert_eq!(words("allowed", json!({})), "Allowed.");
        assert_eq!(words("settled-there", json!({ "harness": "claude-code" })), "Answered in Claude Code.");
        assert_eq!(words("settled-there", json!({})), "Answered on your computer.");
        assert_eq!(words("ran-out", json!({ "harness": "claude-code" })), "Expired: Claude Code stopped waiting.");
        assert_eq!(words("agent-gone", json!({})), "Expired: the agent ended.");
        assert_eq!(words("tower-restarted", json!({})), "Expired: Airband restarted.");
        assert_eq!(words("replaced", json!({})), "Expired: the agent asked something newer.");
        // a way a later computer knows and this build does not: over all the same
        assert_eq!(words("some-new-way", json!({})), "Expired.");
        // a computer that still counts it as waiting: it waits on nobody here
        let feed: Feed = serde_json::from_value(json!({ "schema": "airband.radio/9", "messages": [request(json!({ "how": "gone", "asked": "Wants to run `make`." }))], "roster": [], "seq": 1, "open": ["m1", "q2"] })).unwrap();
        assert_eq!(chat_feed(feed).open, ["q2"]);
    }
}
