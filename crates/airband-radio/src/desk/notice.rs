//! A notification, opened on the device: what it says and how a button answers it. No desk is needed.
use super::*;

/// What a notification says once this device has opened it: everything a host needs to show it and to send an
/// answer to it, with the app running or not.
#[derive(Clone, PartialEq, Eq, uniffi::Record)]
pub struct OpenedNotice {
    /// The computer it came from, for [`Desk::answer_now`].
    pub station: String,
    /// The message it is about.
    pub message: String,
    /// Who sent it, as the app shows the name.
    pub title: String,
    /// The computer's name, when he has more than one.
    pub subtitle: String,
    pub body: String,
    /// The agent's two characters, and its team's place in the host's list of team colours: nothing for a team
    /// the phone has not given one yet, which is drawn with no team colour.
    pub badge: String,
    pub colour: Option<u8>,
    /// The agent's team and its id: where the app opens when he taps the notification.
    pub room: String,
    pub agent: String,
    /// It is a question to him (not a report).
    pub question: bool,
    /// Answers to offer as buttons.
    pub options: Vec<String>,
    /// It asks permission: the buttons are Allow and Deny, and words of his own refuse it.
    pub permission: bool,
    /// The buttons it carries, as a set the host has registered under a name of its own.
    pub buttons: NoticeButtonSet,
    /// Who it is from, the same for every notice of that agent on that computer: the thread it is grouped in,
    /// and the sender the system groups it under.
    pub thread: String,
    /// How hard it breaks in on him.
    pub level: NoticeLevel,
    /// What its agent is doing as its computer sent it, as the roster says it. Nothing when its computer does not
    /// say (its airband is older): then it is not known.
    pub state: Option<crate::AgentState>,
    /// The tag the system keeps it under, the same for every notification about this message: what newer words
    /// for it take the place of.
    pub tag: String,
    /// The message's change count when it was sent: opened from here, the app follows the chat at least this
    /// far before it shows the message ([`Desk::open_message`]).
    pub rev: u64,
    /// It is the message's notification again in newer words (its summary, made after he was woken with the
    /// message as written): it takes the place of the one kept under `tag`, at [`NoticeLevel::Passive`], and
    /// the host shows nothing for it when that one is no longer there (he has put it away).
    pub replacing: bool,
    /// It asks who his words are for (his computer could not tell): the agents they could be for, likeliest
    /// first, are its buttons, in that order. Nothing for any other notification.
    pub who_for: Option<NoticeWhoFor>,
    /// How many of its computer's agents wait on him as it was sent: what the host keeps for its icon badge
    /// ([`crate::SharedFolder::keep_asking_heard`]). Nothing from a computer whose airband is older.
    pub asking: Option<u32>,
}

/// How many of one computer's agents wait on him, as a notification from it said.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct NoticeAsking {
    /// The computer, by its [`DeskComputer::id`].
    pub computer: String,
    pub asking: u32,
}

/// A notification asking who his words are for: the words, and the agents to pick from.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct NoticeWhoFor {
    /// The id his words are held under on his computer: what his pick answers.
    pub held: String,
    /// His words, cut to fit when they are long (`cut`).
    pub words: String,
    pub cut: bool,
    /// The agents they could be for, likeliest first: each by id, as a screen shows its name, its badge and the
    /// computer that has it.
    pub candidates: Vec<NoticeCandidate>,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct NoticeCandidate {
    pub agent: String,
    pub name: String,
    pub badge: String,
    pub computer: String,
}

/// How hard a notification breaks in on him, as the host's system has it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, uniffi::Enum)]
#[serde(rename_all = "kebab-case")]
pub enum NoticeLevel {
    /// An agent is held waiting on his answer: it comes through a focus he has on, with its sound.
    TimeSensitive,
    /// A report, a question that holds nothing up: shown and sounded as the system usually does.
    Active,
    /// Newer words for a notification already shown: put in its place with no sound, no banner, and the screen
    /// left dark. He was woken for it once.
    Passive,
}

