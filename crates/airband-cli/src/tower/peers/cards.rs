//! An agent asked for an agent here that is not running, or asked to spin up a new one (`start_agent`), on this
//! computer or another. One is started at once in that team's folder, on the requested coding tool/model (or the
//! user's usual launcher and defaults), inheriting commensurate bypass permissions when the asking agent runs in
//! bypass mode, renamed if named, and given the task; a quiet line in his chat says so. The hop and pair limits
//! were checked before this.
use super::*;
use airband_core::peer::StartOptions;
use airband_core::settings::Role;
use std::collections::BTreeMap;

/// Where an agent is to be started.
pub(super) struct Start {
    pub(super) place: Place,
    pub(super) team: TeamId,
}

/// What his chat says when an agent was started for another agent without asking him.
pub(super) fn started_line(place: &str, callsign: &str, computer: &str) -> String {
    format!("Started an agent in {place} for {callsign} on {computer}")
}

fn started_line_with(
    place: &str,
    callsign: &str,
    computer: &str,
    opts: Option<&StartOptions>,
) -> String {
    let Some(opts) = opts else {
        return started_line(place, callsign, computer);
    };
    let who = opts
        .name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let detail: Vec<&str> = [opts.tool.as_deref(), opts.model.as_deref()]
        .into_iter()
        .flatten()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    if who.is_none() && detail.is_empty() {
        return started_line(place, callsign, computer);
    }
    let label = match (who, detail.is_empty()) {
        (Some(name), true) => name.to_string(),
        (Some(name), false) => format!("{name} ({})", detail.join(", ")),
        (None, false) => format!("a {} agent", detail.join(" / ")),
        (None, true) => "an agent".into(),
    };
    format!("Started {label} in {place} for {callsign} on {computer}")
}

/// Start an agent for `task`, at once: a quiet line in his chat says so, and nothing waits on him.
pub(super) fn start_for(
    app: &Arc<App>,
    task: &str,
    wanted: Start,
    from: &Teammate,
    thread: &str,
    framed: Framed,
    line: String,
) {
    let Start { place, team } = wanted;
    let asker = format!("{} · {}", from.computer, from.callsign);
    let opts = from.start_as.clone();
    {
        let mut inner = app.change();
        let said = started_line_with(&place.name, &from.callsign, &from.computer, opts.as_ref());
        inner.record(Entry {
            id: config::random_hex(8),
            from: asker,
            team: Some(team),
            kind: Some(Kind::Fyi),
            short: Some(said.clone()),
            full: said,
            ..Entry::default()
        });
        inner.tell();
    }
    log(format!(
        "task {}: starts an agent for another agent",
        short_id(task)
    ));
    let caller_harness = app
        .read()
        .find(&from.agent)
        .map(|s| s.agent.harness.clone());
    let (app, task, turn) = (app.clone(), task.to_string(), Turn::of(from, thread));
    app.clone()
        .tasks
        .now("starting an agent for another agent", async move {
            // canceled meanwhile: nothing is started
            if app
                .peers
                .look(|st| st.inbound.get(&task).is_none_or(|t| t.state.ended()))
            {
                return;
            }
            let opts = opts.unwrap_or_default();
            match start(&app, &task, &place, &framed.text(), &opts, caller_harness.as_deref()).await {
                Ok(Some(agent)) => {
                    if let Some(wanted_name) = opts
                        .name
                        .as_deref()
                        .map(str::trim)
                        .filter(|n| !n.is_empty())
                    {
                        let mut inner = app.change();
                        if let Err(why) = inner.rename_agent(&agent, wanted_name) {
                            log(format!(
                                "task {}: new agent keeps its own name ({why})",
                                short_id(&task)
                            ));
                        } else {
                            inner.tell();
                        }
                    }
                    let callsign = here_name(&app.read(), &agent);
                    app.peers.with(|st| {
                        let rev = st.next_rev();
                        if let Some(t) = st.inbound.get_mut(&task) {
                            t.agent = Some(agent.clone());
                            t.note.agent = callsign;
                            t.note.waiting = None;
                            t.rev = rev;
                        }
                    });
                    hand(
                        &app,
                        Pending { sent_at: None,
                            agent,
                            words: framed,
                            line,
                            turn,
                            task: Some(task.clone()),
                            reply_to_interrupt: false,
                            reply_from: None,
                        },
                    );
                }
                // started by a launcher that hands it off, with the message as its task: which agent it becomes is
                // not known, so nothing more is heard of it here
                Ok(None) => finish(&app, &task, TaskState::Completed, None),
                Err(()) => finish(&app, &task, TaskState::Rejected, Some(Refused::NotStarted)),
            }
        });
}

