//! Team organization and communication policies, kept in synced memory as `org/<team-slug>.json`
//! and cached in `Inner::orgs` for synchronous lookup during routing, reporting, and peer ACL checks.
use super::*;
use airband_core::org::{AgentOrgAnswer, AgentOrgRequest, ORG_FOLDER, TeamOrg, memory_path};

/// Reload all `org/*.json` files from synced memory into `Inner::orgs`.
pub(in crate::tower) async fn reload(app: &Arc<App>) {
    let docs = app.db(|store| engine::memory::under(store, ORG_FOLDER)).await;
    let mut loaded: HashMap<String, TeamOrg> = HashMap::new();
    for doc in docs {
        if !doc.path.ends_with(".json") || doc.body.trim().is_empty() {
            continue;
        }
        let Ok(org) = serde_json::from_str::<TeamOrg>(&doc.body) else { continue };
        let org = org.normalized();
        if org.validate().is_ok() && !org.is_empty() {
            loaded.insert(org.team.to_lowercase(), org);
        }
    }
    let changed = {
        let mut inner = app.change();
        if inner.orgs != loaded {
            inner.orgs = loaded;
            inner.tell();
            true
        } else {
            false
        }
    };
    if changed {
        log("org: reloaded team org policies from memory");
    }
}

/// Read the org policy for `team` (resolving team id or team name), or an empty template when none is saved.
pub(in crate::tower) async fn get(app: &Arc<App>, team: &str) -> TeamOrg {
    reload(app).await;
    let inner = app.read();
    let name = team_name_for(&inner, team);
    inner
        .org_for_team(&name)
        .cloned()
        .unwrap_or_else(|| TeamOrg { team: name, ..TeamOrg::default() })
}

/// Save (or clear when empty) a team's org policy into synced memory and update live tower state immediately.
pub(in crate::tower) async fn save(app: &Arc<App>, mut org: TeamOrg, actor: Option<&str>) -> Result<TeamOrg, String> {
    let resolved_name = {
        let inner = app.read();
        team_name_for(&inner, &org.team)
    };
    org.team = resolved_name;
    let org = org.normalized();
    org.validate()?;
    let rel = memory_path(&org.team);
    let dir = app.engine.dir();
    let file = dir.join(&rel);
    if org.is_empty() {
        airband_io::files::remove(&file).ok();
    } else {
        if let Some(parent) = file.parent() {
            airband_io::files::make_folder(parent).map_err(|e| format!("could not create org folder: {e}"))?;
        }
        let json = serde_json::to_string_pretty(&org).map_err(|e| e.to_string())?;
        airband_io::files::write_atomic(&file, format!("{json}\n").as_bytes())
            .map_err(|e| format!("could not save {rel}: {e}"))?;
    }
    let key = org.team.to_lowercase();
    {
        let mut inner = app.change();
        if org.is_empty() {
            inner.orgs.remove(&key);
        } else {
            inner.orgs.insert(key, org.clone());
        }
        if let Some(who) = actor {
            let summary = if org.is_empty() {
                format!("{who} cleared org and comms rules for {}.", org.team)
            } else {
                format!(
                    "{who} updated org and comms for {} ({} groups, {} agents).",
                    org.team,
                    org.groups.len(),
                    org.agents.len()
                )
            };
            let team_id = inner.team_called(&org.team);
            inner.record(Entry {
                id: config::random_hex(8),
                from: who.to_string(),
                team: team_id,
                kind: Some(Kind::Fyi),
                short: Some(summary.clone()),
                full: summary,
                ..Entry::default()
            });
        }
        inner.tell();
    }
    let me = config::station(&app.cfg());
    app.db(move |store| {
        let _ = engine::memory::scan(store, &dir, &me);
    })
    .await;
    engine::sync::share_later(app);
    Ok(org)
}

