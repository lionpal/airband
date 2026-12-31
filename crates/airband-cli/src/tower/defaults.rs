//! His defaults for new agents (`airband_core::defaults`): kept in this computer's settings, taken from his
//! radios and from his other computers (the newest of each value winning), and used when airband itself starts a
//! new agent: one he asks for from his phone or a client (`launch`, `walk::new_team`), and one started for an
//! agent on another computer (`peers::cards`). An agent he starts in a terminal of his own is never touched, and
//! no tool's own settings file is ever written: a default reaches a new agent only as it is started.
//!
//! Which settings each tool has, and what each can be, is read the way an agent's own settings page reads them
//! (`agent_settings::declared` and `agent_settings::listed`): from the tool's row, and nowhere else.
use super::*;
use airband_core::defaults::{AgentDefaults, DefaultRow, DefaultsAsk, DefaultsHere, FolderGuess, ToolDefaults};
use airband_core::settings::{Role, RowSetting, SettingChoice};
use airband_core::tools::Choice;
use std::collections::BTreeMap;

/// Take what wins of `told` from a radio or another computer. When anything changed, his other computers are
/// told. Err, in words for him, when this computer's settings could not be written.
pub(super) fn take(app: &Arc<App>, told: AgentDefaults, from: &str) -> Result<(), String> {
    if told.is_empty() {
        return Ok(());
    }
    if !app.cfg().agent_defaults.clone().take(told.clone()) {
        return Ok(());
    }
    let changed = app.settings.change(|cfg| cfg.agent_defaults.take(told))?;
    if changed {
        // ids alone: which settings, never a value
        log(format!("defaults for new agents: taken from {from}"));
        peers::defaults::share_later(app);
    }
    Ok(())
}

/// A radio's defaults taken, and this computer's answer: what it holds, the settings of each tool it starts, and
/// where a new agent of the team asked about would work here.
pub(super) fn asked(app: &Arc<App>, ask: DefaultsAsk) -> Result<DefaultsHere, String> {
    take(app, ask.defaults.clone(), "a radio")?;
    let cfg = app.cfg();
    let usual = cfg.launcher.as_ref().and_then(|l| cfg.launchers.get(l.as_str())).map(|l| l.harness.clone()).filter(|h| !h.is_empty());
    let folder = if ask.team.is_some() || ask.project.is_some() || ask.name.is_some() { folder_for(app, &ask) } else { None };
    Ok(DefaultsHere { defaults: cfg.agent_defaults.clone(), tools: tools_here(app), folder, usual })
}

/// Where a new agent of a team would work here: the folder of its team here (by its id, else by which project it
/// is), else a new folder named for it in the projects folder. The rule a team's new agent already goes by: its
/// team's folder.
fn folder_for(app: &App, ask: &DefaultsAsk) -> Option<FolderGuess> {
    let inner = app.read();
    let team = ask.team.clone().filter(|t| inner.team_place(t).is_some()).or_else(|| ask.project.as_ref().and_then(|k| inner.team_keyed(k)));
    if let Some(place) = team.and_then(|t| inner.team_place(&t)) {
        let shown = inner.disk.0.shown(std::path::Path::new(&place.folder));
        return Some(FolderGuess { path: place.folder, shown, make: false, name: String::new() });
    }
    let name = ask.name.as_deref().map(str::trim).filter(|n| !n.is_empty())?;
    let projects = crate::projects::folder(&app.cfg());
    let shown = inner.disk.0.shown(&projects.join(name));
    Some(FolderGuess { path: projects.display().to_string(), shown, make: true, name: name.to_string() })
}

/// Each tool this computer starts agents of, with the settings its row declares and the values each can have
/// here, in the catalogue's order and then by id. A tool of several launchers has what any of them offers.
pub(super) fn tools_here(app: &App) -> Vec<ToolDefaults> {
    tools_from(app, &airband_core::catalog::current().tools)
}

