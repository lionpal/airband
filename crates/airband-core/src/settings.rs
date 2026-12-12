//! An agent's own settings, as he sees and changes them from his phone: the model it runs on, how hard it
//! thinks, how much it does without asking. What a tool has is its row's to say (`settings` in
//! `catalog/tools/<id>.json`, [`RowSetting`]); what each is set to now is read from the tool itself, never
//! guessed. The tower answers `GET settings` with [`AgentSettings`] and takes `PUT settings` ([`SetSetting`]);
//! the rules both the phone and the tower keep are [`needs_confirm`] and [`changes`].
use crate::tools::Choice;
use serde::{Deserialize, Serialize};

/// What kind of setting it is, by airband's own list: where it goes in the menu, and which rules hold for it.
/// What a tool calls it is its row's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    /// The model it runs on.
    Model,
    /// How hard it thinks.
    Effort,
    /// How much it does without asking.
    Access,
    /// Whether it plans before it does.
    Plan,
    /// How fast it answers.
    Speed,
}

/// One setting a tool's row declares.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, serde(deny_unknown_fields))]
pub struct RowSetting {
    /// What the tool calls it: the key of its launcher's `set` line, for a tool driven by lines.
    pub id: String,
    pub role: Role,
    /// What it is called to him.
    pub name: String,
    /// For a tool that speaks the Agent Client Protocol: the protocol's own word for the kind of setting
    /// (`category`), by which the tool's own list of it is found. The tool lists its values itself.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub acp: Option<String>,
    /// The values it can have, when the row lists them. Empty: the tool lists them (`acp`), or for a model or
    /// an effort, what its launcher lists.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub choices: Vec<Choice>,
    /// The values that let the agent do the most without asking (bypass, full access): changing to one asks him
    /// first. Only the row says so, and only the row compiled into this build.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub widest: Vec<String>,
    /// Values its tool takes only when an agent is started with them, never while it runs.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub not_live: Vec<String>,
    /// The value its tool starts an agent with when it is passed none, when the tool always starts with the same
    /// one: what an agent airband started with nothing for it is shown to have.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub usual: Option<String>,
}

/// The settings an agent of a tool with no row has, when it speaks the Agent Client Protocol: the kinds the
/// protocol names, with what the tool lists for each. None is widest: only a row can say that.
pub fn acp_without_a_row() -> Vec<RowSetting> {
    [("model", Role::Model, "Model"), ("thought_level", Role::Effort, "Effort"), ("mode", Role::Access, "Mode")]
        .into_iter()
        .map(|(category, role, name)| RowSetting { id: category.into(), role, name: name.into(), acp: Some(category.into()), choices: Vec::new(), widest: Vec::new(), not_live: Vec::new(), usual: None })
        .collect()
}

/// One value a setting can have, as he is shown it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SettingChoice {
    /// What the tool calls it, and takes.
    pub id: String,
    pub name: String,
    /// It lets the agent do the most without asking: he is asked before it is chosen.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub widest: bool,
}

/// How a change of a setting reaches the agent as it runs now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Changes {
    /// Its tool takes the change while it runs.
    Live,
    /// It runs in a terminal of his: to change it, take it over.
    TakeOver,
    /// Not from here, and why.
    Cannot { why: CannotChange },
}

/// Why a setting cannot be changed from here.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CannotChange {
    /// Its tool has no way to take it from outside.
    ToolCannot,
    /// What holds the agent on his computer is from a build of airband before this could be changed.
    HolderTooOld,
}

/// One of an agent's settings: what it is now, what it can be, and how it is changed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Setting {
    pub id: String,
    pub role: Role,
    pub name: String,
    /// Its value now, by the tool's id. Nothing when it is not known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub now: Option<String>,
    /// Its value now as he is shown it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shown: Option<String>,
    #[serde(default)]
    pub choices: Vec<SettingChoice>,
    pub changes: Changes,
}

/// `GET settings`: whose.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SettingsQuery {
    pub agent: crate::ids::AgentId,
}

/// `GET settings`'s answer, and `PUT settings`'s: an agent's settings, in the order of their roles.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentSettings {
    /// Its tower can restart this chat with the same native session.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub restarts: bool,
    /// Its tower can continue this session after a selected reply.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub history: bool,
    pub agent: crate::ids::AgentId,
    #[serde(default, deserialize_with = "crate::radio::tolerant::list")]
    pub settings: Vec<Setting>,
}