/// Handle `POST /v1/agent/org`: any agent may read its team's org; any top-level agent may update it.
pub(in crate::tower) async fn from_agent(app: &Arc<App>, ask: AgentOrgRequest) -> AgentOrgAnswer {
    reload(app).await;
    let caller = {
        let inner = app.read();
        ask.from
            .as_ref()
            .and_then(|from| peers::sender(&inner, from))
            .map(|(id, callsign, team)| {
                let team_name = inner.team_name(&team).unwrap_or_default().to_string();
                let top_level = inner.is_top_level(&id);
                (id, callsign, team_name, top_level)
            })
    };
    let Some((_, callsign, caller_team, top_level)) = caller else {
        return AgentOrgAnswer::Refused { why: "airband does not know this session as one of its agents".into() };
    };
    let Some(mut next) = ask.org else {
        let target_team = ask
            .team
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(&caller_team);
        if target_team.is_empty() {
            return AgentOrgAnswer::Refused { why: "specify a team name".into() };
        }
        let org = get(app, target_team).await;
        return AgentOrgAnswer::Ok { org, updated: false };
    };
    if !top_level {
        return AgentOrgAnswer::Refused {
            why: "Only top-level agents can change team org and communication rules.".into(),
        };
    }
    if next.team.trim().is_empty() {
        next.team = ask
            .team
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(&caller_team)
            .to_string();
    }
    match save(app, next, Some(&callsign)).await {
        Ok(org) => AgentOrgAnswer::Ok { org, updated: true },
        Err(why) => AgentOrgAnswer::Refused { why },
    }
}

/// Route a diverted worker message or question to its lead:
/// - Engine-defined leads receive it on `needs.<lead>` / `reports.<lead>` (existing bus path).
/// - Ordinary live sessions acting as a lead receive a one-way report notice directly.
/// - Workers with `can_ping_user = false` and no lead stay quiet in the chat with no delivery.
pub(in crate::tower) fn deliver_diverted(
    app: &Arc<App>,
    lead: &str,
    worker: &str,
    urgent: bool,
    text: String,
    family: airband_core::peer::Family,
) {
    let lead = lead.trim().to_string();
    if lead.is_empty() {
        return;
    }
    if app.engine.has_agent(&lead) {
        let topic = if urgent {
            airband_core::engine::needs_topic(&lead)
        } else {
            airband_core::engine::reports_topic(&lead)
        };
        engine::bus::tower_says(app, &topic, text, Some((worker, family)));
        return;
    }
    let app = app.clone();
    let worker = worker.to_string();
    let run = move || {
        let lead_session = app.read().find_lead_session(&lead);
        if let Some(session_id) = lead_session {
            peers::deliver_report(&app, &session_id, &worker, urgent, text);
            return;
        }
        let topic = if urgent {
            airband_core::engine::needs_topic(&lead)
        } else {
            airband_core::engine::reports_topic(&lead)
        };
        engine::bus::tower_says(&app, &topic, text, Some((&worker, family)));
    };
    if let Ok(handle) = tokio::runtime::Handle::try_current() {
        handle.spawn(async move { run() });
    } else {
        run();
    }
}

