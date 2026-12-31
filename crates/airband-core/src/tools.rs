//! How a coding tool's agents are started: the launchers a tool's row in the catalogue carries
//! (`catalog/tools/<id>.json`), and the ones he adds in his own settings.
//!
//! A launcher names a program that is run on his computer. So the ones that come with airband are part of
//! the build and never of a catalogue fetched later (`catalog::accept`).
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// One way to start a new agent.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(test, serde(deny_unknown_fields))]
pub struct Launcher {
    /// What it is called: where he sets the usual one, and what the tower remembers an agent was started by.
    /// In his own settings the name is the key it is written under, and this is filled in from that.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    /// The coding tool it starts, by that tool's id (its row's, in `catalog/tools/`): which adapter its agents report through,
    /// which launcher carries on an agent of that kind, and what he means when he asks for a tool by name. In a
    /// tool's own row it is that tool, and is filled in from the row.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub harness: String,
    /// The command. `{cwd}`, `{task}`, `{project}` and `{session}` (a fresh name for a terminal session) are
    /// filled in, and `{options}` is where the arguments for a model and an effort go. Not used by a launcher
    /// held through the Agent Client Protocol, whose program is in `held`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub argv: Vec<String>,
    /// The models he can ask for by name ("with opus, …"), each with what the tool calls it.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub models: BTreeMap<String, String>,
    /// The efforts he can ask for ("with fable high, …"), as the tool takes them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub efforts: Vec<String>,
    /// The arguments that choose a model, with `{model}` filled in.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub with_model: Vec<String>,
    /// The arguments that choose an effort, with `{effort}` filled in.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub with_effort: Vec<String>,
    /// The permission modes an agent of its tool can be carried on in, by the tool's own name for each, with
    /// the arguments that set it (none for the one it starts in by itself). One he took over is carried on in
    /// the mode it ran in, and never one this picks; with this set, a session in a mode not listed here is not
    /// carried on by it.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub with_mode: BTreeMap<String, Vec<String>>,
    /// The arguments that keep an agent from tools, whatever its permission mode, with `{deny}` filled in as a
    /// JSON array of the tool's own names for them. None: its tool cannot be kept from a tool this way.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub with_deny: Vec<String>,
    /// When set, the tower does not hand the agent off: it keeps the process in a holder of its own
    /// (`airband hold`) and gives it his words as his own turns.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub held: Option<Held>,
    /// How a session of one of its agents is carried on in a terminal of his own, for him to type when he takes
    /// it back from airband. Nothing when its row does not say.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub in_terminal: Option<InTerminal>,
    /// The kinds of computer it works on, each as Rust names them (`std::env::consts::OS`: "macos", "linux",
    /// "windows"); on any other it is not offered. None named: every kind.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub os: Vec<String>,
}

impl Launcher {
    /// Whether it works on the kind of computer this is.
    pub fn runs_here(&self) -> bool {
        self.runs_on(std::env::consts::OS)
    }
    /// Whether it works on this kind of computer (`std::env::consts::OS`).
    pub fn runs_on(&self, os: &str) -> bool {
        self.os.is_empty() || self.os.iter().any(|o| o == os)
    }
}

/// The command that carries a session on in a terminal of his own, with the arguments that keep it on the
/// model, effort and permission mode it had.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(test, serde(deny_unknown_fields))]
pub struct InTerminal {
    /// The command: `{session}` is the tool's own id for the session, and `{options}` is where the arguments for
    /// its model, effort and mode go.
    pub argv: Vec<String>,
    /// The arguments that choose a model, with `{model}` filled in.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub with_model: Vec<String>,
    /// The arguments that choose an effort, with `{effort}` filled in.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub with_effort: Vec<String>,
    /// Each permission mode by the held launcher's own id for it, with the arguments that give a session in a
    /// terminal the same (none for the one it starts in by itself).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub with_mode: BTreeMap<String, Vec<String>>,
    /// The tool keeps a session's model, effort and mode with the session itself, so carrying it on says none.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub session_keeps: bool,
}