/// `PUT settings`: change one setting of one agent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetSetting {
    pub agent: crate::ids::AgentId,
    pub setting: String,
    pub value: String,
    /// He said yes to the question naming the agent that is put before a change to the widest access.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub confirmed: bool,
}

/// Whether changing `setting` to `value` asks him first: a value that lets it do the most without asking.
pub fn needs_confirm(setting: &Setting, value: &str) -> bool {
    setting.role == Role::Access && setting.choices.iter().any(|c| c.id == value && c.widest)
}

/// How a setting of an agent changes from here. `held`: its computer runs it. `holder_new`: what holds it
/// takes changes. `tool_takes`: its tool has a way to take the change while it runs. `takes_over`: one he
/// started in a terminal can be taken over.
pub fn changes(held: bool, holder_new: bool, tool_takes: bool, takes_over: bool) -> Changes {
    match (held, holder_new, tool_takes) {
        (true, false, _) => Changes::Cannot { why: CannotChange::HolderTooOld },
        (true, true, true) => Changes::Live,
        (true, true, false) => Changes::Cannot { why: CannotChange::ToolCannot },
        (false, ..) if takes_over => Changes::TakeOver,
        (false, ..) => Changes::Cannot { why: CannotChange::ToolCannot },
    }
}

/// The question put before a change to the widest access, naming the agent, and the button that says yes.
pub fn confirm_widest(callsign: &str) -> (String, &'static str) {
    (format!("Let {callsign} run everything without asking?"), "Allow everything")
}

/// What he is shown for a value that cannot be read.
pub const NOT_KNOWN: &str = "Not known";

/// What he is shown for a setting of an agent airband started with nothing passed for it, whose tool's row names
/// no value it always starts with: the tool decided.
pub const TOOLS_OWN: &str = crate::defaults::UNSET;

#[cfg(test)]
mod tests {
    use super::*;

    fn access(widest: bool) -> Setting {
        Setting { id: "mode".into(), role: Role::Access, name: "Permissions".into(), now: None, shown: None, choices: vec![SettingChoice { id: "ask".into(), name: "Ask".into(), widest: false }, SettingChoice { id: "all".into(), name: "All".into(), widest }], changes: Changes::Live }
    }

    #[test]
    fn only_the_widest_access_asks_first() {
        assert!(needs_confirm(&access(true), "all"));
        assert!(!needs_confirm(&access(true), "ask"));
        assert!(!needs_confirm(&access(false), "all"));
        // another role marked widest asks nothing: the rule is for access
        assert!(!needs_confirm(&Setting { role: Role::Model, ..access(true) }, "all"));
    }

    #[test]
    fn how_a_setting_changes_is_one_rule() {
        assert_eq!(changes(true, true, true, false), Changes::Live);
        assert_eq!(changes(true, false, true, false), Changes::Cannot { why: CannotChange::HolderTooOld });
        assert_eq!(changes(true, true, false, true), Changes::Cannot { why: CannotChange::ToolCannot });
        assert_eq!(changes(false, true, true, true), Changes::TakeOver);
        assert_eq!(changes(false, true, true, false), Changes::Cannot { why: CannotChange::ToolCannot });
    }

    #[test]
    fn the_shapes_on_the_wire() {
        let set: SetSetting = serde_json::from_str(r#"{"agent":"a1","setting":"mode","value":"all"}"#).unwrap();
        assert!(!set.confirmed);
        assert_eq!(serde_json::to_value(Changes::Cannot { why: CannotChange::HolderTooOld }).unwrap(), serde_json::json!({ "kind": "cannot", "why": "holder_too_old" }));
        let s = access(true);
        assert_eq!(serde_json::from_str::<Setting>(&serde_json::to_string(&s).unwrap()).unwrap(), s);
        let row: RowSetting = serde_json::from_str(r#"{"id":"mode","role":"access","name":"Permissions","acp":"mode","widest":["full"]}"#).unwrap();
        assert_eq!((row.role, row.acp.as_deref(), row.widest.as_slice()), (Role::Access, Some("mode"), ["full".to_string()].as_slice()));
    }
}
