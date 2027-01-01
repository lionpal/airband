//! Every request a radio makes of a tower, typed once here and used by both ends.
//!
//! Each route is one [`Endpoint`] in [`at`]: its method, its path, and the types of its query, body and answer.
//! How routes, answers and refusals go on the wire is [`crate::wire`]'s, shared with the agent protocol's own
//! routes ([`crate::agent::at`]). A tower and a radio that speak no version of this in common
//! ([`super::SPEAKS`]) say so with [`Refusal::OtherVersion`] and go no further.

use serde::{Deserialize, Serialize};

pub use crate::wire::{Done, Endpoint, Method, Nothing, Refusal, address, path_of, query_of};

impl Refusal {
    /// What this build answers a request that said `said` (`<name>/<number>`, or nothing) when it does not read
    /// that version: the version it writes, every one it reads, and which side is older.
    pub fn other_version(said: &str) -> Self {
        let speaks = super::SPEAKS;
        Refusal::OtherVersion { speaks: speaks.schema(), reads: Some(speaks.range()), older: speaks.older(&speaks.read(said)) }
    }
}

/// What a radio does with a tower's [`Refusal::OtherVersion`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OtherVersion {
    /// Speak this version to that tower from now on, and send the request again in it.
    Speak(u32),
    /// The two read no version in common: which side is to be updated, when that is known. A tower that says
    /// nothing a radio can read, or says it reads the very version it refused, leaves it unknown.
    Update(Option<crate::schema::Older>),
}

impl OtherVersion {
    /// What a radio that spoke `used` makes of a tower's refusal saying `speaks`, `reads` and `older`, from this
    /// build's own versions ([`super::SPEAKS`]). A tower older than version 9 says only `speaks`: it reads that one
    /// version. `older` here is from the radio's side: [`Older::Asker`](crate::schema::Older::Asker) is this radio.
    pub fn agree(used: u32, speaks: &str, reads: Option<crate::schema::Range>, older: Option<crate::schema::Older>) -> Self {
        use crate::schema::{Older, Range, Said};
        let ours = super::SPEAKS;
        let theirs = reads.or(match ours.read(speaks) {
            Said::Speaks(n) | Said::Older(n) | Said::Newer(n) => Some(Range { oldest: n, newest: n }),
            Said::Other => None,
        });
        let Some(theirs) = theirs else { return OtherVersion::Update(older) };
        match ours.common(theirs) {
            Some(v) if v != used => OtherVersion::Speak(v),
            _ if theirs.newest < ours.oldest => OtherVersion::Update(Some(Older::Answerer)),
            _ if theirs.oldest > ours.newest => OtherVersion::Update(Some(Older::Asker)),
            // it refused a version it says it reads: nothing it said can be trusted to say which is older
            _ => OtherVersion::Update(None),
        }
    }
}

/// `GET next`: what the radio says as it asks for the next transmission.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NextQuery {
    /// He has just turned reading aloud on: what was said long before is not read out now.
    #[serde(default)]
    pub joined: bool,
    /// The id of the transmission this radio last got: one handed over since and never heard of was lost on the
    /// way, and is handed over again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub have: Option<String>,
}

/// `GET feed`: which part of the chat, from where, and how long to wait for something new.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FeedQuery {
    /// Only this team's, by its id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub team: Option<crate::ids::TeamId>,
    /// Only this agent's, by its id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<crate::ids::AgentId>,
    /// Everything new or changed after this change count. 0 starts from nothing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub since: Option<u64>,
    /// With no `since`: the lines added after this position.
    #[serde(default)]
    pub after: u64,
    /// The most lines to send.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
    /// The roster's change count this radio last saw: a change to the roster alone also ends the wait.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub roster: Option<u64>,
    /// How many seconds to wait for something new; no more than [`FeedQuery::WAIT_MOST`].
    #[serde(default)]
    pub wait: u32,
}

impl FeedQuery {
    /// The longest a request for the feed is held open, in seconds.
    pub const WAIT_MOST: u32 = crate::HOLD.as_secs() as u32;
    /// How long the tower holds the request open: what was asked, no more than [`FeedQuery::WAIT_MOST`].
    pub fn wait_for(&self) -> std::time::Duration {
        std::time::Duration::from_secs(self.wait.min(Self::WAIT_MOST).into())
    }
}