/// Why a session cannot be carried on in a terminal with the settings it had.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotInTerminal {
    /// Its tool's row does not say how.
    NoCommand,
    /// It has this setting and the command has no way to give it.
    NoWay(Setting),
    /// Its permission mode is this one, which the command does not list.
    UnknownMode(String),
    /// Which permission mode it runs in is not known.
    ModeNotKnown,
}

/// One of the settings a session runs with, by airband's own list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Setting {
    Model,
    Effort,
    Mode,
}

impl InTerminal {
    /// The command for him to type, for `session` on `model` and `effort` (none for what its tool starts on) in
    /// permission mode `mode`. `mode` is `None` when the session runs in whatever its tool starts in: with modes
    /// listed and none known, it is refused, never given one.
    pub fn command(&self, session: &str, model: Option<&str>, effort: Option<&str>, mode: Option<&str>) -> Result<Vec<String>, NotInTerminal> {
        let mut options: Vec<String> = Vec::new();
        if !self.session_keeps {
            if let Some(m) = model {
                if self.with_model.is_empty() {
                    return Err(NotInTerminal::NoWay(Setting::Model));
                }
                options.extend(self.with_model.iter().map(|a| crate::template::filled(a, &[("model", m)])));
            }
            if let Some(e) = effort {
                if self.with_effort.is_empty() {
                    return Err(NotInTerminal::NoWay(Setting::Effort));
                }
                options.extend(self.with_effort.iter().map(|a| crate::template::filled(a, &[("effort", e)])));
            }
            match mode {
                Some(mode) => options.extend(self.with_mode.get(mode).ok_or_else(|| NotInTerminal::UnknownMode(mode.to_string()))?.iter().cloned()),
                None if !self.with_mode.is_empty() => return Err(NotInTerminal::ModeNotKnown),
                None => {}
            }
        }
        Ok(self.argv.iter().flat_map(|a| if a == "{options}" { options.clone() } else { vec![crate::template::filled(a, &[("session", session)])] }).collect())
    }
}

impl Launcher {
    /// The command to run: `fill` gives each word of `argv` its values, and the arguments for the model and
    /// effort, as the row writes them, go where `{options}` stands.
    pub fn command(&self, model: Option<&str>, effort: Option<&str>, mut fill: impl FnMut(&String) -> String) -> Vec<String> {
        self.command_in(model, effort, &[], &mut fill)
    }

    /// The command to run, as [`Launcher::command`], with the arguments for a permission mode (`mode`, from
    /// [`Launcher::in_mode`]) after those for the model and effort.
    pub fn command_in(&self, model: Option<&str>, effort: Option<&str>, mode: &[String], mut fill: impl FnMut(&String) -> String) -> Vec<String> {
        let mut options: Vec<String> = Vec::new();
        if let Some(m) = model {
            options.extend(self.with_model.iter().map(|a| crate::template::filled(a, &[("model", m)])));
        }
        if let Some(e) = effort {
            options.extend(self.with_effort.iter().map(|a| crate::template::filled(a, &[("effort", e)])));
        }
        options.extend(mode.iter().cloned());
        self.argv.iter().flat_map(|a| if a == "{options}" { options.clone() } else { vec![fill(a)] }).collect()
    }

    /// The arguments that keep an agent from the tools in `deny` (its tool's own names), none when there are none
    /// or its tool cannot be kept from them this way.
    pub fn deny_args(&self, deny: &[String]) -> Vec<String> {
        if deny.is_empty() {
            return Vec::new();
        }
        let list = serde_json::to_string(deny).unwrap_or_default();
        self.with_deny.iter().map(|a| crate::template::filled(a, &[("deny", &list)])).collect()
    }

    /// The arguments that carry an agent on in the permission mode `mode`, as its tool calls it. `Err` for a
    /// mode it does not list: never carried on in another.
    pub fn in_mode(&self, mode: &str) -> Result<&[String], UnknownMode> {
        self.with_mode.get(mode).map(Vec::as_slice).ok_or_else(|| UnknownMode(mode.to_string()))
    }

