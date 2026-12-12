//! The two files the radio keeps for one computer, as they are on the disk: `radio.json`, the recent chat and its
//! place in the feed, and `outbox.json`, his unsent words. The outbox is kept in types of the phone's own, not
//! the wire's, so a change to what the radio protocol says never makes his unsent words unreadable; and in a file
//! of its own, so a line of chat this build cannot read (the cache of what his computer said) never sets them
//! aside with it.
//!
//! Before versions both were one file, `radio.json` with an `outbox` beside the chat. That file is read as it is:
//! its outbox is taken into `outbox.json` before the chat is read ([`Outbox::from_before`]), so the one line of
//! chat that cannot be read costs the chat alone. A file of chat a build before this one set aside
//! (`radio.json.unreadable-*`) is read once for the words of his it held, which go to the outbox; it is then
//! removed, as the chat in it is his computer's to give again.
use super::*;
use airband_core::schema::{Speaks, Versioned};
use airband_io::kept::Keepable;

/// What `radio.json` holds (`airband.kept.radio/1`): the recent chat and where this radio stands with its
/// computer. Version 0, from before versions, had the outbox in it too; it is read as this, and the outbox in it
/// is read by [`Outbox::from_before`].
#[derive(Default, serde::Serialize, serde::Deserialize)]
pub(crate) struct Chat {
    pub(crate) history: Vec<airband_core::radio::Message>,
    pub(crate) after: u64,
    #[serde(default)]
    pub(crate) rev: u64,
    #[serde(default)]
    pub(crate) radio: String,
    #[serde(default)]
    pub(crate) computer: String,
    #[serde(default)]
    pub(crate) model: String,
    #[serde(default)]
    pub(crate) relay_knew: bool,
    #[serde(default)]
    pub(crate) direct: Vec<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub(crate) log: String,
}
impl Versioned for Chat {
    const SPEAKS: Speaks = Speaks { name: "airband.kept.radio", oldest: 0, newest: 1 };
}
impl Keepable for Chat {}

impl Chat {
    pub(crate) fn of(saved: &Saved) -> Chat {
        Chat { history: saved.history.clone(), after: saved.after, rev: saved.rev, radio: saved.radio.clone(), computer: saved.computer.clone(), model: saved.model.clone(), relay_knew: saved.relay_knew, direct: saved.direct.clone(), log: saved.log.clone() }
    }
    /// What it holds, with no outbox.
    pub(crate) fn into_saved(self) -> Saved {
        Saved { outbox: Vec::new(), history: self.history, after: self.after, rev: self.rev, radio: self.radio, computer: self.computer, model: self.model, relay_knew: self.relay_knew, direct: self.direct, log: self.log }
    }
}

/// What `outbox.json` holds (`airband.kept.outbox/1`): his unsent words, oldest first.
#[derive(Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub(crate) struct Outbox {
    pub(crate) outbox: Vec<KeptOutgoing>,
}
impl Versioned for Outbox {
    const SPEAKS: Speaks = Speaks { name: "airband.kept.outbox", oldest: 1, newest: 1 };
}
impl Keepable for Outbox {}

impl Outbox {
    pub(crate) fn of(outbox: &[Outgoing]) -> Outbox {
        Outbox { outbox: outbox.iter().map(KeptOutgoing::from).collect() }
    }
    pub(crate) fn into_outgoing(self) -> Vec<Outgoing> {
        self.outbox.into_iter().map(Outgoing::from).collect()
    }
    /// The outbox in `radio.json` as a build before versions kept it, with the chat beside it: read alone, so
    /// what cannot be read in the chat does not matter. Nothing when the file is not there, has no outbox, or a
    /// newer build kept it. Err when there is an outbox that cannot be read: it is then left where it is.
    pub(crate) fn from_before(bytes: &[u8]) -> Result<Option<Outbox>, String> {
        #[derive(serde::Deserialize)]
        struct Before {
            schema: Option<serde_json::Value>,
            outbox: Option<serde_json::Value>,
        }
        let before: Before = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
        match (before.schema, before.outbox) {
            (None, Some(outbox)) => serde_json::from_value(outbox).map(|outbox| Some(Outbox { outbox })).map_err(|e| e.to_string()),
            _ => Ok(None),
        }
    }
}

