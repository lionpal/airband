//! What a radio asks of a tower besides talking: accounts, teams and folders, an agent stopped or taken over, what
//! reads for it, where to wake the phone.
use super::*;

/// `POST attachment`: one part of a file he is attaching. Parts are sent in order; the answer says how many bytes
/// the tower now has, which is where the next part starts. One sent again lands in the same place.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AttachmentPart {
    /// Random hex, chosen by the radio, the same for every part of the file. An utterance names it.
    pub id: String,
    /// What the file is called. The tower keeps the extension and makes the rest safe.
    pub name: String,
    /// Where in the file this part starts.
    pub from: u64,
    /// The bytes, base64: 120 KB of them at most, to fit one sealed message.
    pub data: String,
    /// How long the whole file is. The parts may arrive in any order and several at once, and the file is
    /// whole when every byte of it has come.
    pub total: u64,
}

/// One login a harness on this computer can run under: a subscription or plan with its own allowance. The tower
/// never sends anything secret about it, only what to call it and how much of it is used.
#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Account {
    /// What to pass back to switch to it. Means something only to the adapter that listed it.
    pub id: String,
    /// The harness it belongs to, by its row's id.
    pub harness: String,
    /// What to show him: usually the email it signs in with, or a key's last four characters. Only to show:
    /// two computers' accounts are the same one by [`Account::identity`], never by this.
    pub label: String,
    /// Who it is, as its tool records it.
    #[serde(default)]
    pub identity: crate::identity::AccountIdentity,
    /// It is the one every session of that harness is using now.
    #[serde(default)]
    pub live: bool,
    /// Its allowances, the longest window first. Empty when they could not be read.
    #[serde(default)]
    pub limits: Vec<Limit>,
    /// Why it cannot be used or checked, in words for him. Nothing when all is well.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub problem: Option<String>,
}

/// The label is usually his email: its debug form says whether there is one, never what it is.
impl std::fmt::Debug for Account {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Account").field("id", &self.id).field("harness", &self.harness).field("label", &crate::redact::Shown(&self.label)).field("identity", &self.identity).field("live", &self.live).field("limits", &self.limits).field("problem", &self.problem).finish()
    }
}

/// One allowance of an account: how much is used and when it starts again.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Limit {
    /// What the window is called: "week", "5 hours".
    pub name: String,
    /// From 0 to 1.
    pub used: f64,
    /// When it starts again, in milliseconds since 1970, if known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resets_at: Option<u64>,
}

/// `GET accounts`: every account the tower can switch between, for every harness that has them.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Accounts {
    /// The version of the radio protocol it is in.
    pub schema: crate::schema::Schema<Protocol>,
    #[serde(default, deserialize_with = "crate::radio::tolerant::list")]
    pub accounts: Vec<Account>,
    /// Something he should know about the list as a whole: why it is empty, or why it cannot be switched here.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// When the allowances were read, in milliseconds since 1970.
    #[serde(default)]
    pub checked_at: u64,
}

/// `POST accounts/use`: make this account the one its harness's sessions use.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UseAccount {
    pub harness: String,
    pub id: String,
}

/// `POST team`: put an agent in another team, one that exists or a new one. The agent keeps a name he gave it
/// and takes the next free number otherwise; the answer is [`Moved`] (what it is called now, and the id of the team
/// it is in), or a [`wire::Refusal`].
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MoveAgent {
    /// The agent's id, as the roster gives it.
    pub agent: crate::ids::AgentId,
    pub to: TeamPick,
}

/// The answer to [`MoveAgent`]: what the agent is called now, as its typed parts, and its team's id.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Moved {
    pub callsign: crate::routing::Callsign,
    pub team: crate::ids::TeamId,
    /// Which project that team is, the same on every computer ([`crate::routing::TeamKey`]). Not said by a tower
    /// from before it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub team_key: Option<crate::routing::TeamKey>,
}