impl NoticeLevel {
    /// The level for a notification, from what the tower says it is.
    pub(super) fn of(n: &airband_core::radio::Notice) -> NoticeLevel {
        match (n.replacing, n.holding) {
            (true, _) => NoticeLevel::Passive,
            (false, true) => NoticeLevel::TimeSensitive,
            (false, false) => NoticeLevel::Active,
        }
    }
}
/// What a button under a question stood for.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum Tapped {
    /// Yes to a request for leave.
    Allow,
    /// No to one.
    Deny,
    /// Yes to one, from now on: as its tool offered it ([`crate::ChatMessage::always`]).
    AlwaysAllow,
    /// One of the answers the message offered, by its place in the list.
    Option { index: u32 },
    /// The question handed back to the agent that asked it: it decides.
    YourCall,
}
impl Tapped {
    pub(super) fn act(&self) -> Act {
        match self {
            Tapped::Allow => Act::Verdict { allow: true, always: false },
            Tapped::Deny => Act::Verdict { allow: false, always: false },
            Tapped::AlwaysAllow => Act::Verdict { allow: true, always: true },
            Tapped::Option { index } => Act::Option { index: *index },
            Tapped::YourCall => Act::YourCall,
        }
    }
    /// What the chat shows for a button with words of its own. Nothing for an option, whose words are the
    /// message's.
    pub(super) fn words(&self) -> String {
        match self {
            Tapped::Allow => airband_core::radio::ALLOW.to_string(),
            Tapped::Deny => airband_core::radio::DENY.to_string(),
            Tapped::AlwaysAllow => airband_core::radio::ALWAYS_ALLOW.to_string(),
            Tapped::YourCall => airband_core::routing::YOUR_CALL.to_string(),
            Tapped::Option { .. } => String::new(),
        }
    }
    /// What its button says, on one line.
    fn label(&self) -> String {
        match self {
            Tapped::YourCall => YOUR_CALL_BUTTON.into(),
            _ => self.words(),
        }
    }
}
/// The button that hands a question back to the agent that asked it: YO/LO, his own name for it, kept as it is
/// by every pass over the app's words. On one line where two cannot stack (the car's list); stacked
/// ([`YOUR_CALL_STACKED`]) on the phone; read out as [`YOUR_CALL_HEARD`]. What it sends is
/// [`airband_core::routing::YOUR_CALL`].
const YOUR_CALL_BUTTON: &str = "YOLO";
const YOUR_CALL_STACKED: &str = "YO\nLO";
const YOUR_CALL_HEARD: &str = "Your call";
/// Which set of buttons a notification carries.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, uniffi::Enum)]
#[serde(rename_all = "kebab-case")]
pub enum NoticeButtonSet {
    /// Allow (with the phone unlocked), Deny, and a reply box.
    Permit,
    /// A request for leave shown by its opening: Deny and a reply box, and no Allow under part of a command.
    /// He opens it to read all of it and allow it.
    PermitAfterReading,
    /// The question's own answers, and a reply box.
    Answers,
    /// A reply box alone.
    Reply,
}

/// Why a notification could not be opened on this device. It is then shown as the push service delivered it,
/// in the same few words for every notification, and this is kept in the connection record.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, uniffi::Enum)]
#[serde(rename_all = "kebab-case", tag = "why")]
pub enum NoticeTrouble {
    /// No pairing a notification can come through (one through a relay) is kept on this device.
    NoPairings,
    /// A pairing kept on this device could not be read, and none that could opens it.
    PairingUnreadable,
    /// The pairings could not be read where they are kept (the host's error code).
    KeysUnreadable { status: i32 },
    /// It carried nothing sealed, or what it carried is not base64.
    NotSealed,
    /// None of the pairings kept here opens it.
    NoPairingOpensIt,
    /// It opened, but is not a notification of this version's shape.
    NotANotice,
    /// The system gave what it carried in a form that cannot be changed, so it is shown as it came.
    NotChangeable,
}

// only the phone's notification extension opens notifications, so these are only ever said of a phone
impl std::fmt::Display for NoticeTrouble {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            NoticeTrouble::NoPairings => f.write_str("no computer is paired on this phone"),
            NoticeTrouble::PairingUnreadable => f.write_str("a pairing kept on this phone could not be read"),
            NoticeTrouble::KeysUnreadable { status } => write!(f, "the pairings could not be read (error {status})"),
            NoticeTrouble::NotSealed => f.write_str("it carried nothing this phone can open"),
            NoticeTrouble::NoPairingOpensIt => f.write_str("none of the computers paired here sent it"),
            NoticeTrouble::NotANotice => f.write_str("it is from a different version of airband"),
            NoticeTrouble::NotChangeable => f.write_str("the system gave it in a form that cannot be changed"),
        }
    }
}

/// What came of a notification on this device.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
#[expect(clippy::large_enum_variant, reason = "made once for each notification and handed to the host as it is")]
pub enum NoticeOpening {
    Opened { notice: OpenedNotice },
    /// From an older computer: `message` is no longer news. The host shows nothing for this one and leaves the
    /// notification shown for `message` (kept under `tag`) where it is: it is his history. `asking` is how many
    /// of its computer's agents wait on him now, when it says, for the icon badge.
    Withdrawn { message: String, tag: String, why: airband_core::radio::Withdrawn, asking: Option<NoticeAsking> },
    /// How many of its computer's agents wait on him now, alone: the host sets the icon badge and shows nothing.
    /// It comes to the app in the background; were it ever handed to the notification extension, nothing is shown
    /// for it either.
    Counted { asking: NoticeAsking },
    /// Shown as delivered, with why.
    Plain { why: NoticeTrouble },
}

