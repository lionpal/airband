//! What a new agent airband starts is set to when he names nothing for it: his defaults, one per setting of each
//! coding tool, chosen once on any phone or client of his and the same on every computer.
//!
//! Which settings a tool has is its row's to say (`settings` in `catalog/tools/<id>.json`,
//! [`crate::settings::RowSetting`]), the same rows an agent's own settings page shows: nothing here names a tool or
//! a setting. A default is kept by the tool's id and the setting's id, with the value as the tool calls it. Each
//! may be unset, which is the tool's own default: nothing is passed for it. An unset kept here is a choice too
//! (he cleared it), and travels like a value, so a clear made later wins over a value made before.
//!
//! The defaults live only on his computers and devices. A phone or client that changes one tells every computer
//! it is paired with (`POST /v1/radio/defaults`), and each computer tells the computers it is linked to (`POST
//! /v1/peer/defaults`); both answer with what they hold, so a computer that was away catches up from whichever
//! reaches it first. Each passes through the relay sealed, as all radio and peer traffic does.
//!
//! **Which of two values wins.** Every value carries a [`Stamp`]: when it was chosen, and by which device. Of two
//! for the same setting the greater stamp wins wherever they meet, in whatever order they arrive, so every
//! computer comes to the same. Clocks on two devices can disagree, so a stamp is not the wall clock alone: a
//! device that changes a setting stamps it later than every stamp it holds (`max(now, newest + 1)`, a Lamport
//! clock riding on the wall clock). A change he makes after seeing another, on any device, therefore always wins
//! over it, however far behind that device's clock is; two made apart are ordered by their clocks, and two at
//! the same millisecond by the devices' ids, then by the values, so the tie is decided the same everywhere. A
//! hybrid logical clock was weighed and not needed: nothing here reads a stamp as a time of day.
use crate::settings::{Role, SettingChoice};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// When a value was chosen, and by which device: of two, the greater wins ([`AgentDefaults::take`]).
#[derive(Debug, Clone, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Stamp {
    /// Milliseconds since 1970 by the clock of the device that chose it, or one past the newest stamp it held,
    /// whichever is later.
    pub at: u64,
    /// The id of the device that chose it: decides between two chosen at the same millisecond.
    #[serde(default)]
    pub by: String,
}

/// One default: a value as the tool calls it, or nothing for the tool's own; and when it was chosen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DefaultValue {
    /// Nothing: he cleared it, and the tool's own default holds.
    #[serde(default)]
    pub value: Option<String>,
    pub stamp: Stamp,
}

impl DefaultValue {
    /// The order two values for one setting are ranked in: by stamp, then by the value, so two with the same
    /// stamp (which no two devices make) are still ranked the same everywhere.
    fn rank(&self) -> (&Stamp, &Option<String>) {
        (&self.stamp, &self.value)
    }
}

/// His defaults for new agents, by the tool's id, then the setting's id. The same on each of his computers once
/// they have met. Sent whole: they are a handful of values.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentDefaults {
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub tools: BTreeMap<String, BTreeMap<String, DefaultValue>>,
}

/// How many tools, and settings of one tool, are kept: more is no choice of his, and is not kept.
pub const KEEP_MOST: usize = 64;
/// The longest a tool's id, a setting's id or a value may be.
pub const LONGEST: usize = 200;

impl AgentDefaults {
    /// Nothing is held: no choice of his has reached here.
    pub fn is_empty(&self) -> bool {
        self.tools.is_empty()
    }

    /// The default for one setting of a tool, when one is set.
    pub fn value(&self, harness: &str, setting: &str) -> Option<&str> {
        self.tools.get(harness)?.get(setting)?.value.as_deref()
    }

    /// Every default set for a tool, by setting: what a new agent of it is started with. An unset one is left
    /// out, and nothing is passed for it.
    pub fn of(&self, harness: &str) -> BTreeMap<String, String> {
        self.tools.get(harness).map(|s| s.iter().filter_map(|(id, v)| Some((id.clone(), v.value.clone()?))).collect()).unwrap_or_default()
    }

    /// The newest stamp's time held, of any setting: a change made here is stamped after it.
    fn newest(&self) -> u64 {
        self.tools.values().flat_map(|s| s.values()).map(|v| v.stamp.at).max().unwrap_or(0)
    }