/// Which team an agent goes to: one of his teams on that computer, by its id, or a new one he named.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TeamPick {
    Team { id: crate::ids::TeamId },
    New { name: String },
}

/// `POST folders`: the folders inside one of his folders on this computer, for choosing where a new team
/// works. `under` is a folder's whole path; empty is his home folder, where the walk starts. Any folder
/// on the computer can be listed, up to the top and into other disks.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct FoldersAsk {
    #[serde(default)]
    pub under: String,
}

/// One folder inside another: its name, and its whole path as the computer writes it, to pass back.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Folder {
    pub name: String,
    pub path: String,
}

/// The answer: where this is, as a whole path and as he would read it ("~/Companies"), the folder above it
/// (nothing at the top of the disk), and the folders inside it, without the hidden ones.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Folders {
    pub path: String,
    pub shown: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub up: Option<String>,
    pub folders: Vec<Folder>,
    /// The team that works in this folder, or the name a team there would have.
    #[serde(default)]
    pub team: String,
    /// A team works here already: a new agent joins it.
    #[serde(default)]
    pub has_team: bool,
}

/// `GET recent`: the folders the coding tools on this computer have had sessions in, newest first, for
/// choosing where a new agent works without walking there.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Recent {
    pub folders: Vec<RecentFolder>,
    /// The folder new projects are made and cloned in, whole, to pass back as the folder a new one is made
    /// inside. Empty from a computer whose airband is older than this.
    #[serde(default)]
    pub projects: String,
    /// The same as he would read it: "~/airband".
    #[serde(default)]
    pub projects_shown: String,
}

/// One of them.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct RecentFolder {
    /// Its whole path, to pass back.
    pub folder: String,
    /// The same as he would read it: "~/Companies/shop".
    pub shown: String,
    /// The team an agent started there is in: the one that already works there, or else the folder's own name.
    pub name: String,
    /// The id of the team that already works in this folder, when there is one.
    #[serde(default)]
    pub team: Option<crate::ids::TeamId>,
    /// The coding tools that have had sessions there, by id.
    #[serde(default)]
    pub tools: Vec<String>,
    /// When the last of those sessions was, in milliseconds since 1970. 0 when no tool has a record of one.
    #[serde(default)]
    pub at: u64,
}

/// `POST project`: make a new team, or start another agent in one that is there. Agents started in it work
/// in `folder` (a whole path, anywhere on the computer), which is made first when `make` is set. The tower then starts an agent there with
/// nothing to do yet, if it runs agents itself. The answer is a [`ProjectMade`], or a [`wire::Refusal`].
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NewProject {
    /// The team's name as he wrote it; the tower makes it a team's name. With `make`, the new folder is
    /// called exactly this.
    pub name: String,
    /// The folder its agents work in, or with `make` the folder the new one is made inside.
    pub folder: String,
    #[serde(default)]
    pub make: bool,
    /// The coding tool its first agent is, by id; the tower's usual one when left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool: Option<String>,
    /// What its first agent is started with in place of his defaults (`crate::defaults`), by the setting's id
    /// in the tool's row: a value as the tool calls it, or nothing to pass nothing. A setting left out has his
    /// default. Added within `airband.radio/9`: an older tower leaves it out, and starts it with the tool's own.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub settings: std::collections::BTreeMap<String, Option<String>>,
    /// The account its first agent starts signed in as, as `Launch::account` says. Added within
    /// `airband.radio/9`: an older tower leaves it out and starts it as the one in use.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account: Option<String>,
}

/// What `POST team/rename` answers: the name the team now has, as the tower writes it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TeamRenamed {
    pub team: String,
}

/// What `POST agent/rename` answers: what the agent is called now, as its typed parts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentRenamed {
    pub callsign: crate::routing::Callsign,
}