/// Resolve a team identifier (TeamId or display name) to its canonical display name.
fn team_name_for(inner: &Inner, raw: &str) -> String {
    let raw = raw.trim();
    if raw.is_empty() {
        return String::new();
    }
    if let Some(name) = inner.teams.get(&TeamId::new(raw)).map(|t| t.name.as_str()) {
        return name.to_string();
    }
    if let Some(id) = inner.team_called(raw)
        && let Some(name) = inner.team_name(&id)
    {
        return name.to_string();
    }
    raw.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use airband_core::agent::{Agent, AgentEvent, Event, Share, Shared};
    use airband_core::org::{OrgAgent, OrgGroup};
    use airband_core::peer::local::Sender;

    fn sample_org() -> TeamOrg {
        TeamOrg {
            team: "shop".into(),
            default_group: Some("worlds".into()),
            groups: vec![OrgGroup {
                name: "worlds".into(),
                role: "Builds worlds".into(),
                reports_to: Some("lead".into()),
                can_talk_to: vec!["lead".into(), "quality".into()],
                can_ping_user: false,
            }],
            agents: vec![
                OrgAgent { name: "lead".into(), role: "Coordinates production".into(), can_ping_user: Some(true), ..Default::default() },
                OrgAgent { name: "quality".into(), role: "Reviews visuals".into(), can_ping_user: Some(true), ..Default::default() },
            ],
        }
    }

    fn checkin(app: &Arc<App>, id: &str, name: &str, folder: &str) {
        let ev = AgentEvent::new(
            Agent { cwd: Some(folder.into()), ..crate::adapters::agent_with(id, "test") },
            Event::Checkin,
        );
        intake::take(app, ev).unwrap();
        app.change().rename_agent(id, name).unwrap();
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn top_level_agent_sets_org_enforcing_channels_roles_and_quiet_workers() {
        let app = crate::tower::http::tests::app("org-enforce");
        let dir = std::env::temp_dir().join(format!("airband-org-test-{}", config::random_hex(4)));
        let shop = dir.join("shop");
        let other = dir.join("other");
        std::fs::create_dir_all(&shop).unwrap();
        std::fs::create_dir_all(&other).unwrap();
        app.engine.set_dir(dir.join("memory"));
        app.settings.change(|cfg| cfg.peers_on = true).unwrap();
        let shop_s = shop.display().to_string();
        let other_s = other.display().to_string();
        checkin(&app, "a-lead", "lead", &shop_s);
        checkin(&app, "a-qual", "quality", &shop_s);
        checkin(&app, "w-one", "world one", &shop_s);
        checkin(&app, "w-two", "world two", &shop_s);
        checkin(&app, "o-one", "ops", &other_s);

        let from = |id: &str| Sender { agent: Some(id.into()), ..Default::default() };

        // Top-level lead configures org via MCP endpoint.
        let res = from_agent(&app, AgentOrgRequest { from: Some(from("a-lead")), team: None, org: Some(sample_org()) }).await;
        assert!(matches!(res, AgentOrgAnswer::Ok { updated: true, .. }), "{res:?}");

        // Worker cannot modify org, but can read it.
        let denied = from_agent(&app, AgentOrgRequest { from: Some(from("w-one")), team: None, org: Some(sample_org()) }).await;
        assert!(matches!(denied, AgentOrgAnswer::Refused { .. }), "{denied:?}");
        let read = from_agent(&app, AgentOrgRequest { from: Some(from("w-one")), team: None, org: None }).await;
        assert!(matches!(read, AgentOrgAnswer::Ok { updated: false, ref org } if org.default_group.as_deref() == Some("worlds")), "{read:?}");

        // ACL enforcement: w-one can reach lead & quality, not w-two or ops; quality can reach w-one.
        {
            let inner = app.read();
            assert!(inner.may_message("w-one", "a-lead"));
            assert!(inner.may_message("w-one", "a-qual"));
            assert!(inner.may_message("a-qual", "w-one"));
            assert!(!inner.may_message("w-one", "w-two"));
            assert!(!inner.may_message("w-one", "o-one"));
            assert!(!inner.can_ping_user("w-one"));
            assert!(inner.can_ping_user("a-lead"));
            let roster = inner.roster_entries(&Default::default());
            assert_eq!(roster.iter().find(|r| r.id.as_str() == "w-one").and_then(|r| r.reports_to.as_deref()), Some("lead"));
            assert_eq!(roster.iter().find(|r| r.id.as_str() == "a-lead").and_then(|r| r.reports_to.as_deref()), None);
        }

        // list_agents for w-one shows only lead and quality, annotated with roles.
        let listed = peers::list(&app, Some(&from("w-one"))).await;
        let cards = listed.computers[0].agents.as_ref().unwrap();
        let ids: Vec<&str> = cards.iter().map(|c| c.agent.as_str()).collect();
        assert_eq!(ids, ["a-lead", "a-qual"]);
        assert_eq!(cards[0].role.as_deref(), Some("Coordinates production"));
        assert_eq!(cards[1].role.as_deref(), Some("Reviews visuals"));

        // send_to_user from w-one is refused with redirect to lead.
        let share_res = sent::share(&app, Share { from: from("w-one"), files: Vec::new(), caption: Some("hi user".into()) }).await;
        assert!(matches!(share_res, Shared::Refused { ref why } if why.contains("lead")), "{share_res:?}");

        // ask_user from w-one is diverted to lead instead of creating a user question.
        let asked = schedules::ask(&app, airband_core::schedule::Ask { from: from("w-one"), question: "Ship now?".into(), detail: None, options: Vec::new(), hours: None }).await;
        assert_eq!(asked.state, airband_core::schedule::Asked::NotAsked);
        assert!(asked.why.as_deref().is_some_and(|w| w.contains("lead")));

        // Blocking tool approval from w-one routes to lead even with NO phone/radio connected,
        // cannot be self-approved or approved by a sibling worker, and unblocks as soon as lead decides.
        let perm = permit::ask(&app, airband_core::agent::PermissionAsk {
            schema: airband_core::schema::Schema::newest(),
            agent: Agent { cwd: Some(shop_s.clone()), ..crate::adapters::agent_with("w-one", "test") },
            what: "run `cargo test`".into(),
            detail: String::new(),
            question: None,
            question_behavior: None,
            until: None,
            settled_in: None,
            always: None,
            call: None,
        });
        assert_eq!(perm.state, airband_core::agent::Leave::Pending, "worker approval must not fail with Nobody when it has a lead");
        assert!(matches!(
            permit::decide_by_agent(&app, airband_core::org::DecideRequest { from: Some(from("w-one")), id: perm.id.clone(), allow: true, ..Default::default() }),
            airband_core::org::DecideAnswer::Refused { .. }
        ));
        assert!(matches!(
            permit::decide_by_agent(&app, airband_core::org::DecideRequest { from: Some(from("w-two")), id: perm.id.clone(), allow: true, ..Default::default() }),
            airband_core::org::DecideAnswer::Refused { .. }
        ));
        assert!(matches!(
            permit::decide_by_agent(&app, airband_core::org::DecideRequest { from: Some(from("a-lead")), id: perm.id.clone(), allow: true, ..Default::default() }),
            airband_core::org::DecideAnswer::Done { .. }
        ));
        assert_eq!(permit::state(&app, &perm.id, 1).await.state, airband_core::agent::Leave::Allow);

        // Blocking tool question from w-one also routes to lead and receives lead's answer.
        let q_perm = permit::ask(&app, airband_core::agent::PermissionAsk {
            schema: airband_core::schema::Schema::newest(),
            agent: Agent { cwd: Some(shop_s.clone()), ..crate::adapters::agent_with("w-one", "test") },
            what: "pick lighting".into(),
            detail: String::new(),
            question: Some(airband_core::agent::Asked { text: "Warm or cool?".into(), choices: vec!["Warm".into(), "Cool".into()], multiple: false }),
            question_behavior: None,
            until: None,
            settled_in: None,
            always: None,
            call: None,
        });
        assert_eq!(q_perm.state, airband_core::agent::Leave::Pending);
        assert!(matches!(
            permit::decide_by_agent(&app, airband_core::org::DecideRequest { from: Some(from("a-lead")), id: q_perm.id.clone(), answer: "Warm".into(), ..Default::default() }),
            airband_core::org::DecideAnswer::Done { .. }
        ));
        let answered = permit::state(&app, &q_perm.id, 1).await;
        assert_eq!(answered.message, "Warm");

        // Stalled workers reporting to a lead are excluded from tower Poke (`stalled()`),
        // while a stalled top-level lead is still included.
        {
            let mut inner = app.change();
            if let Some(s) = inner.session("w-one") {
                s.waiting = true;
            }
            if let Some(s) = inner.session("a-lead") {
                s.waiting = true;
            }
            let w_sess = inner.find("w-one").unwrap().clone();
            let l_sess = inner.find("a-lead").unwrap().clone();
            inner.record(Entry::said("st-w".into(), &w_sess, Some(Kind::Stalled), "Stopped mid-step.".into()));
            inner.record(Entry::said("st-l".into(), &l_sess, Some(Kind::Stalled), "Waiting to proceed.".into()));
            let stalled_ids: Vec<String> = inner.stalled().into_iter().map(|s| s.agent.id).collect();
            assert!(!stalled_ids.iter().any(|id| id == "w-one"), "worker reporting to lead must not be poked: {stalled_ids:?}");
            assert!(stalled_ids.iter().any(|id| id == "a-lead"), "top-level lead should still be pokable: {stalled_ids:?}");
        }

        // Handing off a lead (e.g. Gemini -> Codex) transfers its name and team via takes_name,
        // so the new session immediately inherits its exact spot in the org and lead routing.
        let ev = AgentEvent::new(
            Agent { cwd: Some(other_s.clone()), ..crate::adapters::agent_with("a-lead-codex", "codex") },
            Event::Checkin,
        );
        intake::take(&app, ev).unwrap();
        {
            let mut inner = app.change();
            if let Some(old) = inner.session("a-lead") {
                old.archived = true;
            }
            inner.takes_name("a-lead-codex", "a-lead");
        }
        {
            let inner = app.read();
            assert_eq!(inner.find_lead_session("lead").as_deref(), Some("a-lead-codex"));
            assert!(inner.is_top_level("a-lead-codex"));
            assert!(inner.may_message("w-one", "a-lead-codex"));
            let resolved = inner.resolve_org("a-lead-codex");
            assert_eq!(resolved.role, "Coordinates production");
        }

        let _ = std::fs::remove_dir_all(&dir);
    }
}