    /// The permission mode an agent it starts runs in when it carries none: the one it lists with no arguments,
    /// for a program it starts itself with arguments. Nothing for one that speaks the Agent Client Protocol,
    /// whose own program picks, or one that lists no such mode.
    pub fn starts_in(&self) -> Option<&str> {
        if matches!(self.held, Some(Held::Acp { .. })) {
            return None;
        }
        let mut bare = self.with_mode.iter().filter(|(_, args)| args.is_empty());
        match (bare.next(), bare.next()) {
            (Some((mode, _)), None) => Some(mode.as_str()),
            _ => None,
        }
    }

    /// Its agents say for themselves what they can be set to (they speak the Agent Client Protocol): what one
    /// last said is offered, and what he names goes to the agent as he said it.
    pub fn says_its_settings(&self) -> bool {
        matches!(self.held, Some(Held::Acp { .. }))
    }

    /// What this launcher's own row says its agents can be started on.
    pub fn offers(&self) -> Offers {
        Offers {
            models: self.models.iter().map(|(name, id)| Choice { id: id.clone(), name: name.clone() }).collect(),
            efforts: self.efforts.iter().map(|e| Choice { id: e.clone(), name: e.clone() }).collect(),
            opens_with: Default::default(),
            other: Default::default(),
        }
    }
}

/// A permission mode a launcher does not carry an agent on in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnknownMode(pub String);

/// One thing a new agent can be set to: a model, or an effort.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(test, serde(deny_unknown_fields))]
pub struct Choice {
    /// What the tool calls it, and takes.
    pub id: String,
    /// What it is called to him.
    pub name: String,
}

/// What a new agent of one launcher can be started on. For a program started with arguments it is what the
/// launcher's row lists. An agent that speaks the Agent Client Protocol lists its own when a session opens,
/// and its holder passes that on (`airband hold`), so the tower offers what the tool itself last offered.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(test, serde(deny_unknown_fields))]
pub struct Offers {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub models: Vec<Choice>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub efforts: Vec<Choice>,
    /// What a new session opens with when nothing is asked for, by kind (`model`, `effort`, or ACP category), as
    /// the agent said: the tool's own default, which he is shown as such.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub opens_with: std::collections::BTreeMap<String, String>,
    /// Other settings the agent lists by their ACP category (such as `collaboration_mode` or `speed`), with the
    /// values each can have.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub other: std::collections::BTreeMap<String, Vec<Choice>>,
}

/// How a held agent is driven: the two things a holder knows how to do. A row says which, by name (`by`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, serde(deny_unknown_fields))]
#[serde(tag = "by", rename_all = "kebab-case")]
pub enum Held {
    /// A program that reads one message a line on its standard input for as long as it runs, and reports by
    /// itself (its tool's hooks, or `airband report`). The launcher's `argv` starts it.
    Lines {
        /// Arguments that start a new session, with `{id}` the id the tower chose for the agent.
        #[serde(default)]
        fresh: Vec<String>,
        /// Arguments that carry on the session with that id.
        #[serde(default)]
        resume: Vec<String>,
        /// One line of input for one message of his, with `{text}` where his words go as a JSON string.
        line: String,
        /// One line of input that stops what it is doing, with `{id}` a new id for the request. Without one, an
        /// agent started this way cannot be stopped from a radio.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        stop: Option<String>,
        /// How its settings are changed and read while it runs, when it can be (`crate::settings`).
        #[serde(default, skip_serializing_if = "LinesSettings::is_empty")]
        settings: LinesSettings,
    },
    /// A program that speaks the Agent Client Protocol (agentclientprotocol.com) on its standard input and
    /// output. The holder speaks it back, and reports for the agent.
    Acp {
        program: Vec<String>,
        /// The mode to put a new session in, by the agent's own id for it ("read-only"), when not the one it
        /// opens in: how much it does without asking.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        mode: Option<String>,
        /// Modes the agent takes only as its program starts, never through the protocol, each by the row's id
        /// for it with the arguments its program starts with in it (Antigravity's `--dangerously-skip-permissions`).
        /// A mode named here is never asked of the agent once it runs.
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        with_mode: BTreeMap<String, Vec<String>>,
        /// The same, for modes its program takes from its environment as it starts: by the row's id, the variables
        /// set for it (OpenCode's `OPENCODE_CONFIG_CONTENT`, `{"permission":"allow"}`).
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        with_mode_env: BTreeMap<String, BTreeMap<String, String>>,
        /// Variables set to where a program is installed on the computer, when it is, by the variable with the
        /// program's name: an adapter that brings its own copy of its tool runs the one installed there instead,
        /// which keeps itself up to date (codex-acp's `CODEX_PATH`, `codex`). The new models a tool gets are
        /// offered only to its newer versions. Nothing is set where the program is not found.
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        installed: BTreeMap<String, String>,
    },
}