/// What `POST project` answers: what to tell him, and the team the agent is in.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectMade {
    pub say: String,
    /// The team's name, as the tower writes it.
    pub team: String,
    /// The team's id on that computer.
    pub id: crate::ids::TeamId,
    /// What came of starting its first agent, as data; nothing when none was started (one is started once he
    /// says what it should do).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effect: Option<Box<super::Effect>>,
}

/// `POST handoff`: hand an agent's work to a new session, on this computer or another of his, of any coding
/// tool, account and settings. With `note`, the agent is first asked to save its work and write a note for the
/// one that takes over, and the new session starts from that note alone: a fresh context. Without (an agent
/// that is out of usage cannot write one), the new session is given the conversation as the tower recorded it.
/// The old session is ended and put away once the new one has started; an agent defined in memory runs in the
/// new one from then on, and its file says the new tool, settings and computer. `Done` once it is under way:
/// what comes of it is said in the chat. A [`wire::Refusal`] when it cannot begin.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Handoff {
    pub agent: String,
    /// The computer it goes to, as this one calls it; none, it stays on this one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub computer: Option<String>,
    /// The coding tool of the new session; none, the tool it runs in now.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool: Option<String>,
    /// The account of that tool to start it as; none, the one in use.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account: Option<String>,
    /// What he chose for the new session, by each setting's id in its tool's row.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub settings: std::collections::BTreeMap<String, Option<String>>,
    /// Ask the agent for a note first.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub note: bool,
    /// For an agent defined in memory: the new session is not that agent. It carries the work on under a name
    /// of its own, and the agent's file is left as it is. Added within `airband.radio/9`; a tower from before
    /// 0.9.121 does not read it, and the new session is the agent.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub apart: bool,
}

/// `POST takeover`: have the tower take over an agent he started in a terminal of his own. That terminal's
/// session is ended and the same conversation carried on in a process the tower holds, so his words reach it
/// as his own. The answer is a [`crate::radio::TakeOverAnswer`] once it is under way, or a [`wire::Refusal`].
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TakeOver {
    pub agent: crate::ids::AgentId,
}

/// `POST giveback`: give an agent airband runs back to a terminal of his own. Its held copy is ended once it is
/// between turns (never in the middle of one), and the answer is the command that carries the same session on
/// there, on the model, effort and permission mode it had. A [`wire::Refusal`] when that cannot be said.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GiveBack {
    pub agent: crate::ids::AgentId,
}

/// What carries a session given back on in a terminal of his own: in folder `cwd`, the command `argv`, word
/// by word, for him to type.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GivenBack {
    pub cwd: String,
    pub argv: Vec<String>,
}

/// `POST stop`: stop what an agent is doing, now. Only for one the tower runs itself (`held`). Whatever he said
/// to it meanwhile, and has not taken back, it then reads together as its next turn. `Done`, or a [`wire::Refusal`].
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StopAgent {
    pub agent: crate::ids::AgentId,
    /// Send now only: interrupt the turn only while this message is still waiting for it.
    /// Older towers ignore it. Stop and restart leave it out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub queued: Option<crate::ids::MessageId>,
}

#[cfg(test)]
#[test]
fn only_send_now_names_the_queued_message() {
    let old = r#"{"agent":"a"}"#;
    let mut stop: StopAgent = serde_json::from_str(old).unwrap();
    assert_eq!(serde_json::to_string(&stop).unwrap(), old);
    stop.queued = Some("line".into());
    let body = serde_json::to_string(&stop).unwrap();
    assert_eq!(serde_json::from_str::<StopAgent>(&body).unwrap().queued.unwrap().as_str(), "line");
}

/// `POST archive`: put an agent away, or bring it back (`archived: false`). One his computer runs is ended
/// first, between turns; a session of his own terminal is only put away, and goes on running there. New in
/// `airband.radio/9`. `Done`, or a [`wire::Refusal`].
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArchiveAgent {
    pub agent: crate::ids::AgentId,
    pub archived: bool,
}

