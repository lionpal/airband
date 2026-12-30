//! What every computer is to be told, kept on this phone until each has answered: where this device can be
//! woken, and which coding tools he uses. What writes his summaries is kept the same way with his other
//! choices (`choices.json`). Each computer's answer is kept by its id, so one that says no changes nothing
//! for the others, and one not reached is told when it is.
use super::fanout::Reach;
use super::*;
use airband_core::radio::PushTarget;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Where one computer stands with what is wanted.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub(crate) enum Delivery {
    /// Not answered yet: it is sent when the computer is reached.
    Pending,
    Done,
    /// It said no, or could not take it, with why in words for him. Not asked again until what is wanted
    /// changes.
    Refused { reason: String },
    /// It could not be sent it as things are (it needs a key that neither it nor this phone has), with why in
    /// words for him. Shown as a no, and tried again whenever it is reached, since that may have changed.
    Held { reason: String },
}

/// Something every computer is to have, with how each stands with it, by the computer's id. A computer not
/// listed has not been asked.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Intent<T> {
    /// Which one this is: one more each time what is wanted changes, so an answer to an older one changes
    /// nothing.
    pub(crate) rev: u64,
    pub(crate) wanted: T,
    #[serde(default)]
    pub(crate) per: BTreeMap<StationId, Delivery>,
}

impl<T> Intent<T> {
    /// The next one after `before`, wanting `wanted`, with no computer asked yet.
    pub(crate) fn after(before: Option<&Intent<T>>, wanted: T) -> Intent<T> {
        Intent { rev: before.map_or(1, |b| b.rev + 1), wanted, per: BTreeMap::new() }
    }
    /// That computer has not answered it yet: it is still to be sent.
    pub(crate) fn owed(&self, computer: &StationId) -> bool {
        matches!(self.per.get(computer), None | Some(Delivery::Pending | Delivery::Held { .. }))
    }
    /// Keep what that computer did with it.
    pub(crate) fn record<R>(&mut self, computer: &StationId, reach: &Reach<R>) {
        let now = match reach {
            Reach::Done(_) => Delivery::Done,
            Reach::Unreachable => Delivery::Pending,
            Reach::Refused(why) => Delivery::Refused { reason: why.clone() },
            Reach::Skipped(why) => Delivery::Held { reason: why.said() },
        };
        self.per.insert(computer.clone(), now);
    }
    /// How it stands as a whole among the computers paired now (`paired`, by id): taken by one at least, still
    /// waiting on one, or refused by every one it was put to, with each one's why. What a computer since
    /// unpaired did counts for nothing.
    pub(crate) fn standing(&self, paired: &[StationId]) -> Standing {
        let per: Vec<&Delivery> = self.per.iter().filter(|(c, _)| paired.contains(c)).map(|(_, d)| d).collect();
        if per.iter().any(|d| **d == Delivery::Done) {
            return Standing::Taken;
        }
        let refused: Vec<String> = per.iter().filter_map(|d| match d { Delivery::Refused { reason } | Delivery::Held { reason } => Some(reason.clone()), _ => None }).collect();
        if per.is_empty() || refused.len() < per.len() { Standing::Waiting } else { Standing::Refused(refused) }
    }
}

/// How something wanted stands as a whole ([`Intent::standing`]).
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Standing {
    Taken,
    Waiting,
    Refused(Vec<String>),
}

/// How his summaries are to be written, in his words; nothing for the usual text. Its debug form says only
/// whether there are words of his: they are never logged.
#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub(crate) struct Brief(pub(crate) Option<String>);

impl std::fmt::Debug for Brief {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("Brief").field(&self.0.is_some()).finish()
    }
}

