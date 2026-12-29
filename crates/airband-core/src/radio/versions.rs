//! What a tower answers a radio, in the version of the radio protocol the radio spoke ([`super::SPEAKS`]). A tower
//! answers each version from `oldest` up in that version's own shape, and never sends a radio of version N a
//! field or a value N does not have: what is newer is left out of the answer, or said as the nearest thing N
//! has.
//!
//! Every type here is taken apart field by field and every enum value by value, with nothing passed over: a field
//! or a value added to the wire does not build until it is said here which versions have it. Version 9 added
//! nothing to these yet (`stops` and `POST seen` are its own), so each version answers the same today.

use super::*;

/// An answer, as a radio speaking `version` reads it.
pub trait InVersion {
    fn in_version(self, version: u32) -> Self;
}

impl<T: InVersion> InVersion for Vec<T> {
    fn in_version(self, version: u32) -> Self {
        self.into_iter().map(|t| t.in_version(version)).collect()
    }
}

impl<T: InVersion> InVersion for Option<T> {
    fn in_version(self, version: u32) -> Self {
        self.map(|t| t.in_version(version))
    }
}

impl InVersion for wire::Lines {
    fn in_version(self, version: u32) -> Self {
        let wire::Lines { messages } = self;
        wire::Lines { messages: messages.in_version(version) }
    }
}

impl InVersion for Feed {
    fn in_version(self, version: u32) -> Self {
        let Feed { schema: _, rev, messages, roster, seq, quick, station, model, direct, reads, reads_failed, open, roster_rev, answers, reading, log, engine_on, links } = self;
        Feed {
            // it says the version it is in
            schema: crate::schema::Schema::at(version).unwrap_or_default(),
            rev,
            messages: messages.in_version(version),
            roster: roster.in_version(version),
            seq,
            quick,
            station,
            model,
            direct,
            reads,
            reads_failed,
            open,
            roster_rev,
            answers: answers.in_version(version),
            // what reads now, by ids: new in 9
            reading: if version >= 9 { reading } else { None },
            // which chat this is: optional, new in 9, which 147 passes over; 8 is never sent what it does not have
            log: if version >= 9 { log } else { String::new() },
            // agent teams on here: added within 9
            engine_on: version >= 9 && engine_on,
            // how calls to his other computers go: added within 9
            links: if version >= 9 { links } else { Vec::new() },
        }
    }
}

impl InVersion for Message {
    fn in_version(self, version: u32) -> Self {
        let Message { seq, id, at, from, badge, his, group, team, to, to_agents, kind, text, long, options, recommended, multiple, read, own_session, delivery, seen, permission, always, pictures, files, agent, rev, links, open, not_read, news, note, peer, whole, ended, transfer, secret_send, call, account } = self;
        Message {
            seq,
            id,
            at,
            from,
            badge,
            his,
            group,
            team,
            to,
            to_agents,
            kind: kind.in_version(version),
            text,
            long,
            options,
            recommended,
            // a question that takes several answers is new within 9
            multiple: version >= 9 && multiple,
            read,
            own_session,
            delivery,
            seen,
            permission,
            // what Always allow would allow: added within 9
            always: if version >= 9 { always } else { None },
            // a picture's video is new in 9
            pictures: pictures.into_iter().map(|p| if version >= 9 { p } else { Picture { video: None, ..p } }).collect(),
            // a file with no picture is new within 9
            files: if version >= 9 { files } else { Vec::new() },
            agent,
            rev,
            links,
            open,
            not_read: not_read.in_version(version),
            news,
            note: note.in_version(version),
            // a message between his computers' agents is new within 9
            peer: if version >= 9 { peer } else { None },
            // shown whole by the model's verdict: new within 9
            whole: version >= 9 && whole,
            // how a request for leave ended, typed: new within 9
            ended: if version >= 9 { ended } else { None },
            // files between agents, and the card for a secret one: new within 9
            transfer: if version >= 9 { transfer } else { None },
            secret_send: if version >= 9 { secret_send } else { None },
            // the call a request for leave asks to make, typed: new within 9
            call: if version >= 9 { call } else { None },
            // a failure that is the account's, marked: new within 9
            account: if version >= 9 { account } else { None },
        }
    }
}

impl InVersion for RosterEntry {
    fn in_version(self, version: u32) -> Self {
        let RosterEntry { id, callsign, team, harness, waiting, state, subagents, doing, held, terminal, ends, model, effort, reach, commands, tasks, stops, taking_over, gives_back, settings, archived, hidden, renames, takes_over, team_key, folder_key, team_colour, numbered_at, active_at, reports_to, defined_as, defined_id, builder_for, unstarted, was_working } = self;
        RosterEntry { id, callsign: callsign.in_version(version), team, harness, waiting, state: state.in_version(version), subagents, doing, held, terminal, ends, model, effort, reach: reach.in_version(version), commands, tasks, stops: if version >= 9 { stops } else { None }, taking_over: if version >= 9 { taking_over } else { None }, gives_back: if version >= 9 { gives_back } else { None }, settings: if version >= 9 { settings } else { 0 }, archived: version >= 9 && archived, hidden: version >= 9 && hidden, renames: if version >= 9 { renames } else { None }, takes_over: if version >= 9 { takes_over } else { None }, team_key: if version >= 9 { team_key } else { None }, folder_key: if version >= 9 { folder_key } else { None }, team_colour: if version >= 9 { team_colour } else { None }, active_at: if version >= 9 { active_at } else { None }, numbered_at: if version >= 9 { numbered_at } else { None }, reports_to: if version >= 9 { reports_to } else { None }, defined_as: if version >= 9 { defined_as } else { None }, defined_id: if version >= 9 { defined_id } else { None }, builder_for: if version >= 9 { builder_for } else { None }, unstarted: version >= 9 && unstarted, was_working: version >= 9 && was_working }
    }
}