/// `POST hide`: stop following an agent at all, or follow it again (`hidden: false`). It is never ended: it goes on
/// running wherever it runs, and what it asks him stays at its own keyboard. Added within `airband.radio/9`; a
/// tower that does not know it refuses it. `Done`, or a [`wire::Refusal`].
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HideAgent {
    pub agent: crate::ids::AgentId,
    pub hidden: bool,
}

/// `POST remove`: forget agents he put away or hid, for good: each leaves the archived and hidden lists, and one
/// still on the radio leaves it too, ended first when the tower runs it (one at work is left as it is). Added
/// within `airband.radio/9`; a tower that does not know it refuses it. `Done`, or a [`wire::Refusal`] when none
/// was known.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RemoveAgents {
    pub agents: Vec<crate::ids::AgentId>,
}

/// `POST end`: end an agent the tower runs itself. Its input is closed and it finishes and signs off; what it
/// has done stays done. `Done`, or a [`wire::Refusal`].
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EndAgent {
    pub agent: crate::ids::AgentId,
}

/// The words on the two buttons that answer a request for leave, and what the chat shows for each. They are
/// never read: the answer itself is [`Act::Verdict`].
pub const ALLOW: &str = "Allow";

pub const DENY: &str = "Deny";

/// The third, on a request whose tool offers to allow it from now on ([`Message::always`]).
pub const ALWAYS_ALLOW: &str = "Always allow";

/// `POST team/rename`: he renamed one of his teams on this computer. Only what it is called changes: its agents,
/// folder and colour stay with it. [`TeamRenamed`] (the name it now has), or a [`wire::Refusal`].
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RenameTeam {
    /// The team's id on that computer.
    pub team: crate::ids::TeamId,
    pub to: String,
}

/// `POST team/colour`: he chose the colour one of his teams on this computer is drawn in, on every radio: a
/// place in a radio's list of team colours (a radio with fewer counts round). Kept with the team, and said in
/// the roster as `team_colour`. Added within `airband.radio/9`. `Done`, or a [`wire::Refusal`].
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecolourTeam {
    /// The team's id on that computer.
    pub team: crate::ids::TeamId,
    pub colour: u8,
}

/// `POST agent/rename`: he gave one of the agents on this computer a name of its own: what follows its team's
/// name, as he typed it ([`crate::routing::Callsign::given`]). It is called that on every radio and in what he
/// says to it, and keeps it when it comes back. New in `airband.radio/9`. [`AgentRenamed`], or a
/// [`wire::Refusal`] saying why (another agent of his is called that, or the name cannot be one).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RenameAgent {
    pub agent: crate::ids::AgentId,
    pub to: String,
}

/// `POST taken`: the names agents go by on his other computers, as his radio shows them ("shop 1"). A tower
/// gives none of its own agents a numbered name on this list, so two agents on his screen are never called the
/// same. When two computers gave the same number before either knew of the other, the agent that had it first
/// keeps it and the other takes the next free one: never the older one, which is already known by it. `{}`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Taken {
    /// The names on the computers before this one in his list. A radio from before `later` and `since` tells
    /// only these, and only to the later computer, which then moves its own agent off a number they share.
    pub callsigns: Vec<crate::routing::Callsign>,
    /// The teams on those computers, each with which project it is: a team here of the same project may have the
    /// same name, since it is the same team. Not said by a radio from before it, and then every name is taken.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub teams: Vec<KeyedTeam>,
    /// The names on the computers after this one in his list: kept off by a new number here like the others, but
    /// no team here is renamed for them (the later computer's team is the one that gives way). Added within
    /// `airband.radio/9`; a tower from before it does not read it, and is told nothing it did not hear before.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub later: Vec<crate::routing::Callsign>,
    /// When each numbered agent on those computers was given its number, where its computer said
    /// ([`super::RosterEntry::numbered_at`]): what decides which of two agents with one number keeps it. Added
    /// within `airband.radio/9`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub since: Vec<NumberedSince>,
}