/// How a program driven by lines has its settings changed and read while it runs: the lines written, and
/// where in the lines it prints the answer and each value are, by the fields of its own protocol.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(test, serde(deny_unknown_fields))]
pub struct LinesSettings {
    /// For each setting by its row's id: one line of input that changes it, with `{id}` a new id for the
    /// request and `{value}` the value as a JSON string.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub set: BTreeMap<String, String>,
    /// Where it says whether it took a change.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answer: Option<LinesAnswer>,
    /// For each setting by its row's id: the lines that say its value, and where in them.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub reads: BTreeMap<String, LinesRead>,
}
impl LinesSettings {
    pub fn is_empty(&self) -> bool {
        self.set.is_empty() && self.reads.is_empty()
    }
}

/// Where a program's answer to a change is: the field holding the request's id, and the field that says how
/// it went, with the value that means it was taken.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(test, serde(deny_unknown_fields))]
pub struct LinesAnswer {
    pub id: Vec<String>,
    pub ok: Vec<String>,
    pub ok_is: String,
}

/// The lines that say a setting's value: those whose top-level fields have these values (`where`), with the
/// value at `at`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(test, serde(deny_unknown_fields))]
pub struct LinesRead {
    #[serde(rename = "where", default)]
    pub when: BTreeMap<String, String>,
    pub at: Vec<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_held_row_says_how_it_is_driven() {
        let lines: Held = serde_json::from_str(r#"{"by":"lines","line":"{\"text\":{text}}"}"#).unwrap();
        assert!(matches!(lines, Held::Lines { ref line, stop: None, .. } if line.contains("{text}")));
        assert!(serde_json::from_str::<Held>(r#"{"line":"{text}"}"#).is_err());
        let acp: Held = serde_json::from_str(r#"{"by":"acp","program":["some-tool","acp"]}"#).unwrap();
        assert_eq!(acp, Held::Acp { program: vec!["some-tool".into(), "acp".into()], mode: None, with_mode: BTreeMap::new(), with_mode_env: BTreeMap::new(), installed: BTreeMap::new() });
        assert_eq!(serde_json::to_value(&acp).unwrap()["by"], "acp");
        // a kind this build has no driver for does not read, and says so
        assert!(serde_json::from_str::<Held>(r#"{"by":"telepathy"}"#).is_err());
    }

    #[test]
    fn a_rows_models_are_offered_by_name_with_the_tools_own_id() {
        let row = Launcher { models: [("big".to_string(), "model-big".to_string())].into(), efforts: vec!["high".into()], ..Launcher::default() };
        assert_eq!(row.offers(), Offers { opens_with: Default::default(), other: Default::default(), models: vec![Choice { id: "model-big".into(), name: "big".into() }], efforts: vec![Choice { id: "high".into(), name: "high".into() }] });
    }

    #[test]
    fn an_agent_is_carried_on_in_a_mode_its_launcher_lists_and_never_another() {
        let row = Launcher { argv: vec!["tool".into(), "{options}".into()], with_mode: [("usual".to_string(), vec![]), ("free".to_string(), vec!["--mode".into(), "free".into()])].into(), ..Launcher::default() };
        let run = |mode: &str| row.in_mode(mode).map(|m| row.command_in(None, None, m, |a| a.clone()));
        assert_eq!(run("free"), Ok(vec!["tool".to_string(), "--mode".into(), "free".into()]));
        assert_eq!(run("usual"), Ok(vec!["tool".to_string()]));
        assert_eq!(run("other"), Err(UnknownMode("other".into())));
    }
}