impl InVersion for crate::routing::Callsign {
    fn in_version(self, version: u32) -> Self {
        // a name he gave with its team's in front is new within 9: 8 reads it as a name of its own
        let crate::routing::Callsign { project, number, named, with_team } = self;
        crate::routing::Callsign { project, number, named, with_team: version >= 9 && with_team }
    }
}

impl InVersion for Settled {
    fn in_version(self, version: u32) -> Self {
        let Settled { id, outcome } = self;
        Settled { id, outcome: outcome.in_version(version) }
    }
}

impl InVersion for Outcome {
    fn in_version(self, version: u32) -> Self {
        match self {
            Outcome::Taken => Outcome::Taken,
            Outcome::Answered { reply } => Outcome::Answered { reply: reply.in_version(version) },
            Outcome::Rejected { why } => Outcome::Rejected { why: why.in_version(version) },
        }
    }
}

impl InVersion for Reply {
    fn in_version(self, version: u32) -> Self {
        let Reply { say, came, listen, ask, ask_all, elsewhere, question, undelivered, pending, settles, effect, stale_answer } = self;
        // what came of it, as data, why an answer to "Who is that for?" sent nothing, and the offer to send to
        // all it was read as for, are new in 9
        Reply { say, came, listen, ask, ask_all: version >= 9 && ask_all, elsewhere, question, undelivered: undelivered.map(|u| Box::new(u.in_version(version))), pending, settles, effect: if version >= 9 { effect } else { None }, stale_answer: if version >= 9 { stale_answer } else { None } }
    }
}

impl InVersion for Undelivered {
    fn in_version(self, version: u32) -> Self {
        match self {
            Undelivered::Missed { missed } => Undelivered::Missed { missed: missed.into_iter().map(|Missed { agent, why }| Missed { agent, why: why.in_version(version) }).collect() },
            Undelivered::NobodyRunning => Undelivered::NobodyRunning,
            Undelivered::Files => Undelivered::Files,
            Undelivered::TeamGone => Undelivered::TeamGone,
        }
    }
}

impl InVersion for Transmission {
    fn in_version(self, version: u32) -> Self {
        let Transmission { id, agent, callsign, kind, say, words, waiting } = self;
        Transmission { id, agent, callsign, kind: kind.in_version(version), say, words, waiting }
    }
}

/// The enums a tower answers with: each value, and the versions that have it. Every one of them is in 8.
macro_rules! every_value_since_8 {
    ($($t:ty => [$($v:pat),+])*) => {$(
        impl InVersion for $t {
            fn in_version(self, _version: u32) -> Self {
                match self {
                    $($v)|+ => self,
                }
            }
        }
    )*};
}

every_value_since_8! {
    Kind => [Kind::NeedsYou, Kind::Report, Kind::Fyi, Kind::Stalled, Kind::Unjudged]
    NotRead => [NotRead::Routine, NotRead::Superseded, NotRead::Answered, NotRead::Dismissed, NotRead::AgentGone, NotRead::Stale, NotRead::PermissionEnded]
    Note => [Note::AtKeyboard, Note::LeaveAtKeyboard, Note::TurnFailed, Note::Moved]
    AgentState => [AgentState::Working, AgentState::Asking, AgentState::Stalled, AgentState::Idle]
    Reach => [Reach::Reaches, Reach::NoWayIn { .. }]
    NotReachable => [NotReachable::NoWayIn, NotReachable::Gone, NotReachable::Failed, NotReachable::TurnedAway, NotReachable::Untold]
    Rejected => [Rejected::TooOld]
}

/// The enums a tower sends a radio of 9 whole, in parts 8 is never sent or in answers that are the same in every
/// version, with every value app build 1.3 (147) reads. 147 is the oldest build a tower must never break: its
/// owner may never update it. It reads a value it does not know as nothing in particular only where
/// [`super::tolerant`] says so, and fails the item or the whole answer everywhere else.
///
/// So a value added to one of these does not build until it is listed, and it is listed here only if a radio of
/// 9 can be sent it. One that 147 cannot read is never that: it goes to a version after 9, and a radio of 9 is
/// sent the nearest value it has, or nothing (docs/compatibility.md).
macro_rules! every_value_147_reads {
    ($($t:ty => [$($v:pat),+])*) => {$(
        impl InVersion for $t {
            fn in_version(self, _version: u32) -> Self {
                match self {
                    $($v)|+ => self,
                }
            }
        }
    )*};
}