/// A numbered agent on another of his computers, and when it was given its number.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NumberedSince {
    pub callsign: crate::routing::Callsign,
    /// Its id: of two given their numbers in the same millisecond, the lower id keeps it.
    pub agent: crate::ids::AgentId,
    /// In milliseconds since 1970, by its computer's clock.
    pub at: u64,
}

/// A team on another of his computers: what it is called, and which project it is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeyedTeam {
    pub name: String,
    pub key: crate::routing::TeamKey,
}

/// `POST teams`: his choices about his teams, the same for every computer, sent whole each time one changes
/// (new in `airband.radio/9`). A tower keeps, for each team and for each folder, the newest it has been told
/// (by `at`, from any of his radios), and goes by them for the agents it has and those that come later. `Done`.
/// His words: its debug form says only how many there are.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TeamChoices {
    /// What he called each of his teams, by which project it is.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub teams: Vec<TeamChoice>,
    /// Where he put the agents opened in each project's folder.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub moves: Vec<TeamMove>,
}

/// One of his teams, by which project it is, as he chose it. Each of its choices is a field of its own, left out
/// when he made none, so more can be added (how the team looks) without changing these.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TeamChoice {
    pub key: crate::routing::TeamKey,
    /// What he called it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// The colour he chose for it, as `team_colour` in the roster. Added within `airband.radio/9`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub colour: Option<u8>,
    /// When he chose, in milliseconds since 1970: of two for the same team, the later counts.
    pub at: u64,
}

/// He put an agent opened in one project's folder (`from`) in the team of another (`to`): every agent opened
/// there, on any of his computers, now or later, goes there, unless he placed it somewhere himself. `agent` is the
/// one he moved, which goes there whatever he did with it before.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TeamMove {
    pub from: crate::routing::TeamKey,
    pub to: crate::routing::TeamKey,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<crate::ids::AgentId>,
    /// When he chose, in milliseconds since 1970: of two for the same folder, the later counts.
    pub at: u64,
}

impl std::fmt::Debug for TeamChoices {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TeamChoices").field("teams", &self.teams.len()).field("moves", &self.moves.len()).finish()
    }
}

/// How many teams and how many folders his choices are kept for: the oldest are let go first.
pub const TEAM_CHOICES_KEEP: usize = 400;

