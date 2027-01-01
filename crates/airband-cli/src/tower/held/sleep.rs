//! Putting idle held agents to sleep so they do not hold OS processes and memory while unused.
//!
//! A held agent that has been idle with no active turn, running helpers, queued messages, open permits or
//! pending peer deliveries can have its holder process closed while its [`Kept`] record stays on the radio.
//! The next message, peer task or scheduled run revives the holder and resumes the exact native session.
use super::*;

/// Idle time after which any eligible held agent's holder is closed.
pub(in crate::tower) const SLEEP_AFTER_MS: u64 = 2 * 3600 * 1000;
/// Live (non-sleeping) held agent count above which older idle holders are reclaimed early.
pub(in crate::tower) const LIVE_CAP: usize = 35;
/// Minimum idle time before an eligible held agent is reclaimed to stay under [`LIVE_CAP`].
pub(in crate::tower) const CAP_SLEEP_AFTER_MS: u64 = 30 * 60 * 1000;

/// When this session was last active, in milliseconds since 1970.
fn last_activity(inner: &Inner, s: &Session, now: u64) -> u64 {
    let id = s.agent.id.as_str();
    let from_log = inner.log.iter().rev()
        .find(|e| e.agent.as_deref() == Some(id) || e.to_agents.iter().any(|to| to == id))
        .map_or(0, |e| e.at);
    let last = s.active_at
        .max(s.helper_at)
        .max(s.handed_at)
        .max(s.native_seen.unwrap_or(0))
        .max(from_log);
    if last != 0 { last } else { s.numbered_at.unwrap_or(now) }
}

/// How long `id` has been safely idle (ms), if its holder can be closed and transparently revived later.
fn eligible_idle_ms(inner: &Inner, cfg: &config::Config, open: &HashSet<String>, id: &str, now: u64) -> Option<u64> {
    let kept = restartable(inner, cfg, id)?;
    if kept.sleeping {
        return None;
    }
    let s = inner.find(id)?;
    if !s.waiting || s.interrupting || !s.queue.is_empty() || inner.mail.sending(id) || inner.restarting.contains(id) {
        return None;
    }
    if s.scheduled.is_some() || s.scheduled_recovery || s.at_keyboard.is_some() || s.calling {
        return None;
    }
    if s.helpers > 0 || s.subagents > 0 {
        return None;
    }
    if inner.permits.values().any(|p| p.agent_id == id && p.decided.is_none()) {
        return None;
    }
    let state = inner.state_at(s, open, now);
    if matches!(state, airband_core::radio::AgentState::Working | airband_core::radio::AgentState::Asking) {
        return None;
    }
    Some(now.saturating_sub(last_activity(inner, s, now)))
}

/// Choose held agents to put to sleep at `now`: every eligible agent idle at least [`SLEEP_AFTER_MS`], plus
/// the oldest eligible agents idle at least [`CAP_SLEEP_AFTER_MS`] while live holders exceed [`LIVE_CAP`].
pub(super) fn pick_to_sleep(inner: &Inner, cfg: &config::Config, busy_peer: &dyn Fn(&str) -> bool, now: u64) -> Vec<String> {
    let open = inner.open_ids();
    let live_holders = inner.held.iter().filter(|k| k.back.is_none() && !k.sleeping).count();
    let mut candidates: Vec<(String, u64)> = inner.held.iter()
        .filter(|k| k.back.is_none() && !k.sleeping && !busy_peer(&k.id))
        .filter_map(|k| Some((k.id.clone(), eligible_idle_ms(inner, cfg, &open, &k.id, now)?)))
        .collect();
    // Oldest idle first; break ties by id so selection is deterministic.
    candidates.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));

    let mut chosen = Vec::new();
    for (id, idle_ms) in &candidates {
        if *idle_ms >= SLEEP_AFTER_MS {
            chosen.push(id.clone());
        }
    }
    let mut remaining_live = live_holders.saturating_sub(chosen.len());
    if remaining_live > LIVE_CAP {
        for (id, idle_ms) in &candidates {
            if *idle_ms >= SLEEP_AFTER_MS {
                continue;
            }
            if *idle_ms < CAP_SLEEP_AFTER_MS || remaining_live <= LIVE_CAP {
                break;
            }
            chosen.push(id.clone());
            remaining_live -= 1;
        }
    }
    chosen
}