/// His words a build from before versions kept beside the chat, oldest first: in each copy of `radio.json` a build
/// set aside as unreadable (its chat could not be read, and his words went aside with it), then in `radio.json`
/// as it is now. With them, the copies set aside that held some, to let go once the outbox keeps them
/// ([`let_go`]). A `radio.json` whose words cannot be read is set aside in turn, as every kept file that cannot be
/// read is, so that no save of the chat writes over them: what to tell him then is the third.
pub(crate) fn before(data_dir: &str, on: crate::engines::DeviceKind) -> (Vec<Outgoing>, Vec<std::path::PathBuf>, Option<String>) {
    let (mut words, mut done, mut told) = (Vec::new(), Vec::new(), None);
    if data_dir.is_empty() {
        return (words, done, told);
    }
    let dir = std::path::Path::new(data_dir);
    let mut aside: Vec<std::path::PathBuf> = airband_io::files::entries(dir).unwrap_or_default().into_iter().filter(|f| f.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("radio.json.unreadable-"))).collect();
    aside.sort_by_key(|f| airband_io::files::metadata(f).and_then(|m| m.modified()).ok());
    for file in aside {
        // one with no words of his in it, or none that read, is left as it was
        if let Ok(Some(bytes)) = airband_io::files::read_bytes(&file)
            && let Ok(Some(outbox)) = Outbox::from_before(&bytes)
        {
            words.extend(outbox.into_outgoing());
            done.push(file);
        }
    }
    let now = dir.join("radio.json");
    if let Ok(Some(bytes)) = airband_io::files::read_bytes(&now) {
        match Outbox::from_before(&bytes) {
            Ok(outbox) => words.extend(outbox.map(Outbox::into_outgoing).unwrap_or_default()),
            Err(e) => {
                let aside = dir.join(format!("radio.json.unreadable-{}", random_hex(4)));
                crate::log::line(format_args!("the unsent messages in {} cannot be read ({e}); it is kept as {}", now.display(), aside.display()));
                if airband_io::files::move_to(&now, &aside).is_ok() {
                    told = Some(format!("Your unsent messages on {} could not be read. The old copy is kept.", on.this()));
                }
            }
        }
    }
    (words, done, told)
}

/// A copy of the chat set aside by a build before this one, once the words of his it held are kept in the
/// outbox: what else it held is his computer's chat, which it gives again.
pub(crate) fn let_go(file: &std::path::Path) {
    if let Err(e) = airband_io::files::remove(file) {
        crate::log::line(format_args!("{} could not be removed: {e}", file.display()));
    }
}

/// A message he typed that is on its way, as `outbox.json` keeps it: [`Outgoing`] in types of the phone's own.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub(crate) struct KeptOutgoing {
    id: String,
    text: String,
    re: Option<String>,
    at: u64,
    #[serde(default)]
    scope: Option<String>,
    #[serde(default)]
    label: Option<String>,
    #[serde(default)]
    attachments: Vec<String>,
    #[serde(default)]
    others: Vec<KeptOther>,
    #[serde(default)]
    to: Vec<String>,
    #[serde(default)]
    act: Option<KeptAct>,
    #[serde(default)]
    answers: Option<String>,
    #[serde(default)]
    spoken: bool,
    #[serde(default)]
    picks: Vec<u32>,
    #[serde(default)]
    began_after: Option<KeptLastToHim>,
    #[serde(default)]
    recent: Vec<KeptRecent>,
    #[serde(default)]
    tries: u32,
    #[serde(default)]
    last_tried: u64,
    #[serde(default)]
    trail: Vec<String>,
    #[serde(default)]
    undelivered: Option<KeptNotDelivered>,
    #[serde(default)]
    sent_from: SentFrom,
    #[serde(default)]
    stage: Stage,
    #[serde(default)]
    taken_at: Option<u64>,
}

/// The agent's message to him he began his words after, as an outbox entry keeps it.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
struct KeptLastToHim {
    message: String,
    agent: String,
}

/// A line of the chat he was looking at when he sent it, as an outbox entry keeps it.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
struct KeptRecent {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    agent: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    his: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    to: Vec<String>,
    said: String,
    #[serde(default)]
    ago: u64,
}

/// An agent on another of his computers, as an outbox entry keeps it.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
struct KeptOther {
    id: String,
    callsign: String,
    group: String,
    team: String,
    #[serde(default)]
    badge: String,
    #[serde(default)]
    said: String,
    #[serde(default)]
    ago: u64,
}

/// What a button of his stood for, as an outbox entry keeps it.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum KeptAct {
    Verdict {
        allow: bool,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        always: bool,
    },
    Control { control: KeptControl },
    Launch(KeptLaunch),
    Option { index: u32 },
    YourCall,
}