/// The same, from these rows.
fn tools_from(app: &App, tools: &[airband_core::catalog::Tool]) -> Vec<ToolDefaults> {
    let cfg = app.cfg();
    let path = crate::programs::reader_path();
    // the tools with an account signed in, as last read; never read here, so asking never waits on the keychain
    let signed_in = accounts::tools_signed_in(app);
    let inner = app.read();
    let mut harnesses: Vec<&str> = cfg.launchers.values().map(|l| l.harness.as_str()).filter(|h| !h.is_empty()).collect();
    harnesses.sort_by_key(|h| (tools.iter().position(|t| t.id == *h).unwrap_or(usize::MAX), h.to_string()));
    harnesses.dedup();
    harnesses
        .into_iter()
        .map(|harness| {
            let mut rows: Vec<(RowSetting, Vec<Choice>, Option<String>)> = Vec::new();
            for (name, launcher) in cfg.launchers.iter().filter(|(_, l)| l.harness == harness) {
                let offers = held::offers(&inner, name, launcher);
                for row in agent_settings::declared_in(tools, harness, Some(launcher)) {
                    // what the tool opens with when he sets nothing, as it said
                    let opens = match row.role {
                        airband_core::settings::Role::Model => offers.opens_with.get("model").cloned(),
                        airband_core::settings::Role::Effort => offers.opens_with.get("effort").cloned(),
                        _ => row
                            .acp
                            .as_deref()
                            .and_then(|cat| offers.opens_with.get(cat))
                            .filter(|v| row.choices.is_empty() || row.choices.iter().any(|c| c.id == **v))
                            .cloned(),
                    };
                    let choices = agent_settings::listed(&row, None, offers.clone());
                    match rows.iter_mut().find(|(r, _, _)| r.id == row.id) {
                        Some((_, had, was)) => {
                            choices.into_iter().for_each(|c| if !had.iter().any(|h| h.id == c.id) { had.push(c) });
                            *was = was.take().or(opens);
                        }
                        None => rows.push((row, choices, opens)),
                    }
                }
            }
            rows.sort_by_key(|(r, _, _)| r.role);
            let settings = rows.into_iter().map(|(row, choices, opens_with)| DefaultRow { choices: choices.into_iter().map(|c| SettingChoice { widest: row.widest.contains(&c.id), id: c.id, name: c.name }).collect(), id: row.id, role: row.role, name: row.name, opens_with }).collect();
            let name = tools.iter().find(|t| t.id == harness).map_or_else(|| harness.to_string(), |t| t.name.clone());
            let found = crate::programs::tool_found(&cfg, harness, &path) || crate::adapters::any_saved_login(harness) || signed_in.iter().any(|h| h == harness);
            ToolDefaults { harness: harness.to_string(), name, settings, found }
        })
        .collect()
}

/// What a new agent is started with, setting by setting: his defaults for its tool, with what he chose for this
/// one agent (`chosen`: a value, or nothing to pass nothing) in their place. A setting with neither passes
/// nothing.
pub(super) fn for_new(cfg: &config::Config, harness: &str, chosen: &BTreeMap<String, Option<String>>) -> With {
    let mut with = With::default();
    for (setting, value) in cfg.agent_defaults.of(harness) {
        with.0.insert(setting, (value, Source::Default));
    }
    for (setting, value) in chosen {
        match value {
            Some(v) => with.0.insert(setting.clone(), (v.clone(), Source::Chosen)),
            None => with.0.remove(setting),
        };
    }
    with
}

/// Where a value for a new agent came from: a default that can no longer be used is left out and logged, while
/// a value he chose for this one agent that cannot be used stops it starting, and he is told why.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Source {
    Default,
    Chosen,
}

/// The values a new agent is started with, by setting id: each, and where it came from.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct With(pub(super) BTreeMap<String, (String, Source)>);