/// Close the holders of idle held agents while keeping their chats and saved sessions intact.
pub(in crate::tower) async fn sleep_idle(app: &Arc<App>) {
    let cfg = app.cfg();
    let now = now_ms();
    let ids = {
        let inner = app.read();
        pick_to_sleep(&inner, &cfg, &|id| peers::has_turn_or_delivery(app, id), now)
    };
    for id in ids {
        sleep_one(app, &id, now).await;
    }
}

async fn sleep_one(app: &Arc<App>, id: &str, now: u64) {
    let lock = app.reviving.one_at_a_time(id);
    let Ok(_one) = lock.try_lock() else { return };
    let cfg = app.cfg();
    let kept = {
        let mut inner = app.change();
        let open = inner.open_ids();
        let ok = !peers::has_turn_or_delivery(app, id)
            && eligible_idle_ms(&inner, &cfg, &open, id, now).is_some_and(|ms| ms >= CAP_SLEEP_AFTER_MS);
        if !ok {
            return;
        }
        let Some(k) = inner.held.iter_mut().find(|k| k.id == id && k.back.is_none() && !k.sleeping) else { return };
        // Mark asleep before asking the holder to exit so its Signoff event keeps the chat and Kept record.
        k.sleeping = true;
        k.clone()
    };
    let closed = match close_holder(&kept).await {
        Ok(()) => true,
        Err(_) => edges::holder::absent(id).await,
    };
    let mut inner = app.change();
    if closed {
        if let Some(s) = inner.session(id) {
            s.holder_pid = None;
            s.agent.pid = None;
            s.holder_missing = false;
        }
        log(format!("{}: holder put to sleep while idle", short_id(id)));
    } else {
        if let Some(k) = inner.held.iter_mut().find(|k| k.id == id) {
            k.sleeping = false;
        }
        log(format!("{}: could not put idle holder to sleep; leaving it running", short_id(id)));
    }
}