impl TeamChoices {
    /// What he called the team of this project, if he named it.
    pub fn name_of(&self, key: &crate::routing::TeamKey) -> Option<&str> {
        self.teams.iter().find(|t| t.key == *key).and_then(|t| t.name.as_deref())
    }
    /// The colour he chose for the team of this project, if he chose one.
    pub fn colour_of(&self, key: &crate::routing::TeamKey) -> Option<u8> {
        self.teams.iter().find(|t| t.key == *key).and_then(|t| t.colour)
    }
    /// Where he put the agents opened in this project's folder, if he did.
    pub fn move_of(&self, from: &crate::routing::TeamKey) -> Option<&TeamMove> {
        self.moves.iter().find(|m| m.from == *from)
    }
    /// He named a team: kept in place of what he chose for it before.
    pub fn name(&mut self, key: crate::routing::TeamKey, name: String, at: u64) {
        self.take(TeamChoices { teams: vec![TeamChoice { key, name: Some(name), colour: None, at }], moves: Vec::new() });
    }
    /// He chose a team's colour: kept in place of the colour he chose for it before, its name staying.
    pub fn colour(&mut self, key: crate::routing::TeamKey, colour: u8, at: u64) {
        self.take(TeamChoices { teams: vec![TeamChoice { key, name: None, colour: Some(colour), at }], moves: Vec::new() });
    }
    /// He put the agents of a folder somewhere: kept in place of where he put them before.
    pub fn moved(&mut self, from: crate::routing::TeamKey, to: crate::routing::TeamKey, agent: Option<crate::ids::AgentId>, at: u64) {
        self.take(TeamChoices { teams: Vec::new(), moves: vec![TeamMove { from, to, agent, at }] });
    }
    /// Take what `told` holds that is newer than what is kept for the same team or folder; the newest
    /// [`TEAM_CHOICES_KEEP`] of each are kept. A team's choices are each a field of their own: one the newer
    /// leaves out is kept from the older (a name from one radio, a colour from another). Two radios that told the
    /// same thing at the same moment come to the same, whichever is taken first. True when anything changed.
    pub fn take(&mut self, told: TeamChoices) -> bool {
        fn newer<T: Ord + Clone>(kept: &mut Vec<T>, told: Vec<T>, same: impl Fn(&T, &T) -> bool, at: impl Fn(&T) -> u64, fill: impl Fn(&mut T, &T)) -> bool {
            let mut changed = false;
            for t in told {
                match kept.iter_mut().find(|k| same(k, &t)) {
                    // the later counts; at the same moment, the greater, so every tower comes to the same. What
                    // the later leaves out, the earlier gives
                    Some(k) if (at(k), &*k) >= (at(&t), &t) => {
                        let was = k.clone();
                        fill(k, &t);
                        changed |= *k != was;
                    }
                    Some(k) => {
                        let mut t = t;
                        fill(&mut t, k);
                        *k = t;
                        changed = true;
                    }
                    None => {
                        kept.push(t);
                        changed = true;
                    }
                }
            }
            kept.sort_by_key(|k| std::cmp::Reverse(at(k)));
            kept.truncate(TEAM_CHOICES_KEEP);
            changed
        }
        let teams = newer(&mut self.teams, told.teams, |a, b| a.key == b.key, |t| t.at, |into, from| {
            if into.name.is_none() {
                into.name.clone_from(&from.name);
            }
            if into.colour.is_none() {
                into.colour = from.colour;
            }
        });
        let moves = newer(&mut self.moves, told.moves, |a, b| a.from == b.from, |m| m.at, |_, _| {});
        teams || moves
    }
}

impl PartialOrd for TeamChoice {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for TeamChoice {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        (self.at, &self.key, &self.name, self.colour).cmp(&(other.at, &other.key, &other.name, other.colour))
    }
}
impl PartialOrd for TeamMove {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for TeamMove {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        (self.at, &self.from, &self.to, self.agent.as_ref().map(|a| a.as_str())).cmp(&(other.at, &other.from, &other.to, other.agent.as_ref().map(|a| a.as_str())))
    }
}

/// `POST dismiss`: he does not mean to answer this question. It stops being open: it no longer waits on him
/// in the chat, on its team or aloud. The agent is told nothing. `Done`, or a [`wire::Refusal`].
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Dismiss {
    pub message: crate::ids::MessageId,
}

/// `POST unsend`: take back something he said that is still `queued`. `Done`, or a [`wire::Refusal`] when it has gone.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Unsend {
    pub message: crate::ids::MessageId,
}

/// `POST reads`: choose what reads for this tower, from a radio. `kind` and `offer` name one of the tower's
/// own list (`ReadsOffer::provider` and `ReadsOffer::offer`): something that reads and that a person can
/// choose, never a command of the radio's own naming. `key` is its provider's key, or empty to use one this
/// tower already keeps for that provider. `set` is what else it is told.
/// The tower tries it with a real call first, and answers `{ reads }` (its name) or `{ error }`.
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct SetReads {
    pub kind: String,
    pub offer: String,
    #[serde(default)]
    pub key: String,
    #[serde(default)]
    pub set: std::collections::BTreeMap<String, String>,
}

/// Written out for debugging: whether a key was given, never the key, and the names of what is set.
impl std::fmt::Debug for SetReads {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SetReads").field("kind", &self.kind).field("offer", &self.offer).field("key", &crate::redact::Shown(&self.key)).field("set", &self.set.keys().collect::<Vec<_>>()).finish()
    }
}