/// Open a sealed notification with whichever pairing sealed it. `links` are the pairing links the host keeps;
/// `sealed` is the notification as the push service delivered it, if it carried one. Why not, when none of
/// them opens it. This needs no desk: a host calls it from wherever its system hands it a notification.
/// `colours` is each team's colour as [`DeskView::colours`] last gave it, from the copy the host keeps; a team
/// not in it has none.
#[uniffi::export]
pub fn open_notice(links: Vec<String>, sealed: Option<String>, colours: std::collections::HashMap<String, u8>) -> NoticeOpening {
    opened(links, sealed, colours).unwrap_or_else(|why| NoticeOpening::Plain { why })
}

fn opened(links: Vec<String>, sealed: Option<String>, colours: std::collections::HashMap<String, u8>) -> Result<NoticeOpening, NoticeTrouble> {
    let sealed = sealed.and_then(|s| airband_core::encode::unbase64(&s)).ok_or(NoticeTrouble::NotSealed)?;
    // a pairing on this device straight to a computer has no notifications to open; one that cannot be read may
    // have been the one that sent it, and is said when none of the others opens it
    let read: Vec<Option<Keys>> = links.iter().filter_map(|link| match Pairing::parse(link) {
        Ok(Pairing::Relay { secret, .. }) => Some(Keys::derive(&secret).ok()),
        Ok(_) => None,
        Err(_) => Some(None),
    }).collect();
    let unreadable = read.iter().any(Option::is_none);
    let keys: Vec<Keys> = read.into_iter().flatten().collect();
    let (several, relayed) = (links.len() > 1, keys.len());
    let opened = keys.into_iter().find_map(|k| k.open(Direction::Push, &sealed).ok().map(|p| (k, p)));
    let (keys, plain) = match opened {
        Some(opened) => opened,
        None if unreadable => return Err(NoticeTrouble::PairingUnreadable),
        None if relayed == 0 => return Err(NoticeTrouble::NoPairings),
        None => return Err(NoticeTrouble::NoPairingOpensIt),
    };
    let n = match serde_json::from_slice(&plain).map_err(|_| NoticeTrouble::NotANotice)? {
        airband_core::radio::Pushed::Show { notice } => notice,
        airband_core::radio::Pushed::Withdraw { id, why, asking } => return Ok(NoticeOpening::Withdrawn { tag: keys.notice_tag(&id), message: id, why, asking: asking.map(|asking| NoticeAsking { computer: keys.channel.clone(), asking }) }),
        airband_core::radio::Pushed::Count { asking } => return Ok(NoticeOpening::Counted { asking: NoticeAsking { computer: keys.channel, asking } }),
    };
    let room = n.team.as_ref().map(|t| room_id(&StationId::new(keys.channel.as_str()), t.as_ref())).unwrap_or_default();
    let level = NoticeLevel::of(&n);
    let agent = n.agent.unwrap_or_default();
    let who_for = n.who_for.map(|w| NoticeWhoFor { held: w.held.as_str().to_string(), words: w.words, cut: w.cut, candidates: w.candidates.into_iter().map(|c| NoticeCandidate { agent: c.agent.to_string(), name: c.name, badge: c.badge, computer: c.computer }).collect() });
    // asked who his words are for: its buttons are the agents they could be for, by name, likeliest first, with
    // the computer that has each when they are on more than one
    let options = match &who_for {
        Some(w) => {
            let computers: std::collections::HashSet<&str> = w.candidates.iter().map(|c| c.computer.as_str()).collect();
            w.candidates.iter().map(|c| if computers.len() > 1 { format!("{} on {}", c.name, c.computer) } else { c.name.clone() }).collect()
        }
        None => n.options,
    };
    let buttons = match (n.permission, n.cut, options.is_empty()) {
        (true, false, _) => NoticeButtonSet::Permit,
        (true, true, _) => NoticeButtonSet::PermitAfterReading,
        (false, _, true) => NoticeButtonSet::Reply,
        (false, _, false) => NoticeButtonSet::Answers,
    };
    let tag = keys.notice_tag(&n.id);
    Ok(NoticeOpening::Opened { notice: OpenedNotice {
        thread: format!("{}/{agent}", keys.channel),
        colour: colours.get(&room).copied(),
        room,
        station: keys.channel,
        message: n.id,
        title: n.from.clone(),
        subtitle: if several { n.station } else { String::new() },
        body: n.text,
        badge: n.badge,
        agent,
        question: n.kind == Some(Kind::NeedsYou),
        options: if n.permission { Vec::new() } else { options },
        permission: n.permission,
        buttons,
        level,
        tag,
        rev: n.rev,
        replacing: n.replacing,
        state: n.state.map(Into::into),
        who_for,
        asking: n.asking,
    } })
}