/// Close a wedged holder after a stuck cancel or unconfirmed-prompt timeout while keeping its chat and
/// saved session intact, so the next turn (or any queued message) starts a fresh healthy process.
pub(in crate::tower) async fn retire_wedged(app: &Arc<App>, id: &str) {
    let lock = app.reviving.one_at_a_time(id);
    let Ok(_one) = lock.try_lock() else { return };
    let cfg = app.cfg();
    let kept = {
        let mut inner = app.change();
        if inner.restarting.contains(id) {
            return;
        }
        let Some(kept) = restartable(&inner, &cfg, id) else { return };
        if kept.sleeping {
            return;
        }
        let Some(k) = inner.held.iter_mut().find(|k| k.id == id && k.back.is_none() && !k.sleeping) else { return };
        k.sleeping = true;
        k.clone()
    };
    let closed = match close_holder(&kept).await {
        Ok(()) => true,
        Err(_) => edges::holder::absent(id).await,
    };
    let mut inner = app.change();
    if closed {
        if let Some(s) = inner.session(id) {
            s.holder_pid = None;
            s.agent.pid = None;
            s.holder_missing = false;
        }
        log(format!("{}: retired wedged holder so the next turn starts clean", short_id(id)));
    } else if let Some(k) = inner.held.iter_mut().find(|k| k.id == id) {
        k.sleeping = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_cfg() -> config::Config {
        let mut cfg: config::Config = serde_json::from_str(r#"{"token":"own","radio_token":"radio"}"#).unwrap();
        cfg.launchers.insert(
            "claude-held".into(),
            config::Launcher {
                harness: "claude-code".into(),
                held: Some(config::Held::Lines {
                    fresh: vec!["--session-id".into(), "{id}".into()],
                    resume: vec!["--resume".into(), "{id}".into()],
                    line: "{text}".into(),
                    stop: None,
                    settings: Default::default(),
                }),
                ..Default::default()
            },
        );
        cfg.launchers.insert(
            "codex".into(),
            config::Launcher {
                harness: "codex".into(),
                held: Some(config::Held::Acp {
                    program: vec!["codex".into()],
                    mode: None,
                    with_mode: Default::default(),
                    with_mode_env: Default::default(),
                    installed: Default::default(),
                }),
                ..Default::default()
            },
        );
        cfg
    }

    fn add_idle(inner: &mut Inner, id: &str, launcher: &str, session: Option<&str>, active_at: u64) {
        let harness = if launcher == "codex" { "codex" } else { "claude-code" };
        let agent = Agent { cwd: Some("/w/shop".into()), deliver: Some(Deliver::Held), ..crate::adapters::agent_with(id, harness) };
        inner.check_in(&agent).expect("checked in");
        if let Some(s) = inner.session(id) {
            s.waiting = true;
            s.active_at = active_at;
        }
        inner.held.push(Kept {
            id: id.into(),
            cwd: "/w/shop".into(),
            launcher: launcher.into(),
            session: session.map(String::from),
            ..Kept::default()
        });
    }

    #[test]
    fn picks_agents_idle_past_two_hours_even_below_cap() {
        let cfg = test_cfg();
        let mut inner = Inner::default();
        let now = 10 * 3600 * 1000;
        add_idle(&mut inner, "old-claude", "claude-held", None, now - SLEEP_AFTER_MS - 1_000);
        add_idle(&mut inner, "old-codex", "codex", Some("native-1"), now - SLEEP_AFTER_MS - 60_000);
        add_idle(&mut inner, "recent", "claude-held", None, now - 45 * 60 * 1000);
        let picked = pick_to_sleep(&inner, &cfg, &|_| false, now);
        assert_eq!(picked, vec!["old-codex".to_string(), "old-claude".to_string()]);
    }

    #[test]
    fn above_cap_sleeps_oldest_idle_past_thirty_minutes_down_to_cap() {
        let cfg = test_cfg();
        let mut inner = Inner::default();
        let now = 10 * 3600 * 1000;
        // 30 working agents + 10 idle agents (40 live total -> 5 over LIVE_CAP=35)
        for i in 0..30 {
            let id = format!("busy-{i:02}");
            add_idle(&mut inner, &id, "claude-held", None, now - 5_000);
            inner.session(&id).unwrap().waiting = false;
        }
        // 7 idle between 35m and 95m, 3 idle < 30m (must not sleep)
        for i in 0..7 {
            let id = format!("idle-old-{i:02}");
            add_idle(&mut inner, &id, "codex", Some(&format!("s-{i}")), now - (35 + i * 10) * 60 * 1000);
        }
        for i in 0..3 {
            let id = format!("idle-fresh-{i:02}");
            add_idle(&mut inner, &id, "codex", Some(&format!("f-{i}")), now - (5 + i * 5) * 60 * 1000);
        }
        let picked = pick_to_sleep(&inner, &cfg, &|_| false, now);
        // Exactly 5 oldest idle agents are chosen to reach LIVE_CAP (35)
        assert_eq!(picked, vec![
            "idle-old-06".to_string(),
            "idle-old-05".to_string(),
            "idle-old-04".to_string(),
            "idle-old-03".to_string(),
            "idle-old-02".to_string(),
        ]);
    }

    #[test]
    fn never_sleeps_busy_queued_helpers_scheduled_peer_or_non_restartable() {
        let cfg = test_cfg();
        let mut inner = Inner::default();
        let now = 10 * 3600 * 1000;
        let old = now - SLEEP_AFTER_MS - 60_000;

        add_idle(&mut inner, "working", "claude-held", None, old);
        inner.session("working").unwrap().waiting = false;

        add_idle(&mut inner, "queued", "claude-held", None, old);
        inner.session("queued").unwrap().queue.push(Queued { line: "l1".into(), words: "hi".into() });

        add_idle(&mut inner, "helpers", "claude-held", None, old);
        inner.session("helpers").unwrap().helpers = 2;

        add_idle(&mut inner, "subagents", "claude-held", None, old);
        inner.session("subagents").unwrap().subagents = 1;

        add_idle(&mut inner, "scheduled", "claude-held", None, old);
        inner.session("scheduled").unwrap().scheduled_recovery = true;

        add_idle(&mut inner, "peer-busy", "claude-held", None, old);

        add_idle(&mut inner, "no-session-acp", "codex", None, old);

        add_idle(&mut inner, "already-asleep", "claude-held", None, old);
        inner.held.iter_mut().find(|k| k.id == "already-asleep").unwrap().sleeping = true;

        add_idle(&mut inner, "eligible", "claude-held", None, old);

        let picked = pick_to_sleep(&inner, &cfg, &|id| id == "peer-busy", now);
        assert_eq!(picked, vec!["eligible".to_string()]);
    }

    #[tokio::test]
    async fn signed_off_preserves_sleeping_agent_and_kept_record() {
        let app = crate::tower::http::tests::app("sleep-signoff");
        {
            let mut inner = app.change();
            let agent = Agent { cwd: Some("/w/shop".into()), deliver: Some(Deliver::Held), ..crate::adapters::agent_with("s1", "claude-code") };
            inner.check_in(&agent).unwrap();
            inner.held.push(Kept { id: "s1".into(), cwd: "/w/shop".into(), launcher: "claude-held".into(), sleeping: true, ..Kept::default() });
        }
        signed_off(&app, "s1").await;
        let inner = app.read();
        assert!(inner.find("s1").is_some(), "sleeping chat stays on the radio after signoff");
        assert!(inner.kept_held("s1").is_some_and(|k| k.sleeping), "sleeping Kept record is preserved");
    }

    #[tokio::test]
    async fn end_agent_removes_sleeping_agent_cleanly() {
        let app = crate::tower::http::tests::app("sleep-end");
        {
            let mut inner = app.change();
            let agent = Agent { cwd: Some("/w/shop".into()), deliver: Some(Deliver::Held), ..crate::adapters::agent_with("s2", "claude-code") };
            inner.check_in(&agent).unwrap();
            inner.held.push(Kept { id: "s2".into(), cwd: "/w/shop".into(), launcher: "claude-held".into(), sleeping: true, ..Kept::default() });
        }
        end_agent(&app, "s2").await.expect("sleeping agent ends cleanly");
        let inner = app.read();
        assert!(inner.find("s2").is_none());
        assert!(inner.kept_held("s2").is_none());
    }

    #[tokio::test]
    async fn carry_on_leaves_sleeping_agent_asleep() {
        let app = crate::tower::http::tests::app("sleep-carry");
        {
            let mut inner = app.change();
            let agent = Agent { cwd: Some(std::env::temp_dir().to_string_lossy().into_owned()), deliver: Some(Deliver::Held), ..crate::adapters::agent_with("s3", "claude-code") };
            let cwd = agent.cwd.clone().unwrap();
            inner.check_in(&agent).unwrap();
            inner.held.push(Kept { id: "s3".into(), cwd, launcher: "claude-held".into(), sleeping: true, ..Kept::default() });
        }
        carry_on(&app).await;
        let inner = app.read();
        assert!(inner.find("s3").is_some());
        assert!(inner.kept_held("s3").is_some_and(|k| k.sleeping), "carry_on does not wake sleeping agents");
    }

    #[tokio::test]
    async fn a_sleeping_claude_chat_needs_confirmation_for_bypass_on_its_next_resume() {
        let launcher = airband_core::catalog::built().tools.iter().flat_map(|t| &t.launchers).find(|l| l.name == "claude-held").unwrap().clone();
        let app = crate::tower::http::tests::app_with("sleep-confirm", serde_json::json!({"launchers": {"claude-held": launcher}}));
        let id = new_id();
        let ask = |confirmed| airband_core::settings::SetSetting {
            agent: id.as_str().into(), setting: "mode".into(), value: "bypassPermissions".into(), confirmed,
        };
        {
            let mut inner = app.change();
            let agent = Agent { cwd: Some("/w/shop".into()), deliver: Some(Deliver::Held), ..crate::adapters::agent_with(&id, "claude-code") };
            inner.check_in(&agent).unwrap();
            inner.session(&id).unwrap().waiting = true;
            inner.held.push(Kept { id: id.clone(), cwd: "/w/shop".into(), launcher: "claude-held".into(),
                session: Some(id.clone()), sleeping: true, ..Kept::default() });
        }
        assert!(agent_settings::set(&app, ask(false)).await.is_err());
        let lock = app.reviving.one_at_a_time(&id);
        let wake = lock.lock().await;
        assert!(agent_settings::set(&app, ask(true)).await.is_err());
        drop(wake);
        assert!(app.read().kept_held(&id).unwrap().mode.is_none());
        agent_settings::set(&app, ask(true)).await.unwrap();
        let kept = app.read().kept_held(&id).unwrap();
        assert!(kept.sleeping);
        assert_eq!(kept.session.as_ref(), Some(&id));
        assert_eq!(kept.mode.as_deref(), Some("bypassPermissions"));
        let (_, argv) = holder_run(&app.cfg(), "/bin/airband".into(), std::path::Path::new("/s/a.sock"), &kept, false).unwrap();
        assert!(argv.windows(2).any(|pair| pair == ["--permission-mode", "bypassPermissions"]));
        assert!(argv.windows(2).any(|pair| pair == ["--resume", &id]));
    }

    #[tokio::test]
    async fn sleeping_agent_settings_can_be_read_and_updated_without_waking() {
        let held = serde_json::json!({
            "by": "lines",
            "fresh": ["--session-id", "{id}"],
            "resume": ["--resume", "{id}"],
            "line": "{text}",
            "settings": { "set": { "model": "{value}", "effort": "{value}" } }
        });
        let app = crate::tower::http::tests::app_with(
            "sleep-settings",
            serde_json::json!({
                "launchers": {
                    "claude-held": {
                        "harness": "claude-code",
                        "argv": ["claude"],
                        "models": { "opus": "claude-opus-4-6", "sonnet": "claude-sonnet-4-6" },
                        "held": held
                    }
                }
            }),
        );
        {
            let mut inner = app.change();
            let agent = Agent { cwd: Some("/w/shop".into()), deliver: Some(Deliver::Held), ..crate::adapters::agent_with("s4", "claude-code") };
            inner.check_in(&agent).unwrap();
            inner.held.push(Kept {
                id: "s4".into(),
                cwd: "/w/shop".into(),
                launcher: "claude-held".into(),
                model: Some("claude-sonnet-4-6".into()),
                sleeping: true,
                ..Kept::default()
            });
        }
        let before = agent_settings::of(&app, "s4").await.expect("settings read while asleep");
        assert!(before.restarts);
        let model = before.settings.iter().find(|s| s.id == "model").expect("model setting listed");
        assert_eq!(model.now.as_deref(), Some("claude-sonnet-4-6"));

        let after = agent_settings::set(
            &app,
            airband_core::settings::SetSetting {
                agent: "s4".into(),
                setting: "model".into(),
                value: "claude-opus-4-6".into(),
                confirmed: false,
            },
        )
        .await
        .expect("model updated while asleep");
        assert_eq!(after.settings.iter().find(|s| s.id == "model").and_then(|s| s.now.as_deref()), Some("claude-opus-4-6"));
        let kept = app.read().kept_held("s4").expect("kept preserved");
        assert_eq!(kept.model.as_deref(), Some("claude-opus-4-6"));
        assert!(kept.sleeping, "updating setting did not wake sleeping holder");
    }

    #[tokio::test]
    async fn wedged_acp_stop_with_partial_text_keeps_words_and_retires_holder_before_next_message() {
        let app = crate::tower::http::tests::app_with(
            "wedged-acp-partial",
            serde_json::json!({
                "launchers": {
                    "codex": {
                        "harness": "codex",
                        "argv": ["codex"],
                        "held": { "by": "acp", "program": ["codex"] }
                    }
                }
            }),
        );
        let agent = Agent { cwd: Some("/w/shop".into()), pid: Some(4242), deliver: Some(Deliver::Held), ..crate::adapters::agent_with("w1", "codex") };
        {
            let mut inner = app.change();
            inner.check_in(&agent).unwrap();
            let s = inner.session("w1").unwrap();
            s.waiting = false;
            s.interrupting = true;
            s.holder_pid = Some(4242);
            inner.held.push(Kept {
                id: "w1".into(),
                cwd: "/w/shop".into(),
                launcher: "codex".into(),
                session: Some("native-w1".into()),
                sleeping: false,
                ..Kept::default()
            });
        }
        // Events emitted by acp::drive_with when Stop times out after partial output.
        intake::take(&app, AgentEvent::new(agent.clone(), Event::Activity { text: "Partial work before hanging.".into(), commentary: true })).unwrap();
        intake::take(&app, AgentEvent::new(agent.clone(), Event::Stopped {
            why: Some(crate::acp::CANCEL_STUCK_WHY.into()),
            ended: Some(airband_core::agent::TurnEnded::Interrupted),
            failure: None,
            resets: None,
        })).unwrap();

        // Wait for the spawned retire_wedged + peers::turn_ended task to finish.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while std::time::Instant::now() < deadline {
            if app.read().kept_held("w1").is_some_and(|k| k.sleeping) && app.read().find("w1").is_some_and(|s| s.waiting) {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }

        let inner = app.read();
        assert!(inner.log.iter().any(|e| e.full == "Partial work before hanging."), "partial text must be kept in chat: {:?}", inner.log.iter().map(|e| &e.full).collect::<Vec<_>>());
        assert!(inner.log.iter().any(|e| e.full.contains(crate::acp::CANCEL_STUCK_WHY)), "reset notice must be posted");
        let kept = inner.kept_held("w1").expect("kept record preserved for next turn");
        assert!(kept.sleeping, "wedged holder must be retired (marked sleeping) before next message");
        let s = inner.find("w1").expect("session preserved");
        assert!(s.holder_pid.is_none() && s.agent.pid.is_none(), "stale holder pid must be cleared");
        assert!(s.waiting && !s.interrupting, "turn must be released cleanly after holder retirement");
    }
}
