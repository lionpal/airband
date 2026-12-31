//! An agent's own settings, as his phone shows and changes them (`GET`/`PUT settings`): which it has is its
//! tool's row's to say (`airband_core::settings`), what each is now is read from the tool (a held agent's
//! holder says what its program last said; one in a terminal of his is read by its adapter), and a change goes
//! to a held agent's program through its holder. Nothing here changes a setting by itself: [`set`] is reached
//! only from the `PUT` route. Nothing of his words is logged: setting ids and the tool's ids for values only.
use super::*;
use airband_core::settings::{AgentSettings, CannotChange, Changes, RowSetting, SetSetting, Setting, SettingChoice, needs_confirm};
use edges::holder::SetAnswer;

/// Why a change was not made: what he is told, or a request that was wrong.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Refused {
    Told(String),
    BadAsk(String),
}

/// What is known of one agent for its settings, read under the lock.
struct Of {
    harness: String,
    held: bool,
    sleeping: bool,
    takes_over: bool,
    launcher_name: Option<String>,
    launcher: Option<config::Launcher>,
    model: Option<String>,
    effort: Option<String>,
    watched: Agent,
    /// For one the tower holds: what it was started or carried on with, by role (nothing passed: nothing).
    started: Vec<(airband_core::settings::Role, Option<String>)>,
    /// Extra settings saved on `Kept` (such as Plan or Speed), keyed by the holder's setting id.
    extra: BTreeMap<String, String>,
}

/// The settings its row declares: its tool's row, or for an agent held through the Agent Client Protocol whose
/// tool has none, the protocol's own kinds.
pub(super) fn declared(harness: &str, launcher: Option<&config::Launcher>) -> Vec<RowSetting> {
    declared_in(&airband_core::catalog::current().tools, harness, launcher)
}

/// The same, from these rows.
pub(super) fn declared_in(tools: &[airband_core::catalog::Tool], harness: &str, launcher: Option<&config::Launcher>) -> Vec<RowSetting> {
    let row = tools.iter().find(|t| t.id == harness).map(|t| t.settings.clone()).unwrap_or_default();
    if row.is_empty() && launcher.is_some_and(|l| l.says_its_settings()) { airband_core::settings::acp_without_a_row() } else { row }
}

/// The id its holder knows a setting by: the protocol's kind, for an agent that speaks the Agent Client
/// Protocol; the row's id, for one driven by lines.
pub(super) fn holder_key<'a>(row: &'a RowSetting, launcher: Option<&config::Launcher>) -> &'a str {
    match (launcher.is_some_and(|l| l.says_its_settings()), &row.acp) {
        (true, Some(category)) => category,
        _ => &row.id,
    }
}

/// Whether a held agent's tool takes a change of this setting while it runs.
pub(super) fn tool_takes(row: &RowSetting, launcher: Option<&config::Launcher>) -> bool {
    match launcher.and_then(|l| l.held.as_ref()) {
        Some(config::Held::Acp { .. }) => true,
        Some(config::Held::Lines { settings, .. }) => settings.set.contains_key(&row.id),
        None => false,
    }
}

/// The values a setting can have, as he is offered them: the row's own, else what its tool listed (`said`), else
/// for a model or an effort what its launcher offers. One rule, for an agent's own settings and for the defaults
/// of new ones (`defaults`).
pub(super) fn listed(row: &RowSetting, said: Option<&[airband_core::tools::Choice]>, offers: airband_core::tools::Offers) -> Vec<airband_core::tools::Choice> {
    use airband_core::settings::Role;
    if !row.choices.is_empty() {
        row.choices.clone()
    } else if let Some(said) = said.filter(|s| !s.is_empty()) {
        said.to_vec()
    } else {
        match row.role {
            Role::Model => offers.models,
            Role::Effort => offers.efforts,
            _ => row.acp.as_deref().and_then(|cat| offers.other.get(cat).cloned()).unwrap_or_default(),
        }
    }
}

/// The settings as he is shown them, from what is declared and what was read. `held`: what its holder says,
/// when its computer runs it (`None` from a holder too old to say). `watched`: the values read of one in a
/// terminal, by role.
fn shown(of: &Of, rows: &[RowSetting], held: Option<&[crate::hold::HeldSetting]>, watched: &[(airband_core::settings::Role, Option<String>)]) -> Vec<Setting> {
    let launcher = of.launcher.as_ref();
    let names = airband_core::catalog::current().tools.iter().find(|t| t.id == of.harness).map(|t| t.model_names.clone()).unwrap_or_default();
    let mut all: Vec<Setting> = rows
        .iter()
        .filter_map(|row| {
            let said = held.and_then(|h| h.iter().find(|s| s.id == holder_key(row, launcher)));
            // a tool that lists its settings and does not list this one does not have it now; one whose values the
            // row lists itself it has however it runs (a mode it takes only as it starts, as it was started)
            if of.held && held.is_some() && launcher.is_some_and(|l| l.says_its_settings()) && said.is_none() && row.choices.is_empty() {
                return None;
            }
            let offers = launcher.map(|l| l.offers()).unwrap_or_default();
            let listed = listed(row, said.map(|s| s.choices.as_slice()), offers);
            // one the tower holds: what its program last said, else what it was started with, else what its tool
            // always starts with; with none of these, the tool decided, and he is told so, never "not known"
            let key = holder_key(row, launcher);
            let started = || of.started.iter().find(|(r, _)| *r == row.role).and_then(|(_, v)| v.clone()).or_else(|| of.extra.get(key).cloned());
            // started in a value its tool takes only as it starts (Antigravity's skip permissions): that is how it
            // runs, whatever its program says now, which knows nothing of it
            let start_only = started().filter(|v| row.not_live.contains(v));
            let now = if of.held { start_only.or_else(|| said.and_then(|s| s.now.clone())).or_else(started).or_else(|| row.usual.clone()) } else { watched.iter().find(|(r, _)| *r == row.role).and_then(|(_, v)| v.clone()) };
            let shown = now.as_ref().map(|n| listed.iter().find(|c| c.id == *n).map(|c| c.name.clone()).or_else(|| names.get(n).cloned()).unwrap_or_else(|| n.clone()));
            let shown = shown.or_else(|| of.held.then(|| airband_core::settings::TOOLS_OWN.to_string()));
            let choices = listed.into_iter().map(|c| SettingChoice { widest: row.widest.contains(&c.id), id: c.id, name: c.name }).collect();
            Some(Setting { id: row.id.clone(), role: row.role, name: row.name.clone(), now, shown, choices, changes: airband_core::settings::changes(of.held, held.is_some(), tool_takes(row, launcher), of.takes_over) })
        })
        .collect();
    all.sort_by_key(|s| s.role);
    all
}