/// The id of the button for the answer at `index` among a notification's answers. [`notice_tap`] reads it back.
#[uniffi::export]
pub fn notice_option_id(index: u32) -> String {
    format!("{OPTION}{index}")
}
/// What a notification button stood for, from the id it was made with: allow, deny, or one of the answers it
/// offered. Nothing for any other id (the reply box, or a tap on the notification itself).
#[uniffi::export]
pub fn notice_tap(action: String) -> Option<Tapped> {
    match action.as_str() {
        ALLOW_ID => Some(Tapped::Allow),
        DENY_ID => Some(Tapped::Deny),
        _ => action.strip_prefix(OPTION).and_then(|n| n.parse().ok()).map(|index| Tapped::Option { index }),
    }
}
/// One button under a question: its words, what it stands for, and whether it is the answer the agent itself
/// recommended (the one to mark).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct AnswerButton {
    /// What it says, on one line.
    pub words: String,
    /// What it says on a button that has room for two short lines, when that is otherwise: the YO/LO button.
    pub stacked: Option<String>,
    /// What a screen reader says for it.
    pub heard: String,
    pub tapped: Tapped,
    pub recommended: bool,
}
/// The buttons under a question, in order: Allow and Deny for a request for leave; else the answers it offered,
/// the one the agent recommended marked, then the one that hands it back to the agent. Leave is never handed
/// back. The one rule, for the chat and the car.
#[uniffi::export]
pub fn answer_buttons(permission: bool, options: Vec<String>, recommended: Option<u32>) -> Vec<AnswerButton> {
    message_answer_buttons(permission, options, recommended, None)
}
/// The same, with Always allow after Allow and Deny when its tool offers it (`always`, as
/// [`crate::ChatMessage::always`] has it): a screen reader hears what it would allow.
#[uniffi::export]
pub fn message_answer_buttons(permission: bool, options: Vec<String>, recommended: Option<u32>, always: Option<String>) -> Vec<AnswerButton> {
    let button = |tapped: Tapped| AnswerButton { words: tapped.label(), stacked: (tapped == Tapped::YourCall).then(|| YOUR_CALL_STACKED.into()), heard: if tapped == Tapped::YourCall { YOUR_CALL_HEARD.into() } else { tapped.label() }, tapped, recommended: false };
    if permission {
        let always = always.filter(|a| !a.trim().is_empty()).map(|a| AnswerButton { heard: format!("{} {}", airband_core::radio::ALWAYS_ALLOW, a.trim()), ..button(Tapped::AlwaysAllow) });
        return [Tapped::Allow, Tapped::Deny].into_iter().map(button).chain(always).collect();
    }
    let offered = options.into_iter().enumerate().map(|(i, words)| AnswerButton { heard: words.clone(), words, stacked: None, tapped: Tapped::Option { index: i as u32 }, recommended: recommended == Some(i as u32) });
    offered.chain([button(Tapped::YourCall)]).collect()
}
/// The button of a notification that was tapped, from the id it was made with and the answers the question
/// offered: its words and what it stands for. Nothing for any other id, or an answer it did not offer.
#[uniffi::export]
pub fn notice_button(action: String, options: Vec<String>) -> Option<AnswerButton> {
    let tapped = notice_tap(action)?;
    let words = match &tapped {
        Tapped::Allow | Tapped::Deny | Tapped::AlwaysAllow | Tapped::YourCall => tapped.words(),
        Tapped::Option { index } => options.into_iter().nth(*index as usize)?,
    };
    Some(AnswerButton { heard: words.clone(), words, stacked: None, tapped, recommended: false })
}
/// The name of the set of buttons for these answers: the same answers always get the same name.
#[uniffi::export]
pub fn notice_answers_name(options: Vec<String>) -> String {
    format!("{ANSWERS}{}", super::same_name(0xcbf2_9ce4_8422_2325, options.join("\u{1}").as_bytes()))
}
/// The ids notification buttons are made with.
#[uniffi::export]
pub fn notice_allow_id() -> String {
    ALLOW_ID.into()
}
#[uniffi::export]
pub fn notice_deny_id() -> String {
    DENY_ID.into()
}
/// The id of the Answer button on an agent waiting during a call ([`NoticeCarry::Waiting`]).
#[uniffi::export]
pub fn notice_aloud_id() -> String {
    ALOUD_ID.into()
}
const ALOUD_ID: &str = "aloud";
const ALLOW_ID: &str = "allow";
const DENY_ID: &str = "deny";
const OPTION: &str = "option.";
const ANSWERS: &str = "airband.o.";

/// How many of a question's answers a notification carries as buttons: what the system shows, with the reply
/// box after them.
const NOTICE_ANSWERS: usize = 3;
/// How many times the sets of buttons are registered with the system, at most, while another process keeps a
/// change meanwhile or the system does not show them all.
const REGISTER_TRIES: u32 = 3;
/// The id of the reply box a notification carries.
const REPLY_ID: &str = "reply";