/// The values a new agent is started with, sorted by how each reaches it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Applied {
    pub(super) model: Option<String>,
    pub(super) effort: Option<String>,
    /// A permission mode, by its id in the launcher's `with_mode`, or the protocol's word for an agent that
    /// speaks the Agent Client Protocol.
    pub(super) mode: Option<String>,
    /// The rest, by the id its holder knows each by, set once it is there and before its task.
    pub(super) set: Vec<(String, String)>,
}

impl With {
    /// The value for the setting of this role, by the tool's row, and where it came from.
    pub(super) fn of_role(&self, rows: &[RowSetting], role: Role) -> Option<&(String, Source)> {
        rows.iter().filter(|r| r.role == role).find_map(|r| self.0.get(&r.id))
    }

    /// How each value reaches a new agent of this launcher, by its row's role: the model and the effort as its
    /// launcher passes them (checked by `launch` against what it offers), the permission mode as its launcher
    /// starts it in one, and every other one set through its holder once it is there. A value the launcher has
    /// no way to pass is left out when it is a default, and refused in words when he chose it for this agent.
    pub(super) fn applied(&self, rows: &[RowSetting], launcher: &config::Launcher) -> Result<Applied, String> {
        let mut applied = Applied::default();
        for row in rows {
            let Some((value, source)) = self.0.get(&row.id) else { continue };
            let refuse = |why: String| match source {
                Source::Chosen => Err(why),
                Source::Default => {
                    log(format!("defaults for new agents: {} left out ({why})", row.id));
                    Ok(())
                }
            };
            match row.role {
                Role::Model => applied.model = Some(value.clone()),
                Role::Effort => applied.effort = Some(value.clone()),
                Role::Access if launcher.says_its_settings() || launcher.in_mode(value).is_ok() => applied.mode = Some(value.clone()),
                Role::Access => refuse(format!("Agents started this way cannot be started in {}.", choice_name(row, value)))?,
                _ if launcher.held.is_some() && agent_settings::tool_takes(row, Some(launcher)) => applied.set.push((agent_settings::holder_key(row, Some(launcher)).to_string(), value.clone())),
                _ => refuse(format!("Agents started this way cannot be started with {} set.", row.name))?,
            }
        }
        Ok(applied)
    }
}

/// What a new agent started by this launcher (`name` in his settings) is started with: his defaults for its tool
/// with what he chose for this one in their place, each as the launcher passes it. A model or an effort is one
/// the launcher offers (an agent that lists its own is asked for it as it is); a default it no longer offers is
/// left out, and one he chose is refused in words.
pub(super) fn for_launcher(app: &App, name: &str, launcher: &config::Launcher, chosen: &BTreeMap<String, Option<String>>) -> Result<held::New, String> {
    let rows = agent_settings::declared(&launcher.harness, Some(launcher));
    let with = for_new(&app.cfg(), &launcher.harness, chosen);
    let applied = with.applied(&rows, launcher)?;
    let menu = held::offers(&app.read(), name, launcher);
    let offered = |role: Role, value: Option<String>, choices: &[Choice]| -> Result<Option<String>, String> {
        let Some(value) = value else { return Ok(None) };
        if launcher.says_its_settings() || choices.iter().any(|c| c.id == value) {
            return Ok(Some(value));
        }
        match with.of_role(&rows, role).map(|(_, source)| *source) {
            Some(Source::Chosen) => Err(format!("Agents started this way cannot be started with {value}.")),
            _ => {
                log(format!("defaults for new agents: a {role:?} its launcher does not offer left out"));
                Ok(None)
            }
        }
    };
    Ok(held::New { model: offered(Role::Model, applied.model, &menu.models)?, effort: offered(Role::Effort, applied.effort, &menu.efforts)?, mode: applied.mode, set: applied.set, deny: Vec::new() })
}