/// What is known of an agent, under the lock.
fn of_agent(app: &Arc<App>, agent: &str) -> Result<Of, String> {
    let cfg = app.cfg();
    let inner = app.read();
    let s = inner.find(agent).ok_or_else(|| Say::NotRunning.said())?;
    let held = s.agent.deliver == Some(Deliver::Held);
    let kept = if held { Some(inner.kept_held(agent).ok_or_else(|| Say::NoLongerHeld.said())?) } else { None };
    let sleeping = kept.as_ref().is_some_and(|k| k.sleeping);
    let launcher_name = kept.as_ref().map(|k| k.launcher.clone());
    let launcher = match &kept {
        Some(k) => cfg.launchers.get(&k.launcher).cloned(),
        None => None,
    };
    let takes_over = held::can_take_over(&inner, s, &held::Holding::of(&cfg).carried);
    use airband_core::settings::Role;
    let extra = kept.as_ref().map(|k| k.extra.clone()).unwrap_or_default();
    let started = kept.map(|k| vec![(Role::Model, k.model), (Role::Effort, k.effort), (Role::Access, k.mode)]).unwrap_or_default();
    Ok(Of { harness: s.agent.harness.clone(), held, sleeping, takes_over, launcher_name, launcher, model: s.model.clone(), effort: s.effort.clone(), watched: s.agent.clone(), started, extra })
}

/// Owned by the tower, independent of the tool's own permissions and defaults.
const INTERRUPT: &str = "airband.send_now";

fn interrupt_setting(enabled: bool) -> Setting {
    let choices = [("off", "Off"), ("on", "On")].map(|(id, name)| SettingChoice { id: id.into(), name: name.into(), widest: false });
    let current = &choices[usize::from(enabled)];
    Setting {
        id: INTERRUPT.into(), name: "Can interrupt other agents".into(),
        role: airband_core::settings::Role::Access, changes: Changes::Live,
        now: Some(current.id.clone()), shown: Some(current.name.clone()), choices: choices.into(),
    }
}

/// A request to check the connection, never a setting passed to the tool.
const RECHECK: &str = "airband.recheck";

fn connection(agent: &str) -> AgentSettings {
    let setting = Setting {
        id: RECHECK.into(), name: "Connection".into(), role: airband_core::settings::Role::Access,
        changes: Changes::Live, now: None, shown: Some("Unverified".into()),
        choices: vec![SettingChoice { id: "check".into(), name: "Check again".into(), widest: false }],
    };
    AgentSettings { agent: agent.into(), settings: vec![setting], restarts: false, history: false }
}

/// An agent's settings now. Reads only: it changes nothing.
pub(super) async fn of(app: &Arc<App>, agent: &str) -> Result<AgentSettings, String> {
    if held::offers_recheck(app, agent) { return Ok(connection(agent)); }
    let of = of_agent(app, agent)?;
    let rows = declared(&of.harness, of.launcher.as_ref());
    let held = if of.held {
        match edges::holder::settings(agent).await {
            Ok(list) => Some(list),
            Err(edges::holder::Unanswered::OtherVersion(_)) => None,
            Err(edges::holder::Unanswered::NotThere(_)) if of.sleeping => Some(sleeping_settings(&app.read(), &rows, &of)),
            Err(why) => {
                log(format!("setting: {} could not be read ({why})", short_id(agent)));
                return Err("Its settings could not be read just now.".into());
            }
        }
    } else {
        None
    };
    // one in a terminal of his: what its tool's own records say it runs with (the reader a take-over carries it
    // on by); a model or effort they do not say is what it last reported, and a mode they do not say is not known
    let watched = if of.held {
        Vec::new()
    } else {
        let agent = of.watched.clone();
        let ran = tokio::task::spawn_blocking(move || crate::adapters::ran(&agent)).await.unwrap_or_default();
        let is = |said: crate::adapters::Said| match said {
            crate::adapters::Said::Is(v) => Some(v),
            _ => None,
        };
        use airband_core::settings::Role;
        vec![(Role::Model, is(ran.model).or(of.model.clone())), (Role::Effort, is(ran.effort).or(of.effort.clone())), (Role::Access, is(ran.mode))]
    };
    let mut settings = shown(&of, &rows, held.as_deref(), &watched);
    if let Some((access, session)) = crate::adapters::terminal_access(&of.watched) {
        let session = session.to_owned();
        if let Some(native) = tokio::task::spawn_blocking(move || (access.read)(&session)).await.unwrap_or_default()
            && let Some(setting) = settings.iter_mut().find(|s| s.role == native.role) {
            *setting = native;
        }
    }
    settings.push(interrupt_setting(app.read().find(agent).is_some_and(|s| s.can_interrupt)));
    Ok(AgentSettings { restarts: held::restartable(&app.read(), &app.cfg(), agent).is_some(), history: of.held, agent: agent.into(), settings })
}