/// Normalize a requested coding tool / harness name to a catalog tool id or launcher harness id.
pub(super) fn resolve_tool(
    asked: Option<&str>,
    model: Option<&str>,
    cfg: &config::Config,
    inner: &Inner,
) -> Option<String> {
    let tools = &airband_core::catalog::current().tools;
    let has_launcher = |harness: &str| cfg.launchers.values().any(|l| l.harness == harness);
    let norm = |s: &str| s.chars().filter(|c| c.is_ascii_alphanumeric()).flat_map(char::to_lowercase).collect::<String>();
    let by_maker = |maker: &str| tools.iter().find(|t| t.maker.eq_ignore_ascii_case(maker)).map(|t| t.id.clone());
    let by_family = |word: &str| -> Option<String> {
        if word.starts_with("gpt") || word.starts_with("chatgpt") || word.starts_with("o1") || word.starts_with("o3") || word.starts_with("o4") {
            by_maker("OpenAI")
        } else if word.starts_with("claude") || ["opus", "sonnet", "haiku", "fable"].iter().any(|k| word.contains(k)) {
            by_maker("Anthropic")
        } else if word.starts_with("gemini") {
            by_maker("Google")
        } else {
            None
        }
    };
    if let Some(raw) = asked.map(str::trim).filter(|s| !s.is_empty()) {
        let low = raw.to_lowercase();
        let n = norm(raw);
        if let Some(t) = tools.iter().find(|t| {
            t.id.eq_ignore_ascii_case(&low)
                || t.name.eq_ignore_ascii_case(&low)
                || norm(&t.id) == n
                || norm(&t.name) == n
                || t.maker.eq_ignore_ascii_case(&low)
                || t.name.split_whitespace().next().is_some_and(|w| w.eq_ignore_ascii_case(&low))
                || crate::adapters::row_says(&t.id, airband_core::catalog::ToolKey::Program).eq_ignore_ascii_case(&low)
        }) {
            return Some(t.id.clone());
        }
        if let Some(id) = by_family(&low) {
            return Some(id);
        }
        if let Some(l) = cfg
            .launchers
            .values()
            .find(|l| l.harness.eq_ignore_ascii_case(&low))
        {
            return Some(l.harness.clone());
        }
        return Some(low);
    }
    let model = model.map(str::trim).filter(|s| !s.is_empty())?;
    let mlow = model.to_lowercase();
    // 1. Check live/cached offers of held launchers first.
    for (name, launcher) in cfg.launchers.iter().filter(|(_, l)| l.held.is_some()) {
        let offers = held::offers(inner, name, launcher);
        if offers
            .models
            .iter()
            .any(|c| c.id.eq_ignore_ascii_case(&mlow) || c.name.eq_ignore_ascii_case(&mlow))
        {
            return Some(launcher.harness.clone());
        }
    }
    // 2. Check catalog model_names.
    for t in tools.iter().filter(|t| has_launcher(&t.id)) {
        if t.model_names
            .iter()
            .any(|(k, v)| k.eq_ignore_ascii_case(&mlow) || v.eq_ignore_ascii_case(&mlow))
        {
            return Some(t.id.clone());
        }
    }
    // 3. Infer from catalog maker via well-known model families, when that tool has a launcher configured here.
    by_family(&mlow).filter(|h| has_launcher(h))
}

/// Choose the launcher to start a new agent for another agent, preferring a held launcher for the resolved tool.
pub(super) fn pick_launcher(
    app: &App,
    place: &Place,
    opts: &StartOptions,
    caller_harness: Option<&str>,
) -> Result<(String, config::Launcher), String> {
    let cfg = app.cfg();
    let resolved = resolve_tool(
        opts.tool.as_deref(),
        opts.model.as_deref(),
        &cfg,
        &app.read(),
    );
    if let Some(tool) = resolved {
        if let launch::Starts::This(id) = held::holder_for(&cfg, &tool)
            && let Some(l) = cfg.launchers.get(id.as_str())
        {
            return Ok((id.to_string(), l.clone()));
        }
        if let Some((name, l)) = cfg
            .launchers
            .iter()
            .find(|(_, l)| l.harness == tool && l.held.is_some())
        {
            return Ok((name.clone(), l.clone()));
        }
        let idea = Idea {
            tool: Some(tool.clone()),
            project: Some(place.clone()),
            ..Idea::default()
        };
        return starter(app, &idea, None).map_err(|u| u.words());
    }
    let idea = Idea {
        project: Some(place.clone()),
        ..Idea::default()
    };
    match starter(app, &idea, None) {
        Ok(found) => Ok(found),
        Err(launch::Unsettled::Which { among, .. }) => {
            // Multiple coding tools configured and no single usual launcher set: prefer the caller's own held
            // harness, else the first held launcher, else the first offered.
            let pick = caller_harness
                .and_then(|h| {
                    among.iter().find(|(id, _)| {
                        cfg.launchers
                            .get(id.as_str())
                            .is_some_and(|l| l.harness == h && l.held.is_some())
                    })
                })
                .or_else(|| {
                    among.iter().find(|(id, _)| {
                        cfg.launchers
                            .get(id.as_str())
                            .is_some_and(|l| l.held.is_some())
                    })
                })
                .or_else(|| among.first())
                .ok_or_else(|| "no launcher available".to_string())?;
            let l = cfg
                .launchers
                .get(pick.0.as_str())
                .cloned()
                .ok_or_else(|| "launcher missing".to_string())?;
            Ok((pick.0.to_string(), l))
        }
        Err(other) => Err(other.words()),
    }
}