/// What a value is called in its row, or the value itself.
fn choice_name(row: &RowSetting, value: &str) -> String {
    row.choices.iter().find(|c| c.id == value).map_or_else(|| value.to_string(), |c| c.name.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every tool's permissions can be set as a default for its new chats, up to the widest (bypass, full access,
    /// skip permissions): its row lists them, as a tool that says its own settings says them only once a chat of
    /// it runs, and some never do.
    #[test]
    fn every_tools_permissions_can_be_set_as_a_default_up_to_the_widest() {
        for tool in &airband_core::catalog::current().tools {
            for row in tool.settings.iter().filter(|r| r.role == Role::Access) {
                assert!(!row.choices.is_empty(), "{}: its {} lists no choices", tool.id, row.id);
                assert!(!row.widest.is_empty() && row.widest.iter().all(|w| row.choices.iter().any(|c| &c.id == w)), "{}: its widest is not among its choices", tool.id);
            }
        }
    }
    use airband_core::defaults::{DefaultValue, Stamp};

    fn cfg() -> config::Config {
        serde_json::from_value(serde_json::json!({ "token": "t" })).unwrap()
    }

    fn row(id: &str, role: Role) -> RowSetting {
        RowSetting { id: id.into(), role, name: id.into(), acp: None, choices: Vec::new(), widest: Vec::new(), not_live: Vec::new(), usual: None }
    }

    fn defaults(harness: &str, values: &[(&str, Option<&str>)]) -> AgentDefaults {
        AgentDefaults { tools: BTreeMap::from([(harness.to_string(), values.iter().map(|(s, v)| (s.to_string(), DefaultValue { value: v.map(String::from), stamp: Stamp { at: 1, by: "phone".into() } })).collect())]) }
    }

    fn launcher(held: bool) -> config::Launcher {
        let settings = airband_core::tools::LinesSettings { set: [("speed".to_string(), "{value}".to_string())].into(), ..Default::default() };
        config::Launcher {
            harness: "some-tool".into(),
            argv: vec!["tool".into(), "{options}".into()],
            with_model: vec!["--model".into(), "{model}".into()],
            with_mode: [("ask".to_string(), Vec::new()), ("all".to_string(), vec!["--all".into()])].into(),
            held: held.then(|| config::Held::Lines { fresh: Vec::new(), resume: Vec::new(), line: "{text}".into(), stop: None, settings }),
            ..Default::default()
        }
    }

    #[test]
    fn his_defaults_apply_and_one_he_chose_for_this_agent_wins_and_unset_passes_nothing() {
        let cfg = config::Config { agent_defaults: defaults("some-tool", &[("model", Some("big")), ("mode", Some("all")), ("effort", None)]), ..cfg() };
        let rows = [row("model", Role::Model), row("effort", Role::Effort), row("mode", Role::Access), row("speed", Role::Speed)];
        let applied = for_new(&cfg, "some-tool", &BTreeMap::new()).applied(&rows, &launcher(true)).unwrap();
        assert_eq!(applied, Applied { model: Some("big".into()), effort: None, mode: Some("all".into()), set: Vec::new() });
        // what he chose for this one agent wins, and nothing chosen for one clears its default
        let chosen = BTreeMap::from([("model".to_string(), Some("small".to_string())), ("mode".to_string(), None), ("speed".to_string(), Some("fast".to_string()))]);
        let applied = for_new(&cfg, "some-tool", &chosen).applied(&rows, &launcher(true)).unwrap();
        assert_eq!(applied, Applied { model: Some("small".into()), effort: None, mode: None, set: vec![("speed".into(), "fast".into())] });
        // another tool's defaults are not this one's
        assert_eq!(for_new(&cfg, "other-tool", &BTreeMap::new()), With::default());
    }

    #[test]
    fn a_default_that_cannot_be_passed_is_left_out_and_one_he_chose_is_refused() {
        let cfg = config::Config { agent_defaults: defaults("some-tool", &[("mode", Some("plan")), ("speed", Some("fast"))]), ..cfg() };
        let rows = [row("mode", Role::Access), row("speed", Role::Speed)];
        // a launcher with no such mode, that holds nothing it could set the speed through
        assert_eq!(for_new(&cfg, "some-tool", &BTreeMap::new()).applied(&rows, &launcher(false)), Ok(Applied::default()));
        let chosen = BTreeMap::from([("mode".to_string(), Some("plan".to_string()))]);
        assert!(for_new(&cfg, "some-tool", &chosen).applied(&rows, &launcher(false)).is_err());
    }

    #[test]
    fn unset_passes_nothing_to_the_tools_argv() {
        let l = launcher(false);
        let applied = for_new(&cfg(), "some-tool", &BTreeMap::new()).applied(&[row("model", Role::Model), row("mode", Role::Access)], &l).unwrap();
        let mode = applied.mode.as_deref().map(|m| l.in_mode(m).unwrap()).unwrap_or_default();
        assert_eq!(l.command_in(applied.model.as_deref(), applied.effort.as_deref(), mode, |a| a.clone()), ["tool"]);
        // and set, it does
        let cfg = config::Config { agent_defaults: defaults("some-tool", &[("model", Some("big")), ("mode", Some("all"))]), ..cfg() };
        let applied = for_new(&cfg, "some-tool", &BTreeMap::new()).applied(&[row("model", Role::Model), row("mode", Role::Access)], &l).unwrap();
        let mode = l.in_mode(applied.mode.as_deref().unwrap()).unwrap();
        assert_eq!(l.command_in(applied.model.as_deref(), None, mode, |a| a.clone()), ["tool", "--model", "big", "--all"]);
    }

    /// A tool airband knows how to start is offered as found only once what starts it is on this computer.
    #[cfg(unix)]
    #[test]
    fn a_tool_is_found_once_its_program_is_here() {
        let app = crate::tower::http::tests::app_with("defaults-found", serde_json::json!({ "launchers": { "l": { "harness": "codex", "argv": ["here-tool"] } } }));
        let bin = std::env::temp_dir().join(format!("airband-defaults-found-{}-{}", std::process::id(), config::random_hex(4)));
        airband_io::files::make_folder(&bin).unwrap();
        crate::programs::tests_path::set(std::env::join_paths([&bin]).unwrap());
        let tools = airband_core::catalog::built().tools.clone();
        let found = || tools_from(&app, &tools).into_iter().find(|t| t.harness == "codex").unwrap().found;
        assert!(!found(), "nothing that starts it is here");
        let p = bin.join("here-tool");
        airband_io::files::write_atomic(&p, "#!/bin/sh\n").unwrap();
        airband_io::files::set_mode(&p, 0o755).unwrap();
        assert!(found(), "its launcher's program is here");
        crate::programs::tests_path::set(std::ffi::OsString::new());
        let _ = airband_io::files::remove_folder(&bin);
    }

    #[test]
    fn a_setting_added_to_a_tools_row_is_offered_with_no_code_for_it() {
        let app = crate::tower::http::tests::app_with("defaults-rows", serde_json::json!({ "launchers": { "l": { "harness": "claude-code", "argv": ["true"], "models": { "Big": "big" } } } }));
        // the catalogue with a setting no code here knows of added to the tool's row
        let mut tools = airband_core::catalog::built().tools.clone();
        let tool = tools.iter_mut().find(|t| t.id == "claude-code").unwrap();
        tool.settings.push(RowSetting { choices: vec![Choice { id: "loud".into(), name: "Loud".into() }, Choice { id: "quiet".into(), name: "Quiet".into() }], ..row("voice", Role::Speed) });
        let row = tool.clone();
        let here = tools_from(&app, &tools);
        let tool = here.iter().find(|t| t.harness == "claude-code").unwrap();
        assert_eq!(tool.settings.iter().map(|s| s.id.as_str()).collect::<std::collections::BTreeSet<_>>(), row.settings.iter().map(|s| s.id.as_str()).collect());
        let voice = tool.settings.iter().find(|s| s.id == "voice").unwrap();
        assert_eq!(voice.choices.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["Loud", "Quiet"]);
        let model = tool.settings.iter().find(|s| s.role == Role::Model).unwrap();
        assert!(model.choices.iter().any(|c| c.id == "big"), "a model its launcher offers");
        let access = tool.settings.iter().find(|s| s.role == Role::Access).unwrap();
        assert!(access.choices.iter().any(|c| c.widest), "the widest is marked from the row");
    }

    /// A tool that lists its own settings, asked with none of its agents running: a new agent is offered its
    /// models and efforts, and what it opens with when he sets nothing is said as its own default, never as his.
    #[test]
    fn a_tool_that_lists_its_own_settings_offers_them_and_its_own_default_once_asked() {
        let app = crate::tower::http::tests::app_with("defaults-asked", serde_json::json!({ "launchers": { "c": { "harness": "codex", "held": { "by": "acp", "program": ["acp"] } } } }));
        let tools = airband_core::catalog::built().tools.clone();
        let of = |role: Role| tools_from(&app, &tools).into_iter().find(|t| t.harness == "codex").unwrap().settings.into_iter().find(|s| s.role == role).unwrap();
        assert!(of(Role::Model).choices.is_empty(), "nothing yet: it has not been asked");
        let choice = |id: &str| Choice { id: id.into(), name: id.to_uppercase() };
        let offers = airband_core::tools::Offers {
            models: vec![choice("sol"), choice("astra")],
            efforts: vec![choice("low"), choice("high"), choice("persistent")],
            opens_with: [
                ("model".to_string(), "sol".to_string()),
                ("effort".to_string(), "low".to_string()),
                ("collaboration_mode".to_string(), "default".to_string()),
                ("speed".to_string(), "off".to_string()),
            ]
            .into(),
            other: [
                ("collaboration_mode".to_string(), vec![choice("default"), choice("plan")]),
                ("speed".to_string(), vec![choice("off"), choice("fast")]),
            ]
            .into(),
        };
        held::learn_menu(&app, "c", offers);
        let (model, effort, plan, speed) = (of(Role::Model), of(Role::Effort), of(Role::Plan), of(Role::Speed));
        assert_eq!(model.choices.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), ["sol", "astra"]);
        assert_eq!(effort.choices.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), ["low", "high", "persistent"]);
        assert_eq!(plan.choices.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), ["default", "plan"]);
        assert_eq!(speed.choices.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), ["off", "fast"]);
        assert_eq!(
            (model.opens_with.as_deref(), effort.opens_with.as_deref(), plan.opens_with.as_deref(), speed.opens_with.as_deref()),
            (Some("sol"), Some("low"), Some("default"), Some("off"))
        );
        assert!(app.cfg().agent_defaults.of("codex").is_empty(), "the tool's own default is not made his");
        // then a chat opens on another model and names only it (plus an extra speed tier): every list keeps
        // what it knew, adds new choices, and the tool's own default stays what it said when asked
        let one = airband_core::tools::Offers {
            models: vec![choice("astra"), choice("nova")],
            efforts: Vec::new(),
            opens_with: [("model".to_string(), "astra".to_string()), ("speed".to_string(), "fast".to_string())].into(),
            other: [("speed".to_string(), vec![choice("off"), choice("fast"), choice("ultrafast")])].into(),
        };
        held::learn_from_chat(&app, "c", one);
        let model = of(Role::Model);
        assert_eq!(model.choices.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), ["sol", "astra", "nova"], "a model it named is added; none is let go");
        assert_eq!(model.opens_with.as_deref(), Some("sol"), "what a chat is on is not the tool's default");
        assert_eq!(of(Role::Effort).choices.len(), 3);
        assert_eq!(of(Role::Speed).choices.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), ["off", "fast", "ultrafast"]);
        assert_eq!(of(Role::Speed).opens_with.as_deref(), Some("off"));
    }
}