#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
enum KeptControl {
    More,
    Repeat,
    Status,
    Skip,
    Hold,
    Resume,
    Poke,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
struct KeptLaunch {
    team: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    tool: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    effort: Option<String>,
    #[serde(default)]
    task: String,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    settings: std::collections::BTreeMap<String, Option<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    account: Option<String>,
}

/// Why a message of his is not delivered, as an outbox entry keeps it.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum KeptNotDelivered {
    Expired,
    NeverSettled,
    AwayTooLong,
    Refused {
        why: String,
    },
    Agents {
        why: KeptUndelivered,
    },
    Elsewhere {
        agent: String,
    },
    WhoFor {
        guesses: Vec<String>,
        #[serde(default)]
        question: Option<String>,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        all: bool,
    },
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "why", rename_all = "snake_case")]
enum KeptUndelivered {
    Missed { missed: Vec<KeptMissed> },
    NobodyRunning,
    Files,
    TeamGone,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
struct KeptMissed {
    agent: String,
    why: KeptNotReachable,
}

#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
enum KeptNotReachable {
    NoWayIn,
    Gone,
    Failed,
    TurnedAway,
    Untold,
}

// Each way across is a whole match, with no `_`: a change to the wire's types does not build until it says what
// becomes of the kept ones.

impl From<&Outgoing> for KeptOutgoing {
    fn from(o: &Outgoing) -> Self {
        let Outgoing { id, text, re, at, scope, label, attachments, others, to, act, answers, spoken, picks, began_after, recent, tries, last_tried, trail, undelivered, sent_from, stage, taken_at } = o.clone();
        KeptOutgoing { id, text, re, at, scope, label, attachments, others: others.into_iter().map(KeptOther::from).collect(), to, act: act.map(KeptAct::from), answers, spoken, picks, began_after: began_after.map(|crate::LastToHim { message, agent }| KeptLastToHim { message, agent }), recent: recent.into_iter().map(KeptRecent::from).collect(), tries, last_tried, trail, undelivered: undelivered.map(KeptNotDelivered::from), sent_from, stage, taken_at }
    }
}
impl From<KeptOutgoing> for Outgoing {
    fn from(o: KeptOutgoing) -> Self {
        let KeptOutgoing { id, text, re, at, scope, label, attachments, others, to, act, answers, spoken, picks, began_after, recent, tries, last_tried, trail, undelivered, sent_from, stage, taken_at } = o;
        Outgoing { id, text, re, at, scope, label, attachments, others: others.into_iter().map(Into::into).collect(), to, act: act.map(Into::into), answers, spoken, picks, began_after: began_after.map(|KeptLastToHim { message, agent }| crate::LastToHim { message, agent }), recent: recent.into_iter().map(Into::into).collect(), tries, last_tried, trail, undelivered: undelivered.map(Into::into), sent_from, stage, taken_at }
    }
}

impl From<airband_core::radio::Other> for KeptOther {
    fn from(o: airband_core::radio::Other) -> Self {
        let airband_core::radio::Other { id, callsign, group, team, badge, said, ago } = o;
        KeptOther { id: id.into_string(), callsign, group, team: team.into_string(), badge, said, ago }
    }
}
impl From<airband_core::radio::RecentLine> for KeptRecent {
    fn from(r: airband_core::radio::RecentLine) -> Self {
        let airband_core::radio::RecentLine { agent, his, to, said, ago } = r;
        KeptRecent { agent: agent.map(|a| a.into_string()), his, to: to.into_iter().map(|a| a.into_string()).collect(), said, ago }
    }
}
impl From<KeptRecent> for airband_core::radio::RecentLine {
    fn from(r: KeptRecent) -> Self {
        let KeptRecent { agent, his, to, said, ago } = r;
        airband_core::radio::RecentLine { agent: agent.map(Into::into), his, to: to.into_iter().map(Into::into).collect(), said, ago }
    }
}
impl From<KeptOther> for airband_core::radio::Other {
    fn from(o: KeptOther) -> Self {
        let KeptOther { id, callsign, group, team, badge, said, ago } = o;
        airband_core::radio::Other { id: id.into(), callsign, group, team: airband_core::ids::TeamId::new(team), badge, said, ago }
    }
}

impl From<Act> for KeptAct {
    fn from(a: Act) -> Self {
        match a {
            Act::Verdict { allow, always } => KeptAct::Verdict { allow, always },
            Act::Control { control } => KeptAct::Control { control: control.into() },
            Act::Launch(airband_core::radio::Launch { team, tool, model, effort, task, settings, account }) => KeptAct::Launch(KeptLaunch { team: team.into_string(), tool, model, effort, task, settings, account }),
            Act::Option { index } => KeptAct::Option { index },
            Act::YourCall => KeptAct::YourCall,
        }
    }
}
impl From<KeptAct> for Act {
    fn from(a: KeptAct) -> Self {
        match a {
            KeptAct::Verdict { allow, always } => Act::Verdict { allow, always },
            KeptAct::Control { control } => Act::Control { control: control.into() },
            KeptAct::Launch(KeptLaunch { team, tool, model, effort, task, settings, account }) => Act::Launch(airband_core::radio::Launch { team: airband_core::ids::TeamId::new(team), tool, model, effort, task, settings, account }),
            KeptAct::Option { index } => Act::Option { index },
            KeptAct::YourCall => Act::YourCall,
        }
    }
}

impl From<airband_core::routing::Control> for KeptControl {
    fn from(c: airband_core::routing::Control) -> Self {
        use airband_core::routing::Control as C;
        match c {
            C::More => KeptControl::More,
            C::Repeat => KeptControl::Repeat,
            C::Status => KeptControl::Status,
            C::Skip => KeptControl::Skip,
            C::Hold => KeptControl::Hold,
            C::Resume => KeptControl::Resume,
            C::Poke => KeptControl::Poke,
        }
    }
}
impl From<KeptControl> for airband_core::routing::Control {
    fn from(c: KeptControl) -> Self {
        use airband_core::routing::Control as C;
        match c {
            KeptControl::More => C::More,
            KeptControl::Repeat => C::Repeat,
            KeptControl::Status => C::Status,
            KeptControl::Skip => C::Skip,
            KeptControl::Hold => C::Hold,
            KeptControl::Resume => C::Resume,
            KeptControl::Poke => C::Poke,
        }
    }
}

impl From<NotDelivered> for KeptNotDelivered {
    fn from(n: NotDelivered) -> Self {
        use airband_core::radio::Undelivered as U;
        match n {
            NotDelivered::Expired => KeptNotDelivered::Expired,
            NotDelivered::NeverSettled => KeptNotDelivered::NeverSettled,
            NotDelivered::AwayTooLong => KeptNotDelivered::AwayTooLong,
            NotDelivered::Refused { why } => KeptNotDelivered::Refused { why },
            NotDelivered::Agents { why } => KeptNotDelivered::Agents {
                why: match why {
                    U::Missed { missed } => KeptUndelivered::Missed { missed: missed.into_iter().map(|m| KeptMissed { agent: m.agent.into_string(), why: m.why.into() }).collect() },
                    U::NobodyRunning => KeptUndelivered::NobodyRunning,
                    U::Files => KeptUndelivered::Files,
                    U::TeamGone => KeptUndelivered::TeamGone,
                },
            },
            NotDelivered::Elsewhere { agent } => KeptNotDelivered::Elsewhere { agent },
            NotDelivered::WhoFor { guesses, question, all } => KeptNotDelivered::WhoFor { guesses, question, all },
        }
    }
}
impl From<KeptNotDelivered> for NotDelivered {
    fn from(n: KeptNotDelivered) -> Self {
        use airband_core::radio::Undelivered as U;
        match n {
            KeptNotDelivered::Expired => NotDelivered::Expired,
            KeptNotDelivered::NeverSettled => NotDelivered::NeverSettled,
            KeptNotDelivered::AwayTooLong => NotDelivered::AwayTooLong,
            KeptNotDelivered::Refused { why } => NotDelivered::Refused { why },
            KeptNotDelivered::Agents { why } => NotDelivered::Agents {
                why: match why {
                    KeptUndelivered::Missed { missed } => U::Missed { missed: missed.into_iter().map(|m| airband_core::radio::Missed { agent: m.agent.into(), why: m.why.into() }).collect() },
                    KeptUndelivered::NobodyRunning => U::NobodyRunning,
                    KeptUndelivered::Files => U::Files,
                    KeptUndelivered::TeamGone => U::TeamGone,
                },
            },
            KeptNotDelivered::Elsewhere { agent } => NotDelivered::Elsewhere { agent },
            KeptNotDelivered::WhoFor { guesses, question, all } => NotDelivered::WhoFor { guesses, question, all },
        }
    }
}

impl From<airband_core::radio::NotReachable> for KeptNotReachable {
    fn from(n: airband_core::radio::NotReachable) -> Self {
        use airband_core::radio::NotReachable as N;
        match n {
            N::NoWayIn => KeptNotReachable::NoWayIn,
            N::Gone => KeptNotReachable::Gone,
            N::Failed => KeptNotReachable::Failed,
            N::TurnedAway => KeptNotReachable::TurnedAway,
            N::Untold => KeptNotReachable::Untold,
        }
    }
}
impl From<KeptNotReachable> for airband_core::radio::NotReachable {
    fn from(n: KeptNotReachable) -> Self {
        use airband_core::radio::NotReachable as N;
        match n {
            KeptNotReachable::NoWayIn => N::NoWayIn,
            KeptNotReachable::Gone => N::Gone,
            KeptNotReachable::Failed => N::Failed,
            KeptNotReachable::TurnedAway => N::TurnedAway,
            KeptNotReachable::Untold => N::Untold,
        }
    }
}