every_value_147_reads! {
    Effect => [Effect::Sent { .. }, Effect::Leave { .. }, Effect::Answered, Effect::NeedsYesOrNo, Effect::NobodyStopped, Effect::Launching(_), Effect::NotLaunched { .. }]
    NotLaunched => [NotLaunched::FolderGone, NotLaunched::NothingStarts, NotLaunched::NotThatOne, NotLaunched::WhichOne, NotLaunched::NoLauncher, NotLaunched::NeedsTask, NotLaunched::NotOffered { .. }, NotLaunched::Refused, NotLaunched::DidNotStart]
    Setting => [Setting::Model, Setting::Effort]
    Stale => [Stale::Sent, Stale::LetGo, Stale::NotHeld]
    TakingOver => [TakingOver::Taking, TakingOver::Failed { .. }]
    TakeOverFailed => [TakeOverFailed::NotRunning, TakeOverFailed::AlreadyHeld, TakeOverFailed::NoLauncher { .. }, TakeOverFailed::SeveralLaunchers { .. }, TakeOverFailed::NoFolder, TakeOverFailed::NoProcess, TakeOverFailed::Busy, TakeOverFailed::NoTeam, TakeOverFailed::NotInMode { .. }, TakeOverFailed::DidNotEnd, TakeOverFailed::NotCarriedOn { .. }, TakeOverFailed::Stopped]
    RequestEnded => [RequestEnded::AtKeyboard, RequestEnded::SettledThere, RequestEnded::RanOut, RequestEnded::RefusedByTool, RequestEnded::ToolLost, RequestEnded::Replaced, RequestEnded::Gone, RequestEnded::AgentGone, RequestEnded::TowerRestarted, RequestEnded::Allowed, RequestEnded::Refused, RequestEnded::Other]
    Reading => [Reading::Nothing, Reading::Offer(_)]
    PeerState => [PeerState::Waiting, PeerState::Working, PeerState::Done, PeerState::Failed, PeerState::Stopped, PeerState::TurnedDown]
    Pushed => [Pushed::Show { .. }, Pushed::Withdraw { .. }, Pushed::Count { .. }]
    Withdrawn => [Withdrawn::Heard, Withdrawn::Read, Withdrawn::NotRead { .. }]
    crate::agent::TaskStatus => [crate::agent::TaskStatus::Todo, crate::agent::TaskStatus::Active, crate::agent::TaskStatus::Done]
    crate::peer::files::FileKind => [crate::peer::files::FileKind::Picture, crate::peer::files::FileKind::Video, crate::peer::files::FileKind::File]
    crate::failure::AccountProblem => [crate::failure::AccountProblem::UsageLimit, crate::failure::AccountProblem::SignIn, crate::failure::AccountProblem::Billing, crate::failure::AccountProblem::Other]
    crate::join::ClientKind => [crate::join::ClientKind::Phone, crate::join::ClientKind::Mac, crate::join::ClientKind::Pc, crate::join::ClientKind::Other]
    crate::providers::Trouble => [crate::providers::Trouble::Unreachable, crate::providers::Trouble::WrongKey, crate::providers::Trouble::Refused, crate::providers::Trouble::NotFound, crate::providers::Trouble::Unexpected { .. }, crate::providers::Trouble::NoAnswer, crate::providers::Trouble::Program, crate::providers::Trouble::TooSlow, crate::providers::Trouble::NotSet]
    crate::routing::TeamKey => [crate::routing::TeamKey::Remote(_), crate::routing::TeamKey::Folder(_), crate::routing::TeamKey::Named(_)]
    crate::identity::AccountIdentity => [crate::identity::AccountIdentity::Id { .. }, crate::identity::AccountIdentity::Key { .. }, crate::identity::AccountIdentity::None]
    crate::commands::CommandKind => [crate::commands::CommandKind::Skill, crate::commands::CommandKind::Command]
    crate::commands::Source => [crate::commands::Source::Tool, crate::commands::Source::His, crate::commands::Source::Project, crate::commands::Source::Plugin]
    crate::commands::Runs => [crate::commands::Runs::Here, crate::commands::Runs::AtComputer]
    crate::settings::Role => [crate::settings::Role::Model, crate::settings::Role::Effort, crate::settings::Role::Access, crate::settings::Role::Plan, crate::settings::Role::Speed]
    crate::settings::Changes => [crate::settings::Changes::Live, crate::settings::Changes::TakeOver, crate::settings::Changes::Cannot { .. }]
    crate::settings::CannotChange => [crate::settings::CannotChange::ToolCannot, crate::settings::CannotChange::HolderTooOld]
    crate::wire::Refusal => [crate::wire::Refusal::Told { .. }, crate::wire::Refusal::BadAsk { .. }, crate::wire::Refusal::OtherVersion { .. }, crate::wire::Refusal::NotNow { .. }, crate::wire::Refusal::TooBig, crate::wire::Refusal::Gone, crate::wire::Refusal::NotAllowed { .. }, crate::wire::Refusal::NotPaired]
}

#[cfg(test)]
pub(crate) mod tests;