/// Whether he may make this change, by the same rules the phone keeps: a setting it has, a value it lists, a
/// change its tool takes now, and his yes to the widest access. The id its holder knows the setting by.
/// A value its tool takes only at the start is said as that before anything about how this one changes: that is
/// what stands in his way however it runs (Bypass, for Claude Code), and neither taking it over nor an update
/// would get it there.
fn checked<'a>(now: &'a AgentSettings, rows: &'a [RowSetting], ask: &SetSetting) -> Result<&'a Setting, Refused> {
    let setting = now.settings.iter().find(|s| s.id == ask.setting).ok_or_else(|| Refused::BadAsk(format!("it has no setting {}", ask.setting)))?;
    let choice = setting.choices.iter().find(|c| c.id == ask.value);
    if !setting.choices.is_empty() && choice.is_none() {
        return Err(Refused::BadAsk(format!("{} is not one of its values", ask.value)));
    }
    if rows.iter().any(|r| r.id == setting.id && r.not_live.contains(&ask.value)) {
        let name = choice.map_or(ask.value.as_str(), |c| c.name.as_str());
        return Err(Refused::Told(format!("It was started without {name}. End it and start it again with {name} to use it.")));
    }
    match setting.changes {
        Changes::Live => {}
        Changes::TakeOver => return Err(Refused::Told("Take over to change it.".into())),
        Changes::Cannot { why: CannotChange::HolderTooOld } => return Err(Refused::Told("Update airband on its computer to change it.".into())),
        Changes::Cannot { why: CannotChange::ToolCannot } => return Err(Refused::Told("Its tool cannot change that while it runs.".into())),
    }
    if needs_confirm(setting, &ask.value) && !ask.confirmed {
        return Err(Refused::BadAsk("full access needs your confirmation first".into()));
    }
    Ok(setting)
}