/// One answer a notification carries as a button: the id it is made with, and its words.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct NoticeAnswer {
    pub id: String,
    pub title: String,
}
/// The buttons a notification carries for these answers, in order: no more than the system shows.
#[uniffi::export]
pub fn notice_answers(options: Vec<String>) -> Vec<NoticeAnswer> {
    options.into_iter().take(NOTICE_ANSWERS).enumerate().map(|(i, title)| NoticeAnswer { id: notice_option_id(i as u32), title }).collect()
}
/// The id of a notification's reply box.
#[uniffi::export]
pub fn notice_reply_id() -> String {
    REPLY_ID.into()
}
/// The sets of buttons were handed to the system and read back: whether to hand them over again, as they are
/// now. Not when the ones wanted are all there (`registered`) and no other process kept a change since
/// (`current`); not after [`REGISTER_TRIES`] tries (`tried`, counting this one).
#[uniffi::export]
pub fn notice_register_again(registered: bool, current: bool, tried: u32) -> bool {
    !(registered && current) && tried < REGISTER_TRIES
}

/// The protocol of what a shown notification carries for when he acts on it ([`NoticeCarry`]). The app reads
/// what its notification extension wrote, which can be another build of it in the middle of an update.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CarryProtocol;
impl airband_core::schema::Versioned for CarryProtocol {
    const SPEAKS: airband_core::schema::Speaks = airband_core::schema::Speaks { name: "airband.notice-carry", oldest: 1, newest: 2 };
}

/// What a shown notification carries for when he acts on it. The host keeps it with the notification as the
/// text [`notice_carry`] gives, under [`notice_carry_key`], and hands that text back to [`notice_response`].
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, uniffi::Enum)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum NoticeCarry {
    /// A message of an agent's, as the notification showed it, and the tag it is shown under.
    Message { station: String, message: String, rev: u64, room: String, agent: String, options: Vec<String>, from: String, words: String, tag: String },
    /// What the app said of an answer he gave on a notification, about this agent.
    Told { room: String, agent: String },
    /// A notification asking who his words are for (version 2): the id they are held under, and the agents its
    /// buttons stand for, by id, in the order of its buttons.
    WhoFor { station: String, held: String, agents: Vec<String>, tag: String },
    /// An agent waiting on him while he is on a call, shown by a device with no lock screen banner for it (a
    /// Mac): its Answer, or a tap on it, answers aloud. Added within version 2: a build that does not read it
    /// takes it as nothing to act on, as it would a newer version.
    Waiting { agent: String },
}
#[derive(serde::Serialize, serde::Deserialize)]
struct Carried {
    schema: airband_core::schema::Schema<CarryProtocol>,
    #[serde(flatten)]
    carry: NoticeCarry,
}

/// The one name a notification's carry is kept under, among what else the system keeps with it.
#[uniffi::export]
pub fn notice_carry_key() -> String {
    "airband".into()
}
/// The text a shown notification keeps of what it carries ([`NoticeCarry`]), at this build's version.
#[uniffi::export]
pub fn notice_carry(carry: NoticeCarry) -> String {
    serde_json::to_string(&Carried { schema: airband_core::schema::Schema::newest(), carry }).unwrap_or_default()
}
/// What an opened notification carries.
#[uniffi::export]
pub fn notice_carry_of(notice: OpenedNotice) -> NoticeCarry {
    if let Some(w) = notice.who_for {
        return NoticeCarry::WhoFor { station: notice.station, held: w.held, agents: w.candidates.into_iter().map(|c| c.agent).collect(), tag: notice.tag };
    }
    NoticeCarry::Message { station: notice.station, message: notice.message, rev: notice.rev, room: notice.room, agent: notice.agent, options: notice.options, from: notice.title, words: notice.body, tag: notice.tag }
}
/// What a notification shown before the record had a version carried (version 0): each field under its own
/// name among what the system kept with it. The host hands all of that over as one JSON object.
#[derive(serde::Deserialize)]
struct Before {
    #[serde(default)]
    station: String,
    #[serde(default)]
    message: String,
    #[serde(default)]
    rev: u64,
    #[serde(default)]
    room: String,
    #[serde(default)]
    agent: String,
    #[serde(default)]
    options: Vec<String>,
    #[serde(default)]
    from: String,
    #[serde(default)]
    words: String,
    #[serde(default)]
    tag: String,
}

impl Before {
    /// A message of an agent's when it names one; else, what the app said of an answer about an agent; else
    /// nothing to act on.
    fn carry(self) -> Option<NoticeCarry> {
        let Before { station, message, rev, room, agent, options, from, words, tag } = self;
        if !message.is_empty() {
            return Some(NoticeCarry::Message { station, message, rev, room, agent, options, from, words, tag });
        }
        (!agent.is_empty()).then_some(NoticeCarry::Told { room, agent })
    }
}