    /// He chose `value` for one setting of a tool (nothing: the tool's own) on the device `by`, at `now` by its
    /// clock. Stamped later than every stamp held, so it wins over each, wherever it meets them. True when it
    /// changed what is held.
    pub fn set(&mut self, harness: &str, setting: &str, value: Option<String>, by: &str, now: u64) -> bool {
        if self.tools.get(harness).and_then(|s| s.get(setting)).is_some_and(|v| v.value == value) {
            return false;
        }
        let stamp = Stamp { at: now.max(self.newest() + 1), by: by.to_string() };
        self.take(AgentDefaults { tools: BTreeMap::from([(harness.to_string(), BTreeMap::from([(setting.to_string(), DefaultValue { value, stamp })]))]) })
    }

    /// Take from `told` each value that wins over the one held for the same setting (its stamp is greater), and
    /// any held for none: an older one arriving late changes nothing. Whatever order the same values arrive in,
    /// what is held comes to the same. Ids or values too long, and more than [`KEEP_MOST`], are not taken. True
    /// when anything changed.
    pub fn take(&mut self, told: AgentDefaults) -> bool {
        let mut changed = false;
        for (harness, settings) in told.tools {
            if harness.len() > LONGEST {
                continue;
            }
            if !self.tools.contains_key(&harness) && self.tools.len() >= KEEP_MOST {
                continue;
            }
            let held = self.tools.entry(harness).or_default();
            for (setting, value) in settings {
                if setting.len() > LONGEST || value.value.as_ref().is_some_and(|v| v.len() > LONGEST) || value.stamp.by.len() > LONGEST {
                    continue;
                }
                let room = held.len() < KEEP_MOST;
                match held.get_mut(&setting) {
                    Some(kept) if kept.rank() >= value.rank() => {}
                    Some(kept) => {
                        *kept = value;
                        changed = true;
                    }
                    None if room => {
                        held.insert(setting, value);
                        changed = true;
                    }
                    None => {}
                }
            }
        }
        self.tools.retain(|_, s| !s.is_empty());
        changed
    }
}

/// The route another of his computers reaches them by, opened only by a pair's key ([`crate::peer`]): its
/// defaults, answered with this one's.
pub mod peer_at {
    use crate::wire::Nothing;
    crate::wire::endpoints! {
        /// Its defaults, answered with this computer's, each side taking what wins.
        Defaults: Post "/v1/peer/defaults", Nothing, super::AgentDefaults => super::AgentDefaults;
    }
}

/// `POST /v1/radio/defaults`: his defaults as this device holds them, for the computer to take what wins; and,
/// for the New agent card, the team a new agent is for, so the computer can say where it would work.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DefaultsAsk {
    #[serde(default)]
    pub defaults: AgentDefaults,
    /// The team, by its id on that computer, when it has the team.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub team: Option<crate::ids::TeamId>,
    /// Which project the team is, the same on every computer: found by it on a computer whose team has another id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<crate::routing::TeamKey>,
    /// What the team is called: the name of a new folder for it, where the computer has none of its folders.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

/// A computer's answer to his defaults: what it holds now, having taken his, and the settings of each tool it
/// can start, from the tools' rows, as an agent's own settings page shows them.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DefaultsHere {
    #[serde(default)]
    pub defaults: AgentDefaults,
    /// Each tool this computer can start agents of, in the catalogue's order.
    #[serde(default)]
    pub tools: Vec<ToolDefaults>,
    /// Where a new agent of the team asked about would work here, when one was asked about.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<FolderGuess>,
    /// The tool it starts when none is named (its usual launcher's), by id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub usual: Option<String>,
}

/// Where a new agent of a team would work on a computer: the folder its team works in there, or a new folder
/// named for the team in the projects folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FolderGuess {
    /// The whole path; with `make`, the folder the new one is made in.
    pub path: String,
    /// As he is shown it (`~/shop`): with `make`, the new folder's.
    pub shown: String,
    /// The folder is made first, called `name`, inside `path`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub make: bool,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
}

/// One tool's settings a new agent can be started with.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolDefaults {
    /// The tool's id in the catalogue.
    pub harness: String,
    /// What it is called to him.
    pub name: String,
    /// In the order of their roles.
    #[serde(default)]
    pub settings: Vec<DefaultRow>,
    /// It can start a chat here: its program is found on this computer, or it has an account here (signed in or
    /// saved). False for a tool airband knows how to start but that is not here. Added within `airband.radio/9`:
    /// an older tower leaves it out.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub found: bool,
}

/// One setting a new agent of a tool can be started with: the tool's row, with the values this computer knows
/// it can have.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DefaultRow {
    pub id: String,
    pub role: Role,
    pub name: String,
    /// Empty when the tool lists them itself and it has not been asked yet.
    #[serde(default)]
    pub choices: Vec<SettingChoice>,
    /// The choice a new agent of the tool opens with when he sets none (the tool's own default), when the tool
    /// said: shown with [`UNSET`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opens_with: Option<String>,
}