/// What every computer is to be told about this device.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Intents {
    /// Where this device can be woken with a notification.
    #[serde(default)]
    pub(crate) push: Option<Intent<PushTarget>>,
    /// The coding tools he uses, the one he uses most first.
    #[serde(default)]
    pub(crate) tools: Option<Intent<Vec<String>>>,
    /// How his summaries are to be written, in his words; nothing for the usual text (`airband_core::summary`).
    /// Nothing at all until he first changes it.
    #[serde(default)]
    pub(crate) brief: Option<Intent<Brief>>,
    /// Whether agents on his computers can message each other (experimental). Nothing at all until he first
    /// turns it on: off.
    #[serde(default)]
    pub(crate) peers: Option<Intent<bool>>,
    /// Whether an agent on one of his computers can have one started on another without asking him first
    /// (experimental, with the one above). Nothing at all until he first turns it on: off.
    #[serde(default)]
    pub(crate) peers_start: Option<Intent<bool>>,
    /// Whether one of his computers can take a session from another, which ends it there (experimental, with
    /// the first above). Nothing at all until he first turns it on: off.
    #[serde(default)]
    pub(crate) peers_move: Option<Intent<bool>>,
    /// Whether every request for leave is allowed by itself on his computers (experimental). Nothing at all
    /// until he first turns it on: off.
    #[serde(default)]
    pub(crate) approve_all: Option<Intent<bool>>,
    /// Whether every question an agent asks him is left to that agent on his computers (experimental). Nothing
    /// at all until he first turns it on: off.
    #[serde(default)]
    pub(crate) your_call_all: Option<Intent<bool>>,
    /// Whether his computers switch to another saved account and resume when a usage limit is hit
    /// (experimental). Nothing at all until he first turns it on: off.
    #[serde(default)]
    pub(crate) auto_switch_accounts: Option<Intent<bool>>,
    /// Which two of his computers this phone has introduced to each other, the lower id first (`desk/peers.rs`):
    /// their names alone, never the secret they were given.
    #[serde(default, skip_serializing_if = "std::collections::BTreeSet::is_empty")]
    pub(crate) introduced: std::collections::BTreeSet<(StationId, StationId)>,
    /// His choices about his teams, the same for every computer (`POST teams`): what he called each, and where he
    /// put the agents opened in a project's folder. Nothing at all until he first renames a team or moves an
    /// agent.
    #[serde(default)]
    pub(crate) teams: Option<Intent<airband_core::radio::TeamChoices>>,
    /// His defaults for new agents, the same on every computer (`airband_core::defaults`): what this device
    /// chose, with what his computers answered that wins. Nothing at all until either.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) defaults: Option<Intent<airband_core::defaults::AgentDefaults>>,
    /// The defaults that let new agents do everything without asking that he said yes to on this device, as
    /// `<tool>/<setting>/<value>`: he is asked the first time only. Kept here, never sent.
    #[serde(default, skip_serializing_if = "std::collections::BTreeSet::is_empty")]
    pub(crate) widest_allowed: std::collections::BTreeSet<String>,
}

/// `intents.json` (`airband.kept.intents/1`; version 0, from before versions, has the same shape).
impl airband_core::schema::Versioned for Intents {
    const SPEAKS: airband_core::schema::Speaks = airband_core::schema::Speaks { name: "airband.kept.intents", oldest: 0, newest: 1 };
}
impl airband_io::kept::Keepable for Intents {}

impl Intents {
    /// Every computer is to have `wanted` for this kind: a new one when it differs from what is wanted now,
    /// else nothing. True when it changed.
    fn want<T: PartialEq>(slot: &mut Option<Intent<T>>, wanted: T) -> bool {
        if slot.as_ref().is_some_and(|i| i.wanted == wanted) {
            return false;
        }
        *slot = Some(Intent::after(slot.as_ref(), wanted));
        true
    }
    pub(crate) fn want_push(&mut self, target: PushTarget) -> bool {
        Self::want(&mut self.push, target)
    }
    pub(crate) fn want_tools(&mut self, tools: Vec<String>) -> bool {
        Self::want(&mut self.tools, tools)
    }
    pub(crate) fn want_brief(&mut self, brief: Option<String>) -> bool {
        Self::want(&mut self.brief, Brief(brief))
    }
    pub(crate) fn want_peers(&mut self, on: bool) -> bool {
        Self::want(&mut self.peers, on)
    }
    pub(crate) fn want_peers_start(&mut self, on: bool) -> bool {
        Self::want(&mut self.peers_start, on)
    }
    pub(crate) fn want_peers_move(&mut self, on: bool) -> bool {
        Self::want(&mut self.peers_move, on)
    }
    pub(crate) fn want_approve_all(&mut self, on: bool) -> bool {
        Self::want(&mut self.approve_all, on)
    }
    pub(crate) fn want_your_call_all(&mut self, on: bool) -> bool {
        Self::want(&mut self.your_call_all, on)
    }
    pub(crate) fn want_auto_switch_accounts(&mut self, on: bool) -> bool {
        Self::want(&mut self.auto_switch_accounts, on)
    }
    /// His choices about his teams with one more: `change` makes it, given when he chose, later than any he made
    /// before though this phone's clock was set back.
    fn want_teams(&mut self, change: impl FnOnce(&mut airband_core::radio::TeamChoices, u64)) -> bool {
        let mut wanted = self.teams.as_ref().map(|i| i.wanted.clone()).unwrap_or_default();
        let newest = wanted.teams.iter().map(|t| t.at).chain(wanted.moves.iter().map(|m| m.at)).max();
        change(&mut wanted, newest.map_or(0, |at| at + 1).max(airband_core::clock::now_ms()));
        Self::want(&mut self.teams, wanted)
    }
    /// He called the team of this project `name`, on every computer.
    pub(crate) fn want_team_name(&mut self, key: airband_core::routing::TeamKey, name: String) -> bool {
        self.want_teams(|c, at| c.name(key, name, at))
    }
    /// He chose the colour of the team of this project, on every computer.
    pub(crate) fn want_team_colour(&mut self, key: airband_core::routing::TeamKey, colour: u8) -> bool {
        self.want_teams(|c, at| c.colour(key, colour, at))
    }
    /// He put `agent`, opened in the project's folder `from`, in the team of the project `to`: every agent opened
    /// there goes there, on every computer.
    pub(crate) fn want_team_move(&mut self, from: airband_core::routing::TeamKey, to: airband_core::routing::TeamKey, agent: Option<airband_core::ids::AgentId>) -> bool {
        self.want_teams(|c, at| c.moved(from, to, agent, at))
    }
    /// His defaults for new agents, changed by `change` (true when it changed them): what every computer is to
    /// have. True when it changed.
    pub(crate) fn want_defaults(&mut self, change: impl FnOnce(&mut airband_core::defaults::AgentDefaults) -> bool) -> bool {
        let mut wanted = self.defaults.as_ref().map(|i| i.wanted.clone()).unwrap_or_default();
        change(&mut wanted) && Self::want(&mut self.defaults, wanted)
    }
    /// Let go of how computers not in `paired` stood with each: they are no longer his. True when any was.
    pub(crate) fn paired_only(&mut self, paired: &std::collections::HashSet<StationId>) -> bool {
        fn slot<T>(intent: &mut Option<Intent<T>>, paired: &std::collections::HashSet<StationId>) -> bool {
            let Some(intent) = intent else { return false };
            let had = intent.per.len();
            intent.per.retain(|c, _| paired.contains(c));
            intent.per.len() < had
        }
        // each slot is let go of, whichever had any
        [slot(&mut self.push, paired), slot(&mut self.tools, paired), slot(&mut self.brief, paired), slot(&mut self.peers, paired), slot(&mut self.peers_start, paired), slot(&mut self.peers_move, paired), slot(&mut self.approve_all, paired), slot(&mut self.your_call_all, paired), slot(&mut self.auto_switch_accounts, paired), slot(&mut self.teams, paired), slot(&mut self.defaults, paired), {
            let had = self.introduced.len();
            self.introduced.retain(|(a, b)| paired.contains(a) && paired.contains(b));
            self.introduced.len() < had
        }]
        .contains(&true)
    }
}