/// What a shown notification carries, from the text it was kept with: the record ([`notice_carry`]), or, with
/// no version in it, the shape from before versions (version 0: [`Before`]), so an answer he gives on a
/// notification shown before an update still goes. Nothing when there was none, or it was kept by a build that
/// wrote a version this one does not read.
#[uniffi::export]
pub fn notice_carried(carry: Option<String>) -> Option<NoticeCarry> {
    let value: serde_json::Value = serde_json::from_str(&carry?).ok()?;
    if value.get("schema").is_some() {
        return serde_json::from_value::<Carried>(value).ok().map(|c| c.carry);
    }
    serde_json::from_value::<Before>(value).ok()?.carry()
}
use notice_carried as carried;

/// What to do with a notification he acted on.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum NoticeResponse {
    /// He tapped the notification of a message: open on it ([`Desk::open_message`]).
    Open { station: String, message: String, rev: u64, room: String, agent: String, from: String, words: String },
    /// He answered it, with these words, standing for this button when one was tapped ([`Desk::answer_now`]).
    /// What the app says of it goes under `notice`, so what it says later takes the place of what it said before.
    Answer { station: String, message: String, room: String, agent: String, text: String, tapped: Option<Tapped>, notice: String },
    /// He picked who his held words are for, from the notification that asked ([`Desk::answer_who_for_now`]).
    /// What the app says of it goes under `notice`.
    WhoFor { station: String, held: String, agent: String, notice: String },
    /// He tapped what the app said of an answer: open on that agent.
    Look { room: String, agent: String },
    /// Answer this agent aloud: its question read out again, then the microphone open ([`NoticeCarry::Waiting`]).
    AnswerAloud { agent: String },
    /// Nothing to do: a notification this build cannot read, a button it did not make, or nothing typed.
    Nothing,
}

/// What to do with a notification he acted on: `carry` is the text it was kept with (nothing when there was
/// none), `action` the id of the button he used (nothing for a tap on the notification itself), and `typed` the
/// words he typed in its reply box.
#[uniffi::export]
pub fn notice_response(carry: Option<String>, action: Option<String>, typed: Option<String>) -> NoticeResponse {
    let Some(carry) = carried(carry) else { return NoticeResponse::Nothing };
    let (station, message, rev, room, agent, options, from, words) = match carry {
        NoticeCarry::Told { room, agent } => return if action.is_none() { NoticeResponse::Look { room, agent } } else { NoticeResponse::Nothing },
        NoticeCarry::Waiting { agent } => return if action.is_none() || action.as_deref() == Some(ALOUD_ID) { NoticeResponse::AnswerAloud { agent } } else { NoticeResponse::Nothing },
        NoticeCarry::Message { station, message, rev, room, agent, options, from, words, tag: _ } => (station, message, rev, room, agent, options, from, words),
        // a button stands for an agent, by its place; anything else (a tap on it, a reply typed) is the app's to
        // open, where he can say it there
        NoticeCarry::WhoFor { station, held, agents, tag: _ } => {
            let picked = action.as_deref().and_then(|id| id.strip_prefix(OPTION)).and_then(|n| n.parse::<usize>().ok()).and_then(|i| agents.get(i).cloned());
            return match picked {
                Some(agent) => NoticeResponse::WhoFor { notice: format!("answer-{held}"), station, held, agent },
                None => NoticeResponse::Nothing,
            };
        }
    };
    let (text, tapped) = match action.as_deref() {
        None if message.is_empty() => return NoticeResponse::Nothing,
        None => return NoticeResponse::Open { station, message, rev, room, agent, from, words },
        Some(REPLY_ID) => (typed.unwrap_or_default(), None),
        Some(id) => match notice_button(id.to_string(), options) {
            Some(button) => (button.words, Some(button.tapped)),
            None => return NoticeResponse::Nothing,
        },
    };
    let text = text.trim().to_string();
    if text.is_empty() || station.is_empty() || message.is_empty() {
        return NoticeResponse::Nothing;
    }
    NoticeResponse::Answer { notice: format!("answer-{message}"), station, message, room, agent, text, tapped }
}
/// Whether a notification is shown while the app is in front of him: the chat shows everything else already, so
/// only what the app says of an answer he gave on a notification is.
#[uniffi::export]
pub fn notice_in_front(carry: Option<String>) -> bool {
    matches!(carried(carry), Some(NoticeCarry::Told { .. }))
}