/// Change one setting of a held agent, as he asked from his phone: the only way a setting is changed. Answers
/// with its settings as they now are.
pub(super) async fn set(app: &Arc<App>, ask: SetSetting) -> Result<AgentSettings, Refused> {
    let agent = ask.agent.to_string();
    let mut now = of(app, &agent).await.map_err(Refused::Told)?;
    if ask.setting == RECHECK {
        checked(&now, &[], &ask)?;
        held::recheck(app, &agent).await.map_err(Refused::Told)?;
        return of(app, &agent).await.map_err(Refused::Told);
    }
    if ask.setting == INTERRUPT {
        checked(&now, &[], &ask)?;
        let enabled = ask.value == "on";
        let mut inner = app.change();
        let s = inner.session(&agent).ok_or_else(|| Refused::Told(Say::NotRunning.said()))?;
        s.can_interrupt = enabled;
        s.settings_rev.next();
        inner.tell();
        if let Some(setting) = now.settings.iter_mut().find(|s| s.id == INTERRUPT) {
            *setting = interrupt_setting(enabled);
        }
        return Ok(now);
    }
    let of = of_agent(app, &agent).map_err(Refused::Told)?;
    let rows = declared(&of.harness, of.launcher.as_ref());
    // Bypass is a launch choice. An asleep chat has no process to change.
    // Save it only with his confirmation, while a wake cannot race the edit.
    if of.sleeping && of.harness == crate::adapters::tools::claude_code::HARNESS
        && of.launcher_name.as_deref() == Some("claude-held") && ask.setting == "mode" && ask.value == "bypassPermissions"
    {
        let lock = app.reviving.one_at_a_time(&agent);
        let busy = || Refused::Told("The chat changed. Check its permissions again.".into());
        let _one = lock.try_lock().map_err(|_| busy())?;
        let setting = checked(&now, &[], &ask)?;
        let row = rows.iter().find(|r| r.id == setting.id).ok_or_else(busy)?;
        if !ask.confirmed || !needs_confirm(setting, &ask.value)
            || !kept_takes(row, &ask.value, of.launcher.as_ref()) || !edges::holder::absent(&agent).await {
            return Err(busy());
        }
        {
            let mut inner = app.change();
            if !inner.kept_held(&agent).is_some_and(|k| k.sleeping && k.launcher == "claude-held")
                || !inner.find(&agent).is_some_and(|s| s.agent.harness == of.harness && s.agent.deliver == Some(Deliver::Held)
                    && s.agent.pid.is_none() && s.holder_pid.is_none() && s.waiting && s.queue.is_empty())
                || inner.restarting.contains(&agent) {
                return Err(busy());
            }
            changed(&mut inner, &agent, row, &ask.value, of.launcher.as_ref());
            inner.tell();
        }
        log(format!("setting: {} mode chosen for next launch (radio, asleep)", short_id(&agent)));
        return of_after(app, &agent).await;
    }
    let setting = checked(&now, &rows, &ask)?;
    let row = rows.iter().find(|r| r.id == setting.id).ok_or_else(|| Refused::BadAsk(format!("it has no setting {}", ask.setting)))?;
    if !of.held {
        let (access, session) = crate::adapters::terminal_access(&of.watched).filter(|_| row.role == airband_core::settings::Role::Access)
            .ok_or_else(|| Refused::Told("Its tool cannot change that while it runs.".into()))?;
        let session = session.to_owned();
        let value = ask.value.clone();
        tokio::task::spawn_blocking(move || (access.set)(&session, &value)).await.map_err(|_| Refused::Told("Could not reach its process.".into()))?.map_err(Refused::Told)?;
        let updated = of_after(app, &agent).await?;
        if !updated.settings.iter().any(|s| s.id == ask.setting && s.changes == Changes::Live && s.now.as_ref() == Some(&ask.value)) {
            return Err(Refused::Told("The tool did not confirm the new permissions.".into()));
        }
        let mut inner = app.change();
        if let Some(s) = inner.session(&agent) { s.settings_rev.next(); }
        inner.tell();
        return Ok(updated);
    }
    let key = holder_key(row, of.launcher.as_ref()).to_string();
    let was = setting.now.clone().unwrap_or_else(|| "?".into());
    if of.sleeping && edges::holder::absent(&agent).await {
        if !kept_takes(row, &ask.value, of.launcher.as_ref()) {
            return Err(Refused::Told("Send a message to wake this agent before changing that setting.".into()));
        }
        log(format!("setting: {} {} {was}\u{2192}{} (radio, asleep)", short_id(&agent), setting.id, ask.value));
        {
            let mut inner = app.change();
            changed(&mut inner, &agent, row, &ask.value, of.launcher.as_ref());
            inner.tell();
        }
        return of_after(app, &agent).await;
    }
    match edges::holder::set(&agent, &key, &ask.value).await {
        SetAnswer::Taken => {}
        SetAnswer::NotSet(why) => {
            log(format!("setting: {} {} not changed ({why:?})", short_id(&agent), setting.id));
            return Err(Refused::Told(
                match why {
                    crate::hold::NotSet::NoSuchSetting | crate::hold::NotSet::NoSuchValue => "It does not have that now.",
                    crate::hold::NotSet::ToolRefused => "Its tool would not change that.",
                    crate::hold::NotSet::NotNow => "It could not be changed just now. Try again in a moment.",
                }
                .into(),
            ));
        }
        SetAnswer::TooOld => return Err(Refused::Told("Update airband on its computer to change it.".into())),
        SetAnswer::Unanswered(why) => {
            log(format!("setting: {} {} not changed ({why})", short_id(&agent), setting.id));
            return Err(Refused::Told("Its process has gone.".into()));
        }
    }
    log(format!("setting: {} {} {was}\u{2192}{} (radio)", short_id(&agent), setting.id, ask.value));
    {
        let mut inner = app.change();
        changed(&mut inner, &agent, row, &ask.value, of.launcher.as_ref());
        inner.tell();
    }
    of_after(app, &agent).await
}

/// Its settings again, after a change.
async fn of_after(app: &Arc<App>, agent: &str) -> Result<AgentSettings, Refused> {
    of(app, agent).await.map_err(Refused::Told)
}

/// What a sleeping held agent's settings look like while its holder is closed: its saved values and the
/// launcher's known choices, so he can still read and change them before its next turn revives it.
fn sleeping_settings(inner: &state::Inner, rows: &[RowSetting], of: &Of) -> Vec<crate::hold::HeldSetting> {
    let launcher = of.launcher.as_ref();
    let offers = of.launcher_name.as_deref()
        .and_then(|name| launcher.map(|l| held::offers(inner, name, l)))
        .unwrap_or_default();
    rows.iter()
        .filter(|row| tool_takes(row, launcher))
        .filter_map(|row| {
            let key = holder_key(row, launcher);
            let now = of.started.iter().find(|(r, _)| *r == row.role).and_then(|(_, v)| v.clone())
                .or_else(|| of.extra.get(key).cloned());
            let choices = listed(row, None, offers.clone());
            if launcher.is_some_and(|l| l.says_its_settings()) && row.choices.is_empty() && choices.is_empty() && now.is_none() {
                return None;
            }
            Some(crate::hold::HeldSetting {
                id: key.to_string(),
                now,
                choices,
            })
        })
        .collect()
}

fn kept_takes(row: &RowSetting, value: &str, launcher: Option<&config::Launcher>) -> bool {
    use airband_core::settings::Role;
    match row.role {
        Role::Model | Role::Effort => true,
        Role::Access => launcher.is_some_and(|l| l.says_its_settings() || l.in_mode(value).is_ok()),
        Role::Plan | Role::Speed => tool_takes(row, launcher),
    }
}