impl crate::kept::Rejoin for Intents {
    /// What was wanted since the file could not be read is what is wanted now, after anything the file
    /// held, so an answer to the file's older one changes nothing; the answers it has had are kept.
    fn rejoin(&mut self, since: Intents) {
        fn slot<T: PartialEq>(found: &mut Option<Intent<T>>, since: Option<Intent<T>>) {
            let Some(mut since) = since else { return };
            match found {
                Some(kept) if kept.wanted == since.wanted => kept.per.extend(since.per),
                _ => {
                    since.rev = since.rev.max(found.as_ref().map_or(0, |f| f.rev)) + 1;
                    *found = Some(since);
                }
            }
        }
        slot(&mut self.push, since.push);
        slot(&mut self.tools, since.tools);
        slot(&mut self.brief, since.brief);
        slot(&mut self.peers, since.peers);
        slot(&mut self.peers_start, since.peers_start);
        slot(&mut self.peers_move, since.peers_move);
        slot(&mut self.approve_all, since.approve_all);
        slot(&mut self.your_call_all, since.your_call_all);
        slot(&mut self.auto_switch_accounts, since.auto_switch_accounts);
        // his choices about his teams made since are joined with those the file held, the newest of each counting
        let teams = match (self.teams.take(), since.teams) {
            (Some(mut kept), Some(since)) => {
                let rev = kept.rev.max(since.rev) + 1;
                let joined = kept.wanted.take(since.wanted);
                Some(if joined { Intent { rev, wanted: kept.wanted, per: BTreeMap::new() } } else { kept })
            }
            (kept, since) => since.or(kept),
        };
        self.teams = teams;
        // his defaults made since are joined with those the file held, the newest of each counting
        let defaults = match (self.defaults.take(), since.defaults) {
            (Some(mut kept), Some(since)) => {
                let rev = kept.rev.max(since.rev) + 1;
                Some(if kept.wanted.take(since.wanted) { Intent { rev, wanted: kept.wanted, per: BTreeMap::new() } } else { kept })
            }
            (kept, since) => since.or(kept),
        };
        self.defaults = defaults;
        self.introduced.extend(since.introduced);
        self.widest_allowed.extend(since.widest_allowed);
    }
}

/// The intents, as this device keeps them (`intents.json`). Kept nowhere in a test with no folder.
#[derive(Default)]
pub(crate) struct KeptIntents {
    pub(crate) now: Intents,
    /// `intents.json`. Its `opened` is the words for him when it could not be read as the app opened: told once.
    pub(crate) file: crate::kept::File<Intents>,
}