/// Which of a tower's offers: the provider and the offer, both by id.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct OfferName {
    pub provider: String,
    pub offer: String,
}

/// What reads the agents' messages on a tower, by ids: one offer of a provider's, or nothing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Reading {
    /// Nothing does: he gets each message as it was written.
    Nothing,
    /// This offer, by the ids `GET reads` gives it.
    Offer(OfferName),
}

/// `GET reads`: what can read for this tower, from the tower's own catalogue and in the order to show it,
/// and which of them reads now (`now`; nothing when nothing does). A radio offers these and sends one back
/// by its ids (`SetReads`): it never has to match a name of its own against the tower's.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ReadsOffered {
    #[serde(default)]
    pub now: Option<OfferName>,
    /// Why what reads now could not, the last time it was asked. Nothing while it works.
    #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "crate::radio::tolerant::or_none")]
    pub failed: Option<crate::providers::Trouble>,
    #[serde(default, deserialize_with = "crate::radio::tolerant::list")]
    pub offers: Vec<ReadsOffer>,
}

/// One thing that can read for a tower.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ReadsOffer {
    /// The provider's id. One key serves everything a provider offers.
    pub provider: String,
    /// The offer's id among that provider's.
    pub offer: String,
    pub label: String,
    #[serde(default)]
    pub about: String,
    #[serde(default)]
    pub price: String,
    /// One of the few shown before the rest.
    #[serde(default)]
    pub preferred: bool,
    /// It runs on that computer and costs him nothing.
    #[serde(default)]
    pub free: bool,
    /// The coding tool whose sign-in on that computer it uses, by that tool's id. Empty when it uses none.
    #[serde(default)]
    pub login: String,
    /// It takes a key.
    #[serde(default)]
    pub key: bool,
    /// The tower already keeps a key for it. Only that it has one: never the key.
    #[serde(default)]
    pub has_key: bool,
    #[serde(default)]
    pub key_name: String,
    #[serde(default)]
    pub keys_at: String,
    #[serde(default)]
    pub asks: Vec<ReadsAsk>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ReadsAsk {
    pub field: String,
    pub question: String,
    #[serde(default)]
    pub usual: String,
}

/// `POST tools`: the coding tools he uses, by the ids their rows give them. He chooses them on his phone. Their
/// order decides nothing on his computer: a new agent he asks for without naming a tool is started by his usual
/// launcher when it starts one of these, else by the only launcher that does, else he is asked which.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UsesTools {
    pub tools: Vec<String>,
}

/// `POST brief`: how the model that writes his summaries is to write them, in his own words
/// (`crate::summary`), or nothing for the usual text. The rest of what that model is told stays the tower's.
/// Never logged. `text` is always said, as `null` for the usual text: a body without it is refused.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SummaryBrief {
    #[serde(deserialize_with = "Option::deserialize")]
    pub text: Option<String>,
}

impl std::fmt::Debug for SummaryBrief {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SummaryBrief").field("his", &self.text.is_some()).finish()
    }
}

/// `POST resume`: whether the chats open in his terminals when this computer restarts come back after, run by
/// airband (`airband resume`). `on` sets it; left out, nothing changes. Answered with [`ResumeHere`]. Added within
/// `airband.radio/9`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResumeChats {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on: Option<bool>,
}

/// Whether this computer brings back the chats in his terminals after it restarts, as it now stands.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResumeHere {
    pub on: bool,
}

/// `POST for-phone`: whether each new agent session on this computer is told, as it starts, that he reads it on
/// his phone and how to write for that. Off until he turns it on; turned off, sessions started after that are
/// told nothing.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ForPhone {
    pub on: bool,
}

/// `POST push`: where this radio can be woken when it is not listening: its address at a push service. The tower
/// keeps it with the pairing it came through and uses it only for what deserves a notification. An empty
/// `token` takes the address away.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PushTarget {
    /// The push service.
    pub provider: crate::relay::PushService,
    pub token: String,
}