/// A setting of a held agent changed: it is carried on with it from now on, and a radio that holds its
/// settings is told to ask again.
fn changed(inner: &mut state::Inner, agent: &str, row: &RowSetting, value: &str, launcher: Option<&config::Launcher>) {
    use airband_core::settings::Role;
    if let Some(k) = inner.held.iter_mut().find(|k| k.id == agent) {
        match row.role {
            Role::Model => k.model = Some(value.to_string()),
            Role::Effort => k.effort = Some(value.to_string()),
            // a mode its launcher can start it in again
            Role::Access if launcher.is_some_and(|l| l.says_its_settings() || l.in_mode(value).is_ok()) => k.mode = Some(value.to_string()),
            Role::Plan | Role::Speed if tool_takes(row, launcher) => {
                k.extra.insert(holder_key(row, launcher).to_string(), value.to_string());
            }
            _ => {}
        }
    }
    if let Some(s) = inner.session(agent) {
        s.settings_rev.next();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use airband_core::settings::Role;

    fn unverified_chat() -> (Arc<App>, String) {
        let launcher = airband_core::catalog::built().tools.iter().flat_map(|t| &t.launchers).find(|l| l.name == "claude-held").unwrap().clone();
        let app = crate::tower::http::tests::app_with("check-holder", serde_json::json!({"launchers": {"claude-held": launcher}}));
        let id = held::new_id();
        let mut inner = app.change();
        inner.check_in(&Agent { cwd: Some("/work/shop".into()), pid: Some(42), deliver: Some(Deliver::Held), ..crate::adapters::agent_with(&id, "claude-code") }).unwrap();
        let s = inner.session(&id).unwrap();
        s.waiting = true;
        s.queue.push(Queued { line: "one".into(), words: "pending".into() });
        drop(inner);
        assert!(!held::offers_recheck(&app, &id));
        schedules::scheduled_turn(&app, "cron", &id, &id);
        app.schedules.with(|k| {
            k.schedules.get_mut("cron").unwrap().harness = "claude-code".into();
            k.open.clear();
        });
        (app, id)
    }

    #[tokio::test]
    async fn an_unverified_scheduled_chat_offers_only_a_check_and_keeps_the_queue() {
        let (app, id) = unverified_chat();
        let now = of(&app, &id).await.unwrap();
        assert_eq!(now.settings.len(), 1);
        assert_eq!(now.settings[0].id, RECHECK);
        assert!(!now.restarts && !now.history);
        let ask = |value: &str| SetSetting { agent: id.as_str().into(), setting: RECHECK.into(), value: value.into(), confirmed: true };
        assert!(matches!(set(&app, ask("bypassPermissions")).await, Err(Refused::BadAsk(_))));
        let lock = app.reviving.one_at_a_time(&id);
        let one = lock.lock().await;
        assert!(matches!(set(&app, ask("check")).await, Err(Refused::Told(why)) if why.contains("changing")));
        drop(one);
        assert!(matches!(set(&app, ask("check")).await, Err(Refused::Told(why)) if why.contains("computer")));
        assert!(app.read().kept_held(&id).is_none());
        let mut inner = app.change();
        let s = inner.session(&id).unwrap();
        assert!(s.waiting && s.queue.len() == 1 && s.queue[0].words == "pending");
        s.interrupting = true;
        drop(inner);
        assert!(!held::offers_recheck(&app, &id));
        app.change().session(&id).unwrap().interrupting = false;
        app.schedules.with(|k| k.schedules.get_mut("cron").unwrap().agent = Some("replacement".into()));
        assert!(!held::offers_recheck(&app, &id));
    }

    #[tokio::test]
    async fn checking_a_scheduled_chat_restores_the_same_holder_without_a_turn() {
        use tokio::io::{AsyncBufReadExt, AsyncWriteExt};
        let (app, id) = unverified_chat();
        #[cfg(windows)]
        let mut tool = tokio::process::Command::new("cmd.exe").args(["/d", "/q", "/c", "set /p answer="])
            .stdin(std::process::Stdio::piped()).creation_flags(0x08000000).kill_on_drop(true).spawn().unwrap();
        #[cfg(unix)]
        let mut tool = tokio::process::Command::new("/bin/sleep").arg("30").kill_on_drop(true).spawn().unwrap();
        let child = tool.id().unwrap();
        {
            let mut inner = app.change();
            let s = inner.session(&id).unwrap();
            s.agent.pid = Some(child);
            s.native_seen = Some(now_ms());
            s.holder_pid = Some(std::process::id());
        }
        let at = edges::holder::socket(&id);
        #[cfg(unix)]
        let listener = {
            airband_io::files::private_folder(at.parent().unwrap()).unwrap();
            tokio::net::UnixListener::bind(&at).unwrap()
        };
        #[cfg(windows)]
        let (pipes, mut listener) = crate::win::Pipes::open(at.to_str().unwrap()).unwrap();
        let launch = crate::hold::ClaudeLaunch {
            id: id.clone(), cwd: "/work/shop".into(), child, mode: Some("plan".into()),
            effort: None, model: None, deny: vec!["Write".into()],
        };
        let answer = tokio::spawn(async move {
            for info in [None, Some(launch.clone()), Some(launch)] {
                #[cfg(unix)]
                let (mut conn, _) = listener.accept().await.unwrap();
                #[cfg(windows)]
                let mut conn = {
                    listener.connect().await.unwrap();
                    std::mem::replace(&mut listener, pipes.next().unwrap())
                };
                let mut line = String::new();
                tokio::io::BufReader::new(&mut conn).read_line(&mut line).await.unwrap();
                assert!(line.trim() == crate::hold::status_line() || line.trim() == crate::hold::status_line_with_settings());
                let ready = crate::hold::Line::written(crate::hold::State::Ready {
                    session: None, login: None, launch: info.map(Box::new), offers: Default::default(), settings: Vec::new(),
                });
                conn.write_all(format!("{ready}\n").as_bytes()).await.unwrap();
                #[cfg(windows)]
                tokio::time::sleep(std::time::Duration::from_millis(100)).await;
            }
        });
        let ask = || SetSetting { agent: id.as_str().into(), setting: RECHECK.into(), value: "check".into(), confirmed: true };
        assert!(set(&app, ask()).await.is_err(), "no launch information");
        assert!(app.read().kept_held(&id).is_none());
        let now = set(&app, ask()).await.unwrap();
        assert!(now.restarts);
        tokio::time::timeout(std::time::Duration::from_secs(5), answer).await.unwrap().unwrap();
        tool.kill().await.unwrap();
        #[cfg(unix)]
        std::fs::remove_file(at).unwrap();
        let inner = app.read();
        let kept = inner.kept_held(&id).unwrap();
        assert_eq!(kept.session.as_deref(), Some(id.as_str()));
        assert_eq!(kept.mode.as_deref(), Some("plan"));
        assert_eq!(kept.deny, ["Write"]);
        assert_eq!(inner.find(&id).unwrap().queue.len(), 1);
    }

    fn row(id: &str, role: Role, choices: &[&str], widest: &[&str]) -> RowSetting {
        RowSetting { id: id.into(), role, name: id.into(), acp: None, choices: choices.iter().map(|c| airband_core::tools::Choice { id: c.to_string(), name: c.to_string() }).collect(), widest: widest.iter().map(|w| w.to_string()).collect(), not_live: Vec::new(), usual: None }
    }
    fn lines_launcher(set: &[&str]) -> config::Launcher {
        let settings = airband_core::tools::LinesSettings { set: set.iter().map(|s| (s.to_string(), "{value}".to_string())).collect(), ..Default::default() };
        config::Launcher { name: "l".into(), harness: "some-tool".into(), models: [("big".to_string(), "model-big".to_string())].into(), held: Some(config::Held::Lines { fresh: Vec::new(), resume: Vec::new(), line: "{text}".into(), stop: None, settings }), ..Default::default() }
    }
    fn agent(held: bool, takes_over: bool, launcher: Option<config::Launcher>) -> Of {
        let launcher_name = launcher.as_ref().map(|l| l.name.clone());
        Of { harness: "some-tool".into(), held, sleeping: false, takes_over, launcher_name, launcher, model: Some("Big".into()), effort: None, watched: crate::adapters::agent_with("a1", "some-tool"), started: Vec::new(), extra: BTreeMap::new() }
    }
    fn held_said(id: &str, now: &str) -> crate::hold::HeldSetting {
        crate::hold::HeldSetting { id: id.into(), now: Some(now.into()), choices: Vec::new() }
    }

    #[test]
    fn a_held_agents_settings_are_what_its_program_said_with_the_rows_choices_and_its_launchers() {
        let rows = [row("mode", Role::Access, &["ask", "all"], &["all"]), row("model", Role::Model, &[], &[])];
        let got = shown(&agent(true, false, Some(lines_launcher(&["model", "mode"]))), &rows, Some(&[held_said("mode", "ask")]), &[]);
        // in the order of their roles
        assert_eq!(got.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(), ["model", "mode"]);
        let (model, mode) = (&got[0], &got[1]);
        assert_eq!((model.now.as_deref(), model.choices.iter().map(|c| c.id.as_str()).collect::<Vec<_>>()), (None, vec!["model-big"]), "a model it never said, started with none, is its tool's own; its choices are its launcher's");
        assert_eq!(model.shown.as_deref(), Some(airband_core::settings::TOOLS_OWN));
        assert_eq!((mode.now.as_deref(), mode.shown.as_deref(), mode.changes), (Some("ask"), Some("ask"), Changes::Live));
        assert_eq!(mode.choices.iter().filter(|c| c.widest).map(|c| c.id.as_str()).collect::<Vec<_>>(), ["all"]);
        // a holder too old to say: read-only, and why
        let old = shown(&agent(true, false, Some(lines_launcher(&["mode"]))), &rows, None, &[]);
        assert!(old.iter().all(|s| s.changes == Changes::Cannot { why: CannotChange::HolderTooOld }));
        // a setting its launcher has no line for cannot be changed while it runs
        let no_line = shown(&agent(true, false, Some(lines_launcher(&[]))), &rows, Some(&[]), &[]);
        assert!(no_line.iter().all(|s| s.changes == Changes::Cannot { why: CannotChange::ToolCannot }));
    }

    /// A running agent whose tool says its own settings, and never says a mode it takes only as it starts
    /// (Antigravity's skip permissions), still shows that mode, as it was started; one the row does not list
    /// the values of, and the tool does not say, it does not have.
    #[test]
    fn a_mode_taken_only_at_the_start_shows_on_a_running_agent_whose_tool_does_not_say_it() {
        let acp = config::Launcher { name: "l".into(), harness: "some-tool".into(), held: Some(config::Held::Acp { program: vec!["acp".into()], mode: None, with_mode: Default::default(), with_mode_env: Default::default(), installed: Default::default() }), ..Default::default() };
        let mut mode = row("mode", Role::Access, &["default", "skip"], &["skip"]);
        mode.not_live = vec!["default".into(), "skip".into()];
        let rows = [mode, row("agent", Role::Plan, &[], &[])];
        let of = Of { started: vec![(Role::Access, Some("skip".into()))], ..agent(true, false, Some(acp)) };
        let got = shown(&of, &rows, Some(&[]), &[]);
        assert_eq!(got.iter().map(|s| (s.id.as_str(), s.now.as_deref())).collect::<Vec<_>>(), [("mode", Some("skip"))]);
        // and when its program says a mode of its own, which knows nothing of the one it was started in
        let got = shown(&of, &rows, Some(&[held_said("mode", "default")]), &[]);
        assert_eq!(got.iter().map(|s| (s.id.as_str(), s.now.as_deref(), s.shown.as_deref())).collect::<Vec<_>>(), [("mode", Some("skip"), Some("skip"))]);
    }

    #[test]
    fn one_in_his_terminal_shows_what_was_read_and_is_changed_by_taking_it_over() {
        let rows = [row("mode", Role::Access, &["ask", "all"], &["all"]), row("model", Role::Model, &[], &[])];
        let got = shown(&agent(false, true, None), &rows, None, &[(Role::Model, Some("Big".into())), (Role::Access, None)]);
        assert!(got.iter().all(|s| s.changes == Changes::TakeOver));
        assert_eq!(got[0].shown.as_deref(), Some("Big"));
        assert_eq!((got[1].now.as_deref(), got[1].shown.as_deref()), (None, None), "a mode not read is not known, never guessed");
        assert!(shown(&agent(false, false, None), &rows, None, &[]).iter().all(|s| s.changes == Changes::Cannot { why: CannotChange::ToolCannot }));
    }

    #[test]
    fn one_airband_started_shows_what_it_was_started_with_or_its_tools_own_and_never_not_known() {
        let mut rows = vec![row("model", Role::Model, &[], &[]), row("effort", Role::Effort, &["low", "high"], &[]), row("mode", Role::Access, &["ask", "all"], &["all"])];
        rows[2].usual = Some("ask".into());
        // started with his defaults, before its program has said anything
        let with = Of { started: vec![(Role::Model, Some("model-big".into())), (Role::Effort, Some("high".into())), (Role::Access, Some("all".into()))], ..agent(true, false, Some(lines_launcher(&["model", "effort", "mode"]))) };
        let got = shown(&with, &rows, Some(&[]), &[]);
        assert_eq!(got.iter().map(|s| s.shown.as_deref()).collect::<Vec<_>>(), [Some("big"), Some("high"), Some("all")]);
        // started with nothing set: the tool's own, by the name its row gives it, else said to be the tool's
        let none = Of { started: vec![(Role::Model, None), (Role::Effort, None), (Role::Access, None)], ..with };
        let got = shown(&none, &rows, Some(&[]), &[]);
        assert_eq!(got.iter().map(|s| s.shown.as_deref()).collect::<Vec<_>>(), [Some(airband_core::settings::TOOLS_OWN), Some(airband_core::settings::TOOLS_OWN), Some("ask")]);
        assert_eq!(got[2].now.as_deref(), Some("ask"));
        // what its program says wins over what it was started with
        let got = shown(&none, &rows, Some(&[held_said("mode", "all")]), &[]);
        assert_eq!(got[2].shown.as_deref(), Some("all"));
        // one in his terminal whose values were never read stays not known
        let got = shown(&agent(false, true, None), &rows, None, &[]);
        assert!(got.iter().all(|s| s.now.is_none() && s.shown.is_none()));
    }

    #[test]
    fn the_widest_access_is_refused_without_his_yes_and_a_value_it_lists_is_taken_with_it() {
        let rows = vec![row("mode", Role::Access, &["ask", "all"], &["all"])];
        let now = AgentSettings { restarts: false, history: false, agent: "a1".into(), settings: shown(&agent(true, false, Some(lines_launcher(&["mode"]))), &rows, Some(&[held_said("mode", "ask")]), &[]) };
        let ask = |value: &str, confirmed: bool| SetSetting { agent: "a1".into(), setting: "mode".into(), value: value.into(), confirmed };
        assert!(matches!(checked(&now, &rows, &ask("all", false)), Err(Refused::BadAsk(_))));
        assert_eq!(checked(&now, &rows, &ask("all", true)).map(|s| s.id.as_str()), Ok("mode"));
        assert_eq!(checked(&now, &rows, &ask("ask", false)).map(|s| s.id.as_str()), Ok("mode"));
        assert!(matches!(checked(&now, &rows, &ask("other", true)), Err(Refused::BadAsk(_))));
        assert!(matches!(checked(&now, &rows, &SetSetting { setting: "colour".into(), ..ask("ask", false) }), Err(Refused::BadAsk(_))));
        // a value its tool takes only at the start is refused in words, even with his yes
        let mut not_live = rows.clone();
        not_live[0].not_live = vec!["all".into()];
        assert!(matches!(checked(&now, &not_live, &ask("all", true)), Err(Refused::Told(t)) if t.contains("End it")));
        // and so it is for one whose setting does not change while it runs, and one in his terminal: neither an
        // update nor taking it over gets it there
        for changes in [shown(&agent(true, false, Some(lines_launcher(&[]))), &rows, Some(&[]), &[]), shown(&agent(true, false, Some(lines_launcher(&["mode"]))), &rows, None, &[]), shown(&agent(false, true, None), &rows, None, &[])] {
            let now = AgentSettings { restarts: false, history: false, agent: "a1".into(), settings: changes };
            assert!(matches!(checked(&now, &not_live, &ask("all", false)), Err(Refused::Told(t)) if t.contains("End it")), "{:?}", now.settings[0].changes);
        }
        // one in his terminal: take it over first
        let watched = AgentSettings { restarts: false, history: false, agent: "a1".into(), settings: shown(&agent(false, true, None), &rows, None, &[]) };
        assert_eq!(checked(&watched, &rows, &ask("ask", false)), Err(Refused::Told("Take over to change it.".into())));
    }

    #[test]
    fn a_change_is_kept_for_carrying_it_on_and_counted_on_the_roster() {
        let mut inner = state::Inner::default();
        let a = airband_core::agent::Agent { cwd: Some("/w/shop".into()), deliver: Some(Deliver::Held), ..crate::adapters::agent_with("a1", "some-tool") };
        inner.check_in(&a).expect("taken in");
        inner.held = vec![held::Kept { id: "a1".into(), cwd: "/w/shop".into(), launcher: "l".into(), ..held::Kept::default() }];
        let launcher = config::Launcher { with_mode: [("plan".to_string(), vec!["--plan".to_string()])].into(), ..lines_launcher(&["mode"]) };
        let count = |inner: &state::Inner| inner.roster_entries(&held::Holding::default())[0].settings;
        assert_eq!(count(&inner), 0);
        let model_row = row("model", Role::Model, &[], &[]);
        let mode_row = row("mode", Role::Access, &["plan", "free"], &[]);
        changed(&mut inner, "a1", &model_row, "model-big", Some(&launcher));
        changed(&mut inner, "a1", &mode_row, "plan", Some(&launcher));
        changed(&mut inner, "a1", &mode_row, "free", Some(&launcher));
        assert_eq!(count(&inner), 3);
        let k = &inner.held[0];
        assert_eq!((k.model.as_deref(), k.mode.as_deref()), (Some("model-big"), Some("plan")), "a mode its launcher cannot start it in is not kept to carry it on");

        // ACP tool (Codex): permissions, Plan, and Speed are all kept across sleep/restart and shown while sleeping
        let acp = config::Launcher { name: "codex".into(), harness: "codex".into(), held: Some(config::Held::Acp { program: vec!["acp".into()], mode: None, with_mode: Default::default(), with_mode_env: Default::default(), installed: Default::default() }), ..Default::default() };
        let plan_row = RowSetting { acp: Some("collaboration_mode".into()), ..row("plan", Role::Plan, &[], &[]) };
        let speed_row = RowSetting { acp: Some("speed".into()), ..row("fast", Role::Speed, &[], &[]) };
        let access_row = RowSetting { acp: Some("mode".into()), ..row("mode", Role::Access, &["agent", "agent-full-access"], &["agent-full-access"]) };
        assert!(kept_takes(&plan_row, "plan", Some(&acp)));
        assert!(kept_takes(&speed_row, "fast", Some(&acp)));
        assert!(kept_takes(&access_row, "agent-full-access", Some(&acp)));
        changed(&mut inner, "a1", &plan_row, "plan", Some(&acp));
        changed(&mut inner, "a1", &speed_row, "fast", Some(&acp));
        changed(&mut inner, "a1", &access_row, "agent-full-access", Some(&acp));
        let k = &inner.held[0];
        assert_eq!(k.mode.as_deref(), Some("agent-full-access"));
        assert_eq!(k.extra.get("collaboration_mode").map(String::as_str), Some("plan"));
        assert_eq!(k.extra.get("speed").map(String::as_str), Some("fast"));

        let choice = |id: &str, name: &str| airband_core::tools::Choice { id: id.into(), name: name.into() };
        inner.menus.insert(
            "codex".into(),
            airband_core::tools::Offers {
                other: [
                    ("collaboration_mode".to_string(), vec![choice("default", "Default"), choice("plan", "Plan")]),
                    ("speed".to_string(), vec![choice("off", "Standard"), choice("fast", "Fast"), choice("ultrafast", "Ultrafast")]),
                ]
                .into(),
                ..Default::default()
            },
        );
        let of = Of { sleeping: true, extra: k.extra.clone(), started: vec![(Role::Access, k.mode.clone())], ..agent(true, false, Some(acp)) };
        let rows = [access_row, plan_row, speed_row];
        let asleep = sleeping_settings(&inner, &rows, &of);
        let shown_asleep = shown(&of, &rows, Some(&asleep), &[]);
        let plan_s = shown_asleep.iter().find(|s| s.id == "plan").unwrap();
        let speed_s = shown_asleep.iter().find(|s| s.id == "fast").unwrap();
        assert_eq!((plan_s.now.as_deref(), plan_s.shown.as_deref()), (Some("plan"), Some("Plan")));
        assert_eq!(plan_s.choices.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), ["default", "plan"]);
        assert_eq!((speed_s.now.as_deref(), speed_s.shown.as_deref()), (Some("fast"), Some("Fast")));
        assert_eq!(speed_s.choices.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), ["off", "fast", "ultrafast"]);
    }
}