/// What this file holds, for him when it could not be read.
pub(crate) const INTENTS_WHAT: &str = "What your computers were told";
impl KeptIntents {
    pub(crate) fn open(dir: &str) -> KeptIntents {
        let (now, file) = crate::kept::File::open(dir, "intents.json", INTENTS_WHAT, "Your computers may be told again what they already know.");
        KeptIntents { now, file }
    }
    /// Change them, with the save to write once the desk's lock is let go.
    pub(crate) fn change<R>(&mut self, f: impl FnOnce(&mut Intents) -> R) -> (R, crate::kept::Save) {
        self.file.again(&mut self.now);
        let out = f(&mut self.now);
        (out, self.file.save(&self.now))
    }
}

/// How each computer stands with one thing wanted, for the view: by name, in his order of computers. Only
/// the ones that do not have it yet.
pub(super) fn lines<T>(intent: &Intent<T>, state: &State) -> Vec<DeskReachLine> {
    state
        .computers
        .iter()
        .filter(|c| c.his())
        .filter_map(|c| {
            let id = c.id();
            let state_now = match intent.per.get(&id) {
                Some(Delivery::Done) => return None,
                Some(Delivery::Refused { reason } | Delivery::Held { reason }) => DeskDelivery::Refused { reason: reason.clone() },
                Some(Delivery::Pending) | None => DeskDelivery::Waiting,
            };
            Some(DeskReachLine { computer: id.to_string(), name: state.computer_name(&id), state: state_now })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kept::Rejoin;

    #[test]
    fn a_file_kept_while_agents_could_be_told_to_write_for_his_phone_still_opens_with_the_rest() {
        let kept = r#"{"brief":{"rev":3,"wanted":"Short.","per":{}},"for_phone":{"rev":1,"wanted":true,"per":{}},"peers":{"rev":2,"wanted":true,"per":{}}}"#;
        let opened: Intents = serde_json::from_str(kept).unwrap();
        assert_eq!(opened.brief.map(|b| b.rev), Some(3));
        assert_eq!(opened.peers.map(|p| p.wanted), Some(true));
    }

    #[test]
    fn what_was_wanted_while_the_file_could_not_be_read_is_what_is_wanted() {
        let target = |t: &str| PushTarget { provider: airband_core::relay::PushService::Apns, token: t.into() };
        let mut found = Intents { push: Some(Intent { rev: 5, wanted: target("old"), per: BTreeMap::new() }), tools: Some(Intent { rev: 2, wanted: vec!["some-tool".into()], per: BTreeMap::from([(StationId::new("a"), Delivery::Done)]) }), brief: None, peers: None, peers_start: None, peers_move: None, introduced: Default::default(), teams: None, defaults: None, widest_allowed: Default::default(), approve_all: None, your_call_all: None, auto_switch_accounts: None };
        let since = Intents { push: Some(Intent::after(None, target("new"))), tools: Some(Intent { rev: 1, wanted: vec!["some-tool".into()], per: BTreeMap::from([(StationId::new("b"), Delivery::Done)]) }), brief: None, peers: None, peers_start: None, peers_move: None, introduced: Default::default(), teams: None, defaults: None, widest_allowed: Default::default(), approve_all: None, your_call_all: None, auto_switch_accounts: None };
        found.rejoin(since);
        let push = found.push.unwrap();
        assert_eq!((push.wanted.token.as_str(), push.rev), ("new", 6), "an answer to the file's older one would count for the new one");
        let tools = found.tools.unwrap();
        assert_eq!((tools.rev, tools.per.len()), (2, 2));
    }

    #[test]
    fn only_computers_paired_now_count_and_one_that_needed_a_key_is_asked_again() {
        let (a, b) = (StationId::new("a"), StationId::new("b"));
        let mut i = Intent::after(None, ());
        i.record::<()>(&a, &Reach::Done(()));
        i.record::<()>(&b, &Reach::Refused("No.".into()));
        // a computer since unpaired that took it does not make it taken
        assert_eq!(i.standing(std::slice::from_ref(&b)), Standing::Refused(vec!["No.".into()]));
        assert_eq!(i.standing(&[a.clone(), b.clone()]), Standing::Taken);
        assert_eq!(i.standing(&[]), Standing::Waiting);
        // one that could not be sent it for want of a key shows why, and is tried again
        i.record::<()>(&b, &Reach::Skipped(crate::choices::Withheld::NoKey));
        assert!(i.owed(&b));
        assert_eq!(i.standing(std::slice::from_ref(&b)), Standing::Refused(vec![crate::choices::Withheld::NoKey.said()]));
        i.record::<()>(&b, &Reach::Refused("No.".into()));
        assert!(!i.owed(&b));
    }
}