/// Match a requested model or effort string against a launcher's offered choices (exact id, case-insensitive id
/// or display name, or unique substring); ACP launchers also accept an uncached model id directly.
fn match_choice(
    asked: &str,
    choices: &[airband_core::tools::Choice],
    accept_unlisted: bool,
) -> Option<String> {
    let asked = asked.trim();
    if asked.is_empty() {
        return None;
    }
    if let Some(c) = choices.iter().find(|c| c.id == asked) {
        return Some(c.id.clone());
    }
    let low = asked.to_lowercase();
    if let Some(c) = choices
        .iter()
        .find(|c| c.id.to_lowercase() == low || c.name.to_lowercase() == low)
    {
        return Some(c.id.clone());
    }
    let subs: Vec<&airband_core::tools::Choice> = choices
        .iter()
        .filter(|c| c.id.to_lowercase().contains(&low) || c.name.to_lowercase().contains(&low))
        .collect();
    if let [one] = subs.as_slice() {
        return Some(one.id.clone());
    }
    // e.g. "claude-opus-4-7" or "opus 4.7" when the launcher's choices are short aliases like "opus"
    let reverse: Vec<&airband_core::tools::Choice> = choices
        .iter()
        .filter(|c| !c.id.is_empty() && low.contains(&c.id.to_lowercase()))
        .collect();
    if let [one] = reverse.as_slice() {
        return Some(one.id.clone());
    }
    if accept_unlisted {
        return Some(asked.to_string());
    }
    Some(asked.to_string())
}

/// Build the `held::New` settings for a newly spawned agent: user's defaults for that tool, overridden by any
/// explicitly stated model/effort, plus commensurate bypass permissions when the parent ran in bypass mode.
pub(super) fn build_new(
    app: &App,
    named: &str,
    launcher: &config::Launcher,
    opts: &StartOptions,
) -> Result<held::New, String> {
    let rows = agent_settings::declared(&launcher.harness, Some(launcher));
    let menu = held::offers(&app.read(), named, launcher);
    let mut chosen: BTreeMap<String, Option<String>> = BTreeMap::new();

    if let Some(model) = opts
        .model
        .as_deref()
        .and_then(|m| match_choice(m, &menu.models, launcher.says_its_settings()))
    {
        let key = rows
            .iter()
            .find(|r| r.role == Role::Model)
            .map(|r| r.id.clone())
            .unwrap_or_else(|| "model".into());
        chosen.insert(key, Some(model));
    }
    if let Some(effort) = opts
        .effort
        .as_deref()
        .and_then(|e| match_choice(e, &menu.efforts, launcher.says_its_settings()))
    {
        let key = rows
            .iter()
            .find(|r| r.role == Role::Effort)
            .map(|r| r.id.clone())
            .unwrap_or_else(|| "effort".into());
        chosen.insert(key, Some(effort));
    }
    if opts.bypass
        && let Some(row) = rows.iter().find(|r| r.role == Role::Access)
        && let Some(widest) = row.widest.first()
    {
        chosen.insert(row.id.clone(), Some(widest.clone()));
    }

    crate::tower::defaults::for_launcher(app, named, launcher, &chosen)
}

/// Start an agent in `place`: one the tower runs, waiting for the message (its id); or one handed off with the
/// message as its task (nothing).
async fn start(
    app: &Arc<App>,
    task: &str,
    place: &Place,
    framed: &str,
    opts: &StartOptions,
    caller_harness: Option<&str>,
) -> Result<Option<String>, ()> {
    let (named, launcher) = pick_launcher(app, place, opts, caller_harness)
        .map_err(|why| log(format!("a start request found no launcher: {why}")))?;
    if launcher.held.is_some() {
        let line = config::random_hex(8);
        let new = build_new(app, &named, &launcher, opts).map_err(|why| {
            log(format!(
                "a start request's settings could not be used: {why}"
            ))
        })?;
        let id = held::new_id();
        log(format!("task {}: assigned agent {}", short_id(task), short_id(&id)));
        return held::start_as(app, id, &named, &place.folder, new, "", &line)
            .await
            .map(Some)
            .map_err(|why| log(format!("a start request's agent did not start: {why}")));
    }
    let idea = Idea {
        project: Some(place.clone()),
        task: framed.to_string(),
        ..Idea::default()
    };
    launch_by(
        app,
        place,
        &idea,
        Some(&LauncherId::new(&named)),
        LaunchSource::Peer,
    )
    .await
    .map(|_| None)
    .map_err(|_| log("a start request's launcher did not start one"))
}

fn finish(app: &App, task: &str, state: TaskState, refused: Option<Refused>) {
    app.peers.with(|st| {
        let rev = st.next_rev();
        if let Some(t) = st.inbound.get_mut(task) {
            t.state = state;
            t.note.waiting = None;
            t.note.refused = refused;
            t.rev = rev;
        }
    });
    log(format!("task {}: {state:?}", short_id(task)));
}