/// Words a host shows that the core also says on screens it makes (the car's): one copy of each.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum ButtonWords {
    /// Yes to a request for leave.
    Allow,
    /// No to one.
    Deny,
    /// Answer in his own words.
    Reply,
    /// Have a message read to him.
    ReadAloud,
    /// Open the microphone.
    Talk,
    /// Answer an agent aloud.
    Answer,
}
/// The words of one of those.
#[uniffi::export]
pub fn label_words(label: ButtonWords) -> String {
    match label {
        ButtonWords::Allow => airband_core::radio::ALLOW,
        ButtonWords::Deny => airband_core::radio::DENY,
        ButtonWords::Reply => "Reply",
        ButtonWords::ReadAloud => "Read aloud",
        ButtonWords::Talk => "Talk",
        ButtonWords::Answer => "Answer",
    }
    .into()
}

/// An agent's state, as it is said to someone who cannot see its dot.
#[uniffi::export]
pub fn spoken_state(state: AgentState) -> String {
    match state {
        AgentState::Asking => "waiting on you",
        AgentState::Stalled => "stopped",
        AgentState::Working => "working",
        AgentState::Idle => "idle",
    }
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_question_offers_its_answers_marked_as_the_agent_recommended_then_hands_back_and_leave_never_does() {
        let row = answer_buttons(false, vec!["Ship it".into(), "Wait".into()], Some(1));
        let shown: Vec<(&str, &Tapped, bool)> = row.iter().map(|b| (b.words.as_str(), &b.tapped, b.recommended)).collect();
        assert_eq!(shown, [("Ship it", &Tapped::Option { index: 0 }, false), ("Wait", &Tapped::Option { index: 1 }, true), ("YOLO", &Tapped::YourCall, false)]);
        let back = answer_buttons(false, Vec::new(), None).pop().unwrap();
        assert_eq!((back.words.as_str(), back.stacked.as_deref(), back.heard.as_str()), ("YOLO", Some("YO\nLO"), "Your call"));
        // the agent gets words of the core's, and the tower words it again by what it is
        assert_eq!(Tapped::YourCall.words(), airband_core::routing::YOUR_CALL);
        assert_eq!(Tapped::YourCall.act(), Act::YourCall);
        // with nothing offered, handing it back is still there
        assert_eq!(answer_buttons(false, Vec::new(), None).iter().map(|b| b.tapped.clone()).collect::<Vec<_>>(), [Tapped::YourCall]);
        let leave = answer_buttons(true, vec!["ignored".into()], Some(0));
        assert_eq!(leave.iter().map(|b| (b.tapped.clone(), b.recommended)).collect::<Vec<_>>(), [(Tapped::Allow, false), (Tapped::Deny, false)]);
    }

    #[test]
    fn always_allow_follows_allow_and_deny_only_where_its_tool_offers_it() {
        let row = message_answer_buttons(true, Vec::new(), None, Some("`Bash(npm test:*)` in this project".into()));
        assert_eq!(row.iter().map(|b| b.tapped.clone()).collect::<Vec<_>>(), [Tapped::Allow, Tapped::Deny, Tapped::AlwaysAllow]);
        let always = row.last().unwrap();
        assert_eq!((always.words.as_str(), always.heard.as_str()), ("Always allow", "Always allow `Bash(npm test:*)` in this project"));
        assert_eq!(Tapped::AlwaysAllow.act(), Act::Verdict { allow: true, always: true });
        // not offered, or on a question: never there
        assert_eq!(message_answer_buttons(true, Vec::new(), None, None).len(), 2);
        assert!(!message_answer_buttons(false, vec!["Ship it".into()], None, Some("x".into())).iter().any(|b| b.tapped == Tapped::AlwaysAllow));
    }

    fn message(options: &[&str]) -> NoticeCarry {
        NoticeCarry::Message { station: "ch1".into(), message: "m1".into(), rev: 7, room: "ch1/shop".into(), agent: "a1".into(), options: options.iter().map(|o| o.to_string()).collect(), from: "shop 1".into(), words: "Ship it?".into(), tag: "t1".into() }
    }

    #[test]
    fn what_a_notification_carries_reads_back_as_what_to_do_whatever_he_used_on_it() {
        let carry = Some(notice_carry(message(&["Ship it", "Wait"])));
        // a tap on the notification opens on its message, in its words
        assert_eq!(notice_response(carry.clone(), None, None), NoticeResponse::Open { station: "ch1".into(), message: "m1".into(), rev: 7, room: "ch1/shop".into(), agent: "a1".into(), from: "shop 1".into(), words: "Ship it?".into() });
        // its reply box sends what he typed; an answer button, its words and what it stands for
        let answer = |text: &str, tapped: Option<Tapped>| NoticeResponse::Answer { station: "ch1".into(), message: "m1".into(), room: "ch1/shop".into(), agent: "a1".into(), text: text.into(), tapped, notice: "answer-m1".into() };
        assert_eq!(notice_response(carry.clone(), Some(notice_reply_id()), Some("  later ".into())), answer("later", None));
        assert_eq!(notice_response(carry.clone(), Some(notice_answers(vec!["Ship it".into(), "Wait".into()])[1].id.clone()), None), answer("Wait", Some(Tapped::Option { index: 1 })));
        assert_eq!(notice_response(carry.clone(), Some(notice_deny_id()), None), answer(airband_core::radio::DENY, Some(Tapped::Deny)));
        // nothing typed, a button it did not make, or an answer it did not offer: nothing
        assert_eq!(notice_response(carry.clone(), Some(notice_reply_id()), Some(" ".into())), NoticeResponse::Nothing);
        assert_eq!(notice_response(carry.clone(), Some("other".into()), None), NoticeResponse::Nothing);
        assert_eq!(notice_response(carry.clone(), Some(notice_option_id(5)), None), NoticeResponse::Nothing);
        // what the app said of an answer opens on that agent, and only it shows while the app is in front
        let told = Some(notice_carry(NoticeCarry::Told { room: "ch1/shop".into(), agent: "a1".into() }));
        assert_eq!(notice_response(told.clone(), None, None), NoticeResponse::Look { room: "ch1/shop".into(), agent: "a1".into() });
        assert!(notice_in_front(told) && !notice_in_front(carry));
        // one kept by a build that wrote another version, or not this at all, is nothing to act on
        let newer = notice_carry(message(&[])).replace("airband.notice-carry/2", "airband.notice-carry/3");
        assert_eq!(notice_response(Some(newer.clone()), None, None), NoticeResponse::Nothing);
        assert!(!notice_in_front(Some(newer)));
        assert_eq!(notice_response(None, None, None), NoticeResponse::Nothing);
        assert_eq!(notice_response(Some("{}".into()), None, None), NoticeResponse::Nothing);
        // one shown before the record had a version: its fields under their old names, read as version 0, so
        // an answer given on it still goes
        let before = r#"{"aps":{"alert":"x"},"sealed":"s","station":"ch1","message":"m1","rev":7,"room":"ch1/shop","agent":"a1","options":["Ship it","Wait"],"from":"shop 1","words":"Ship it?","tag":"t1"}"#;
        assert_eq!(notice_carried(Some(before.into())), Some(message(&["Ship it", "Wait"])));
        assert_eq!(notice_response(Some(before.into()), Some(notice_option_id(0)), None), answer("Ship it", Some(Tapped::Option { index: 0 })));
        assert_eq!(notice_response(Some(before.into()), None, None), NoticeResponse::Open { station: "ch1".into(), message: "m1".into(), rev: 7, room: "ch1/shop".into(), agent: "a1".into(), from: "shop 1".into(), words: "Ship it?".into() });
        let told_before = r#"{"room":"ch1/shop","agent":"a1"}"#.to_string();
        assert_eq!(notice_response(Some(told_before.clone()), None, None), NoticeResponse::Look { room: "ch1/shop".into(), agent: "a1".into() });
        assert!(notice_in_front(Some(told_before)));
        assert_eq!(notice_carried(Some(r#"{"aps":{}}"#.into())), None);
        // read back whole, tag and all
        assert_eq!(notice_carried(Some(notice_carry(message(&["a"])))), Some(message(&["a"])));
    }

    #[test]
    fn a_notification_carries_as_many_answers_as_the_system_shows_and_registering_stops_when_settled_or_tried_enough() {
        let answers = notice_answers(["a", "b", "c", "d"].iter().map(|s| s.to_string()).collect());
        assert_eq!(answers.iter().map(|a| (a.id.as_str(), a.title.as_str())).collect::<Vec<_>>(), [("option.0", "a"), ("option.1", "b"), ("option.2", "c")]);
        assert!(!notice_register_again(true, true, 1), "all there and no change since: done");
        assert!(notice_register_again(true, false, 1) && notice_register_again(false, true, 2));
        assert!(!notice_register_again(false, false, REGISTER_TRIES), "tried enough");
    }

    #[test]
    fn a_button_id_reads_back_as_what_it_was_made_for_and_no_other_id_does() {
        assert_eq!(notice_tap(notice_option_id(2)), Some(Tapped::Option { index: 2 }));
        assert_eq!(notice_tap(notice_allow_id()), Some(Tapped::Allow));
        assert_eq!(notice_tap(notice_deny_id()), Some(Tapped::Deny));
        assert_eq!(notice_tap("reply".into()), None);
        assert_eq!(notice_tap("option.x".into()), None);
        let name = notice_answers_name(vec!["Yes".into(), "No".into()]);
        // a button of the chat's own is never one a notification carries
        assert_eq!(notice_tap("yourcall".into()), None);
        assert_eq!(name, notice_answers_name(vec!["Yes".into(), "No".into()]));
        assert_ne!(name, notice_answers_name(vec!["No".into(), "Yes".into()]));
    }
}