/// What a setting with no default is shown as: the tool decides.
pub const UNSET: &str = "Tool\u{2019}s default";

/// The question put the first time he makes the widest access a tool's default for new agents (`tool`: what the
/// tool is called), and the button that says yes. Asked once: after his yes it is not asked again.
pub fn confirm_widest_default(tool: &str) -> (String, &'static str) {
    (format!("Start every new {tool} chat able to run everything without asking?"), "Allow everything")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(harness: &str, setting: &str, value: Option<&str>, at: u64, by: &str) -> AgentDefaults {
        AgentDefaults { tools: BTreeMap::from([(harness.into(), BTreeMap::from([(setting.into(), DefaultValue { value: value.map(String::from), stamp: Stamp { at, by: by.into() } })]))]) }
    }

    #[test]
    fn the_newest_wins_on_every_computer_whatever_order_they_arrive_in() {
        let phone = one("tool", "model", Some("big"), 100, "phone");
        let laptop = one("tool", "model", Some("small"), 200, "laptop");
        let (mut a, mut b) = (AgentDefaults::default(), AgentDefaults::default());
        assert!(a.take(phone.clone()));
        assert!(a.take(laptop.clone()));
        assert!(b.take(laptop));
        // the older arriving late changes nothing
        assert!(!b.take(phone));
        assert_eq!(a, b);
        assert_eq!(a.value("tool", "model"), Some("small"));
    }

    #[test]
    fn a_clear_made_later_wins_over_a_value_and_an_older_value_never_brings_it_back() {
        let mut held = one("tool", "mode", Some("all"), 100, "phone");
        assert!(held.take(one("tool", "mode", None, 101, "laptop")));
        assert_eq!(held.value("tool", "mode"), None);
        assert!(held.of("tool").is_empty(), "unset: nothing is passed");
        assert!(!held.take(one("tool", "mode", Some("all"), 100, "phone")));
        assert_eq!(held.value("tool", "mode"), None);
    }

    #[test]
    fn the_same_moment_is_decided_by_the_device_the_same_everywhere() {
        let (x, y) = (one("tool", "model", Some("big"), 100, "aaa"), one("tool", "model", Some("small"), 100, "bbb"));
        let (mut a, mut b) = (AgentDefaults::default(), AgentDefaults::default());
        a.take(x.clone());
        a.take(y.clone());
        b.take(y);
        b.take(x);
        assert_eq!((a.value("tool", "model"), b.value("tool", "model")), (Some("small"), Some("small")));
    }

    #[test]
    fn a_change_made_after_seeing_another_wins_though_this_devices_clock_is_behind() {
        // the laptop's clock is an hour ahead: what it chose is stamped then
        let mut phone = one("tool", "model", Some("big"), 3_600_000 + 500, "laptop");
        // the phone, at 500 by its own clock, chooses after seeing it
        assert!(phone.set("tool", "model", Some("small".into()), "phone", 500));
        let mut laptop = one("tool", "model", Some("big"), 3_600_000 + 500, "laptop");
        assert!(laptop.take(phone.clone()));
        assert_eq!(laptop.value("tool", "model"), Some("small"));
        // the same value again is no change, and stamps nothing
        assert!(!phone.set("tool", "model", Some("small".into()), "phone", 600));
    }

    #[test]
    fn what_is_too_long_or_too_many_is_not_kept() {
        let mut held = AgentDefaults::default();
        assert!(!held.take(one("tool", &"s".repeat(LONGEST + 1), Some("v"), 1, "p")));
        assert!(!held.take(one("tool", "model", Some(&"v".repeat(LONGEST + 1)), 1, "p")));
        for n in 0..KEEP_MOST + 3 {
            held.take(one("tool", &format!("s{n}"), Some("v"), 1, "p"));
        }
        assert_eq!(held.tools["tool"].len(), KEEP_MOST);
    }

    #[test]
    fn the_shapes_on_the_wire() {
        let held = one("claude-code", "mode", None, 5, "phone");
        let json = serde_json::to_value(&held).unwrap();
        assert_eq!(json, serde_json::json!({ "tools": { "claude-code": { "mode": { "value": null, "stamp": { "at": 5, "by": "phone" } } } } }));
        assert_eq!(serde_json::from_value::<AgentDefaults>(json).unwrap(), held);
        assert_eq!(serde_json::from_str::<AgentDefaults>("{}").unwrap(), AgentDefaults::default());
        assert_eq!(serde_json::from_str::<DefaultsHere>("{}").unwrap(), DefaultsHere::default());
    }
}