/// `GET search`: the chat lines that have these words in them, newest first. Added within `airband.radio/9`: a
/// computer whose airband is older has no such request, and a radio then looks through what it keeps itself.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchQuery {
    /// What he typed. Looked for as it is written, in any case, anywhere in a line.
    pub q: String,
    /// The most lines to send; the computer sends no more than [`SearchQuery::MOST`] whatever is asked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
}

impl SearchQuery {
    pub const MOST: u32 = 50;
}

/// `GET around`: the lines of an agent's chat on either side of one line, for opening the chat at a line found
/// long after it was said. Added within `airband.radio/9`, with `GET search`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AroundQuery {
    /// The line's id.
    pub id: String,
}

impl AroundQuery {
    /// How many lines before the line, and how many after it, are sent with it.
    pub const EACH_SIDE: u32 = 15;
}

/// `GET media`: every message with pictures, videos, or files in one agent's chat, newest first.
/// Added within `airband.radio/9`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MediaQuery {
    /// The agent's id.
    pub agent: String,
    /// The most messages to send; the computer sends no more than [`MediaQuery::MOST`] whatever is asked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
}

impl MediaQuery {
    pub const MOST: u32 = 200;
}

/// The answer to `GET search` (newest first), `GET media` (newest first) and `GET around` (oldest first): chat
/// lines, each as the feed gives it.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Lines {
    pub messages: Vec<super::Message>,
}

/// `GET message/{id}`: which version of one message.
#[derive(Debug, Default, Serialize, Deserialize, Clone, Copy, PartialEq, Eq)]
pub struct MessageQuery {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub form: Option<super::Form>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part: Option<super::Part>,
}

/// `GET message/{id}`'s answer: that version's words.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MessageText {
    pub text: String,
    /// With `part=asked`: who asks, as `text` names them in front, and the line after it, the chat's very words.
    /// Left out otherwise, and by a tower older than these fields.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asked: Option<Asked>,
}

/// A line as a call reads it, in its two parts ([`crate::radio::rules::aloud`] puts them together).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Asked {
    /// Who says it, as it is spoken.
    pub from: String,
    /// The line, in the very words the chat shows.
    pub words: String,
}

/// `GET picture/{id}`, `GET video/{id}` and `GET file/{id}`: the part starting at this byte.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PartQuery {
    #[serde(default)]
    pub from: u32,
}

/// `POST attachment`'s answer: how much of the file is whole from its start.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AttachmentNext {
    pub next: u64,
}

/// `POST reads`'s answer: what now reads for this tower, by name.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReadsSet {
    pub reads: String,
}

/// `POST ready`'s answer: how many transmissions are still to be heard.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReadyAnswer {
    pub waiting: u32,
}

/// `GET accounts`: read them again now, not from what was kept.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccountsQuery {
    #[serde(default)]
    pub fresh: bool,
    /// Only locally known accounts and already cached allowances. An older tower ignores this.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub names_only: bool,
}

/// The routes, one type each.
pub mod at {
    use super::*;
    use crate::radio::*;

    crate::wire::endpoints! {
        /// Held open up to 25 seconds; `null` when nothing is waiting.
        Next: Get "/v1/radio/next", NextQuery, Nothing => Option<Transmission>;
        Heard: Post "/v1/radio/heard", Nothing, crate::radio::Heard => Done;
        /// New in `airband.radio/9`: lines on screen in front of him.
        Seen: Post "/v1/radio/seen", Nothing, crate::radio::Seen => Done;
        Unheard: Post "/v1/radio/unheard", Nothing, crate::radio::Unheard => Done;
        Presence: Post "/v1/radio/presence", Nothing, crate::radio::Presence => Done;
        Ready: Post "/v1/radio/ready", Nothing, Nothing => ReadyAnswer;
        Utterance: Post "/v1/radio/utterance", Nothing, crate::radio::Utterance => Outcome;
        Feed: Get "/v1/radio/feed", FeedQuery, Nothing => crate::radio::Feed;
        Picture: Get "/v1/radio/picture/{id}", PartQuery, Nothing => PicturePart;
        /// New in `airband.radio/9`: a video he attached, in parts, as [`Picture`]'s are.
        Video: Get "/v1/radio/video/{id}", PartQuery, Nothing => PicturePart;
        /// New within `airband.radio/9`: a file an agent sent him ([`crate::radio::SentFile::id`]), in parts.
        File: Get "/v1/radio/file/{id}", PartQuery, Nothing => PicturePart;
        ReadsOffered: Get "/v1/radio/reads", Nothing, Nothing => crate::radio::ReadsOffered;
        Reads: Post "/v1/radio/reads", Nothing, SetReads => ReadsSet;
        Message: Get "/v1/radio/message/{id}", MessageQuery, Nothing => MessageText;
        Attachment: Post "/v1/radio/attachment", Nothing, AttachmentPart => AttachmentNext;
        Accounts: Get "/v1/radio/accounts", AccountsQuery, Nothing => crate::radio::Accounts;
        UseAccount: Post "/v1/radio/accounts/use", Nothing, crate::radio::UseAccount => crate::radio::Accounts;
        Team: Post "/v1/radio/team", Nothing, MoveAgent => Moved;
        RenameTeam: Post "/v1/radio/team/rename", Nothing, crate::radio::RenameTeam => TeamRenamed;
        RecolourTeam: Post "/v1/radio/team/colour", Nothing, crate::radio::RecolourTeam => Done;
        Folders: Post "/v1/radio/folders", Nothing, FoldersAsk => crate::radio::Folders;
        Recent: Get "/v1/radio/recent", Nothing, Nothing => crate::radio::Recent;
        /// New within `airband.radio/9`: the chat lines with these words in them.
        Search: Get "/v1/radio/search", SearchQuery, Nothing => Lines;
        /// New within `airband.radio/9`: an agent's lines on either side of one line.
        Around: Get "/v1/radio/around", AroundQuery, Nothing => Lines;
        /// New within `airband.radio/9`: every message with pictures, videos or files in one agent's chat, newest first.
        Media: Get "/v1/radio/media", MediaQuery, Nothing => Lines;
        Project: Post "/v1/radio/project", Nothing, NewProject => ProjectMade;
        TakeOver: Post "/v1/radio/takeover", Nothing, crate::radio::TakeOver => crate::radio::TakeOverAnswer;
        GiveBack: Post "/v1/radio/giveback", Nothing, crate::radio::GiveBack => crate::radio::GivenBack;
        Move: Post "/v1/radio/move", Nothing, crate::peer::local::Move => Done;
        /// Hand an agent's work to a new session of any tool, here or on another of his computers. Added within
        /// `airband.radio/9`.
        Handoff: Post "/v1/radio/handoff", Nothing, crate::radio::Handoff => Done;
        Restart: Post "/v1/radio/restart", Nothing, StopAgent => Done;
        Stop: Post "/v1/radio/stop", Nothing, StopAgent => Done;
        Unsend: Post "/v1/radio/unsend", Nothing, crate::radio::Unsend => Done;
        Dismiss: Post "/v1/radio/dismiss", Nothing, crate::radio::Dismiss => Done;
        Taken: Post "/v1/radio/taken", Nothing, crate::radio::Taken => Done;
        End: Post "/v1/radio/end", Nothing, EndAgent => Done;
        Push: Post "/v1/radio/push", Nothing, PushTarget => Done;
        Tools: Post "/v1/radio/tools", Nothing, UsesTools => Done;
        Brief: Post "/v1/radio/brief", Nothing, SummaryBrief => Done;
        ForPhone: Post "/v1/radio/for-phone", Nothing, crate::radio::ForPhone => Done;
        /// Earlier replies from which a held session can continue.
        ConversationHistory: Get "/v1/radio/history", crate::commands::CommandsQuery, Nothing => crate::history::ConversationHistory;
        ContinueFrom: Post "/v1/radio/history/continue", Nothing, crate::history::ContinueFrom => crate::history::Continued;
        /// The commands and skills an agent's tool takes, each with whether it can be run from here.
        Commands: Get "/v1/radio/commands", crate::commands::CommandsQuery, Nothing => crate::commands::Commands;
        /// New in `airband.radio/9`: an agent's settings, each with what it is now, what it can be and how it changes.
        Settings: Get "/v1/radio/settings", crate::settings::SettingsQuery, Nothing => crate::settings::AgentSettings;
        /// New in `airband.radio/9`: change one of an agent's settings; answered with all of them as they now are.
        SetSetting: Put "/v1/radio/settings", Nothing, crate::settings::SetSetting => crate::settings::AgentSettings;
        /// New in `airband.radio/9`: put an agent away, or bring it back.
        Archive: Post "/v1/radio/archive", Nothing, ArchiveAgent => Done;
        /// Added within `airband.radio/9`: stop following an agent, or follow it again.
        Hide: Post "/v1/radio/hide", Nothing, HideAgent => Done;
        /// Added within `airband.radio/9`: forget agents he put away or hid, for good.
        Remove: Post "/v1/radio/remove", Nothing, RemoveAgents => Done;
        /// New in `airband.radio/9`: introduce this computer to another of his, or end that ([`crate::peer`]).
        Peer: Post "/v1/radio/peer", Nothing, crate::peer::Change => Done;
        /// New in `airband.radio/9`: give an agent a name of its own.
        RenameAgent: Post "/v1/radio/agent/rename", Nothing, crate::radio::RenameAgent => AgentRenamed;
        /// New in `airband.radio/9`: a conversation between agents on two of his computers, whole.
        Thread: Get "/v1/radio/thread/{id}", Nothing, Nothing => crate::radio::PeerThread;
        /// New in `airband.radio/9`: his choices about his teams, the same for every computer.
        Teams: Post "/v1/radio/teams", Nothing, crate::radio::TeamChoices => Done;
        /// Added within `airband.radio/9`: make a pairing for a new client, sealed to its one-time key
        /// (docs/pairing-from-phone.md). Taken only sealed with a pairing's key.
        AddClient: Post "/v1/radio/clients/add", Nothing, crate::join::AddClient => crate::join::ClientAdded;
        /// Added within `airband.radio/9`: the agents defined in memory, with their triggers and runs.
        Agents: Get "/v1/radio/agents", Nothing, Nothing => crate::engine::EngineListed;
        /// Added within `airband.radio/9`: one agent's file, whole, and its notes.
        AgentFile: Get "/v1/radio/agent/file", crate::engine::AgentFileQuery, Nothing => crate::engine::AgentFile;
        /// Added within `airband.radio/9`: pause an agent defined in memory, or let it run again.
        PauseAgent: Post "/v1/radio/agent/pause", Nothing, crate::engine::PauseAgent => Done;
        /// An agent's picture, by its name.
        AgentAvatar: Get "/v1/radio/agent/avatar", crate::engine::AvatarQuery, Nothing => crate::engine::Avatar;
        /// The user gave an agent a picture, or took it away.
        SetAvatar: Post "/v1/radio/agent/avatar/set", Nothing, crate::engine::SetAvatar => Done;
        /// An agent defined in memory run now, as if a trigger had fired (Run now, on its card).
        RunAgent: Post "/v1/radio/agent/run", Nothing, crate::engine::RunNow => crate::engine::Ran;
        /// A chat with an agent that helps the user hand off one piece of ongoing work.
        NewAgent: Post "/v1/radio/agent/new", Nothing, crate::engine::NewAgent => crate::radio::Reply;
        /// Added within `airband.radio/9`: every client paired with this computer.
        Clients: Get "/v1/radio/clients", Nothing, Nothing => crate::join::Clients;
        /// Added within `airband.radio/9`: which device the asking client is.
        ClientMe: Post "/v1/radio/clients/me", Nothing, crate::join::ClientMe => Done;
        /// Added within `airband.radio/9`: unpair another client from this computer. Taken only sealed.
        RemoveClient: Post "/v1/radio/clients/remove", Nothing, crate::join::RemoveClient => Done;
        /// Added within `airband.radio/9`: his defaults for new agents as this device holds them, answered with the
        /// computer's, the settings of each tool it starts, and where a new agent of a team would work
        /// ([`crate::defaults`]).
        Defaults: Post "/v1/radio/defaults", Nothing, crate::defaults::DefaultsAsk => crate::defaults::DefaultsHere;
        /// Added within `airband.radio/9`: whether the chats in his terminals come back after this computer
        /// restarts, set or only asked.
        Resume: Post "/v1/radio/resume", Nothing, crate::radio::ResumeChats => crate::radio::ResumeHere;
        /// Added within `airband.radio/9`: read one team's org and communication rules.
        TeamOrg: Get "/v1/radio/team/org", crate::org::TeamOrgQuery, Nothing => crate::org::TeamOrg;
        /// Added within `airband.radio/9`: save one team's org and communication rules.
        SetTeamOrg: Post "/v1/radio/team/org", Nothing, crate::org::TeamOrg => Done;
    }
}

#[cfg(test)]
mod tests;
